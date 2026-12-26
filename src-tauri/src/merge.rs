//! Combine sources into one list, and pair each check with what is saved.

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use chrono_tz::America::Toronto;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::types::{Deadline, Source};

/// A date that one source gave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceDate {
    pub source: Source,
    pub due_at: DateTime<Utc>,
    pub all_day: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Merged {
    /// `source` and `source_id` here name the item that supplied `due_at`.
    pub deadline: Deadline,
    /// Every item that fed this one. At most one per source.
    pub sources: Vec<(Source, String)>,
    /// Set when two sources disagree. The first date stays in `deadline`.
    pub other_date: Option<SourceDate>,
    /// What each source says, also where they agree. At most one per source.
    pub dates: Vec<SourceDate>,
}

/// Matches on the same course and the same title, ignoring case and
/// punctuation. Anything less certain stays as separate items.
///
/// `learn` may hold dropbox, quiz and calendar items together.
pub fn merge(learn: Vec<Deadline>, outline: Vec<Deadline>) -> Vec<Merged> {
    let mut groups: Vec<(Key, Vec<Deadline>)> = vec![];
    for item in learn.into_iter().chain(outline) {
        let key = key(&item);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, items)) => items.push(item),
            None => groups.push((key, vec![item])),
        }
    }

    let mut merged = vec![];
    for (_, mut items) in groups {
        items.sort_by_key(|d| d.source);
        join_closing(&mut items);
        // Two "Reflection" items in one source: no way to tell which is which.
        if items.windows(2).any(|w| w[0].source == w[1].source) {
            merged.extend(items.into_iter().map(|d| combine(vec![d])));
        } else {
            merged.push(combine(items));
        }
    }
    merged
}

/// A calendar lists a quiz's due date and closing date as two entries. Joins
/// them, unless a source has more than one such pair under the same title.
fn join_closing(items: &mut Vec<Deadline>) {
    let only_closes = |d: &Deadline| d.due_at.is_none() && d.closes_at.is_some();
    let mut i = 0;
    while i < items.len() {
        let end = i + items[i..].iter().take_while(|d| d.source == items[i].source).count();
        if end - i == 2 && only_closes(&items[i]) != only_closes(&items[i + 1]) {
            let closing = if only_closes(&items[i]) { i } else { i + 1 };
            let closes_at = items.remove(closing).closes_at;
            items[i].closes_at = items[i].closes_at.or(closes_at);
            i += 1;
        } else {
            i = end;
        }
    }
}

/// What one fresh item does to the saved list.
pub(crate) struct Update {
    /// Positions of the saved items it replaces. Empty for a new item.
    pub before: Vec<usize>,
    pub after: Merged,
}

/// Pairs each fresh item with the saved items it continues. A saved item is
/// used at most once, so two fresh items can never collapse into one.
pub(crate) fn reconcile(saved: &[Merged], fresh: &[Merged]) -> Vec<Update> {
    let mut before: Vec<Vec<usize>> = vec![vec![]; fresh.len()];
    let mut unmatched = vec![];

    // By source ID, preferring the item that supplied the saved date.
    for (i, s) in saved.iter().enumerate() {
        let same_course = |f: &Merged| key(&f.deadline).0 == key(&s.deadline).0;
        let main = (s.deadline.source, s.deadline.source_id.clone());
        let found = fresh
            .iter()
            .position(|f| same_course(f) && f.sources.contains(&main))
            .or_else(|| {
                fresh
                    .iter()
                    .position(|f| same_course(f) && f.sources.iter().any(|x| s.sources.contains(x)))
            });
        match found {
            Some(f) => before[f].push(i),
            None => unmatched.push(i),
        }
    }

    // By title, for an item first seen in one source and now in another.
    for i in unmatched {
        let k = key(&saved[i].deadline);
        let unique = |list: &[Merged]| list.iter().filter(|m| key(&m.deadline) == k).count() == 1;
        if !unique(saved) || !unique(fresh) {
            continue;
        }
        let f = fresh.iter().position(|m| key(&m.deadline) == k).unwrap();
        let shares_source = fresh[f]
            .sources
            .iter()
            .any(|(a, _)| saved[i].sources.iter().any(|(b, _)| a == b));
        if before[f].is_empty() && !shares_source {
            before[f].push(i);
        }
    }

    before
        .into_iter()
        .zip(fresh)
        .map(|(before, f)| Update {
            after: before.iter().fold(f.clone(), |m, &i| carry_over(&saved[i], m, fresh)),
            before,
        })
        .collect()
}

