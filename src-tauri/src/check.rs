//! One whole check: every chosen course, every part, and Crowdmark.

use std::{collections::HashMap, future::Future, sync::OnceLock};

use chrono::{DateTime, Utc};
use futures_util::{stream, FutureExt, StreamExt};
use reqwest::Client;
use serde::Serialize;
use tauri::Url;

use crate::crowdmark::crowdmark_deadlines;
use crate::learn::{Course, Learn, When};
use crate::session::{whoami, Problem};
use crate::types::Deadline;

/// Courses asked about at the same time, to go easy on LEARN.
const AT_ONCE: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Part {
    Assignments,
    Quizzes,
    Calendar,
    Content,
    Crowdmark,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trouble {
    pub part: Part,
    pub problem: Problem,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CourseReport {
    pub id: u64,
    pub course: String,
    /// Assignments and quizzes. Zero means none are visible, unless there are
    /// problems too.
    pub found: usize,
    pub problems: Vec<Trouble>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CourseChoice {
    pub id: u64,
    pub name: String,
    pub when: When,
    pub checked: bool,
}

#[derive(Debug, PartialEq)]
pub struct Check {
    pub deadlines: Vec<Deadline>,
    pub courses: Vec<CourseReport>,
    /// Every course, including those that were not checked.
    pub choices: Vec<CourseChoice>,
    /// Codes of courses the student has unticked, to hide what is saved or
    /// what Crowdmark has for them.
    pub hidden: Vec<String>,
    /// Problems that are not about one course.
    pub problems: Vec<Trouble>,
}

/// Reads everything for the chosen courses. `on_course` hears about each
/// course as it finishes.
///
/// Fails only if the course list itself cannot be read. Everything after that
/// is reported by name, and what did work is kept.
pub async fn check(
    learn: &Learn,
    crowdmark: Option<(&Client, &Url)>,
    choices: &HashMap<u64, bool>,
    now: DateTime<Utc>,
    on_course: impl Fn(&CourseReport) + Sync,
) -> Result<Check, Problem> {
    let (learn_side, crowdmark_side) = tokio::join!(
        check_learn(learn, choices, now, on_course),
        async {
            match crowdmark {
                Some((client, base)) => Some(crowdmark_deadlines(client, base).await),
                None => None,
            }
        }
    );
    let mut check = learn_side?;
    match crowdmark_side {
        Some(Ok(found)) => check.deadlines.extend(found),
        Some(Err(problem)) => check.problems.push(Trouble { part: Part::Crowdmark, problem }),
        None => {}
    }
    Ok(check)
}

async fn check_learn(
    learn: &Learn,
    choices: &HashMap<u64, bool>,
    now: DateTime<Utc>,
    on_course: impl Fn(&CourseReport) + Sync,
) -> Result<Check, Problem> {
    let courses = match learn.list_courses(now).await {
        Err(Problem::Refused) => return Err(why_refused(learn).await.unwrap_or(Problem::Blocked)),
        other => other?,
    };
    let picked = |c: &Course| match c.when {
        When::Current => choices.get(&c.org_unit_id).copied().unwrap_or(true),
        When::Older => choices.get(&c.org_unit_id).copied().unwrap_or(false),
        When::OpensLater(_) => false,
    };
    let list = courses
        .iter()
        .map(|c| CourseChoice {
            id: c.org_unit_id,
            name: c.name.clone(),
            when: c.when.clone(),
            checked: picked(c),
        })
        .collect();
    let (courses, skipped): (Vec<Course>, Vec<Course>) = courses.into_iter().partition(picked);
    let hidden = skipped
        .into_iter()
        .filter(|c| choices.get(&c.org_unit_id) == Some(&false))
        .map(|c| c.code)
        .filter(|code| !courses.iter().any(|c| c.code == *code))
        .collect();

    // Set once asking for more is pointless.
    let stopped = OnceLock::new();

    // Listed before they are run: the compiler cannot follow the borrows when
    // the stream creates them.
    let requests: Vec<_> = courses
        .iter()
        .map(|course| check_course(learn, course, &stopped, &on_course).boxed())
        .collect();
    let mut done: Vec<_> = stream::iter(requests).buffer_unordered(AT_ONCE).collect().await;
    done.sort_by_key(|(r, _)| courses.iter().position(|c| c.org_unit_id == r.id));

    let (mut reports, mut deadlines, mut problems) = (vec![], vec![], vec![]);
    for (report, found) in done {
        reports.push(report);
        deadlines.extend(found);
    }
    let calendar = ask(learn, &stopped, learn.calendar(&courses, now)).await;
    let content = ask(learn, &stopped, learn.content(&courses)).await;
    for (part, result) in [(Part::Calendar, calendar), (Part::Content, content)] {
        match result {
            Ok(found) => deadlines.extend(found),
            Err(problem) => problems.push(Trouble { part, problem }),
        }
    }
    Ok(Check { deadlines, courses: reports, choices: list, hidden, problems })
}

async fn check_course(
    learn: &Learn,
    course: &Course,
    stopped: &OnceLock<Problem>,
    on_course: &(impl Fn(&CourseReport) + Sync),
) -> (CourseReport, Vec<Deadline>) {
    let (assignments, quizzes) = tokio::join!(
        ask(learn, stopped, learn.assignments(course)),
        ask(learn, stopped, learn.quizzes(course))
    );
    let (mut found, mut problems) = (vec![], vec![]);
    for (part, result) in [(Part::Assignments, assignments), (Part::Quizzes, quizzes)] {
        match result {
            Ok(items) => found.extend(items),
            Err(problem) => problems.push(Trouble { part, problem }),
        }
    }
    let report = CourseReport {
        id: course.org_unit_id,
        course: course.code.clone(),
        found: found.len(),
        problems,
    };
    on_course(&report);
    (report, found)
}

/// Makes one request, unless an earlier one showed that it cannot work.
async fn ask(
    learn: &Learn,
    stopped: &OnceLock<Problem>,
    request: impl Future<Output = Result<Vec<Deadline>, Problem>>,
) -> Result<Vec<Deadline>, Problem> {
    if let Some(&problem) = stopped.get() {
        return Err(problem);
    }
    let result = match request.await {
        // An ended session can look like a refusal.
        Err(Problem::Refused) => Err(why_refused(learn).await.unwrap_or(Problem::Refused)),
        other => other,
    };
    if let Err(p @ (Problem::SignedOut | Problem::Offline)) = result {
        let _ = stopped.set(p);
    }
    result
}

/// Looks for a bigger reason behind a refusal.
async fn why_refused(learn: &Learn) -> Option<Problem> {
    match whoami(&learn.client, &learn.base).await {
        Err(p @ (Problem::SignedOut | Problem::Offline)) => Some(p),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::learn::testing::*;
    use crate::session::testing::{client, EXPIRED, USER, VERSIONS};
    use crate::test_server::{response, TestServer};

    const NO_PAGE: &str = r#"{"Next":null,"Objects":[]}"#;

    /// A LEARN with two current courses and an old one. `special` may answer
    /// a path itself.
    fn server(special: impl Fn(&str) -> Option<String> + Send + 'static) -> TestServer {
        TestServer::start(move |path| {
            if let Some(reply) = special(path) {
                return reply;
            }
            let ended = OPEN.replace("\"EndDate\":null", "\"EndDate\":\"2026-01-01T00:00:00Z\"");
            let courses = enrolments(&[
                enrolment(11, "CS 136 - Winter 2027", OPEN),
                enrolment(12, "STAT 230 - Winter 2027", OPEN),
                enrolment(13, "MATH 135 - Fall 2025", &ended),
            ]);
            let folder = r#"[{"Id":1,"Name":"A3","IsHidden":false,"DueDate":null,"Availability":null}]"#;
            let body = match path {
                "/d2l/api/versions/" => VERSIONS,
                "/d2l/home" => "<html>Home</html>",
                p if p.ends_with("/whoami") => USER,
                p if p.contains("/myenrollments/") => &courses,
                p if p.contains("/dropbox/") => folder,
                _ => NO_PAGE,
            };
            response("200 OK", "", body)
        })
    }

    async fn run(server: &TestServer, choices: &[(u64, bool)]) -> Result<Check, Problem> {
        let choices = choices.iter().copied().collect();
        check(&learn_at(server), None, &choices, now(), |_| ()).await
    }

    fn now() -> DateTime<Utc> {
        "2027-02-01T12:00:00Z".parse().unwrap()
    }

    fn trouble(part: Part, problem: Problem) -> Trouble {
        Trouble { part, problem }
    }

    #[tokio::test]
    async fn current_courses_are_checked_and_reported_as_they_finish() {
        let server = server(|_| None);
        let heard = Mutex::new(vec![]);
        let c = check(&learn_at(&server), None, &HashMap::new(), now(), |r| {
            heard.lock().unwrap().push(r.course.clone())
        })
        .await
        .unwrap();
        let names: Vec<_> = c.courses.iter().map(|r| (r.course.as_str(), r.found)).collect();
        assert_eq!(names, [("CS 136", 1), ("STAT 230", 1)]);
        assert_eq!(heard.lock().unwrap().len(), 2);
        assert_eq!((c.deadlines.len(), c.choices.len()), (2, 3));
        assert_eq!(c.problems, []);
    }

    #[tokio::test]
    async fn the_student_can_change_which_courses_are_checked() {
        let c = run(&server(|_| None), &[(11, false), (13, true)]).await.unwrap();
        let ids: Vec<_> = c.courses.iter().map(|r| r.id).collect();
        assert_eq!(ids, [12, 13]);
    }

    #[tokio::test]
    async fn only_courses_the_student_unticked_are_hidden() {
        let c = run(&server(|_| None), &[(11, false)]).await.unwrap();
        assert_eq!(c.hidden, ["CS 136"], "MATH 135 is only old");

        // A retake: the same code is still being checked.
        let retake = server(|path| {
            path.contains("/myenrollments/").then(|| {
                let two = [
                    enrolment(11, "CS 136 - Fall 2026", OPEN),
                    enrolment(12, "CS 136 - Winter 2027", OPEN),
                ];
                response("200 OK", "", &enrolments(&two))
            })
        });
        assert_eq!(run(&retake, &[(11, false)]).await.unwrap().hidden, [""; 0]);
    }

    #[tokio::test]
    async fn half_a_course_can_fail() {
        let server = server(|path| {
            path.contains("/12/quizzes/").then(|| response("403 Forbidden", "", ""))
        });
        let c = run(&server, &[]).await.unwrap();
        assert_eq!(c.courses[0].problems, []);
        assert_eq!(c.courses[1].problems, [trouble(Part::Quizzes, Problem::Refused)]);
        assert_eq!(c.courses[1].found, 1);
    }

    #[tokio::test]
    async fn an_ended_session_is_noticed_even_when_it_looks_like_a_refusal() {
        for ended in [response("200 OK", "", EXPIRED), response("403 Forbidden", "", "")] {
            // Everything after the course list answers as a signed-out visit.
            let server = server(move |path| match path {
                p if p.contains("/myenrollments/") || p == "/d2l/api/versions/" => None,
                "/d2l/home" => Some(response("200 OK", "", EXPIRED)),
                _ => Some(ended.clone()),
            });
            let c = run(&server, &[]).await.unwrap();
            for r in &c.courses {
                assert!(r.problems.iter().all(|t| t.problem == Problem::SignedOut), "{r:?}");
                assert_eq!(r.problems.len(), 2);
            }
            assert_eq!(c.problems.len(), 2, "calendar and content");
        }
    }

    #[tokio::test]
    async fn no_course_list_means_no_check() {
        for (home, expected) in [(EXPIRED, Problem::SignedOut), ("Home", Problem::Blocked)] {
            let server = server(move |path| {
                if path == "/d2l/home" {
                    Some(response("200 OK", "", home))
                } else if path.contains("/lp/") {
                    Some(response("403 Forbidden", "", ""))
                } else {
                    None
                }
            });
            assert_eq!(run(&server, &[]).await, Err(expected));
        }
    }

    #[tokio::test]
    async fn crowdmark_failing_does_not_lose_learn() {
        let learn = server(|_| None);
        let other = TestServer::start(|_| response("401 Unauthorized", "", ""));
        let (crowdmark, base) = client(&other);
        let c = check(&learn_at(&learn), Some((&crowdmark, &base)), &HashMap::new(), now(), |_| ())
            .await
            .unwrap();
        assert_eq!(c.deadlines.len(), 2);
        assert_eq!(c.problems, [trouble(Part::Crowdmark, Problem::SignedOut)]);
    }
}
