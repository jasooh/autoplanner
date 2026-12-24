//! Saved deadlines, in SQLite.

use std::path::Path;

use rusqlite::{params, types::Type, Connection, Error, Result};
use serde::{de::DeserializeOwned, Serialize};

use crate::merge::{reconcile, Merged, Update};
use crate::types::Deadline;

pub fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS deadlines (
            id         INTEGER PRIMARY KEY,
            source     TEXT NOT NULL,
            source_id  TEXT NOT NULL,
            course     TEXT NOT NULL,
            title      TEXT NOT NULL,
            due_at     TEXT,             -- UTC, NULL = date needed
            all_day    INTEGER NOT NULL,
            weight     TEXT,
            sources    TEXT NOT NULL,    -- JSON
            other_date TEXT              -- JSON, set when sources disagree
        );",
    )?;
    Ok(db)
}

/// Adds or updates the given items. Never removes a deadline that is missing
/// from `approved`, so a failed course keeps what it had.
pub fn save(db: &Connection, approved: &[Merged]) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    let (ids, saved): (Vec<i64>, Vec<Merged>) = rows(&tx)?.into_iter().unzip();
    for Update { before, after: m } in reconcile(&saved, approved) {
        // Reuse the first row's ID. Any others were the same deadline all along.
        let id = before.first().map(|&i| ids[i]);
        for &i in &before {
            tx.execute("DELETE FROM deadlines WHERE id = ?1", [ids[i]])?;
        }
        let d = &m.deadline;
        tx.execute(
            "INSERT INTO deadlines
                (id, source, source_id, course, title, due_at, all_day, weight, sources, other_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                json(&d.source)?,
                d.source_id,
                d.course,
                d.title,
                d.due_at,
                d.all_day,
                d.weight,
                json(&m.sources)?,
                m.other_date.as_ref().map(json).transpose()?,
            ],
        )?;
    }
    tx.commit()
}

/// Soonest first, with undated items at the end.
pub fn load(db: &Connection) -> Result<Vec<Merged>> {
    Ok(rows(db)?.into_iter().map(|(_, m)| m).collect())
}

fn rows(db: &Connection) -> Result<Vec<(i64, Merged)>> {
    db.prepare("SELECT * FROM deadlines ORDER BY due_at IS NULL, due_at, id")?
        .query_map([], |r| {
            let other: Option<String> = r.get("other_date")?;
            Ok((
                r.get("id")?,
                Merged {
                    deadline: Deadline {
                        source: from_json(&r.get::<_, String>("source")?)?,
                        source_id: r.get("source_id")?,
                        course: r.get("course")?,
                        title: r.get("title")?,
                        due_at: r.get("due_at")?,
                        all_day: r.get("all_day")?,
                        weight: r.get("weight")?,
                    },
                    sources: from_json(&r.get::<_, String>("sources")?)?,
                    other_date: other.as_deref().map(from_json).transpose()?,
                },
            ))
        })?
        .collect()
}

fn json<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|e| Error::ToSqlConversionFailure(e.into()))
}

fn from_json<T: DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text)
        .map_err(|e| Error::FromSqlConversionFailure(0, Type::Text, e.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::{diff, merge, testing::*};

    fn db() -> Connection {
        open(Path::new(":memory:")).unwrap()
    }

    fn math(d: Deadline) -> Deadline {
        Deadline { course: "MATH 138".into(), ..d }
    }

    #[test]
    fn everything_survives_a_round_trip() {
        let db = db();
        let items = merge(
            vec![learn("1", "A3", FEB3_LATE)],
            vec![outline("o1", "A3", Some(FEB5_DAY)), outline("o2", "Essay", None)],
        );
        save(&db, &items).unwrap();
        assert_eq!(load(&db).unwrap(), items);
    }

    #[test]
    fn saved_items_survive_reopening_the_file() {
        let path = std::env::temp_dir().join(format!("autoplanner-{}.db", std::process::id()));
        let items = merge(vec![learn("1", "A3", FEB3_LATE)], vec![]);
        save(&open(&path).unwrap(), &items).unwrap();
        let loaded = load(&open(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(loaded, items);
    }

    #[test]
    fn failed_course_keeps_saved_items() {
        let db = db();
        let cs = || learn("1", "A3", FEB3_LATE);
        save(&db, &merge(vec![cs(), math(learn("2", "WA1", FEB5_LATE))], vec![])).unwrap();

        // MATH 138 failed, so this check only has CS 136.
        let fresh = merge(vec![cs()], vec![]);
        assert_eq!(diff(&load(&db).unwrap(), &fresh), []);
        save(&db, &fresh).unwrap();
        save(&db, &[]).unwrap();

        let titles: Vec<_> =
            load(&db).unwrap().into_iter().map(|m| m.deadline.title).collect();
        assert_eq!(titles, ["A3", "WA1"]);
    }

    #[test]
    fn failed_outline_keeps_the_saved_weight() {
        let db = db();
        let l = || vec![learn("1", "A3", FEB3_LATE)];
        save(&db, &merge(l(), vec![outline("o1", "A3", None)])).unwrap();
        save(&db, &merge(l(), vec![])).unwrap();
        let saved = load(&db).unwrap();
        assert_eq!(saved[0].deadline.weight.as_deref(), Some("20%"));
        assert_eq!(saved[0].sources.len(), 2);
    }

    #[test]
    fn moved_deadline_updates_the_same_row() {
        let db = db();
        save(&db, &merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
        let fresh = merge(vec![learn("1", "A3", FEB5_LATE)], vec![]);
        save(&db, &fresh).unwrap();
        assert_eq!(load(&db).unwrap(), fresh);
    }

    #[test]
    fn separate_rows_that_now_match_become_one() {
        let db = db();
        save(&db, &merge(vec![learn("1", "A3", FEB3_LATE)], vec![outline("o1", "Asst 3", None)]))
            .unwrap();
        let fresh = merge(vec![learn("1", "A3", FEB3_LATE)], vec![outline("o1", "A3", None)]);
        save(&db, &fresh).unwrap();
        assert_eq!(load(&db).unwrap(), fresh);
    }
}
