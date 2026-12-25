pub mod access;
pub mod check;
pub mod courses;
pub mod crowdmark;
mod debug;
pub mod feed;
pub mod learn;
pub mod merge;
pub mod odyssey;
pub mod outline;
pub mod outline_site;
pub mod own;
pub mod session;
pub mod sign_in;
pub mod store;
pub mod suggest;
pub mod term;
#[cfg(test)]
mod test_server;
pub mod types;

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::{de::DeserializeOwned, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, Url, WindowEvent};
use tokio::sync::{Mutex, MutexGuard};

use access::Access;
use check::{CourseReport, OutlineState, Part, Sites, Trouble};
use courses::{Choices, Semesters};
use learn::Learn;
use merge::Change;
use own::{About, Hidden, Lines, Own, Shown, Unclear, View};
use session::{Problem, User};
use sign_in::Site;
use term::Term;

/// Why a command did not work, for the main window to put into words.
#[derive(Debug, Serialize)]
#[serde(tag = "reason", content = "detail")]
pub enum Failure {
    Problem(Problem),
    /// No semester has been chosen yet.
    NoSemester,
    /// Something else is still running.
    Busy,
    /// The saved deadlines belong to someone else. Holds the new name.
    DifferentStudent(String),
    /// Not a date in or near the semester.
    BadDate,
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
    semester: Option<Term>,
    deadlines: Vec<Shown>,
    /// Lines of the outlines that may be deadlines.
    unclear: Vec<Unclear>,
    /// What the student hid, to be able to undo it.
    hidden: Vec<Hidden>,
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
    /// Courses that were not checked because Crowdmark doesn't have them.
    left_out: Vec<String>,
    problems: Vec<Trouble>,
    /// A later semester the student could switch to.
    newer: Option<Term>,
    saved: Saved,
}

const USER: &str = "user";
const LAST_CHECKED: &str = "last_checked";
const CROWDMARK: &str = "crowdmark";
const CHOICES: &str = "course_choices";
const SEMESTER: &str = "semester";
const HIDDEN: &str = "hidden";
const OWN: &str = "own";
const LINES: &str = "unclear_lines";

fn database(app: &AppHandle) -> Result<Connection, Failure> {
    let folder = app.path().app_data_dir().map_err(anyhow::Error::from)?;
    std::fs::create_dir_all(&folder).map_err(anyhow::Error::from)?;
    Ok(store::open(&folder.join("deadlines.db"))?)
}

/// The key of a setting that each semester has its own of.
fn of(term: Term, key: &str) -> String {
    format!("{key} {}", term.code())
}

fn semester(db: &Connection) -> Result<Option<Term>, Failure> {
    Ok(store::setting(db, SEMESTER)?.and_then(|code| Term::from_code(&code)))
}

fn read_saved(db: &Connection) -> Result<Saved, Failure> {
    let semester = semester(db)?;
    let (term, hidden, checked) = match semester {
        Some(t) => (t.code(), of(t, HIDDEN), of(t, LAST_CHECKED)),
        // Saved before the app asked for a semester.
        None => (String::new(), HIDDEN.to_owned(), LAST_CHECKED.to_owned()),
    };
    let hidden: Vec<String> = json_setting(db, &hidden)?;
    let deadlines = store::load(db, &term)?;
    let mut view = match semester {
        Some(t) => own::view(deadlines, own_dates(db, t)?, json_setting(db, &of(t, LINES))?, t),
        None => own::view(deadlines, Own::default(), Lines::new(), Term::at(Utc::now())),
    };
    view.deadlines.retain(|s| !hidden.contains(&s.merged.deadline.course));
    view.unclear.retain(|u| !hidden.contains(&u.course));
    view.hidden.retain(|h| !hidden.contains(&h.course));
    let View { deadlines, unclear, hidden } = view;
    Ok(Saved {
        semester,
        deadlines,
        unclear,
        hidden,
        last_checked: store::setting(db, &checked)?,
        crowdmark: store::setting(db, CROWDMARK)?.map(|v| v == "yes"),
    })
}

