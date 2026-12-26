// The pages before and around the planner: signing in the first time, and
// choosing the semester and classes. One thing at a time.
import { invoke } from "@tauri-apps/api/core";
import { compact, inWaterloo, dated as dayName, full, later, earlier, monthName, oclock } from "./days.ts";
import { html, put, type Html } from "./html.ts";
import { $, turn } from "./motion.ts";
import { checkAll, GETTING, idle, openBook, state } from "./checking.ts";
import { kindName, type Choice as Sections } from "./plan.ts";
import { draw, pickSection } from "./planner.ts";
import { cancelWindow, DUO_HINT, DUO_HINT_AFTER, showWindow, signInAll, sites, TODO } from "./signin.ts";
import { app, colour, dated, take } from "./state.ts";
import { kindOf, meets, sectionId, sectionPicker, tag, unsettled, waiting } from "./views.ts";
import { choiceNote, count, gaps, refused, why, type Choice, type Failure, type Semesters, type SiteName } from "./words.ts";

/** Saved deadlines older than this are checked again when they are opened. */
const FRESH_FOR = 24 * 60 * 60 * 1000;
const GIVES: Record<SiteName, string> = {
  LEARN: "Your assignments and quizzes",
  Outline: "The dates your instructors wrote",
  Crowdmark: "Work you hand in on Crowdmark",
  Odyssey: "Midterm and final exam times, rooms and seats",
};

let clicks: Record<string, () => unknown> = {};
let shown = "";
/** Shows a page. `name` tells a new page, which is turned to, from the same
 * one with something else on it. */
function show(name: string, body: Html, does: Record<string, () => unknown> = {}) {
  clicks = does;
  sectionClick = undefined;
  const change = () => put($("#setup .step:not(.leaving)"), body);
  const first = !document.body.classList.contains("setup") || !shown;
  document.body.classList.add("setup");
  $("#planner").hidden = true;
  $("#setup").hidden = false;
  $(".term").textContent = "Autoplanner";
  if (first || shown === name) change();
  else turn("#setup .step:not(.leaving)", change);
  shown = name;
  if (first) $("#scroll").scrollTo(0, 0);
}
$("#setup").onclick = ({ target }) => {
  const name = (target as HTMLElement).closest<HTMLElement>("[data-does]")?.dataset.does;
  if (name) void clicks[name]?.();
};
const does = (name: string, words: string, kind = "plain") => html`<button class="${kind}" data-does="${name}">${words}</button>`;

export function planner() {
  document.body.classList.remove("setup");
  shown = "";
  $("#setup").hidden = true;
  $("#planner").hidden = false;
  draw();
  idle();
}

let busy = false;
/** Runs one thing at a time, and says what went wrong. */
async function run(action: () => Promise<unknown>) {
  if (busy) return;
  busy = true;
  try {
    await action();
  } catch (error) {
    const f = error as Failure;
    if (f.reason === "DifferentStudent") different(f.detail);
    else home(f.reason === "Problem" ? why(f.detail, "LEARN") : refused(f));
  } finally {
    busy = false;
  }
}
/** Saved deadlines are always shown, whatever went wrong. */
function home(message?: string) {
  if (app.saved.semester && !message) return planner();
  if (!app.saved.semester) return welcome(message);
  show(
    "trouble",
    html`<h1>That didn't work</h1><p>${message}</p><p>Everything you have is still here.</p><div class="acts">${does("back", "Back to my planner", "check")}</div>`,
    { back: planner },
  );
}

/** The first page. One button does everything. */
export function welcome(message?: string) {
  show(
    "welcome",
    html`<h1>All your deadlines in one place</h1>
    ${message && html`<p class="wrong">${message}</p>`}
    <p>Press the button to collect your deadlines, test dates, rooms and seats.</p>
    <div class="acts">${does("start", "Get my deadlines", "check")}</div>
    <p class="quiet">You'll sign in on Waterloo's own page, and may need your phone to approve it. This app never sees your password. It only reads your classes, and can't submit or change anything.</p>`,
    {
      start: () =>
        run(async () => {
          if (app.saved.crowdmark === null) {
            await invoke("include_crowdmark", { include: true });
            app.saved.crowdmark = true;
          }
          if (await signIn()) await readSemesters();
          else welcome("Sign-in wasn't finished. Nothing was changed.");
        }),
    },
  );
}

