//! The student's courses: those on the outline site, completed with what LEARN
//! and Crowdmark have, and sorted by semester.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::crowdmark::Enrolled;
use crate::learn::{Course as Unit, When};
use crate::outline_site::Listed;
use crate::session::Problem;
use crate::term::Term;
use crate::types::course_codes;

/// What the student has ticked or unticked, by course ID.
pub type Choices = HashMap<String, bool>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Course {
    /// "CS 136", or the full name if there is no code in it.
    pub code: String,
    pub name: String,
    /// `None` if LEARN names no semester for it.
    pub term: Option<Term>,
    /// Every code it is known by. Cross-listed courses have several.
    pub codes: Vec<String>,
    /// Whether Crowdmark has it.
    pub crowdmark: bool,
    /// Its LEARN sites. Usually one.
    pub units: Vec<Unit>,
    pub outlines: Vec<Listed>,
}

/// Whether LEARN has anything to read for a course.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum OnLearn {
    Open,
    OpensLater(Option<DateTime<Utc>>),
    Closed,
    Missing,
}

impl Course {
    pub fn id(&self) -> String {
        match self.term {
            Some(term) => format!("{} {}", term.code(), self.code),
            // Several of these can share a code.
            None => self.name.clone(),
        }
    }

    /// Whether to check it. Unless the student says otherwise, that is every
    /// course. A page without a semester or a course code, such as a club, is
    /// not one.
    pub fn picked(&self, choices: &Choices) -> bool {
        choices.get(&self.id()).copied().unwrap_or_else(|| {
            self.term.is_some()
                || (!course_codes(&self.name).is_empty() && self.units.iter().any(|u| u.when == When::Current))
        })
    }

    pub fn on_learn(&self) -> OnLearn {
        if self.open_units().next().is_some() {
            return OnLearn::Open;
        }
        let later = self.units.iter().find_map(|u| match u.when {
            When::OpensLater(at) => Some(OnLearn::OpensLater(at)),
            _ => None,
        });
        later.unwrap_or(if self.units.is_empty() {
            OnLearn::Missing
        } else {
            OnLearn::Closed
        })
    }

    pub fn open_units(&self) -> impl Iterator<Item = &Unit> {
        self.units
            .iter()
            .filter(|u| matches!(u.when, When::Current | When::Older))
    }
}

pub fn combine(units: Vec<Unit>, outlines: Vec<Listed>) -> Vec<Course> {
    let mut all: Vec<Course> = vec![];
    for unit in units {
        let same = all.iter_mut().find(|c| {
            c.term == unit.term
                && if unit.term.is_some() {
                    c.code == unit.code
                } else {
                    c.name == unit.name
                }
        });
        match same {
            Some(course) => course.units.push(unit),
            None => all.push(Course {
                codes: with_code(&unit.code, course_codes(&unit.name)),
                crowdmark: false,
                code: unit.code.clone(),
                name: unit.name.clone(),
                term: unit.term,
                units: vec![unit],
                outlines: vec![],
            }),
        }
    }
    for listed in outlines {
        let same = all
            .iter_mut()
            .find(|c| c.term == Some(listed.term) && c.codes.iter().any(|code| listed.codes.contains(code)));
        match same {
            Some(course) => {
                course.codes = with_codes(&course.codes, &listed.codes);
                course.outlines.push(listed);
            }
            None => all.push(Course {
                codes: listed.codes.clone(),
                crowdmark: false,
                code: listed.codes[0].clone(),
                name: listed.title.clone(),
                term: Some(listed.term),
                units: vec![],
                outlines: vec![listed],
            }),
        }
    }
    all
}

fn with_code(code: &String, others: Vec<String>) -> Vec<String> {
    with_codes(std::slice::from_ref(code), &others)
}

fn with_codes(codes: &[String], others: &[String]) -> Vec<String> {
    let new = others.iter().filter(|c| !codes.contains(c));
    codes.iter().chain(new).cloned().collect()
}

