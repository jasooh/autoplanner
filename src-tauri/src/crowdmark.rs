//! Assignments from Crowdmark, read the way its own student page reads them.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use tauri::Url;

use crate::access::Access;
use crate::session::{get_json, join, Problem};
use crate::term::Term;
use crate::types::{course_codes, Deadline, Source};

pub const CROWDMARK: &str = "https://app.crowdmark.com";
/// Crowdmark's sign-in page for Waterloo, with a "Sign in with LEARN" button.
pub const SIGN_IN: &str = "https://app.crowdmark.com/sign-in/waterloo";

const MAX_PAGES: usize = 50;

#[derive(Deserialize)]
struct Page<A, I = serde_json::Value> {
    data: Vec<Record<A>>,
    #[serde(default = "Vec::new")]
    included: Vec<Record<I>>,
    #[serde(default)]
    links: Links,
}

#[derive(Default, Deserialize)]
struct Links {
    next: Option<String>,
}

#[derive(Deserialize)]
struct Record<A> {
    id: String,
    attributes: A,
    #[serde(default)]
    relationships: Relationships,
}

#[derive(Default, Deserialize)]
struct Relationships {
    #[serde(rename = "exam-master")]
    master: Option<Link>,
    course: Option<Link>,
}

#[derive(Deserialize)]
struct Link {
    data: Option<Id>,
}

#[derive(Deserialize)]
struct Id {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Assignment {
    due: Option<DateTime<Utc>>,
    submitted_at: Option<String>,
    marks_sent_at: Option<String>,
}

#[derive(Deserialize)]
struct Master {
    title: Option<String>,
    due: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct Course {
    name: String,
}

/// A course the student is in.
#[derive(Debug, Clone, PartialEq)]
pub struct Enrolled {
    /// Cross-listed courses have several. The full name if there is no code.
    pub codes: Vec<String>,
    pub name: String,
    pub term: Option<Term>,
}

#[derive(Debug, Default)]
pub struct Found {
    /// Every course ever taken.
    pub courses: Vec<Enrolled>,
    /// Every dated or unfinished assessment, for all courses, with the
    /// course's semester if Crowdmark names one.
    pub deadlines: Vec<(Option<Term>, Deadline)>,
}

/// The name may leave the semester out. The ID, "cs-246-fall-2026", often
/// has it.
fn named_term(course: &Record<Course>) -> Option<Term> {
    Term::find(&course.attributes.name).or_else(|| Term::find(&course.id.replace('-', " ")))
}

fn codes(name: &str) -> Vec<String> {
    let codes = course_codes(name);
    if codes.is_empty() {
        vec![name.trim().to_owned()]
    } else {
        codes
    }
}

pub async fn read(client: &Access, base: &Url) -> Result<Found, Problem> {
    let (assignments, masters) =
        pages::<Assignment, Master>(client, base, "/api/v2/student/assignments?include[]=exam-master").await?;
    let (courses, _) = pages::<Course, serde_json::Value>(client, base, "/api/v2/student/courses").await?;

    let mut found = vec![];
    let mut latest: HashMap<&str, DateTime<Utc>> = HashMap::new();
    for a in assignments {
        // Without its details an assignment has no name, so the answer is not
        // one we understand.
        let master = linked(&a.relationships.master)
            .and_then(|id| masters.iter().find(|m| m.id == id))
            .ok_or(Problem::Unreadable)?;
        let due_at = a.attributes.due.or(master.attributes.due);
        let finished = a.attributes.submitted_at.is_some() || a.attributes.marks_sent_at.is_some();
        if due_at.is_none() && finished {
            continue;
        }
        let course = linked(&master.relationships.course).and_then(|id| courses.iter().find(|c| c.id == id));
        if let (Some(c), Some(at)) = (course, due_at) {
            let last = latest.entry(&c.id).or_insert(at);
            *last = at.max(*last);
        }
        let term = course.and_then(named_term);
        let course = course.map_or("Unknown course", |c| c.attributes.name.trim());
        let title = master.attributes.title.as_deref().unwrap_or("Untitled").trim();
        found.push((
            term,
            Deadline {
                source: Source::Crowdmark,
                source_id: a.id,
                course: codes(course).remove(0),
                title: title.to_owned(),
                due_at,
                all_day: false,
                closes_at: None,
                weight: None,
                date_text: None,
                sitting: None,
            },
        ));
    }
    let courses = courses.iter().map(|c| Enrolled {
        codes: codes(&c.attributes.name),
        name: c.attributes.name.trim().to_owned(),
        term: named_term(c).or_else(|| latest.get(c.id.as_str()).map(|at| Term::at(*at))),
    });
    Ok(Found {
        courses: courses.collect(),
        deadlines: found,
    })
}

fn linked(link: &Option<Link>) -> Option<&str> {
    link.as_ref()?.data.as_ref().map(|d| d.id.as_str())
}

async fn pages<A, I>(client: &Access, base: &Url, path: &str) -> Result<(Vec<Record<A>>, Vec<Record<I>>), Problem>
where
    A: for<'a> Deserialize<'a>,
    I: for<'a> Deserialize<'a>,
{
    let (mut data, mut included) = (vec![], vec![]);
    let mut url = join(base, path)?;
    for _ in 0..MAX_PAGES {
        let page: Page<A, I> = get_json(client, url.clone(), "application/vnd.api+json")
            .await
            .map_err(|p| match p {
                // A student may always read their own list, so a refusal means
                // the session has ended.
                Problem::Refused => Problem::SignedOut,
                other => other,
            })?;
        data.extend(page.data);
        included.extend(page.included);
        match page.links.next {
            Some(next) => url = join(base, &next)?,
            None => return Ok((data, included)),
        }
    }
    Err(Problem::Unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::testing::*;
    use crate::session::testing::client;
    use crate::test_server::{response, TestServer};
    use crate::types::Source;

    const COURSES: &str = r#"{"data":[
        {"id":"math-138","attributes":{"name":"MATH 138 - Winter 2027"}}]}"#;

