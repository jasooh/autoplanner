//! Reads the dates and marks in an outline.uwaterloo.ca page.
//!
//! Every outline has a marks table with a date column, but many instructors
//! leave that column empty and give the dates in a table of their own, in a
//! list, or only through the test times in the class schedule.
//!
//! A date is used only if the whole line is understood. Anything else keeps
//! the outline's own words and no date.

use std::{
    collections::{BTreeMap, HashMap},
    ops::RangeInclusive,
    sync::LazyLock,
};

use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Utc};
use chrono_tz::America::Toronto;
use ego_tree::iter::Edge;
use regex::{Captures, Regex};
use scraper::{ElementRef, Html, Node, Selector};
use serde::Serialize;

use crate::lessons::{self, Meeting};
use crate::merge::normal_title;
use crate::types::{course_codes, Deadline, Source};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OutlineProblem {
    /// Not a page from outline.uwaterloo.ca.
    NotAnOutline,
    /// The page gives no marks or dates that this app can find.
    NoDates,
}

#[derive(Debug, PartialEq)]
pub struct Outline {
    /// Every code the outline is for. Cross-listed courses have several.
    pub courses: Vec<String>,
    /// For example "Fall 2026".
    pub term: String,
    /// All under the first course.
    pub items: Vec<Deadline>,
    /// Lines about a deadline or test with a date that is not in `items`.
    pub mentions: Vec<String>,
    /// The class schedule, with every section.
    pub meetings: Vec<Meeting>,
}

/// What the top of the page says it is.
struct Heading {
    courses: Vec<String>,
    term: String,
    year: i32,
    months: RangeInclusive<u32>,
}

impl Heading {
    fn new(page: &Html) -> Option<Heading> {
        static TERM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(Fall|Winter|Spring) (\d{4})").unwrap());
        let text = |css: &str| {
            let found = page.select(&selector(css)).next();
            found.map(|e| lines(e).join(" ")).unwrap_or_default()
        };
        let courses = course_codes(&text(".outline-courses"));
        let heading = text(".outline-term");
        let term = TERM.captures(&heading).filter(|_| !courses.is_empty())?;
        let months = match &term[1] {
            "Winter" => 1..=4,
            "Spring" => 5..=8,
            _ => 9..=12,
        };
        Some(Heading {
            courses,
            term: term[0].to_owned(),
            year: term[2].parse().ok()?,
            months,
        })
    }

    fn reader(&self) -> Reader<'_> {
        Reader {
            course: &self.courses[0],
            term: &self.term,
            year: self.year,
            months: self.months.clone(),
        }
    }
}

pub fn parse_outline(html: &str) -> Result<Outline, OutlineProblem> {
    let page = Html::parse_document(html);
    let heading = Heading::new(&page).ok_or(OutlineProblem::NotAnOutline)?;
    let reader = heading.reader();

    let tables: Vec<Table> = page.select(&selector("table")).map(Table::new).collect();
    let mut items = vec![];
    // The marks tables first: their names and weights are the best.
    for kind in [Kind::Marks, Kind::Due] {
        for table in tables.iter().filter(|t| t.kind == kind) {
            add(
                &mut items,
                table.rows.iter().flat_map(|r| reader.row(table, r)).collect(),
            );
        }
    }
    let prose = lines_outside_tables(page.root_element());
    let other = || tables.iter().filter(|t| t.kind == Kind::Other);
    let cells = other().flat_map(|t| t.rows.iter().chain([&t.header]).flatten().flatten());
    add(
        &mut items,
        prose.iter().chain(cells).filter_map(|l| reader.line(l)).collect(),
    );
    add(
        &mut items,
        other()
            .flat_map(|t| t.rows.iter().flat_map(|r| reader.plan_row(t, r)))
            .collect(),
    );
    share_weights(&mut items);
    for table in tables.iter().filter(|t| t.kind == Kind::Schedule) {
        let tests = reader.test_times(table);
        let known = |day| items.iter().any(|d| is_test(&d.title) && day_of(d) == day);
        let new: Vec<_> = tests.into_iter().filter(|t| !known(day_of(t))).collect();
        add(&mut items, new);
    }

    let rows = tables.iter().filter(|t| t.kind != Kind::Schedule).flat_map(|t| {
        let rows = [&t.header].into_iter().chain(&t.rows);
        let unread = |r: &&Vec<Cell>| match t.kind {
            Kind::Other => reader.plan_row(t, r).is_empty(),
            _ => reader.whole_row(t, r).is_empty(),
        };
        rows.filter(unread).map(|r| row_text(r))
    });
    let mut mentions = vec![];
    let unread = prose.iter().filter(|l| reader.line(l).is_none()).cloned();
    for line in unread.chain(rows) {
        let line = shorten(line, 500);
        if reader.is_missed(&line, &items) && !mentions.contains(&line) {
            mentions.push(line);
        }
    }

    let schedule = tables.iter().filter(|t| t.kind == Kind::Schedule);
    let meetings: Vec<Meeting> = schedule
        .flat_map(|t| lessons::read(t.rows.iter().map(|r| row_cells(r)), heading.year, &heading.months))
        .collect();
    if meetings.is_empty() && items.is_empty() && mentions.is_empty() && !tables.iter().any(|t| t.kind == Kind::Marks) {
        return Err(OutlineProblem::NoDates);
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for item in &mut items {
        let n = seen.entry(item.source_id.clone()).or_default();
        *n += 1;
        if *n > 1 {
            item.source_id += &format!(" ({n})");
        }
    }
    Ok(Outline {
        courses: heading.courses.clone(),
        term: heading.term.clone(),
        items,
        mentions,
        meetings,
    })
}

/// What became of a line of the outline.
#[derive(Debug, PartialEq)]
pub enum Fate {
    /// It gave these items.
    Read(Vec<String>),
    /// Shown to the student as it is.
    Shown,
    /// Not shown, because its dates are in the list already.
    Covered,
    /// Left out, although it has a date.
    DateIgnored,
    Ignored,
}

pub struct Line {
    pub text: String,
    pub fate: Fate,
}

/// A table, or all the text outside tables.
pub struct PagePart {
    pub name: String,
    pub lines: Vec<Line>,
}

pub struct Explained {
    pub outline: Result<Outline, OutlineProblem>,
    pub parts: Vec<PagePart>,
    /// Links to places that may hold dates this app never sees.
    pub links: Vec<String>,
}

/// Reads an outline and says what it did with every line, to find out why a
/// deadline is missing.
pub fn explain(html: &str) -> Explained {
    let outline = parse_outline(html);
    let page = Html::parse_document(html);
    let Some(heading) = Heading::new(&page) else {
        return Explained {
            outline,
            parts: vec![],
            links: vec![],
        };
    };
    let reader = heading.reader();
    let shown = outline.as_ref().map(|o| o.mentions.as_slice()).unwrap_or_default();
    let items = outline.as_ref().map(|o| o.items.as_slice()).unwrap_or_default();
    // The dates of the outline's own versions.
    static VERSION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:Published )?[A-Z][a-z]+ \d{1,2}, \d{4}(?: \(latest\))?$").unwrap());
    let line = |text: String, found: Vec<Deadline>| {
        let fate = if !found.is_empty() {
            Fate::Read(found.iter().map(in_words).collect())
        } else if shown.contains(&shorten(text.clone(), 500)) {
            Fate::Shown
        } else if reader.uncovered_day(&text.to_lowercase(), items) == Some(false) {
            Fate::Covered
        } else if ANY_DATE.is_match(&text.to_lowercase()) && !VERSION.is_match(&text) {
            Fate::DateIgnored
        } else {
            Fate::Ignored
        };
        Line { text, fate }
    };

    let mut parts = vec![];
    for (i, element) in page.select(&selector("table")).enumerate() {
        let table = Table::new(element);
        let kind = match table.kind {
            Kind::Marks => "read as the marks table",
            Kind::Due => "read as a list of deadlines",
            Kind::Schedule => "read as class times, only for tests",
            Kind::Other => "read as a class plan or other table",
        };
        let rows = [&table.header]
            .into_iter()
            .chain(&table.rows)
            .filter(|r| !row_text(r).is_empty());
        let lines = rows.map(|row| match table.kind {
            // The days a class meets are not deadlines.
            Kind::Schedule => Line {
                text: row_text(row),
                fate: Fate::Ignored,
            },
            _ => line(row_text(row), reader.whole_row(&table, row)),
        });
        let mut lines: Vec<Line> = lines.collect();
        if table.kind == Kind::Schedule {
            let tests = reader.test_times(&table);
            if !tests.is_empty() {
                lines.push(line("Tests in this table".into(), tests));
            }
        }
        parts.push(PagePart {
            name: format!("Table {}: {kind}", i + 1),
            lines,
        });
    }
    let prose = lines_outside_tables(page.root_element());
    let lines = prose.into_iter().map(|l| {
        let found = reader.line(&l).into_iter().collect();
        line(l, found)
    });
    parts.push(PagePart {
        name: "Text outside tables".into(),
        lines: lines.collect(),
    });

    static PLACE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:(?:course|class|lecture|weekly) (?:schedule|calendar|plan|web ?site|web ?page)|syllabus|deadlines?|due dates?)\b|student\.cs\.|docs\.google|\.docx?\b").unwrap()
    });
    let link = selector("a[href], iframe[src]");
    let links = page.select(&link).filter_map(|a| {
        let to = a.value().attr("href").or(a.value().attr("src"))?;
        let text = lines_of(a);
        let elsewhere = to.starts_with("http") || to.contains('.');
        (elsewhere && PLACE.is_match(&format!("{text} {to}"))).then(|| format!("{text}: {to}"))
    });
    let mut links: Vec<String> = links.collect();
    links.dedup();
    Explained { outline, parts, links }
}

