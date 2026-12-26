use super::*;
use crate::merge::merge;
use crate::types::{Deadline, Sitting};

const LINE: &str = "Hand in the lab 1 report on Feb 5.";
const TWO: &str = "Midterms are on Feb 5 and Mar 9";

fn winter() -> Term {
    Term::from_code("1271").unwrap()
}

/// "02-05" or "02-05 23:59" or "02-05 14:30-15:20", in 2027.
fn when(text: &str) -> When {
    let (day, times) = text.split_once(' ').unwrap_or((text, ""));
    let (time, until) = times.split_once('-').unwrap_or((times, ""));
    let clock = |t: &str| (!t.is_empty()).then(|| t.to_owned());
    When {
        day: format!("2027-{day}").parse().unwrap(),
        time: clock(time),
        until: clock(until),
    }
}

fn day(text: &str) -> NaiveDate {
    when(text).day
}

fn show(w: &When) -> String {
    let time = w.time.as_ref().map(|t| format!(" {t}")).unwrap_or_default();
    let until = w.until.as_ref().map(|t| format!("-{t}")).unwrap_or_default();
    format!("{}{time}{until}", w.day.format("%m-%d"))
}

fn from(source: Source, title: &str, date: Option<&str>) -> Deadline {
    let at = date.map(|d| At::read(&when(d), winter()).unwrap());
    Deadline {
        source,
        source_id: format!("{source:?} {title}"),
        course: "CS 136".into(),
        title: title.into(),
        due_at: at.map(|a| a.due_at),
        all_day: at.is_some_and(|a| a.all_day),
        closes_at: None,
        weight: None,
        date_text: (source == Source::Outline && date.is_none()).then(|| "Week 5, Feb 1-5".into()),
        sitting: None,
    }
}

fn learn(date: &str) -> Deadline {
    from(Source::LearnDropbox, "A3", Some(date))
}

fn outline(date: &str) -> Deadline {
    from(Source::Outline, "A3", Some(date))
}

fn exam(date: &str, room: Option<&str>, seat: Option<&str>) -> Deadline {
    let ends_at = At::read(&when(date), winter()).unwrap().ends_at;
    let sitting = Sitting {
        ends_at,
        room: room.map(Into::into),
        seat: seat.map(Into::into),
        ..Sitting::default()
    };
    Deadline {
        sitting: Some(sitting),
        ..from(Source::Odyssey, "Midterm", Some(date))
    }
}

/// The app without its window: what the sites say, and what she did.
#[derive(Default, Clone)]
struct App {
    saved: Vec<Merged>,
    mine: Vec<Mine>,
    lines: Lines,
    next: i64,
}

impl App {
    fn new(items: Vec<Deadline>) -> App {
        App {
            saved: merge(items, vec![]),
            next: 1,
            ..App::default()
        }
    }

    fn with_line(line: &str) -> App {
        App {
            lines: Lines::from([("CS 136".into(), vec![line.into()])]),
            next: 1,
            ..App::default()
        }
    }

    fn view(&self) -> Vec<Entry> {
        view(&self.saved, &self.mine, &self.lines, winter())
    }

    /// A check that read everything. Gives its news as "Kind Title".
    fn check(&mut self, items: Vec<Deadline>) -> Vec<String> {
        let (before, old) = (self.view(), std::mem::replace(&mut self.saved, merge(items, vec![])));
        follow(&old, &self.saved, &mut self.mine);
        let after = self.view();
        let title = |id: &str| after.iter().find(|e| e.id == id).unwrap().title.clone();
        news(&before, &after)
            .iter()
            .map(|n| format!("{:?} {}", n.kind, title(&n.id)))
            .collect()
    }

    fn entry(&self, title: &str) -> Entry {
        let all = self.view();
        all.iter()
            .find(|e| e.title == title && !e.gone)
            .unwrap_or_else(|| panic!("no {title} in {all:#?}"))
            .clone()
    }

    fn try_to(&mut self, e: &Entry, action: Action) -> Result<(), Refused> {
        let (id, r) = change(
            &self.saved,
            &self.mine,
            &self.lines,
            winter(),
            self.next,
            &e.id,
            &e.mark,
            &action,
        )?;
        // What is saved can be read again.
        let r: Option<Mine> = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        self.next = self.next.max(id + 1);
        self.mine.retain(|m| m.id != id);
        self.mine.extend(r);
        Ok(())
    }

    fn act(&mut self, title: &str, action: Action) -> &mut Self {
        let e = self.entry(title);
        self.try_to(&e, action).unwrap();
        self
    }

    fn refuse(&mut self, title: &str, action: Action) -> Refused {
        let e = self.entry(title);
        self.try_to(&e, action.clone()).expect_err(&format!("{action:?}"))
    }

    fn add(&mut self, title: &str, date: &str) {
        let new = New {
            course: "CS 136".into(),
            title: title.into(),
            when: when(date),
            test: false,
            room: None,
            seat: None,
        };
        self.mine.push(add(&new, self.next, winter()).unwrap());
        self.next += 1;
    }

    /// Everything about the dates of A3 in one line.
    fn a3(&self) -> String {
        line(&self.entry("A3"))
    }

    fn all(&self) -> Vec<String> {
        self.view()
            .iter()
            .filter(|e| !e.gone)
            .map(|e| format!("{} {}", e.title, e.when.as_ref().map_or("?".into(), show)))
            .collect()
    }

    fn gone(&self) -> Vec<String> {
        self.view().iter().filter(|e| e.gone).map(|e| e.title.clone()).collect()
    }
}

