pub mod access;
pub mod check;
pub mod crowdmark;
pub mod feed;
pub mod learn;
pub mod merge;
pub mod outline;
pub mod session;
pub mod sign_in;
pub mod store;
#[cfg(test)]
mod test_server;
pub mod types;

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tokio::sync::{Mutex, MutexGuard};

use check::{CourseChoice, CourseReport, Trouble};
use learn::Learn;
use merge::{Change, Merged};
use outline::OutlineProblem;
use session::{Problem, User};
use sign_in::Site;

/// Why a command did not work, for the main window to put into words.
#[derive(Debug, Serialize)]
#[serde(tag = "reason", content = "detail")]
pub enum Failure {
    Problem(Problem),
    Outline(OutlineProblem),
    /// Something else is still running.
    Busy,
    /// The saved deadlines belong to someone else. Holds the new name.
    DifferentStudent(String),
    /// A fault in the app or on this computer.
    Internal(String),
}

impl From<Problem> for Failure {
    fn from(p: Problem) -> Self {
        Failure::Problem(p)
    }
}

impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Self {
        Failure::Internal(format!("{e:#}"))
    }
}

impl From<rusqlite::Error> for Failure {
    fn from(e: rusqlite::Error) -> Self {
        Failure::Internal(format!("saved deadlines: {e}"))
    }
}

/// Held while signing in or checking, so two never overlap.
#[derive(Default)]
struct Running(Mutex<()>);

impl Running {
    fn start(&self) -> Result<MutexGuard<'_, ()>, Failure> {
        self.0.try_lock().map_err(|_| Failure::Busy)
    }
}

#[derive(Debug, PartialEq, Serialize)]
struct Saved {
    deadlines: Vec<Merged>,
    last_checked: Option<String>,
    /// Whether to include Crowdmark. `None` until the student has chosen.
    crowdmark: Option<bool>,
}

#[derive(Serialize)]
struct Checked {
    name: String,
    changes: Vec<Change>,
    /// Nothing was saved before, so everything is new.
    first: bool,
    courses: Vec<CourseReport>,
    choices: Vec<CourseChoice>,
    problems: Vec<Trouble>,
    saved: Saved,
}

const USER: &str = "user";
const LAST_CHECKED: &str = "last_checked";
const CROWDMARK: &str = "crowdmark";
const CHOICES: &str = "courses";
const HIDDEN: &str = "hidden";

fn database(app: &AppHandle) -> Result<Connection, Failure> {
    let folder = app.path().app_data_dir().map_err(anyhow::Error::from)?;
    std::fs::create_dir_all(&folder).map_err(anyhow::Error::from)?;
    Ok(store::open(&folder.join("deadlines.db"))?)
}

fn read_saved(db: &Connection) -> Result<Saved, Failure> {
    let hidden = hidden(db)?;
    let mut deadlines = store::load(db)?;
    deadlines.retain(|m| !hidden.contains(&m.deadline.course));
    Ok(Saved {
        deadlines,
        last_checked: store::setting(db, LAST_CHECKED)?,
        crowdmark: store::setting(db, CROWDMARK)?.map(|v| v == "yes"),
    })
}