fn lines_of(element: ElementRef) -> String {
    lines(element).join(" ")
}

/// "Quiz 1: Fri Sep 18, 2026".
pub fn in_words(d: &Deadline) -> String {
    let when = d.due_at.map(|at| {
        let format = if d.all_day {
            "%a %b %-d, %Y"
        } else {
            "%a %b %-d, %Y %-I:%M %p"
        };
        at.with_timezone(&Toronto).format(format).to_string()
    });
    format!("{}: {}", d.title, when.as_deref().unwrap_or("no date"))
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("a valid selector")
}

/// The text of an element, split where the page breaks the line.
fn lines(element: ElementRef) -> Vec<String> {
    text_lines(element, &["script", "style"])
}

fn lines_outside_tables(element: ElementRef) -> Vec<String> {
    text_lines(element, &["script", "style", "table", "head"])
}

fn text_lines(element: ElementRef, skip: &[&str]) -> Vec<String> {
    const BLOCKS: [&str; 14] = [
        "p", "li", "ul", "ol", "div", "h1", "h2", "h3", "h4", "h5", "h6", "dt", "dd", "table",
    ];
    let (mut text, mut skipping) = (String::new(), 0);
    for edge in element.traverse() {
        let (node, opens) = match edge {
            Edge::Open(node) => (node, true),
            Edge::Close(node) => (node, false),
        };
        match node.value() {
            Node::Element(e) if skip.contains(&e.name()) => {
                if opens {
                    skipping += 1;
                } else {
                    skipping -= 1;
                }
            }
            _ if skipping > 0 => {}
            // Line breaks in the file itself are only spaces.
            Node::Text(t) if opens => text += &t.replace(char::is_whitespace, " "),
            Node::Element(e) if e.name() == "br" && opens || BLOCKS.contains(&e.name()) => text.push('\n'),
            _ => {}
        }
    }
    text.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// The assessments: a date and a weight.
    Marks,
    /// The instructor's own list of deadlines.
    Due,
    /// When and where the classes meet.
    Schedule,
    Other,
}

type Cell = Vec<String>;

struct Table {
    kind: Kind,
    header: Vec<Cell>,
    rows: Vec<Vec<Cell>>,
    /// Which columns to read. Meaningless in `Schedule` and `Other`.
    name: usize,
    date: usize,
    weight: Option<usize>,
    /// The date column is only headed "Date", so not every row is a deadline.
    mixed: bool,
    /// In a class plan, the column of what is due that day or week.
    due: Option<usize>,
}

impl Table {
    fn new(table: ElementRef) -> Table {
        let mut rows = grid(table);
        let header = if rows.is_empty() { vec![] } else { rows.remove(0) };
        // A first row with a date in it is not a heading.
        let header = if ANY_DATE.is_match(&row_text(&header).to_lowercase()) {
            rows.insert(0, header);
            vec![]
        } else {
            header
        };
        let names: Vec<String> = header.iter().map(|c| c.join(" ").to_lowercase()).collect();
        // A long heading is a sentence that happens to use the word.
        let column = |words: &[&str]| {
            names
                .iter()
                .position(|h| h.len() <= 40 && words.iter().any(|w| h.contains(w)))
        };
        let due = column(&["due", "deadline"]);
        let date = due.or_else(|| column(&["date"]));
        let marks = column(&["weight"]);
        let titles = [
            "component",
            "assessment",
            "assignment",
            "deliverable",
            "exam",
            "test",
            "activity",
            "item",
            "task",
            "name",
            "title",
            "description",
        ];
        let named = titles.iter().enumerate().find_map(|(n, t)| {
            let i = names.iter().position(|h| h.contains(t)).filter(|&i| Some(i) != date)?;
            Some((n, i))
        });
        // A class plan has a row for each day or week, whatever happens in it.
        let by_time = names.iter().enumerate().any(|(i, h)| {
            Some(i) != date
                && ["week", "wk", "date", "day", "lecture"]
                    .iter()
                    .any(|w| h.starts_with(w))
        });
        let has_dates = rows
            .iter()
            .filter_map(|r| r.get(date?))
            .any(|c| ANY_DATE.is_match(&c.join(" ").to_lowercase()));
        let plan = match due {
            Some(_) => !has_dates || (by_time && named.is_none()),
            None => named.is_none_or(|(n, _)| n > 5),
        };
        let kind = match (date, marks) {
            _ if column(&["meet days"]).is_some() => Kind::Schedule,
            (Some(_), Some(_)) => Kind::Marks,
            (Some(_), None) if !plan => Kind::Due,
            _ => Kind::Other,
        };
        let date = date.unwrap_or(0);
        Table {
            kind,
            name: named.map_or(if date == 0 { 1 } else { 0 }, |(_, i)| i),
            date,
            weight: marks.or_else(|| column(&["value", "worth"])),
            mixed: due.is_none() && marks.is_none(),
            due,
            header,
            rows,
        }
    }
}

/// The cells of a table. A joined cell is repeated in every place it covers.
fn grid(table: ElementRef) -> Vec<Vec<Cell>> {
    let (tr, cell) = (selector("tr"), selector("th, td"));
    let mut rows = vec![];
    // By column: how many more rows a cell reaches down, and its text.
    let mut above: BTreeMap<usize, (usize, Cell)> = BTreeMap::new();
    for row in table.select(&tr) {
        let mut cells: Vec<Cell> = vec![];
        let mut fill = |cells: &mut Vec<Cell>| {
            while let Some((left, text)) = above.get_mut(&cells.len()).filter(|(left, _)| *left > 0) {
                *left -= 1;
                cells.push(text.clone());
            }
        };
        let mut reaching = vec![];
        for cell in row.select(&cell) {
            let span = |name| {
                let n = cell.value().attr(name).and_then(|n| n.trim().parse::<usize>().ok());
                n.unwrap_or(1).clamp(1, 100)
            };
            for _ in 0..span("colspan") {
                fill(&mut cells);
                if span("rowspan") > 1 {
                    reaching.push((cells.len(), (span("rowspan") - 1, lines(cell))));
                }
                cells.push(lines(cell));
            }
        }
        fill(&mut cells);
        above.extend(reaching);
        rows.push(cells);
    }
    rows
}

/// Adds what another part of the page says. The same title on the same day,
/// or without a day in one of them, is the same item.
fn add(items: &mut Vec<Deadline>, new: Vec<Deadline>) {
    let before = items.len();
    for d in new {
        let title = normal_title(&d.title);
        let same = items[..before].iter_mut().find(|i| {
            normal_title(&i.title) == title && (i.due_at.is_none() || d.due_at.is_none() || day_of(i) == day_of(&d))
        });
        let Some(item) = same else {
            items.push(d);
            continue;
        };
        if item.due_at.is_none() || (item.all_day && d.due_at.is_some() && !d.all_day) {
            item.date_text = d.date_text.or(item.date_text.take().filter(|_| d.due_at.is_none()));
            (item.due_at, item.all_day) = (d.due_at, d.all_day);
        }
        // Two marks tables are two ways to work out the grade.
        item.weight = match (item.weight.take(), d.weight) {
            (Some(a), Some(b)) if a != b => Some(format!("{a} or {b}")),
            (a, b) => a.or(b),
        };
    }
}

