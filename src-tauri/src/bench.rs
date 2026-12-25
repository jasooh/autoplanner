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
        let sitting = Sitting { ends_at: when.and_then(|a| a.ends_at), room: self.room.clone(), seat: self.seat.clone(), ..Sitting::default() };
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
            title: code.clone(),
            term: Term::from_code("1271").unwrap(),
            path: None,
        };
        CourseList {
            courses: courses::combine(vec![], self.sites.courses.iter().map(listed).collect()),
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
        let reading: Vec<&String> = self.sites.courses.iter().filter(|c| only.is_none_or(|o| o == *c)).collect();
        for course in &reading {
            let problems = self.sites.failing.get(*course).cloned().unwrap_or_default();
            let failed = |part: Part| problems.iter().any(|t| t.part == part);
            let (mut found, mut from_outline) = (0, 0);
            for item in self.sites.items.iter().filter(|i| i.course == **course) {
                let d = item.deadline();
                match d.source {
                    Source::Outline if !failed(Part::Outline) => { from_outline += 1; result.outlines.push(d) }
                    Source::Crowdmark if !failed(Part::Crowdmark) => result.deadlines.push(d),
                    Source::LearnDropbox if !failed(Part::Assignments) => { found += 1; result.deadlines.push(d) }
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
                outline: if failed(Part::Outline) { OutlineState::Unknown } else { OutlineState::Read { found: from_outline, undated: 0 } },
                mentions: self.sites.lines.get(*course).cloned().unwrap_or_default(),
                problems,
            });
        }
        let with_crowdmark = store::setting(&db, CROWDMARK)?.as_deref() == Some("yes");
        let mut events = vec![json!(check::Progress::Listed { courses: reading.iter().map(|c| c.as_str()).collect(), crowdmark: with_crowdmark, failed: vec![] })];
        events.extend(result.courses.iter().map(|report| json!(check::Progress::Course { report })));
        for part in [Part::Calendar, Part::Content, Part::Odyssey] {
            events.push(json!(check::Progress::Rest { part, ok: !self.sites.problems.iter().any(|t| t.part == part) }));
        }
        let user = User { id: "1".into(), name: "Made Up".into() };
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
            "change" => json!(change_one(&db(&args["practice"])?, &read::<String>(&args["id"])?, &read::<String>(&args["mark"])?, &read(&args["action"])?)?),
            "add" => json!(add_one(&db(&args["practice"])?, &read(&args["new"])?)?),
            "undo" => json!(undo_one(&db(&args["practice"])?, read(&args["what"])?)?),
            "choose_section" => {
                let db = db(&Value::Null)?;
                set_section(&db, &read::<String>(&args["course"])?, &read::<String>(&args["kind"])?, read(&args["section"])?)?;
                json!(read_saved(&db)?)
            }
            "practise" => json!(practise_in(&self.folder, read(&args["start"])?)?),
            "include_crowdmark" => json!(store::set_setting(&db(&Value::Null)?, CROWDMARK, if read(&args["include"])? { "yes" } else { "no" })?),
            "known_semesters" | "semesters" => {
                let db = db(&Value::Null)?;
                if name == "semesters" {
                    claim(&db, &User { id: "1".into(), name: "Made Up".into() }, false)?;
                    save_list(&db, &self.list())?;
                }
                let list: Option<CourseList> = json_setting(&db, COURSES)?;
                let choices = json_setting(&db, CHOICES)?;
                json!(list.map(|l| courses::semesters(&l, &choices, "2027-02-01T12:00:00Z".parse().unwrap())))
            }
            "choose_semester" => {
                let db = db(&Value::Null)?;
                choose(&db, Term::from_code(args["term"].as_str().unwrap_or_default()).ok_or(Failure::NoSemester)?, read(&args["courses"])?)?;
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
    stream.write_all(crate::test_server::response("200 OK", "Content-Type: application/json\r\n", &reply.to_string()).as_bytes())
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
    let mut bench = Bench { folder, sites: Sites::default() };
    for stream in listener.incoming() {
        let _ = answer(&mut bench, &mut stream.unwrap());
    }
}
