//! The app without its window, for the tests of the frontend: they press the
//! real buttons, and everything they save goes through the real code. Only the
//! websites are made up. `npm test` starts it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

use serde_json::{json, Value};

use super::*;
use crate::types::{Deadline, Sitting, Source};

/// What the sites would say at the next check.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Sites {
    courses: Vec<String>,
    /// The full names of classes, by course.
    names: BTreeMap<String, String>,
    items: Vec<Item>,
    /// Lines of the outlines, by course.
    lines: BTreeMap<String, Vec<String>>,
    meetings: BTreeMap<String, Vec<Meeting>>,
    problems: Vec<Trouble>,
    /// Problems by course.
    failing: BTreeMap<String, Vec<Trouble>>,
    newer: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Item {
    source: String,
    course: String,
    title: String,
    when: Option<own::When>,
    closes: Option<own::When>,
    says: Option<String>,
    worth: Option<String>,
    test: bool,
    room: Option<String>,
    seat: Option<String>,
}

impl Item {
    fn deadline(&self) -> Deadline {
        let source: Source = serde_json::from_value(json!(self.source)).expect("a source");
        let term = Term::from_code("1271").unwrap();
        let at = |w: &own::When| own::At::read(w, term).expect("a date in the term");
        let when = self.when.as_ref().map(at);
        let sitting = Sitting {
            ends_at: when.and_then(|a| a.ends_at),
            room: self.room.clone(),
            seat: self.seat.clone(),
            ..Sitting::default()
        };
        Deadline {
            source,
            source_id: format!("{} {}", self.course, self.title),
            course: self.course.clone(),
            title: self.title.clone(),
            due_at: when.map(|a| a.due_at),
            all_day: when.is_some_and(|a| a.all_day),
            closes_at: self.closes.as_ref().map(|w| at(w).due_at),
            weight: self.worth.clone(),
            date_text: self.says.clone(),
            sitting: self.test.then_some(sitting),
        }
    }
}

struct Bench {
    folder: PathBuf,
    sites: Sites,
}

impl Bench {
    fn list(&self) -> CourseList {
        let listed = |code: &String| outline_site::Listed {
            codes: vec![code.clone()],
            title: self.sites.names.get(code).unwrap_or(code).clone(),
            term: Term::from_code("1271").unwrap(),
            path: None,
        };
        let unit = |(n, code): (usize, &String)| crate::learn::Course {
            org_unit_id: n as u64 + 1,
            code: code.clone(),
            name: format!("{code} - Winter 2027"),
            term: Term::from_code("1271"),
            when: crate::learn::When::Current,
        };
        CourseList {
            courses: courses::combine(
                self.sites.courses.iter().enumerate().map(unit).collect(),
                self.sites.courses.iter().map(listed).collect(),
            ),
            outline_problem: None,
            crowdmark_problem: None,
            listed_at: Utc::now(),
        }
    }

    fn check(&self, args: &Value) -> Result<Value, Failure> {
        let db = desk(&self.folder, false)?;
        let term = semester(&db)?.ok_or(Failure::NoSemester)?;
        let only = args["only"].as_str();
        let mut result = Check {
            deadlines: vec![],
            outlines: vec![],
            courses: vec![],
            hidden: vec![],
            read: vec![],
            list: self.list(),
            meetings: self.sites.meetings.clone(),
            problems: self.sites.problems.clone(),
            newer: self.sites.newer.as_deref().and_then(Term::from_code),
        };
        let reading: Vec<&String> = self
            .sites
            .courses
            .iter()
            .filter(|c| only.is_none_or(|o| o == *c))
            .collect();
        for course in &reading {
            let problems = self.sites.failing.get(*course).cloned().unwrap_or_default();
            let failed = |part: Part| problems.iter().any(|t| t.part == part);
            let (mut found, mut from_outline) = (0, 0);
            for item in self.sites.items.iter().filter(|i| i.course == **course) {
                let d = item.deadline();
                match d.source {
                    Source::Outline if !failed(Part::Outline) => {
                        from_outline += 1;
                        result.outlines.push(d)
                    }
                    Source::Crowdmark if !failed(Part::Crowdmark) => result.deadlines.push(d),
                    Source::LearnDropbox if !failed(Part::Assignments) => {
                        found += 1;
                        result.deadlines.push(d)
                    }
                    Source::Odyssey => result.deadlines.push(d),
                    _ => {}
                }
            }
            if problems.is_empty() {
                result.read.push(format!("1271 {course}"));
            }
            result.courses.push(CourseReport {
                course: course.to_string(),
                on_learn: courses::OnLearn::Open,
                found,
                outline: if failed(Part::Outline) {
                    OutlineState::Unknown
                } else {
                    OutlineState::Read {
                        found: from_outline,
                        undated: 0,
                    }
                },
                mentions: self.sites.lines.get(*course).cloned().unwrap_or_default(),
                problems,
            });
        }
        let with_crowdmark = store::setting(&db, CROWDMARK)?.as_deref() == Some("yes");
        let mut events = vec![json!(check::Progress::Listed {
            courses: reading.iter().map(|c| c.as_str()).collect(),
            crowdmark: with_crowdmark,
            failed: vec![]
        })];
        events.extend(
            result
                .courses
                .iter()
                .map(|report| json!(check::Progress::Course { report })),
        );
        for part in [Part::Calendar, Part::Content, Part::Odyssey] {
            events.push(json!(check::Progress::Rest {
                part,
                ok: !self.sites.problems.iter().any(|t| t.part == part)
            }));
        }
        let user = User {
            id: "1".into(),
            name: "Made Up".into(),
        };
        let checked = keep(&db, term, &user, result, only.is_none().then(Utc::now))?;
        Ok(json!({ "events": events, "checked": checked }))
    }

