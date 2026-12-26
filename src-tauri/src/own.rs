//! What the student sees: the saved deadlines with everything she decided on
//! top. Her changes are kept apart from what the sites say, so checking again
//! can never overwrite them, and they never hide that a site says something
//! new. Nothing here reads a clock or the database.
//!
//! The rule for dates: hers stays until she says otherwise. When a site gives
//! a date she has not seen, and it is not hers, she is asked.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, NaiveTime, TimeDelta, Utc};
use chrono_tz::America::Toronto;
use serde::{Deserialize, Serialize};

use crate::merge::{self, agree, Merged, SourceDate};
use crate::noted;
use crate::odyssey::alike;
use crate::suggest;
use crate::term::Term;
use crate::types::Source;

/// A date in Waterloo time, for the main window. Times are like "23:59".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct When {
    pub day: NaiveDate,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
}

/// The same date as it is stored.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct At {
    pub due_at: DateTime<Utc>,
    /// `due_at` is then the start of the day in Waterloo.
    pub all_day: bool,
    #[serde(default)]
    pub ends_at: Option<DateTime<Utc>>,
}

/// Waterloo time to UTC. A time that the clocks skip in March is read as an
/// hour later, and one that comes twice in November as the first.
fn utc(day: NaiveDate, clock: NaiveTime) -> Option<DateTime<Utc>> {
    let local = day.and_time(clock);
    let at = local.and_local_timezone(Toronto).earliest();
    let at = at.or_else(|| (local + TimeDelta::hours(1)).and_local_timezone(Toronto).earliest());
    Some(at?.with_timezone(&Utc))
}

fn day_of(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Toronto).date_naive()
}

impl At {
    fn day(&self) -> NaiveDate {
        day_of(self.due_at)
    }

    /// The same clock times on another day, also when the clocks have changed
    /// in between.
    fn on(&self, day: NaiveDate) -> Option<At> {
        let clock = |t: DateTime<Utc>| t.with_timezone(&Toronto).time();
        let ends_at = self.ends_at.map(|t| utc(day, clock(t))).unwrap_or(None);
        Some(At {
            due_at: utc(day, clock(self.due_at))?,
            all_day: self.all_day,
            ends_at,
        })
    }

    /// `None` if there is no such time, it ends before it starts, or the day is
    /// outside the semester.
    pub fn read(when: &When, term: Term) -> Option<At> {
        let clock = |text: &Option<String>| match text {
            Some(t) => NaiveTime::parse_from_str(t, "%H:%M").ok().map(Some),
            None => Some(None),
        };
        let (time, until) = (clock(&when.time)?, clock(&when.until)?);
        let in_order = until.is_none_or(|end| time.is_some_and(|start| start < end));
        if !term.contains(when.day) || !in_order {
            return None;
        }
        let ends_at = match until {
            Some(end) => Some(utc(when.day, end)?),
            None => None,
        };
        Some(At {
            due_at: utc(when.day, time.unwrap_or(NaiveTime::MIN))?,
            all_day: time.is_none(),
            ends_at,
        })
    }

    pub fn show(&self) -> When {
        let clock = |t: DateTime<Utc>| t.with_timezone(&Toronto).format("%H:%M").to_string();
        // An end on another day can't be shown as a time of this one.
        let until = self
            .ends_at
            .filter(|e| *e > self.due_at && day_of(*e) == self.day() && !self.all_day);
        When {
            day: self.day(),
            time: (!self.all_day).then(|| clock(self.due_at)),
            until: until.map(clock),
        }
    }

    fn agrees(&self, said: &SourceDate) -> bool {
        agree(
            &SourceDate {
                source: said.source,
                due_at: self.due_at,
                all_day: self.all_day,
            },
            said,
        )
    }
}

/// What a change is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum About {
    /// Something that the sites have. All their IDs for it, the main one first.
    Item(Vec<(Source, String)>),
    /// A line of the outline that the app could not place.
    Line(String),
    /// Something she wrote herself.
    Added,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub title: String,
    pub at: Option<At>,
    pub room: Option<String>,
    pub seat: Option<String>,
    pub test: bool,
}

/// A name, room or seat she changed, and what the sites said when she did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    pub value: Option<String>,
    pub seen: Option<String>,
}

/// A date she gave, and what each site said when she did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dated {
    pub at: At,
    pub seen: Vec<SourceDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Extension {
    pub at: At,
    /// When it was due before.
    pub from: At,
    pub seen: Vec<SourceDate>,
}

/// Everything she decided about one thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mine {
    pub id: i64,
    pub course: String,
    pub about: About,
    /// Her own words for a line or something she added. For an item, what the
    /// sites said last, in case they stop saying it.
    pub facts: Facts,
    #[serde(default)]
    pub title: Option<Edit>,
    #[serde(default)]
    pub room: Option<Edit>,
    #[serde(default)]
    pub seat: Option<Edit>,
    #[serde(default)]
    pub date: Option<Dated>,
    #[serde(default)]
    pub ext: Option<Extension>,
    /// A date she asked for. It counts for nothing until it is approved.
    #[serde(default)]
    pub ask: Option<At>,
    #[serde(default)]
    pub gone: bool,
    /// She has finished it. No check changes that.
    #[serde(default)]
    pub done: bool,
    /// She doesn't know the date yet. Holds what the outline said then.
    #[serde(default)]
    pub later: Option<String>,
}

impl Mine {
    fn new(id: i64, course: &str, about: About, facts: Facts) -> Mine {
        Mine {
            id,
            course: course.into(),
            about,
            facts,
            title: None,
            room: None,
            seat: None,
            date: None,
            ext: None,
            ask: None,
            gone: false,
            done: false,
            later: None,
        }
    }