fn line(e: &Entry) -> String {
    let said = |all: &[Said]| {
        all.iter()
            .map(|s| format!("{} {}", s.from, show(&s.when)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut text = e.when.as_ref().map_or("?".into(), show);
    if e.open {
        text += &format!(" open[{}]", said(&e.two));
    }
    if e.picked {
        text += " picked";
    }
    if let Some(w) = &e.ext {
        text += &format!(" ext from {}", show(w));
    }
    if let Some(w) = &e.ask {
        text += &format!(" ask {}", show(w));
    }
    if !e.clash.is_empty() {
        text += &format!(" clash[{}]", said(&e.clash));
    }
    if let Some(w) = e
        .was
        .as_ref()
        .and_then(|w| w.when.as_ref())
        .filter(|w| Some(*w) != e.when.as_ref())
    {
        text += &format!(" was {}", show(w));
    }
    text
}

fn to(date: &str) -> Action {
    Action::Date {
        when: when(date),
        title: None,
        settle: false,
    }
}

// Dates and times

#[test]
fn a_date_is_read_in_waterloo_time() {
    let read = |d| At::read(&when(d), winter()).map(|a| (a.due_at.to_rfc3339(), a.all_day));
    assert_eq!(read("02-05"), Some(("2027-02-05T05:00:00+00:00".into(), true)));
    assert_eq!(read("02-05 23:59"), Some(("2027-02-06T04:59:00+00:00".into(), false)));
    // The clocks go forward on March 14.
    assert_eq!(read("03-13 23:59"), Some(("2027-03-14T04:59:00+00:00".into(), false)));
    assert_eq!(read("03-14 23:59"), Some(("2027-03-15T03:59:00+00:00".into(), false)));
    assert_eq!(
        read("03-14 02:30"),
        Some(("2027-03-14T07:30:00+00:00".into(), false)),
        "no such time: 3:30"
    );
}

#[test]
fn only_days_of_the_semester_are_taken() {
    let ok = |d: &str| {
        At::read(
            &When {
                day: d.parse().unwrap(),
                time: None,
                until: None,
            },
            winter(),
        )
        .is_some()
    };
    assert!(ok("2027-01-01") && ok("2027-04-30"));
    assert!(!ok("2026-12-31") && !ok("2027-05-01") && !ok("2026-02-05") && !ok("0027-02-05"));
    let fall = Term::from_code("1269").unwrap();
    assert_eq!(
        (fall.first(), fall.last()),
        ("2026-09-01".parse().unwrap(), "2026-12-31".parse().unwrap())
    );
}

#[test]
fn times_have_to_make_sense() {
    for bad in [
        "02-05 25:00",
        "02-05 7pm",
        "02-05 15:00-15:00",
        "02-05 15:00-14:00",
        "02-05 -14:00",
    ] {
        assert_eq!(At::read(&when(bad), winter()), None, "{bad}");
    }
    for good in [
        "02-05",
        "02-05 00:00",
        "02-05 14:30-15:20",
        "03-14 23:59",
        "03-14 01:00-04:00",
    ] {
        assert_eq!(show(&At::read(&when(good), winter()).unwrap().show()), good);
    }
}

#[test]
fn an_extension_over_the_clock_change_keeps_the_time() {
    let mut app = App::new(vec![learn("03-12 23:59")]);
    app.act("A3", Action::Extend(day("03-15")));
    assert_eq!(app.a3(), "03-15 23:59 ext from 03-12 23:59");
    let mut app = App::new(vec![exam("03-12 14:30-16:20", None, None)]);
    app.act("Midterm", Action::Extend(day("03-19")));
    assert_eq!(
        line(&app.entry("Midterm")),
        "03-19 14:30-16:20 ext from 03-12 14:30-16:20"
    );
}

// Extensions

#[test]
fn an_extension_stays_when_nothing_new_is_said() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    for _ in 0..3 {
        assert_eq!(app.check(vec![learn("02-05 23:59")]), Vec::<String>::new());
        assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59");
    }
    app.act("A3", Action::EndExtension);
    assert_eq!(
        (app.a3().as_str(), app.mine.len()),
        ("02-05 23:59", 0),
        "nothing of hers is left"
    );
}

#[test]
fn a_new_date_after_an_extension_is_her_choice() {
    for (new, kept, used) in [
        ("02-06 23:59", "02-08 23:59 ext from 02-06 23:59", "02-06 23:59"),
        // Only the time is another.
        ("02-05 17:00", "02-08 23:59 ext from 02-05 17:00", "02-05 17:00"),
        // Now later than her extension.
        ("02-12 23:59", "02-08 23:59 was 02-12 23:59", "02-12 23:59"),
        ("02-08 17:00", "02-08 23:59 was 02-08 17:00", "02-08 17:00"),
    ] {
        let mut app = App::new(vec![learn("02-05 23:59")]);
        app.act("A3", Action::Extend(day("02-08")));
        assert_eq!(app.check(vec![learn(new)]), ["Clash A3"]);
        assert_eq!(app.a3(), format!("02-08 23:59 ext from 02-05 23:59 clash[LEARN {new}]"));
        assert_eq!(
            app.check(vec![learn(new)]),
            Vec::<String>::new(),
            "said once, but still asked"
        );
        assert!(app.a3().contains("clash"));

        let mut other = app.clone();
        app.act("A3", Action::Keep);
        assert_eq!(app.a3(), kept);
        assert_eq!(app.check(vec![learn(new)]), Vec::<String>::new());
        assert_eq!(app.a3(), kept, "not asked again");
        other.act("A3", Action::Use(when(new)));
        assert_eq!((other.a3().as_str(), other.mine.len()), (used, 0));
    }
}

#[test]
fn a_site_that_catches_up_with_her_extension_asks_nothing() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    assert_eq!(app.check(vec![learn("02-08 23:59")]), Vec::<String>::new());
    assert!(!app.entry("A3").clash.iter().any(|_| true));
    assert_eq!(app.entry("A3").when, Some(when("02-08 23:59")));
    // And then moves on: that is news again.
    assert_eq!(app.check(vec![learn("02-10 23:59")]), ["Clash A3"]);
}

#[test]
fn only_a_later_day_of_the_semester_is_an_extension() {
    let mut app = App::new(vec![learn("04-20 23:59")]);
    for bad in ["04-20", "04-19", "01-05"] {
        assert_eq!(app.refuse("A3", Action::Extend(day(bad))), Refused::BadDate, "{bad}");
        assert_eq!(app.refuse("A3", Action::Ask(day(bad))), Refused::BadDate, "{bad}");
    }
    assert_eq!(
        app.refuse("A3", Action::Extend("2027-05-01".parse().unwrap())),
        Refused::BadDate
    );
    assert_eq!(
        app.refuse("A3", Action::Extend("2028-04-21".parse().unwrap())),
        Refused::BadDate
    );
    assert_eq!(app.mine, []);
    app.act("A3", Action::Extend(day("04-30")));
    assert_eq!(
        app.refuse("A3", Action::Extend(day("04-25"))),
        Refused::BadDate,
        "earlier than she has now"
    );
}

#[test]
fn a_second_extension_remembers_the_first_date() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")))
        .act("A3", Action::Extend(day("02-10")));
    assert_eq!(app.a3(), "02-10 23:59 ext from 02-05 23:59");
    app.act("A3", Action::EndExtension);
    assert_eq!(app.a3(), "02-05 23:59");
}

#[test]
fn asking_changes_nothing_until_it_is_approved() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Ask(day("02-08")));
    assert_eq!(app.a3(), "02-05 23:59 ask 02-08 23:59");
    let mut refused = app.clone();
    refused.act("A3", Action::Refuse);
    assert_eq!((refused.a3().as_str(), refused.mine.len()), ("02-05 23:59", 0));
    app.act("A3", Action::Approve);
    assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59");
    assert_eq!(app.refuse("A3", Action::Approve), Refused::Changed);
}

#[test]
fn asking_while_the_date_moves() {
    let asked = |new: &str| {
        let mut app = App::new(vec![learn("02-05 23:59")]);
        app.act("A3", Action::Ask(day("02-08")));
        let news = app.check(vec![learn(new)]);
        (news, app)
    };
    // The class got one day more, she asked for three.
    let (news, mut app) = asked("02-06 17:00");
    assert_eq!(
        (news, app.a3()),
        (vec!["Moved A3".to_owned()], "02-06 17:00 ask 02-08 23:59".into())
    );
    app.act("A3", Action::Approve);
    assert_eq!(app.a3(), "02-08 17:00 ext from 02-06 17:00", "with the time it has now");
    // The class got as much as she asked for, or more. There is nothing to ask.
    for new in ["02-08 23:59", "02-10 23:59"] {
        let (_, mut app) = asked(new);
        assert_eq!(app.a3(), new);
        assert_eq!(app.refuse("A3", Action::Approve), Refused::Changed);
    }
}