    fn run(&mut self, name: &str, args: &Value) -> Result<Value, Failure> {
        fn read<T: DeserializeOwned>(v: &Value) -> Result<T, Failure> {
            serde_json::from_value(v.clone()).map_err(|e| Failure::Internal(e.to_string()))
        }
        let db = |practice: &Value| desk(&self.folder, practice.as_bool().unwrap_or(false));
        Ok(match name {
            "bench_reset" => {
                let _ = std::fs::remove_dir_all(&self.folder);
                std::fs::create_dir_all(&self.folder).map_err(anyhow::Error::from)?;
                self.sites = Sites::default();
                Value::Null
            }
            "bench_sites" => {
                self.sites = read(args)?;
                Value::Null
            }
            "saved" => json!(read_saved(&db(&Value::Null)?)?),
            "change" => json!(change_one(
                &db(&args["practice"])?,
                &read::<String>(&args["id"])?,
                &read::<String>(&args["mark"])?,
                &read(&args["action"])?
            )?),
            "add" => json!(add_one(&db(&args["practice"])?, &read(&args["new"])?)?),
            "category" => json!(change_category(&db(&args["practice"])?, &read(&args["action"])?)?),
            "undo" => json!(undo_one(&db(&args["practice"])?, read(&args["what"])?)?),
            "choose_section" => {
                let db = db(&Value::Null)?;
                set_section(
                    &db,
                    &read::<String>(&args["course"])?,
                    &read::<String>(&args["kind"])?,
                    read(&args["section"])?,
                )?;
                json!(read_saved(&db)?)
            }
            "practise" => json!(practise_in(&self.folder, read(&args["start"])?)?),
            "include_crowdmark" => json!(store::set_setting(
                &db(&Value::Null)?,
                CROWDMARK,
                if read(&args["include"])? { "yes" } else { "no" }
            )?),
            "known_semesters" | "semesters" => {
                let db = db(&Value::Null)?;
                if name == "semesters" {
                    claim(
                        &db,
                        &User {
                            id: "1".into(),
                            name: "Made Up".into(),
                        },
                        false,
                    )?;
                    save_list(&db, &self.list())?;
                }
                let list: Option<CourseList> = json_setting(&db, COURSES)?;
                let choices = json_setting(&db, CHOICES)?;
                json!(list.map(|l| courses::semesters(&l, &choices, "2027-02-01T12:00:00Z".parse().unwrap())))
            }
            "choose_semester" => {
                let db = db(&Value::Null)?;
                choose(
                    &db,
                    Term::from_code(args["term"].as_str().unwrap_or_default()).ok_or(Failure::NoSemester)?,
                    read(&args["courses"])?,
                )?;
                json!(read_saved(&db)?)
            }
            "check" => self.check(args)?,
            _ => return Err(Failure::Internal(format!("the bench has no {name}"))),
        })
    }
}

fn answer(bench: &mut Bench, stream: &mut TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(&*stream);
    let (mut line, mut length) = (String::new(), 0);
    while reader.read_line(&mut line)? > 2 {
        if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().unwrap_or(0);
        }
        line.clear();
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
    let reply = match bench.run(asked["name"].as_str().unwrap_or_default(), &asked["args"]) {
        Ok(ok) => json!({ "ok": ok }),
        Err(e) => json!({ "error": e }),
    };
    stream.write_all(
        crate::test_server::response("200 OK", "Content-Type: application/json\r\n", &reply.to_string()).as_bytes(),
    )
}