    fn is_item(&self) -> bool {
        matches!(self.about, About::Item(_))
    }

    /// Whether nothing is left of her changes to an item.
    fn is_void(&self) -> bool {
        self.is_item() && *self == Mine::new(self.id, &self.course, self.about.clone(), self.facts.clone())
    }

    fn knows(&self, m: &Merged) -> bool {
        matches!(&self.about, About::Item(ids) if self.course == m.deadline.course && m.sources.iter().any(|s| ids.contains(s)))
    }
}

/// The unclear lines of each course's outline.
pub type Lines = BTreeMap<String, Vec<String>>;

/// A date and who says so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub from: String,
    pub when: When,
}

/// A room or seat that differs from the one she wrote.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Differs {
    pub what: Fact,
    pub from: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fact {
    Title,
    Room,
    Seat,
}

/// What the sites said, where she changed it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Was {
    pub title: String,
    pub when: Option<When>,
    pub room: Option<String>,
    pub seat: Option<String>,
}

/// Something without a date.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Need {
    /// The outline's words.
    pub says: Option<String>,
    /// Days the words may mean. Only ever offered.
    pub days: Vec<suggest::Suggestion>,
    /// She said that she doesn't know yet.
    pub later: bool,
    /// The app is not sure that this is a deadline at all.
    pub line: bool,
    /// The IDs of what it is on the calendar as. It isn't asked about then.
    pub noted: Vec<String>,
}

/// One thing in the main window.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub id: String,
    /// Changes whenever the dates shown do, so that an answer to a question
    /// that has since changed is not taken.
    pub mark: String,
    pub course: String,
    pub title: String,
    pub test: bool,
    /// Hers, or what the sites say. The earliest, if they disagree.
    pub when: Option<When>,
    pub room: Option<String>,
    pub seat: Option<String>,
    pub sequence: Option<String>,
    pub directions: Vec<String>,
    pub worth: Option<String>,
    /// The site that has it. `None` for her own.
    pub from: Option<String>,
    /// Every different date, if the sites disagree.
    pub two: Vec<Said>,
    /// She has not chosen between them yet.
    pub open: bool,
    /// She has settled the date, where the sites disagree or give none.
    pub picked: bool,
    pub was: Option<Was>,
    /// The date before an extension.
    pub ext: Option<When>,
    pub ask: Option<When>,
    /// Dates published since she decided, that are not hers.
    pub clash: Vec<Said>,
    pub differs: Vec<Differs>,
    pub added: bool,
    pub gone: bool,
    /// She has finished it. Never a test, which is over by itself.
    pub done: bool,
    pub closes: Option<When>,
    pub need: Option<Need>,
    #[serde(skip)]
    sources: Vec<(Source, String)>,
    #[serde(skip)]
    record: Option<i64>,
    #[serde(skip)]
    line: Option<String>,
}

impl Entry {
    /// Whether this is what one of her records is about.
    pub fn is_record(&self, id: i64) -> bool {
        self.record == Some(id)
    }
}

/// Every different date that the sites give, the most trusted first. A day
/// without a time is the same date as that day with one.
fn different(dates: &[SourceDate]) -> Vec<SourceDate> {
    let mut found: Vec<SourceDate> = vec![];
    for d in dates {
        match found.iter_mut().find(|f| agree(f, d)) {
            Some(f) if f.all_day && !d.all_day => *f = d.clone(),
            Some(_) => {}
            None => found.push(d.clone()),
        }
    }
    found
}

/// The dates she has not seen that are not hers either. Each site is compared
/// with what it said itself: if the only one that said "Friday" now says
/// "Monday", that is news, even if another said "Monday" all along.
fn unseen(dates: &[SourceDate], seen: &[SourceDate], hers: &At) -> Vec<SourceDate> {
    // "Friday" was not yet the whole story if it now says "Friday at 5".
    let known =
        |s: &SourceDate, d: &SourceDate| agree(s, d) && !(s.all_day && !d.all_day && day_of(d.due_at) == hers.day());
    let new = |d: &&SourceDate| match seen.iter().find(|s| s.source == d.source) {
        Some(before) => !known(before, d),
        None => !seen.iter().any(|s| known(s, d)),
    };
    let new: Vec<_> = dates.iter().filter(new).filter(|d| !hers.agrees(d)).cloned().collect();
    different(&new)
}

/// A site's date, with the end if it is a test that ends that day.
fn at_of(m: Option<&Merged>, d: &SourceDate) -> At {
    let ends_at = m.and_then(|m| m.deadline.sitting.as_ref()?.ends_at);
    let ends_at = ends_at.filter(|e| !d.all_day && *e > d.due_at && day_of(*e) == day_of(d.due_at));
    At {
        due_at: d.due_at,
        all_day: d.all_day,
        ends_at,
    }
}

/// How the dates of one thing stand.
struct Dates {
    /// Every different one the sites give.
    sites: Vec<SourceDate>,
    /// What the sites say on their own: the earliest, so that she never finds
    /// out too late.
    published: Option<At>,
    /// Without the extension.
    base: Option<At>,
    now: Option<At>,
    clash: Vec<SourceDate>,
    ask: Option<At>,
    /// The sites disagree and she has not decided.
    open: bool,
}