/// Replaces a row such as "Assignments 1-5" that has no date by its parts, if
/// each of them was found elsewhere with a date.
fn share_weights(items: &mut Vec<Deadline>) {
    static NAME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([A-Za-z]+)\s*#?(?:(\d+)(?:\s*(?:-|–|to)\s*#?(\d+))?)?$").unwrap());
    let mut i = 0;
    while i < items.len() {
        let row = items[i].clone();
        let short = row.title.split([',', '(']).next().unwrap_or_default().trim();
        let parts = NAME
            .captures(short)
            .filter(|_| row.due_at.is_none() && row.date_text.is_none());
        let parts: Option<Vec<usize>> = parts.and_then(|c| {
            let word = singular(&c[1]).to_lowercase();
            let number = |n: usize| c.get(n).and_then(|m| m.as_str().parse::<u32>().ok());
            let dated = |title: &str| {
                items
                    .iter()
                    .position(|d| d.due_at.is_some() && normal_title(&d.title) == title)
            };
            match (number(2), number(3)) {
                (Some(from), to) => (from..=to.unwrap_or(from).min(from + 50))
                    .map(|n| dated(&format!("{word} {n}")))
                    .collect(),
                // "Assignments", with no numbers: all there are.
                (None, _) if word != c[1].to_lowercase() => {
                    let found: Vec<_> = (0..=50).filter_map(|n| dated(&format!("{word} {n}"))).collect();
                    Some(found).filter(|f| !f.is_empty())
                }
                _ => None,
            }
        });
        let Some(parts) = parts.filter(|p| !p.is_empty()) else {
            i += 1;
            continue;
        };
        let shared = if parts.len() > 1 {
            format!(", shared by {}", row.title)
        } else {
            String::new()
        };
        for part in parts {
            let weight = &mut items[part].weight;
            *weight = weight
                .take()
                .or_else(|| row.weight.as_ref().map(|w| format!("{w}{shared}")));
        }
        items.remove(i);
    }
}

fn row_cells(row: &[Cell]) -> Vec<String> {
    row.iter().map(|c| c.join(" ")).collect()
}

fn row_text(row: &[Cell]) -> String {
    let mut cells: Vec<String> = row.iter().map(|c| c.join(" ")).filter(|c| !c.is_empty()).collect();
    cells.dedup();
    cells.join(", ")
}

/// Splits "Sets (A1 (part 2) due)" into "Sets " and "A1 (part 2) due".
fn brackets(text: &str) -> Vec<&str> {
    let (mut parts, mut start, mut depth) = (vec![], 0, 0);
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ => continue,
        }
        if (c, depth) == ('(', 1) || (c, depth) == (')', 0) {
            parts.push(&text[start..i]);
            start = i + 1;
        }
    }
    parts.push(&text[start..]);
    parts.retain(|p| !p.trim().is_empty());
    parts
}

/// Splits "Assignment 1 is due Friday" into the task and what follows "due".
fn due_part(text: &str) -> Option<(&str, &str)> {
    static DUE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:.*[,.]\s+)?(?P<task>[^,]*?[^,\s])\s*[:-]?\s+(?:(?:is|are|will be)\s+)?due\b(?P<rest>.*)$")
            .unwrap()
    });
    static FIRST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^\s*due(?: today)?\s*[:-]\s*(?P<task>.+?)\s*$").unwrap());
    static NOT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:no|not|nothing|none|before|after|was|were)\b").unwrap());
    let found = FIRST.captures(text).or_else(|| DUE.captures(text))?;
    let task = found.name("task")?.as_str().trim();
    let rest = found.name("rest").map_or("", |m| m.as_str());
    let rest = if rest.contains(char::is_alphanumeric) { rest } else { "" };
    let clear = task.len() <= 60 && task.contains(char::is_alphabetic) && !NOT.is_match(task);
    clear.then_some((task, rest))
}

/// "Midterm 1" in "Midterm 1 - chapters 1 to 4". `None` for "Midterm review".
fn test_name(text: &str) -> Option<&str> {
    static TEST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*(?P<name>(?:(?:term )?test|quiz|mid-?term(?: exam| test)?|(?:final )?exam)(?:\s*#?\s*\d+)?)\s*(?:[:,–-](?P<rest>.*))?$")
            .unwrap()
    });
    let found = TEST.captures(text)?;
    let rest = found.name("rest").map_or("", |m| m.as_str()).to_lowercase();
    let other = ["review", "prep", "solution", "return", "practice", "no "];
    (!other.iter().any(|w| rest.contains(w))).then(|| found.name("name").unwrap().as_str())
}

fn day_of(d: &Deadline) -> Option<NaiveDate> {
    d.due_at.map(|at| at.with_timezone(&Toronto).date_naive())
}

fn is_test(title: &str) -> bool {
    let title = title.to_lowercase();
    ["test", "exam", "midterm", "mid-term"]
        .iter()
        .any(|w| title.contains(w))
}

/// Whether a lower-case line is about the item with this title.
fn is_about(line: &str, title: &str) -> bool {
    if is_test(line) && is_test(title) {
        return true;
    }
    let title = title.to_lowercase();
    let split = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (line, title) = (split(line), split(&title));
    let (numbers, words): (Vec<_>, Vec<_>) = title.iter().partition(|w| w.starts_with(|c: char| c.is_ascii_digit()));
    let shared = |list: &[&String]| list.iter().any(|w| line.contains(w));
    (words.is_empty() || shared(&words)) && (numbers.is_empty() || shared(&numbers))
}

fn shorten(line: String, most: usize) -> String {
    match line.char_indices().nth(most) {
        Some((end, _)) => format!("{}...", line[..end].trim_end()),
        None => line,
    }
}

const MONTH: &str = "(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?\
    |aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)";

/// The ways to write a date, all in lower case.
pub(crate) static DATES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        r"\b(?P<y>\d{4})-(?P<n>\d{1,2})-(?P<d>\d{1,2})\b".to_owned(),
        format!(r"\b(?P<d>\d{{1,2}})(?:\s?(?:st|nd|rd|th))?\s+(?P<m>{MONTH})\b\.?(?:,?\s+(?P<y>\d{{4}})\b)?"),
        format!(r"\b(?P<m>{MONTH})\.?\s*(?P<d>\d{{1,2}})(?:\s?(?:st|nd|rd|th))?\b(?:,?\s+(?P<y>\d{{4}})\b)?"),
    ]
    .map(|r| Regex::new(&r).unwrap())
});

pub(crate) static ANY_DATE: LazyLock<Regex> = LazyLock::new(|| {
    let day = r"\d{1,2}(?:\s?(?:st|nd|rd|th))?";
    let year = r"(?:,?\s+\d{4}\b)?";
    Regex::new(&format!(
        r"\b(?:\d{{4}}-\d{{1,2}}-\d{{1,2}}|{MONTH}\.?\s*{day}\b{year}|{day}\s+{MONTH}\b{year})"
    ))
    .unwrap()
});

/// The day a match of `DATES` names. Without a year, only a month of the
/// semester will do. In others the year would be a guess.
pub(crate) fn named_day(found: &Captures, year: i32, months: &RangeInclusive<u32>) -> Option<NaiveDate> {
    let number = |name| found.name(name).and_then(|m| m.as_str().parse::<u32>().ok());
    let month = match found.name("m") {
        Some(m) => {
            let names = "jan feb mar apr may jun jul aug sep oct nov dec";
            names.split(' ').position(|n| m.as_str().starts_with(n))? as u32 + 1
        }
        None => number("n")?,
    };
    let year = match number("y") {
        Some(y) => y as i32,
        None if months.contains(&month) => year,
        None => return None,
    };
    NaiveDate::from_ymd_opt(year, month, number("d")?)
}

/// The start of the name of something a student hands in or writes.
pub(crate) const TASK: &str = "(?:assignment|asn|project|quiz|lab|test|mid-?term|final|exam|milestone\
    |deliverable|essay|report|presentation|homework|problem set|paper|reflection)s?\
    (?: (?:exam|test|report|presentation|project|essay|paper))?";

fn is_task(name: &str) -> bool {
    static START: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i)^{TASK}\b")).unwrap());
    START.is_match(name)
}

struct Reader<'a> {
    course: &'a str,
    term: &'a str,
    year: i32,
    /// Months that belong to the term. In others the year would be a guess.
    months: RangeInclusive<u32>,
}

struct When {
    due_at: DateTime<Utc>,
    all_day: bool,
    /// The words say more than `due_at` does, such as a time that could mean
    /// morning or evening.
    partly: bool,
}