/// Keeps what the saved item knew from sources that this check did not see.
fn carry_over(saved: &Merged, fresh: Merged, all_fresh: &[Merged]) -> Merged {
    let missing: Vec<_> = saved
        .sources
        .iter()
        .filter(|(source, _)| !fresh.sources.iter().any(|(s, _)| s == source))
        .filter(|x| {
            !all_fresh
                .iter()
                .any(|f| key(&f.deadline).0 == key(&saved.deadline).0 && f.sources.contains(x))
        })
        .cloned()
        .collect();
    if missing.is_empty() {
        return fresh;
    }

    let mut dates = fresh.dates.clone();
    let main = source_date(&saved.deadline);
    let site = |s: Source| s.site();
    dates.extend(
        saved
            .dates
            .iter()
            .filter(|&d| {
                // Two parts of LEARN that agreed before are one voice: the part that
                // was read now speaks for both.
                let spoken_for = main.as_ref().is_some_and(|m| agree(m, d))
                    && fresh.sources.iter().any(|(s, _)| site(*s) == site(d.source));
                missing.iter().any(|(s, _)| *s == d.source) && !spoken_for
            })
            .cloned(),
    );
    let mut deadline = fresh.deadline;
    if missing.iter().any(|(s, _)| *s == Source::Odyssey) {
        // The others were renamed to match it.
        deadline.title = saved.deadline.title.clone();
    }
    let mut sources = fresh.sources;
    sources.extend(missing);
    deadline.weight = deadline.weight.or_else(|| saved.deadline.weight.clone());
    deadline.closes_at = deadline.closes_at.or(saved.deadline.closes_at);
    deadline.date_text = deadline.date_text.or_else(|| saved.deadline.date_text.clone());
    deadline.sitting = deadline.sitting.or_else(|| saved.deadline.sitting.clone());
    build(deadline, sources, dates)
}

fn source_date(d: &Deadline) -> Option<SourceDate> {
    d.due_at.map(|due_at| SourceDate {
        source: d.source,
        due_at,
        all_day: d.all_day,
    })
}

/// An item as it was saved. Earlier versions kept only the dates that differ.
pub(crate) fn saved(
    deadline: Deadline,
    sources: Vec<(Source, String)>,
    other_date: Option<SourceDate>,
    dates: Option<Vec<SourceDate>>,
) -> Merged {
    let dates = dates.unwrap_or_else(|| source_date(&deadline).into_iter().chain(other_date.clone()).collect());
    Merged {
        deadline,
        sources,
        other_date,
        dates,
    }
}

/// Combines items that are known to be the same deadline, most trusted first.
fn combine(items: Vec<Deadline>) -> Merged {
    let sources = items.iter().map(|d| (d.source, d.source_id.clone())).collect();
    let dates = items.iter().filter_map(source_date).collect();
    let weight = items.iter().find_map(|d| d.weight.clone());
    let closes_at = items.iter().find_map(|d| d.closes_at);
    let date_text = items.iter().find_map(|d| d.date_text.clone());
    let sitting = items.iter().find_map(|d| d.sitting.clone());
    let first = items.into_iter().next().expect("combine needs an item");
    build(
        Deadline {
            weight,
            closes_at,
            date_text,
            sitting,
            ..first
        },
        sources,
        dates,
    )
}