fn dates(m: Option<&Merged>, mine: Option<&Mine>) -> Dates {
    let said: &[SourceDate] = m.map_or(&[], |m| &m.dates);
    let at = |d: &SourceDate| at_of(m, d);
    let sites = different(said);
    let published = sites.iter().min_by_key(|d| d.due_at).map(at);
    // A day she knew no time for takes the time once a site gives one, the
    // earliest if there are several.
    let complete = |hers: At, seen: &[SourceDate]| {
        let new = |d: &&SourceDate| !d.all_day && hers.agrees(d) && !seen.contains(d);
        if hers.all_day {
            said.iter().filter(new).min_by_key(|d| d.due_at).map(at).unwrap_or(hers)
        } else {
            hers
        }
    };

    let own = mine.filter(|r| !r.is_item()).and_then(|r| r.facts.at);
    let date = mine.and_then(|r| r.date.as_ref());
    let ext = mine.and_then(|r| r.ext.as_ref());
    let base = date.map(|d| complete(d.at, &d.seen)).or(own).or(published);
    let now = ext.map(|e| complete(e.at, &e.seen)).or(base);
    let clash = match (ext, date) {
        (Some(e), _) => unseen(said, &e.seen, &now.unwrap_or(e.at)),
        (None, Some(d)) => unseen(said, &d.seen, &now.unwrap_or(d.at)),
        (None, None) => vec![],
    };
    // Once it is due no earlier than she asked for, there is nothing to ask.
    let ask = mine
        .and_then(|r| r.ask)
        .filter(|a| now.is_some_and(|n| n.day() < a.day()));
    let open = sites.len() > 1 && date.is_none() && ext.is_none();
    Dates {
        sites,
        published,
        base,
        now,
        clash,
        ask,
        open,
    }
}

fn same_words(a: &Option<String>, b: &Option<String>) -> bool {
    let plain = |t: &Option<String>| {
        t.as_deref()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    plain(a) == plain(b)
}

fn value(published: &Option<String>, edit: Option<&Edit>) -> Option<String> {
    edit.map_or(published.clone(), |e| e.value.clone())
}

/// Whether a site has since given something else than she saw and wrote.
fn differs(published: &Option<String>, edit: Option<&Edit>) -> bool {
    edit.is_some_and(|e| published.is_some() && !same_words(published, &e.seen) && !same_words(published, &e.value))
}

/// Written in a room, as far as the outline tells. Odyssey knows for certain.
fn is_test(m: &Merged) -> bool {
    use std::sync::LazyLock;
    static TEST: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)\b(?:mid-?terms?|exams?|tests?)\b|^\s*finals?\s*$").unwrap());
    static NOT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)take[- ]?home|\bonline\b|\breview\b|\bpractice\b|\bbooking\b").unwrap()
    });
    let d = &m.deadline;
    let handed_in = m
        .sources
        .iter()
        .any(|(s, _)| matches!(s, Source::LearnDropbox | Source::LearnQuiz | Source::Crowdmark));
    d.sitting.is_some() || (!handed_in && TEST.is_match(&d.title) && !NOT.is_match(&d.title))
}

fn facts(m: &Merged) -> Facts {
    let sitting = m.deadline.sitting.clone().unwrap_or_default();
    Facts {
        title: m.deadline.title.clone(),
        at: dates(Some(m), None).published,
        room: sitting.room,
        seat: sitting.seat,
        test: is_test(m),
    }
}

fn need(text: Option<&str>, used: &[NaiveDate], term: Term, later: bool, line: bool) -> Need {
    let mut days: Vec<_> = text.map(|t| suggest::dates(t, term)).unwrap_or_default().concat();
    days.sort_by_key(|s| s.day);
    days.dedup_by_key(|s| s.day);
    days.retain(|s| !used.contains(&s.day));
    Need {
        says: text.map(Into::into),
        days,
        later,
        line,
        noted: vec![],
    }
}