#[test]
fn a_changed_day_of_something_extended_changes_the_extension() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08"))).act("A3", to("02-09 17:00"));
    assert_eq!(app.a3(), "02-09 17:00 ext from 02-05 23:59");
    let mut back = app.clone();
    back.act("A3", to("02-05 23:59"));
    assert_eq!((back.a3().as_str(), back.mine.len()), ("02-05 23:59", 0));
    app.act("A3", to("02-04 23:59"));
    assert_eq!(app.a3(), "02-04 23:59 was 02-05 23:59", "earlier is a correction");
}

#[test]
fn an_extension_on_top_of_a_correction() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", to("02-06 23:59")).act("A3", Action::Extend(day("02-09")));
    assert_eq!(app.a3(), "02-09 23:59 ext from 02-06 23:59 was 02-05 23:59");
    app.act("A3", Action::Restore);
    assert_eq!(app.a3(), "02-09 23:59 ext from 02-05 23:59", "the extension stays");
    // The site moves, she keeps the extension, then ends it. The date below
    // it was never asked about.
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", to("02-06 23:59")).act("A3", Action::Extend(day("02-09")));
    app.check(vec![learn("02-07 23:59")]);
    app.act("A3", Action::Keep).act("A3", Action::EndExtension);
    assert_eq!(app.a3(), "02-06 23:59 clash[LEARN 02-07 23:59] was 02-07 23:59");
}

#[test]
fn something_open_has_to_be_settled_before_an_extension() {
    let mut app = App::new(vec![learn("02-05 23:59"), outline("02-09")]);
    assert_eq!(app.a3(), "02-05 23:59 open[LEARN 02-05 23:59, Outline 02-09]");
    assert_eq!(app.refuse("A3", Action::Extend(day("02-12"))), Refused::Changed);
    app.act("A3", Action::Use(when("02-05 23:59")))
        .act("A3", Action::Extend(day("02-12")));
    assert_eq!(app.a3(), "02-12 23:59 picked ext from 02-05 23:59");
    app.check(vec![learn("02-06 23:59"), outline("02-09")]);
    assert_eq!(app.refuse("A3", Action::Extend(day("02-15"))), Refused::Changed);
    let mut undated = App::new(vec![from(Source::Outline, "Essay", None)]);
    assert_eq!(undated.refuse("Essay", Action::Extend(day("02-15"))), Refused::Changed);
}

// Sites that disagree

#[test]
fn the_earliest_date_shows_until_she_chooses() {
    let mut app = App::new(vec![learn("02-09 23:59"), outline("02-05")]);
    assert_eq!(app.a3(), "02-05 open[LEARN 02-09 23:59, Outline 02-05]");
    app.act("A3", Action::Use(when("02-09 23:59")));
    assert_eq!(app.a3(), "02-09 23:59 picked");
    assert_eq!(
        app.check(vec![learn("02-09 23:59"), outline("02-05")]),
        Vec::<String>::new()
    );
    app.act("A3", Action::Unanswer);
    assert!(app.a3().contains("open"));
}

#[test]
fn the_site_she_trusted_changing_its_mind_is_news() {
    // She chose LEARN's date. Then LEARN says what Outline said all along.
    let mut app = App::new(vec![learn("02-05 23:59"), outline("02-09")]);
    app.act("A3", Action::Use(when("02-05 23:59")));
    assert_eq!(app.check(vec![learn("02-09 23:59"), outline("02-09")]), ["Clash A3"]);
    assert_eq!(app.a3(), "02-05 23:59 clash[LEARN 02-09 23:59] was 02-09 23:59");
    // The other site changing is news as well.
    let mut app = App::new(vec![learn("02-05 23:59"), outline("02-09")]);
    app.act("A3", Action::Use(when("02-05 23:59")));
    assert_eq!(app.check(vec![learn("02-05 23:59"), outline("02-10")]), ["Clash A3"]);
    // Unless it comes round to hers.
    assert_eq!(
        app.check(vec![learn("02-05 23:59"), outline("02-05")]),
        Vec::<String>::new()
    );
    assert_eq!(app.a3(), "02-05 23:59");
}

#[test]
fn three_sites_with_three_dates() {
    let crowdmark = |d: &str| from(Source::Crowdmark, "A3", Some(d));
    let mut app = App::new(vec![learn("02-05 23:59"), crowdmark("02-06 23:59"), outline("02-09")]);
    assert_eq!(app.entry("A3").two.len(), 3);
    app.act("A3", Action::Use(when("02-06 23:59")));
    assert_eq!(app.a3(), "02-06 23:59 picked");
    // Two new ones at once are both offered.
    app.check(vec![learn("02-07 23:59"), crowdmark("02-06 23:59"), outline("02-10")]);
    assert_eq!(app.a3(), "02-06 23:59 picked clash[LEARN 02-07 23:59, Outline 02-10]");
}

#[test]
fn using_a_new_date_while_another_site_is_behind_is_remembered() {
    let mut app = App::new(vec![learn("02-05 23:59"), outline("02-05")]);
    app.act("A3", Action::Extend(day("02-08")));
    app.check(vec![learn("02-07 23:59"), outline("02-05")]);
    app.act("A3", Action::Use(when("02-07 23:59")));
    assert_eq!(
        app.a3(),
        "02-07 23:59 picked",
        "Outline's old date is not asked about again"
    );
}

#[test]
fn a_site_that_appears_with_a_date_she_knows_asks_nothing() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    assert_eq!(
        app.check(vec![learn("02-05 23:59"), outline("02-05")]),
        Vec::<String>::new()
    );
    assert_eq!(app.check(vec![learn("02-05 23:59"), outline("02-06")]), ["Clash A3"]);
}

#[test]
fn an_answer_to_a_question_that_has_changed_is_not_taken() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    app.check(vec![learn("02-06 23:59")]);
    let looked = app.entry("A3");
    app.check(vec![learn("02-07 23:59")]);
    for action in [
        Action::Keep,
        Action::Use(when("02-06 23:59")),
        Action::EndExtension,
        Action::Extend(day("02-12")),
        to("02-06 23:59"),
    ] {
        assert_eq!(app.try_to(&looked, action), Err(Refused::Changed));
    }
    assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59 clash[LEARN 02-07 23:59]");
    assert_eq!(
        app.refuse("A3", Action::Use(when("02-06 23:59"))),
        Refused::Changed,
        "no longer offered"
    );
}

// Corrections

#[test]
fn her_correction_stays_and_a_new_date_asks() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", to("02-04 17:00"));
    assert_eq!(app.a3(), "02-04 17:00 was 02-05 23:59");
    assert_eq!(app.check(vec![learn("02-05 23:59")]), Vec::<String>::new());
    assert_eq!(app.check(vec![learn("02-03 23:59")]), ["Clash A3"]);
    // Changing her own date again doesn't answer the question.
    app.act("A3", to("02-02 17:00"));
    assert!(app.a3().contains("clash[LEARN 02-03 23:59]"));
    let mut other = app.clone();
    app.act("A3", to("02-03 23:59"));
    assert_eq!((app.a3().as_str(), app.mine.len()), ("02-03 23:59", 0));
    // Unless it is meant as the answer.
    other.act(
        "A3",
        Action::Date {
            when: when("02-01 17:00"),
            title: None,
            settle: true,
        },
    );
    assert_eq!(other.a3(), "02-01 17:00 was 02-03 23:59");
}

