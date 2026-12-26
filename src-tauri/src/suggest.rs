//! Dates and a name to offer for a line the app could not read for certain.
//! These are only ever offered. The student picks one, or none.

use std::ops::Range;
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate, Weekday};
use regex::Regex;
use serde::Serialize;

use crate::outline::{named_day, take_time, ANY_DATE, DATES, TASK};
use crate::term::Term;

/// A date to offer. The time is there only if the line gives a clear one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    pub day: NaiveDate,
    /// Such as "23:59".
    pub time: Option<String>,
}

/// The dates in a line. Each inner list is one date, or the days of one range.
pub fn dates(text: &str, term: Term) -> Vec<Vec<Suggestion>> {
    let mut text = text
        .to_lowercase()
        .replace("a.m.", "am")
        .replace("p.m.", "pm")
        .replace(['–', '—'], "-");
    let mut found = named(&text, term);
    if found.is_empty() {
        found = slashed(&text, term);
    }
    for (range, _) in &found {
        text.replace_range(range.clone(), &" ".repeat(range.len()));
    }
    // With several dates or times, nothing says which belong together.
    let mut time = take_time(&mut text).filter(|_| found.len() == 1).flatten();
    if take_time(&mut text).is_some() {
        time = None;
    }
    let time = time.map(|t| t.format("%H:%M").to_string());
    let offer = |day| Suggestion {
        day,
        time: time.clone(),
    };
    found
        .into_iter()
        .map(|(_, days)| days.into_iter().map(offer).collect())
        .collect()
}

type Found = Vec<(Range<usize>, Vec<NaiveDate>)>;

/// Dates with the name of a month, or like "2026-10-05".
fn named(text: &str, term: Term) -> Found {
    static JOINED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:-|to|until|through)\s*$").unwrap());
    static LAST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(?:-|to)\s*(\d{1,2})(?:st|nd|rd|th)?\b(\s*(?:[:%]|am\b|pm\b))?").unwrap());
    static FIRST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})(?:st|nd|rd|th)?(?:-| to )$").unwrap());

    let in_term = |day: &NaiveDate| day.year() == term.year() && term.months().contains(&day.month());
    let mut found: Found = vec![];
    // Where a range that could still go on ends, and its first day.
    let mut open: Option<(usize, NaiveDate)> = None;
    for date in ANY_DATE.find_iter(text) {
        let captures = DATES.iter().find_map(|r| r.captures(date.as_str()));
        let day = captures
            .and_then(|c| named_day(&c, term.year(), &term.months()))
            .filter(in_term);
        let Some(day) = day else {
            open = None;
            continue;
        };
        if let Some((_, start)) = open.filter(|(end, start)| JOINED.is_match(&text[*end..date.start()]) && *start < day)
        {
            let (range, days) = found.last_mut().expect("a range starts with a date");
            *range = range.start..date.end();
            *days = span(start, day);
            open = None;
            continue;
        }

        let number = |c: regex::Captures| c[1].parse().ok().and_then(|d| day.with_day(d));
        let day_first = date.as_str().starts_with(|c: char| c.is_ascii_digit());
        let before = FIRST
            .captures(&text[..date.start()])
            .filter(|_| day_first && !date.as_str().contains('-'));
        let after = LAST
            .captures(&text[date.end()..])
            .filter(|c| !day_first && c.get(2).is_none());
        let before = before.map(|c| (c[0].len(), number(c)));
        let after = after.map(|c| (c[0].len(), number(c)));
        let entry = match (before, after) {
            (Some((len, Some(first))), _) if first < day => (date.start() - len..date.end(), span(first, day)),
            (_, Some((len, Some(last)))) if last > day => (date.start()..date.end() + len, span(day, last)),
            _ => {
                open = Some((date.end(), day));
                (date.range(), vec![day])
            }
        };
        if entry.1.len() > 1 {
            open = None;
        }
        found.push(entry);
    }
    let mut seen: Vec<Vec<NaiveDate>> = vec![];
    found.retain(|(_, days)| {
        let new = !seen.contains(days);
        seen.push(days.clone());
        new
    });
    found
}

/// Dates like "10/5", which may be the 10th of May or October 5.
fn slashed(text: &str, term: Term) -> Found {
    static SLASHED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})/(\d{1,2})\b").unwrap());
    let days = SLASHED.captures_iter(text).filter_map(|c| {
        let (a, b): (u32, u32) = (c[1].parse().ok()?, c[2].parse().ok()?);
        let read = |month, day| {
            term.months()
                .contains(&month)
                .then(|| NaiveDate::from_ymd_opt(term.year(), month, day))
                .flatten()
        };
        let mut days: Vec<_> = [read(a, b), read(b, a)].into_iter().flatten().collect();
        days.sort();
        days.dedup();
        (!days.is_empty()).then(|| (c.get(0).unwrap().range(), days))
    });
    days.collect()
}

/// The first and last day, and the weekdays between if it is about a week.
fn span(first: NaiveDate, last: NaiveDate) -> Vec<NaiveDate> {
    if (last - first).num_days() > 7 {
        return vec![first, last];
    }
    let weekend = |d: &NaiveDate| matches!(d.weekday(), Weekday::Sat | Weekday::Sun);
    first
        .iter_days()
        .take_while(|d| *d <= last)
        .filter(|d| *d == first || *d == last || !weekend(d))
        .collect()
}