impl Reader<'_> {
    fn row(&self, table: &Table, cells: &[Cell]) -> Vec<Deadline> {
        let text = |column: usize| cells.get(column).map(|c| c.join(" ")).unwrap_or_default();
        let mut name = text(table.name);
        if name.is_empty() || (cells.len() > 1 && name == text(table.date)) {
            // Nothing, or one cell across the table, which is a heading.
            return vec![];
        }
        if name.chars().all(|c| c.is_ascii_digit()) {
            // "1" under the heading "Assignments".
            name = format!("{} {name}", singular(&table.header[table.name].join(" ")));
        }
        if table.mixed && !is_task(&name) {
            return vec![];
        }
        let name = shorten(name, 100);
        if cells.len() != table.header.len() {
            // The columns can't be trusted.
            let rest = cells[1..].iter().flatten().cloned().collect::<Vec<_>>().join(" ");
            return vec![self.item(name, None, Some(rest), None)];
        }
        let weight = table.weight.and_then(|w| weight_text(&text(w)));
        let mut items = self.dates(name, &cells[table.date], weight);
        if table.kind == Kind::Due {
            // The marks table already has whatever is not scheduled yet.
            items.retain(|d| {
                let text = d.date_text.as_deref().unwrap_or_default();
                d.due_at.is_some() || text.contains(|c: char| c.is_ascii_digit())
            });
        }
        let heading = table.header[table.date].join(" ");
        if heading.to_lowercase().contains("tentative") {
            for d in items.iter_mut().filter(|d| d.due_at.is_some()) {
                d.date_text = Some(format!("{heading}: {}", text(table.date)));
            }
        }
        items
    }

    /// Everything one row gives, in any table but the class times.
    fn whole_row(&self, table: &Table, row: &[Cell]) -> Vec<Deadline> {
        if table.kind != Kind::Other {
            // The heading is not a row.
            return if row == table.header.as_slice() {
                vec![]
            } else {
                self.row(table, row)
            };
        }
        let mut found = self.plan_row(table, row);
        let cells = row.iter().flatten().filter_map(|l| self.line(l));
        for d in cells {
            if !found.iter().any(|f| normal_title(&f.title) == normal_title(&d.title)) {
                found.push(d);
            }
        }
        found
    }

    /// The deadlines in one date cell.
    fn dates(&self, name: String, cell: &[String], weight: Option<String>) -> Vec<Deadline> {
        let (mut dated, mut other) = (vec![], vec![]);
        let mut opens = vec![];
        for line in cell {
            let (label, rest) = split_label(line);
            if let Some(when) = self.when(rest) {
                let first = label.unwrap_or_default().to_lowercase();
                if ["available", "opens", "open", "starts", "start", "released"].contains(&first.as_str()) {
                    opens.push(line.as_str());
                } else {
                    dated.push((label, when, line));
                }
            } else if let Some((label, when)) = self.labelled_date(line) {
                dated.push((Some(label), when, line));
            } else if let Some(when) = self.due_sentence(line) {
                dated.push((None, When { partly: true, ..when }, line));
            } else {
                other.push(line.as_str());
            }
        }
        if dated.is_empty() {
            other.extend(opens);
        }
        let other = Some(other.join(" ")).filter(|t| !t.is_empty());
        if dated.is_empty() {
            let all_term = other.as_deref().is_some_and(|t| {
                let t = t.to_lowercase();
                ["throughout", "ongoing", "all term"].iter().any(|w| t.starts_with(w))
            });
            return if all_term {
                vec![]
            } else {
                vec![self.item(name, None, other, weight)]
            };
        }

        let shared = if dated.len() > 1 {
            format!(", shared by {name}")
        } else {
            String::new()
        };
        let weight = weight.map(|w| w + &shared);
        let count = dated.len();
        let mut items: Vec<_> = dated
            .into_iter()
            .enumerate()
            .map(|(i, (label, when, line))| {
                let title = match label {
                    Some(label) => labelled(&name, label),
                    None if count > 1 => format!("{name} ({} of {count})", i + 1),
                    None => name.clone(),
                };
                let text = when.partly.then(|| line.clone());
                self.item(title, Some(when), text, weight.clone())
            })
            .collect();
        if other.is_some() {
            // Two items with one title could not be told apart later.
            match items.iter_mut().find(|d| d.title == name) {
                Some(item) => item.date_text = other,
                None => items.push(self.item(name, None, other, None)),
            }
        }
        items
    }

    fn item(&self, title: String, when: Option<When>, date_text: Option<String>, weight: Option<String>) -> Deadline {
        Deadline {
            source: Source::Outline,
            // Not the date, so that a moved date is still the same item.
            source_id: format!("{}/{title}", self.term),
            course: self.course.to_owned(),
            title,
            due_at: when.as_ref().map(|w| w.due_at),
            all_day: when.is_some_and(|w| w.all_day),
            closes_at: None,
            weight,
            date_text,
            sitting: None,
        }
    }

    /// Reads "Assignment #1 due Sunday Sept 20" from a list.
    fn line(&self, line: &str) -> Option<Deadline> {
        let (label, when) = self.labelled_date(line)?;
        let text = when.partly.then(|| line.to_owned());
        Some(self.item(label.to_owned(), Some(when), text, None))
    }

    /// Splits a line into the name of a task and its date, if it holds nothing
    /// else.
    fn labelled_date<'l>(&self, line: &'l str) -> Option<(&'l str, When)> {
        let line = line.trim_start_matches(|c: char| !c.is_alphanumeric());
        if let Some(found) = self.date_first(line) {
            return Some(found);
        }
        if line.len() > 150 || !is_task(line) {
            return None;
        }
        line.match_indices(' ').find_map(|(i, _)| {
            let label = line[..i].trim_end_matches([' ', ':', ',', '-', '–', '(']);
            static ONLY: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(&format!(r"(?i)^{TASK}\s*#?\s*\d*[a-z]?$")).unwrap());
            let when = ONLY.is_match(label).then(|| self.when(&line[i..]))??;
            Some((label, when))
        })
    }

    /// Splits "Oct 7: Midterm" or "Sept 16 - Assignment 1 due".
    fn date_first<'l>(&self, line: &'l str) -> Option<(&'l str, When)> {
        [": ", " - ", " – ", " — "].iter().find_map(|mark| {
            let (day, task) = line.split_once(mark)?;
            let when = self.when(day)?;
            match due_part(task) {
                Some((title, "")) => Some((title, when)),
                Some(_) => None,
                None => test_name(task).map(|title| (title, when)),
            }
        })
    }

    /// The tests and due work in one row of a class plan. If the row is about a
    /// week, they have no date, only the row's words.
    fn plan_row(&self, table: &Table, row: &[Cell]) -> Vec<Deadline> {
        static WEEK: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)^\s*(?:week|wk)\b\.?(?:\s*\d+\s*[:,-]?)?").unwrap());
        let whole = row_text(row);
        let texts: Vec<String> = row.iter().map(|c| c.join(" ")).collect();
        let heads = table.header.iter().any(|h| WEEK.is_match(&h.join(" ")));
        if !heads && !texts.iter().any(|t| WEEK.is_match(t)) && !ANY_DATE.is_match(&whole.to_lowercase()) {
            return vec![];
        }
        let day = texts.iter().enumerate().find_map(|(i, t)| {
            let when = self.when(&WEEK.replace(t, "")).filter(|_| table.due != Some(i))?;
            Some((i, when.due_at.with_timezone(&Toronto).date_naive()))
        });
        let on_day = || {
            let start = day?.1.and_time(NaiveTime::MIN).and_local_timezone(Toronto).single()?;
            Some(When {
                due_at: start.with_timezone(&Utc),
                all_day: true,
                partly: true,
            })
        };

        let mut found: Vec<Deadline> = vec![];
        let mut push = |title: &str, when: Option<When>| {
            let text = when
                .as_ref()
                .is_none_or(|w| w.partly)
                .then(|| shorten(whole.clone(), 200));
            let item = self.item(title.to_owned(), when, text, None);
            // A joined cell is read once for each column.
            if !found.contains(&item) {
                found.push(item);
            }
        };
        for (i, cell) in row.iter().enumerate().filter(|(i, _)| day.is_none_or(|(d, _)| d != *i)) {
            if table.due == Some(i) {
                for task in cell.iter().flat_map(|l| l.split(';')).map(str::trim) {
                    let dated = task.match_indices(' ').find_map(|(at, _)| {
                        let title = task[..at].trim_end_matches([' ', ':', ',', '-', '–', '(']);
                        let when = self.when(&task[at..])?;
                        (!title.is_empty()).then_some((title, when))
                    });
                    let nothing = ["none", "n/a", "na", "tba", "tbd", "nothing", "no"];
                    let first = task.split_whitespace().next().unwrap_or_default().to_lowercase();
                    if let Some((title, when)) = dated {
                        push(title, Some(when));
                    } else if let Some((title, rest)) = due_part(task) {
                        push(title, on_day().filter(|_| rest.is_empty()));
                    } else if task.len() <= 100
                        && task.contains(char::is_alphabetic)
                        && !nothing.contains(&first.as_str())
                    {
                        push(task, on_day());
                    }
                }
                continue;
            }
            let mut before = "";
            for part in cell.iter().flat_map(|l| l.split(';')).flat_map(brackets) {
                let name = std::mem::replace(&mut before, part.trim());
                let own_date = part
                    .trim_start()
                    .to_lowercase()
                    .starts_with("due")
                    .then(|| self.when(part));
                if let Some(Some(when)) = own_date {
                    // "Team contract (Due Oct 2)"
                    if (1..=60).contains(&name.len()) {
                        push(name, Some(when));
                    }
                } else if let Some((title, rest)) = due_part(part) {
                    let when = if rest.is_empty() { on_day() } else { self.when(rest) };
                    push(title, when);
                } else if let Some(title) = test_name(part) {
                    push(title, on_day());
                }
            }
        }
        found
    }

    /// Reads "Slides are due in class by the end of Oct 6. Talks are later."
    /// `None` unless exactly one sentence gives a due date.
    fn due_sentence(&self, line: &str) -> Option<When> {
        static DUE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bdue\b").unwrap());
        static UNSAFE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?i)\b(not|no longer|before|after|weeks?|days?|hours?|later|until|prior|following|if|or|was|were)\b",
            )
            .unwrap()
        });
        static STOP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.\s+[A-Z]|\.$").unwrap());
        let mut sentences = vec![];
        let mut start = 0;
        for stop in STOP.find_iter(line) {
            sentences.push(&line[start..stop.start()]);
            start = stop.end() - usize::from(stop.len() > 1);
        }
        sentences.push(&line[start..]);
        let mut found = sentences.into_iter().filter_map(|sentence| {
            let after = &sentence[DUE.find(sentence)?.end()..];
            if UNSAFE.is_match(sentence) {
                return None;
            }
            let from = |word: &str| after.find(word).map(|i| &after[i..]);
            self.when(after)
                .or_else(|| self.when(from(" by ")?))
                .or_else(|| self.when(from(" on ")?))
        });
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }

    /// The tests in the class schedule, marked [TST]. Sections that write at
    /// different times give only the day.
    fn test_times(&self, table: &Table) -> Vec<Deadline> {
        let mut days: BTreeMap<NaiveDate, Vec<(When, String)>> = BTreeMap::new();
        for row in &table.rows {
            let [section, meets, time, ..] = &row.iter().map(|c| c.join(" ")).collect::<Vec<_>>()[..] else {
                continue;
            };
            // "Sep 9 - Dec 8" is every week, not a test.
            static WEEKLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d\s*[-–]\s*[A-Z]").unwrap());
            if !section.contains("[TST]") || WEEKLY.is_match(meets) {
                continue;
            }
            for date in ANY_DATE.find_iter(&meets.to_lowercase()) {
                let text = format!("{} {time}", date.as_str());
                if let Some(when) = self.when(&text) {
                    let day = when.due_at.with_timezone(&Toronto).date_naive();
                    days.entry(day)
                        .or_default()
                        .push((when, format!("{section} {meets} {time}")));
                }
            }
        }
        let title = "Test in the class schedule";
        days.into_iter()
            .filter_map(|(day, mut tests)| {
                if tests.iter().all(|(w, _)| w.due_at == tests[0].0.due_at) {
                    return Some(self.item(title.into(), Some(tests.remove(0).0), None, None));
                }
                let due_at = day.and_time(NaiveTime::MIN).and_local_timezone(Toronto).single()?;
                let when = When {
                    due_at: due_at.with_timezone(&Utc),
                    all_day: true,
                    partly: true,
                };
                let text: Vec<_> = tests.into_iter().map(|(_, t)| t).collect();
                Some(self.item(title.into(), Some(when), Some(text.join("; ")), None))
            })
            .collect()
    }

    /// Whether a lower-case line has a day that no item about the same thing
    /// is on. `None` if it has no day in the term.
    fn uncovered_day(&self, lower: &str, items: &[Deadline]) -> Option<bool> {
        let days: Vec<_> = ANY_DATE
            .find_iter(lower)
            .filter_map(|date| self.when(date.as_str()))
            .map(|w| w.due_at.with_timezone(&Toronto).date_naive())
            .collect();
        let covered = |day| {
            items
                .iter()
                .any(|d| day_of(d) == Some(day) && is_about(lower, &d.title))
        };
        (!days.is_empty()).then(|| days.iter().any(|&day| !covered(day)))
    }

    /// Whether a line seems to say when something is due, but no item says so.
    /// Showing a line too many is better than hiding a deadline.
    fn is_missed(&self, line: &str, items: &[Deadline]) -> bool {
        static ABOUT: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"\b(?:due|deadlines?|submi\w+|hand(?:ed)? in|mid-?terms?|exams?|tests?|quiz(?:zes)?|assignments?|homeworks?|labs?|projects?|essays?|reports?|papers?|presentations?|reflections?|deliverables?|milestones?|problem sets?)\b",
            )
            .unwrap()
        });
        static DUE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\b(?:due|deadlines?|submit(?:ted)?|hand(?:ed)? in)\b").unwrap());
        // Too vague, or too easy to misread, to become a date.
        static LOOSE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\bweeks? (?:of )?\d|\b(?:every|each|on) (?:mon|tues|wednes|thurs|fri|satur|sun)day|\b(?:mon|tues|wednes|thurs|fri|satur|sun)days\b").unwrap()
        });
        static SLASHED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})/(\d{1,2})\b").unwrap());

        let lower = line.to_lowercase();
        if !ABOUT.is_match(&lower) {
            return false;
        }
        if let Some(uncovered) = self.uncovered_day(&lower, items) {
            return uncovered;
        }
        let slashed = SLASHED.captures_iter(&lower).any(|c| {
            let number = |i: usize| c[i].parse::<u32>().unwrap_or(0);
            let is_date = |month, day| self.months.contains(&month) && (1..=31).contains(&day);
            is_date(number(1), number(2)) || is_date(number(2), number(1))
        });
        DUE.is_match(&lower)
            && (slashed || LOOSE.is_match(&lower))
            && !items.iter().any(|d| {
                d.date_text
                    .as_ref()
                    .is_some_and(|t| t.contains(line) || line.contains(t.as_str()))
            })
    }

    /// Reads a line such as "Tue 6 Oct 6:00 PM - 7:15 PM". `None` if any part
    /// of it is not understood, because that part may change its meaning.
    fn when(&self, line: &str) -> Option<When> {
        static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\b(mon|tues?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:day)?\b\.?").unwrap()
        });

        // Wording that doesn't change the date.
        static ASIDE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\bno late\b|\blast day of class(?:es)?\b|\b\d+[ -]?min(?:ute)?s?\b").unwrap()
        });
        let line = line.to_lowercase().replace("a.m.", "am").replace("p.m.", "pm");
        let line = ASIDE.replace_all(&line, " ");
        let mut line = line.replace(['–', '—'], "-").replace(['(', ')'], " ");
        let found = DATES.iter().find_map(|r| r.captures(&line))?;
        let day = named_day(&found, self.year, &self.months)?;
        let year = day.year();
        let names_year = found.name("y").is_some();
        let range = found.get(0)?.range();
        line.replace_range(range, " ");

        if let Some(found) = WEEKDAY.captures(&line) {
            if !day.format("%a").to_string().to_lowercase().starts_with(&found[1][..3]) {
                return None;
            }
            let range = found.get(0)?.range();
            line.replace_range(range, " ");
        }

        if !names_year {
            // "Oct 6 (Tue) 2026"
            line = line.replacen(&year.to_string(), " ", 1);
        }

        let time = take_time(&mut line);
        let known = [
            "at", "by", "due", "on", "in", "class", "during", "lecture", "tutorial", "et", "est", "edt", "from", "the",
            "end", "of", "tba", "tbd",
        ];
        let mut rest = line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
        if !rest.all(|w| known.contains(&w)) {
            return None;
        }
        let clock = time.flatten();
        let local = day.and_time(clock.unwrap_or(NaiveTime::MIN));
        Some(When {
            due_at: local.and_local_timezone(Toronto).single()?.with_timezone(&Utc),
            all_day: clock.is_none(),
            partly: time == Some(None),
        })
    }
}

