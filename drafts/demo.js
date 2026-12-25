// Invented deadlines, rooms and seats, and the few controls that the drafts
// share. The drafts pretend that today is Monday, October 5, 2026.
export const TODAY = "2026-10-05";
/** Fall is September to December. Nothing can be dated outside the term. */
export const TERM = { first: "2026-09-01", last: "2026-12-31" };
export const items = [
  { id: 1, day: "2026-10-05", time: "11:59 p.m.", course: "ENGL 119", title: "Speech outline", from: "LEARN", worth: "5%" },
  { id: 2, day: "2026-10-06", time: "6:00 p.m. to 7:10 p.m.", course: "SE 101", title: "Midterm 1", test: true, room: "QX 204", seat: "C-12", from: "Odyssey", worth: "20%" },
  { id: 3, day: "2026-10-07", time: "11:59 p.m.", course: "SE 101", title: "Assignment 3", from: "Crowdmark" },
  { id: 4, day: "2026-10-09", time: "2:30 p.m. to 3:10 p.m.", course: "STAT 230", title: "Quiz 1", test: true, room: "QX 118", from: "Odyssey", worth: "5%" },
  { id: 5, day: "2026-10-13", time: "9:00 p.m.", course: "CS 136", title: "Assignment 2", from: "LEARN", note: "LEARN says Tuesday, October 13. Outline says Friday, October 16.",
    two: [["LEARN", "2026-10-13"], ["Outline", "2026-10-16"]] },
  { id: 6, day: "2026-10-15", time: "11:59 p.m.", course: "STAT 230", title: "Assignment 2", from: "Crowdmark", worth: "4%" },
  { id: 7, day: "2026-10-21", time: "11:59 p.m.", course: "SE 101", title: "Assignment 4", from: "Crowdmark" },
  { id: 8, day: "2026-10-23", time: "11:59 p.m.", course: "EARTH 121", title: "Lab report 1", from: "Outline", worth: "10%" },
  { id: 9, day: "2026-12-16", time: "9:00 a.m. to 11:30 a.m.", course: "STAT 230", title: "Final exam", test: true, room: "Gym 9", seat: "F-31", from: "Odyssey", worth: "50%" },
];
/** More work, for trying a page with a full semester. */
export const busy = [
  ["2026-10-05", "5:00 p.m.", "CS 136", "Quiz 3", "LEARN", "1%"],
  ["2026-10-06", "11:59 p.m.", "STAT 230", "Tutorial 4", "Crowdmark", "1%"],
  ["2026-10-07", "9:00 p.m.", "CS 136", "Lab 4", "LEARN", "2%"],
  ["2026-10-07", "11:59 p.m.", "EARTH 121", "Reading quiz 4", "LEARN", "1%"],
  ["2026-10-08", "11:59 p.m.", "SE 101", "Reflection 2", "LEARN", "3%"],
  ["2026-10-08", "11:59 p.m.", "ENGL 119", "Peer review", "Outline", "5%"],
  ["2026-10-09", "11:59 p.m.", "CS 136", "Discussion post", "LEARN"],
  ["2026-10-14", "11:59 p.m.", "EARTH 121", "Reading quiz 5", "LEARN", "1%"],
  ["2026-10-15", "9:00 p.m.", "CS 136", "Lab 5", "LEARN", "2%"],
  ["2026-10-16", "11:59 p.m.", "SE 101", "Team contract", "LEARN", "5%"],
  ["2026-10-20", "11:59 p.m.", "STAT 230", "Tutorial 5", "Crowdmark", "1%"],
  ["2026-10-22", "9:00 p.m.", "CS 136", "Assignment 3", "LEARN", "4%"],
  ["2026-10-22", "11:59 p.m.", "ENGL 119", "Speech 1", "Outline", "15%"],
  ["2026-10-29", "11:59 p.m.", "STAT 230", "Assignment 3", "Crowdmark", "4%"],
  ["2026-11-20", "11:59 p.m.", "SE 101", "Design report", "Crowdmark", "20%"],
  ["2026-11-27", "11:59 p.m.", "ENGL 119", "Final essay", "Outline", "30%"],
].map(([day, time, course, title, from, worth], n) => ({ id: 20 + n, day, time, course, title, from, worth }));
/** Weekly classes, the way Outline lists them: days, times in minutes, room.
    Monday is 1. Like Outline's date ranges, they skip reading week. */