fn choices(db: &Connection) -> Result<HashMap<u64, bool>, Failure> {
    let text = store::setting(db, CHOICES)?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

/// Codes of courses the student has unticked.
fn hidden(db: &Connection) -> Result<Vec<String>, Failure> {
    let text = store::setting(db, HIDDEN)?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

/// Makes sure the saved deadlines are this student's.
fn claim(db: &Connection, user: &User, replace: bool) -> Result<(), Failure> {
    let owner = store::setting(db, USER)?;
    if owner.is_some_and(|id| id != user.id) {
        if !replace {
            return Err(Failure::DifferentStudent(user.name.clone()));
        }
        store::clear(db)?;
        store::set_setting(db, CHOICES, "{}")?;
        store::set_setting(db, HIDDEN, "[]")?;
    }
    store::set_setting(db, USER, &user.id)?;
    Ok(())
}

#[tauri::command]
fn saved(app: AppHandle) -> Result<Saved, Failure> {
    read_saved(&database(&app)?)
}

/// Waits for the student. `false` means they closed the window.
#[tauri::command]
async fn sign_in(app: AppHandle, running: State<'_, Running>, site: String) -> Result<bool, Failure> {
    let _running = running.start()?;
    let site = if site == "crowdmark" { Site::Crowdmark } else { Site::Learn };
    Ok(sign_in::sign_in(&app, site).await??)
}

#[tauri::command]
async fn show_sign_in(app: AppHandle) -> Result<(), Failure> {
    Ok(sign_in::show(&app)?)
}

#[tauri::command]
async fn cancel_sign_in(app: AppHandle) -> Result<(), Failure> {
    Ok(sign_in::cancel(&app)?)
}

#[tauri::command]
async fn check(app: AppHandle, running: State<'_, Running>, replace: bool) -> Result<Checked, Failure> {
    let _running = running.start()?;
    let base = Site::Learn.base();
    let access = sign_in::access(&app, Site::Learn)?;
    let user = session::whoami(&access, &base).await?;

    let (choices, with_crowdmark) = {
        let db = database(&app)?;
        claim(&db, &user, replace)?;
        (choices(&db)?, store::setting(&db, CROWDMARK)?.as_deref() == Some("yes"))
    };
    let versions = session::versions(&access, &base).await?;
    let crowdmark_base = Site::Crowdmark.base();
    let crowdmark = with_crowdmark
        .then(|| sign_in::access(&app, Site::Crowdmark))
        .transpose()?;

    let now: DateTime<Utc> = Utc::now();
    let result = check::check(
        &Learn { access, base, versions },
        crowdmark.as_ref().map(|c| (c, &crowdmark_base)),
        &choices,
        now,
        |course| {
            let _ = app.emit_to("main", "course-checked", course);
        },
    )
    .await?;
    sign_in::close_all(&app)?;

    let db = database(&app)?;
    let codes = serde_json::to_string(&result.hidden).map_err(anyhow::Error::from)?;
    store::set_setting(&db, HIDDEN, &codes)?;
    let before = store::load(&db)?;
    let mut found = result.deadlines;
    found.retain(|d| !result.hidden.contains(&d.course));
    let fresh = merge::merge(found, vec![]);
    let changes = merge::diff(&before, &fresh);
    store::save(&db, &fresh)?;
    store::set_setting(&db, LAST_CHECKED, &now.to_rfc3339())?;
    Ok(Checked {
        name: user.name,
        changes,
        first: before.is_empty(),
        courses: result.courses,
        choices: result.choices,
        problems: result.problems,
        saved: read_saved(&db)?,
    })
}

#[derive(Debug, PartialEq, Serialize)]
struct AddedOutline {
    course: String,
    term: String,
    /// Deadlines in it, dated or not. Can be zero.
    found: usize,
    saved: Saved,
}

/// Adds a page saved from outline.uwaterloo.ca. The page is only read here,
/// and never shown.
fn save_outline(db: &Connection, html: &str) -> Result<AddedOutline, Failure> {
    let outline = outline::parse_outline(html).map_err(Failure::Outline)?;
    let before = store::load(db)?;
    // A cross-listed course goes by the code that LEARN uses.
    let known = |code: &&String| before.iter().any(|m| m.deadline.course == **code);
    let course = outline.courses.iter().find(known).unwrap_or(&outline.courses[0]).clone();
    let mut items = outline.items;
    for item in &mut items {
        item.course = course.clone();
    }
    let found = items.len();
    store::save(db, &merge::merge(vec![], items))?;
    Ok(AddedOutline { course, term: outline.term, found, saved: read_saved(db)? })
}

#[tauri::command]
fn add_outline(app: AppHandle, html: String) -> Result<AddedOutline, Failure> {
    save_outline(&database(&app)?, &html)
}

#[tauri::command]
fn choose_course(app: AppHandle, id: u64, checked: bool) -> Result<(), Failure> {
    let db = database(&app)?;
    let mut all = choices(&db)?;
    all.insert(id, checked);
    let text = serde_json::to_string(&all).map_err(anyhow::Error::from)?;
    Ok(store::set_setting(&db, CHOICES, &text)?)
}

#[tauri::command]
fn include_crowdmark(app: AppHandle, include: bool) -> Result<(), Failure> {
    Ok(store::set_setting(&database(&app)?, CROWDMARK, if include { "yes" } else { "no" })?)
}

/// Forgets the sign-ins. Saved deadlines stay.
#[tauri::command]
async fn disconnect(app: AppHandle, running: State<'_, Running>) -> Result<(), Failure> {
    let _running = running.start()?;
    sign_in::close_all(&app)?;
    if let Some(window) = app.get_webview_window("main") {
        window.clear_all_browsing_data().map_err(anyhow::Error::from)?;
    }
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .manage(Running::default())
        .on_window_event(|window, event| {
            // Without the main window a sign-in window would be left with no purpose.
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            saved,
            sign_in,
            show_sign_in,
            cancel_sign_in,
            check,
            add_outline,
            choose_course,
            include_crowdmark,
            disconnect
        ])
        .run(tauri::generate_context!())
        .expect("error while running Autoplanner");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::testing::*;
    use crate::types::Deadline;

    #[test]
    fn another_students_deadlines_are_not_mixed_in() {
        let db = store::open(std::path::Path::new(":memory:")).unwrap();
        let user = |id: &str| User { id: id.into(), name: "Made".into() };
        claim(&db, &user("1"), false).unwrap();
        store::save(&db, &merge::merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
        claim(&db, &user("1"), false).unwrap();
        assert_eq!(store::load(&db).unwrap().len(), 1);

        assert!(matches!(claim(&db, &user("2"), false), Err(Failure::DifferentStudent(_))));
        assert_eq!(store::load(&db).unwrap().len(), 1, "nothing is lost by asking");
        claim(&db, &user("2"), true).unwrap();
        assert_eq!(store::load(&db).unwrap(), []);
        claim(&db, &user("2"), false).unwrap();
    }

    #[test]
    fn an_outline_joins_what_learn_already_gave() {
        let db = store::open(std::path::Path::new(":memory:")).unwrap();
        // The same assignment, under the course's other code.
        let a1 = Deadline { course: "SE 212".into(), ..learn("1", "A1", "2026-09-23T01:00:00Z") };
        store::save(&db, &merge::merge(vec![a1], vec![])).unwrap();
        let page = include_str!("../../fixtures/outline.html").replace(
            r#"<span class="outline-courses">CS 136</span>"#,
            r#"<span class="outline-courses">CS 136, SE 212</span>"#,
        );
        let added = save_outline(&db, &page).unwrap();
        assert_eq!((added.course.as_str(), added.found), ("SE 212", 8));
        assert_eq!(added.saved.deadlines.len(), 8, "A1 is not listed twice");
        // The same outline again, as after a new revision.
        assert_eq!(save_outline(&db, &page).unwrap().saved.deadlines.len(), 8);
    }

    #[test]
    fn hidden_courses_are_kept_but_not_shown() {
        let db = store::open(std::path::Path::new(":memory:")).unwrap();
        store::save(&db, &merge::merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
        store::set_setting(&db, HIDDEN, r#"["CS 136"]"#).unwrap();
        assert_eq!(read_saved(&db).unwrap().deadlines, []);
        assert_eq!(store::load(&db).unwrap().len(), 1);
    }
}
