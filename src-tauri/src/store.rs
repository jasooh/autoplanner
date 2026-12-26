//! Saved deadlines, in SQLite.

use std::path::Path;

use rusqlite::{params, types::Type, Connection, Error, OptionalExtension, Transaction, TransactionBehavior};
use serde::{de::DeserializeOwned, Serialize};

use crate::merge::{self, reconcile, Merged, Update};
use crate::own::{self, Mine};
use crate::types::{Deadline, Source};

type Result<T, E = Error> = std::result::Result<T, E>;

pub fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS deadlines (
            id         INTEGER PRIMARY KEY,
            term       TEXT NOT NULL DEFAULT '', -- such as 1271
            source     TEXT NOT NULL,
            source_id  TEXT NOT NULL,
            course     TEXT NOT NULL,
            title      TEXT NOT NULL,
            due_at     TEXT,             -- UTC, NULL = date needed
            all_day    INTEGER NOT NULL,
            closes_at  TEXT,             -- UTC
            weight     TEXT,
            date_text  TEXT,             -- the outline's words about the date
            sources    TEXT NOT NULL,    -- JSON
            other_date TEXT,             -- JSON, set when sources disagree
            sitting    TEXT,             -- JSON, for tests written in person
            dates      TEXT              -- JSON, what each source says
        );
        CREATE TABLE IF NOT EXISTS mine (
            term   TEXT NOT NULL,
            id     INTEGER NOT NULL, -- never used twice, so rows stay when their data goes
            rev    INTEGER NOT NULL, -- goes up with every change
            data   TEXT,             -- JSON, NULL = nothing is left of it
            before TEXT,             -- JSON, how it was before the last change
            PRIMARY KEY (term, id)
        );
        CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )?;
    // Added after the first version.
    for (column, kind) in [
        ("date_text", "TEXT"),
        ("term", "TEXT NOT NULL DEFAULT ''"),
        ("sitting", "TEXT"),
        ("dates", "TEXT"),
    ] {
        let there = db
            .prepare("SELECT 1 FROM pragma_table_info('deadlines') WHERE name = ?1")?
            .exists([column])?;
        if !there {
            db.execute(&format!("ALTER TABLE deadlines ADD COLUMN {column} {kind}"), [])?;
        }
    }
    atomically(&db, || upgrade(&db))?;
    Ok(db)
}