/// Adds what only Crowdmark has.
pub fn add_crowdmark(all: &mut Vec<Course>, enrolled: Vec<Enrolled>) {
    for e in enrolled {
        let same = all
            .iter_mut()
            .find(|c| e.term.is_some() && c.term == e.term && c.codes.iter().any(|code| e.codes.contains(code)));
        match same {
            Some(course) => {
                course.codes = with_codes(&course.codes, &e.codes);
                course.crowdmark = true;
            }
            None => all.push(Course {
                code: e.codes[0].clone(),
                name: e.name,
                crowdmark: true,
                term: e.term,
                codes: e.codes,
                units: vec![],
                outlines: vec![],
            }),
        }
    }
}

/// Codes of the courses that the student unticked in a semester.
pub fn hidden(courses: &[Course], term: Term, choices: &Choices) -> Vec<String> {
    let here = || courses.iter().filter(|c| c.term.is_none_or(|t| t == term));
    let shown = |code: &str| here().any(|c| c.code == code && c.picked(choices));
    let unticked = here().filter(|c| choices.get(&c.id()) == Some(&false));
    unticked.filter(|c| !shown(&c.code)).map(|c| c.code.clone()).collect()
}

/// Every course of every semester, as last read. Saved, so that choosing among
/// them needs no sign-in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseList {
    pub courses: Vec<Course>,
    /// Why the outline site could not be read.
    pub outline_problem: Option<Problem>,
    pub crowdmark_problem: Option<Problem>,
    pub listed_at: DateTime<Utc>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Choice {
    pub id: String,
    pub code: String,
    pub name: String,
    pub checked: bool,
    pub on_learn: OnLearn,
    /// The site that has it, if the outline site lists other courses of this
    /// semester but not this one.
    pub added_from: Option<&'static str>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Semester {
    pub term: Term,
    pub courses: Vec<Choice>,
}

/// What the student can choose from.
#[derive(Debug, PartialEq, Serialize)]
pub struct Semesters {
    /// Newest first. Never empty.
    pub semesters: Vec<Semester>,
    pub suggested: Term,
    /// Courses and sites that belong to no semester, such as co-op.
    pub other: Vec<Choice>,
    /// Why the outline site could not be read.
    pub outline_problem: Option<Problem>,
    pub crowdmark_problem: Option<Problem>,
    pub listed_at: DateTime<Utc>,
}

pub fn semesters(list: &CourseList, choices: &Choices, now: DateTime<Utc>) -> Semesters {
    let courses = &list.courses;
    let outlined = |term: Option<Term>| courses.iter().any(|c| c.term == term && !c.outlines.is_empty());
    let choice = |c: &Course| Choice {
        id: c.id(),
        code: c.code.clone(),
        // The outline site has real titles. LEARN repeats the code.
        name: c.outlines.first().map_or(&c.name, |l| &l.title).clone(),
        checked: c.picked(choices),
        on_learn: c.on_learn(),
        added_from: (c.outlines.is_empty() && outlined(c.term)).then_some(if c.units.is_empty() {
            "Crowdmark"
        } else {
            "LEARN"
        }),
    };
    let suggested = suggested(courses, now);
    let mut terms: Vec<Term> = courses.iter().filter_map(|c| c.term).chain([suggested]).collect();
    terms.sort();
    terms.dedup();
    let of = |term: Option<Term>| {
        let mut found: Vec<_> = courses.iter().filter(|c| c.term == term).map(choice).collect();
        found.sort_by(|a, b| a.code.cmp(&b.code));
        found
    };
    Semesters {
        semesters: terms
            .into_iter()
            .rev()
            .map(|term| Semester {
                term,
                courses: of(Some(term)),
            })
            .collect(),
        suggested,
        other: of(None),
        outline_problem: list.outline_problem,
        crowdmark_problem: list.crowdmark_problem,
        listed_at: list.listed_at,
    }
}

