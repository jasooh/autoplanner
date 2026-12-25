//! A report on how each outline was read, to find out why a deadline is
//! missing. Only for developing: it saves whole outline pages, which hold
//! personal data, in `fixtures/private/`. Git ignores that folder.

use std::{fs, path::PathBuf};

use anyhow::Context;
use tauri::Url;

use crate::access::Access;
use crate::courses::Choices;
use crate::outline::{explain, in_words, Explained, Fate, OutlineProblem};
use crate::outline_site::{self, Listed};
use crate::term::Term;

/// Asks the outline site again, saves every page and the report, and gives
/// the report's place.
pub async fn outlines(
    access: &Access,
    base: &Url,
    term: Term,
    choices: &Choices,
) -> anyhow::Result<PathBuf> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/private/outline-debug");
    // Only files from an earlier report are here.
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir_all(&folder)?;

    let way = match access {
        Access::Direct(_) => "directly",
        Access::Window(_) => "through the signed-in window",
    };
    let mut html = format!("<p>Semester: <b>{}</b>. The site was asked {way}.</p>", escape(&term.name()));
    match outline_site::list(access, base).await {
        Err(problem) => {
            html += &format!("<p class=bad>The outline site didn't give its list of courses: {problem:?}</p>");
        }
        Ok(listed) => {
            html += &list(&listed, term, choices);
            for (n, course) in listed.iter().filter(|l| l.term == term).enumerate() {
                let name = course.codes.join(", ");
                html += &format!("<h2>{}</h2>", escape(&name));
                let Some(path) = &course.path else {
                    html += "<p class=bad>The site lists this course but gives no page for it.</p>";
                    continue;
                };
                match outline_site::page(access, base, path).await {
                    Err(problem) => {
                        html += &format!("<p class=bad>{} could not be opened: {problem:?}</p>", escape(path));
                    }
                    Ok(page) => {
                        let safe: String =
                            name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
                        let file = format!("{}-{safe}.html", n + 1);
                        fs::write(folder.join(&file), &page)?;
                        html += &format!(
                            "<p>Opened {}, {} characters. Saved as <code>{file}</code>.</p>",
                            escape(path),
                            page.len()
                        );
                        html += &describe(&explain(&page), term);
                    }
                }
            }
        }
    }
    let report = folder.join("report.html");
    fs::write(&report, format!("{HEAD}{html}")).context("could not save the report")?;
    Ok(report.canonicalize()?)
}

/// Opens a file the way a double-click would.
pub fn open(file: &std::path::Path) -> anyhow::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(file).spawn()?;
    Ok(())
}

