//! Reads the marks table of a saved outline.uwaterloo.ca page.
//!
//! A date is used only if the whole line is understood. Anything else keeps
//! the outline's own words and no date.

use std::{collections::HashMap, ops::RangeInclusive, sync::LazyLock};

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use chrono_tz::America::Toronto;
use ego_tree::iter::Edge;
use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use serde::Serialize;

use crate::types::{course_codes, Deadline, Source};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OutlineProblem {
    /// Not a page from outline.uwaterloo.ca.
    NotAnOutline,
    /// The page has no table of marks and dates.
    NoTable,
}

#[derive(Debug, PartialEq)]
pub struct Outline {
    /// Every code the outline is for. Cross-listed courses have several.
    pub courses: Vec<String>,
    /// For example "Fall 2026".
    pub term: String,
    /// All under the first course.
    pub items: Vec<Deadline>,
}

/// Reads every table that has both a date and a weight column.
pub fn parse_outline(html: &str) -> Result<Outline, OutlineProblem> {
    static TERM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(Fall|Winter|Spring) (\d{4})").unwrap());
    let page = Html::parse_document(html);
    let text = |css: &str| {
        let found = page.select(&selector(css)).next();
        found.map(|e| lines(e).join(" ")).unwrap_or_default()
    };
    let courses = course_codes(&text(".outline-courses"));
    let heading = text(".outline-term");
    let term = TERM.captures(&heading).ok_or(OutlineProblem::NotAnOutline)?;
    let course = courses.first().ok_or(OutlineProblem::NotAnOutline)?;
    let months = match &term[1] {
        "Winter" => 1..=4,
        "Spring" => 5..=8,
        _ => 9..=12,
    };
    let reader = Reader {
        course,
        term: &term[0],
        year: term[2].parse().map_err(|_| OutlineProblem::NotAnOutline)?,
        months,
    };

    let (mut items, mut found_table): (Vec<Deadline>, bool) = (vec![], false);
    let (tr, cell) = (selector("tr"), selector("th, td"));
    for table in page.select(&selector("table")) {
        let mut rows = table
            .select(&tr)
            .map(|r| r.select(&cell).map(lines).collect::<Vec<_>>());
        let header: Vec<String> =
            rows.next().unwrap_or_default().iter().map(|c| c.join(" ").to_lowercase()).collect();
        let column = |word: &str| header.iter().position(|h| h.contains(word));
        if let (Some(date), Some(weight)) = (column("date"), column("weight")) {
            found_table = true;
            for row in rows {
                items.extend(reader.row(&row, header.len(), date, weight));
            }
        }
    }
    if !found_table {
        return Err(OutlineProblem::NoTable);
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for item in &mut items {
        let n = seen.entry(item.source_id.clone()).or_default();
        *n += 1;
        if *n > 1 {
            item.source_id += &format!(" ({n})");
        }
    }
    Ok(Outline { courses: courses.clone(), term: term[0].to_owned(), items })
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("a valid selector")
}

/// The text of an element, split where the page breaks the line.
fn lines(element: ElementRef) -> Vec<String> {
    let mut text = String::new();
    for edge in element.traverse() {
        match edge {
            Edge::Open(node) => match node.value() {
                // Line breaks in the file itself are only spaces.
                Node::Text(t) => text += &t.replace(char::is_whitespace, " "),
                Node::Element(e) if e.name() == "br" => text.push('\n'),
                _ => {}
            },
            Edge::Close(node) => {
                if node.value().as_element().is_some_and(|e| matches!(e.name(), "p" | "li" | "div"))
                {
                    text.push('\n');
                }
            }
        }
    }
    text.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect()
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
    /// A time is given, but it could mean morning or evening.
    unclear_time: bool,
}

impl Reader<'_> {
    fn row(&self, cells: &[Vec<String>], width: usize, date: usize, weight: usize) -> Vec<Deadline> {
        let name = cells.first().map(|c| c.join(" ")).unwrap_or_default();
        if name.is_empty() {
            return vec![];
        }
        if cells.len() != width {
            // A joined cell: the columns can't be trusted.
            let rest = cells[1..].iter().flatten().cloned().collect::<Vec<_>>().join(" ");
            return vec![self.item(name, None, Some(rest), None)];
        }
        let weight = weight_text(&cells[weight].join(" "));

        let (mut dated, mut other) = (vec![], vec![]);
        for line in &cells[date] {
            let (label, rest) = split_label(line);
            match self.when(rest) {
                Some(when) => dated.push((label, when, line)),
                None => other.push(line.as_str()),
            }
        }
        let other = Some(other.join(" ")).filter(|t| !t.is_empty());
        if dated.is_empty() {
            let all_term = other.as_deref().is_some_and(|t| {
                let t = t.to_lowercase();
                ["throughout", "ongoing", "all term"].iter().any(|w| t.starts_with(w))
            });
            return if all_term { vec![] } else { vec![self.item(name, None, other, weight)] };
        }

        let shared = if dated.len() > 1 { format!(", shared by {name}") } else { String::new() };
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
                let text = when.unclear_time.then(|| line.clone());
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

    fn item(
        &self,
        title: String,
        when: Option<When>,
        date_text: Option<String>,
        weight: Option<String>,
    ) -> Deadline {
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
        }
    }

    /// Reads a line such as "Tue 6 Oct 6:00 PM - 7:15 PM". `None` if any part
    /// of it is not understood, because that part may change its meaning.
    fn when(&self, line: &str) -> Option<When> {
        const MONTH: &str = "(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*";
        static DATES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
            [
                r"\b(?P<y>\d{4})-(?P<n>\d{1,2})-(?P<d>\d{1,2})\b".to_owned(),
                format!(r"\b(?P<d>\d{{1,2}})(?:st|nd|rd|th)?\s+(?P<m>{MONTH})\b\.?(?:,?\s+(?P<y>\d{{4}})\b)?"),
                format!(r"\b(?P<m>{MONTH})\.?\s+(?P<d>\d{{1,2}})(?:st|nd|rd|th)?\b(?:,?\s+(?P<y>\d{{4}})\b)?"),
            ]
            .map(|r| Regex::new(&r).unwrap())
        });
        static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\b(mon|tues?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:day)?\b\.?").unwrap()
        });

        let line = line.to_lowercase().replace("a.m.", "am").replace("p.m.", "pm");
        let mut line = line.replace(['–', '—'], "-").replace(['(', ')'], " ");
        let found = DATES.iter().find_map(|r| r.captures(&line))?;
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
            None if self.months.contains(&month) => self.year,
            None => return None,
        };
        let day = NaiveDate::from_ymd_opt(year, month, number("d")?)?;
        let range = found.get(0)?.range();
        line.replace_range(range, " ");

        if let Some(found) = WEEKDAY.captures(&line) {
            if !day.format("%a").to_string().to_lowercase().starts_with(&found[1][..3]) {
                return None;
            }
            let range = found.get(0)?.range();
            line.replace_range(range, " ");
        }

        let time = take_time(&mut line);
        let known = [
            "at", "by", "due", "on", "in", "class", "during", "lecture", "tutorial", "et", "est", "edt",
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
            unclear_time: time == Some(None),
        })
    }
}