#[test]
fn a_day_without_a_time_takes_the_time_once_there_is_one() {
    let mut app = App::new(vec![outline("02-05"), learn("02-09")]);
    app.act("A3", Action::Use(when("02-05")));
    app.check(vec![outline("02-05 17:00"), learn("02-09")]);
    assert_eq!(app.a3(), "02-05 17:00 picked");
    // Two sites with two times: the earlier, and the other is asked about.
    let mut app = App::new(vec![outline("02-05"), learn("02-09")]);
    app.act("A3", Action::Use(when("02-05")));
    app.check(vec![outline("02-05 17:00"), learn("02-05 23:59")]);
    assert_eq!(app.a3(), "02-05 17:00 picked clash[LEARN 02-05 23:59]");
    app.act("A3", Action::Keep);
    assert_eq!(app.a3(), "02-05 17:00 picked", "the time stays with her answer");
    // But not if she took the time away herself.
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", to("02-05"));
    app.check(vec![learn("02-05 23:59")]);
    assert_eq!(app.a3(), "02-05");
}

#[test]
fn a_date_that_a_site_takes_back_stays_if_it_is_hers() {
    let undated = || from(Source::LearnDropbox, "A3", None);
    let mut app = App::new(vec![learn("02-05 23:59")]);
    assert_eq!(app.check(vec![undated()]), ["Needs A3"]);
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    assert_eq!(app.check(vec![undated()]), Vec::<String>::new());
    assert_eq!(app.entry("A3").when, Some(when("02-08 23:59")));
    assert_eq!(app.check(vec![]), Vec::<String>::new(), "or when it is gone altogether");
    assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59");
    // It comes back as it was, and then with another date.
    assert_eq!(app.check(vec![learn("02-05 23:59")]), Vec::<String>::new());
    assert_eq!(app.all(), ["A3 02-08 23:59"]);
    assert_eq!(app.check(vec![learn("02-06 23:59")]), ["Clash A3"]);
}

#[test]
fn a_new_room_or_seat_is_never_hidden_by_hers() {
    let mut app = App::new(vec![exam("02-05 14:30-15:20", None, None)]);
    let room = |v: &str| Action::Write {
        what: Fact::Room,
        value: v.into(),
    };
    app.act("Midterm", room("QX 118"));
    let e = app.entry("Midterm");
    assert_eq!((e.room.as_deref(), e.was.unwrap().room), (Some("QX 118"), None));
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("qx  118"), None)]),
        Vec::<String>::new()
    );
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 204"), Some("C-12"))]),
        ["Differs Midterm"]
    );
    let e = app.entry("Midterm");
    assert_eq!((e.room.as_deref(), e.seat.as_deref()), (Some("QX 118"), Some("C-12")));
    assert_eq!(
        e.differs,
        [Differs {
            what: Fact::Room,
            from: "Odyssey".into(),
            value: "QX 204".into()
        }]
    );
    let mut other = app.clone();
    app.act("Midterm", Action::KeepWritten(Fact::Room));
    assert_eq!(
        (app.entry("Midterm").differs, app.entry("Midterm").room),
        (vec![], Some("QX 118".into()))
    );
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 300"), Some("C-12"))]),
        ["Differs Midterm"]
    );
    other.act("Midterm", Action::UseWritten(Fact::Room));
    assert_eq!(
        (other.entry("Midterm").room.as_deref(), other.mine.len()),
        (Some("QX 204"), 0)
    );
}

#[test]
fn a_seat_that_is_given_out_is_news() {
    let mut app = App::new(vec![exam("02-05 14:30-15:20", None, None)]);
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 204"), None)]),
        ["Place Midterm"]
    );
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 204"), Some("C-12"))]),
        ["Place Midterm"]
    );
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 204"), Some("C-12"))]),
        Vec::<String>::new()
    );
}

#[test]
fn names_can_be_changed_but_not_removed() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    let name = |v: &str| Action::Write {
        what: Fact::Title,
        value: v.into(),
    };
    assert_eq!(app.refuse("A3", name("  \n ")), Refused::NoName);
    app.act("A3", name("  Third   assignment "));
    let e = app.entry("Third assignment");
    assert_eq!(e.was.unwrap().title, "A3");
    app.act("Third assignment", name("A3"));
    assert_eq!(app.mine, [], "back to what LEARN says");
    app.act("A3", name(&"é".repeat(500)));
    assert_eq!(app.view()[0].title.chars().count(), 200);
}

// Things without a date

#[test]
fn an_answer_is_hers_until_a_site_says_otherwise() {
    let essay = |d| from(Source::Outline, "Essay", d);
    let mut app = App::new(vec![essay(None)]);
    let need = app.entry("Essay").need.unwrap();
    assert_eq!(
        (need.days.len(), need.says.as_deref(), need.line),
        (5, Some("Week 5, Feb 1-5"), false)
    );
    app.act("Essay", to("02-03"));
    assert_eq!(line(&app.entry("Essay")), "02-03 picked");
    assert_eq!(
        app.check(vec![essay(Some("02-03 17:00"))]),
        ["Moved Essay"],
        "with the time it lacked"
    );
    assert_eq!(line(&app.entry("Essay")), "02-03 17:00");
    let mut app = App::new(vec![essay(None)]);
    app.act("Essay", to("02-03"));
    assert_eq!(app.check(vec![essay(Some("02-04"))]), ["Clash Essay"]);
    app.act("Essay", Action::Unanswer);
    assert_eq!(app.all(), ["Essay 02-04"]);
    let mut app = App::new(vec![essay(None)]);
    app.act("Essay", to("02-03")).act("Essay", Action::Unanswer);
    assert_eq!((app.all(), app.mine.len()), (vec!["Essay ?".to_owned()], 0));
}

#[test]
fn not_knowing_yet_lasts_until_the_words_change() {
    let essay = |text: &str| Deadline {
        date_text: Some(text.into()),
        ..from(Source::Outline, "Essay", None)
    };
    let mut app = App::new(vec![essay("To be announced")]);
    app.act("Essay", Action::Later(true));
    let later = |app: &App| app.entry("Essay").need.unwrap().later;
    assert!(later(&app));
    assert_eq!(app.check(vec![essay("To be announced")]), Vec::<String>::new());
    assert!(later(&app));
    assert_eq!(app.check(vec![essay("Week 9")]), ["Needs Essay"]);
    assert!(!later(&app));
    app.act("Essay", Action::Later(true));
    assert_eq!(
        app.check(vec![from(Source::Outline, "Essay", Some("03-05"))]),
        ["Moved Essay"]
    );
    assert_eq!(app.all(), ["Essay 03-05"]);
}

#[test]
fn a_line_becomes_a_deadline() {
    let mut app = App::with_line(LINE);
    let e = app.entry("Lab 1");
    assert!(e.need.as_ref().is_some_and(|n| n.line && n.days.len() == 1));
    let answer = |title: &str, d: &str| Action::Date {
        when: when(d),
        title: Some(title.into()),
        settle: false,
    };
    assert_eq!(app.refuse("Lab 1", answer(" ", "02-05")), Refused::NoName);
    assert_eq!(app.refuse("Lab 1", to("02-05")), Refused::NoName);
    app.act("Lab 1", answer("Lab report", "02-05"));
    assert_eq!(app.all(), ["Lab report 02-05"]);
    app.act("Lab report", Action::Extend(day("02-08")));
    assert_eq!(line(&app.entry("Lab report")), "02-08 ext from 02-05");
    // The line leaves the outline, her deadline doesn't.
    app.lines.clear();
    assert_eq!(app.all(), ["Lab report 02-08"]);
}

