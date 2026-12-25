//! Dates the student adds. They are kept apart from the saved deadlines, so
//! checking again can never change or remove them.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Utc};
use chrono_tz::America::Toronto;
use serde::{Deserialize, Serialize};

use crate::merge::{self, Merged};
use crate::odyssey::alike;
use crate::suggest::{self, Suggestion};
use crate::term::Term;
use crate::types::{Deadline, Source};

/// What the student gave a date to, or hid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum About {
    /// A deadline without a date.
    Item(Source, String),
    /// A line of the outline.
    Line(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OwnDate {
    pub id: u64,
    pub course: String,
    pub about: About,
    pub title: String,
    pub due_at: DateTime<Utc>,
    pub all_day: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hidden {
    pub course: String,
    pub about: About,
    pub title: String,
}

/// Everything the student decided in one semester.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub dates: Vec<OwnDate>,
    pub hidden: Vec<Hidden>,
}

/// The unclear lines of each course's outline.
pub type Lines = BTreeMap<String, Vec<String>>;

/// A deadline as the main window shows it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub merged: Merged,
    pub about: About,
    /// The ID of the student's date, if that is the date shown.
    pub own: Option<u64>,
    /// The student's date, if a different one has been published since.
    pub replaced: Option<OwnDate>,
    pub suggested: Vec<Suggestion>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Unclear {
    pub course: String,
    pub line: String,
    pub title: Option<String>,
    pub suggested: Vec<Suggestion>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct View {
    pub deadlines: Vec<Shown>,
    pub unclear: Vec<Unclear>,
    pub hidden: Vec<Hidden>,
}

/// Reads "2026-10-05" and "23:59" as Waterloo time. `None` if there is no such
/// time, or the year can't be meant.
pub fn date(day: &str, time: Option<&str>, term: Term) -> Option<(DateTime<Utc>, bool)> {
    let day: NaiveDate = day.parse().ok()?;
    let clock = match time {
        Some(t) => NaiveTime::parse_from_str(t, "%H:%M").ok()?,
        None => NaiveTime::MIN,
    };
    if (day.year() - term.year()).abs() > 1 {
        return None;
    }
    let at = day.and_time(clock).and_local_timezone(Toronto).earliest()?;
    Some((at.with_timezone(&Utc), time.is_none()))
}

impl Own {
    /// Adds a date, or changes the one with this ID.
    pub fn set(&mut self, id: Option<u64>, course: String, about: About, title: String, at: (DateTime<Utc>, bool)) {
        let id = id.unwrap_or_else(|| self.dates.iter().map(|d| d.id).max().unwrap_or(0) + 1);
        let new = OwnDate { id, course, about, title, due_at: at.0, all_day: at.1 };
        // An item has one date. A line may have several.
        let is_old = |d: &OwnDate| {
            d.id == id || (d.course == new.course && d.about == new.about && matches!(d.about, About::Item(..)))
        };
        match self.dates.iter().position(is_old) {
            Some(i) => self.dates[i] = new,
            None => self.dates.push(new),
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.dates.retain(|d| d.id != id);
    }

    pub fn hide(&mut self, item: Hidden, hide: bool) {
        self.hidden.retain(|h| h.course != item.course || h.about != item.about);
        if hide {
            self.hidden.push(item);
        }
    }
}

fn day(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Toronto).date_naive()
}

/// All the days in order, each once.
fn each_day(found: Vec<Vec<Suggestion>>) -> Vec<Suggestion> {
    let mut all = found.concat();
    all.sort_by_key(|s| s.day);
    all.dedup_by_key(|s| s.day);
    all
}

/// Puts the student's own dates into the saved deadlines.
pub fn view(saved: Vec<Merged>, own: Own, lines: Lines, term: Term) -> View {
    let Own { mut dates, hidden } = own;
    let mut view = View::default();

    for mut merged in saved {
        let is_this = |course: &str, about: &About| {
            let known = |s: Source, id: &str| merged.sources.iter().any(|(a, b)| *a == s && b == id);
            course == merged.deadline.course && matches!(about, About::Item(s, id) if known(*s, id))
        };
        let mine = dates.iter().position(|d| is_this(&d.course, &d.about)).map(|i| dates.remove(i));
        let hide = hidden.iter().find(|h| is_this(&h.course, &h.about));

        let d = &mut merged.deadline;
        let about = About::Item(d.source, d.source_id.clone());
        let (mut own, mut replaced, mut suggested) = (None, None, vec![]);
        match (d.due_at, mine) {
            (Some(due), Some(mine)) => replaced = Some(mine).filter(|m| day(m.due_at) != day(due)),
            (Some(_), None) => {}
            (None, Some(mine)) => {
                own = Some(mine.id);
                (d.due_at, d.all_day) = (Some(mine.due_at), mine.all_day);
            }
            (None, None) => {
                if let Some(h) = hide {
                    view.hidden.push(h.clone());
                    continue;
                }
                let text = d.date_text.as_deref().unwrap_or_default();
                suggested = each_day(suggest::dates(text, term));
            }
        }
        view.deadlines.push(Shown { merged, about, own, replaced, suggested });
    }

    for (course, lines) in lines {
        for line in lines {
            let about = About::Line(line.clone());
            if let Some(h) = hidden.iter().find(|h| h.course == course && h.about == about) {
                view.hidden.push(h.clone());
                continue;
            }
            let used: Vec<_> =
                dates.iter().filter(|d| d.course == course && d.about == about).map(|d| day(d.due_at)).collect();
            let mut found = suggest::dates(&line, term);
            let several = found.len() > 1;
            found.retain(|days| !days.iter().any(|s| used.contains(&s.day)));
            if used.is_empty() || (several && !found.is_empty()) {
                let title = suggest::title(&line);
                view.unclear.push(Unclear { course: course.clone(), line, title, suggested: each_day(found) });
            }
        }
    }

    // From lines, and for items that are no longer there.
    for mine in dates {
        let (source, source_id, date_text) = match &mine.about {
            About::Item(source, id) => (*source, id.clone(), None),
            About::Line(line) => (Source::Outline, format!("own/{}", mine.id), Some(line.clone())),
        };
        let deadline = Deadline {
            source,
            source_id,
            course: mine.course,
            title: mine.title,
            due_at: Some(mine.due_at),
            all_day: mine.all_day,
            closes_at: None,
            weight: None,
            date_text,
            sitting: None,
        };
        // It may have been published under the same name since.
        let published = view.deadlines.iter().any(|s| {
            let d = &s.merged.deadline;
            let same_exam = d.sitting.is_some() && d.course == deadline.course && alike(&d.title, &deadline.title);
            s.own.is_none()
                && (same_exam || merge::key(d) == merge::key(&deadline))
                && d.due_at.map(day) == deadline.due_at.map(day)
        });
        if !published {
            let merged = Merged { deadline, sources: vec![], other_date: None };
            let shown = Shown { merged, about: mine.about, own: Some(mine.id), replaced: None, suggested: vec![] };
            view.deadlines.push(shown);
        }
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::merge;

    const LINE: &str = "Hand in the lab 1 report on Oct 5.";
    const TWO: &str = "Midterms are on Oct 5 and Nov 9";

    fn fall() -> Term {
        Term::from_code("1269").unwrap()
    }

    fn at(day: &str) -> (DateTime<Utc>, bool) {
        date(day, None, fall()).unwrap()
    }

    fn item(title: &str, day: Option<&str>) -> Deadline {
        Deadline {
            source: Source::Outline,
            source_id: format!("Fall 2026/{title}"),
            course: "CS 136".into(),
            title: title.into(),
            due_at: day.map(|d| at(d).0),
            all_day: day.is_some(),
            closes_at: None,
            weight: None,
            date_text: day.is_none().then(|| "Week 5, Oct 5-9".into()),
            sitting: None,
        }
    }

    fn quiz() -> About {
        About::Item(Source::Outline, "Fall 2026/Quiz 2".into())
    }

    fn line(text: &str) -> About {
        About::Line(text.into())
    }

    fn look(saved: Vec<Deadline>, own: &Own, lines: &[&str]) -> View {
        let own = serde_json::from_str(&serde_json::to_string(own).unwrap()).unwrap();
        let lines = Lines::from([("CS 136".into(), lines.iter().map(|&l| l.into()).collect())]);
        view(merge(vec![], saved), own, lines, fall())
    }

    /// Each deadline as "title day", with "*" for the student's own.
    fn list(view: &View) -> Vec<String> {
        let show = |s: &Shown| {
            let d = &s.merged.deadline;
            let day = d.due_at.map(|t| t.with_timezone(&Toronto).format("%b %-d").to_string());
            format!("{} {}{}", d.title, day.unwrap_or("?".into()), if s.own.is_some() { "*" } else { "" })
        };
        view.deadlines.iter().map(show).collect()
    }

    #[test]
    fn a_date_is_in_waterloo_time() {
        let show = |day, time| date(day, time, fall()).map(|(t, all)| (t.to_rfc3339(), all));
        assert_eq!(show("2026-10-05", None), Some(("2026-10-05T04:00:00+00:00".into(), true)));
        assert_eq!(show("2026-11-09", Some("23:59")), Some(("2026-11-10T04:59:00+00:00".into(), false)));
        for (day, time) in [("0026-10-05", None), ("2062-10-05", None), ("Oct 5", None), ("2026-10-05", Some("7 pm"))] {
            assert_eq!(show(day, time), None, "{day}");
        }
    }

    #[test]
    fn an_undated_item_takes_the_students_date() {
        let mut own = Own::default();
        let before = look(vec![item("Quiz 2", None)], &own, &[]);
        assert_eq!(list(&before), ["Quiz 2 ?"]);
        assert_eq!(before.deadlines[0].suggested.len(), 5);
        assert_eq!(before.deadlines[0].about, quiz());

        own.set(None, "CS 136".into(), quiz(), "Quiz 2".into(), at("2026-10-06"));
        let after = look(vec![item("Quiz 2", None)], &own, &[]);
        assert_eq!(list(&after), ["Quiz 2 Oct 6*"]);
        // Again, without an ID: still one date.
        own.set(None, "CS 136".into(), quiz(), "Quiz 2".into(), at("2026-10-07"));
        assert_eq!(list(&look(vec![item("Quiz 2", None)], &own, &[])), ["Quiz 2 Oct 7*"]);
        own.remove(own.dates[0].id);
        assert_eq!(list(&look(vec![item("Quiz 2", None)], &own, &[])), ["Quiz 2 ?"]);
    }

    #[test]
    fn a_published_date_wins_and_says_so() {
        let mut own = Own::default();
        own.set(None, "CS 136".into(), quiz(), "Quiz 2".into(), at("2026-10-06"));
        let moved = look(vec![item("Quiz 2", Some("2026-10-08"))], &own, &[]);
        assert_eq!(list(&moved), ["Quiz 2 Oct 8"]);
        assert_eq!(moved.deadlines[0].replaced, Some(own.dates[0].clone()));
        let agreed = look(vec![item("Quiz 2", Some("2026-10-06"))], &own, &[]);
        assert_eq!((list(&agreed), &agreed.deadlines[0].replaced), (vec!["Quiz 2 Oct 6".into()], &None));
    }

    #[test]
    fn a_students_date_outlives_its_item() {
        let mut own = Own::default();
        own.set(None, "CS 136".into(), quiz(), "Quiz 2".into(), at("2026-10-06"));
        assert_eq!(list(&look(vec![], &own, &[])), ["Quiz 2 Oct 6*"]);
        own.set(None, "CS 136".into(), line(LINE), "Lab 1".into(), at("2026-10-05"));
        assert_eq!(list(&look(vec![], &own, &[])), ["Quiz 2 Oct 6*", "Lab 1 Oct 5*"]);
    }

    #[test]
    fn an_unclear_line_becomes_a_deadline() {
        let mut own = Own::default();
        let before = look(vec![], &own, &[LINE]);
        assert_eq!(before.unclear.len(), 1);
        assert_eq!(before.unclear[0].title.as_deref(), Some("Lab 1"));
        assert_eq!(before.unclear[0].suggested.len(), 1);

        own.set(None, "CS 136".into(), line(LINE), "Lab 1".into(), at("2026-10-05"));
        let after = look(vec![], &own, &[LINE]);
        assert_eq!((list(&after), after.unclear.len()), (vec!["Lab 1 Oct 5*".into()], 0));
        assert_eq!(after.deadlines[0].merged.deadline.date_text.as_deref(), Some(LINE));

        let id = after.deadlines[0].own;
        own.set(id, "CS 136".into(), line(LINE), "Lab report".into(), at("2026-10-06"));
        assert_eq!(list(&look(vec![], &own, &[LINE])), ["Lab report Oct 6*"]);
    }

    #[test]
    fn a_line_with_two_dates_stays_until_both_are_used() {
        let mut own = Own::default();
        own.set(None, "CS 136".into(), line(TWO), "Midterm 1".into(), at("2026-10-05"));
        let half = look(vec![], &own, &[TWO]);
        assert_eq!(half.unclear[0].suggested, [Suggestion { day: "2026-11-09".parse().unwrap(), time: None }]);
        own.set(None, "CS 136".into(), line(TWO), "Midterm 2".into(), at("2026-11-09"));
        let done = look(vec![], &own, &[TWO]);
        assert_eq!((list(&done), done.unclear.len()), (vec!["Midterm 1 Oct 5*".into(), "Midterm 2 Nov 9*".into()], 0));
    }

    #[test]
    fn overlapping_weeks_offer_each_day_once() {
        let view = look(vec![], &Own::default(), &["Week 7 (Oct 19-23), first half of midterm week (Oct 21-27)"]);
        let days: Vec<_> = view.unclear[0].suggested.iter().map(|s| s.day.format("%-d").to_string()).collect();
        assert_eq!(days, ["19", "20", "21", "22", "23", "26", "27"]);
    }

    #[test]
    fn the_same_deadline_is_not_listed_twice() {
        let mut own = Own::default();
        own.set(None, "CS 136".into(), line(LINE), "Lab 1".into(), at("2026-10-05"));
        assert_eq!(list(&look(vec![item("LAB #1", Some("2026-10-05"))], &own, &[])), ["LAB #1 Oct 5"]);
        // On another day it may be something else, so both are shown.
        let both = look(vec![item("Lab 1", Some("2026-10-19"))], &own, &[]);
        assert_eq!(list(&both), ["Lab 1 Oct 19", "Lab 1 Oct 5*"]);
    }

    #[test]
    fn hidden_things_can_come_back() {
        let mut own = Own::default();
        let hidden = |about, title: &str| Hidden { course: "CS 136".into(), about, title: title.into() };
        own.hide(hidden(quiz(), "Quiz 2"), true);
        own.hide(hidden(line(LINE), LINE), true);
        own.hide(hidden(line(LINE), LINE), true);
        let view = look(vec![item("Quiz 2", None)], &own, &[LINE]);
        assert_eq!((view.deadlines.len(), view.unclear.len(), view.hidden.len()), (0, 0, 2));

        let dated = look(vec![item("Quiz 2", Some("2026-10-08"))], &own, &[LINE]);
        assert_eq!(list(&dated), ["Quiz 2 Oct 8"], "a real date is never hidden");
        assert_eq!(dated.hidden.len(), 1);

        own.hide(hidden(quiz(), "Quiz 2"), false);
        assert_eq!(list(&look(vec![item("Quiz 2", None)], &own, &[LINE])), ["Quiz 2 ?"]);
    }

    #[test]
    fn a_students_date_gives_way_to_the_same_exam() {
        let mut own = Own::default();
        own.set(None, "CS 136".into(), line(LINE), "Midterm test".into(), at("2026-10-05"));
        let mut exam = item("Midterm 1", Some("2026-10-05"));
        assert_eq!(look(vec![exam.clone()], &own, &[]).deadlines.len(), 2);
        exam.sitting = Some(Default::default());
        assert_eq!(list(&look(vec![exam], &own, &[])), ["Midterm 1 Oct 5"]);
    }
}