fn entry(m: Option<&Merged>, mine: Option<&Mine>, term: Term) -> Entry {
    let deadline = m.map(|m| &m.deadline);
    let published = m
        .map(facts)
        .or_else(|| mine.map(|r| r.facts.clone()))
        .expect("an entry is about something");
    let d = dates(m, mine);
    let item = mine.is_none_or(|r| matches!(r.about, About::Item(_)));
    let edit = |f: fn(&Mine) -> &Option<Edit>| mine.and_then(|r| f(r).as_ref());
    let (title, room, seat) = (edit(|r| &r.title), edit(|r| &r.room), edit(|r| &r.seat));

    let said = |d: &SourceDate| Said {
        from: d.source.site().into(),
        when: At {
            due_at: d.due_at,
            all_day: d.all_day,
            ends_at: None,
        }
        .show(),
    };
    let clash: Vec<Said> = d.clash.iter().map(said).collect();
    let two: Vec<Said> = if d.sites.len() > 1 {
        d.sites.iter().map(said).collect()
    } else {
        vec![]
    };
    let her_date = mine.and_then(|r| r.date.as_ref());
    let from_sites = her_date.is_some_and(|h| d.sites.iter().any(|s| h.at.agrees(s)));
    let picked = her_date.is_some() && item && (from_sites && !two.is_empty() || d.sites.is_empty());
    let caught_up = from_sites && two.is_empty();
    let corrected = her_date.is_some() && !picked && !caught_up && !d.sites.is_empty();
    let was = (item && (corrected || title.is_some() || room.is_some() || seat.is_some())).then(|| Was {
        title: published.title.clone(),
        when: if d.sites.is_empty() { d.base } else { d.published }.map(|a| a.show()),
        room: published.room.clone(),
        seat: published.seat.clone(),
    });
    let who = || {
        let odyssey = m.is_some_and(|m| m.sources.iter().any(|(s, _)| *s == Source::Odyssey));
        if odyssey {
            "Odyssey".to_owned()
        } else {
            deadline.map_or("LEARN", |d| d.source.site()).to_owned()
        }
    };
    let news = [(Fact::Room, &published.room, room), (Fact::Seat, &published.seat, seat)];
    let news = news.into_iter().filter(|(_, p, e)| m.is_some() && differs(p, *e));
    let news = news
        .map(|(what, p, _)| Differs {
            what,
            from: who(),
            value: p.clone().unwrap_or_default(),
        })
        .collect();

    let when = d.now.map(|a| a.show());
    let ext = mine.and_then(|r| r.ext.as_ref()).map(|e| e.from.show());
    let ask = d.ask.map(|a| a.show());
    let need = when.is_none().then(|| {
        let text = deadline.and_then(|d| d.date_text.as_deref());
        let later = mine
            .and_then(|r| r.later.as_deref())
            .is_some_and(|t| t == text.unwrap_or_default());
        need(text, &[], term, later, false)
    });
    let id = match (deadline, mine) {
        (Some(d), _) => format!("{:?}/{}/{}", d.source, d.source_id, d.course),
        (None, mine) => format!("own/{}", mine.map_or(0, |r| r.id)),
    };
    Entry {
        mark: mark(&(&when, &two, &clash, &ext, &ask, &need.as_ref().map(|n| &n.says))),
        id,
        course: deadline.map_or_else(
            || mine.map(|r| r.course.clone()).unwrap_or_default(),
            |d| d.course.clone(),
        ),
        title: value(&Some(published.title.clone()), title).unwrap_or(published.title.clone()),
        test: published.test,
        when,
        room: value(&published.room, room),
        seat: value(&published.seat, seat),
        sequence: deadline.and_then(|d| d.sitting.as_ref()?.sequence.clone()),
        directions: deadline
            .and_then(|d| Some(d.sitting.as_ref()?.directions.clone()))
            .unwrap_or_default(),
        worth: deadline.and_then(|d| d.weight.clone()),
        from: m.map(|m| m.dates.first().map_or(m.deadline.source, |d| d.source).site().into()),
        two,
        open: d.open,
        picked,
        was,
        ext,
        ask,
        clash,
        differs: news,
        added: !item,
        gone: false,
        done: !published.test && mine.is_some_and(|r| r.done),
        closes: deadline.and_then(|d| d.closes_at).map(|t| {
            At {
                due_at: t,
                all_day: false,
                ends_at: None,
            }
            .show()
        }),
        need,
        sources: m.map(|m| m.sources.clone()).unwrap_or_default(),
        record: mine.map(|r| r.id),
        line: None,
    }
}

fn mark(of: &impl std::fmt::Debug) -> String {
    // FNV-1a. It has to be the same in every version of the app.
    let hash = format!("{of:?}").bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// Which of her records goes with which item. Each goes with one at most, so
/// that two things she changed never become one without her knowing.
fn pair(saved: &[Merged], mine: &[Mine]) -> Vec<Option<usize>> {
    let mut pairs = vec![None; saved.len()];
    // One she deleted never takes the place of one she changed.
    let mut order: Vec<usize> = (0..mine.len()).collect();
    order.sort_by_key(|&r| (mine[r].gone, mine[r].ext.is_none(), mine[r].id));
    for r in order {
        let About::Item(ids) = &mine[r].about else { continue };
        let free = |i: &usize| pairs[*i].is_none() && mine[r].knows(&saved[*i]);
        let main = (0..saved.len())
            .filter(free)
            .find(|&i| ids.first().is_some_and(|id| saved[i].sources.contains(id)));
        if let Some(i) = main.or_else(|| (0..saved.len()).find(free)) {
            pairs[i] = Some(r);
        }
    }
    pairs
}

/// Everything to show, also what she deleted.
pub fn view(saved: &[Merged], mine: &[Mine], lines: &Lines, term: Term) -> Vec<Entry> {
    let pairs = pair(saved, mine);
    let mut all: Vec<Entry> = vec![];
    for (m, r) in saved.iter().zip(&pairs) {
        let kept = r.map(|r| &mine[r]).filter(|r| !r.gone);
        // Something is gone only if she deleted all of it. If it has joined
        // something she kept, or never saw, it stays.
        let all_of_it = |r: &&Mine| matches!(&r.about, About::Item(ids) if m.sources.iter().all(|s| ids.contains(s)));
        let deleted = mine.iter().filter(|r| r.gone && r.knows(m)).find(all_of_it);
        let mut e = entry(Some(m), kept.or(deleted), term);
        e.gone = kept.is_none() && deleted.is_some();
        all.push(e);
    }

    let used = |course: &str, line: &str| {
        let on_line = mine
            .iter()
            .filter(|r| r.course == course && r.about == About::Line(line.into()) && !r.gone);
        on_line.filter_map(|r| r.facts.at).map(|a| a.day()).collect::<Vec<_>>()
    };
    for (n, r) in mine.iter().enumerate() {
        // It may have been published under the same name since. A line stays
        // answered then.
        let same = |e: &Entry| {
            let same_name = merge::key_of(&e.course, &e.title) == merge::key_of(&r.course, &r.facts.title);
            let same_day = e.when.as_ref().map(|w| w.day) == r.facts.at.map(|a| a.day());
            e.record.is_none()
                && !e.sources.is_empty()
                && e.course == r.course
                && same_day
                && (same_name || (e.test && alike(&e.title, &r.facts.title)))
        };
        let shown = match r.about {
            About::Line(_) if r.ext.is_none() && r.ask.is_none() && !r.gone && all.iter().any(same) => false,
            About::Item(_) => {
                !pairs.contains(&Some(n))
                    && (r.date.is_some() || r.ext.is_some())
                    && !saved.iter().any(|m| r.gone && r.knows(m))
            }
            _ => r.facts.at.is_some(),
        };
        if shown {
            all.push(Entry {
                gone: r.gone,
                ..entry(None, Some(r), term)
            });
        }
    }
    for (course, lines) in lines {
        for line in lines {
            let state = mine
                .iter()
                .find(|r| r.course == *course && r.about == About::Line(line.clone()) && r.facts.at.is_none());
            let days = used(course, line);
            let several = suggest::dates(line, term).len() > 1;
            let need = need(Some(line), &days, term, state.is_some_and(|r| r.later.is_some()), true);
            // One date was enough, unless the line gives more.
            if !days.is_empty() && !(several && !need.days.is_empty()) {
                continue;
            }
            let id = format!("line/{course}/{line}");
            let title = suggest::title(line).unwrap_or_default();
            let blank = Mine::new(
                0,
                course,
                About::Line(line.clone()),
                Facts {
                    title,
                    ..Facts::default()
                },
            );
            all.push(Entry {
                mark: mark(&(&id, &days)),
                id,
                gone: state.is_some_and(|r| r.gone),
                need: Some(need),
                from: Some("Outline".into()),
                added: false,
                record: state.map(|r| r.id),
                line: Some(line.clone()),
                ..entry(None, Some(&blank), term)
            });
        }
    }
    noted::mark(&mut all, term);
    all
}

/// Something she did.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// A name, a room or a seat. Empty to say that there is none.
    Write {
        what: Fact,
        value: String,
    },
    /// Answers a question about the date, or corrects it. Something extended
    /// gets the day as its new extension. `title` only for a line.
    Date {
        when: When,
        #[serde(default)]
        title: Option<String>,
        /// It also answers which of the published dates is right: this one.
        #[serde(default)]
        settle: bool,
    },
    /// Her instructor agreed to this day.
    Extend(NaiveDate),
    /// She asked for this day.
    Ask(NaiveDate),
    Approve,
    Refuse,
    EndExtension,
    /// Her date stays, although a site gives another.
    Keep,
    /// One of the dates that a site gives now.
    Use(When),
    /// The same for a room or seat.
    KeepWritten(Fact),
    UseWritten(Fact),
    /// She doesn't know the date yet, or takes that back.
    Later(bool),
    Delete,
    PutBack,
    /// She has finished it, or not after all.
    Done(bool),
    /// Back to what the sites say. An extension stays.
    Restore,
    /// Asks for the date again.
    Unanswer,
}