const HEAD: &str = "<!doctype html><meta charset=utf-8><title>Outline debug report</title><style>
body{font:15px/1.5 system-ui;max-width:1000px;margin:2rem auto;padding:0 1rem;color:#1b1b1b;background:#fff}
td,th{text-align:left;vertical-align:top;padding:.25rem .6rem;border-bottom:1px solid #ddd}
table{border-collapse:collapse;width:100%}td:first-child{width:11rem}h2{margin-top:3rem}
.read{background:#d9f2dd}.shown{background:#fff2c4}.bad{background:#ffd6d2}.none{color:#666}
summary{cursor:pointer;margin:.6rem 0;font-weight:600}
</style><h1>Outline debug report</h1>
<p><span class=read>Green</span> became a deadline.
<span class=shown>Yellow</span> is shown under “Also in your outlines”.
<span class=bad>Red</span> has a date but was left out. Look here first.
Grey has no date the app knows.</p>";

fn list(listed: &[Listed], term: Term, choices: &Choices) -> String {
    let mut html = format!("<h2>Courses the outline site lists</h2><p>{} in all.</p><table>", listed.len());
    for l in listed {
        let unticked = |code: &String| choices.get(&format!("{} {code}", term.code())) == Some(&false);
        let note = if l.term != term {
            "Another semester, so it is not read"
        } else if l.codes.iter().any(unticked) {
            "This semester, but unticked in the app"
        } else if l.path.is_none() {
            "This semester, but there is no page to open"
        } else {
            "This semester"
        };
        let class = if note == "This semester" { "read" } else { "none" };
        html += &format!(
            "<tr class={class}><td>{}<td>{}<td>{}<td>{note}</tr>",
            escape(&l.codes.join(", ")),
            escape(&l.term.name()),
            escape(&l.title)
        );
    }
    html + "</table>"
}

fn describe(found: &Explained, term: Term) -> String {
    let mut html = String::new();
    match &found.outline {
        Err(OutlineProblem::NotAnOutline) => {
            html += "<p class=bad>This page has no course code or semester where an outline has them, \
                     so nothing in it was read.</p>";
        }
        Err(OutlineProblem::NoDates) => html += "<p class=bad>No marks table and no dates were found.</p>",
        Ok(o) => {
            if o.term != term.name() {
                html += &format!(
                    "<p class=bad>The page says {}, not {}, so the app does not use it.</p>",
                    escape(&o.term),
                    escape(&term.name())
                );
            }
            html += &format!("<h3>Deadlines found: {}</h3><ul>", o.items.len());
            for d in &o.items {
                let words = d.date_text.as_ref().map(|t| format!(" (the outline says “{t}”)"));
                html += &format!("<li>{}</li>", escape(&(in_words(d) + &words.unwrap_or_default())));
            }
            html += "</ul>";
        }
    }
    if !found.links.is_empty() {
        html += "<h3>Links that may hold more dates</h3><p>The app does not open these.</p><ul>";
        for link in &found.links {
            html += &format!("<li>{}</li>", escape(link));
        }
        html += "</ul>";
    }
    for part in &found.parts {
        let left_out = part.lines.iter().filter(|l| l.fate == Fate::DateIgnored).count();
        let note = if left_out > 0 { format!(", {left_out} left out with a date") } else { String::new() };
        let open = if left_out > 0 { " open" } else { "" };
        html += &format!(
            "<details{open}><summary>{}: {} lines{note}</summary><table>",
            escape(&part.name),
            part.lines.len()
        );
        for line in &part.lines {
            let (class, words) = match &line.fate {
                Fate::Read(items) => ("read", items.join("; ")),
                Fate::Shown => ("shown", "Shown as it is".into()),
                Fate::Covered => ("none", "Already in the list".into()),
                Fate::DateIgnored => ("bad", "Left out".into()),
                Fate::Ignored => ("none", String::new()),
            };
            html += &format!("<tr class={class}><td>{}<td>{}</tr>", escape(&words), escape(&line.text));
        }
        html += "</table></details>";
    }
    html
}

/// The outline's words must show as text, never run as a page.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<span class="outline-courses">SE 212</span><span class="outline-term">Fall 2026</span>
        <p>Quiz 1 Sept 18</p><p>Lab 2 is due in week 8.</p><p>Pick &lt;b&gt;a topic&lt;/b&gt; by Oct 2.</p>"#;

    #[test]
    fn the_report_says_what_happened_to_each_line() {
        let html = describe(&explain(PAGE), Term::from_code("1269").unwrap());
        assert!(html.contains("<tr class=read><td>Quiz 1: Fri Sep 18, 2026<td>Quiz 1 Sept 18</tr>"), "{html}");
        assert!(html.contains("<tr class=shown><td>Shown as it is<td>Lab 2 is due in week 8.</tr>"));
        assert!(html.contains("<tr class=bad><td>Left out<td>Pick &lt;b&gt;a topic&lt;/b&gt; by Oct 2.</tr>"));
        assert!(html.contains("1 left out with a date"));
    }

    /// Prints the lines with a date that were left out of real outlines, which
    /// must not be committed. See `real_outline` in `outline.rs`.
    #[test]
    #[ignore = "needs outlines saved in fixtures/private"]
    fn real_left_out() {
        let folder = std::env::var("OUTLINES").unwrap_or("../fixtures/private".into());
        for file in fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_none_or(|e| e != "html") {
                continue;
            }
            let found = explain(&fs::read_to_string(&path).unwrap());
            println!("\n{}\n  links: {:?}", path.display(), found.links);
            for part in &found.parts {
                for line in part.lines.iter().filter(|l| l.fate == Fate::DateIgnored) {
                    println!("  {}: {}", part.name, line.text);
                }
            }
        }
    }

    #[test]
    fn the_report_says_why_a_page_was_not_used() {
        let html = |page, code| describe(&explain(page), Term::from_code(code).unwrap());
        assert!(html(PAGE, "1271").contains("The page says Fall 2026, not Winter 2027"));
        assert!(html("<html>Sign in</html>", "1269").contains("nothing in it was read"));
    }
}