/// Removes the first time or range of times from `line`. Gives the start, or
/// `Some(None)` if it could mean two different times.
fn take_time(line: &mut String) -> Option<Option<NaiveTime>> {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        let one = |n| format!(r"(?P<h{n}>\d{{1,2}})(?::(?P<m{n}>\d{{2}}))?\s*(?P<p{n}>am|pm)?");
        Regex::new(&format!(r"\b(?:noon|midnight|{}(?:\s*(?:-|to)\s*{})?)\b", one(1), one(2))).unwrap()
    });
    // A bare number, as in "Oct 5-9", is not a time.
    let found = TIME.captures_iter(line).find(|c| {
        c.name("h1").is_none() || ["m1", "p1", "m2", "p2"].iter().any(|n| c.name(n).is_some())
    })?;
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

/// "A01" in the row "Assignments #1-5" is "Assignment 1".
fn labelled(row: &str, label: &str) -> String {
    static SHORT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([A-Za-z]+)\s*#?\s*0*(\d+)$").unwrap());
    if let Some(short) = SHORT.captures(label) {
        let starts = |w: &&str| w.to_lowercase().starts_with(&short[1].to_lowercase());
        if let Some(word) = row.split(|c: char| !c.is_alphabetic()).find(starts) {
            let one = match word.strip_suffix("zzes") {
                Some(stem) => format!("{stem}z"),
                None if word.ends_with("ss") => word.to_owned(),
                None => word.strip_suffix('s').unwrap_or(word).to_owned(),
            };
            return format!("{one} {}", &short[2]);
        }
    }
    format!("{row}: {label}")
}

/// Adds the "%" that the column heading gives. Other wording stays as it is.
fn weight_text(cell: &str) -> Option<String> {
    static PART: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\d+(?:\.\d+)?)\s*%?\s*(\([^()\d]*\))?$").unwrap());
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
        items().into_iter().find(|d| d.title == title).unwrap_or_else(|| panic!("no {title}"))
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
        let found: Vec<_> =
            items().into_iter().map(|d| (d.title, d.due_at)).take(5).collect();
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
        assert_eq!(named("Project 1").weight.as_deref(), Some("4% (remote) + 4% (in-person)"));
    }

    #[test]
    fn unlabelled_dates_in_one_row_are_numbered() {
        let page = PAGE.replace("A01: ", "").replace("A02: ", "").replace("A03: ", "");
        let titles: Vec<_> =
            parse_outline(&page).unwrap().items.into_iter().map(|d| d.title).collect();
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
        for cell in ["Oct 6", "Oct 6, in class", "Oct 6 at 7:00", "Oct 6 at midnight", "Oct 6, 11:30-1pm"] {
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
        let bare = PAGE.replace("Weight", "Notes");
        assert_eq!(parse_outline(&bare), Err(OutlineProblem::NoTable));
    }

    /// Prints what is read from a real outline, which must not be committed:
    /// `cargo test real_outline -- --ignored --nocapture`
    #[test]
    #[ignore = "needs an outline saved as fixtures/private/outline-real.html"]
    fn real_outline() {
        let page = std::fs::read_to_string("../fixtures/private/outline-real.html").unwrap();
        let o = parse_outline(&page).unwrap();
        println!("{:?} {}", o.courses, o.term);
        for d in o.items {
            let due = d.due_at.map(|t| t.with_timezone(&chrono_tz::America::Toronto).to_string());
            println!("{} | {due:?} | {:?} | {:?}", d.title, d.weight, d.date_text);
        }
    }
}