/// Something she writes herself.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct New {
    pub course: String,
    pub title: String,
    pub when: When,
    #[serde(default)]
    pub test: bool,
    #[serde(default)]
    pub room: Option<String>,
    #[serde(default)]
    pub seat: Option<String>,
}

/// Why a change was not made. Nothing is saved then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not a day of the semester, or not a time that makes sense there.
    BadDate,
    NoName,
    /// It is not as it was when she looked, so her answer may be to another
    /// question.
    Changed,
}

const LONGEST: usize = 200;

fn written(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then(|| text.chars().take(LONGEST).collect())
}

pub fn add(new: &New, id: i64, term: Term) -> Result<Mine, Refused> {
    let title = written(&new.title).ok_or(Refused::NoName)?;
    let at = At::read(&new.when, term).ok_or(Refused::BadDate)?;
    if new.test && at.all_day {
        return Err(Refused::BadDate);
    }
    let place = |text: &Option<String>| text.as_deref().and_then(written).filter(|_| new.test);
    let facts = Facts {
        title,
        at: Some(at),
        room: place(&new.room),
        seat: place(&new.seat),
        test: new.test,
    };
    Ok(Mine::new(id, &new.course, About::Added, facts))
}

/// Makes one change. Gives the record as it should be saved, or `None` with
/// its ID if nothing is left of it.
#[allow(clippy::too_many_arguments)]
pub fn change(
    saved: &[Merged],
    mine: &[Mine],
    lines: &Lines,
    term: Term,
    next_id: i64,
    id: &str,
    seen_mark: &str,
    action: &Action,
) -> Result<(i64, Option<Mine>), Refused> {
    let all = view(saved, mine, lines, term);
    let e = all.iter().find(|e| e.id == id).ok_or(Refused::Changed)?;
    // Whatever is about a date is an answer to what she saw.
    let whenever = matches!(
        action,
        Action::Write { .. }
            | Action::Delete
            | Action::PutBack
            | Action::Done(_)
            | Action::KeepWritten(_)
            | Action::UseWritten(_)
    );
    if !whenever && e.mark != seen_mark {
        return Err(Refused::Changed);
    }
    let m = saved
        .iter()
        .find(|m| !e.sources.is_empty() && m.sources == e.sources && m.deadline.course == e.course);
    let known = mine.iter().find(|r| Some(r.id) == e.record);
    let mut r = known.cloned().unwrap_or_else(|| {
        let about = match (&e.line, m) {
            (Some(line), _) => About::Line(line.clone()),
            (None, Some(m)) => About::Item(ids(m)),
            (None, None) => About::Added,
        };
        Mine::new(next_id, &e.course, about, m.map(facts).unwrap_or_default())
    });
    let item = r.is_item();
    if let Some(line) = &e.line {
        return change_line(r, next_id, line, term, action);
    }

    let d = dates(m, known);
    let said = m.map_or(vec![], |m| m.dates.clone());
    let in_term = |day: NaiveDate| Some(day).filter(|d| term.contains(*d)).ok_or(Refused::BadDate);
    // A question that is still open stays open.
    let seen = |before: Option<&Vec<SourceDate>>| match before {
        Some(b) if !d.clash.is_empty() => b.clone(),
        _ => said.clone(),
    };
    match action {
        Action::Write { what, value } => write(&mut r, m, *what, value)?,
        Action::Date { when, settle, .. } => {
            let at = At::read(when, term).ok_or(Refused::BadDate)?;
            r.later = None;
            match (&r.ext, d.base) {
                // Back on the day it was due: no longer an extension.
                (Some(_), Some(base)) if at.show() == base.show() => r.ext = None,
                (Some(x), Some(base)) if at.day() > base.day() => {
                    r.ext = Some(Extension {
                        at,
                        from: x.from,
                        seen: seen(Some(&x.seen)),
                    });
                }
                (x, _) => {
                    let before = x
                        .as_ref()
                        .map(|x| &x.seen)
                        .or(r.date.as_ref().map(|d| &d.seen))
                        .cloned();
                    r.ext = None;
                    if !item {
                        r.facts.at = Some(at);
                    } else if d.sites.len() == 1 && d.published.is_some_and(|p| p.show() == at.show()) {
                        r.date = None;
                    } else {
                        r.date = Some(Dated {
                            at,
                            seen: seen(before.as_ref()),
                        });
                    }
                }
            }
            let now = dates(m, Some(&r));
            if now.clash.is_empty() {
                // Nothing is left to ask, so she has seen all that is said now.
                let seen = r
                    .ext
                    .as_mut()
                    .map(|x| &mut x.seen)
                    .or(r.date.as_mut().map(|d| &mut d.seen));
                seen.into_iter().for_each(|s| s.clone_from(&said));
            } else if *settle {
                keep(&mut r, m, &now, said);
            }
        }
        Action::Extend(day) | Action::Ask(day) => {
            let now = d.now.ok_or(Refused::Changed)?;
            if d.open || !d.clash.is_empty() {
                return Err(Refused::Changed);
            }
            if in_term(*day)? <= now.day() {
                return Err(Refused::BadDate);
            }
            let at = now.on(*day).ok_or(Refused::BadDate)?;
            if matches!(action, Action::Ask(_)) {
                r.ask = Some(at);
            } else {
                extend(&mut r, at, now, said);
            }
        }
        Action::Approve => {
            let (now, ask) = (d.now.ok_or(Refused::Changed)?, d.ask.ok_or(Refused::Changed)?);
            if !d.clash.is_empty() {
                return Err(Refused::Changed);
            }
            // The time may have been corrected since she asked.
            let at = now.on(ask.day()).ok_or(Refused::BadDate)?;
            extend(&mut r, at, now, said);
        }
        Action::Refuse => r.ask = None,
        Action::EndExtension => {
            r.ext = None;
            r.ask = None;
        }
        Action::Keep => {
            if d.clash.is_empty() {
                return Err(Refused::Changed);
            }
            keep(&mut r, m, &d, said);
        }
        Action::Use(when) => {
            let picked = d.clash.iter().chain(&d.sites).find(|s| {
                At {
                    due_at: s.due_at,
                    all_day: s.all_day,
                    ends_at: None,
                }
                .show()
                    == When {
                        until: None,
                        ..when.clone()
                    }
            });
            let picked = picked.ok_or(Refused::Changed)?;
            let at = at_of(m, picked);
            r.ext = None;
            r.ask = None;
            r.date = (d.sites.len() > 1).then_some(Dated { at, seen: said });
        }
        Action::KeepWritten(what) => {
            let published = m.map(|m| fact(&facts(m), *what)).ok_or(Refused::Changed)?;
            slot(&mut r, *what).as_mut().ok_or(Refused::Changed)?.seen = published;
        }
        Action::UseWritten(what) => *slot(&mut r, *what) = None,
        Action::Later(yes) => {
            if e.need.is_none() {
                return Err(Refused::Changed);
            }
            let text = m.and_then(|m| m.deadline.date_text.clone()).unwrap_or_default();
            r.later = yes.then_some(text);
        }
        Action::Delete => {
            r.gone = true;
            // All of it, as it is now.
            if let (About::Item(known), Some(m)) = (&mut r.about, m) {
                *known = with(known, m);
            }
        }
        Action::PutBack => r.gone = false,
        Action::Done(yes) => {
            // Without a date it is a question first.
            if *yes && (e.test || e.when.is_none()) {
                return Err(Refused::Changed);
            }
            r.done = *yes;
        }
        Action::Restore => {
            if !item {
                return Err(Refused::Changed);
            }
            (r.title, r.room, r.seat) = (None, None, None);
            // A question she answered stays answered.
            if !e.picked {
                r.date = None;
            }
            if let (Some(x), Some(from)) = (&mut r.ext, d.published) {
                x.from = from;
                if x.at.day() <= from.day() {
                    r.ext = None;
                }
            }
        }
        // The question comes back, so nothing is left of the answer.
        Action::Unanswer if matches!(r.about, About::Line(_)) => return Ok((r.id, None)),
        Action::Unanswer => {
            if !item {
                return Err(Refused::Changed);
            }
            (r.date, r.ext, r.ask) = (None, None, None);
        }
    }
    let r_id = r.id;
    Ok((r_id, (!r.is_void()).then_some(r)))
}

