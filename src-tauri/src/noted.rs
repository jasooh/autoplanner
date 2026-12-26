//! Finds what is asked about although it is on the calendar already, under
//! another name or in other words. It is not asked about then, but it stays in
//! the window with what it was taken for, so that a mistake can be seen.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;

use crate::merge::normal_title;
use crate::odyssey::alike;
use crate::own::{Entry, When};
use crate::suggest;
use crate::term::Term;

/// Marks what is on the calendar already. `term` is the one of the entries.
pub fn mark(all: &mut [Entry], term: Term) {
    let found: Vec<Vec<String>> = all.iter().map(|e| of(e, all, term)).collect();
    for (e, ids) in all.iter_mut().zip(found) {
        if let Some(need) = &mut e.need {
            need.noted = ids;
        }
    }
}

/// The IDs of the dated entries that this one is. Empty if there is any doubt.
fn of(e: &Entry, all: &[Entry], term: Term) -> Vec<String> {
    let Some(need) = e.need.as_ref().filter(|_| !e.gone) else {
        return vec![];
    };
    let dated: Vec<&Entry> = all
        .iter()
        .filter(|d| d.course == e.course && !d.gone && d.when.is_some())
        .collect();
    let found = if need.line {
        line(need.says.as_deref().unwrap_or_default(), &dated, term)
    } else {
        let undated: Vec<&str> = all
            .iter()
            .filter(|x| x.course == e.course && !x.gone)
            .filter_map(|x| x.need.as_ref().filter(|n| !n.line).map(|_| x.title.as_str()))
            .collect();
        item(&e.title, &undated, &dated)
    };
    found.into_iter().map(|d| d.id.clone()).collect()
}

fn re(text: &str) -> Regex {
    Regex::new(&format!("(?i){text}")).expect("a pattern that is tested")
}
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| re(r"\([^()]*\)|\[[^\[\]]*\]"));
static LISTED: LazyLock<Regex> = LazyLock::new(|| re(r"[,;&+]|\band\b"));
/// Says how work is marked or done, not which work it is.
static FILLER: [&str; 9] = [
    "weekly",
    "biweekly",
    "individual",
    "team",
    "group",
    "graded",
    "the",
    "all",
    "of",
];
/// A step of something, which has a date of its own.
static STEP: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\b(?:proposals?|drafts?|abstracts?|outlines?|plans?|pre|prep|preparation|quiz(?:zes)?|surveys?|parts?|bonus|optional|practice|solutions?|check|milestones?|peer|reviews?|reflections?|presentations?|reports?|videos?|slides?|contracts?|topics?|sign|phase|stage|step|demo|interview|resubmission|revisions?|late|corrections?)\b",
    )
});

fn singular(word: &str) -> String {
    match word {
        "quizzes" => "quiz".into(),
        "examination" | "examinations" => "exam".into(),
        w if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") => w[..w.len() - 1].into(),
        w => w.into(),
    }
}
fn words(title: &str) -> Vec<String> {
    normal_title(&BRACKETS.replace_all(title, " "))
        .split(' ')
        .filter(|w| !FILLER.contains(w))
        .map(singular)
        .collect()
}
fn is_number(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit())
}
fn has_all(title: &str, wanted: &[String]) -> bool {
    let here = words(title);
    wanted.iter().all(|w| here.contains(w))
}

/// Something of an outline that has no date there.
fn item<'a>(title: &str, undated: &[&str], dated: &[&'a Entry]) -> Vec<&'a Entry> {
    let name = words(title);
    // Of two with the same name, nothing says which one has the date.
    if name.iter().all(|w| w.is_empty()) || undated.iter().filter(|t| words(t) == name).count() > 1 {
        return vec![];
    }
    let same: Vec<_> = dated.iter().filter(|d| is_named(&d.title, &name)).copied().collect();
    if !same.is_empty() {
        return same;
    }
    let parts: Vec<_> = group(title)
        .into_iter()
        .map(|p| {
            dated
                .iter()
                .filter(|d| words(&d.title).iter().any(|w| is_number(w)) && has_all(&d.title, &p))
                .copied()
                .collect::<Vec<_>>()
        })
        .collect();
    if !parts.is_empty() && parts.iter().all(|p| p.len() > 1) {
        return parts.concat();
    }
    test(title, undated, dated).into_iter().collect()
}

/// Whether something dated goes by this name: "Lab 2: Sensors" is "Lab 2", and
/// "Project 1 report, slides, and video" is "Project 1 video". But
/// "Project 1: Proposal" is not "Project 1".
fn is_named(dated: &str, name: &[String]) -> bool {
    static AFTER: LazyLock<Regex> = LazyLock::new(|| re(r":\s| [-–—] "));
    if words(dated) == name {
        return !BRACKETS.find_iter(dated).any(|b| STEP.is_match(b.as_str()));
    }
    let numbered = name.iter().any(|w| is_number(w));
    if let Some(mark) = AFTER.find(dated).filter(|_| numbered) {
        if words(&dated[..mark.start()]) == name && !STEP.is_match(&dated[mark.start()..]) {
            return true;
        }
    }
    let list: Vec<_> = LISTED
        .split(dated)
        .map(words)
        .filter(|p| p.iter().any(|w| !w.is_empty()))
        .collect();
    let [first, rest @ ..] = &list[..] else { return false };
    let Some(k) = first.iter().rposition(|w| is_number(w)).filter(|_| !rest.is_empty()) else {
        return false;
    };
    // "Lab 1 and quiz 2" are two things of their own.
    first == name
        || rest
            .iter()
            .filter(|p| !p.iter().any(|w| is_number(w)))
            .any(|p| [&first[..=k], p].concat() == name)
}