#[test]
fn a_line_with_two_dates_stays_until_both_are_used() {
    let mut app = App::with_line(TWO);
    let ask = |app: &App| app.view().iter().find(|e| e.need.is_some()).cloned();
    let answer = |title: &str, d: &str| Action::Date {
        when: when(d),
        title: Some(title.into()),
        settle: false,
    };
    let e = ask(&app).unwrap();
    app.try_to(&e, answer("Midterm 1", "02-05")).unwrap();
    let e = ask(&app).unwrap();
    assert_eq!(
        e.need.as_ref().unwrap().days.iter().map(|s| s.day).collect::<Vec<_>>(),
        [day("03-09")]
    );
    app.try_to(&e, answer("Midterm 2", "03-09")).unwrap();
    assert_eq!(
        (ask(&app), app.all()),
        (None, vec!["Midterm 1 02-05".into(), "Midterm 2 03-09".into()])
    );
    // Taking back what she made of it asks about the line again.
    app.act("Midterm 2", Action::Unanswer);
    assert_eq!((app.all().len(), app.gone(), app.mine.len()), (2, vec![], 1));
    app.act("Midterm 1", Action::Delete);
    assert_eq!(ask(&app).unwrap().need.unwrap().days.len(), 2);
}

#[test]
fn a_line_that_is_no_deadline_can_be_put_away() {
    let mut app = App::with_line(LINE);
    app.act("Lab 1", Action::Delete);
    assert_eq!((app.all(), app.gone()), (vec![], vec!["Lab 1".to_owned()]));
    let e = app.view().remove(0);
    app.try_to(&e, Action::PutBack).unwrap();
    assert_eq!((app.all(), app.mine.len()), (vec!["Lab 1 ?".to_owned()], 0));
    app.act("Lab 1", Action::Later(true));
    assert!(app.entry("Lab 1").need.unwrap().later);
}

#[test]
fn a_line_that_is_published_too_is_listed_once() {
    let mut app = App::with_line(LINE);
    app.act(
        "Lab 1",
        Action::Date {
            when: when("02-05"),
            title: Some("Lab 1".into()),
            settle: false,
        },
    );
    app.check(vec![from(Source::LearnDropbox, "LAB #1", Some("02-05 23:59"))]);
    assert_eq!(app.all(), ["LAB #1 02-05 23:59"]);
    app.check(vec![from(Source::LearnDropbox, "LAB #1", Some("02-19 23:59"))]);
    assert_eq!(
        app.all(),
        ["LAB #1 02-19 23:59", "Lab 1 02-05"],
        "on another day both stay"
    );
}

// What she adds

#[test]
fn what_she_adds_survives_every_check() {
    let mut app = App::new(vec![]);
    app.add("Read chapter 4", "02-05");
    app.act(
        "Read chapter 4",
        Action::Write {
            what: Fact::Title,
            value: "Read chapter 5".into(),
        },
    );
    app.act("Read chapter 5", to("02-06 17:00"));
    assert_eq!(app.check(vec![learn("02-05 23:59")]), ["New A3"]);
    let e = app.entry("Read chapter 5");
    assert_eq!(
        (line(&e).as_str(), e.added, e.was, e.from),
        ("02-06 17:00", true, None, None)
    );
    app.act("Read chapter 5", Action::Extend(day("02-08")));
    assert_eq!(line(&app.entry("Read chapter 5")), "02-08 17:00 ext from 02-06 17:00");
}

#[test]
fn adding_needs_a_name_and_a_day() {
    let new = |title: &str, d: &str, test| New {
        course: "CS 136".into(),
        title: title.into(),
        when: when(d),
        test,
        room: Some(" QX 1 ".into()),
        seat: Some(" ".into()),
    };
    assert_eq!(add(&new(" ", "02-05", false), 1, winter()), Err(Refused::NoName));
    assert_eq!(
        add(&new("Test", "02-05", true), 1, winter()),
        Err(Refused::BadDate),
        "a test needs a time"
    );
    let test = add(&new("Test", "02-05 14:00-15:00", true), 1, winter()).unwrap();
    assert_eq!((test.facts.room.as_deref(), test.facts.seat), (Some("QX 1"), None));
    assert_eq!(add(&new("Work", "02-05", false), 1, winter()).unwrap().facts.room, None);
}

#[test]
fn something_she_added_joins_the_published_one() {
    // The same day: one entry, and the time LEARN gives.
    let mut app = App::new(vec![]);
    app.add("Assignment 3", "02-05");
    app.check(vec![learn("02-05 23:59")]);
    assert_eq!((app.all(), app.mine.len()), (vec!["A3 02-05 23:59".to_owned()], 1));
    // Another day may be another thing.
    let mut app = App::new(vec![]);
    app.add("A3", "02-05");
    app.check(vec![learn("02-06 23:59")]);
    assert_eq!(app.all(), ["A3 02-06 23:59", "A3 02-05"]);
    // The same day at another time is a question.
    let mut app = App::new(vec![]);
    app.add("A3", "02-05 17:00");
    app.check(vec![learn("02-05 23:59")]);
    assert_eq!(app.a3(), "02-05 17:00 clash[LEARN 02-05 23:59] was 02-05 23:59");
    // An extension comes along.
    let mut app = App::new(vec![]);
    app.add("A3", "02-05 23:59");
    app.act("A3", Action::Extend(day("02-08")));
    app.check(vec![learn("02-05 23:59")]);
    assert_eq!(
        (app.a3().as_str(), app.all().len()),
        ("02-08 23:59 ext from 02-05 23:59", 1)
    );
    assert_eq!(app.check(vec![learn("02-06 23:59")]), ["Clash A3"]);
}

#[test]
fn a_date_that_ends_a_question_answers_what_is_said_now() {
    let mark = |d| from(Source::Crowdmark, "A3", Some(d));
    let mut app = App::new(vec![outline("02-07 17:00"), mark("02-09 23:59")]);
    app.act("A3", Action::Use(when("02-07 17:00")));
    assert_eq!(
        app.check(vec![outline("02-07 17:00"), mark("02-08 23:59")]),
        ["Clash A3"]
    );
    app.act("A3", to("02-08 23:59"));
    // Crowdmark no longer said Feb 9 when she decided, so it is news again.
    assert_eq!(
        app.check(vec![outline("02-07 17:00"), mark("02-08 23:59"), learn("02-09 23:59")]),
        ["Clash A3"]
    );
}

// Done

/// The names of what she has ticked off.
fn ticked(app: &App) -> Vec<String> {
    app.view().iter().filter(|e| e.done).map(|e| e.title.clone()).collect()
}