/// Removes the first time or range of times from `line`. Gives the start, or
/// `Some(None)` if it could mean two different times.
pub(crate) fn take_time(line: &mut String) -> Option<Option<NaiveTime>> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        let one = |n| format!(r"(?P<h{n}>\d{{1,2}})(?::(?P<m{n}>\d{{2}}))?\s*(?P<p{n}>am|pm)?");
        Regex::new(&format!(
            r"\b(?:noon|midnight|{}(?:\s*(?:-|to)\s*{})?)\b",
            one(1),
            one(2)
        ))
        .unwrap()
    });
    // A bare number, as in "Oct 5-9", is not a time.
    let found = TIME
        .captures_iter(line)
        .find(|c| c.name("h1").is_none() || ["m1", "p1", "m2", "p2"].iter().any(|n| c.name(n).is_some()))?;
    let part = |name: &str| found.name(name).map(|m| m.as_str());
    let number = |name| part(name).and_then(|n| n.parse::<u32>().ok());
    let minutes = number("m1").unwrap_or(0);
    let start = match (number("h1"), part("p1")) {
        (None, _) if found[0].contains("noon") => NaiveTime::from_hms_opt(12, 0, 0),
        // The start of the day, or the end?
        (None, _) => None,
        (Some(h), Some(half)) => twelve_hour(h, minutes, half),
        (Some(h), None) if h == 0 || h > 12 => NaiveTime::from_hms_opt(h, minutes, 0),
        // "6-7:15pm" starts at 6 pm, but "11:30-1pm" doesn't start at 11:30 pm.
        (Some(h), None) => part("p2").and_then(|half| {
            let start = twelve_hour(h, minutes, half)?;
            let end = twelve_hour(number("h2")?, number("m2").unwrap_or(0), half)?;
            (start < end).then_some(start)
        }),
    };
    let range = found.get(0)?.range();
    line.replace_range(range, " ");
    Some(start)
}