/// What the line seems to be about, such as "Lab 3".
pub fn title(line: &str) -> Option<String> {
    let names = named_work(line);
    let (_, name) = names.iter().find(|(numbered, _)| *numbered).or(names.first())?;
    let name = name.replace("- ", "-");
    let mut letters = name.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}

/// Every piece of work that the line names.
pub fn names(line: &str) -> Vec<String> {
    named_work(line).into_iter().map(|(_, name)| name).collect()
}

/// The same, and whether each has a number.
fn named_work(line: &str) -> Vec<(bool, String)> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)\b(?:mini-\s?)?{TASK}\b(?P<n>\s*#?\s*\d{{1,2}}\b(?P<not>\s*(?:[:/%]\d?|am\b|pm\b))?)?"
        ))
        .unwrap()
    });
    let names = NAME.captures_iter(line).map(|c| {
        let number = c
            .name("n")
            .filter(|_| c.name("not").is_none_or(|n| n.as_str().trim() == ":"));
        let end = number.map_or(c.name("n").map_or(c[0].len(), |n| c[0].len() - n.len()), |_| {
            c[0].len() - c.name("not").map_or(0, |n| n.len())
        });
        (number.is_some(), c[0][..end].to_owned())
    });
    names.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Oct 5 | Oct 6 23:59", with "/" between separate dates.
    fn offered(text: &str) -> String {
        let show = |s: &Suggestion| {
            let time = s.time.as_ref().map(|t| format!(" {t}")).unwrap_or_default();
            format!("{}{time}", s.day.format("%b %-d"))
        };
        let found = dates(text, Term::from_code("1269").unwrap());
        found
            .iter()
            .map(|g| g.iter().map(show).collect::<Vec<_>>().join(" | "))
            .collect::<Vec<_>>()
            .join(" / ")
    }

    #[test]
    fn dates_in_a_line_are_offered() {
        for (line, expected) in [
            ("Hand in the lab 1 report on Sept 18.", "Sep 18"),
            ("Report due Oct. 5th at 11:59 p.m.", "Oct 5 23:59"),
            ("Midterms are on Oct 5 and Nov 9", "Oct 5 / Nov 9"),
            ("Submit by 2026-10-05, not 2026-10-05", "Oct 5"),
            ("Report due 10/5", "Oct 5"),
            ("Report due 10/11", "Oct 11 | Nov 10"),
            // Morning or evening?
            ("Test on Oct 5 at 7:00", "Oct 5"),
            // Which date is the time for?
            ("Tests on Oct 5 and Nov 9 at 7 pm", "Oct 5 / Nov 9"),
            ("Two tests on Oct 5, 9 am and 7 pm", "Oct 5"),
            // Not in this semester, so the year would be a guess.
            ("Essay due Jan 5", ""),
            ("Essay due October 5, 2025", ""),
            ("Labs are due every Friday", ""),
            ("Feb 30 and Nov 31", ""),
        ] {
            assert_eq!(offered(line), expected, "{line}");
        }
    }

    #[test]
    fn a_week_offers_its_school_days() {
        let week = "Oct 5 | Oct 6 | Oct 7 | Oct 8 | Oct 9";
        for line in [
            "Week 5, Oct 5-9, Quiz 2",
            "Week 5, Oct 5 – Oct 9, Quiz 2",
            "Quiz 2 in the week of October 5 to 9",
            "5-9 October, Quiz 2",
            "Oct 5 - 11, Quiz 2",
        ] {
            let expected = if line.contains("11") {
                format!("{week} | Oct 11")
            } else {
                week.to_owned()
            };
            assert_eq!(offered(line), expected, "{line}");
        }
        assert_eq!(offered("Sept 28 - Oct 2"), "Sep 28 | Sep 29 | Sep 30 | Oct 1 | Oct 2");
        assert_eq!(offered("Project, Oct 5 - Nov 20"), "Oct 5 | Nov 20", "too long to list");
        assert_eq!(offered("Quiz on Oct 5 - 10%"), "Oct 5");
        assert_eq!(offered("Test on Oct 5 - 7:00 pm"), "Oct 5 19:00");
        assert_eq!(offered("Test on Oct 5 - 7 pm"), "Oct 5 19:00");
    }

    #[test]
    fn a_name_is_offered() {
        for (line, expected) in [
            ("Hand in the lab 1 report on Sept 18.", Some("Lab 1")),
            ("We expect quiz 2 on Sept 18.", Some("Quiz 2")),
            ("Assignments: assignment #3 is due Oct 5", Some("Assignment #3")),
            ("The final exam is on Dec 10", Some("Final exam")),
            ("Your project is due Oct 5", Some("Project")),
            ("Present Mini- Project 2, start next", Some("Mini-Project 2")),
            ("Midterm 20%, Oct 5", Some("Midterm")),
            ("Hand everything in by Oct 5", None),
            ("The latest protest was on Oct 5", None),
        ] {
            assert_eq!(title(line).as_deref(), expected, "{line}");
        }
    }
}
