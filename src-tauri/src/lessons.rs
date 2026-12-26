//! When and where classes are, from the class schedule of an outline.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate, NaiveTime};
use regex::Regex;
use serde::{Deserialize, Serialize};

/// One row of a class schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meeting {
    /// Such as "001".
    pub section: String,
    /// Such as "LEC".
    pub kind: String,
    /// Counted from 1, Monday.
    pub days: Vec<u8>,
    /// The first and last day of each stretch. One that starts and ends on the
    /// same day is that day alone. Breaks are between them.
    pub dates: Vec<(NaiveDate, NaiveDate)>,
    /// Such as "09:30".
    pub from: String,
    pub until: String,
    pub room: Option<String>,
}

/// Which section she is in, by course and then kind: "CS 136", "TUT", "102".
pub type Sections = BTreeMap<String, BTreeMap<String, String>>;

/// The rows of a schedule: course and section, days and dates, time, room.
/// Leaves out tests, which are deadlines, and any row that is not understood:
/// no class is better than a wrong one.
pub fn read(rows: impl Iterator<Item = Vec<String>>, year: i32, months: &RangeInclusive<u32>) -> Vec<Meeting> {
    let mut found: Vec<Meeting> = vec![];
    for row in rows {
        if let Some(meeting) = meeting(&row, year, months).filter(|m| !found.contains(m)) {
            found.push(meeting);
        }
    }
    found
}

fn meeting(row: &[String], year: i32, months: &RangeInclusive<u32>) -> Option<Meeting> {
    static SECTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{3})\s*\[([A-Z]{3})\]").unwrap());
    static TIMES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(\d{1,2}:\d{2}\s*[AP]M)\s*[-–]\s*(\d{1,2}:\d{2}\s*[AP]M)\s*$").unwrap());
    static DAYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(Mon|Tue|Wed|Thu|Fri|Sat|Sun)").unwrap());
    static DATES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b([A-Z][a-z]{2}) (\d{1,2})\b(?:\s*[-–]\s*([A-Z][a-z]{2}) (\d{1,2})\b)?").unwrap()
    });

    let [section, meets, times, rest @ ..] = row else {
        return None;
    };
    let section = SECTION.captures(section)?;
    if &section[2] == "TST" {
        return None;
    }
    let times = TIMES.captures(times)?;
    let clock = |t: &str| NaiveTime::parse_from_str(&t.replace(' ', ""), "%I:%M%p").ok();
    let (from, until) = (clock(&times[1])?, clock(&times[2])?);
    if from >= until {
        return None;
    }
    let mut days: Vec<u8> = DAYS
        .captures_iter(meets)
        .filter_map(|c| c[1].parse::<chrono::Weekday>().ok())
        .map(|d| d.number_from_monday() as u8)
        .collect();
    days.sort();
    days.dedup();

    let day = |month: &str, day: &str| {
        let month = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ]
        .iter()
        .position(|m| *m == month)?;
        NaiveDate::from_ymd_opt(year, month as u32 + 1, day.parse().ok()?).filter(|d| months.contains(&d.month()))
    };
    let dates: Option<Vec<_>> = DATES
        .captures_iter(meets)
        .map(|c| {
            let first = day(&c[1], &c[2])?;
            let last = match (c.get(3), c.get(4)) {
                (Some(m), Some(d)) => day(m.as_str(), d.as_str())?,
                _ => first,
            };
            (first <= last).then_some((first, last))
        })
        .collect();
    let dates = dates.filter(|d| !d.is_empty())?;
    // Only single dates do without days of the week.
    if days.is_empty() && dates.iter().any(|(a, b)| a != b) {
        return None;
    }
    let room = rest
        .first()
        .map(|r| r.trim())
        .filter(|r| !r.is_empty() && !r.eq_ignore_ascii_case("tba") && !r.eq_ignore_ascii_case("tbd"));
    let show = |t: NaiveTime| t.format("%H:%M").to_string();
    Some(Meeting {
        section: section[1].into(),
        kind: section[2].into(),
        days,
        dates,
        from: show(from),
        until: show(until),
        room: room.map(Into::into),
    })
}

/// A class of hers, for the calendar.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lesson {
    pub course: String,
    #[serde(flatten)]
    pub meeting: Meeting,
}

/// A course with more than one lecture, tutorial or lab to be in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub course: String,
    pub kind: String,
    /// Every section with its meetings.
    pub sections: Vec<(String, Vec<Meeting>)>,
    pub chosen: Option<String>,
}