/// Says where it listens, and answers until its input closes.
#[test]
#[ignore = "started by npm test"]
fn bench() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let folder = std::env::temp_dir().join(format!("autoplanner bench {}", std::process::id()));
    println!("\nbench on {}", listener.local_addr().unwrap().port());
    let gone = folder.clone();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut vec![]);
        let _ = std::fs::remove_dir_all(gone);
        std::process::exit(0);
    });
    let mut bench = Bench {
        folder,
        sites: Sites::default(),
    };
    for stream in listener.incoming() {
        let _ = answer(&mut bench, &mut stream.unwrap());
    }
}

/// Random semesters: sites move, drop and disagree about dates, checks fail,
/// and she extends, answers, deletes and undoes in between. Whatever the order,
/// what she decided stays, and no date a site gives goes by without a word.
mod random {
    use super::*;
    use std::collections::HashMap;

    /// The same numbers every time, so that a failure can be repeated.
    struct Dice(u64);
    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % sides as u64) as usize
        }
        fn one_in(&mut self, n: usize) -> bool {
            self.roll(n) == 0
        }
        fn when(&mut self) -> Value {
            let day = format!("2027-02-{:02}", 10 + self.roll(8));
            match self.roll(4) {
                0 => json!({ "day": day }),
                1 => json!({ "day": day, "time": "17:00" }),
                _ => json!({ "day": day, "time": "23:59" }),
            }
        }
    }

    const TITLES: [&str; 3] = ["Essay", "Lab report", "Reading log"];
    const SITES: [&str; 2] = ["LearnDropbox", "Outline"];
    type Dates = HashMap<(usize, usize), Option<Value>>;

    fn sites(dates: &Dates, fails: Option<&str>) -> Value {
        let items: Vec<Value> = dates.iter().map(|((t, s), when)| json!({ "source": SITES[*s], "course": "CS 136", "title": TITLES[*t], "when": when, "says": when.is_none().then_some("Week 6") })).collect();
        let failing = fails.map_or(
            json!({}),
            |part| json!({ "CS 136": [{ "part": part, "problem": "Down" }] }),
        );
        json!({ "courses": ["CS 136"], "items": items, "failing": failing })
    }
    fn same(a: &Value, b: &Value) -> bool {
        a["day"] == b["day"] && (a["time"] == b["time"] || a["time"].is_null() || b["time"].is_null())
    }
    fn of<'a>(entries: &'a [Value], title: &str) -> Vec<&'a Value> {
        entries.iter().filter(|e| e["title"] == title).collect()
    }

    fn brief(entries: &[&Value]) -> String {
        let facts = [
            "id", "when", "two", "open", "picked", "was", "ext", "ask", "clash", "gone", "done",
        ];
        entries
            .iter()
            .map(|e| facts.map(|f| format!("{f} {}", e[f])).join(", "))
            .collect::<Vec<_>>()
            .join("\n    ")
    }

    fn semester(seed: u64) {
        let folder = std::env::temp_dir().join(format!("autoplanner random {} {seed}", std::process::id()));
        let mut bench = Bench {
            folder: folder.clone(),
            sites: Sites::default(),
        };
        bench.run("bench_reset", &json!({})).ok().unwrap();
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut dates = Dates::new();
        for t in 0..3 {
            dates.insert((t, dice.roll(2)), Some(dice.when()));
        }
        let mut log: Vec<String> = vec![];
        let run = |bench: &mut Bench, name: &str, args: Value| bench.run(name, &args).map_err(|e| json!(e));
        let start = |bench: &mut Bench, dates: &Dates| {
            run(bench, "bench_sites", sites(dates, None)).unwrap();
            run(bench, "semesters", json!({ "replace": false })).unwrap();
            run(bench, "choose_semester", json!({ "term": "1271", "courses": {} })).unwrap();
            run(bench, "check", json!({ "missing": false, "only": null })).unwrap();
        };
        start(&mut bench, &dates);
        let entries = |bench: &mut Bench| {
            bench.run("saved", &json!({})).ok().unwrap()["entries"]
                .as_array()
                .unwrap()
                .clone()
        };
        // What she decided, and what the sites had said by then.
        let mut hers: HashMap<&str, Value> = HashMap::new();
        let mut seen: HashMap<&str, Vec<(usize, Value)>> = HashMap::new();
        let said = |dates: &Dates, t: usize| {
            dates
                .iter()
                .filter(|((x, _), w)| *x == t && w.is_some())
                .map(|((_, s), w)| (*s, w.clone().unwrap()))
                .collect::<Vec<_>>()
        };
        // What each site said last. It counts until the site says something else,
        // so that something taken down for a moment is not lost.
        let mut got = dates.clone();

        for _ in 0..25 {
            let before = entries(&mut bench);
            if dice.one_in(3) {
                for _ in 0..=dice.roll(2) {
                    let at = (dice.roll(3), dice.roll(2));
                    match dice.roll(6) {
                        0 => {
                            dates.remove(&at);
                        }
                        1 => {
                            dates.insert(at, None);
                        }
                        _ => {
                            let w = dice.when();
                            dates.insert(at, Some(w));
                        }
                    }
                }
                let fails = [None, None, None, Some("Assignments"), Some("Outline")][dice.roll(5)];
                log.push(format!("check {dates:?} without {fails:?}"));
                run(&mut bench, "bench_sites", sites(&dates, fails)).unwrap();
                let checked = run(&mut bench, "check", json!({ "missing": false, "only": null })).unwrap();
                let told = |e: &Value| {
                    checked["checked"]["news"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|n| n["id"] == e["id"])
                };
                let failed = fails.map(|f| usize::from(f == "Outline"));
                let fresh: Dates = dates
                    .iter()
                    .filter(|((_, s), _)| Some(*s) != failed)
                    .map(|(k, v)| (*k, v.clone()))
                    .collect();
                // An outline is one page, so what it no longer has is gone.
                if failed != Some(1) {
                    got.retain(|(_, s), _| *s != 1);
                }
                got.extend(fresh.clone());
                let after = entries(&mut bench);
                for (t, title) in TITLES.iter().enumerate() {
                    let now = of(&after, title);
                    let say = |what: &str| {
                        format!(
                            "seed {seed}, {title}: {what}\n{}\nhad {}\nhas {}",
                            log.join("\n"),
                            brief(&of(&before, title)),
                            brief(&now)
                        )
                    };
                    // Whatever is another date than before is told.
                    for e in &now {
                        let was = of(&before, title);
                        let news = !e["when"].is_null() && !was.iter().any(|b| b["when"] == e["when"]);
                        let asks =
                            !e["clash"].as_array().unwrap().is_empty() && !was.iter().any(|b| b["clash"] == e["clash"]);
                        assert!(
                            told(e) || !(news || asks),
                            "{}",
                            say("it changed, and the check doesn't say so")
                        );
                    }
                    // A check never says that something is or isn't done.
                    for e in &now {
                        let was = of(&before, title).into_iter().find(|b| b["id"] == e["id"]);
                        assert!(
                            was.is_none_or(|b| b["done"] == e["done"]),
                            "{}",
                            say("a check changed what is done")
                        );
                    }
                    if let Some(w) = hers.get(title) {
                        assert!(now.iter().any(|e| same(&e["when"], w)), "{}", say("her date is gone"));
                    }
                    for (s, w) in said(&fresh, t) {
                        // Another site saying what she had already seen is no news.
                        let known = seen.get(title).is_some_and(|all| {
                            let spoke = all.iter().any(|(x, _)| *x == s);
                            all.iter().any(|(x, y)| (*x == s || !spoke) && same(y, &w))
                        });
                        let shown = now.iter().any(|e| {
                            let among = |list: &Value| list.as_array().unwrap().iter().any(|x| same(&x["when"], &w));
                            same(&e["when"], &w) || among(&e["clash"]) || (among(&e["two"]) && e["open"] == true)
                        });
                        assert!(
                            known || shown,
                            "{}",
                            say(&format!("{} says {w}, and nothing tells her", SITES[s]))
                        );
                    }
                }
                continue;
            }

            // Every site may have taken everything down.
            if before.is_empty() {
                continue;
            }
            let e = before[dice.roll(before.len())].clone();
            let title = *TITLES.iter().find(|t| e["title"] == **t).expect("a known title");
            let t = TITLES.iter().position(|x| *x == title).unwrap();
            let day = format!("2027-02-{:02}", 10 + dice.roll(12));
            let action = match dice.roll(13) {
                0 | 1 => json!({ "extend": day }),
                2 | 3 => json!({ "ask": day }),
                4 => json!("approve"),
                5 => json!("refuse"),
                6 => json!("end_extension"),
                7 => json!("keep"),
                8 => json!({ "date": { "when": dice.when(), "settle": dice.one_in(2) } }),
                9 => json!("unanswer"),
                10 => json!("restore"),
                11 => json!({ "done": e["done"] == false }),
                _ => {
                    let all: Vec<&Value> = [&e["clash"], &e["two"]]
                        .into_iter()
                        .flat_map(|l| l.as_array().unwrap())
                        .collect();
                    if all.is_empty() {
                        continue;
                    }
                    let w = &all[dice.roll(all.len())]["when"];
                    json!({ "use": { "day": w["day"], "time": w["time"] } })
                }
            };
            // One she saw before a check is never taken, unless it isn't about the date.
            if action["done"].is_null() {
                let old = run(
                    &mut bench,
                    "change",
                    json!({ "id": e["id"], "mark": "old", "action": action, "practice": false }),
                );
                assert!(old.is_err(), "seed {seed}: an old answer was taken: {action}");
            }
            let done = run(
                &mut bench,
                "change",
                json!({ "id": e["id"], "mark": e["mark"], "action": action, "practice": false }),
            );
            let after = entries(&mut bench);
            let done = match done {
                Err(_) => {
                    assert_eq!(before, after, "seed {seed}: refused, but something changed: {action}");
                    continue;
                }
                Ok(done) => done,
            };
            log.push(format!("{title}: {action}"));
            let changed = after
                .iter()
                .find(|x| x["id"] == done["id"])
                .cloned()
                .unwrap_or(Value::Null);
            let say = |what: &str| {
                format!(
                    "seed {seed}, {title}: {what}\n{}\nhad {}\nhas {}",
                    log.join("\n"),
                    brief(&[&e]),
                    brief(&[&changed])
                )
            };
            // Nothing else moves.
            for x in before.iter().filter(|x| x["id"] != e["id"]) {
                assert!(after.contains(x), "{}", say("something else changed"));
            }
            let kind = action.as_object().map_or_else(
                || action.as_str().unwrap().to_owned(),
                |o| o.keys().next().unwrap().clone(),
            );
            match kind.as_str() {
                "extend" => assert_eq!(
                    (&changed["when"]["day"], &changed["when"]["time"]),
                    (&json!(day), &e["when"]["time"]),
                    "{}",
                    say("not extended")
                ),
                "done" => assert_eq!(
                    (&changed["when"], &changed["done"]),
                    (&e["when"], &action["done"]),
                    "{}",
                    say("not ticked, or the date moved")
                ),
                "ask" | "refuse" | "keep" => assert_eq!(changed["when"], e["when"], "{}", say("the date moved")),
                "approve" => assert_eq!(changed["when"]["day"], e["ask"]["day"], "{}", say("not approved")),
                "date" => assert!(
                    same(&changed["when"], &action["date"]["when"]),
                    "{}",
                    say("not her date")
                ),
                "use" => assert!(
                    same(&changed["when"], &action["use"]),
                    "{}",
                    say("not the one she used")
                ),
                _ => {}
            }
            // Undo gives back everything as it was.
            if dice.one_in(4) {
                run(&mut bench, "undo", json!({ "what": done["undo"], "practice": false })).unwrap();
                let back = entries(&mut bench);
                for x in &before {
                    assert!(
                        back.contains(x),
                        "{}\nafter undo {back:#?}",
                        say("undo is not what it was")
                    );
                }
                assert_eq!(back.len(), before.len());
                log.push("undone".into());
                continue;
            }
            match kind.as_str() {
                "extend" | "approve" | "keep" | "date" | "use" => {
                    // The date of the only site that gives one is not hers. It
                    // moves along with the site, and the check says so.
                    if changed["was"].is_null() && changed["ext"].is_null() && changed["picked"] == false {
                        hers.remove(title);
                    } else {
                        hers.insert(title, changed["when"].clone());
                    }
                    // With a question still open, nothing was decided about it.
                    if changed["clash"].as_array().unwrap().is_empty() {
                        let shown = e["two"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|x| (usize::from(x["from"] == "Outline"), x["when"].clone()));
                        seen.insert(title, said(&got, t).into_iter().chain(shown).collect());
                    }
                }
                "end_extension" | "unanswer" | "restore" => {
                    hers.remove(title);
                    if changed["was"].is_null() && changed["ext"].is_null() && changed["picked"] == false {
                        seen.remove(title);
                    }
                }
                _ => {}
            }
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn her_dates_are_safe_whatever_happens() {
        // Set AUTOPLANNER_SEED to repeat one, or AUTOPLANNER_RUNS to try more.
        let runs = std::env::var("AUTOPLANNER_RUNS").map_or(40, |n| n.parse().unwrap());
        if let Ok(seed) = std::env::var("AUTOPLANNER_SEED") {
            return semester(seed.parse().unwrap());
        }
        std::thread::scope(|s| {
            for k in 0..4 {
                s.spawn(move || (0..runs).for_each(|n| semester(n * 4 + k + 1)));
            }
        });
    }
}
