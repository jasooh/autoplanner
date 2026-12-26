mod access;
mod category;
mod check;
mod courses;
mod crowdmark;
mod debug;
mod learn;
mod lessons;
mod merge;
mod noted;
mod odyssey;
mod outline;
mod outline_site;
mod own;
mod session;
mod sign_in;
mod store;
mod suggest;
mod term;
#[cfg(test)]
mod test_server;
mod types;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, Url, WindowEvent};
use tokio::sync::{Mutex, MutexGuard};

use access::Access;
use category::Category;
use check::{Check, CourseReport, OutlineState, Part, Sites, Trouble};
use courses::{Choices, Course, CourseList, Semesters};
use learn::Learn;
use lessons::{Choice, Lesson, Meeting, Sections};
use merge::Merged;
use own::{Action, Entry, Lines, Mine, New, News, Refused};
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
    /// Not a day of the semester, or not a time that makes sense there.
    BadDate,
    NoName,
    /// A class or another category is called that.
    NameTaken,
    /// What she answered has changed since. Nothing was saved.
    Changed,
    /// A fault in the app or on this computer.
    Internal(String),
}

impl From<Refused> for Failure {
    fn from(why: Refused) -> Self {
        match why {
            Refused::BadDate => Failure::BadDate,
            Refused::NoName => Failure::NoName,
            Refused::Changed => Failure::Changed,
        }
    }
}

impl From<category::Refused> for Failure {
    fn from(why: category::Refused) -> Self {
        match why {
            category::Refused::NoName => Failure::NoName,
            category::Refused::NameTaken => Failure::NameTaken,
            category::Refused::Changed => Failure::Changed,
        }
    }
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

/// The first and last day that anything can be dated.
#[derive(Debug, PartialEq, Serialize)]
struct Span {
    first: NaiveDate,
    last: NaiveDate,
}

#[derive(Debug, PartialEq, Serialize)]
struct Saved {
    semester: Option<Term>,
    span: Option<Span>,
    /// Codes of the courses that are shown.
    courses: Vec<String>,
    /// Her own, also those she deleted.
    categories: Vec<Category>,
    entries: Vec<Entry>,
    lessons: Vec<Lesson>,
    /// Courses with more than one section.
    sections: Vec<Choice>,
    last_checked: Option<String>,
    /// Whether to include Crowdmark. `None` until the student has chosen.
    crowdmark: Option<bool>,
    /// Codes of ticked courses that have not been read, or not completely.
    unread: Vec<String>,
    /// How the last check of each course went.
    reports: Vec<CourseReport>,
    /// Problems of the last check that are not about one course.
    problems: Vec<Trouble>,
    /// Whether she has been shown around.
    toured: bool,
}

#[derive(Serialize)]
struct Checked {
    name: String,
    news: Vec<News>,
    /// Nothing was saved before, so everything is new.
    first: bool,
    /// A later semester the student could switch to.
    newer: Option<Term>,
    saved: Saved,
}

/// What changed, and how to take it back.
#[derive(Debug, PartialEq, Serialize)]
struct Done {
    saved: Saved,
    /// The entry as it is now, if it is still there.
    id: Option<String>,
    undo: Undo,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Undo {
    id: i64,
    rev: i64,
}

const USER: &str = "user";
const LAST_CHECKED: &str = "last_checked";
const CROWDMARK: &str = "crowdmark";
const CHOICES: &str = "course_choices";
const SEMESTER: &str = "semester";
const HIDDEN: &str = "hidden";
const LINES: &str = "unclear_lines";
const COURSES: &str = "courses";
/// Hers in every semester. What is in them belongs to one.
const CATEGORIES: &str = "categories";
const MEETINGS: &str = "meetings";
const SECTIONS: &str = "sections";
const REPORTS: &str = "reports";
const PROBLEMS: &str = "problems";
const TOURED: &str = "toured";
/// IDs of the courses that are saved completely.
const READ: &str = "read";

fn folder(app: &AppHandle) -> Result<PathBuf, Failure> {
    let folder = app.path().app_data_dir().map_err(anyhow::Error::from)?;
    std::fs::create_dir_all(&folder).map_err(anyhow::Error::from)?;
    Ok(folder)
}

fn database(app: &AppHandle) -> Result<Connection, Failure> {
    desk(&folder(app)?, false)
}

/// The saved deadlines, or while she is being shown around, a copy of them
/// that nothing is ever read back from.
fn desk(folder: &Path, practice: bool) -> Result<Connection, Failure> {
    if !practice {
        return Ok(store::open(&folder.join(DEADLINES))?);
    }
    let file = folder.join(PRACTICE);
    if !file.exists() {
        return Err(Failure::Changed);
    }
    Ok(store::open(&file)?)
}

const DEADLINES: &str = "deadlines.db";
const PRACTICE: &str = "practice.db";

/// The key of a setting that each semester has its own of.
fn of(term: Term, key: &str) -> String {
    format!("{key} {}", term.code())
}

fn semester(db: &Connection) -> Result<Option<Term>, Failure> {
    Ok(store::setting(db, SEMESTER)?.and_then(|code| Term::from_code(&code)))
}

/// What is saved of one semester.
struct Shelf {
    term: Term,
    items: Vec<Merged>,
    mine: Vec<Mine>,
    lines: Lines,
}

impl Shelf {
    fn read(db: &Connection, term: Term) -> Result<Shelf, Failure> {
        let code = term.code();
        Ok(Shelf {
            term,
            items: store::load(db, &code)?,
            mine: store::mine(db, &code)?,
            lines: json_setting(db, &of(term, LINES))?,
        })
    }