/// What she has stays, although a site now gives another date.
fn keep(r: &mut Mine, m: Option<&Merged>, d: &Dates, said: Vec<SourceDate>) {
    // Her own date below an extension is still to be asked about.
    if let Some(x) = &mut r.ext {
        x.at = d.now.unwrap_or(x.at);
        x.from = at_of(m, &d.clash[0]);
        x.seen = said.clone();
        // It has moved past her extension, which is then only a date of hers.
        if x.at.day() <= x.from.day() {
            r.date = Some(Dated { at: x.at, seen: said });
            r.ext = None;
        }
    } else if let Some(date) = &mut r.date {
        *date = Dated {
            at: d.now.unwrap_or(date.at),
            seen: said,
        };
    }
}

fn extend(r: &mut Mine, at: At, now: At, seen: Vec<SourceDate>) {
    let from = r.ext.as_ref().map_or(now, |x| x.from);
    r.ext = Some(Extension { at, from, seen });
    r.ask = None;
}

fn change_line(
    mut r: Mine,
    next_id: i64,
    line: &str,
    term: Term,
    action: &Action,
) -> Result<(i64, Option<Mine>), Refused> {
    match action {
        Action::Date { when, title, .. } => {
            // A line may give several dates, and each is a thing of its own.
            let title = title.as_deref().and_then(written).ok_or(Refused::NoName)?;
            let at = At::read(when, term).ok_or(Refused::BadDate)?;
            let facts = Facts {
                title,
                at: Some(at),
                ..Facts::default()
            };
            return Ok((
                next_id,
                Some(Mine::new(next_id, &r.course, About::Line(line.into()), facts)),
            ));
        }
        Action::Later(yes) => r.later = yes.then(|| line.into()),
        Action::Delete => r.gone = true,
        Action::PutBack => r.gone = false,
        _ => return Err(Refused::Changed),
    }
    let id = r.id;
    Ok((id, (r.gone || r.later.is_some()).then_some(r)))
}