#[test]
fn done_things_stay_done_and_keep_their_dates() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")))
        .act("A3", Action::Done(true));
    assert_eq!(
        (ticked(&app), app.a3().as_str()),
        (vec!["A3".to_owned()], "02-08 23:59 ext from 02-05 23:59")
    );
    // Also with another date, which is still told, or when another site has it too.
    assert_eq!(app.check(vec![learn("02-10 23:59")]), ["Clash A3"]);
    assert_eq!(
        app.check(vec![learn("02-10 23:59"), outline("02-10")]),
        Vec::<String>::new()
    );
    assert_eq!(ticked(&app), ["A3"]);
    app.act("A3", Action::Done(false));
    assert_eq!(
        (ticked(&app), app.a3().as_str()),
        (vec![], "02-08 23:59 ext from 02-05 23:59 clash[LEARN 02-10 23:59]")
    );
}

#[test]
fn done_and_not_done_again_leaves_nothing_behind() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Done(true))
        .act("A3", Action::Done(true))
        .act("A3", Action::Done(false));
    assert_eq!((ticked(&app), app.mine.len()), (vec![], 0));
}

#[test]
fn done_can_be_said_although_the_date_has_changed_since() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    let old = app.entry("A3");
    app.check(vec![learn("02-07 23:59")]);
    app.try_to(&old, Action::Done(true)).unwrap();
    assert_eq!(ticked(&app), ["A3"]);
}

#[test]
fn only_work_with_a_date_can_be_done() {
    let mut app = App::new(vec![
        exam("02-08 19:00-20:50", None, None),
        from(Source::Outline, "Essay", None),
    ]);
    assert_eq!(app.refuse("Midterm", Action::Done(true)), Refused::Changed);
    assert_eq!(app.refuse("Essay", Action::Done(true)), Refused::Changed);
    let mut app = App::with_line(LINE);
    let e = app.view().remove(0);
    assert_eq!(app.try_to(&e, Action::Done(true)), Err(Refused::Changed));
}

#[test]
fn work_that_turns_out_to_be_a_test_is_never_hidden_as_done() {
    let mut app = App::new(vec![Deadline {
        source_id: "m".into(),
        ..from(Source::Outline, "Midterm", Some("02-08"))
    }]);
    app.saved[0].deadline.title = "Reading check".into();
    app.act("Reading check", Action::Done(true));
    app.check(vec![Deadline {
        source_id: "m".into(),
        ..from(Source::Outline, "Midterm", Some("02-08"))
    }]);
    assert_eq!((ticked(&app), app.all()), (vec![], vec!["Midterm 02-08".to_owned()]));
}

#[test]
fn finishing_a_copy_never_finishes_the_other() {
    let other = |title: &str| Deadline {
        source_id: "o1".into(),
        ..from(Source::Outline, title, Some("02-05"))
    };
    let mut app = App::new(vec![learn("02-05 23:59"), other("Asst 3")]);
    app.act("Asst 3", Action::Done(true));
    for _ in 0..2 {
        // The outline uses LEARN's name now, so they are one.
        app.check(vec![learn("02-05 23:59"), other("A3")]);
        assert_eq!((app.all(), ticked(&app)), (vec!["A3 02-05 23:59".to_owned()], vec![]));
    }
}

#[test]
fn what_she_wrote_herself_can_be_done_and_stays_so_once_published() {
    let mut app = App::new(vec![]);
    app.add("Read chapter 4", "02-05");
    app.act("Read chapter 4", Action::Done(true));
    assert_eq!(ticked(&app), ["Read chapter 4"]);
    app.check(vec![from(Source::Outline, "Read chapter 4", Some("02-05"))]);
    assert_eq!((app.all().len(), ticked(&app)), (1, vec!["Read chapter 4".to_owned()]));
}

#[test]
fn deleting_and_putting_back_keeps_it_done() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Done(true)).act("A3", Action::Delete);
    let e = app.view().remove(0);
    app.try_to(&e, Action::PutBack).unwrap();
    assert_eq!(ticked(&app), ["A3"]);
}

// Deleting

#[test]
fn deleted_things_stay_deleted() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Delete);
    // Also with another date, or when another site has it too.
    for items in [
        vec![learn("02-05 23:59")],
        vec![learn("02-07 23:59")],
        vec![learn("02-07 23:59"), outline("02-09")],
        vec![outline("02-09")],
    ] {
        assert_eq!(app.check(items), Vec::<String>::new());
        assert_eq!((app.all(), app.gone()), (vec![], vec!["A3".to_owned()]));
    }
    let e = app.view().remove(0);
    app.try_to(&e, Action::PutBack).unwrap();
    assert_eq!((app.all(), app.mine.len()), (vec!["A3 02-09".to_owned()], 0));
}

#[test]
fn putting_something_back_brings_back_its_changes() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08"))).act("A3", Action::Delete);
    let e = app.view().remove(0);
    app.try_to(&e, Action::PutBack).unwrap();
    assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59");
}

#[test]
fn deleting_a_copy_never_deletes_the_other() {
    // Under two names these are two entries. She deletes one of them.
    let other = |title: &str| Deadline {
        source_id: "o1".into(),
        ..from(Source::Outline, title, Some("02-05"))
    };
    let mut app = App::new(vec![learn("02-05 23:59"), other("Asst 3")]);
    app.act("Asst 3", Action::Delete);
    assert_eq!(app.all(), ["A3 02-05 23:59"]);
    // Then the outline uses LEARN's name, so they become one.
    app.check(vec![learn("02-05 23:59"), other("A3")]);
    assert_eq!((app.all(), app.gone()), (vec!["A3 02-05 23:59".to_owned()], vec![]));
    app.check(vec![learn("02-05 23:59"), other("A3")]);
    assert_eq!(app.all(), ["A3 02-05 23:59"], "and in every check after that");
}

#[test]
fn two_changed_things_that_become_one_both_stay_visible() {
    let other = |title: &str| Deadline {
        source_id: "o1".into(),
        ..from(Source::Outline, title, Some("02-05"))
    };
    let mut app = App::new(vec![learn("02-05 23:59"), other("Asst 3")]);
    app.act("A3", Action::Extend(day("02-08"))).act("Asst 3", to("02-04"));
    app.check(vec![learn("02-05 23:59"), other("A3")]);
    let mut all = app.all();
    all.sort();
    assert_eq!(all, ["A3 02-08 23:59", "Asst 3 02-04"]);
}

#[test]
fn a_rewritten_outline_keeps_her_changes() {
    let item = |id: &str, d: &str| Deadline {
        source_id: id.into(),
        ..from(Source::Outline, "Essay", Some(d))
    };
    let mut app = App::new(vec![item("a", "02-05")]);
    app.act("Essay", Action::Extend(day("02-08")));
    app.check(vec![item("b", "02-05")]);
    assert_eq!(app.all(), ["Essay 02-08"]);
    app.check(vec![item("b", "02-06")]);
    assert_eq!(line(&app.entry("Essay")), "02-08 ext from 02-05 clash[Outline 02-06]");
}

#[test]
fn things_of_one_name_are_kept_apart() {
    let item = |id: &str, d: &str| Deadline {
        source_id: id.into(),
        ..from(Source::LearnDropbox, "Reflection", Some(d))
    };
    let mut app = App::new(vec![item("1", "02-05"), item("2", "02-12")]);
    let e = app.view().remove(0);
    app.try_to(&e, Action::Extend(day("02-09"))).unwrap();
    assert_eq!(app.all(), ["Reflection 02-09", "Reflection 02-12"]);
    app.check(vec![item("2", "02-12"), item("1", "02-05")]);
    assert_eq!(app.all(), ["Reflection 02-12", "Reflection 02-09"]);
    // The same ID in another class is another thing.
    let mut twin = item("1", "02-05");
    twin.course = "STAT 230".into();
    app.check(vec![item("1", "02-05"), item("2", "02-12"), twin]);
    assert_eq!(app.all(), ["Reflection 02-09", "Reflection 02-12", "Reflection 02-05"]);
}