fn build(mut deadline: Deadline, mut sources: Vec<(Source, String)>, mut dates: Vec<SourceDate>) -> Merged {
    sources.sort_by_key(|(s, _)| *s);
    dates.sort_by_key(|d| d.source);

    let mut main: Option<SourceDate> = None;
    let mut other_date = None;
    for d in dates.iter().cloned() {
        match &main {
            None => main = Some(d),
            Some(m) if agree(m, &d) => {
                if m.all_day && !d.all_day {
                    main = Some(d);
                }
            }
            Some(_) => {
                other_date.get_or_insert(d);
            }
        }
    }

    let source = main.as_ref().map_or(sources[0].0, |m| m.source);
    let (source, source_id) = sources
        .iter()
        .find(|(s, _)| *s == source)
        .unwrap_or(&sources[0])
        .clone();
    deadline.source = source;
    deadline.source_id = source_id;
    deadline.due_at = main.as_ref().map(|m| m.due_at);
    deadline.all_day = main.is_some_and(|m| m.all_day);
    Merged {
        deadline,
        sources,
        other_date,
        dates,
    }
}

/// Outlines usually give a day and LEARN gives a time, so a day agrees with
/// any time on that day in Toronto. Seconds are ignored: one site says 11:59:00
/// where another says 11:59:59.
pub(crate) fn agree(a: &SourceDate, b: &SourceDate) -> bool {
    if a.all_day || b.all_day {
        let day = |d: &SourceDate| d.due_at.with_timezone(&Toronto).date_naive();
        day(a) == day(b)
    } else {
        a.due_at.timestamp().div_euclid(60) == b.due_at.timestamp().div_euclid(60)
    }
}

type Key = (String, String);

pub(crate) fn key(d: &Deadline) -> Key {
    key_of(&d.course, &d.title)
}

pub(crate) fn key_of(course: &str, title: &str) -> Key {
    let course = course.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    (course, normal_title(title))
}