export const lessons = [
  ["CS 136", "Lecture", [2, 4], 600, 680, "QX 2012"],
  ["CS 136", "Tutorial", [3], 870, 920, "QX 1085"],
  ["EARTH 121", "Lecture", [2, 4], 870, 950, "QX 0142"],
  ["EARTH 121", "Lab", [5], 510, 620, "QX 1310"],
  ["ENGL 119", "Lecture", [1, 3], 600, 680, "QX 3410"],
  ["SE 101", "Lecture", [2, 4], 780, 860, "QX 3353"],
  ["SE 101", "Seminar", [1], 900, 950, "QX 3353"],
  ["STAT 230", "Lecture", [1, 3, 5], 810, 860, "QX 0350"],
].map(([course, kind, on, from, to, room]) => ({ course, kind, on, from, to, room }));
export const lessonsOn = (day) => day < "2026-09-09" || day > "2026-12-08" || (day > "2026-10-09" && day < "2026-10-19") ? []
  : lessons.filter((l) => l.on.includes(at(day).getDay())).map((l) => ({ ...l, day, id: `${l.course} ${day} ${l.from}` })).sort((a, b) => a.from - b.from);
const essay = { id: 10, time: "Any time", course: "ENGL 119", title: "Essay draft", from: "you" };

const at = (day) => new Date(day + "T12:00");
export const days = (day) => Math.round((at(day) - at(TODAY)) / 864e5);
export const plus = (n) => { const d = at(TODAY); d.setDate(d.getDate() + n); return d.toISOString().slice(0, 10); };
export const weekday = (day, style = "long") => at(day).toLocaleDateString("en-CA", { weekday: style });
export const date = (day) => at(day).toLocaleDateString("en-US", { month: "short", day: "numeric" });
export const near = (day) => ["Today", "Tomorrow"][days(day)] ?? weekday(day);
export const place = (i) => !i.test ? "" : i.seat ? `Room ${i.room}, seat ${i.seat}` : `Room ${i.room}. Your seat isn't posted yet.`;
export const sorted = () => [...items].sort((a, b) => a.day.localeCompare(b.day));

/** The part that asks her for a date. `redraw` shows the new item. `choose`
    opens a date picker of the page's own. */
export function asks(node, redraw, choose, colour = () => "") {
  const added = items.find((i) => i.id === 10);
  node.innerHTML = `
    <h2>${added ? "Nothing else needs a date" : "One thing needs a date from you"}</h2>
    <ul class="asks"><li><span class="course${colour(essay)}">ENGL 119</span> <strong>Essay draft</strong>
      <p class="quiet">${added ? `You picked ${weekday(added.day)}, ${date(added.day)}.` : "Outline only says “Week 6, Oct 13-16”. Which day is it due?"}</p>
      <div class="choices">${added ? "<button data-undo>Undo</button>"
        : ["2026-10-13", "2026-10-14", "2026-10-15", "2026-10-16"].map((d) => `<button data-day="${d}">${weekday(d, "short")}, ${date(d)}</button>`).join("")
          + `<input type="date" aria-label="Another date" min="${TODAY}" hidden><button class="link" data-other>Another date</button>`}
      </div></li></ul>`;
  const again = () => { redraw(); asks(node, redraw, choose, colour); node.querySelector("button").focus({ preventScroll: true }); };
  const pick = (day) => { items.push({ ...essay, day }); again(); };
  node.onclick = ({ target }) => {
    if (target.dataset.day) pick(target.dataset.day);
    else if ("undo" in target.dataset) { items.splice(items.findIndex((i) => i.id === 10), 1); again(); }
    else if ("other" in target.dataset && choose) choose(target, null, pick);
    else if ("other" in target.dataset) {
      const box = node.querySelector("input");
      box.hidden = false; target.hidden = true; box.focus();
      box.onchange = () => box.value >= TODAY && pick(box.value);
    }
  };
}

/** The top line, and the strip for switching between the drafts. */
export function frame(current) {
  document.querySelector(".bar").innerHTML = `
    <h1>Fall 2026</h1><button class="link">Change term or courses</button>
    <span class="quiet" role="status">Last checked today at 8:40 a.m.</span><button class="main">Check for changes</button>`;
  const [, check] = document.querySelectorAll(".bar button");
  const status = document.querySelector(".bar [role=status]");
  check.onclick = () => {
    check.disabled = true; status.textContent = "Checking...";
    setTimeout(() => { check.disabled = false; status.textContent = "Checked just now. Nothing changed."; }, 1400);
  };
  const names = [["forecast", "1. Forecast"], ["week", "2. Week planner"], ["list", "3. List and details"]];
  document.body.insertAdjacentHTML("beforeend", `<nav class="drafts" aria-label="Drafts"><span>Drafts with invented data:</span>${
    names.map(([f, n]) => `<a href="${f}.html"${f === current ? ' aria-current="page"' : ""}>${n}</a>`).join("")}</nav>`);
}