#[test]
fn what_counts_as_a_test() {
    let test = |source, title: &str| is_test(&merge(vec![from(source, title, None)], vec![])[0]);
    for yes in ["Midterm", "Midterm 1", "Final Exam", "Final", "Test 2", "Mid-term"] {
        assert!(test(Source::Outline, yes), "{yes}");
    }
    for no in [
        "Final project",
        "Take-home exam",
        "Contest",
        "Quiz 1",
        "Exam booking form",
        "Practice midterm",
    ] {
        assert!(!test(Source::Outline, no), "{no}");
    }
    assert!(!test(Source::LearnDropbox, "Midterm reflection"));
    assert!(test(Source::Odyssey, "Quiz 1") || is_test(&merge(vec![exam("02-05 14:30-15:20", None, None)], vec![])[0]));
}

// Anything can happen in any order

/// A small random number generator, the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

/// Plays terms with random checks and changes. After every step, a date that a
/// site gives is either hers or shown, asked about, or one she has decided on
/// after seeing it.
#[test]
fn no_date_is_ever_lost_silently() {
    for seed in 1..=3000_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let date = |dice: &mut Dice| {
            let time = ["", " 23:59", " 17:00"][dice.roll(3)];
            format!("02-{:02}{time}", 5 + dice.roll(6))
        };
        let sources = [Source::LearnDropbox, Source::Crowdmark, Source::Outline];
        let mut items: Vec<Option<Deadline>> = vec![Some(learn("02-05 23:59")), None, None];
        let mut app = App::new(items.iter().flatten().cloned().collect());
        // What each site said when she last decided about the date, and about
        // the extension on top of it.
        let mut decided: [Option<Vec<SourceDate>>; 2] = [None, None];
        let (mut gone, mut done) = (false, false);
        let mut story = vec![];
        for _ in 0..14 {
            if dice.roll(2) == 0 {
                let which = dice.roll(3);
                let new = date(&mut dice);
                items[which] = match dice.roll(6) {
                    0 if items.iter().flatten().count() > 1 => None,
                    1 => Some(from(sources[which], "A3", None)),
                    _ => Some(from(sources[which], "A3", Some(&new))),
                };
                story.push(format!(
                    "{:?} {:?}",
                    sources[which],
                    items[which].as_ref().map(|d| d.due_at)
                ));
                app.check(items.iter().flatten().cloned().collect());
                if items.iter().all(Option::is_none) {
                    break;
                }
            } else {
                let all = app.view();
                assert_eq!(all.len(), 1, "seed {seed}: {story:#?}");
                let e = all[0].clone();
                let options = |e: &Entry| e.two.iter().chain(&e.clash).map(|s| s.when.clone()).collect::<Vec<_>>();
                let day = day(&date(&mut dice)) + chrono::Days::new(dice.roll(5) as u64);
                let action = match dice.roll(11) {
                    0 | 1 => Action::Extend(day),
                    2 => Action::Ask(day),
                    3 => Action::Approve,
                    4 => Action::Keep,
                    5 | 6 if !options(&e).is_empty() => Action::Use(options(&e)[dice.roll(options(&e).len())].clone()),
                    7 => Action::EndExtension,
                    8 => Action::Date {
                        when: when(&date(&mut dice)),
                        title: None,
                        settle: dice.roll(2) == 0,
                    },
                    9 => {
                        if gone {
                            Action::PutBack
                        } else {
                            Action::Delete
                        }
                    }
                    10 => Action::Done(!done),
                    _ => Action::Refuse,
                };
                story.push(format!("{action:?} on {}", line(&e)));
                let before = app.clone();
                if app.try_to(&e, action.clone()).is_err() {
                    assert_eq!(app.view(), before.view(), "a refused change changes nothing");
                    continue;
                }
                let extended = app.view()[0].ext.is_some();
                match action {
                    Action::Delete => gone = true,
                    Action::PutBack => gone = false,
                    Action::Done(yes) => done = yes,
                    // A new date while a question is open leaves it open.
                    Action::Date { settle: false, .. } if !e.clash.is_empty() => {
                        if e.ext.is_some() && !extended {
                            decided[0] = decided[1].take();
                        }
                    }
                    Action::Extend(_) | Action::Approve | Action::Keep | Action::Use(_) | Action::Date { .. } => {
                        decided[usize::from(extended)] = Some(app.saved[0].dates.clone());
                    }
                    _ => {}
                }
            }
            let all = app.view();
            assert_eq!(all.len(), 1, "seed {seed}: {story:#?}");
            let e = &all[0];
            assert_eq!((e.gone, e.done), (gone, done), "seed {seed}: {story:#?}");
            let shown = |d: &SourceDate| {
                let said = At {
                    due_at: d.due_at,
                    all_day: d.all_day,
                    ends_at: None,
                }
                .show();
                let same =
                    |w: &When| w.day == said.day && (w.time == said.time || said.time.is_none() || w.time.is_none());
                e.when.as_ref().is_some_and(same)
                    || e.clash
                        .iter()
                        .chain(e.two.iter().filter(|_| e.open))
                        .any(|s| same(&s.when))
            };
            for d in &app.saved[0].dates {
                let day = |d: &SourceDate| {
                    At {
                        due_at: d.due_at,
                        all_day: d.all_day,
                        ends_at: None,
                    }
                    .show()
                    .day
                };
                let vague =
                    |k: &SourceDate| k.all_day && !d.all_day && e.when.as_ref().is_some_and(|w| w.day == day(d));
                let known = decided[usize::from(e.ext.is_some())]
                    .as_ref()
                    .is_some_and(|s| s.iter().any(|k| agree(k, d) && !vague(k)));
                assert!(
                    shown(d) || known,
                    "seed {seed}: {d:?} is nowhere in {}\n{story:#?}",
                    line(e)
                );
            }
        }
    }
}

// What is on the calendar already

/// What an item or line without a date is taken for, from these dated ones.
/// `*` marks a test.
fn noted(asked: &str, dated: &[&str]) -> String {
    let site = |t: &&str| {
        let (title, date) = t.split_once(" | ").unwrap();
        match title.strip_prefix('*') {
            Some(title) => Deadline {
                title: title.into(),
                source_id: title.into(),
                ..exam(date, None, None)
            },
            None => from(Source::LearnDropbox, title, Some(date)),
        }
    };
    let mut items: Vec<Deadline> = dated.iter().map(site).collect();
    let mut app = App::default();
    match asked.strip_prefix("> ") {
        Some(line) => app = App::with_line(line),
        None => items.extend(asked.split(" / ").map(|t| from(Source::Outline, t, None))),
    }
    app.saved = merge(items, vec![]);
    let all = app.view();
    let e = all
        .iter()
        .find(|e| e.need.is_some())
        .unwrap_or_else(|| panic!("nothing is asked: {asked}"));
    let title = |id: &String| {
        all.iter()
            .find(|x| x.id == *id && x.when.is_some())
            .unwrap()
            .title
            .clone()
    };
    e.need
        .as_ref()
        .unwrap()
        .noted
        .iter()
        .map(title)
        .collect::<Vec<_>>()
        .join(" + ")
}