/// A row for all work of a kind, such as "Assignments and quizzes": the words
/// that each kind is known by. Empty if it is about one thing.
fn group(title: &str) -> Vec<Vec<String>> {
    let plain = BRACKETS.replace_all(title, " ").to_lowercase();
    let parts: Vec<&str> = LISTED.split(&plain).map(str::trim).filter(|p| !p.is_empty()).collect();
    let many = |part: &&str| {
        let last = part
            .split(|c: char| !c.is_alphanumeric())
            .rfind(|w| !w.is_empty())
            .unwrap_or_default();
        singular(last) != last && last != "examination" && !part.contains(|c: char| c.is_ascii_digit())
    };
    if parts.iter().all(many) {
        parts.iter().map(|p| words(p)).collect()
    } else {
        vec![]
    }
}

/// The only midterm of a class goes by many names, and so does its final.
fn test<'a>(title: &str, undated: &[&str], dated: &[&'a Entry]) -> Option<&'a Entry> {
    static PLAIN: [&str; 9] = [
        "midterm", "mid", "term", "exam", "test", "final", "in", "class", "schedule",
    ];
    let plain = |t: &str| words(t).iter().all(|w| PLAIN.contains(&w.as_str())) && alike(t, "exam");
    let is_final = |t: &str| words(t).contains(&"final".to_owned());
    if !plain(title)
        || undated
            .iter()
            .filter(|t| alike(t, "exam") && is_final(t) == is_final(title))
            .count()
            != 1
    {
        return None;
    }
    let mut tests = dated.iter().filter(|d| d.test && is_final(&d.title) == is_final(title));
    tests
        .next()
        .filter(|d| plain(&d.title) && tests.next().is_none())
        .copied()
}

/// A sentence of an outline. Everything it names has to be on the calendar, on
/// each of its days.
fn line<'a>(text: &str, dated: &[&'a Entry], term: Term) -> Vec<&'a Entry> {
    static PERIOD: LazyLock<Regex> = LazyLock::new(|| re(r"\bexam(?:ination)?s? period\b|\bregistrar"));
    static LATE: LazyLock<Regex> = LazyLock::new(|| re(r"\blate\b"));
    static OUT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:released?|posted|available|assigned|opens?)\b"));

    let names = suggest::names(text);
    let mut found: BTreeSet<usize> = BTreeSet::new();
    let about = |d: &Entry, name: &str| has_all(&d.title, &words(name)) || alike(&d.title, name);
    let days = suggest::dates(text, term);
    if PERIOD.is_match(text)
        && !names.is_empty()
        && names
            .iter()
            .all(|n| alike(n, "final") && words(n).contains(&"final".into()))
    {
        let first = days.iter().flatten().map(|s| s.day).min();
        let last = days.iter().flatten().map(|s| s.day).max();
        let within = |d: &NaiveDate| first.is_none_or(|f| f <= *d) && last.is_none_or(|l| *d <= l);
        let test = |d: &&&Entry| {
            alike(&d.title, "final")
                && words(&d.title).contains(&"final".into())
                && d.when.as_ref().is_some_and(|w| within(&w.day))
        };
        return dated.iter().filter(test).copied().collect();
    }

    let (mut covered, mut open) = (vec![], vec![]);
    for group in &days {
        let on = |d: &Entry| {
            group.iter().any(|s| {
                known(d)
                    .iter()
                    .any(|w| w.day == s.day && (s.time.is_none() || s.time == w.time))
            })
        };
        let here: Vec<usize> = (0..dated.len())
            .filter(|&i| on(dated[i]) && names.iter().any(|n| about(dated[i], n)))
            .collect();
        if here.is_empty() {
            open.push(group)
        } else {
            covered.push(group)
        }
        found.extend(here);
    }
    let end = |g: &&Vec<suggest::Suggestion>| g.iter().map(|s| s.day).min();
    let (first, last) = (
        covered.iter().map(end).min().flatten(),
        covered.iter().map(end).max().flatten(),
    );
    // The day it comes out, or the last day it is taken late, is no other one.
    let beside = |g: &&Vec<suggest::Suggestion>| {
        (LATE.is_match(text) && end(g) > last) || (OUT.is_match(text) && end(g) < first)
    };
    let all_days = !covered.is_empty() && open.iter().all(beside);
    let all_names = !names.is_empty() && names.iter().all(|n| found.iter().any(|&i| about(dated[i], n)));
    if all_days && all_names {
        found.into_iter().map(|i| dated[i]).collect()
    } else {
        vec![]
    }
}

/// Every date that an entry has or had, so that an extension does not bring
/// its line back.
fn known(e: &Entry) -> Vec<&When> {
    let said = e.two.iter().chain(&e.clash).map(|s| &s.when);
    e.when
        .iter()
        .chain(&e.ext)
        .chain(e.was.iter().filter_map(|w| w.when.as_ref()))
        .chain(said)
        .collect()
}