fn twelve_hour(hour: u32, minutes: u32, half: &str) -> Option<NaiveTime> {
    if !(1..=12).contains(&hour) {
        return None;
    }
    NaiveTime::from_hms_opt(hour % 12 + if half == "pm" { 12 } else { 0 }, minutes, 0)
}

/// Splits "A01: Tue 22 Sep" into its label and the rest.
fn split_label(line: &str) -> (Option<&str>, &str) {
    match line.split_once(": ") {
        Some((label, rest)) if ["due", "date", "due date", "deadline"].contains(&label.to_lowercase().as_str()) => {
            (None, rest)
        }
        Some((label, rest)) => (Some(label.trim()), rest),
        None => (None, line),
    }
}

fn singular(word: &str) -> String {
    match word.strip_suffix("zzes") {
        Some(stem) => format!("{stem}z"),
        None if word.ends_with("ss") => word.to_owned(),
        None => word.strip_suffix('s').unwrap_or(word).to_owned(),
    }
}

/// "A01" in the row "Assignments #1-5" is "Assignment 1".
fn labelled(row: &str, label: &str) -> String {
    static SHORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([A-Za-z]+)\s*#?\s*0*(\d+)$").unwrap());
    if let Some(short) = SHORT.captures(label) {
        let starts = |w: &&str| w.to_lowercase().starts_with(&short[1].to_lowercase());
        if let Some(word) = row.split(|c: char| !c.is_alphabetic()).find(starts) {
            return format!("{} {}", singular(word), &short[2]);
        }
    }
    format!("{row}: {label}")
}