/// Punctuation becomes a space, not nothing, so "Quiz 1.0" is not "Quiz 10".
/// Common short names are written out, so "A03" is "Assignment 3".
pub(crate) fn normal_title(title: &str) -> String {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+|[^\W\d_]+").unwrap());
    let lower = title.to_lowercase();
    let found: Vec<&str> = WORD.find_iter(&lower).map(|m| m.as_str()).collect();
    let is_number = |w: &str| w.starts_with(|c: char| c.is_ascii_digit());

    let mut words: Vec<&str> = vec![];
    for (i, &word) in found.iter().enumerate() {
        let numbered = found.get(i + 1).is_some_and(|next| is_number(next));
        words.push(match word {
            "a" | "asn" | "assn" | "asgn" if numbered => "assignment",
            "q" if numbered => "quiz",
            "exam" if matches!(words.last(), Some(&("midterm" | "final"))) => continue,
            w if is_number(w) => match w.trim_start_matches('0') {
                "" => "0",
                n => n,
            },
            w => w,
        });
    }
    if words.is_empty() {
        lower
    } else {
        words.join(" ")
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Serialize)]
    #[allow(clippy::large_enum_variant)]
    pub enum Change {
        New(Merged),
        /// The date changed, gained a time, or a disagreement was settled.
        Moved {
            from: Merged,
            to: Merged,
        },
        DateNeeded(Merged),
        Conflict(Merged),
        /// A room or seat was given out or changed.
        Seated(Merged),
    }

    /// What `reconcile` did, in a form that is short to check. Items missing from `fresh` are not
    /// reported, because a failed course looks the same as a removed deadline.
    pub fn diff(saved: &[Merged], fresh: &[Merged]) -> Vec<Change> {
        reconcile(saved, fresh)
            .into_iter()
            .filter_map(|u| change(saved, u))
            .collect()
    }

    fn change(saved: &[Merged], Update { before, after }: Update) -> Option<Change> {
        let date = |m: &Merged| (m.deadline.due_at, m.deadline.all_day);
        let other = |m: &Merged| m.other_date.as_ref().map(|o| (o.due_at, o.all_day));

        let Some(&first) = before.first() else {
            return Some(if after.other_date.is_some() {
                Change::Conflict(after)
            } else if after.deadline.due_at.is_none() {
                Change::DateNeeded(after)
            } else {
                Change::New(after)
            });
        };
        let from = &saved[first];
        let place = |m: &Merged| {
            m.deadline
                .sitting
                .as_ref()
                .map(|s| (s.room.clone(), s.seat.clone(), s.directions.clone()))
                .unwrap_or_default()
        };
        if date(from) == date(&after) && other(from) == other(&after) {
            (place(from) != place(&after)).then_some(Change::Seated(after))
        } else if after.other_date.is_some() {
            Some(Change::Conflict(after))
        } else if after.deadline.due_at.is_none() {
            Some(Change::DateNeeded(after))
        } else {
            Some(Change::Moved {
                from: from.clone(),
                to: after,
            })
        }
    }

    pub fn at(s: &str) -> Option<DateTime<Utc>> {
        Some(s.parse().unwrap())
    }

    /// Feb 3, 11:59 PM in Toronto.
    pub const FEB3_LATE: &str = "2027-02-04T04:59:00Z";
    /// Feb 5, 11:59 PM in Toronto.
    pub const FEB5_LATE: &str = "2027-02-06T04:59:00Z";
    /// All day Feb 3 and Feb 5 in Toronto.
    pub const FEB3_DAY: &str = "2027-02-03T05:00:00Z";
    pub const FEB5_DAY: &str = "2027-02-05T05:00:00Z";

    pub fn learn(id: &str, title: &str, due: &str) -> Deadline {
        Deadline {
            source: Source::LearnDropbox,
            source_id: id.into(),
            course: "CS 136".into(),
            title: title.into(),
            due_at: at(due),
            all_day: false,
            closes_at: None,
            weight: None,
            date_text: None,
            sitting: None,
        }
    }

    pub fn outline(id: &str, title: &str, day: Option<&str>) -> Deadline {
        Deadline {
            source: Source::Outline,
            all_day: day.is_some(),
            due_at: day.and_then(at),
            weight: Some("20%".into()),
            date_text: Some("Week 6".into()),
            ..learn(id, title, FEB3_LATE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;
    use crate::types::Sitting;

    #[test]
    fn outline_weight_is_added_to_learn_item() {
        let m = merge(
            vec![learn("1", "Assignment 3", FEB3_LATE)],
            vec![outline("o1", "assignment 3:", None)],
        );
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].deadline.title, "Assignment 3");
        assert_eq!(m[0].deadline.weight.as_deref(), Some("20%"));
        assert_eq!(m[0].deadline.date_text.as_deref(), Some("Week 6"));
        assert_eq!(m[0].deadline.due_at, at(FEB3_LATE));
        assert_eq!(m[0].other_date, None);
        assert_eq!(
            m[0].sources,
            [(Source::LearnDropbox, "1".into()), (Source::Outline, "o1".into())]
        );
    }

    #[test]
    fn different_dates_are_a_conflict() {
        let m = merge(
            vec![learn("1", "A3", FEB3_LATE)],
            vec![outline("o1", "A3", Some(FEB5_DAY))],
        );
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].deadline.due_at, at(FEB3_LATE));
        let other = m[0].other_date.as_ref().unwrap();
        assert_eq!(Some(other.due_at), at(FEB5_DAY));
        assert!(other.all_day);
        assert_eq!(diff(&[], &m), [Change::Conflict(m[0].clone())]);
    }

    #[test]
    fn an_all_day_date_agrees_with_a_time_on_that_day() {
        let m = merge(
            vec![learn("1", "A3", FEB3_LATE)],
            vec![outline("o1", "A3", Some(FEB3_DAY))],
        );
        assert_eq!(m[0].deadline.due_at, at(FEB3_LATE));
        assert!(!m[0].deadline.all_day);
        assert_eq!(m[0].other_date, None);
    }

    #[test]
    fn outline_date_fills_in_a_missing_learn_date() {
        let undated = Deadline {
            due_at: None,
            ..learn("1", "A3", FEB3_LATE)
        };
        let m = merge(vec![undated], vec![outline("o1", "A3", Some(FEB3_DAY))]);
        assert_eq!(m[0].deadline.due_at, at(FEB3_DAY));
        assert!(m[0].deadline.all_day);
        assert_eq!(m[0].deadline.source, Source::Outline);
        assert_eq!(m[0].deadline.source_id, "o1");
    }

    #[test]
    fn similar_titles_stay_separate() {
        for (a, b) in [
            ("Quiz 1", "Quiz 10"),
            ("Quiz 1.0", "Quiz 10"),
            ("Quiz", "Quiz 1"),
            ("A1", "Q1"),
        ] {
            let m = merge(vec![learn("1", a, FEB3_LATE)], vec![outline("o1", b, Some(FEB3_DAY))]);
            assert_eq!(m.len(), 2, "{a} / {b}");
        }
    }

    #[test]
    fn short_and_long_names_match() {
        for (a, b) in [
            ("A3", "Assignment 3"),
            ("A-03", "Asn#3"),
            ("Q2", "Quiz 2"),
            ("Midterm 1", "Midterm Exam 1"),
            ("Final", "Final Exam"),
        ] {
            let m = merge(vec![learn("1", a, FEB3_LATE)], vec![outline("o1", b, None)]);
            assert_eq!(m.len(), 1, "{a} / {b}");
        }
        // Only a number makes "A" short for an assignment.
        let m = merge(
            vec![learn("1", "Part A", FEB3_LATE)],
            vec![outline("o1", "Part Assignment", None)],
        );
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn same_title_in_another_course_stays_separate() {
        let other = Deadline {
            course: "MATH 138".into(),
            ..outline("o1", "A3", None)
        };
        assert_eq!(merge(vec![learn("1", "A3", FEB3_LATE)], vec![other]).len(), 2);
    }

    #[test]
    fn repeated_titles_in_one_source_are_not_combined() {
        let m = merge(
            vec![learn("1", "Reflection", FEB3_LATE), learn("2", "Reflection", FEB5_LATE)],
            vec![outline("o1", "Reflection", None)],
        );
        assert_eq!(m.len(), 3);
    }

    #[test]
    fn dropbox_and_calendar_copies_become_one() {
        let calendar = Deadline {
            source: Source::LearnCalendar,
            ..learn("f1", "A3", FEB3_LATE)
        };
        let m = merge(vec![calendar, learn("1", "A3", FEB3_LATE)], vec![]);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].deadline.source, Source::LearnDropbox);
    }

    #[test]
    fn seconds_do_not_make_a_conflict() {
        let crowdmark = Deadline {
            source: Source::Crowdmark,
            ..learn("c1", "A3", "2027-02-04T04:59:59Z")
        };
        let m = merge(vec![learn("1", "A3", FEB3_LATE), crowdmark], vec![]);
        assert_eq!((m.len(), &m[0].other_date), (1, &None));
    }

    #[test]
    fn due_and_closing_entries_of_one_quiz_are_one_item() {
        let entry = |id: &str| Deadline {
            source: Source::LearnCalendar,
            ..learn(id, "Quiz 1", FEB3_LATE)
        };
        let closes = Deadline {
            due_at: None,
            closes_at: at(FEB5_LATE),
            ..entry("8")
        };
        let quiz = Deadline {
            source: Source::LearnQuiz,
            ..learn("1", "Quiz 1", FEB3_LATE)
        };
        let m = merge(vec![closes, quiz, entry("7")], vec![]);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].deadline.closes_at, at(FEB5_LATE));
        assert_eq!(m[0].sources.len(), 2);
    }

    #[test]
    fn closing_date_comes_from_any_source_and_survives_a_failed_one() {
        let quiz = || Deadline {
            due_at: None,
            ..learn("1", "Quiz 1", FEB3_LATE)
        };
        let closes = Deadline {
            source: Source::LearnCalendar,
            closes_at: at(FEB5_LATE),
            ..quiz()
        };
        let saved = merge(vec![quiz(), closes], vec![]);
        assert_eq!((saved.len(), saved[0].deadline.closes_at), (1, at(FEB5_LATE)));
        assert_eq!(saved[0].deadline.due_at, None);
        let after = &reconcile(&saved, &merge(vec![quiz()], vec![]))[0].after;
        assert_eq!(after.deadline.closes_at, at(FEB5_LATE));
    }

    #[test]
    fn moved_deadline_is_one_change() {
        let saved = merge(vec![learn("1", "A3", FEB3_LATE)], vec![]);
        let fresh = merge(vec![learn("1", "A3", FEB5_LATE)], vec![]);
        assert_eq!(
            diff(&saved, &fresh),
            [Change::Moved {
                from: saved[0].clone(),
                to: fresh[0].clone()
            }]
        );
    }

    #[test]
    fn renamed_and_moved_is_still_one_change() {
        let saved = merge(vec![learn("1", "A3", FEB3_LATE)], vec![]);
        let fresh = merge(vec![learn("1", "Assignment 3", FEB5_LATE)], vec![]);
        assert!(matches!(diff(&saved, &fresh)[..], [Change::Moved { .. }]));
    }

    #[test]
    fn new_item_is_new_and_undated_item_needs_a_date() {
        let fresh = merge(vec![learn("1", "A3", FEB3_LATE)], vec![outline("o1", "Essay", None)]);
        assert_eq!(
            diff(&[], &fresh),
            [Change::New(fresh[0].clone()), Change::DateNeeded(fresh[1].clone())]
        );
    }

    #[test]
    fn removed_date_is_date_needed() {
        let saved = merge(vec![learn("1", "A3", FEB3_LATE)], vec![]);
        let undated = Deadline {
            due_at: None,
            ..learn("1", "A3", FEB3_LATE)
        };
        let fresh = merge(vec![undated], vec![]);
        assert_eq!(diff(&saved, &fresh), [Change::DateNeeded(fresh[0].clone())]);
    }

    #[test]
    fn same_check_twice_changes_nothing() {
        let check = || {
            merge(
                vec![learn("1", "A3", FEB3_LATE), learn("2", "A4", FEB3_LATE)],
                vec![
                    outline("o1", "A3", Some(FEB5_DAY)),
                    outline("o2", "Essay", None),
                    outline("o3", "Midterm", Some(FEB5_DAY)),
                ],
            )
        };
        assert_eq!(check().len(), 4);
        assert_eq!(diff(&check(), &check()), []);
    }

    #[test]
    fn one_source_failing_is_not_a_change() {
        let l = || vec![learn("1", "A3", FEB3_LATE)];
        for day in [FEB3_DAY, FEB5_DAY] {
            let o = || vec![outline("o1", "A3", Some(day))];
            let saved = merge(l(), o());
            assert_eq!(diff(&saved, &merge(l(), vec![])), [], "outline failed");
            assert_eq!(diff(&saved, &merge(vec![], o())), [], "LEARN failed");
        }
    }

    #[test]
    fn outline_disagreeing_while_learn_failed_is_a_conflict_not_a_move() {
        let saved = merge(vec![learn("1", "A3", FEB3_LATE)], vec![]);
        let fresh = merge(vec![], vec![outline("o1", "A3", Some(FEB5_DAY))]);
        let changes = diff(&saved, &fresh);
        let [Change::Conflict(m)] = &changes[..] else {
            panic!("{changes:?}")
        };
        assert_eq!(m.deadline.due_at, at(FEB3_LATE));
        assert_eq!(Some(m.other_date.as_ref().unwrap().due_at), at(FEB5_DAY));
    }

    #[test]
    fn settled_conflict_is_reported() {
        let saved = merge(
            vec![learn("1", "A3", FEB3_LATE)],
            vec![outline("o1", "A3", Some(FEB5_DAY))],
        );
        let fresh = merge(
            vec![learn("1", "A3", FEB3_LATE)],
            vec![outline("o1", "A3", Some(FEB3_DAY))],
        );
        assert!(matches!(diff(&saved, &fresh)[..], [Change::Moved { .. }]));
    }

    #[test]
    fn a_pair_that_splits_loses_neither_item() {
        let saved = merge(vec![learn("1", "A3", FEB3_LATE)], vec![outline("o1", "A3", None)]);
        let fresh = merge(vec![learn("1", "A4", FEB3_LATE)], vec![outline("o1", "A3", None)]);
        assert_eq!(diff(&saved, &fresh), [Change::DateNeeded(fresh[1].clone())]);
    }

    #[test]
    fn a_new_seat_is_news() {
        let exam = |seat: Option<&str>| {
            let sitting = Some(Sitting {
                seat: seat.map(Into::into),
                ..Sitting::default()
            });
            merge(
                vec![Deadline {
                    source: Source::Odyssey,
                    sitting,
                    ..learn("1", "Final", FEB3_LATE)
                }],
                vec![],
            )
        };
        assert_eq!(
            diff(&exam(None), &exam(Some("K-98"))),
            [Change::Seated(exam(Some("K-98")).remove(0))]
        );
        assert_eq!(diff(&exam(Some("K-98")), &exam(Some("K-98"))), []);
        // Odyssey was not read this time.
        let outline = merge(vec![], vec![outline("1", "Final", Some(FEB3_DAY))]);
        assert_eq!(diff(&exam(Some("K-98")), &outline), []);
        let kept = reconcile(&exam(Some("K-98")), &outline).remove(0).after;
        assert_eq!(kept.deadline.sitting.unwrap().seat.as_deref(), Some("K-98"));
    }

    fn days(m: &Merged) -> Vec<(Source, Option<DateTime<Utc>>)> {
        m.dates.iter().map(|d| (d.source, Some(d.due_at))).collect()
    }

    #[test]
    fn every_source_keeps_its_own_date() {
        let crowdmark = Deadline {
            source: Source::Crowdmark,
            ..learn("c1", "A3", FEB5_LATE)
        };
        let m = merge(
            vec![crowdmark, learn("1", "A3", FEB3_LATE)],
            vec![outline("o1", "A3", Some(FEB3_DAY))],
        );
        assert_eq!(
            days(&m[0]),
            [
                (Source::LearnDropbox, at(FEB3_LATE)),
                (Source::Crowdmark, at(FEB5_LATE)),
                (Source::Outline, at(FEB3_DAY))
            ]
        );
    }

    #[test]
    fn a_source_that_was_not_read_keeps_its_date() {
        let saved = merge(
            vec![learn("1", "A3", FEB3_LATE)],
            vec![outline("o1", "A3", Some(FEB3_DAY))],
        );
        let moved = &reconcile(&saved, &merge(vec![learn("1", "A3", FEB5_LATE)], vec![]))[0].after;
        assert_eq!(moved.deadline.due_at, at(FEB5_LATE));
        assert_eq!(moved.other_date.as_ref().map(|o| Some(o.due_at)), Some(at(FEB3_DAY)));
    }

    #[test]
    fn learn_does_not_disagree_with_its_own_old_date() {
        let calendar = Deadline {
            source: Source::LearnCalendar,
            ..learn("7", "A3", FEB3_LATE)
        };
        let saved = merge(vec![learn("1", "A3", FEB3_LATE), calendar], vec![]);
        // The calendar was not read this time.
        let moved = &reconcile(&saved, &merge(vec![learn("1", "A3", FEB5_LATE)], vec![]))[0].after;
        assert_eq!((moved.sources.len(), &moved.other_date), (2, &None));
    }
}