fn slot(r: &mut Mine, what: Fact) -> &mut Option<Edit> {
    match what {
        Fact::Title => &mut r.title,
        Fact::Room => &mut r.room,
        Fact::Seat => &mut r.seat,
    }
}

fn fact(facts: &Facts, what: Fact) -> Option<String> {
    match what {
        Fact::Title => Some(facts.title.clone()),
        Fact::Room => facts.room.clone(),
        Fact::Seat => facts.seat.clone(),
    }
}

fn write(r: &mut Mine, m: Option<&Merged>, what: Fact, text: &str) -> Result<(), Refused> {
    let value = written(text);
    if what == Fact::Title && value.is_none() {
        return Err(Refused::NoName);
    }
    if !r.is_item() {
        match what {
            Fact::Title => r.facts.title = value.unwrap_or_default(),
            Fact::Room => r.facts.room = value,
            Fact::Seat => r.facts.seat = value,
        }
        return Ok(());
    }
    let seen = fact(&m.map_or_else(|| r.facts.clone(), facts), what);
    *slot(r, what) = (value != seen).then_some(Edit { value, seen });
    Ok(())
}

/// The IDs of an item, the main one first.
fn ids(m: &Merged) -> Vec<(Source, String)> {
    with(&[(m.deadline.source, m.deadline.source_id.clone())], m)
}

fn with(known: &[(Source, String)], m: &Merged) -> Vec<(Source, String)> {
    let new = m.sources.iter().filter(|s| !known.contains(s));
    known.iter().chain(new).cloned().collect()
}

/// After a check: lets her records follow their items. `before` is what was
/// saved before it.
pub fn follow(before: &[Merged], saved: &[Merged], mine: &mut [Mine]) {
    let pairs = pair(saved, mine);
    let mut taken: Vec<bool> = pairs.iter().map(Option::is_some).collect();
    for (m, r) in saved.iter().zip(&pairs) {
        let Some(r) = r.map(|r| &mut mine[r]) else { continue };
        let About::Item(known) = &r.about else { continue };
        // A second one that she never deleted is not deleted with the first.
        let shown_before = |s: &(Source, String)| {
            before
                .iter()
                .any(|b| b.sources.contains(s) && !b.sources.iter().all(|s| known.contains(s)))
        };
        if r.gone && m.sources.iter().any(|s| !known.contains(s) && shown_before(s)) {
            continue;
        }
        // Nor is one that was still to do finished with it.
        r.done &= !m.sources.iter().any(|s| !known.contains(s) && shown_before(s));
        r.about = About::Item(with(known, m));
        r.facts = facts(m);
    }
    for r in mine.iter_mut() {
        let key = |title: &str| merge::key_of(&r.course, title);
        let (names, added) = match &r.about {
            // The site gave it another ID, as when an outline is rewritten.
            About::Item(known) if !saved.iter().any(|m| m.sources.iter().any(|s| known.contains(s))) => {
                (key(&r.facts.title), false)
            }
            About::Added if !r.gone => (key(&r.facts.title), true),
            _ => continue,
        };
        let same_name = |m: &Merged| merge::key(&m.deadline) == names;
        let mut named = saved.iter().enumerate().filter(|(_, m)| {
            same_name(m)
                || (added
                    && m.deadline.sitting.is_some()
                    && m.deadline.course == r.course
                    && alike(&m.deadline.title, &r.facts.title))
        });
        let (Some((i, m)), None) = (named.next(), named.next()) else {
            continue;
        };
        if taken[i] || (!added && before.iter().any(|b| b.sources.iter().any(|s| m.sources.contains(s)))) {
            continue;
        }
        if added {
            // What she wrote herself has been published, for the same day. On
            // another day it may be something else, so both stay.
            let Some(at) = r.facts.at else { continue };
            if !m.dates.iter().any(|d| day_of(d.due_at) == at.day()) {
                continue;
            }
            let published = facts(m);
            let edit = |hers: &Option<String>, theirs: &Option<String>| {
                (hers.is_some() && !same_words(hers, theirs)).then(|| Edit {
                    value: hers.clone(),
                    seen: None,
                })
            };
            r.room = edit(&r.facts.room, &published.room);
            r.seat = edit(&r.facts.seat, &published.seat);
            let exact = m.dates.len() == 1
                && (at.all_day || dates(Some(m), None).published.is_some_and(|p| p.due_at == at.due_at));
            r.date = (!exact).then(|| Dated { at, seen: vec![] });
            if let Some(x) = &mut r.ext {
                x.seen = m.dates.iter().filter(|d| at.agrees(d)).cloned().collect();
            }
            r.about = About::Item(ids(m));
            r.facts = published;
        } else {
            r.about = About::Item(ids(m));
            r.facts = facts(m);
        }
        taken[i] = true;
    }
}

