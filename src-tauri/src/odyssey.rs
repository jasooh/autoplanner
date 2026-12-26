//! Tests and exams written in person, with rooms and seats, from the
//! university's Odyssey site.

use std::sync::LazyLock;

use chrono::{DateTime, Days, NaiveDate, NaiveTime, Utc};
use chrono_tz::America::Toronto;
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use tauri::Url;

use crate::access::Access;
use crate::merge::normal_title;
use crate::session::{get_page, join, log, Problem};
use crate::types::{course_codes, Deadline, Sitting, Source};

pub const ODYSSEY: &str = "https://odyssey.uwaterloo.ca";
pub const SCHEDULE: &str = "/teaching/schedule";

#[derive(Debug, Clone, PartialEq)]
pub struct Exam {
    /// Cross-listed courses have several.
    pub codes: Vec<String>,
    pub deadline: Deadline,
}

/// Every assessment in the student's schedule, whatever the semester.
pub async fn read(access: &Access, base: &Url) -> Result<Vec<Exam>, Problem> {
    let found = parse(&get_page(access, join(base, SCHEDULE)?).await?);
    log(|| match &found {
        Ok(exams) => format!("  Odyssey lists {} assessments", exams.len()),
        Err(p) => format!("  not Odyssey's schedule: {p:?}"),
    });
    found
}

fn parse(html: &str) -> Result<Vec<Exam>, Problem> {
    let page = Html::parse_document(html);
    let titled = page
        .select(&css("h1"))
        .any(|h| words(h).contains("Assessment Schedule"));
    if !titled {
        let inside = html.contains("/mellon/logout");
        return Err(if inside {
            Problem::Unreadable
        } else {
            Problem::SignedOut
        });
    }
    let tables: Vec<ElementRef> = page.select(&css("table")).collect();
    if tables.is_empty() {
        return Ok(vec![]);
    }
    tables.into_iter().find_map(exams).ok_or(Problem::Unreadable)
}

fn css(css: &str) -> Selector {
    Selector::parse(css).expect("a valid selector")
}

fn words(e: ElementRef) -> String {
    e.text().flat_map(str::split_whitespace).collect::<Vec<_>>().join(" ")
}

/// Nothing, or a way to say that it is not known yet.
fn known(text: String) -> Option<String> {
    let unknown = ["", "-", "tba", "tbd", "n/a"].contains(&text.to_lowercase().as_str());
    (!unknown).then_some(text)
}

/// `None` if this is not the table of assessments.
fn exams(table: ElementRef) -> Option<Vec<Exam>> {
    let (rows, cells) = (css("tr"), css("th, td"));
    let mut rows = table.select(&rows);
    let heading: Vec<String> = rows.next()?.select(&cells).map(|c| words(c).to_lowercase()).collect();
    let column = |name: &str| heading.iter().position(|h| h == name);
    let (exam, when) = (column("exam")?, column("when")?);

    let read = |row: ElementRef| {
        // Each cell, at the column it starts in. One cell can cover several.
        let mut at = 0;
        let mut placed = vec![];
        for cell in row.select(&cells) {
            let wide: usize = cell
                .attr("colspan")
                .and_then(|n| n.parse().ok())
                .unwrap_or(1)
                .clamp(1, 20);
            placed.push((at, wide, cell));
            at += wide;
        }
        let cell = |column: usize| placed.iter().find(|(at, _, _)| *at == column);
        let text = |name: &str| known(words(cell(column(name)?)?.2));

        let name = known(words(cell(exam)?.2))?;
        let (codes, title) = split_name(&name);
        let (due_at, all_day, ends_at) = cell(when).map_or((None, false, None), |c| times(&words(c.2)));
        let mut sitting = Sitting {
            ends_at,
            sequence: text("sequence"),
            ..Sitting::default()
        };
        match column("room").and_then(cell) {
            Some((_, wide, cell)) if *wide > 1 => {
                let steps: Vec<_> = cell.select(&css("li")).map(words).collect();
                sitting.directions = if steps.is_empty() {
                    known(words(*cell)).into_iter().collect()
                } else {
                    steps
                };
            }
            _ => (sitting.room, sitting.seat) = (text("room"), text("seat")),
        }
        let deadline = Deadline {
            source: Source::Odyssey,
            // Not the date, so that a moved exam is still the same one.
            source_id: name,
            course: codes[0].clone(),
            title,
            due_at,
            all_day,
            closes_at: None,
            weight: None,
            date_text: None,
            sitting: Some(sitting),
        };
        Some(Exam { codes, deadline })
    };
    Some(rows.filter_map(read).collect())
}