/** One page per site: the same list every time, so only the step changes. */
async function signIn(): Promise<boolean> {
  const all = sites(!!app.saved.crowdmark),
    went = new Map<SiteName, boolean>();
  const page = (site: SiteName, help: Html, act = {}) =>
    show(
      `sign in ${site}`,
      html`<h1>${site}</h1><p>${GIVES[site]}</p>${help}
    <ol class="steps">${all.map((s) => html`<li class="${s === site ? "current" : went.has(s) ? "done" : ""}"${s === site ? html` aria-current="step"` : ""}><b>${s}</b><span>${went.has(s) ? (went.get(s) ? "Done" : "Skipped") : s === site ? "Now" : ""}</span></li>`)}</ol>`,
      act,
    );
  return signInAll(!!app.saved.crowdmark, {
    start: (s) => page(s, html`<p class="quiet">Opening ${s}</p>`),
    waiting: (s) => {
      const help = (hint: boolean) =>
        page(
          s,
          html`<p><strong>${TODO[s].todo}</strong> This page moves on by itself.</p>${hint && html`<p>${DUO_HINT}</p>`}
        <div class="acts">${does("window", "Show the sign-in window", "check")}${does("skip", TODO[s].skip)}</div>`,
          { window: showWindow, skip: cancelWindow },
        );
      help(false);
      const timer = setTimeout(() => help(true), DUO_HINT_AFTER);
      return () => clearTimeout(timer);
    },
    done: (s, ok) => {
      went.set(s, ok);
    },
  });
}

async function readSemesters(replace = false) {
  show("reading", html`<h1>Your classes</h1><p class="quiet">Looking them up</p>`);
  const found = await invoke<Semesters>("semesters", { replace });
  if (replace) take(await invoke("saved"));
  if (app.saved.semester) choose(found, true);
  else confirm(found);
}
const nameOf = (c: Choice) => (c.name === c.code || c.name.startsWith(`${c.code} -`) ? c.code : `${c.code} ${c.name}`);
const titleOf = (c: Choice) =>
  nameOf(c)
    .slice(c.code.length)
    .replace(/^[\s-]+/, "");
const problems = (f: Semesters) =>
  html`${f.outline_problem && html`<p class="wrong">${why(f.outline_problem, "Outline")}</p>`}${f.crowdmark_problem && html`<p class="wrong">${why(f.crowdmark_problem, "Crowdmark")}</p>`}`;

/** The first time, the app picks the semester and the classes, and asks only
 * whether they are right. */
function confirm(found: Semesters) {
  const { term, courses } = found.semesters.find((s) => s.term.code === found.suggested.code) ?? { term: found.suggested, courses: [] };
  const ticked = [...courses, ...found.other].filter((c) => c.checked);
  if (!ticked.length) return choose(found, true);
  // The same colours that they have from then on.
  const codes = [...new Set(ticked.map((c) => c.code))].sort();
  show(
    "confirm",
    html`<h1>Are these your ${term.name} classes?</h1><p>${months(term.code)}</p>${problems(found)}
    <ul class="classes">${ticked.map((c) => html`<li><span class="course c${codes.indexOf(c.code) % 8}">${c.code}</span><b>${titleOf(c)}</b>${choiceNote(c) && html`<small>${choiceNote(c)}</small>`}</li>`)}</ul>
    <div class="acts">${does("yes", "Yes, get my deadlines", "check")}${does("no", "No, change them")}</div>`,
    {
      yes: () => run(() => pick(term.code, {}, true)),
      no: () => choose(found, true),
    },
  );
}

/** "January to April 2027", of "1271". */
function months(code: string) {
  const year = 1900 + Math.floor(+code / 10),
    from = +code % 10,
    name = (m: number) => monthName(`${year}-${String(m).padStart(2, "0")}`);
  return `${name(from).split(" ")[0]} to ${name(from + 3)}`;
}

/** The first check of a semester. What only she knows is asked right after,
 * and then she sees what was found before her planner opens. */
async function firstCheck(signedIn = false) {
  const known = await invoke<Semesters | null>("known_semesters");
  const all = [
    ...(known?.semesters.flatMap((s) => (s.term.code === app.saved.semester!.code ? s.courses : [])) ?? []),
    ...(known?.other ?? []),
  ];
  show("first check", html`<div class="getting"><h1>Getting your ${app.saved.semester!.name} deadlines</h1>${GETTING}</div>`);
  const fine = await checkAll({ setup: new Map(all.map((c) => [c.code, titleOf(c)])), signedIn });
  const book = $(".checking");
  if (!document.body.classList.contains("setup") || shown !== "first check") return;
  if (!fine) {
    planner();
    if (book.childElementCount) openBook();
    return;
  }
  askSections(unsettled());
}
state.first = () => run(() => firstCheck());

/** One question to a page. A click is the answer. */
function askSections(all: Sections[]) {
  const [now, ...rest] = all;
  if (!now) return ready();
  const next = () => askSections(rest);
  show(
    sectionId(now),
    html`<h1>Which ${now.course} ${kindOf(now)} is yours?</h1>${sectionPicker(now)}
    <div class="acts">${does("later", now.chosen ? "Keep it" : "I don't know yet")}</div>`,
    { later: next },
  );
  sectionClick = async (d) => {
    await pickSection(d.of!, d.kind!, d.section!);
    next();
  };
}

