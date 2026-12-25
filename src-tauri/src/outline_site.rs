//! The student's own course outlines on outline.uwaterloo.ca. Read only.
//!
//! The list comes from the request the site's front page makes for "My
//! Enrolled Courses". It is not documented and may change.

use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use tauri::Url;

use crate::access::Access;
use crate::outline::{parse_outline, Outline, OutlineProblem};
use crate::session::{get_json, get_page, join, Problem, JSON};
use crate::term::Term;
use crate::types::course_codes;

pub const OUTLINE: &str = "https://outline.uwaterloo.ca";

#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    /// Cross-listed courses have several.
    pub codes: Vec<String>,
    pub title: String,
    pub term: Term,
    /// `None` if there is no page to read.
    pub path: Option<String>,
}

pub async fn list(access: &Access, base: &Url) -> Result<Vec<Listed>, Problem> {
    static PATH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^/viewer/view/[A-Za-z0-9-]+/?$").unwrap());
    #[derive(Deserialize)]
    struct Row {
        term: String,
        courses: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        url: Option<String>,
    }
    // With nothing to search for, the site gives the student's own courses.
    let rows: Vec<Row> = get_json(access, join(base, "/viewer/api/search/?q=")?, JSON).await?;
    rows.into_iter()
        .map(|row| {
            let codes = course_codes(&row.courses);
            Ok(Listed {
                codes: if codes.is_empty() { vec![row.courses.trim().to_owned()] } else { codes },
                title: row.title.unwrap_or_default().trim().to_owned(),
                term: Term::from_code(&row.term).ok_or(Problem::Unreadable)?,
                path: row.url.filter(|u| PATH.is_match(u)),
            })
        })
        .collect()
}

pub async fn page(access: &Access, base: &Url, path: &str) -> Result<String, Problem> {
    get_page(access, join(base, path)?).await
}

/// Reads one outline. `Ok(None)` means it gives no dates or marks.
pub async fn read(
    access: &Access,
    base: &Url,
    path: &str,
    term: Term,
) -> Result<Option<Outline>, Problem> {
    match parse_outline(&page(access, base, path).await?) {
        Ok(outline) if outline.term == term.name() => Ok(Some(outline)),
        Err(OutlineProblem::NoDates) => Ok(None),
        // Another semester's dates would be wrong without looking wrong.
        Ok(_) | Err(OutlineProblem::NotAnOutline) => Err(Problem::Unreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::testing::client;
    use crate::test_server::{response, TestServer};

    fn term(code: &str) -> Term {
        Term::from_code(code).unwrap()
    }

    #[tokio::test]
    async fn lists_the_students_courses() {
        let server = TestServer::start(|path| {
            assert_eq!(path, "/viewer/api/search/?q=");
            response("200 OK", "", r#"[
                {"term":"1271","courses":"CS 343, SE 343","sections":"001","title":"Concurrency",
                 "url":"/viewer/view/nc7p8w","instructors":["Made Up"]},
                {"term":"1269","courses":"SE 380","title":"Control","url":null},
                {"term":"1269","courses":"SE 390","title":"Design","url":"https://evil.example/viewer/view/a1"},
                {"term":"1269","courses":"SE 464","title":"Software","url":"/viewer/view/../../oidc/logout/"}
            ]"#)
        });
        let (access, base) = client(&server);
        let found = list(&access, &base).await.unwrap();
        assert_eq!(found[0], Listed {
            codes: vec!["CS 343".into(), "SE 343".into()],
            title: "Concurrency".into(),
            term: term("1271"),
            path: Some("/viewer/view/nc7p8w".into()),
        });
        let paths: Vec<_> = found[1..].iter().map(|l| l.path.as_deref()).collect();
        assert_eq!(paths, [None; 3], "only this site's outline pages are opened");
    }

    #[tokio::test]
    async fn failures_are_never_an_empty_list() {
        for (reply, expected) in [
            (response("302 Found", "Location: https://sso.example/login\r\n", ""), Problem::SignedOut),
            (response("403 Forbidden", "", ""), Problem::Refused),
            (response("200 OK", "", r#"[{"term":"soon","courses":"CS 1","title":""}]"#), Problem::Unreadable),
            (response("200 OK", "", "{}"), Problem::Unreadable),
        ] {
            let server = TestServer::start(move |_| reply.clone());
            let (access, base) = client(&server);
            assert_eq!(list(&access, &base).await, Err(expected));
        }
    }

    #[tokio::test]
    async fn a_signed_out_visit_ends_on_the_sites_own_login_page() {
        let server = TestServer::start(|path| match path {
            "/oidc/login/" => response("200 OK", "", "<html>Sign in</html>"),
            _ => response("302 Found", "Location: /oidc/login/\r\n", ""),
        });
        let (access, base) = client(&server);
        assert_eq!(list(&access, &base).await, Err(Problem::SignedOut));
        assert_eq!(read(&access, &base, "/viewer/view/a", term("1269")).await, Err(Problem::SignedOut));
    }

    #[tokio::test]
    async fn an_outline_page_is_read() {
        let page = include_str!("../../fixtures/outline.html");
        let server = TestServer::start(move |path| match path {
            "/viewer/view/a1" => response("200 OK", "", page),
            "/viewer/view/b2" => response("200 OK", "", page.split("<table").next().unwrap()),
            _ => response("200 OK", "", "<html>Something else</html>"),
        });
        let (access, base) = client(&server);
        let read = |path, code| read(&access, &base, path, term(code));
        assert_eq!(read("/viewer/view/a1", "1269").await.unwrap().unwrap().items.len(), 8);
        assert_eq!(read("/viewer/view/b2", "1269").await, Ok(None));
        assert_eq!(read("/viewer/view/c3", "1269").await, Err(Problem::Unreadable));
        assert_eq!(
            read("/viewer/view/a1", "1271").await,
            Err(Problem::Unreadable),
            "dates from another semester are never used"
        );
    }
}
