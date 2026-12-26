//! What she keeps besides her classes, such as "Work" or "Errands". Her
//! entries hold a category by its number, so that a new name, or a class of
//! the same name, never mixes anything up.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub id: u32,
    pub name: String,
    /// One of the colours that classes have too.
    pub colour: usize,
    #[serde(default)]
    pub gone: bool,
    /// How much is in it this semester. Counted when it is shown.
    #[serde(default)]
    pub holds: usize,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Add(String),
    Rename {
        id: u32,
        name: String,
    },
    /// What is in it goes with it, and comes back with it.
    Delete(u32),
    PutBack(u32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refused {
    NoName,
    NameTaken,
    Changed,
}

pub const COLOURS: usize = 8;
const LONGEST: usize = 24;
const PREFIX: &str = "category/";

impl Category {
    /// What her entries have in place of a course.
    pub fn key(&self) -> String {
        format!("{PREFIX}{}", self.id)
    }

    /// The name to show. A class may have got the same one later.
    pub fn label(&self, courses: &[String]) -> String {
        if courses.iter().any(|c| same(c, &self.name)) {
            format!("{} (yours)", self.name)
        } else {
            self.name.clone()
        }
    }
}

pub fn is_key(course: &str) -> bool {
    course.starts_with(PREFIX)
}

/// "PLAN103" is "PLAN 103".
fn same(a: &str, b: &str) -> bool {
    let plain = |t: &str| t.split_whitespace().collect::<String>().to_lowercase();
    plain(a) == plain(b)
}

/// Makes one change. `courses` are the classes, in the order of their colours.
pub fn change(all: &mut Vec<Category>, courses: &[String], change: &Change) -> Result<(), Refused> {
    let free = |all: &[Category], name: &str, id: u32| {
        let taken =
            courses.iter().any(|c| same(c, name)) || all.iter().any(|c| !c.gone && c.id != id && same(&c.name, name));
        if taken {
            Err(Refused::NameTaken)
        } else {
            Ok(())
        }
    };
    let find = |all: &[Category], id: u32, gone: bool| {
        all.iter()
            .position(|c| c.id == id && c.gone == gone)
            .ok_or(Refused::Changed)
    };
    match change {
        Change::Add(name) => {
            let name = written(name)?;
            free(all, &name, 0)?;
            let colours = (0..courses.len()).chain(all.iter().filter(|c| !c.gone).map(|c| c.colour));
            let mut used = [0; COLOURS];
            colours.for_each(|c| used[c % COLOURS] += 1);
            let colour = (0..COLOURS).min_by_key(|c| used[*c]).unwrap_or(0);
            let id = all.iter().map(|c| c.id).max().unwrap_or(0) + 1;
            all.push(Category {
                id,
                name,
                colour,
                gone: false,
                holds: 0,
            });
        }
        Change::Rename { id, name } => {
            let (at, name) = (find(all, *id, false)?, written(name)?);
            free(all, &name, *id)?;
            all[at].name = name;
        }
        Change::Delete(id) => {
            let at = find(all, *id, false)?;
            all[at].gone = true;
        }
        Change::PutBack(id) => {
            let at = find(all, *id, true)?;
            free(all, &all[at].name, *id)?;
            all[at].gone = false;
        }
    }
    Ok(())
}

fn written(name: &str) -> Result<String, Refused> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = name.chars().take(LONGEST).collect();
    if name.is_empty() {
        Err(Refused::NoName)
    } else {
        Ok(name.trim_end().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(names: &[&str]) -> Vec<Category> {
        let mut all = vec![];
        for n in names {
            change(&mut all, &[], &Change::Add(n.to_string())).unwrap();
        }
        all
    }

    #[test]
    fn a_name_is_tidied_and_used_once() {
        let courses = ["PLAN 103".to_owned()];
        let mut all = with(&["  Part-time   job "]);
        assert_eq!(all[0].name, "Part-time job");
        let mut add = |name: &str| change(&mut all, &courses, &Change::Add(name.into()));
        assert_eq!(add("part-time JOB"), Err(Refused::NameTaken));
        assert_eq!(add("plan103"), Err(Refused::NameTaken));
        assert_eq!(add(" \t"), Err(Refused::NoName));
        assert_eq!(add(&"é".repeat(60)), Ok(()));
        assert_eq!(all[1].name.chars().count(), LONGEST);
        let own = Change::Rename {
            id: 1,
            name: "part-time job".into(),
        };
        assert_eq!(change(&mut all, &courses, &own), Ok(()));
        let others = Change::Rename {
            id: 1,
            name: "é".repeat(LONGEST),
        };
        assert_eq!(change(&mut all, &courses, &others), Err(Refused::NameTaken));
    }

    #[test]
    fn each_gets_the_colour_that_is_used_least() {
        let courses: Vec<String> = (0..5).map(|n| format!("PLAN 10{n}")).collect();
        let mut all = vec![];
        for n in 0..12 {
            change(&mut all, &courses, &Change::Add(format!("C{n}"))).unwrap();
        }
        assert_eq!(
            all.iter().map(|c| c.colour).collect::<Vec<_>>(),
            [5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7, 0]
        );
    }

    #[test]
    fn a_deleted_one_comes_back_unless_its_name_is_used_again() {
        let mut all = with(&["Gym", "Work"]);
        let mut act = |c: Change| change(&mut all, &[], &c);
        assert_eq!(act(Change::PutBack(1)), Err(Refused::Changed));
        act(Change::Delete(1)).unwrap();
        assert_eq!(act(Change::Delete(1)), Err(Refused::Changed));
        assert_eq!(
            act(Change::Rename {
                id: 1,
                name: "Pool".into()
            }),
            Err(Refused::Changed)
        );
        // A new one is another one, even with the same name.
        act(Change::Add("Gym".into())).unwrap();
        assert_eq!(act(Change::PutBack(1)), Err(Refused::NameTaken));
        act(Change::Rename {
            id: 3,
            name: "Pool".into(),
        })
        .unwrap();
        act(Change::PutBack(1)).unwrap();
        assert_eq!(
            all.iter().map(|c| (c.id, c.name.as_str(), c.gone)).collect::<Vec<_>>(),
            [(1, "Gym", false), (2, "Work", false), (3, "Pool", false)]
        );
    }
}