/// Her dates were a setting before they had a table.
fn upgrade(db: &Connection) -> Result<()> {
    let old: Vec<(String, String)> = db
        .prepare("SELECT key, value FROM settings WHERE key LIKE 'own %'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_>>()?;
    for (key, text) in old {
        let term = &key["own ".len()..];
        // Kept as it is if it can't be read, out of the way.
        let mut kept = format!("unreadable {key}");
        if let Ok(own) = serde_json::from_str::<own::Before>(&text) {
            for r in own.records(&load(db, term)?, next_id(db, term)?) {
                set_mine(db, term, r.id, Some(&r))?;
            }
            kept = format!("old {key}");
        }
        db.execute("UPDATE OR REPLACE settings SET key = ?2 WHERE key = ?1", [&key, &kept])?;
    }
    Ok(())
}

/// Does all of it or nothing. Inside another one it is a part of that.
pub fn atomically<T, E: From<Error>>(db: &Connection, work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    if !db.is_autocommit() {
        return work();
    }
    let tx = Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
    let done = work()?;
    tx.commit()?;
    Ok(done)
}

/// Everything she decided in one semester. A row that can't be read is an
/// error: it can't be collected again, and must not be lost or passed over.
pub fn mine(db: &Connection, term: &str) -> Result<Vec<Mine>> {
    db.prepare("SELECT data FROM mine WHERE term = ?1 AND data IS NOT NULL ORDER BY id")?
        .query_map([term], |r| from_json(&r.get::<_, String>(0)?))?
        .collect()
}

pub fn next_id(db: &Connection, term: &str) -> Result<i64> {
    db.query_row(
        "SELECT COALESCE(MAX(id), 0) + 1 FROM mine WHERE term = ?1",
        [term],
        |r| r.get(0),
    )
}

/// Saves one change, and remembers how it was. Gives the number that undoes it.
pub fn set_mine(db: &Connection, term: &str, id: i64, data: Option<&Mine>) -> Result<i64> {
    db.query_row(
        "INSERT INTO mine (term, id, rev, data) VALUES (?1, ?2, 1, ?3)
         ON CONFLICT DO UPDATE SET rev = rev + 1, before = data, data = excluded.data
         RETURNING rev",
        params![term, id, data.map(json).transpose()?],
        |r| r.get(0),
    )
}

/// Takes back one change, if nothing has been changed there since.
pub fn undo_mine(db: &Connection, term: &str, id: i64, rev: i64) -> Result<bool> {
    let undone = db.execute(
        "UPDATE mine SET rev = rev + 1, data = before, before = data WHERE term = ?1 AND id = ?2 AND rev = ?3",
        params![term, id, rev],
    )?;
    Ok(undone == 1)
}

/// Lets her records follow their items after a check. What undoing brings
/// back has to follow too.
pub fn follow(db: &Connection, term: &str, before: &[Merged], after: &[Merged]) -> Result<()> {
    for column in ["data", "before"] {
        let rows: Vec<(i64, Mine)> = db
            .prepare(&format!(
                "SELECT id, {column} FROM mine WHERE term = ?1 AND {column} IS NOT NULL ORDER BY id"
            ))?
            .query_map([term], |r| Ok((r.get(0)?, from_json(&r.get::<_, String>(1)?)?)))?
            .collect::<Result<_>>()?;
        let (ids, was): (Vec<i64>, Vec<Mine>) = rows.into_iter().unzip();
        let mut now = was.clone();
        own::follow(before, after, &mut now);
        for ((id, was), now) in ids.iter().zip(&was).zip(&now).filter(|((_, was), now)| was != now) {
            debug_assert_eq!(was.id, now.id);
            db.execute(
                &format!("UPDATE mine SET {column} = ?3 WHERE term = ?1 AND id = ?2"),
                params![term, id, json(now)?],
            )?;
        }
    }
    Ok(())
}

/// Adds or updates the given items of one semester. Never removes a deadline that is missing
/// from `approved`, so a failed course keeps what it had.
pub fn save(db: &Connection, term: &str, approved: &[Merged]) -> Result<()> {
    atomically(db, || save_items(db, term, approved))
}

fn save_items(tx: &Connection, term: &str, approved: &[Merged]) -> Result<()> {
    let (ids, saved): (Vec<i64>, Vec<Merged>) = rows(tx, term)?.into_iter().unzip();
    for Update { before, after: m } in reconcile(&saved, approved) {
        // Reuse the first row's ID. Any others were the same deadline all along.
        let id = before.first().map(|&i| ids[i]);
        for &i in &before {
            tx.execute("DELETE FROM deadlines WHERE id = ?1", [ids[i]])?;
        }
        let d = &m.deadline;
        tx.execute(
            "INSERT INTO deadlines
                (id, source, source_id, course, title, due_at, all_day, closes_at, weight, date_text, sources, other_date, term, sitting, dates)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                id,
                json(&d.source)?,
                d.source_id,
                d.course,
                d.title,
                d.due_at,
                d.all_day,
                d.closes_at,
                d.weight,
                d.date_text,
                json(&m.sources)?,
                m.other_date.as_ref().map(json).transpose()?,
                term,
                d.sitting.as_ref().map(json).transpose()?,
                json(&m.dates)?,
            ],
        )?;
    }
    Ok(())
}

/// Removes what only an outline had and no longer has. Call it only for
/// courses whose outline was just read.
pub fn forget_gone(db: &Connection, term: &str, read: &[&str], fresh: &[Merged]) -> Result<()> {
    for (id, m) in rows(db, term)? {
        let only_outline = m.sources.iter().all(|(s, _)| *s == Source::Outline);
        let still_there = fresh
            .iter()
            .any(|f| f.deadline.course == m.deadline.course && f.sources.iter().any(|s| m.sources.contains(s)));
        if only_outline && !still_there && read.contains(&m.deadline.course.as_str()) {
            db.execute("DELETE FROM deadlines WHERE id = ?1", [id])?;
        }
    }
    Ok(())
}

/// Soonest first, with undated items at the end.
pub fn load(db: &Connection, term: &str) -> Result<Vec<Merged>> {
    Ok(rows(db, term)?.into_iter().map(|(_, m)| m).collect())
}