/// What a check changed, in the terms of what she sees.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct News {
    pub id: String,
    pub kind: Kind,
    /// The date it had, if it moved.
    pub was: Option<When>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    New,
    /// The date is another one, or it has one now.
    Moved,
    /// It has no date.
    Needs,
    /// The sites have begun to disagree.
    Two,
    /// A site gives another date than hers.
    Clash,
    /// The same for a room or seat.
    Differs,
    /// A room or seat was given out or changed.
    Place,
}

pub fn news(before: &[Entry], after: &[Entry]) -> Vec<News> {
    let found = after.iter().filter(|e| !e.gone).filter_map(|e| {
        let same = |b: &&Entry| {
            b.course == e.course
                && (b.id == e.id
                    || (e.record.is_some() && b.record == e.record)
                    || b.sources.iter().any(|s| e.sources.contains(s)))
        };
        // Its main site may have changed, or it was two things before.
        let was = before
            .iter()
            .filter(same)
            .find(|b| b.id == e.id)
            .or_else(|| before.iter().find(same));
        let news = |kind| {
            Some(News {
                id: e.id.clone(),
                kind,
                was: None,
            })
        };
        let waiting = |e: &Entry| !e.done && e.need.as_ref().is_some_and(|n| !n.later && n.noted.is_empty());
        // It is on the calendar as something else, which is told on its own.
        if e.need.as_ref().is_some_and(|n| !n.noted.is_empty()) {
            return None;
        }
        let Some(was) = was else {
            return news(if waiting(e) {
                Kind::Needs
            } else if e.open {
                Kind::Two
            } else {
                Kind::New
            });
        };
        if !e.clash.is_empty() && e.clash != was.clash {
            return news(Kind::Clash);
        }
        if e.open && was.two != e.two {
            return news(Kind::Two);
        }
        if waiting(e) && !waiting(was) {
            return news(Kind::Needs);
        }
        if e.when != was.when && e.when.is_some() {
            return Some(News {
                id: e.id.clone(),
                kind: Kind::Moved,
                was: was.when.clone(),
            });
        }
        if !e.differs.is_empty() && e.differs != was.differs {
            return news(Kind::Differs);
        }
        let place = |e: &Entry| (e.room.clone(), e.seat.clone(), e.directions.clone());
        (place(e) != place(was) && place(e) != Default::default()).then(|| News {
            id: e.id.clone(),
            kind: Kind::Place,
            was: None,
        })
    });
    found.collect()
}

/// How the version before this one saved her dates.
#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Before {
    dates: Vec<BeforeDate>,
    hidden: Vec<BeforeHidden>,
}

#[derive(Deserialize)]
enum BeforeAbout {
    Item(Source, String),
    Line(String),
}

#[derive(Deserialize)]
struct BeforeDate {
    course: String,
    about: BeforeAbout,
    title: String,
    due_at: DateTime<Utc>,
    all_day: bool,
}

#[derive(Deserialize)]
struct BeforeHidden {
    course: String,
    about: BeforeAbout,
    title: String,
}

impl Before {
    pub fn records(self, saved: &[Merged], first_id: i64) -> Vec<Mine> {
        let about = |a: BeforeAbout| match a {
            BeforeAbout::Item(source, id) => About::Item(vec![(source, id)]),
            BeforeAbout::Line(line) => About::Line(line),
        };
        let dates = self.dates.into_iter().map(|d| {
            let at = At {
                due_at: d.due_at,
                all_day: d.all_day,
                ends_at: None,
            };
            let about = about(d.about);
            let item = matches!(about, About::Item(_));
            let facts = Facts {
                title: d.title,
                at: (!item).then_some(at),
                ..Facts::default()
            };
            // No site had a date when she gave hers.
            Mine {
                date: item.then(|| Dated { at, seen: vec![] }),
                ..Mine::new(0, &d.course, about, facts)
            }
        });
        let hidden = self.hidden.into_iter().map(|h| {
            let mut r = Mine::new(
                0,
                &h.course,
                about(h.about),
                Facts {
                    title: h.title,
                    ..Facts::default()
                },
            );
            // Something without a date was hidden only until it got one.
            match saved.iter().find(|m| r.knows(m)) {
                Some(m) => r.later = Some(m.deadline.date_text.clone().unwrap_or_default()),
                None => r.gone = true,
            }
            r
        });
        dates
            .chain(hidden)
            .zip(first_id..)
            .map(|(r, id)| Mine { id, ..r })
            .collect()
    }
}

#[cfg(test)]
mod tests;