/// The semester at the top of the outline site: the one the student is in or
/// about to start. Without its list, the newest one in Crowdmark that is not
/// over, then the newest one anywhere.
pub fn suggested(courses: &[Course], now: DateTime<Utc>) -> Term {
    let on_outline_site = courses.iter().filter(|c| !c.outlines.is_empty()).filter_map(|c| c.term);
    let in_crowdmark = courses.iter().filter(|c| c.crowdmark).filter_map(|c| c.term);
    let current = in_crowdmark.max().filter(|t| *t >= Term::at(now));
    let anywhere = courses.iter().filter_map(|c| c.term);
    on_outline_site
        .max()
        .or(current)
        .or_else(|| anywhere.max())
        .unwrap_or_else(|| Term::at(now))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn term(code: &str) -> Term {
        Term::from_code(code).unwrap()
    }

    fn unit(id: u64, name: &str, when: When) -> Unit {
        Unit {
            org_unit_id: id,
            code: course_codes(name).into_iter().next().unwrap_or(name.into()),
            name: name.into(),
            term: Term::find(name),
            when,
        }
    }

    fn listed(codes: &[&str], at: &str) -> Listed {
        Listed {
            codes: codes.iter().map(|c| c.to_string()).collect(),
            title: "Made Up".into(),
            term: term(at),
            path: Some("/viewer/view/a".into()),
        }
    }

    fn now() -> DateTime<Utc> {
        "2026-12-24T12:00:00Z".parse().unwrap()
    }

    fn list(courses: Vec<Course>) -> CourseList {
        CourseList {
            courses,
            outline_problem: None,
            crowdmark_problem: None,
            listed_at: now(),
        }
    }

    fn sample() -> Vec<Course> {
        combine(
            vec![
                unit(1, "CS 136 - Fall 2026", When::Current),
                unit(2, "SE 212 - Winter 2027", When::OpensLater(None)),
                unit(3, "Co-op Community", When::Current),
                unit(4, "Old Club", When::Older),
            ],
            vec![listed(&["CS 212", "SE 212"], "1271"), listed(&["STAT 230"], "1271")],
        )
    }

    #[test]
    fn both_sites_are_joined_by_course_and_semester() {
        let all = sample();
        let shown: Vec<_> = all
            .iter()
            .map(|c| (c.code.as_str(), c.units.len(), c.outlines.len()))
            .collect();
        assert_eq!(
            shown,
            [
                ("CS 136", 1, 0),
                // Cross-listed: goes by the code LEARN uses.
                ("SE 212", 1, 1),
                ("Co-op Community", 1, 0),
                ("Old Club", 1, 0),
                ("STAT 230", 0, 1)
            ]
        );
        let retake = combine(
            vec![
                unit(1, "CS 136 - Fall 2026", When::Older),
                unit(2, "CS 136 - Winter 2027", When::Current),
            ],
            vec![listed(&["CS 136"], "1271")],
        );
        assert_eq!(
            (retake.len(), retake[0].outlines.len(), retake[1].outlines.len()),
            (2, 0, 1)
        );
    }

    #[test]
    fn what_learn_has_is_told_apart() {
        let states = |whens: Vec<When>| {
            let units = whens.into_iter().map(|w| unit(1, "CS 136 - Fall 2026", w)).collect();
            combine(units, vec![listed(&["CS 136"], "1269")])[0].on_learn()
        };
        assert_eq!(states(vec![]), OnLearn::Missing);
        assert_eq!(states(vec![When::Closed]), OnLearn::Closed);
        assert_eq!(
            states(vec![When::Closed, When::OpensLater(None)]),
            OnLearn::OpensLater(None)
        );
        assert_eq!(states(vec![When::OpensLater(None), When::Older]), OnLearn::Open);
    }

    #[test]
    fn the_newest_semester_is_suggested_and_its_courses_ticked() {
        let s = semesters(&list(sample()), &Choices::new(), now());
        assert_eq!(s.suggested, term("1271"));
        let names: Vec<_> = s.semesters.iter().map(|s| s.term.name()).collect();
        assert_eq!(names, ["Winter 2027", "Fall 2026"]);
        let winter: Vec<_> = s.semesters[0]
            .courses
            .iter()
            .map(|c| (c.code.as_str(), c.checked))
            .collect();
        assert_eq!(winter, [("SE 212", true), ("STAT 230", true)]);
        let other: Vec<_> = s.other.iter().map(|c| (c.code.as_str(), c.checked)).collect();
        assert_eq!(other, [("Co-op Community", false), ("Old Club", false)]);
        // A course whose name has no semester.
        assert!(combine(vec![unit(5, "CS 136", When::Current)], vec![])[0].picked(&Choices::new()));
    }

    #[test]
    fn choices_are_remembered_for_one_semester_only() {
        let all = combine(
            vec![
                unit(1, "CS 136 - Fall 2026", When::Current),
                unit(2, "CS 136 - Winter 2027", When::Current),
            ],
            vec![],
        );
        let choices = Choices::from([(all[0].id(), false)]);
        assert_eq!((all[0].picked(&choices), all[1].picked(&choices)), (false, true));
    }

    fn enrolled(name: &str) -> Enrolled {
        Enrolled {
            codes: course_codes(name),
            name: name.into(),
            term: Term::find(name),
        }
    }

    #[test]
    fn the_sites_complete_each_other() {
        let mut all = sample();
        add_crowdmark(
            &mut all,
            vec![enrolled("CS 212 - Winter 2027"), enrolled("MATH 138 (Winter 2027)")],
        );
        all.extend(combine(vec![unit(9, "ENGL 119 - Winter 2027", When::Current)], vec![]));
        let s = semesters(&list(all), &Choices::new(), now());
        let shown: Vec<_> = s.semesters[0]
            .courses
            .iter()
            .map(|c| (c.code.as_str(), c.checked, c.added_from))
            .collect();
        // CS 212 is joined to SE 212 through the outline that has both.
        assert_eq!(
            shown,
            [
                ("ENGL 119", true, Some("LEARN")),
                ("MATH 138", true, Some("Crowdmark")),
                ("SE 212", true, None),
                ("STAT 230", true, None)
            ]
        );
        let fall = &s.semesters[1].courses[0];
        assert_eq!(
            (fall.checked, fall.added_from),
            (true, None),
            "the outline site has nothing for this semester"
        );
    }

    #[test]
    fn unticked_courses_are_hidden() {
        let choices = Choices::from([("1271 STAT 230".into(), false), ("1269 CS 136".into(), false)]);
        assert_eq!(hidden(&sample(), term("1271"), &choices), ["STAT 230"]);
        // The same course can also be a page without a semester.
        let all = combine(
            vec![
                unit(1, "CS 136 - Winter 2027", When::Current),
                unit(2, "CS 136", When::Current),
            ],
            vec![],
        );
        let choices = Choices::from([("CS 136".into(), false)]);
        assert!(hidden(&all, term("1271"), &choices).is_empty());
    }

    #[test]
    fn the_outline_site_picks_the_semester() {
        let mut all = sample();
        add_crowdmark(
            &mut all,
            vec![enrolled("CS 246 (Fall 2026)"), enrolled("CS 350 (Spring 2027)")],
        );
        assert_eq!(suggested(&all, now()), term("1271"));
        let mut all = combine(vec![unit(1, "CS 136 - Winter 2027", When::OpensLater(None))], vec![]);
        add_crowdmark(&mut all, vec![enrolled("CS 135 (Fall 2025)")]);
        assert_eq!(
            suggested(&all, now()),
            term("1271"),
            "without it, the newest one anywhere"
        );
        // LEARN lists courses long before they start.
        add_crowdmark(&mut all, vec![enrolled("CS 246 (Fall 2026)")]);
        assert_eq!(suggested(&all, now()), term("1269"));
    }

    #[test]
    fn there_is_always_a_semester_to_choose() {
        let s = semesters(&list(vec![]), &Choices::new(), now());
        assert_eq!((s.semesters.len(), s.suggested.name().as_str()), (1, "Fall 2026"));
        // The outline site decides when both have an opinion.
        let all = combine(
            vec![unit(1, "CS 136 - Spring 2027", When::OpensLater(None))],
            vec![listed(&["CS 135"], "1271")],
        );
        assert_eq!(suggested(&all, now()), term("1271"));
    }
}