pub fn setting(db: &Connection, key: &str) -> Result<Option<String>> {
    db.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
        .optional()
}

pub fn set_setting(db: &Connection, key: &str, value: &str) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        [key, value],
    )?;
    Ok(())
}

/// Forgets everything, for when a different student signs in.
pub fn clear(db: &Connection) -> Result<()> {
    db.execute_batch("BEGIN; DELETE FROM deadlines; DELETE FROM mine; DELETE FROM settings; COMMIT;")
}

fn rows(db: &Connection, term: &str) -> Result<Vec<(i64, Merged)>> {
    db.prepare("SELECT * FROM deadlines WHERE term = ?1 ORDER BY due_at IS NULL, due_at, id")?
        .query_map([term], |r| {
            let other: Option<String> = r.get("other_date")?;
            let sitting: Option<String> = r.get("sitting")?;
            let dates: Option<String> = r.get("dates")?;
            Ok((
                r.get("id")?,
                merge::saved(
                    Deadline {
                        source: from_json(&r.get::<_, String>("source")?)?,
                        source_id: r.get("source_id")?,
                        course: r.get("course")?,
                        title: r.get("title")?,
                        due_at: r.get("due_at")?,
                        all_day: r.get("all_day")?,
                        closes_at: r.get("closes_at")?,
                        weight: r.get("weight")?,
                        date_text: r.get("date_text")?,
                        sitting: sitting.as_deref().map(from_json).transpose()?,
                    },
                    from_json(&r.get::<_, String>("sources")?)?,
                    other.as_deref().map(from_json).transpose()?,
                    dates.as_deref().map(from_json).transpose()?,
                ),
            ))
        })?
        .collect()
}

fn json<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|e| Error::ToSqlConversionFailure(e.into()))
}