    fn assignment(id: &str, due: &str, submitted: &str) -> String {
        format!(
            r#"{{"id":"{id}","type":"assignments",
                "attributes":{{"due":{due},"submitted-at":{submitted},"marks-sent-at":null}},
                "relationships":{{"exam-master":{{"data":{{"id":"m-{id}","type":"exam-masters"}}}}}}}}"#
        )
    }

    fn master(id: &str, title: &str, due: &str) -> String {
        format!(
            r#"{{"id":"m-{id}","type":"exam-masters","attributes":{{"title":"{title}","due":{due}}},
                "relationships":{{"course":{{"data":{{"id":"math-138"}}}}}}}}"#
        )
    }

    fn page(data: &[String], included: &[String], next: &str) -> String {
        format!(
            r#"{{"data":[{}],"included":[{}],"links":{{"next":{next}}}}}"#,
            data.join(","),
            included.join(",")
        )
    }

    fn server(assignments: impl Fn(&str) -> String + Send + 'static) -> TestServer {
        TestServer::start(move |path| {
            if path.starts_with("/api/v2/student/courses") {
                response("200 OK", "", COURSES)
            } else {
                assignments(path)
            }
        })
    }

    #[tokio::test]
    async fn assignments_get_their_title_course_and_date() {
        let own = "\"2027-02-04T04:59:00.000Z\"";
        let body = page(
            &[assignment("1", own, "null"), assignment("2", "null", "null")],
            &[
                master("1", "A3", "null"),
                master("2", "A4", "\"2027-02-06T04:59:00.000Z\""),
            ],
            "null",
        );
        let server = server(move |_| response("200 OK", "", &body));
        let (client, base) = client(&server);
        let found = read(&client, &base).await.unwrap().deadlines;
        assert!(found.iter().all(|(term, _)| *term == Term::from_code("1271")));
        let found: Vec<_> = found.into_iter().map(|(_, d)| d).collect();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].source, Source::Crowdmark);
        assert_eq!(found[0].source_id, "1");
        assert_eq!((found[0].course.as_str(), found[0].title.as_str()), ("MATH 138", "A3"));
        assert_eq!(found[0].due_at, at(FEB3_LATE));
        assert_eq!(found[1].due_at, at(FEB5_LATE), "falls back to the class date");
    }

    #[tokio::test]
    async fn every_course_is_listed_with_its_semester() {
        let dated = master("1", "Quiz", "\"2027-02-06T04:59:00.000Z\"").replace("math-138", "plain");
        let work = page(&[assignment("1", "null", "null")], &[dated], "null");
        let server = TestServer::start(move |path| {
            let courses = r#"{"data":[
                {"id":"cs-246-fall-2026","attributes":{"name":"CS 246 (Fall 2026)"}},
                {"id":"cs-245-winter-2027","attributes":{"name":"CS 245/SE 212"}},
                {"id":"plain","attributes":{"name":"STAT 231 Section 2"}},
                {"id":"old","attributes":{"name":"Practice"}}]}"#;
            response("200 OK", "", if path.contains("/courses") { courses } else { &work })
        });
        let (client, base) = client(&server);
        let found = read(&client, &base).await.unwrap().courses;
        let found: Vec<_> = found
            .iter()
            .map(|c| (c.codes.join("+"), c.term.map(Term::code).unwrap_or_default()))
            .collect();
        let expected = [
            ("CS 246", "1269"),
            ("CS 245+SE 212", "1271"),
            ("STAT 231", "1271"),
            ("Practice", ""),
        ];
        assert_eq!(found, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
    }

    #[tokio::test]
    async fn undated_work_is_kept_only_while_unfinished() {
        // A marked midterm has no due date, and asking for one makes no sense.
        let done = "\"2027-01-20T15:00:00.000Z\"";
        let body = page(
            &[assignment("1", "null", "null"), assignment("2", "null", done)],
            &[master("1", "Essay", "null"), master("2", "Midterm", "null")],
            "null",
        );
        let server = server(move |_| response("200 OK", "", &body));
        let (client, base) = client(&server);
        let found = read(&client, &base).await.unwrap().deadlines;
        let titles: Vec<_> = found.iter().map(|(_, d)| (d.title.as_str(), d.due_at)).collect();
        assert_eq!(titles, [("Essay", None)]);
    }

    #[tokio::test]
    async fn all_pages_are_read() {
        let first = page(
            &[assignment("1", "null", "null")],
            &[master("1", "A1", "null")],
            "\"/api/v2/student/assignments?page=2\"",
        );
        let second = page(&[assignment("2", "null", "null")], &[master("2", "A2", "null")], "null");
        let server = server(move |path| response("200 OK", "", if path.contains("page=2") { &second } else { &first }));
        let (client, base) = client(&server);
        assert_eq!(read(&client, &base).await.unwrap().deadlines.len(), 2);
    }

    #[tokio::test]
    async fn signed_out_or_strange_answers_are_not_empty() {
        for (reply, expected) in [
            (response("403 Forbidden", "", ""), Problem::SignedOut),
            (response("401 Unauthorized", "", ""), Problem::SignedOut),
            (response("200 OK", "", "{}"), Problem::Unreadable),
            (
                response("200 OK", "", &page(&[assignment("1", "null", "null")], &[], "null")),
                Problem::Unreadable,
            ),
            (
                response(
                    "200 OK",
                    "",
                    &page(
                        &[assignment("1", "\"soon\"", "null")],
                        &[master("1", "A1", "null")],
                        "null",
                    ),
                ),
                Problem::Unreadable,
            ),
        ] {
            let text = reply.clone();
            let server = server(move |_| reply.clone());
            let (client, base) = client(&server);
            assert_eq!(read(&client, &base).await.map(|_| ()), Err(expected), "{text}");
        }
    }
}