    fn entries(&self) -> Vec<Entry> {
        own::view(&self.items, &self.mine, &self.lines, self.term)
    }
}

fn read_saved(db: &Connection) -> Result<Saved, Failure> {
    let semester = semester(db)?;
    let mut saved = Saved {
        semester,
        span: semester.map(|t| Span {
            first: t.first(),
            last: t.last(),
        }),
        courses: vec![],
        categories: vec![],
        entries: vec![],
        lessons: vec![],
        sections: vec![],
        last_checked: None,
        crowdmark: store::setting(db, CROWDMARK)?.map(|v| v == "yes"),
        unread: vec![],
        reports: vec![],
        problems: vec![],
        toured: store::setting(db, TOURED)?.is_some(),
    };
    let Some(term) = semester else { return Ok(saved) };
    let hidden: Vec<String> = json_setting(db, &of(term, HIDDEN))?;
    let shown = |course: &String| !hidden.contains(course);
    saved.entries = Shelf::read(db, term)?.entries();
    saved.entries.retain(|e| shown(&e.course));
    let mut meetings: BTreeMap<String, Vec<Meeting>> = json_setting(db, &of(term, MEETINGS))?;
    meetings.retain(|course, _| shown(course));
    (saved.lessons, saved.sections) = lessons::hers(&meetings, &json_setting(db, &of(term, SECTIONS))?);
    saved.reports = json_setting(db, &of(term, REPORTS))?;
    saved.reports.retain(|r| shown(&r.course));
    saved.problems = json_setting(db, &of(term, PROBLEMS))?;
    saved.last_checked = store::setting(db, &of(term, LAST_CHECKED))?;
    saved.unread = unread(db, term)?;

    let listed = ticked(db, term)?.into_iter().map(|c| c.code);
    let dated = saved
        .entries
        .iter()
        .filter(|e| !e.gone && !category::is_key(&e.course))
        .map(|e| e.course.clone());
    let all: BTreeSet<String> = listed
        .chain(dated)
        .chain(saved.lessons.iter().map(|l| l.course.clone()))
        .filter(shown)
        .collect();
    saved.courses = all.into_iter().collect();

    saved.categories = json_setting(db, CATEGORIES)?;
    for c in &mut saved.categories {
        c.name = c.label(&saved.courses);
        let key = c.key();
        c.holds = saved.entries.iter().filter(|e| e.course == key && !e.gone).count();
        if !c.gone {
            saved
                .entries
                .iter_mut()
                .filter(|e| e.course == key)
                .for_each(|e| e.course.clone_from(&c.name));
        }
    }
    // What is left is in one that she deleted.
    saved.entries.retain(|e| !category::is_key(&e.course));
    Ok(saved)
}

/// The courses of a semester that she ticked.
fn ticked(db: &Connection, term: Term) -> Result<Vec<Course>, Failure> {
    let (list, choices): (Option<CourseList>, Choices) = (json_setting(db, COURSES)?, json_setting(db, CHOICES)?);
    let courses = list.map(|l| l.courses).unwrap_or_default();
    Ok(courses
        .into_iter()
        .filter(|c| c.term.is_none_or(|t| t == term) && c.picked(&choices))
        .collect())
}

fn json_setting<T: DeserializeOwned + Default>(db: &Connection, key: &str) -> Result<T, Failure> {
    let text = store::setting(db, key)?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

fn set_json(db: &Connection, key: &str, value: &impl Serialize) -> Result<(), Failure> {
    let text = serde_json::to_string(value).map_err(anyhow::Error::from)?;
    Ok(store::set_setting(db, key, &text)?)
}

fn unread(db: &Connection, term: Term) -> Result<Vec<String>, Failure> {
    let read: Vec<String> = json_setting(db, &of(term, READ))?;
    Ok(ticked(db, term)?
        .into_iter()
        .filter(|c| !read.contains(&c.id()))
        .map(|c| c.code)
        .collect())
}

/// Saves the course list, unless it lacks the outline site's courses and an
/// earlier one has them.
fn save_list(db: &Connection, list: &CourseList) -> Result<(), Failure> {
    let before: Option<CourseList> = json_setting(db, COURSES)?;
    if list.outline_problem.is_some() && before.is_some_and(|b| b.outline_problem.is_none()) {
        return Ok(());
    }
    set_json(db, COURSES, list)
}

/// Changes what she decided about one entry in the chosen semester.
fn change_one(db: &Connection, id: &str, mark: &str, action: &Action) -> Result<Done, Failure> {
    let term = semester(db)?.ok_or(Failure::NoSemester)?;
    store::atomically(db, || {
        let shelf = Shelf::read(db, term)?;
        let next = store::next_id(db, &term.code())?;
        let (record, now) = own::change(&shelf.items, &shelf.mine, &shelf.lines, term, next, id, mark, action)?;
        put(db, term, record, now.as_ref(), Some(id))
    })
}

fn add_one(db: &Connection, new: &New) -> Result<Done, Failure> {
    let term = semester(db)?.ok_or(Failure::NoSemester)?;
    store::atomically(db, || {
        let id = store::next_id(db, &term.code())?;
        let mut new = new.clone();
        let known = read_saved(db)?;
        if let Some(c) = known.categories.iter().find(|c| !c.gone && c.name == new.course) {
            // Tests are of classes.
            (new.course, new.test) = (c.key(), false);
        } else if !known.courses.contains(&new.course) {
            return Err(Failure::Changed);
        }
        put(db, term, id, Some(&own::add(&new, id, term)?), None)
    })
}

fn change_category(db: &Connection, action: &category::Change) -> Result<Saved, Failure> {
    store::atomically(db, || {
        let mut all: Vec<Category> = json_setting(db, CATEGORIES)?;
        category::change(&mut all, &read_saved(db)?.courses, action)?;
        set_json(db, CATEGORIES, &all)?;
        read_saved(db)
    })
}

fn put(db: &Connection, term: Term, record: i64, now: Option<&Mine>, id: Option<&str>) -> Result<Done, Failure> {
    let rev = store::set_mine(db, &term.code(), record, now)?;
    let saved = read_saved(db)?;
    let id = saved
        .entries
        .iter()
        .find(|e| e.is_record(record))
        .map(|e| e.id.as_str())
        .or(id);
    Ok(Done {
        id: id.map(Into::into),
        undo: Undo { id: record, rev },
        saved,
    })
}

fn undo_one(db: &Connection, what: Undo) -> Result<Saved, Failure> {
    let term = semester(db)?.ok_or(Failure::NoSemester)?;
    if !store::undo_mine(db, &term.code(), what.id, what.rev)? {
        return Err(Failure::Changed);
    }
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
    set_json(db, CHOICES, &all)?;
    if let Some(list) = json_setting::<Option<CourseList>>(db, COURSES)? {
        set_json(db, &of(term, HIDDEN), &courses::hidden(&list.courses, term, &all))?;
    }
    store::set_setting(db, SEMESTER, &term.code())?;
    Ok(())
}

#[tauri::command]
fn saved(app: AppHandle) -> Result<Saved, Failure> {
    read_saved(&database(&app)?)
}

/// Does one thing to one entry. `mark` is the entry's, as she saw it.
#[tauri::command]
fn change(app: AppHandle, id: String, mark: String, action: Action, practice: bool) -> Result<Done, Failure> {
    change_one(&desk(&folder(&app)?, practice)?, &id, &mark, &action)
}

#[tauri::command]
fn add(app: AppHandle, new: New, practice: bool) -> Result<Done, Failure> {
    add_one(&desk(&folder(&app)?, practice)?, &new)
}

#[tauri::command]
fn undo(app: AppHandle, what: Undo, practice: bool) -> Result<Saved, Failure> {
    undo_one(&desk(&folder(&app)?, practice)?, what)
}

/// Adds, renames or deletes one of her categories.
#[tauri::command]
fn category(app: AppHandle, action: category::Change, practice: bool) -> Result<Saved, Failure> {
    change_category(&desk(&folder(&app)?, practice)?, &action)
}

/// Remembers which section of a course she is in, by kind, such as "LEC".
#[tauri::command]
fn choose_section(app: AppHandle, course: String, kind: String, section: Option<String>) -> Result<Saved, Failure> {
    let db = database(&app)?;
    set_section(&db, &course, &kind, section)?;
    read_saved(&db)
}

fn set_section(db: &Connection, course: &str, kind: &str, section: Option<String>) -> Result<(), Failure> {
    let key = of(semester(db)?.ok_or(Failure::NoSemester)?, SECTIONS);
    let mut all: Sections = json_setting(db, &key)?;
    let kinds = all.entry(course.into()).or_default();
    match section {
        Some(section) => kinds.insert(kind.into(), section),
        None => kinds.remove(kind),
    };
    set_json(db, &key, &all)
}

/// Starts or ends the practice of the tutorial. It works on a copy.
#[tauri::command]
fn practise(app: AppHandle, start: bool) -> Result<Saved, Failure> {
    practise_in(&folder(&app)?, start)
}

fn practise_in(folder: &Path, start: bool) -> Result<Saved, Failure> {
    let file = folder.join(PRACTICE);
    if file.exists() {
        std::fs::remove_file(&file).map_err(anyhow::Error::from)?;
    }
    let db = desk(folder, false)?;
    if start {
        db.execute("VACUUM INTO ?1", [file.to_string_lossy()])?;
    } else {
        store::set_setting(&db, TOURED, "yes")?;
    }
    read_saved(&db)
}

/// Opens one of the sites in her browser, and nothing else.
#[tauri::command]
fn open_site(site: String) -> Result<(), Failure> {
    let address = site_address(&site).ok_or_else(|| Failure::Internal(format!("{site} is not a site of this app")))?;
    tauri_plugin_opener::open_url(address, None::<&str>).map_err(|e| Failure::Internal(e.to_string()))
}

fn site_address(site: &str) -> Option<&'static str> {
    match site {
        "LEARN" => Some("https://learn.uwaterloo.ca/d2l/home"),
        "Outline" => Some("https://outline.uwaterloo.ca/"),
        "Odyssey" => Some("https://odyssey.uwaterloo.ca/teaching/schedule"),
        "Crowdmark" => Some("https://app.crowdmark.com/student/courses"),
        _ => None,
    }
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
        Ok((
            Opened {
                learn,
                outline,
                crowdmark,
                odyssey,
            },
            user,
        ))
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

/// What the student can choose from, as last read. `None` if it never was.
#[tauri::command]
fn known_semesters(app: AppHandle) -> Result<Option<Semesters>, Failure> {
    let db = database(&app)?;
    let list: Option<CourseList> = json_setting(&db, COURSES)?;
    let choices = json_setting(&db, CHOICES)?;
    Ok(list.map(|l| courses::semesters(&l, &choices, Utc::now())))
}

/// Reads what the student can choose from. `replace` forgets another student's
/// data.
#[tauri::command]
async fn semesters(app: AppHandle, running: State<'_, Running>, replace: bool) -> Result<Semesters, Failure> {
    let _running = running.start()?;
    let (opened, _) = Opened::new(&app, replace).await?;
    let now = Utc::now();
    let list = check::list_courses(&opened.sites(), now).await?.list(now);
    let db = database(&app)?;
    save_list(&db, &list)?;
    Ok(courses::semesters(&list, &json_setting(&db, CHOICES)?, now))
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

/// Reads the chosen semester. With `missing`, only the courses that are not
/// saved yet, and with `only`, just that one.
#[tauri::command]
async fn check(
    app: AppHandle,
    running: State<'_, Running>,
    missing: bool,
    only: Option<String>,
) -> Result<Checked, Failure> {
    let _running = running.start()?;
    let (opened, user) = Opened::new(&app, false).await?;
    let (term, choices) = chosen(&app)?;
    let now: DateTime<Utc> = Utc::now();
    let skip = {
        let db = database(&app)?;
        match &only {
            Some(code) => ticked(&db, term)?
                .iter()
                .filter(|c| c.code != *code)
                .map(Course::id)
                .collect(),
            None if missing => json_setting(&db, &of(term, READ))?,
            None => vec![],
        }
    };
    let result = check::check(&opened.sites(), term, &choices, &skip, now, |progress| {
        let _ = app.emit_to("main", "progress", progress);
    })
    .await?;
    sign_in::close_all(&app)?;
    let db = database(&app)?;
    keep(&db, term, &user, result, skip.is_empty().then_some(now))
}

/// Saves a check, all of it or nothing, and says what it changed. `whole` is
/// when it was, if it read everything.
fn keep(
    db: &Connection,
    term: Term,
    user: &User,
    result: Check,
    whole: Option<DateTime<Utc>>,
) -> Result<Checked, Failure> {
    let code = term.code();
    store::atomically(db, || {
        // Someone else may have been chosen, or another semester, meanwhile.
        if store::setting(db, USER)?.is_some_and(|id| id != user.id) {
            return Err(Failure::Changed);
        }
        let before = Shelf::read(db, term)?;
        set_json(db, &of(term, HIDDEN), &result.hidden)?;
        save_list(db, &result.list)?;
        let mut read: Vec<String> = if whole.is_some() {
            vec![]
        } else {
            json_setting(db, &of(term, READ))?
        };
        let checked = |id: &String| {
            result
                .list
                .courses
                .iter()
                .any(|c| c.id() == *id && result.courses.iter().any(|r| r.course == c.code))
        };
        read.retain(|id| !checked(id));
        read.extend(result.read);
        set_json(db, &of(term, READ), &read)?;

        let fresh = merge::merge(result.deadlines, result.outlines);
        store::save(db, &code, &fresh)?;
        let with_outline = result.courses.iter().filter(|c| {
            matches!(c.outline, OutlineState::Read { .. }) && !c.problems.iter().any(|t| t.part == Part::Outline)
        });
        let with_outline: Vec<&str> = with_outline.map(|c| c.course.as_str()).collect();
        store::forget_gone(db, &code, &with_outline, &fresh)?;
        store::follow(db, &code, &before.items, &store::load(db, &code)?)?;
        save_lines(db, term, &result.courses)?;

        let mut meetings: BTreeMap<String, Vec<Meeting>> = json_setting(db, &of(term, MEETINGS))?;
        meetings.extend(result.meetings);
        set_json(db, &of(term, MEETINGS), &meetings)?;
        let mut reports: Vec<CourseReport> = if whole.is_some() {
            vec![]
        } else {
            json_setting(db, &of(term, REPORTS))?
        };
        reports.retain(|r| !result.courses.iter().any(|c| c.course == r.course));
        reports.extend(result.courses);
        reports.sort_by(|a, b| a.course.cmp(&b.course));
        set_json(db, &of(term, REPORTS), &reports)?;
        set_json(db, &of(term, PROBLEMS), &result.problems)?;
        if let Some(now) = whole {
            store::set_setting(db, &of(term, LAST_CHECKED), &now.to_rfc3339())?;
        }

        let saved = read_saved(db)?;
        let mut news = own::news(&before.entries(), &Shelf::read(db, term)?.entries());
        news.retain(|n| saved.entries.iter().any(|e| e.id == n.id));
        Ok(Checked {
            name: user.name.clone(),
            news,
            first: before.items.is_empty(),
            newer: result.newer,
            saved,
        })
    })
}

#[tauri::command]
fn include_crowdmark(app: AppHandle, include: bool) -> Result<(), Failure> {
    Ok(store::set_setting(
        &database(&app)?,
        CROWDMARK,
        if include { "yes" } else { "no" },
    )?)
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
            change,
            add,
            undo,
            category,
            choose_section,
            practise,
            open_site,
            sign_in,
            show_sign_in,
            cancel_sign_in,
            known_semesters,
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
mod bench;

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

    fn user(id: &str) -> User {
        User {
            id: id.into(),
            name: "Made".into(),
        }
    }

    /// A database with the winter chosen.
    fn winter() -> Connection {
        let db = db();
        claim(&db, &user("1"), false).unwrap();
        choose(&db, term("1271"), Choices::new()).unwrap();
        db
    }

    fn list(codes: &[&str], outline_problem: Option<session::Problem>) -> CourseList {
        CourseList {
            courses: courses::combine(
                vec![],
                codes
                    .iter()
                    .map(|c| outline_site::Listed {
                        codes: vec![c.to_string()],
                        title: "Made up".into(),
                        term: term("1271"),
                        path: None,
                    })
                    .collect(),
            ),
            outline_problem,
            crowdmark_problem: None,
            listed_at: Utc::now(),
        }
    }

    fn report(course: &str, outline: OutlineState, mentions: &[&str]) -> CourseReport {
        let mentions = mentions.iter().map(|m| m.to_string()).collect();
        CourseReport {
            course: course.into(),
            on_learn: courses::OnLearn::Open,
            found: 0,
            outline,
            mentions,
            problems: vec![],
        }
    }

    fn read_outline() -> OutlineState {
        OutlineState::Read { found: 0, undated: 0 }
    }

    /// A check of CS 136 that found this in LEARN.
    fn result(deadlines: Vec<types::Deadline>) -> Check {
        Check {
            deadlines,
            outlines: vec![],
            courses: vec![report("CS 136", read_outline(), &[])],
            hidden: vec![],
            read: vec!["1271 CS 136".into()],
            list: list(&["CS 136", "STAT 230"], None),
            meetings: BTreeMap::new(),
            problems: vec![],
            newer: None,
        }
    }

    fn check_all(db: &Connection, due: &str) -> Checked {
        let now = "2027-02-01T12:00:00Z".parse().unwrap();
        keep(
            db,
            term("1271"),
            &user("1"),
            result(vec![learn("1", "A3", due)]),
            Some(now),
        )
        .unwrap()
    }

    fn in_category(name: &str, title: &str) -> New {
        let when = own::When {
            day: "2027-02-05".parse().unwrap(),
            time: Some("17:00".into()),
            until: None,
        };
        New {
            course: name.into(),
            title: title.into(),
            when,
            test: true,
            room: Some("5".into()),
            seat: None,
        }
    }

    #[test]
    fn a_category_holds_things_that_no_check_touches() {
        let db = winter();
        check_all(&db, "2027-02-03T04:59:00Z");
        assert!(matches!(
            add_one(&db, &in_category("Gym", "Buy shoes")),
            Err(Failure::Changed)
        ));
        change_category(&db, &category::Change::Add("Gym".into())).unwrap();
        let added = add_one(&db, &in_category("Gym", "A3")).unwrap();
        let e = added
            .saved
            .entries
            .iter()
            .find(|e| e.id == *added.id.as_ref().unwrap())
            .unwrap()
            .clone();
        assert_eq!(
            (e.course.as_str(), e.test, &e.room, e.added),
            ("Gym", false, &None, true)
        );
        assert_eq!(added.saved.courses, ["CS 136", "STAT 230"]);
        // The class has an A3 on that very day now, which is not hers.
        let after = check_all(&db, "2027-02-05T22:00:00Z");
        assert_eq!(after.news.len(), 1);
        assert_eq!(after.saved.entries.iter().filter(|e| e.title == "A3").count(), 2);
        assert!(after.saved.entries.contains(&e));
        let done = change_one(&db, &e.id, &e.mark, &Action::Done(true)).unwrap();
        assert!(done.saved.entries.iter().any(|x| x.id == e.id && x.done));
    }

    #[test]
    fn a_renamed_or_deleted_category_keeps_what_is_in_it() {
        use category::Change;
        let db = winter();
        check_all(&db, "2027-02-03T04:59:00Z");
        change_category(&db, &Change::Add("Gym".into())).unwrap();
        add_one(&db, &in_category("Gym", "Buy shoes")).unwrap();
        let saved = change_category(
            &db,
            &Change::Rename {
                id: 1,
                name: "Sport".into(),
            },
        )
        .unwrap();
        assert!(saved
            .entries
            .iter()
            .any(|e| e.title == "Buy shoes" && e.course == "Sport"));
        let gone = change_category(&db, &Change::Delete(1)).unwrap();
        assert!(!gone.entries.iter().any(|e| e.title == "Buy shoes"));
        assert_eq!(
            (gone.categories[0].gone, gone.categories[0].holds, gone.courses.len()),
            (true, 1, 2)
        );
        // One of the same name starts empty.
        let again = change_category(&db, &Change::Add("Sport".into())).unwrap();
        assert_eq!((again.entries.len(), again.categories[1].holds), (1, 0));
        assert!(matches!(
            change_category(&db, &Change::PutBack(1)),
            Err(Failure::NameTaken)
        ));
        change_category(&db, &Change::Delete(2)).unwrap();
        assert_eq!(change_category(&db, &Change::PutBack(1)).unwrap().entries.len(), 2);
        // They are hers in every semester. What is in them is not.
        choose(&db, term("1275"), Choices::new()).unwrap();
        let spring = read_saved(&db).unwrap();
        assert_eq!(
            (
                spring.entries.len(),
                spring.categories[0].name.as_str(),
                spring.categories[0].holds
            ),
            (0, "Sport", 0)
        );
    }

    #[test]
    fn a_class_that_gets_the_name_of_a_category_stays_apart() {
        let db = winter();
        change_category(&db, &category::Change::Add("Cs 136".into())).unwrap();
        add_one(&db, &in_category("Cs 136", "Buy shoes")).unwrap();
        let saved = check_all(&db, "2027-02-03T04:59:00Z").saved;
        assert_eq!(saved.categories[0].name, "Cs 136 (yours)");
        assert_eq!(
            saved.entries.iter().map(|e| e.course.as_str()).collect::<BTreeSet<_>>(),
            ["CS 136", "Cs 136 (yours)"].into()
        );
        assert!(
            add_one(&db, &in_category("Cs 136 (yours)", "Socks"))
                .unwrap()
                .saved
                .categories[0]
                .holds
                == 2
        );
    }

    fn act(db: &Connection, action: Action) -> Result<Done, Failure> {
        let e = read_saved(db).unwrap().entries.remove(0);
        change_one(db, &e.id, &e.mark, &action)
    }

    fn day(db: &Connection) -> String {
        read_saved(db).unwrap().entries[0]
            .when
            .as_ref()
            .unwrap()
            .day
            .format("%b %-d")
            .to_string()
    }

    #[test]
    fn an_extension_lasts_through_checks_restarts_and_semesters() {
        let file = std::env::temp_dir().join(format!("autoplanner-app-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let open = || store::open(&file).unwrap();
        claim(&open(), &user("1"), false).unwrap();
        choose(&open(), term("1271"), Choices::new()).unwrap();
        assert!(check_all(&open(), FEB3_LATE).first);
        let done = act(&open(), Action::Extend("2027-02-08".parse().unwrap())).unwrap();
        assert_eq!(done.id.as_deref(), Some(done.saved.entries[0].id.as_str()));
        assert_eq!(day(&open()), "Feb 8");
        assert_eq!(check_all(&open(), FEB3_LATE).news, []);
        assert_eq!(day(&open()), "Feb 8");
        let news = check_all(&open(), FEB5_LATE).news;
        assert_eq!(news.iter().map(|n| n.kind).collect::<Vec<_>>(), [own::Kind::Clash]);
        assert_eq!(day(&open()), "Feb 8", "hers until she says otherwise");

        choose(&open(), term("1269"), Choices::new()).unwrap();
        assert_eq!(read_saved(&open()).unwrap().entries, []);
        choose(&open(), term("1271"), Choices::new()).unwrap();
        assert_eq!(day(&open()), "Feb 8");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn every_change_can_be_undone_once() {
        let db = winter();
        check_all(&db, FEB3_LATE);
        let done = act(&db, Action::Delete).unwrap();
        assert!(done.saved.entries[0].gone);
        // A check in between changes nothing about that.
        check_all(&db, FEB3_LATE);
        assert!(!undo_one(&db, done.undo).unwrap().entries[0].gone);
        assert!(matches!(undo_one(&db, done.undo), Err(Failure::Changed)));
        let first = act(&db, Action::Extend("2027-02-08".parse().unwrap())).unwrap();
        let second = act(&db, Action::Extend("2027-02-10".parse().unwrap())).unwrap();
        assert!(
            matches!(undo_one(&db, first.undo), Err(Failure::Changed)),
            "only the last one"
        );
        undo_one(&db, second.undo).unwrap();
        assert_eq!(day(&db), "Feb 8");

        let new: New =
            serde_json::from_str(r#"{"course":"CS 136","title":"Read","when":{"day":"2027-02-02"}}"#).unwrap();
        let added = add_one(&db, &new).unwrap();
        assert_eq!((added.saved.entries.len(), added.id), (2, Some("own/3".into())));
        assert_eq!(undo_one(&db, added.undo).unwrap().entries.len(), 1);
    }

    #[test]
    fn a_refused_change_saves_nothing() {
        let db = winter();
        assert!(matches!(
            change_one(&db, "x", "", &Action::Delete),
            Err(Failure::Changed)
        ));
        check_all(&db, FEB3_LATE);
        let before = read_saved(&db).unwrap();
        assert!(matches!(
            act(&db, Action::Extend("2027-05-08".parse().unwrap())),
            Err(Failure::BadDate)
        ));
        assert!(matches!(act(&db, Action::Keep), Err(Failure::Changed)));
        let e = &before.entries[0];
        assert!(matches!(
            change_one(&db, &e.id, "old", &Action::Ask("2027-02-08".parse().unwrap())),
            Err(Failure::Changed)
        ));
        assert_eq!(read_saved(&db).unwrap(), before);
        let nameless: New =
            serde_json::from_str(r#"{"course":"CS 136","title":" ","when":{"day":"2027-02-02"}}"#).unwrap();
        assert!(matches!(add_one(&db, &nameless), Err(Failure::NoName)));
        let db = self::db();
        assert!(matches!(
            change_one(&db, "x", "", &Action::Delete),
            Err(Failure::NoSemester)
        ));
    }

    #[test]
    fn practice_never_touches_what_is_saved() {
        let folder = std::env::temp_dir().join(format!("autoplanner practice {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let real = desk(&folder, false).unwrap();
        claim(&real, &user("1"), false).unwrap();
        choose(&real, term("1271"), Choices::new()).unwrap();
        check_all(&real, FEB3_LATE);
        assert!(
            matches!(desk(&folder, true), Err(Failure::Changed)),
            "it has not started"
        );
        assert!(!practise_in(&folder, true).unwrap().toured);
        let copy = desk(&folder, true).unwrap();
        act(&copy, Action::Delete).unwrap();
        assert!(read_saved(&copy).unwrap().entries[0].gone);
        assert!(!read_saved(&real).unwrap().entries[0].gone);
        drop(copy);
        // A tutorial that was cut off leaves its copy, and starts again.
        assert!(!practise_in(&folder, true).unwrap().entries[0].gone);
        assert!(!read_saved(&desk(&folder, true).unwrap()).unwrap().entries[0].gone);
        let after = practise_in(&folder, false).unwrap();
        assert!(after.toured && !after.entries[0].gone && !folder.join(PRACTICE).exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_the_four_sites_can_be_opened() {
        assert!(["LEARN", "Outline", "Odyssey", "Crowdmark"]
            .iter()
            .all(|s| site_address(s).is_some()));
        assert_eq!(site_address("https://evil.example"), None);
    }

    #[test]
    fn actions_are_read_as_the_window_sends_them() {
        let read = |text: &str| serde_json::from_str::<Action>(text).unwrap();
        let when = own::When {
            day: "2027-02-02".parse().unwrap(),
            time: Some("17:00".into()),
            until: None,
        };
        assert_eq!(
            read(r#"{"date":{"when":{"day":"2027-02-02","time":"17:00","until":null}}}"#),
            Action::Date {
                when: when.clone(),
                title: None,
                settle: false
            }
        );
        assert_eq!(
            read(r#"{"use":{"day":"2027-02-02","time":"17:00"}}"#),
            Action::Use(when)
        );
        assert_eq!(
            read(r#"{"write":{"what":"room","value":""}}"#),
            Action::Write {
                what: own::Fact::Room,
                value: "".into()
            }
        );
        assert_eq!(read(r#""end_extension""#), Action::EndExtension);
        assert_eq!(
            read(r#"{"extend":"2027-02-08"}"#),
            Action::Extend("2027-02-08".parse().unwrap())
        );
        assert_eq!(read(r#"{"later":true}"#), Action::Later(true));
        assert_eq!(read(r#"{"keep_written":"seat"}"#), Action::KeepWritten(own::Fact::Seat));
        assert_eq!(read(r#""put_back""#), Action::PutBack);
        assert_eq!(read(r#"{"done":true}"#), Action::Done(true));
    }

    #[test]
    fn another_students_deadlines_are_not_mixed_in() {
        let db = winter();
        store::set_setting(&db, CROWDMARK, "no").unwrap();
        check_all(&db, FEB3_LATE);
        act(&db, Action::Extend("2027-02-08".parse().unwrap())).unwrap();
        claim(&db, &user("1"), false).unwrap();
        assert!(matches!(
            claim(&db, &user("2"), false),
            Err(Failure::DifferentStudent(_))
        ));
        assert_eq!(day(&db), "Feb 8", "nothing is lost by asking");
        claim(&db, &user("2"), true).unwrap();
        choose(&db, term("1271"), Choices::new()).unwrap();
        let empty = read_saved(&db).unwrap();
        assert_eq!(
            (
                empty.entries.len(),
                empty.last_checked,
                empty.crowdmark,
                empty.reports.len()
            ),
            (0, None, Some(false), 0)
        );
        assert_eq!(store::mine(&db, "1271").unwrap(), []);
        // A check that began as the first student is not saved.
        let late = keep(
            &db,
            term("1271"),
            &user("1"),
            result(vec![learn("1", "A3", FEB3_LATE)]),
            None,
        );
        assert!(matches!(late, Err(Failure::Changed)));
        assert_eq!(read_saved(&db).unwrap().entries, []);
    }

    #[test]
    fn a_check_of_one_course_leaves_the_others_alone() {
        let db = winter();
        let stat = |due| types::Deadline {
            course: "STAT 230".into(),
            ..learn("2", "Quiz", due)
        };
        let both = Check {
            courses: vec![
                report("CS 136", read_outline(), &["Lab 1 is due Feb 3."]),
                report("STAT 230", OutlineState::Unknown, &[]),
            ],
            meetings: BTreeMap::from([("CS 136".into(), vec![])]),
            ..result(vec![learn("1", "A3", FEB3_LATE), stat(FEB3_LATE)])
        };
        keep(&db, term("1271"), &user("1"), both, Some(Utc::now())).unwrap();
        let saved = read_saved(&db).unwrap();
        assert_eq!(
            (saved.entries.len(), saved.unread.clone(), saved.reports.len()),
            (3, vec!["STAT 230".to_owned()], 2)
        );
        let one = Check {
            courses: vec![report("STAT 230", OutlineState::NoDates, &[])],
            read: vec!["1271 STAT 230".into()],
            ..result(vec![stat(FEB5_LATE)])
        };
        let checked = keep(&db, term("1271"), &user("1"), one, None).unwrap();
        assert_eq!(checked.news.len(), 1);
        assert_eq!((checked.saved.entries.len(), checked.saved.unread.len()), (3, 0));
        assert_eq!(
            checked.saved.last_checked, saved.last_checked,
            "not everything was checked"
        );
        assert_eq!(checked.saved.reports[1].outline, OutlineState::NoDates);
    }

    #[test]
    fn unclear_lines_last_until_the_outline_is_read_again() {
        let db = winter();
        let read = |lines: &[&str]| Check {
            courses: vec![report("CS 136", read_outline(), lines)],
            ..result(vec![])
        };
        let failed = || Check {
            courses: vec![report("CS 136", OutlineState::Unknown, &[])],
            ..result(vec![])
        };
        let titles = |c: Check| {
            let saved = keep(&db, term("1271"), &user("1"), c, None).unwrap().saved;
            saved.entries.into_iter().map(|e| e.title).collect::<Vec<_>>()
        };
        assert_eq!(titles(read(&["Lab 1 is due Feb 3."])), ["Lab 1"]);
        assert_eq!(titles(failed()), ["Lab 1"]);
        assert_eq!(titles(read(&[])), Vec::<String>::new());
    }

    #[test]
    fn classes_need_a_section_if_there_are_several() {
        let db = winter();
        let meeting = |section: &str| Meeting {
            section: section.into(),
            kind: "LEC".into(),
            days: vec![1],
            dates: vec![("2027-01-06".parse().unwrap(), "2027-04-06".parse().unwrap())],
            from: "09:30".into(),
            until: "10:20".into(),
            room: None,
        };
        let meetings = BTreeMap::from([("CS 136".to_owned(), vec![meeting("001"), meeting("002")])]);
        let saved = keep(
            &db,
            term("1271"),
            &user("1"),
            Check {
                meetings,
                ..result(vec![])
            },
            None,
        )
        .unwrap()
        .saved;
        assert_eq!((saved.lessons.len(), saved.sections.len()), (0, 1));
        set_section(&db, "CS 136", "LEC", Some("002".into())).unwrap();
        // A check that couldn't read the outline keeps the classes.
        let saved = keep(&db, term("1271"), &user("1"), result(vec![]), None).unwrap().saved;
        assert_eq!(saved.lessons[0].meeting.section, "002");
        set_section(&db, "CS 136", "LEC", None).unwrap();
        assert_eq!(read_saved(&db).unwrap().lessons.len(), 0);
    }

    #[test]
    fn hidden_courses_are_kept_but_not_shown() {
        let db = winter();
        check_all(&db, FEB3_LATE);
        store::set_setting(&db, &of(term("1271"), HIDDEN), r#"["CS 136"]"#).unwrap();
        let saved = read_saved(&db).unwrap();
        assert_eq!(
            (saved.entries.len(), saved.courses, saved.reports.len()),
            (0, vec!["STAT 230".to_owned()], 0)
        );
        assert_eq!(store::load(&db, "1271").unwrap().len(), 1);
    }

    #[test]
    fn choosing_other_courses_needs_only_what_is_missing() {
        let db = db();
        let winter = term("1271");
        save_list(&db, &list(&["CS 136", "STAT 230"], None)).unwrap();
        // A worse list doesn't replace it.
        save_list(&db, &list(&["CS 136"], Some(session::Problem::Down))).unwrap();
        store::save(&db, "1271", &merge::merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
        set_json(&db, &of(winter, READ), &["1271 CS 136"]).unwrap();

        let tick = |cs, stat| {
            choose(
                &db,
                winter,
                Choices::from([("1271 CS 136".into(), cs), ("1271 STAT 230".into(), stat)]),
            )
            .unwrap();
            let saved = read_saved(&db).unwrap();
            (saved.entries.len(), saved.unread)
        };
        assert_eq!(tick(true, true), (1, vec!["STAT 230".to_owned()]));
        assert_eq!(tick(true, false), (1, vec![]));
        assert_eq!(tick(false, false), (0, vec![]), "hidden at once");
        assert_eq!(tick(true, false), (1, vec![]), "and back without reading it again");
    }
}