/// "CS 136 Midterm 1" is the course and the name.
fn split_name(name: &str) -> (Vec<String>, String) {
    static CODES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[A-Z]{2,8} ?\d{3}[A-Z]?(?:\s*[/,&]\s*[A-Z]{2,8} ?\d{3}[A-Z]?)*\b\s*[-:]?\s*").unwrap()
    });
    match CODES.find(name) {
        Some(found) => {
            let title = &name[found.end()..];
            (
                course_codes(found.as_str()),
                if title.is_empty() { name } else { title }.to_owned(),
            )
        }
        None => (vec!["Other".into()], name.to_owned()),
    }
}

/// Reads "2027-02-03 18:00–19:10" into the start, whether it has no time, and
/// the end.
fn times(text: &str) -> (Option<DateTime<Utc>>, bool, Option<DateTime<Utc>>) {
    static WHEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(\d{4}-\d{2}-\d{2})(?:\s+(\d{1,2}:\d{2})(?:\s*[–—-]\s*(\d{1,2}:\d{2}))?)?$").unwrap()
    });
    let Some(found) = WHEN.captures(text) else {
        return (None, false, None);
    };
    let Ok(day) = found[1].parse::<NaiveDate>() else {
        return (None, false, None);
    };
    let clock = |i| {
        found
            .get(i)
            .and_then(|t| NaiveTime::parse_from_str(t.as_str(), "%H:%M").ok())
    };
    let at = |day: NaiveDate, time| {
        Some(
            day.and_time(time)
                .and_local_timezone(Toronto)
                .earliest()?
                .with_timezone(&Utc),
        )
    };
    let Some(start) = clock(2) else {
        return (at(day, NaiveTime::MIN), true, None);
    };
    let end = clock(3).and_then(|end| at(if end < start { day + Days::new(1) } else { day }, end));
    (at(day, start), false, end)
}

#[derive(PartialEq)]
enum Kind {
    Final,
    Midterm,
    Quiz,
    /// Says only "test" or "exam".
    Any,
}

fn kind(title: &str) -> Option<Kind> {
    let title = title.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| title.contains(w));
    if has(&[
        "project",
        "report",
        "presentation",
        "essay",
        "paper",
        "review",
        "assignment",
        "lab",
        "study",
    ]) {
        return None;
    }
    Some(match () {
        _ if has(&["final"]) => Kind::Final,
        _ if has(&["midterm", "mid-term"]) => Kind::Midterm,
        _ if has(&["quiz"]) => Kind::Quiz,
        _ if has(&["test", "exam"]) => Kind::Any,
        _ => return None,
    })
}

fn number(title: &str) -> Option<String> {
    let title = normal_title(title);
    title
        .split(' ')
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
        .map(Into::into)
}

/// Whether two names can be the same test, if they are on the same day.
pub fn alike(a: &str, b: &str) -> bool {
    let (Some(x), Some(y)) = (kind(a), kind(b)) else {
        return false;
    };
    let numbers = number(a).zip(number(b)).is_none_or(|(a, b)| a == b);
    numbers && (x == y || x == Kind::Any || y == Kind::Any)
}