/// Her classes, and which sections she could be in. A kind with several
/// sections shows nothing until she has said which is hers.
pub fn hers(all: &BTreeMap<String, Vec<Meeting>>, chosen: &Sections) -> (Vec<Lesson>, Vec<Choice>) {
    let (mut lessons, mut choices) = (vec![], vec![]);
    for (course, meetings) in all {
        let mut kinds: BTreeMap<&str, BTreeMap<&str, Vec<Meeting>>> = BTreeMap::new();
        for m in meetings {
            kinds
                .entry(&m.kind)
                .or_default()
                .entry(&m.section)
                .or_default()
                .push(m.clone());
        }
        for (kind, sections) in kinds {
            let said = chosen
                .get(course)
                .and_then(|k| k.get(kind))
                .filter(|s| sections.contains_key(s.as_str()));
            let mine = if sections.len() == 1 {
                sections.keys().next().copied()
            } else {
                said.map(String::as_str)
            };
            lessons.extend(mine.into_iter().flat_map(|s| &sections[s]).map(|m| Lesson {
                course: course.clone(),
                meeting: m.clone(),
            }));
            if sections.len() > 1 {
                choices.push(Choice {
                    course: course.clone(),
                    kind: kind.into(),
                    chosen: said.cloned(),
                    sections: sections.into_iter().map(|(s, m)| (s.to_owned(), m)).collect(),
                });
            }
        }
    }
    (lessons, choices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_one(meets: &str, time: &str, room: &str) -> Option<Meeting> {
        let row = ["CS 136 001 [LEC]", meets, time, room].map(String::from).to_vec();
        read([row].into_iter(), 2027, &(1..=4)).pop()
    }

    fn day(text: &str) -> NaiveDate {
        format!("2027-{text}").parse().unwrap()
    }

    #[test]
    fn a_weekly_class_with_a_break() {
        // The page says the days twice: for screen readers and for the eye.
        let m = read_one(
            "Tuesday, Thursday - Tue, Thu Jan 6 - Feb 12, Feb 22 - Apr 6",
            "08:30AM - 09:50AM",
            "QX 204",
        )
        .unwrap();
        assert_eq!(
            (m.section.as_str(), m.kind.as_str(), &m.days[..]),
            ("001", "LEC", &[2, 4][..])
        );
        assert_eq!(m.dates, [(day("01-06"), day("02-12")), (day("02-22"), day("04-06"))]);
        assert_eq!(
            (m.from.as_str(), m.until.as_str(), m.room.as_deref()),
            ("08:30", "09:50", Some("QX 204"))
        );
    }

    #[test]
    fn single_days_and_stretches_together() {
        let m = read_one(
            "Wednesdays - Wednesdays Mar 3 - Mar 10, Mar 31",
            "12:30PM - 01:20PM",
            "",
        )
        .unwrap();
        assert_eq!(m.dates, [(day("03-03"), day("03-10")), (day("03-31"), day("03-31"))]);
        assert_eq!((m.from.as_str(), m.room), ("12:30", None));
        assert_eq!(
            read_one("Jan 15", "02:30PM - 04:20PM", "TBA").unwrap().days,
            Vec::<u8>::new()
        );
    }

    #[test]
    fn what_is_not_understood_is_left_out() {
        for (meets, time) in [
            ("Tue, Thu Jan 6 - Apr 6", "TBA"),
            ("Tue, Thu Jan 6 - Apr 6", "10:00AM - 09:00AM"),
            ("Tue, Thu", "08:30AM - 09:50AM"),
            ("Jan 6 - Apr 6", "08:30AM - 09:50AM"),
            // Another semester, a day that doesn't exist, the wrong way round.
            ("Tue Sep 6 - Dec 6", "08:30AM - 09:50AM"),
            ("Tue Feb 30", "08:30AM - 09:50AM"),
            ("Tue Apr 6 - Jan 6", "08:30AM - 09:50AM"),
        ] {
            assert_eq!(read_one(meets, time, "QX 1"), None, "{meets} {time}");
        }
        let test = ["CS 136 101 [TST]", "Mon Feb 1", "07:00PM - 08:50PM", ""]
            .map(String::from)
            .to_vec();
        assert_eq!(
            read([test, vec![], vec!["CS 136".into()]].into_iter(), 2027, &(1..=4)),
            []
        );
    }

    fn sections(names: &[(&str, &str)]) -> BTreeMap<String, Vec<Meeting>> {
        let one = read_one("Tue Jan 6 - Apr 6", "08:30AM - 09:50AM", "QX 1").unwrap();
        let all = names.iter().map(|(kind, section)| Meeting {
            kind: kind.to_string(),
            section: section.to_string(),
            ..one.clone()
        });
        BTreeMap::from([("CS 136".into(), all.collect())])
    }

    #[test]
    fn the_only_section_is_hers() {
        let (lessons, choices) = hers(
            &sections(&[("LEC", "001"), ("LEC", "001"), ("TUT", "101")]),
            &Sections::new(),
        );
        assert_eq!((lessons.len(), choices.len()), (3, 0), "one section can meet twice");
    }

    #[test]
    fn with_several_sections_she_says_which() {
        let all = sections(&[("LEC", "001"), ("LEC", "002"), ("TUT", "101")]);
        let pick = |s: &str| Sections::from([("CS 136".into(), BTreeMap::from([("LEC".into(), s.into())]))]);
        let (lessons, choices) = hers(&all, &Sections::new());
        assert_eq!((lessons.len(), choices.len(), &choices[0].chosen), (1, 1, &None));
        assert_eq!(
            choices[0].sections.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(),
            ["001", "002"]
        );
        let (lessons, choices) = hers(&all, &pick("002"));
        assert_eq!((lessons.len(), choices[0].chosen.as_deref()), (2, Some("002")));
        // Her section has been cancelled: ask again.
        let (lessons, choices) = hers(&all, &pick("003"));
        assert_eq!((lessons.len(), &choices[0].chosen), (1, &None));
    }
}