fn from_json<T: DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| Error::FromSqlConversionFailure(0, Type::Text, e.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::{merge, testing::*};

    const T: &str = "1271";

    fn db() -> Connection {
        open(Path::new(":memory:")).unwrap()
    }

    fn math(d: Deadline) -> Deadline {
        Deadline {
            course: "MATH 138".into(),
            ..d
        }
    }

    #[test]
    fn everything_survives_a_round_trip() {
        let db = db();
        let closing = Deadline {
            closes_at: at(FEB5_LATE),
            ..learn("1", "A3", FEB3_LATE)
        };
        let items = merge(
            vec![closing],
            vec![outline("o1", "A3", Some(FEB5_DAY)), outline("o2", "Essay", None)],
        );
        save(&db, T, &items).unwrap();
        assert_eq!(load(&db, T).unwrap(), items);
    }

    #[test]
    fn saved_items_survive_reopening_the_file() {
        let path = std::env::temp_dir().join(format!("autoplanner-{}.db", std::process::id()));
        let items = merge(vec![learn("1", "A3", FEB3_LATE)], vec![]);
        save(&open(&path).unwrap(), T, &items).unwrap();
        let loaded = load(&open(&path).unwrap(), T).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(loaded, items);
    }

    #[test]
    fn failed_course_keeps_saved_items() {
        let db = db();
        let cs = || learn("1", "A3", FEB3_LATE);
        save(&db, T, &merge(vec![cs(), math(learn("2", "WA1", FEB5_LATE))], vec![])).unwrap();

        // MATH 138 failed, so this check only has CS 136.
        let fresh = merge(vec![cs()], vec![]);
        assert_eq!(diff(&load(&db, T).unwrap(), &fresh), []);
        save(&db, T, &fresh).unwrap();
        save(&db, T, &[]).unwrap();

        let titles: Vec<_> = load(&db, T).unwrap().into_iter().map(|m| m.deadline.title).collect();
        assert_eq!(titles, ["A3", "WA1"]);
    }

    #[test]
    fn failed_outline_keeps_the_saved_weight() {
        let db = db();
        let l = || vec![learn("1", "A3", FEB3_LATE)];
        save(&db, T, &merge(l(), vec![outline("o1", "A3", None)])).unwrap();
        save(&db, T, &merge(l(), vec![])).unwrap();
        let saved = load(&db, T).unwrap();
        assert_eq!(saved[0].deadline.weight.as_deref(), Some("20%"));
        assert_eq!(saved[0].deadline.date_text.as_deref(), Some("Week 6"));
        assert_eq!(saved[0].sources.len(), 2);
    }

    #[test]
    fn moved_deadline_updates_the_same_row() {
        let db = db();
        save(&db, T, &merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
        let fresh = merge(vec![learn("1", "A3", FEB5_LATE)], vec![]);
        save(&db, T, &fresh).unwrap();
        assert_eq!(load(&db, T).unwrap(), fresh);
    }

    #[test]
    fn separate_rows_that_now_match_become_one() {
        let db = db();
        save(
            &db,
            T,
            &merge(vec![learn("1", "A3", FEB3_LATE)], vec![outline("o1", "Asst 3", None)]),
        )
        .unwrap();
        let fresh = merge(vec![learn("1", "A3", FEB3_LATE)], vec![outline("o1", "A3", None)]);
        save(&db, T, &fresh).unwrap();
        assert_eq!(load(&db, T).unwrap(), fresh);
    }

    #[test]
    fn what_an_outline_no_longer_has_is_removed() {
        let db = db();
        let both = |titles: &[&str]| {
            let items = titles.iter().map(|t| outline(t, t, None)).collect();
            merge(vec![learn("1", "A3", FEB3_LATE)], items)
        };
        save(&db, T, &both(&["A3", "Essay", "Quizzes"])).unwrap();
        save(&db, "1269", &both(&["Essay"])).unwrap();
        let fresh = both(&["Quizzes"]);
        let titles = |term| {
            let all = load(&db, term).unwrap();
            all.into_iter().map(|m| m.deadline.title).collect::<Vec<_>>()
        };
        forget_gone(&db, T, &["STAT 230"], &fresh).unwrap();
        assert_eq!(titles(T).len(), 3, "its outline was not read");
        forget_gone(&db, T, &["CS 136"], &fresh).unwrap();
        assert_eq!(titles(T), ["A3", "Quizzes"], "LEARN's own items stay");
        assert_eq!(titles("1269").len(), 2, "other semesters stay");
    }

    #[test]
    fn each_semester_is_kept_apart() {
        let db = db();
        let item = |due| merge(vec![learn("1", "A3", due)], vec![]);
        save(&db, "1269", &item(FEB3_LATE)).unwrap();
        // A retake, with the same titles.
        save(&db, T, &item(FEB5_LATE)).unwrap();
        assert_eq!(load(&db, "1269").unwrap(), item(FEB3_LATE));
        assert_eq!(load(&db, T).unwrap(), item(FEB5_LATE));
    }

    #[test]
    fn settings_are_replaced_and_cleared_with_the_rest() {
        let db = db();
        save(&db, T, &merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
        assert_eq!(setting(&db, "user").unwrap(), None);
        set_setting(&db, "user", "1").unwrap();
        set_setting(&db, "user", "2").unwrap();
        assert_eq!(setting(&db, "user").unwrap().as_deref(), Some("2"));
        clear(&db).unwrap();
        assert_eq!(load(&db, T).unwrap(), []);
        assert_eq!(setting(&db, "user").unwrap(), None);
    }

    fn hers(id: i64, title: &str) -> Mine {
        let when = own::When {
            day: "2027-02-05".parse().unwrap(),
            time: None,
            until: None,
        };
        let new = own::New {
            course: "CS 136".into(),
            title: title.into(),
            when,
            test: false,
            room: None,
            seat: None,
        };
        own::add(&new, id, crate::term::Term::from_code(T).unwrap()).unwrap()
    }

    #[test]
    fn a_change_can_be_undone_until_there_is_another() {
        let db = db();
        let names = || {
            mine(&db, T)
                .unwrap()
                .into_iter()
                .map(|r| r.facts.title)
                .collect::<Vec<_>>()
        };
        let first = set_mine(&db, T, 1, Some(&hers(1, "One"))).unwrap();
        let second = set_mine(&db, T, 1, Some(&hers(1, "Two"))).unwrap();
        assert!(!undo_mine(&db, T, 1, first).unwrap(), "something has changed since");
        assert!(!undo_mine(&db, "1269", 1, second).unwrap());
        assert_eq!(names(), ["Two"]);
        assert!(undo_mine(&db, T, 1, second).unwrap());
        assert_eq!(names(), ["One"]);
        assert!(!undo_mine(&db, T, 1, second).unwrap(), "only once");
        let removed = set_mine(&db, T, 1, None).unwrap();
        assert_eq!(
            (names(), next_id(&db, T).unwrap()),
            (vec![], 2),
            "its ID is not used again"
        );
        assert!(undo_mine(&db, T, 1, removed).unwrap());
        assert_eq!((names(), next_id(&db, "1269").unwrap()), (vec!["One".into()], 1));
    }

    #[test]
    fn half_a_change_is_never_saved() {
        let db = db();
        let failed: Result<()> = atomically(&db, || {
            save(&db, T, &merge(vec![learn("1", "A3", FEB3_LATE)], vec![]))?;
            set_mine(&db, T, 1, Some(&hers(1, "One")))?;
            Err(Error::InvalidQuery)
        });
        assert!(failed.is_err());
        assert_eq!((load(&db, T).unwrap().len(), mine(&db, T).unwrap().len()), (0, 0));
        assert!(db.is_autocommit());
    }

    #[test]
    fn a_damaged_change_is_an_error_and_stays() {
        let db = db();
        set_mine(&db, T, 1, Some(&hers(1, "One"))).unwrap();
        db.execute("UPDATE mine SET data = '{'", []).unwrap();
        assert!(mine(&db, T).is_err());
        assert_eq!(
            db.query_row("SELECT data FROM mine", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "{"
        );
    }

    #[test]
    fn dates_from_the_earlier_version_are_kept() {
        let db = db();
        save(
            &db,
            T,
            &merge(vec![], vec![outline("o1", "Essay", None), outline("o2", "Quiz", None)]),
        )
        .unwrap();
        set_setting(&db, "own 1271", r#"{"dates":[
            {"id":1,"course":"CS 136","about":{"Item":["Outline","o1"]},"title":"Essay","due_at":"2027-02-05T05:00:00Z","all_day":true},
            {"id":2,"course":"CS 136","about":{"Line":"Lab 1 is due Feb 3"},"title":"Lab 1","due_at":"2027-02-04T04:59:00Z","all_day":false}
        ],"hidden":[
            {"course":"CS 136","about":{"Item":["Outline","o2"]},"title":"Quiz"},
            {"course":"CS 136","about":{"Line":"Tests are fun"},"title":"Tests are fun"}]}"#).unwrap();
        set_setting(&db, "own 1269", "broken").unwrap();
        upgrade(&db).unwrap();
        upgrade(&db).unwrap();
        let term = crate::term::Term::from_code(T).unwrap();
        let lines = own::Lines::from([(
            "CS 136".into(),
            vec!["Lab 1 is due Feb 3".into(), "Tests are fun".into()],
        )]);
        let all = own::view(&load(&db, T).unwrap(), &mine(&db, T).unwrap(), &lines, term);
        let shown: Vec<_> = all
            .iter()
            .map(|e| {
                (
                    e.title.as_str(),
                    e.when.is_some(),
                    e.gone,
                    e.need.as_ref().is_some_and(|n| n.later),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("Essay", true, false, false),
                ("Quiz", false, false, true),
                ("Lab 1", true, false, false),
                ("Tests", false, true, false)
            ]
        );
        assert_eq!(setting(&db, "unreadable own 1269").unwrap().as_deref(), Some("broken"));
        assert_eq!(setting(&db, "own 1271").unwrap(), None);
    }

    #[test]
    fn a_file_from_an_earlier_version_still_opens() {
        let file = std::env::temp_dir().join(format!("autoplanner-old-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let old = open(&file).unwrap();
        save(&old, "", &merge(vec![], vec![outline("o1", "Essay", None)])).unwrap();
        old.execute_batch(
            "ALTER TABLE deadlines DROP COLUMN date_text; ALTER TABLE deadlines DROP COLUMN term; ALTER TABLE deadlines DROP COLUMN dates; DROP TABLE mine;",
        )
        .unwrap();
        let db = open(&file).unwrap();
        assert_eq!(load(&db, "").unwrap().len(), 1, "shown until a semester is chosen");
        save(&db, T, &merge(vec![], vec![outline("o1", "Essay", None)])).unwrap();
        assert_eq!(load(&db, T).unwrap()[0].deadline.date_text.as_deref(), Some("Week 6"));
        std::fs::remove_file(&file).unwrap();
    }
}