/// Adds the "%" that the column heading gives. Other wording stays as it is.
fn weight_text(cell: &str) -> Option<String> {
    static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+(?:\.\d+)?)\s*%?\s*(\([^()\d]*\))?$").unwrap());
    let parts: Option<Vec<String>> = cell
        .split('+')
        .map(|p| {
            let found = PART.captures(p.trim())?;
            let note = found.get(2).map(|m| format!(" {}", m.as_str())).unwrap_or_default();
            Some(format!("{}%{note}", &found[1]))
        })
        .collect();
    Some(parts.map_or_else(|| cell.to_owned(), |p| p.join(" + "))).filter(|w| !w.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::testing::at;

    const PAGE: &str = include_str!("../../fixtures/outline.html");

    fn items() -> Vec<Deadline> {
        parse_outline(PAGE).unwrap().items
    }

    fn named(title: &str) -> Deadline {
        items()
            .into_iter()
            .find(|d| d.title == title)
            .unwrap_or_else(|| panic!("no {title}"))
    }

    /// The item for a table row whose date cell is `cell`.
    fn dated(cell: &str) -> Deadline {
        let page = PAGE.replace("Tue 6 Oct 6:00 PM - 7:15 PM", cell);
        let all = parse_outline(&page).unwrap().items;
        all.into_iter().find(|d| d.title == "Midterm Exam 1").unwrap()
    }

    #[test]
    fn reads_course_term_and_mark_breakdown() {
        let o = parse_outline(PAGE).unwrap();
        assert_eq!((o.courses, o.term.as_str()), (vec!["CS 136".to_owned()], "Fall 2026"));
        let midterm = named("Midterm Exam 1");
        assert_eq!(midterm.source, Source::Outline);
        assert_eq!(midterm.course, "CS 136");
        assert_eq!(midterm.weight.as_deref(), Some("18% (in-person)"));
        assert_eq!((midterm.due_at, midterm.all_day), (at("2026-10-06T22:00:00Z"), false));
    }

    #[test]
    fn each_date_in_a_row_is_its_own_deadline() {
        let found: Vec<_> = items().into_iter().map(|d| (d.title, d.due_at)).take(5).collect();
        assert_eq!(
            found,
            [
                ("Asn#0".to_owned(), at("2026-09-16T01:00:00Z")),
                ("Assignment 1".to_owned(), at("2026-09-23T01:00:00Z")),
                ("Assignment 2".to_owned(), at("2026-09-30T01:00:00Z")),
                // After the clocks go back.
                ("Assignment 3".to_owned(), at("2026-11-04T02:00:00Z")),
                ("Project 1".to_owned(), at("2026-11-25T02:00:00Z")),
            ]
        );
        assert_eq!(
            named("Assignment 2").weight.as_deref(),
            Some("8% (remote), shared by Assignments #1-3")
        );
        assert_eq!(
            named("Project 1").weight.as_deref(),
            Some("4% (remote) + 4% (in-person)")
        );
    }

    #[test]
    fn unlabelled_dates_in_one_row_are_numbered() {
        let page = PAGE.replace("A01: ", "").replace("A02: ", "").replace("A03: ", "");
        let titles: Vec<_> = parse_outline(&page)
            .unwrap()
            .items
            .into_iter()
            .map(|d| d.title)
            .collect();
        assert_eq!(titles[1..3], ["Assignments #1-3 (1 of 3)", "Assignments #1-3 (2 of 3)"]);
    }

    #[test]
    fn item_without_date_is_null() {
        let last = named("Final Exam");
        assert_eq!(last.due_at, None);
        assert_eq!(last.date_text.as_deref(), Some("To be determined by the RO"));
        let talk = named("Projects (1)");
        assert_eq!(talk.due_at, None);
        assert_eq!(
            talk.date_text.as_deref(),
            Some("Presentation scheduled between Nov 16-27.")
        );
    }

    #[test]
    fn participation_all_term_is_not_a_deadline() {
        assert!(items().iter().all(|d| d.title != "Participation"));
    }

    #[test]
    fn vague_date_is_not_guessed() {
        for cell in [
            "Week 6",
            "Week of Oct 5",
            "Before Oct 6",
            "Oct 6 or Oct 8",
            "Oct 5-9",
            "Tentatively Oct 6",
            "10/6",
            "Every Tuesday",
            // 6 October 2026 is a Tuesday, so one of the two is a typo.
            "Mon 6 Oct",
            // Not in a Fall term, so the year is unclear.
            "Mar 6",
            "Oct 32",
        ] {
            let d = dated(cell);
            assert_eq!((d.due_at, d.date_text.as_deref()), (None, Some(cell)));
        }
    }

    #[test]
    fn common_ways_to_write_a_date_are_read() {
        for cell in [
            "Tuesday, October 6 at 6pm",
            "Oct. 6th, 18:00",
            "Due Oct 6, 2026 @ 6:00 p.m. ET",
            "6 Oct 6-7:15pm",
            "2026-10-06 18:00",
            "Tue Oct 6 (6:00pm)",
        ] {
            let d = dated(cell);
            assert_eq!((d.due_at, d.all_day), (at("2026-10-06T22:00:00Z"), false), "{cell}");
        }
    }

    #[test]
    fn a_clear_day_with_an_unclear_time_is_a_day() {
        for cell in [
            "Oct 6",
            "Oct 6, in class",
            "Oct 6 at 7:00",
            "Oct 6 at midnight",
            "Oct 6, 11:30-1pm",
        ] {
            let d = dated(cell);
            assert_eq!((d.due_at, d.all_day), (at("2026-10-06T04:00:00Z"), true), "{cell}");
        }
        assert_eq!(dated("Oct 6 at 7:00").date_text.as_deref(), Some("Oct 6 at 7:00"));
        assert_eq!(dated("Oct 6").date_text, None);
    }

    #[test]
    fn ids_stay_the_same_when_a_date_moves() {
        let id = |cell| dated(cell).source_id;
        assert_eq!(id("Oct 6"), id("Oct 8"));
        let ids: std::collections::HashSet<_> = items().into_iter().map(|d| d.source_id).collect();
        assert_eq!(ids.len(), items().len());
    }

    #[test]
    fn other_pages_are_an_error_not_an_empty_outline() {
        assert_eq!(parse_outline("<p>Hello"), Err(OutlineProblem::NotAnOutline));
        assert_eq!(parse_outline(&page("<p>Welcome</p>")), Err(OutlineProblem::NoDates));
    }

    // The layouts below were all seen on real outlines. The content is made up.

    /// A Fall 2026 outline with this body.
    fn page(body: &str) -> String {
        format!(r#"<span class="outline-courses">CS 136</span><span class="outline-term">Fall 2026</span>{body}"#)
    }

    /// "a | b" on each line, the first being the heading.
    fn table(rows: &str) -> String {
        let rows = rows.lines().map(|r| {
            let cells = r
                .split('|')
                .map(|c| format!("<td>{}</td>", c.trim().replace(" / ", "<br>")));
            format!("<tr>{}</tr>", cells.collect::<String>())
        });
        format!("<table>{}</table>", rows.collect::<String>())
    }

    /// Each item as "title = day time", in Toronto.
    fn read(body: &str) -> Vec<String> {
        let show = |d: &Deadline| match d.due_at {
            None => format!("{} = ?", d.title),
            Some(at) => {
                let format = if d.all_day { "%b %-d" } else { "%b %-d %H:%M" };
                format!("{} = {}", d.title, at.with_timezone(&Toronto).format(format))
            }
        };
        parse_outline(&page(body)).unwrap().items.iter().map(show).collect()
    }

    const MARKS: &str = "Component / Activity | Date or Due Date | Location | Weight (%)\n";

    #[test]
    fn dates_in_another_table_fill_the_marks_table() {
        let plan = table(
            "Assignments | Tentative Due Date\n1 | Sep. 16 (Wed.)\n2 | Sep. 30 (Wed.)\nThanksgiving Oct. 12 |\n\
             3 | Oct. 21 (Wed.) NO LATE\nMidterm | Oct. 28 (Wed.) 2026 @ 19:00-21:00 in TBA\nFinal | Registrar Scheduled",
        );
        let marks = table(&format!(
            "{MARKS}Assignments 1-2, 7% each | | | 14\nAssignment 3 (groups of 2) | | | 15\nMidterm | | | 20\nFinal | | | 51"
        ));
        let body = plan + &marks;
        assert_eq!(
            read(&body),
            [
                "Midterm = Oct 28 19:00",
                "Final = ?",
                "Assignment 1 = Sep 16",
                "Assignment 2 = Sep 30",
                "Assignment 3 = Oct 21",
            ]
        );
        let items = parse_outline(&page(&body)).unwrap().items;
        let weights: Vec<_> = items.iter().map(|d| d.weight.as_deref().unwrap()).collect();
        let shared = "14%, shared by Assignments 1-2, 7% each";
        assert_eq!(weights, ["20%", "51%", shared, shared, "15%"]);
        assert_eq!(
            items[2].date_text.as_deref(),
            Some("Tentative Due Date: Sep. 16 (Wed.)")
        );
    }

    #[test]
    fn a_table_of_deadlines_without_marks_is_read() {
        assert_eq!(
            read(&table(
                "Deliverable | Description | Due date\n\
                 Abstract | Write it | Due by the end of September 10 (Thu)\n\
                 Check-in | Meet | The meetings will take place on September 17 (Thu). Sign up first.\n\
                 Results | Slides | Slides are due in course gitlab by the end of September 23 (Wed). Presentations will run on September 24 (Thu).\n\
                 Review | Read | Due one week after the talk on October 1.\n\
                 Removed | |"
            )),
            ["Abstract = Sep 10", "Check-in = ?", "Results = Sep 23", "Review = ?"]
        );
    }

    #[test]
    fn a_weekly_chart_with_joined_cells_is_read() {
        let chart = "<table><tr><th>Week (2026)<th>Activity description<th>Deadline(^)<th>Value</tr>
            <tr><td rowspan=2>Week 3<td>Join a group<td>Wed Sep 23<td>0%</tr>
            <tr><td>Sign the form<td>All groups: Sun Sep 27<td>3%</tr>
            <tr><td>Week 5<td>Deliverable 1<td>Grp 1-20: Tue Oct 6<br>Grp 21-40: Thur Oct 8<td>8%</tr>
            <tr><td colspan=4>Reading week, Oct 10-18</tr>
            <tr><td>Week 7<td>Midterm test<td>Date and time TBD<td>20%</tr>
            <tr><td><td><td>TOTAL:<td>100%</tr></table>";
        assert_eq!(
            read(chart),
            [
                "Join a group = Sep 23",
                "Sign the form: All groups = Sep 27",
                "Deliverable 1: Grp 1-20 = Oct 6",
                "Deliverable 1: Grp 21-40 = Oct 8",
            ]
        );
    }

    #[test]
    fn dates_in_lists_and_other_cells_are_read() {
        let body = "<ul><li>Assignment #1 due Sunday Sept 20</li><li>Quiz #1 Friday Sept 18</li>
            <li>Assignment #2 due Sunday Nov15</li><li>Test 1 covers everything up to Oct 5</li>
            <li>Assignment 3 released Oct 5</li></ul>"
            .to_owned()
            + &table("Week | Notes\nWeek 7 | No tutorials / Midterm: Thursday, October 22, 4:30 - 6:20 pm")
            + &table(&format!(
                "{MARKS}Midterm Exam | Thursday, October 22, 4:30 - 6:20 pm | | 33%"
            ));
        assert_eq!(
            read(&body),
            [
                "Midterm Exam = Oct 22 16:30",
                "Assignment #1 = Sep 20",
                "Quiz #1 = Sep 18",
                "Assignment #2 = Nov 15",
            ]
        );
    }

    #[test]
    fn more_wording_in_a_date_cell_is_understood() {
        let marks = table(&format!(
            "{MARKS}Mid-term | Friday, October 23 2:40 - 4:10 (90 minutes) | | 1\n\
             Projects | Projects are due on Tuesday at 10:00 pm: / Project 1 September 29 / Project 2 October 20 (last day of classes) | | 1\n\
             Podcast | Available: Tuesday, October 20, 2026 at 12:01 AM / Due: Tuesday, October 20, 2026 at 11:59 PM | | 1"
        ));
        assert_eq!(
            read(&marks),
            [
                "Mid-term = Oct 23",
                "Project 1 = Sep 29",
                "Project 2 = Oct 20",
                "Projects = ?",
                "Podcast = Oct 20 23:59",
            ]
        );
    }

    #[test]
    fn test_times_in_the_class_schedule_are_read() {
        let schedule = "Course | Meet Days | Meet Time\n\
            CS 136 001 [LEC] | Mondays - Mondays Sep 9 - Oct 20, Oct 28 - Dec 8 | 09:30AM - 10:20AM\n\
            CS 136 201 [TST] | Tuesday - Tuesday Oct 27 | 04:30PM - 06:20PM";
        assert_eq!(read(&table(schedule)), ["Test in the class schedule = Oct 27 16:30"]);
        let known = table(schedule) + &table(&format!("{MARKS}Midterm | Oct 27 at 7pm | | 20"));
        assert_eq!(read(&known), ["Midterm = Oct 27 19:00"], "listed once");
    }

    #[test]
    fn a_class_plan_with_a_day_on_each_row_is_read() {
        let plan = table(
            "Week | Date | Topic\n\
             1 | September 9 | Introduction\n\
             2 | September 16 | Logic (Assignment 1 due)\n\
             3 | September 23 | Quiz 1 / Sets; Assignment 2 released\n\
             4 | September 30 | Midterm review\n\
             5 | October 7 | Midterm 1 - chapters 1 to 4\n\
             6 | October 21 | Graphs (Reading response is due by the end of the Friday)\n\
             7 | October 28 | No quiz this week\n\
             8 | November 4 | Trees, Essay due Nov 6",
        );
        assert_eq!(
            read(&plan),
            [
                "Assignment 1 = Sep 16",
                "Quiz 1 = Sep 23",
                "Midterm 1 = Oct 7",
                "Reading response = ?",
                "Essay = Nov 6",
            ]
        );
        let items = parse_outline(&page(&plan)).unwrap().items;
        let text = |i: usize| items[i].date_text.as_deref().unwrap();
        assert_eq!(text(0), "2, September 16, Logic (Assignment 1 due)");
        assert!(text(3).ends_with("(Reading response is due by the end of the Friday)"));
    }

    #[test]
    fn a_class_plan_by_week_gives_the_week_not_a_day() {
        let plan = table(
            "Week | Topic | Due\n\
             Week 1 (Sep 9-11) | Introduction | -\n\
             Week 2 (Sep 14-18) | Logic | Assignment 1\n\
             Week 3 (Sep 21-25) | Sets | Problem set (Fri Sep 25)\n\
             Week 4: September 28 - October 2 | Test 1 | None",
        );
        assert_eq!(read(&plan), ["Problem set = Sep 25", "Assignment 1 = ?", "Test 1 = ?"]);
        let items = parse_outline(&page(&plan)).unwrap().items;
        assert_eq!(
            items[1].date_text.as_deref(),
            Some("Week 2 (Sep 14-18), Logic, Assignment 1")
        );
    }

    #[test]
    fn notes_in_brackets_keep_their_names() {
        let plan = table(
            "Week 5 | September 30 | Guests (Talk 1 (from Sam) study due)\n\
             Week 6 | October 7 | Workshop / Team contract (Due Oct. 9)\n\
             Week 7 | October 14 | Rest (lab 1 due by Sunday)",
        );
        assert_eq!(
            read(&plan),
            ["Talk 1 (from Sam) study = Sep 30", "Team contract = Oct 9", "lab 1 = ?"]
        );
    }

    #[test]
    fn a_due_column_beside_a_day_column_is_read() {
        let plan = table(
            "Date | Topic | Assignments due\nMon Sep 14 | Logic |\nMon Sep 21 | Sets | A1 / Reflection\n\
             Mon Sep 28 | Graphs | A2 due Sep 30",
        );
        assert_eq!(read(&plan), ["A1 = Sep 21", "Reflection = Sep 21", "A2 = Sep 30"]);
    }

    #[test]
    fn a_day_before_its_task_is_read() {
        let list = "<ul><li>Oct 7: Midterm</li><li>Sept 16 - Assignment 1 due</li>
            <li>Sept 18: Assignment 2 released</li><li>Sept 30: Midterm review</li></ul>";
        assert_eq!(read(list), ["Midterm = Oct 7", "Assignment 1 = Sep 16"]);
    }

    #[test]
    fn a_plan_adds_to_the_marks_table() {
        let both = table("Date | Topic\nOctober 7 | Midterm")
            + &table(&format!("{MARKS}Midterm Exam | | | 30\nFinal | | | 70"));
        assert_eq!(read(&both), ["Midterm Exam = Oct 7", "Final = ?"]);
    }

    #[test]
    fn two_grading_schemes_list_each_part_once() {
        let two = table(&format!("{MARKS}Midterm | | | 30\nFinal | | | 70"))
            + &table(&format!("{MARKS}Midterm | | | 20\nFinal | | | 80"));
        assert_eq!(read(&two), ["Midterm = ?", "Final = ?"]);
        let items = parse_outline(&page(&two)).unwrap().items;
        assert_eq!(items[0].weight.as_deref(), Some("30% or 20%"));
    }

    #[test]
    fn what_could_not_be_read_is_passed_on() {
        let body = "<p>Published September 8, 2026</p><p>Quiz 1 Sept 18</p>
            <p>The midterm exam is on Thursday, October 27.</p><p>Quiz 1 is on Sept 18.</p>"
            .to_owned()
            + &table("Week 7 | October 15th | Half of midterm week\nWeek 8 | October 20th | Guest");
        let found = parse_outline(&page(&body)).unwrap();
        assert_eq!(
            found.mentions,
            [
                "The midterm exam is on Thursday, October 27.",
                "Week 7, October 15th, Half of midterm week"
            ]
        );
    }

    fn mentions(body: &str) -> Vec<String> {
        parse_outline(&page(body)).unwrap().mentions
    }

    #[test]
    fn every_line_that_was_not_understood_is_passed_on() {
        let lines: Vec<String> = (1..=14)
            .map(|d| format!("The lab {d} write-up goes in on October {d}."))
            .collect();
        let body: String = lines.iter().map(|l| format!("<p>{l}</p>")).collect();
        assert_eq!(mentions(&body), lines);
    }

    #[test]
    fn another_item_on_the_same_day_does_not_hide_a_line() {
        let body = "<p>Quiz 1 Sept 18</p><p>Hand in the lab 1 report on Sept 18.</p>
            <p>Remember that quiz 1 is on Sept 18.</p><p>We expect quiz 2 on Sept 18.</p>";
        assert_eq!(
            mentions(body),
            ["Hand in the lab 1 report on Sept 18.", "We expect quiz 2 on Sept 18."]
        );
    }

    #[test]
    fn dates_that_are_not_read_are_still_passed_on() {
        let body = "<p>Essay due 9/25</p><p>Lab 2 is due in week 8.</p>
            <p>Homework is due every Friday at 5pm.</p><p>Assignments are marked out of 9/10.</p>
            <p>Your lab mark is 25/30.</p><p>We meet every Friday in week 8.</p>";
        assert_eq!(
            mentions(body),
            [
                "Essay due 9/25",
                "Lab 2 is due in week 8.",
                "Homework is due every Friday at 5pm."
            ]
        );
    }

    #[test]
    fn rows_left_out_of_a_table_of_dates_are_passed_on() {
        let body =
            table("Activity | Date\nQuiz 1 | Sept 18\nIn-class debate (submit notes) | Sept 25\nGuest talk | Oct 2");
        assert_eq!(read(&body), ["Quiz 1 = Sep 18"]);
        assert_eq!(mentions(&body), ["In-class debate (submit notes), Sept 25"]);
    }

    #[test]
    fn every_line_is_explained() {
        let body = "<p>Quiz 1 Sept 18</p><p>Welcome!</p><p>Published September 8, 2026 (latest)</p><p>The first quiz 1 is held on Friday, Sept 18 in class.</p><p>Lab 2 is due in week 8.</p><p>Pick a topic by Oct 2.</p>"
            .to_owned()
            + &table("Date | Topic\nOctober 7 | Midterm\nOctober 14 | Graphs")
            + "<a href='https://example.com/plan.pdf'>Course schedule</a><a href='#top'>Top</a>";
        let found = explain(&page(&body));
        let lines: Vec<_> = found.parts.iter().flat_map(|p| &p.lines).collect();
        let fate = |text: &str| &lines.iter().find(|l| l.text == text).unwrap().fate;
        assert_eq!(
            *fate("Quiz 1 Sept 18"),
            Fate::Read(vec!["Quiz 1: Fri Sep 18, 2026".into()])
        );
        assert_eq!(
            *fate("October 7, Midterm"),
            Fate::Read(vec!["Midterm: Wed Oct 7, 2026".into()])
        );
        assert_eq!(*fate("Lab 2 is due in week 8."), Fate::Shown);
        assert_eq!(*fate("Pick a topic by Oct 2."), Fate::DateIgnored);
        assert_eq!(*fate("October 14, Graphs"), Fate::DateIgnored);
        assert_eq!(*fate("Welcome!"), Fate::Ignored);
        assert_eq!(
            *fate("The first quiz 1 is held on Friday, Sept 18 in class."),
            Fate::Covered
        );
        assert_eq!(*fate("Published September 8, 2026 (latest)"), Fate::Ignored);
        assert_eq!(found.links, ["Course schedule: https://example.com/plan.pdf"]);
        assert!(explain("<html>Sign in</html>").outline.is_err());
    }

    /// Prints what is read from real outlines, which must not be committed:
    /// `cargo test real_outline -- --ignored --nocapture`. Reads the folder in
    /// `OUTLINES`, or `fixtures/private`.
    #[test]
    #[ignore = "needs outlines saved in fixtures/private"]
    fn real_outline() {
        let folder = std::env::var("OUTLINES").unwrap_or("../fixtures/private".into());
        for file in std::fs::read_dir(folder).unwrap() {
            let page = std::fs::read_to_string(file.unwrap().path()).unwrap();
            let o = match parse_outline(&page) {
                Ok(o) => o,
                Err(e) => {
                    println!("\n{e:?}");
                    continue;
                }
            };
            println!("\n{:?} {}", o.courses, o.term);
            for d in o.items {
                let due = d
                    .due_at
                    .map(|t| t.with_timezone(&Toronto).format("%a %b %d %H:%M").to_string());
                println!("{} | {due:?} | {:?} | {:?}", d.title, d.weight, d.date_text);
            }
            for m in o.mentions {
                println!("  mentions: {m}");
            }
        }
    }
}