#[test]
fn what_has_a_date_under_another_name_is_not_asked_about() {
    for (asked, dated, is) in [
        ("Lab 2", &["Lab 2: Sensors | 02-05"][..], "Lab 2: Sensors"),
        (
            "Assignment 3",
            &["A03 - Vectors | 02-05", "A04 - Matrices | 02-12"],
            "A03 - Vectors",
        ),
        (
            "Project 1 Video (Team)",
            &["Project 1 report, slides, and video | 02-05"],
            "Project 1 report, slides, and video",
        ),
        (
            "Project 1 Report",
            &["Project 1 report, slides, and video | 02-05"],
            "Project 1 report, slides, and video",
        ),
        (
            "Assignments",
            &["Assignment 1 | 02-05", "Assignment 2 | 02-12"],
            "Assignment 1 + Assignment 2",
        ),
        (
            "Weekly Assignments (best 8 of 10)",
            &["A1 | 02-05", "A2 | 02-12"],
            "A1 + A2",
        ),
        (
            "Assignments and Quizzes",
            &["A1 | 02-05", "A2 | 02-12", "Q1 | 02-05", "Q2 | 02-12"],
            "A1 + A2 + Q1 + Q2",
        ),
        (
            "Midterm",
            &["*Test in the class schedule | 02-05 19:00"],
            "Test in the class schedule",
        ),
        (
            "Midterm / Final Exam",
            &["*Test in the class schedule | 02-05 19:00"],
            "Test in the class schedule",
        ),
        (
            "Final",
            &["*Final Examination | 04-12 09:00", "*Midterm 2 | 02-05 19:00"],
            "Final Examination",
        ),
    ] {
        assert_eq!(noted(asked, dated), is, "{asked}");
    }
}

#[test]
fn what_may_be_something_else_is_still_asked_about() {
    for (asked, dated) in [
        ("Project", &["Project proposal | 02-05"][..]),
        ("Essay", &["Essay draft | 02-05"]),
        ("Project 1", &["Project 1: Proposal | 02-05"]),
        ("Project 1", &["Project 1 abstract | 02-05"]),
        ("Essay 1", &["Essay 1 (draft) | 02-05"]),
        ("Assignment 3", &["Assignment 30: Sets | 02-05", "Quiz 3: Sets | 02-05"]),
        ("Lab 1 report", &["Lab 1: Sensors | 02-05"]),
        ("Quiz 2", &["Lab 1 and quiz 2 prep | 02-05"]),
        // Only one of them is there, so it may be the wrong one.
        ("Assignments", &["Assignment 1 | 02-05"]),
        ("Assignments and Quizzes", &["A1 | 02-05", "A2 | 02-12"]),
        ("Lab reports", &["Lab 1 | 02-05", "Lab 2 | 02-12"]),
        ("Python Assignments", &["Assignment 1 | 02-05", "Assignment 2 | 02-12"]),
        (
            "Reflection (Week 1) / Reflection (Week 9)",
            &["Reflection | 02-05", "Reflections: more | 02-06"],
        ),
        ("Final Exam", &["*Test in the class schedule | 02-05 19:00"]),
        (
            "Midterm",
            &["*Test in the class schedule | 02-05 19:00", "*Lab exam | 02-06 19:00"],
        ),
        ("Midterm / Term test", &["*Test in the class schedule | 02-05 19:00"]),
        ("Lab exam", &["*Midterm | 02-05 19:00"]),
    ] {
        assert_eq!(noted(asked, dated), "", "{asked}");
    }
}

#[test]
fn a_line_about_something_on_the_calendar_is_not_asked_about() {
    for (line, dated, is) in [
        (
            "> Hand in the lab 1 report on Feb 5.",
            &["Lab 1 report | 02-05 23:59"][..],
            "Lab 1 report",
        ),
        (
            "> Submit assignment 3 by Feb 5 at 11:59 pm",
            &["A3 - Sets | 02-05 23:59"],
            "A3 - Sets",
        ),
        (
            "> Midterms are on Feb 5 and Mar 9",
            &["*Midterm 1 | 02-05 19:00", "*Midterm 2 | 03-09 19:00"],
            "Midterm 1 + Midterm 2",
        ),
        (
            "> Assignment 3 is due Feb 5, or late until Feb 8",
            &["Assignment 3 | 02-05"],
            "Assignment 3",
        ),
        (
            "> Assignment 3 is posted Jan 29 and due Feb 5",
            &["Assignment 3 | 02-05"],
            "Assignment 3",
        ),
        ("> Quiz 2 in the week of Feb 8 to 12", &["Quiz 2 | 02-10"], "Quiz 2"),
        (
            "> The final exam is in the examination period, from April 9 to April 23",
            &["*Final Examination | 04-12 09:00"],
            "Final Examination",
        ),
    ] {
        assert_eq!(noted(line, dated), is, "{line}");
    }
    for (line, dated) in [
        ("> Hand in the lab 1 report on Feb 5.", &["Lab 1 report | 02-06"][..]),
        ("> Hand in the lab 1 report on Feb 5.", &["Lab 2 report | 02-05"]),
        ("> Quiz 3 and assignment 3 are due Feb 5", &["Quiz 3 | 02-05"]),
        (
            "> Assignment 3 is due Feb 5 at 5:00 pm",
            &["Assignment 3 | 02-05 23:59"],
        ),
        ("> Assignment 3 is due Feb 5 at 5:00 pm", &["Assignment 3 | 02-05"]),
        ("> Midterms are on Feb 5 and Mar 9", &["*Midterm | 02-05 19:00"]),
        ("> Hand everything in by Feb 5", &["Assignment 3 | 02-05"]),
        ("> Labs are due every Friday", &["Lab 1 | 02-05"]),
        (
            "> The final exam is in the examination period, from April 9 to April 23",
            &["*Midterm | 02-05 19:00"],
        ),
    ] {
        assert_eq!(noted(line, dated), "", "{line}");
    }
}

#[test]
fn an_extension_or_deletion_does_not_confuse_it() {
    let mut app = App::with_line(LINE);
    app.saved = merge(
        vec![from(Source::LearnDropbox, "Lab 1 report", Some("02-05 23:59"))],
        vec![],
    );
    let asked = |app: &App| app.view().into_iter().find_map(|e| e.need).unwrap().noted.is_empty();
    assert!(!asked(&app));
    app.act("Lab 1 report", Action::Extend(day("02-12")));
    assert!(!asked(&app), "the line still means the date before");
    app.act("Lab 1 report", Action::Delete);
    assert!(asked(&app), "nothing on the calendar has it now");
}

#[test]
fn what_is_noted_is_no_news() {
    let mut app = App::new(vec![
        learn("02-05"),
        from(Source::LearnDropbox, "Lab 2: Sensors", Some("02-06")),
    ]);
    let both = || {
        vec![
            learn("02-05"),
            from(Source::LearnDropbox, "Lab 2: Sensors", Some("02-06")),
            from(Source::Outline, "Lab 2", None),
        ]
    };
    assert_eq!(app.check(both()), Vec::<String>::new());
}