/** Everything that was found, to look over once. */
function ready() {
  const { saved } = app,
    { reports, problems: trouble, unread, sections } = saved,
    all = dated(),
    missing = gaps(reports, trouble, unread);
  const days = saved.lessons.flatMap((l) => l.dates.flat()),
    first = days.reduce(earlier, days[0]),
    last = days.reduce(later, days[0]);
  const line = (name: string, body: Html | string) => html`<div><dt>${name}</dt><dd>${body}</dd></div>`;
  const card = (course: string) => {
    const lessons = saved.lessons.filter((l) => l.course === course),
      mine = all.filter((i) => i.course === course);
    const tests = mine.filter((i) => i.test),
      work = mine.filter((i) => !i.test),
      ahead = work.find((i) => !i.past && !i.done);
    const kinds = new Map<string, Set<string>>();
    for (const l of lessons) {
      const name = `${kindName(l.kind)} ${l.section}`,
        at = `${meets(l)}${l.room ? `, ${l.room}` : ""}`;
      kinds.set(name, (kinds.get(name) ?? new Set()).add(at));
    }
    const choices = sections.filter((c) => c.course === course);
    const change = (c: Sections, words: string) =>
      html`<button class="link" data-pick-section="${sectionId(c)}" aria-label="${words} ${kindOf(c)} of ${course}">${words}</button>`;
    return html`<li class="card${colour(course)}"><h2>${tag(course)}</h2><dl>
      ${[...kinds].map(([name, times]) => {
        const c = choices.find((x) => x.chosen && name === `${kindName(x.kind)} ${x.chosen}`);
        return line(name, html`${[...times].map((t) => html`<span>${t}</span> `)}${c && change(c, "Change")}`);
      })}
      ${choices.filter((c) => !c.chosen).map((c) => line(kindName(c.kind), html`Not picked yet ${change(c, "Pick")}`))}
      ${tests.map((i) => line(i.title, html`<span>${dayName(i.at!.day)}, ${i.at!.time ? compact(i.at!) : "no time given"}${i.room || i.seat ? `, ${i.room ? `Room ${i.room}` : "room not posted yet"}, ${i.seat ? `seat ${i.seat}` : "seat not posted yet"}` : ""}${i.open && html` <em>Two dates found</em>`}</span>`))}
      ${line("Work", work.length ? html`<details><summary>${count(work.length, "deadline")}, ${ahead ? `${work.length > 1 ? "next is " : ""}${ahead.title} on ${dayName(ahead.at!.day)}` : work.some((i) => i.done) ? "nothing left" : "all past"}</summary><ul>${work.map((i) => html`<li><span>${full(i.at!)}</span> <span>${i.title}${i.open && html` <em>Two dates found</em>`}</span></li>`)}</ul></details>` : "No deadlines posted yet")}
      ${missing.filter((g) => g.course === course).map((g) => line("Missing", g.text))}</dl></li>`;
  };
  const n = waiting();
  show(
    "ready",
    html`<h1>Here's your ${saved.semester!.name}</h1><p>${first ? `Classes run from ${dayName(first)} to ${dayName(last)}` : months(saved.semester!.code)}</p>
    <ul class="cards">${saved.courses.map(card)}</ul>
    ${missing.filter((g) => !g.course).map((g) => html`<p class="wrong">${g.text}</p>`)}
    ${n > 0 && html`<p>${n === 1 ? "One thing needs" : `${n} things need`} a date or an answer from you. ${n === 1 ? "It's" : "They're"} under Needs attention.</p>`}
    <div class="acts">${does("open", "Open my planner", "check")}${does("change", "Change my classes")}</div>`,
    {
      open: () => {
        planner();
        state.finished();
      },
      change: () => change(),
    },
  );
  sectionClick = (d) => {
    const c = sections.find((x) => sectionId(x) === d.pickSection);
    if (c) askSections([c]);
  };
}

async function pick(term: string, courses: Record<string, boolean>, signedIn: boolean) {
  const other = term !== app.saved.semester?.code;
  take(await invoke("choose_semester", { term, courses }));
  if (other) Object.assign(app, { week: "", month: "", chosen: undefined, at: undefined, sheet: undefined, newer: null, tab: "list" });
  if (!app.saved.last_checked && app.saved.unread.length) return firstCheck(signedIn);
  planner();
  if (app.saved.unread.length) void checkAll({ missing: true, signedIn });
  else if (!fresh()) void checkAll({ quiet: true });
}
export const fresh = () => !!app.saved.last_checked && Date.now() - Date.parse(app.saved.last_checked) < FRESH_FOR;

/** The class list is saved, so this needs no sign-in after the first time. */
export const change = () =>
  run(async () => {
    if (state.running) return;
    const known = await invoke<Semesters | null>("known_semesters");
    if (known) choose(known, false);
    else await again();
  });