fn json_setting<T: DeserializeOwned + Default>(db: &Connection, key: &str) -> Result<T, Failure> {
    let text = store::setting(db, key)?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

/// Unlike other settings, these can't be collected again, so a fault is an
/// error and not an empty list that would be saved over them.
fn own_dates(db: &Connection, term: Term) -> Result<Own, Failure> {
    let text = store::setting(db, &of(term, OWN))?;
    let own = text.map(|t| serde_json::from_str(&t)).transpose().map_err(anyhow::Error::from)?;
    Ok(own.unwrap_or_default())
}

/// Changes what the student decided in the chosen semester.
fn change_own(db: &Connection, change: impl FnOnce(&mut Own, Term) -> Result<(), Failure>) -> Result<Saved, Failure> {
    let term = semester(db)?.ok_or(Failure::NoSemester)?;
    let mut own = own_dates(db, term)?;
    change(&mut own, term)?;
    let text = serde_json::to_string(&own).map_err(anyhow::Error::from)?;
    store::set_setting(db, &of(term, OWN), &text)?;
    read_saved(db)
}

/// Keeps the unclear lines of the outlines that were read. Other courses keep
/// what they had.
fn save_lines(db: &Connection, term: Term, courses: &[CourseReport]) -> Result<(), Failure> {
    let mut lines: Lines = json_setting(db, &of(term, LINES))?;
    for c in courses {
        let failed = c.problems.iter().any(|t| t.part == Part::Outline);
        if !failed && matches!(c.outline, OutlineState::Read { .. } | OutlineState::NoDates) {
            lines.insert(c.course.clone(), c.mentions.clone());
        }
    }
    let text = serde_json::to_string(&lines).map_err(anyhow::Error::from)?;
    Ok(store::set_setting(db, &of(term, LINES), &text)?)
}

/// Makes sure the saved deadlines are this student's.
fn claim(db: &Connection, user: &User, replace: bool) -> Result<(), Failure> {
    let owner = store::setting(db, USER)?;
    if owner.is_some_and(|id| id != user.id) {
        if !replace {
            return Err(Failure::DifferentStudent(user.name.clone()));
        }
        // Chosen on the screen just before signing in, so it is theirs.
        let crowdmark = store::setting(db, CROWDMARK)?;
        store::clear(db)?;
        if let Some(value) = crowdmark {
            store::set_setting(db, CROWDMARK, &value)?;
        }
    }
    store::set_setting(db, USER, &user.id)?;
    Ok(())
}

fn choose(db: &Connection, term: Term, changed: Choices) -> Result<(), Failure> {
    let mut all: Choices = json_setting(db, CHOICES)?;
    all.extend(changed);
    let text = serde_json::to_string(&all).map_err(anyhow::Error::from)?;
    store::set_setting(db, CHOICES, &text)?;
    store::set_setting(db, SEMESTER, &term.code())?;
    Ok(())
}

#[tauri::command]
fn saved(app: AppHandle) -> Result<Saved, Failure> {
    read_saved(&database(&app)?)
}

/// Adds the student's own date to a deadline or an unclear line, or changes the
/// one with this ID. `day` and `time` are Waterloo time.
#[tauri::command]
fn set_date(
    app: AppHandle,
    id: Option<u64>,
    course: String,
    about: About,
    title: String,
    day: String,
    time: Option<String>,
) -> Result<Saved, Failure> {
    change_own(&database(&app)?, |own, term| {
        let at = own::date(&day, time.as_deref(), term).ok_or(Failure::BadDate)?;
        own.set(id, course, about, title, at);
        Ok(())
    })
}

#[tauri::command]
fn remove_date(app: AppHandle, id: u64) -> Result<Saved, Failure> {
    change_own(&database(&app)?, |own, _| {
        own.remove(id);
        Ok(())
    })
}

/// Hides an undated deadline or an unclear line, or brings it back.
#[tauri::command]
fn hide_item(app: AppHandle, item: Hidden, hide: bool) -> Result<Saved, Failure> {
    change_own(&database(&app)?, |own, _| {
        own.hide(item, hide);
        Ok(())
    })
}

/// Waits for the student. `false` means they closed the window.
#[tauri::command]
async fn sign_in(app: AppHandle, running: State<'_, Running>, site: String) -> Result<bool, Failure> {
    let _running = running.start()?;
    let site = match site.as_str() {
        "crowdmark" => Site::Crowdmark,
        "outline" => Site::Outline,
        "odyssey" => Site::Odyssey,
        _ => Site::Learn,
    };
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

/// Confirms who is signed in, and gets LEARN ready to read.
async fn open_learn(app: &AppHandle, replace: bool) -> Result<(Learn, User), Failure> {
    let base = Site::Learn.base();
    let access = sign_in::access(app, Site::Learn)?;
    let user = session::whoami(&access, &base).await?;
    claim(&database(app)?, &user, replace)?;
    let versions = session::versions(&access, &base).await?;
    Ok((Learn { access, base, versions }, user))
}

/// Every site, ready to read.
struct Opened {
    learn: Learn,
    outline: (Access, Url),
    crowdmark: Option<(Access, Url)>,
    odyssey: (Access, Url),
}

impl Opened {
    async fn new(app: &AppHandle, replace: bool) -> Result<(Opened, User), Failure> {
        let (learn, user) = open_learn(app, replace).await?;
        let with_crowdmark = store::setting(&database(app)?, CROWDMARK)?.as_deref() == Some("yes");
        let open = |site: Site| sign_in::access(app, site).map(|a| (a, site.base()));
        let outline = open(Site::Outline)?;
        let odyssey = open(Site::Odyssey)?;
        let crowdmark = with_crowdmark.then(|| open(Site::Crowdmark)).transpose()?;
        Ok((Opened { learn, outline, crowdmark, odyssey }, user))
    }

    fn sites(&self) -> Sites<'_> {
        Sites {
            learn: &self.learn,
            outline: (&self.outline.0, &self.outline.1),
            crowdmark: self.crowdmark.as_ref().map(|(a, b)| (a, b)),
            odyssey: Some((&self.odyssey.0, &self.odyssey.1)),
        }
    }
}

/// What the student can choose from. `replace` forgets another student's data.
#[tauri::command]
async fn semesters(
    app: AppHandle,
    running: State<'_, Running>,
    replace: bool,
) -> Result<Semesters, Failure> {
    let _running = running.start()?;
    let (opened, _) = Opened::new(&app, replace).await?;
    let now = Utc::now();
    let listing = check::list_courses(&opened.sites(), now).await?;
    let choices = json_setting(&database(&app)?, CHOICES)?;
    let problems = (listing.outline_problem(), listing.crowdmark_problem());
    Ok(courses::semesters(&listing.courses, problems.0, problems.1, &choices, now))
}

/// Remembers the semester, and which courses are ticked, by course ID.
#[tauri::command]
fn choose_semester(app: AppHandle, term: String, courses: Choices) -> Result<Saved, Failure> {
    let term = Term::from_code(&term).ok_or(Failure::NoSemester)?;
    let db = database(&app)?;
    choose(&db, term, courses)?;
    read_saved(&db)
}

fn chosen(app: &AppHandle) -> Result<(Term, Choices), Failure> {
    let db = database(app)?;
    Ok((semester(&db)?.ok_or(Failure::NoSemester)?, json_setting(&db, CHOICES)?))
}

#[tauri::command]
async fn check(app: AppHandle, running: State<'_, Running>) -> Result<Checked, Failure> {
    let _running = running.start()?;
    let (opened, user) = Opened::new(&app, false).await?;
    let (term, choices) = chosen(&app)?;
    let now: DateTime<Utc> = Utc::now();
    let result = check::check(&opened.sites(), term, &choices, now, |course| {
        let _ = app.emit_to("main", "course-checked", course);
    })
    .await?;
    sign_in::close_all(&app)?;

    let db = database(&app)?;
    let codes = serde_json::to_string(&result.hidden).map_err(anyhow::Error::from)?;
    store::set_setting(&db, &of(term, HIDDEN), &codes)?;
    let before = store::load(&db, &term.code())?;
    let fresh = merge::merge(result.deadlines, result.outlines);
    let changes = merge::diff(&before, &fresh);
    store::save(&db, &term.code(), &fresh)?;
    let read = result.courses.iter().filter(|c| {
        matches!(c.outline, OutlineState::Read { .. })
            && !c.problems.iter().any(|t| t.part == Part::Outline)
    });
    let read: Vec<&str> = read.map(|c| c.course.as_str()).collect();
    store::forget_gone(&db, &term.code(), &read, &fresh)?;
    save_lines(&db, term, &result.courses)?;
    store::set_setting(&db, &of(term, LAST_CHECKED), &now.to_rfc3339())?;
    Ok(Checked {
        name: user.name,
        changes,
        first: before.is_empty(),
        courses: result.courses,
        left_out: result.left_out,
        problems: result.problems,
        newer: result.newer,
        saved: read_saved(&db)?,
    })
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

/// Saves and opens a report on how the semester's outlines were read. Not in
/// the finished app, because it keeps whole pages.
#[tauri::command]
async fn debug_outlines(app: AppHandle, running: State<'_, Running>) -> Result<String, Failure> {
    if !cfg!(debug_assertions) {
        return Err(Failure::Internal("this only works while developing".into()));
    }
    let _running = running.start()?;
    let (opened, _) = Opened::new(&app, false).await?;
    let (term, choices) = chosen(&app)?;
    let sites = opened.sites();
    let listing = check::list_courses(&sites, Utc::now()).await?;
    let report = debug::outlines(&sites, &listing, term, &choices).await?;
    sign_in::close_all(&app)?;
    // The app says where it is, so it can also be opened by hand.
    let _ = debug::open(&report);
    Ok(report.display().to_string())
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
            set_date,
            remove_date,
            hide_item,
            sign_in,
            show_sign_in,
            cancel_sign_in,
            semesters,
            choose_semester,
            check,
            include_crowdmark,
            disconnect,
            debug_outlines
        ])
        .run(tauri::generate_context!())
        .expect("error while running Autoplanner");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::testing::*;

    fn db() -> Connection {
        store::open(std::path::Path::new(":memory:")).unwrap()
    }

    fn term(code: &str) -> Term {
        Term::from_code(code).unwrap()
    }

    #[test]
    fn another_students_deadlines_are_not_mixed_in() {
        let db = db();
        let user = |id: &str| User { id: id.into(), name: "Made".into() };
        claim(&db, &user("1"), false).unwrap();
        choose(&db, term("1271"), Choices::from([("1271 CS 136".into(), false)])).unwrap();
        store::set_setting(&db, CROWDMARK, "no").unwrap();
        store::save(&db, "1271", &merge::merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
        claim(&db, &user("1"), false).unwrap();
        assert_eq!(read_saved(&db).unwrap().deadlines.len(), 1);

        assert!(matches!(claim(&db, &user("2"), false), Err(Failure::DifferentStudent(_))));
        assert_eq!(read_saved(&db).unwrap().deadlines.len(), 1, "nothing is lost by asking");
        claim(&db, &user("2"), true).unwrap();
        let empty = Saved { semester: None, deadlines: vec![], unclear: vec![], hidden: vec![], last_checked: None, crowdmark: Some(false) };
        assert_eq!(read_saved(&db).unwrap(), empty);
        assert_eq!(json_setting::<Choices>(&db, CHOICES).unwrap(), Choices::new());
        claim(&db, &user("2"), false).unwrap();
    }

    #[test]
    fn only_the_chosen_semester_is_shown() {
        let db = db();
        let save = |term, due| {
            store::save(&db, term, &merge::merge(vec![learn("1", "A3", due)], vec![])).unwrap()
        };
        save("", FEB3_LATE);
        assert_eq!(read_saved(&db).unwrap().deadlines.len(), 1, "from before semesters");

        choose(&db, term("1271"), Choices::new()).unwrap();
        store::set_setting(&db, &of(term("1271"), LAST_CHECKED), "2027-02-01T12:00:00Z").unwrap();
        assert_eq!(read_saved(&db).unwrap().deadlines, []);
        save("1271", FEB5_LATE);
        assert_eq!(read_saved(&db).unwrap().deadlines[0].merged.deadline.due_at, at(FEB5_LATE));

        choose(&db, term("1269"), Choices::new()).unwrap();
        let fall = read_saved(&db).unwrap();
        assert_eq!((fall.deadlines.len(), fall.last_checked), (0, None));
        choose(&db, term("1271"), Choices::new()).unwrap();
        assert_eq!(read_saved(&db).unwrap().deadlines.len(), 1, "switching back loses nothing");
    }

    #[test]
    fn own_dates_and_unclear_lines_last() {
        let db = db();
        choose(&db, term("1271"), Choices::new()).unwrap();
        let report = |outline, line: &str| CourseReport {
            course: "CS 136".into(),
            on_learn: courses::OnLearn::Open,
            found: 0,
            outline,
            mentions: vec![line.into()],
            problems: vec![],
        };
        let read = || OutlineState::Read { found: 0, undated: 0 };
        save_lines(&db, term("1271"), &[report(read(), "Lab 1 is due Feb 3.")]).unwrap();
        save_lines(&db, term("1271"), &[report(OutlineState::Unknown, "")]).unwrap();
        assert_eq!(read_saved(&db).unwrap().unclear[0].line, "Lab 1 is due Feb 3.");

        let add = |own: &mut Own, term| {
            let at = own::date("2027-02-03", None, term).unwrap();
            own.set(None, "CS 136".into(), About::Line("Lab 1 is due Feb 3.".into()), "Lab 1".into(), at);
            Ok(())
        };
        let saved = change_own(&db, add).unwrap();
        assert_eq!((saved.deadlines.len(), saved.unclear.len()), (1, 0));
        // The line is gone from the outline, but the student's date stays.
        save_lines(&db, term("1271"), &[report(read(), "Other lab, Feb 4")]).unwrap();
        assert_eq!(read_saved(&db).unwrap().deadlines.len(), 1);
        choose(&db, term("1269"), Choices::new()).unwrap();
        assert_eq!(read_saved(&db).unwrap().deadlines.len(), 0);

        choose(&db, term("1271"), Choices::new()).unwrap();
        store::set_setting(&db, &of(term("1271"), OWN), "broken").unwrap();
        assert!(matches!(change_own(&db, |_, _| Ok(())), Err(Failure::Internal(_))));
        assert_eq!(store::setting(&db, &of(term("1271"), OWN)).unwrap().as_deref(), Some("broken"));
    }

    #[test]
    fn hidden_courses_are_kept_but_not_shown() {
        let db = db();
        choose(&db, term("1271"), Choices::new()).unwrap();
        store::save(&db, "1271", &merge::merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
        store::set_setting(&db, &of(term("1271"), HIDDEN), r#"["CS 136"]"#).unwrap();
        assert_eq!(read_saved(&db).unwrap().deadlines, []);
        assert_eq!(store::load(&db, "1271").unwrap().len(), 1);
    }
}