/// Gives items that are the same test as an exam the exam's name, so that they
/// are joined. At most one of each source for an exam: more can't be right.
pub fn share_names(exams: &[Deadline], others: &mut [Deadline]) {
    let day = |d: &Deadline| d.due_at.map(|at| at.with_timezone(&Toronto).date_naive());
    let mut used = vec![false; others.len()];
    let sources: std::collections::BTreeSet<Source> = others.iter().map(|d| d.source).collect();
    // Same day first, for all exams, so that a name alone never takes an item
    // from the exam it belongs to.
    for by_day in [true, false] {
        for exam in exams {
            for &source in &sources {
                let same = |d: &Deadline| d.source == source && d.course == exam.course;
                if others
                    .iter()
                    .any(|d| same(d) && normal_title(&d.title) == normal_title(&exam.title))
                {
                    continue;
                }
                let matches = |d: &Deadline| {
                    if by_day {
                        day(d).is_some() && day(d) == day(exam) && alike(&d.title, &exam.title)
                    } else {
                        kind(&d.title).is_some()
                            && kind(&d.title) == kind(&exam.title)
                            && number(&d.title) == number(&exam.title)
                    }
                };
                let mut found = (0..others.len()).filter(|&i| !used[i] && same(&others[i]) && matches(&others[i]));
                if let (Some(i), None) = (found.next(), found.next()) {
                    used[i] = true;
                    others[i].title = exam.title.clone();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::{merge, reconcile, testing::*};
    use crate::session::testing::client;
    use crate::test_server::{response, TestServer};
    use crate::types::Source;

    fn page(rows: &str) -> String {
        format!(
            "<h1>Assessment Schedule (someone)</h1><table><tbody><tr><th>Exam</th><th>Duration</th><th>When</th>\
             <th>Room</th><th>Seat</th><th>Sequence</th></tr>{rows}</tbody></table>"
        )
    }

    fn one(row: &str) -> Exam {
        parse(&page(row)).unwrap().remove(0)
    }

    #[test]
    fn a_row_gives_time_room_and_seat() {
        let exam = one(
            "<tr><td>CS 136 Midterm 1</td><td>1 hour </td><td>2027-02-03 18:00–19:10</td>\
                        <td>ABC 123</td><td>K-99</td><td>Ab12</td></tr>",
        );
        let d = &exam.deadline;
        assert_eq!(
            (d.course.as_str(), d.title.as_str(), d.source),
            ("CS 136", "Midterm 1", Source::Odyssey)
        );
        assert_eq!((d.due_at, d.all_day), (at("2027-02-03T23:00:00Z"), false));
        let s = d.sitting.as_ref().unwrap();
        assert_eq!(s.ends_at, at("2027-02-04T00:10:00Z"));
        let seat = (s.room.as_deref(), s.seat.as_deref(), s.sequence.as_deref());
        assert_eq!(seat, (Some("ABC 123"), Some("K-99"), Some("Ab12")));
    }

    #[test]
    fn directions_can_replace_the_room_and_seat() {
        let exam = one(
            "<tr><td>CS 136 Final</td><td>2 hours</td><td>2027-04-16 09:00–11:30</td><td colspan=\"2\"><ol>\
                        <li>Go to the PAC</li><li>Find seat UP Z-99</li></ol></td><td>Xy34</td></tr>",
        );
        let s = exam.deadline.sitting.unwrap();
        assert_eq!(s.directions, ["Go to the PAC", "Find seat UP Z-99"]);
        assert_eq!((s.room, s.seat, s.sequence.as_deref()), (None, None, Some("Xy34")));
    }

    #[test]
    fn what_is_not_known_yet_is_left_empty() {
        let rows =
            "<tr><td>CS 136 Midterm</td><td></td><td>2027-02-03 23:00–00:30</td><td>TBA</td><td></td><td></td></tr>\
                    <tr><td>CS 136/MATH 138 Final</td><td></td><td>TBA</td><td>TBA</td><td></td></tr>\
                    <tr><td>Placement test</td><td></td><td>2027-02-03</td></tr>";
        let exams = parse(&page(rows)).unwrap();
        let s = exams[0].deadline.sitting.clone().unwrap();
        assert_eq!((s.room, s.seat, s.sequence), (None, None, None));
        assert_eq!(s.ends_at, at("2027-02-04T05:30:00Z"), "after midnight");
        assert_eq!(
            (exams[1].deadline.due_at, &exams[1].codes),
            (None, &vec!["CS 136".into(), "MATH 138".into()])
        );
        assert_eq!(exams[1].deadline.title, "Final");
        let last = &exams[2].deadline;
        assert_eq!(
            (last.title.as_str(), last.due_at, last.all_day),
            ("Placement test", at(FEB3_DAY), true)
        );
    }

    #[tokio::test]
    async fn an_empty_schedule_differs_from_a_failure() {
        let schedule = "<h1>Assessment Schedule (someone)</h1>";
        let none = format!("{schedule}<p>No assessments are currently scheduled.</p>");
        let changed = format!("{schedule}<table><tr><th>Test</th><th>Time</th></tr><tr><td>1</td></tr></table>");
        for (body, expected) in [
            (none.as_str(), Ok(vec![])),
            (changed.as_str(), Err(Problem::Unreadable)),
            ("<form>Continue to sign in</form>", Err(Problem::SignedOut)),
            (
                "<a href='/mellon/logout?ReturnTo=/'>Log out</a>",
                Err(Problem::Unreadable),
            ),
        ] {
            let body = body.to_owned();
            let server = TestServer::start(move |path| {
                assert_eq!(path, SCHEDULE);
                response("200 OK", "", &body)
            });
            let (access, base) = client(&server);
            assert_eq!(read(&access, &base).await, expected);
        }
    }

    fn exam(title: &str, due: &str) -> Deadline {
        Deadline {
            source: Source::Odyssey,
            ..learn(title, title, due)
        }
    }

    /// What is left after joining, as "title sources".
    fn joined(exams: Vec<Deadline>, mut others: Vec<Deadline>) -> Vec<String> {
        share_names(&exams, &mut others);
        let all = merge(exams, others);
        all.iter()
            .map(|m| format!("{} {}", m.deadline.title, m.sources.len()))
            .collect()
    }

    #[test]
    fn other_names_for_the_same_test_are_joined() {
        // By name, although the outline has no date.
        for (ours, theirs) in [
            ("Final", "Final Exam"),
            ("Final", "Final examination"),
            ("Midterm", "Midterm test"),
            ("Midterm 1", "Midterm Exam 1"),
            ("Quiz 1", "Quiz #1"),
        ] {
            assert_eq!(
                joined(vec![exam(ours, FEB3_LATE)], vec![outline("1", theirs, None)]),
                [format!("{ours} 2")]
            );
        }
        // By day.
        let days = vec![
            outline("1", "Test in the class schedule", Some(FEB3_DAY)),
            outline("2", "Test in the class schedule", Some(FEB5_DAY)),
        ];
        assert_eq!(
            joined(vec![exam("Midterm 1", FEB3_LATE)], days),
            ["Midterm 1 2", "Test in the class schedule 1"]
        );
    }

    #[test]
    fn different_work_is_not_joined() {
        for theirs in ["Final project", "Midterm 2", "Quiz 1", "Assignment 1", "Midterm review"] {
            let found = joined(vec![exam("Midterm 1", FEB3_LATE)], vec![outline("1", theirs, None)]);
            assert_eq!(found.len(), 2, "{theirs}");
        }
        let project = joined(
            vec![exam("Final", FEB3_LATE)],
            vec![outline("1", "Final project", Some(FEB3_DAY))],
        );
        assert_eq!(project.len(), 2);
        let other = Deadline {
            course: "MATH 138".into(),
            ..outline("1", "Final", None)
        };
        assert_eq!(joined(vec![exam("Final", FEB3_LATE)], vec![other]).len(), 2);
    }

    #[test]
    fn an_exam_keeps_its_name_when_odyssey_cannot_be_read() {
        let day = || vec![outline("1", "Test in the class schedule", Some(FEB3_DAY))];
        let (exams, mut others) = (vec![exam("Midterm 1", FEB3_LATE)], day());
        share_names(&exams, &mut others);
        let saved = merge(exams, others);
        let after = reconcile(&saved, &merge(vec![], day())).remove(0).after;
        assert_eq!(after.deadline.title, "Midterm 1");
    }
}