async function again() {
  if (await signIn()) await readSemesters();
  else home("Sign-in wasn't finished. Nothing was changed.");
}

function choose(found: Semesters, signedIn: boolean) {
  const start = found.semesters.find((s) => s.term.code === app.saved.semester?.code)?.term ?? found.suggested;
  let term = start.code;
  const ticked: Record<string, boolean> = {};
  const box = (c: Choice) => {
    const note = choiceNote(c);
    return html`<label class="tick"><input type="checkbox" data-course="${c.id}"${(ticked[c.id] ?? c.checked) ? html` checked` : ""}> <span>${nameOf(c)}${note && html`<small>${note}</small>`}</span></label>`;
  };
  const read = inWaterloo(new Date(found.listed_at));
  const paint = () => {
    const { courses } = found.semesters.find((s) => s.term.code === term) ?? { courses: [] };
    const sections = term === app.saved.semester?.code ? app.saved.sections : [];
    show(
      "choose",
      html`<h1>Semester and classes</h1>
      <label class="wide">Semester<select>${found.semesters.map((s) => html`<option value="${s.term.code}"${s.term.code === term ? html` selected` : ""}>${s.term.name}</option>`)}</select></label>
      ${problems(found)}
      <fieldset><legend>Classes</legend>${courses.length ? courses.map(box) : html`<p class="quiet">There are none for this semester yet.</p>`}</fieldset>
      ${found.other.length > 0 && html`<fieldset><legend>Other pages in LEARN</legend>${found.other.map(box)}</fieldset>`}
      ${app.saved.semester && html`<fieldset><legend>Sites</legend><label class="tick"><input type="checkbox" data-crowdmark${app.saved.crowdmark ? html` checked` : ""}> <span>Crowdmark</span></label></fieldset>`}
      ${sections.map((c) => html`<fieldset><legend>${tag(c.course)} Which ${kindOf(c)} is yours?</legend>${sectionPicker(c)}</fieldset>`)}
      <div class="acts">${does("save", app.saved.semester ? "Save" : "Get my deadlines", "check")}${app.saved.semester && does("back", "Cancel")}</div>
      ${
        app.saved.semester &&
        html`<div class="more"><p class="quiet">Class list read ${dayName(read.day)}, ${oclock(read.minute)}</p>
        ${does("again", "Read the class list again", "link")}${does("out", "Sign out of every site", "link")}${import.meta.env.DEV && does("debug", "Debug outlines", "link")}</div>`
      }`,
      {
        save: () => run(() => pick(term, ticked, signedIn)),
        back: planner,
        again: () => run(again),
        out: () =>
          run(async () => {
            await invoke("disconnect");
            show(
              "out",
              html`<h1>Signed out</h1><p>Everything you have is still here.</p><div class="acts">${does("back", "Back to my planner", "check")}</div>`,
              { back: planner },
            );
          }),
        debug: () =>
          run(async () => {
            if (!(await signIn())) return home("Sign-in wasn't finished.");
            show("debug", html`<h1>Reading your outlines</h1>`);
            const report = await invoke<string>("debug_outlines");
            show(
              "report",
              html`<h1>The report is ready</h1><p>${report}</p><div class="acts">${does("back", "Back to my planner", "check")}</div>`,
              { back: planner },
            );
          }),
      },
    );
    sectionClick = async (d) => {
      await pickSection(d.of!, d.kind!, d.section!);
      paint();
    };
  };
  paint();
  $("#setup").onchange = ({ target }) => {
    const node = target as HTMLInputElement;
    if (node.localName === "select") {
      term = node.value;
      paint();
    } else if (node.dataset.course) ticked[node.dataset.course] = node.checked;
    else if ("crowdmark" in node.dataset) {
      app.saved.crowdmark = node.checked;
      void invoke("include_crowdmark", { include: node.checked });
    }
  };
}
let sectionClick: ((d: DOMStringMap) => unknown) | undefined;
$("#setup").addEventListener("click", ({ target }) => {
  const d = (target as HTMLElement).closest<HTMLElement>("[data-section], [data-pick-section]")?.dataset;
  if (d) void sectionClick?.(d);
});

function different(name: string) {
  show(
    "different",
    html`<h1>This is another LEARN account</h1>
    <p>You're signed in as ${name}, but this planner belongs to someone else. Replacing it deletes everything in it, also what was added and changed by hand.</p>
    <div class="acts">${does("keep", "Keep this planner", "check")}${does("replace", "Replace it")}</div>`,
    {
      keep: () =>
        run(async () => {
          await invoke("disconnect");
          planner();
        }),
      replace: () => run(() => readSemesters(true)),
    },
  );
}
state.different = different;
state.noSemester = () => welcome("Choose your semester first.");
