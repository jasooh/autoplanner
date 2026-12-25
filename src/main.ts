import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  boxes, choiceNote, count, courseProblem, courseSummary, day, failure, generalNote, hours, isPast, notes, outlineChoice,
  suggestion, time, when,
  type About, type Choice, type CourseReport, type Failure, type Hidden, type Merged, type Semesters, type Shown,
  type Suggestion, type Term, type Trouble, type Unclear,
} from "./words";
import { courseMap, firstWeek } from "./map";

type Saved = {
  /** Null until the student has chosen one. */
  semester: Term | null;
  deadlines: Shown[];
  unclear: Unclear[];
  hidden: Hidden[];
  last_checked: string | null;
  crowdmark: boolean | null;
};
type Change =
  | { New: Merged }
  | { Moved: { from: Merged; to: Merged } }
  | { DateNeeded: Merged }
  | { Conflict: Merged }
  | { Seated: Merged };
type Checked = {
  name: string;
  changes: Change[];
  first: boolean;
  courses: CourseReport[];
  left_out: string[];
  problems: Trouble[];
  newer: Term | null;
  saved: Saved;
};

const app = document.querySelector<HTMLElement>("#app")!;
const toast = document.querySelector<HTMLElement>("#toast")!;
const DUO_HINT_AFTER = 3 * 60 * 1000;

let saved: Saved;
let last: Checked | null = null;
let busy = false;
/** A check that runs behind the list. */
let checking = false;
/** The first day on the map, if the student moved it. */
let mapStart: number | null = null;

type Child = Node | string | null | false;
function el<K extends keyof HTMLElementTagNameMap>(
  tag: K, className: string, ...children: Child[]
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  // Text from LEARN is only ever added as text, never as HTML.
  node.append(...children.filter((c) => c !== null && c !== false));
  return node;
}
const text = (words: string, className = "") => el("p", className, words);
function button(words: string, action: () => unknown, className = "") {
  const b = el("button", className, words);
  b.onclick = action;
  return b;
}
const show = (...children: Child[]) => {
  toast.hidden = true;
  app.replaceChildren(el("section", "page", ...children));
};

/** Moves the page to something, and points it out. */
function reveal(node: Element) {
  node.closest("details")?.setAttribute("open", "");
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  node.scrollIntoView({ behavior: still ? "auto" : "smooth", block: "center" });
  node.classList.remove("found");
  // Reading a size makes the browser notice, so that the highlight restarts.
  void (node as HTMLElement).offsetWidth;
  node.classList.add("found");
}

function connectScreen(message?: string) {
  const box = el("input", "");
  box.type = "checkbox";
  box.checked = saved.crowdmark ?? true;
  show(
    el("h1", "", "See all your deadlines in one place"),
    message ? text(message, "alert") : null,
    el(
      "ol", "steps",
      el("li", "", "Sign in on Waterloo's own page"),
      el("li", "", "Approve the Duo request on your phone"),
      el("li", "", "Pick your semester, and your deadlines are collected here"),
    ),
    el("label", "", box, " Also check Crowdmark"),
    button("Connect to LEARN", () =>
      run(async () => {
        await invoke("include_crowdmark", { include: box.checked });
        saved.crowdmark = box.checked;
        await connect();
      }),
      "main",
    ),
    text(
      "This app never sees your password. It only reads your courses. It can't submit or change anything.",
      "quiet",
    ),
  );
}

type Site = "learn" | "outline" | "crowdmark" | "odyssey";
const WAITING: Record<Site, { title: string; hint: string; skip: string }> = {
  learn: {
    title: "Finish signing in in the other window",
    hint: "This page moves on by itself.",
    skip: "Cancel",
  },
  outline: {
    title: "Now the course outline site",
    hint: "It uses the same Waterloo sign-in. Finish it in the other window if it asks. This page moves on by itself.",
    skip: "Skip course outlines",
  },
  crowdmark: {
    title: "Now sign in to Crowdmark",
    hint: "In the other window, press “Sign in with LEARN”. This page moves on by itself.",
    skip: "Skip Crowdmark",
  },
  odyssey: {
    title: "Last one: exam times and seats",
    hint: "They come from Odyssey, Waterloo's exam schedule. It uses the same Waterloo sign-in. Finish it in the other window if it asks. This page moves on by itself.",
    skip: "Skip exam seats",
  },
};
const STEPS: [Site, string][] = [
  ["learn", "LEARN"], ["outline", "Course outlines"], ["crowdmark", "Crowdmark"], ["odyssey", "Exam seats"],
];

/** How far the sign-in has come. */
function steps(site: Site) {
  const all = STEPS.filter(([s]) => s !== "crowdmark" || saved.crowdmark);
  const at = all.findIndex(([s]) => s === site);
  const items = all.map(([, name], i) => {
    const item = el("li", i < at ? "done" : i === at ? "now" : "later", name);
    if (i === at) item.setAttribute("aria-current", "step");
    return item;
  });
  return el("ol", "steps", ...items);
}

function waitingScreen(site: Site) {
  const words = WAITING[site];
  const hint = text(
    "Didn't get a Duo request? Open Duo Mobile on your phone, or choose another way to approve on Waterloo's page.",
    "quiet",
  );
  hint.hidden = true;
  const timer = setTimeout(() => (hint.hidden = false), DUO_HINT_AFTER);
  show(
    el("h1", "", words.title),
    text(words.hint),
    steps(site),
    button("Show the sign-in window", () => invoke("show_sign_in").catch(() => {}), "main"),
    button(words.skip, () => invoke("cancel_sign_in")),
    hint,
  );
  return () => clearTimeout(timer);
}

/** Resolves to false if the student closed the window. */
async function signIn(site: Site): Promise<boolean> {
  show(el("h1", "", "Opening the sign-in page..."), steps(site));
  // An earlier sign-in often still works, and then no window opens.
  let stop = () => {};
  const timer = setTimeout(() => (stop = waitingScreen(site)), 1500);
  try {
    return await invoke<boolean>("sign_in", { site });
  } finally {
    clearTimeout(timer);
    stop();
  }
}

/** Resolves to false if LEARN's window was closed. The other sites are extra.
 * Whatever happens there, LEARN is still checked, and the check reports the
 * state of the others. */
async function signInAll(): Promise<boolean> {
  if (!(await signIn("learn"))) return false;
  for (const [site] of STEPS.slice(1)) {
    if (site !== "crowdmark" || saved.crowdmark) await signIn(site).catch(() => false);
  }
  return true;
}

async function connect() {
  if (!(await signInAll())) return home("Sign-in wasn't finished. Nothing was changed.");
  if (saved.semester) await check();
  else await pickSemester();
}

async function changeSemester() {
  if (!(await signInAll())) return home("Sign-in wasn't finished. Nothing was changed.");
  await pickSemester();
}

async function pickSemester(replace = false) {
  show(el("h1", "", "Looking up your courses..."));
  semesterScreen(await invoke<Semesters>("semesters", { replace }));
}

function semesterScreen(found: Semesters) {
  const start = found.semesters.some((s) => s.term.code === saved.semester?.code)
    ? saved.semester!
    : found.suggested;
  const ticked = new Map<string, boolean>();
  const line = (c: Choice) => {
    const box = el("input", "");
    box.type = "checkbox";
    box.checked = ticked.get(c.id) ?? c.checked;
    box.onchange = () => ticked.set(c.id, box.checked);
    const note = choiceNote(c);
    const name = c.name === c.code || c.name.startsWith(`${c.code} -`) ? c.code : `${c.code} ${c.name}`;
    return el("label", "", box, ` ${name}`, note ? el("span", "quiet", ` (${note})`) : null);
  };

  const pick = el("select", "");
  for (const { term } of found.semesters) {
    const option = el("option", "", term.name);
    option.value = term.code;
    option.selected = term.code === start.code;
    pick.append(option);
  }
  const courses = el("fieldset", "");
  const fill = () => {
    const semester = found.semesters.find((s) => s.term.code === pick.value)!;
    courses.replaceChildren(
      el("legend", "", `Your ${semester.term.name} courses`),
      ...(semester.courses.length
        ? semester.courses.map(line)
        : [text("There are no courses for this semester yet.", "quiet")]),
    );
  };
  pick.onchange = fill;
  fill();

  show(
    el("h1", "", "Which semester?"),
    el("label", "", "Semester ", pick),
    found.outline_problem
      ? text(generalNote({ part: "Outline", problem: found.outline_problem }), "alert")
      : null,
    found.crowdmark_problem
      ? text(`${generalNote({ part: "Crowdmark", problem: found.crowdmark_problem })} These courses are from LEARN.`, "alert")
      : null,
    courses,
    found.other.length > 0 && el("fieldset", "", el("legend", "", "Other courses and pages"), ...found.other.map(line)),
    button("Get my deadlines", () =>
      run(async () => {
        const term = pick.value;
        const shown = [...found.semesters.find((s) => s.term.code === term)!.courses, ...found.other];
        const choices = Object.fromEntries(
          shown.filter((c) => ticked.has(c.id)).map((c) => [c.id, ticked.get(c.id)]),
        );
        last = null;
        mapStart = null;
        saved = await invoke<Saved>("choose_semester", { term, courses: choices });
        await check();
      }),
      "main",
    ),
    saved.semester && button("Cancel", () => home()),
  );
}

async function check() {
  const progress = el("ul", "steps");
  show(el("h1", "", "Checking your courses..."), progress);
  const stop = await listen<CourseReport>("course-checked", ({ payload: c }) => {
    progress.append(el("li", "done", courseSummary(c)));
  });
  try {
    last = await invoke<Checked>("check");
    saved = last.saved;
    listScreen();
  } finally {
    stop();
  }
}

/** Runs one thing at a time, and puts any failure into words. */
async function run(action: () => Promise<void>) {
  if (busy) return;
  busy = true;
  try {
    await action();
  } catch (error) {
    const f = error as Failure;
    if (f.reason === "DifferentStudent") differentStudent(f.detail);
    else if (f.reason === "Problem") home(failure(f.detail, "LEARN"));
    else if (f.reason === "NoSemester") home("Choose your semester first.");
    else if (f.reason === "Busy") home("A check is already running. Try again in a moment.");
    else home(`Something went wrong in the app: ${"detail" in f ? f.detail : String(error)}`);
  } finally {
    busy = false;
  }
}

function differentStudent(name: string) {
  show(
    el("h1", "", "This is a different LEARN account"),
    text(`You're signed in as ${name}, but the saved deadlines belong to someone else. Replace them?`),
    button("Replace saved deadlines", () => run(() => pickSemester(true)), "main"),
    button("Keep them", () =>
      run(async () => {
        await invoke("disconnect");
        home("Signed out. The saved deadlines were kept.");
      }),
    ),
  );
}

/** Saved deadlines are always shown, whatever went wrong. */
function home(message?: string) {
  if (saved.last_checked || saved.deadlines.length) listScreen(message);
  else connectScreen(message);
}

const same = (a: Merged, b: Merged) =>
  a.deadline.course === b.deadline.course && a.deadline.title === b.deadline.title;

function changeNote(m: Merged): string | null {
  if (!last || last.first) return null;
  for (const c of last.changes) {
    if ("New" in c && same(c.New, m)) return "New";
    if ("Seated" in c && same(c.Seated, m)) return "Room or seat updated";
    if ("Moved" in c && same(c.Moved.to, m)) {
      const from = c.Moved.from.deadline;
      return from.due_at ? `Changed from ${when(from.due_at, from.all_day)}` : "Now has a date";
    }
  }
  return null;
}

/** The form being filled in. Kept here so that redrawing the list, as when a
 * check finishes, doesn't lose what was typed. */
type Editing = {
  key: string;
  id: number | null;
  course: string;
  about: About;
  title: string;
  day: string;
  time: string;
};
let editing: Editing | null = null;
const keyOf = (course: string, about: About, id: number | null = null) => JSON.stringify([course, about, id]);

/** Changes the student's own dates, then says what happened, with a way back. */
async function change(command: string, args: object, said: string, undo?: () => unknown) {
  try {
    saved = await invoke<Saved>(command, args as Record<string, unknown>);
    editing = null;
    redraw();
    say(said, undo);
  } catch (error) {
    const f = error as Failure;
    say(
      f.reason === "BadDate"
        ? "That date isn't in or near this semester. Check the year."
        : `That couldn't be saved: ${"detail" in f ? f.detail : String(error)}`,
    );
  }
}

/** Draws the list again without moving the page. */
function redraw() {
  const open = new Set([...app.querySelectorAll("details[open] > summary")].map((s) => s.textContent));
  const at = window.scrollY;
  listScreen();
  for (const s of app.querySelectorAll("details > summary")) {
    if (open.has(s.textContent)) s.parentElement!.setAttribute("open", "");
  }
  window.scrollTo(0, at);
}

function say(words: string, undo?: () => unknown) {
  const close = button("Close", () => (toast.hidden = true));
  toast.replaceChildren(el("span", "", words), ...(undo ? [button("Undo", undo)] : []), close);
  toast.hidden = false;
}

function setDate(e: Omit<Editing, "key">) {
  const picked = { day: e.day, time: e.time || null };
  const before = new Set(saved.deadlines.map((d) => d.own));
  const undo = () => {
    const id = saved.deadlines.find((d) => d.own !== null && !before.has(d.own))?.own;
    if (id != null) change("remove_date", { id }, `Removed the date for “${e.title}”.`);
  };
  return change(
    "set_date",
    { id: e.id, course: e.course, about: e.about, title: e.title, ...picked },
    `${e.id === null ? "Added" : "Changed"} “${e.title}”: ${suggestion(picked)}${suggestion(picked).endsWith(".") ? "" : "."}`,
    e.id === null ? undo : undefined,
  );
}

function hide(item: Hidden) {
  const back = () => change("hide_item", { item, hide: false }, "It's back in the list.");
  return change("hide_item", { item, hide: true }, "Hidden. You can bring it back under “Hidden” at the bottom.", back);
}

/** Boxes for a name, a date and a time. */
function dateForm(e: Editing) {
  const box = (kind: "title" | "day" | "time", type: string) => {
    const input = el("input", "");
    input.type = type;
    input.value = e[kind];
    input.required = kind !== "time";
    input.oninput = () => (e[kind] = input.value);
    return input;
  };
  const date = box("day", "date");
  // Where the date box is only a text box.
  date.placeholder = "2026-10-05";
  const save = el("button", "main", "Save");
  const form = el(
    "form", "date-form",
    "Line" in e.about && el("label", "wide", "Name ", box("title", "text")),
    el("label", "", "Date ", date),
    el("label", "", "Time, if it has one ", box("time", "time")),
    el("div", "wide", save, button("Cancel", () => { editing = null; redraw(); })),
  );
  form.onsubmit = (event) => {
    event.preventDefault();
    if (e.title.trim()) setDate({ ...e, title: e.title.trim() });
  };
  // Inside a form, any other button would submit it too.
  form.querySelectorAll("button").forEach((b) => b !== save && (b.type = "button"));
  return form;
}

function edit(e: Omit<Editing, "key">) {
  editing = { ...e, key: keyOf(e.course, e.about, e.id) };
  redraw();
  app.querySelector<HTMLInputElement>(".date-form input")?.focus();
}

/** The suggested dates as buttons, and a way to enter another one. */
function datePicker(course: string, about: About, title: string, dates: Suggestion[], hideWords: string) {
  if (editing?.key === keyOf(course, about)) return dateForm(editing);
  const entry = { id: null, course, about, title };
  // Without a name, the form opens to ask for one.
  const pick = (s: Suggestion) =>
    button(suggestion(s), () => (title ? setDate : edit)({ ...entry, day: s.day, time: s.time ?? "" }));
  return el(
    "div", "dates",
    dates.length > 0 && text(title && "Line" in about ? `Add “${title}” on:` : "Is it due on one of these days?", "quiet"),
    ...dates.map(pick),
    button(dates.length ? "Another date" : "Add a date", () =>
      edit({ ...entry, day: "", time: "" }),
    ),
    button(hideWords, () => hide({ course, about, title: "Line" in about ? about.Line : title })),
  );
}

/** For a deadline whose date the student added. */
function ownDate(m: Shown) {
  const { course, title, due_at, all_day } = m.deadline;
  const id = m.own!;
  if (editing?.key === keyOf(course, m.about, id)) return dateForm(editing);
  const at = { id, course, about: m.about, title, ...boxes(due_at!, all_day) };
  const back = () => setDate({ ...at, id: null });
  return el(
    "div", "dates",
    el("span", "quiet", "You added this date. "),
    button("Change", () => edit(at)),
    button("Remove", () => change("remove_date", { id }, `Removed the date for “${title}”.`, back)),
  );
}

function replacedDate({ replaced, deadline }: Shown) {
  const { id, due_at, all_day } = replaced!;
  return el(
    "div", "dates",
    el("span", "alert", `This date has been published since. You had ${when(due_at, all_day)} `),
    button("OK", () => change("remove_date", { id }, `“${deadline.title}” now uses the published date.`)),
  );
}

/** Each course keeps its colour everywhere. */
function colours(): Map<string, number> {
  const all = [...saved.deadlines.map((m) => m.deadline.course), ...saved.unclear.map((u) => u.course)];
  return new Map([...new Set(all)].sort().map((course, i) => [course, (i % 7) + 1]));
}
const courseName = (course: string) => el("span", `course-name c${colours().get(course) ?? 0}`, course);

/** The room and seat, or how to find it. */
function seat({ sitting }: Merged["deadline"]) {
  if (!sitting) return null;
  const { room, seat, sequence, directions } = sitting;
  const facts = [["Room", room], ["Seat", seat], ["Sequence", sequence]].filter(([, value]) => value);
  return el(
    "div", "seat",
    facts.length > 0 && el("dl", "", ...facts.map(([name, value]) => el("div", "", el("dt", "", name), el("dd", "", value)))),
    directions.length > 0 && el("ol", "", ...directions.map((d) => el("li", "", d))),
    !seat && !directions.length &&
      text(`Your ${room ? "seat isn't" : "room and seat aren't"} posted yet. Seats usually appear 3 business days before.`, "quiet"),
  );
}

function row(m: Shown) {
  const d = m.deadline;
  const changed = changeNote(m);
  return el(
    "li", `c${colours().get(d.course) ?? 0}${d.sitting ? " exam" : ""}${d.due_at ? "" : " undated"}`,
    el("span", "title", d.title),
    el("span", "time", hours(d)),
    el("span", "note", courseName(d.course), changed && el("span", "changed", changed)),
    seat(d),
    ...notes(m).map((n) => el("span", "note quiet", n)),
    m.replaced && replacedDate(m),
    m.own !== null && ownDate(m),
    !d.due_at && datePicker(d.course, m.about, d.title, m.suggested, "Hide"),
  );
}

function unclearRow(u: Unclear) {
  const about = { Line: u.line };
  return el(
    "li", `c${colours().get(u.course) ?? 0} undated`,
    el("span", "title line", `“${u.line}”`),
    el("span", "note", courseName(u.course)),
    datePicker(u.course, about, u.title ?? "", u.suggested, "Not a deadline"),
  );
}

function listScreen(message?: string) {
  const now = new Date();
  const dated = saved.deadlines
    .filter((m) => m.deadline.due_at)
    .sort((a, b) => a.deadline.due_at!.localeCompare(b.deadline.due_at!));
  const coming = dated.filter((m) => !isPast(m, now));
  const past = dated.filter((m) => isPast(m, now)).reverse();
  // Something that closed long ago without a due date needs no attention.
  const undated = saved.deadlines.filter(
    ({ deadline: d }) => !d.due_at && !(d.closes_at && new Date(d.closes_at) < now),
  );

  const days = new Map<string, Shown[]>();
  for (const m of coming) {
    const key = day(m.deadline.due_at!);
    days.set(key, [...(days.get(key) ?? []), m]);
  }

  const all = last ? [...last.courses.flatMap((c) => c.problems), ...last.problems] : [];
  const signedOut = (part: Trouble["part"]) =>
    all.some((t) => t.part === part && t.problem === "SignedOut");
  const cutOff = (["Assignments", "Quizzes", "Calendar", "Content"] as const).some(signedOut);
  const messages = [
    message,
    cutOff && "LEARN signed you out before everything was checked. Sign in to finish.",
    ...(last?.courses.map(courseProblem) ?? []),
    ...(last?.problems.map(generalNote) ?? []),
    ...(last?.courses.map(outlineChoice) ?? []),
    last?.left_out.length &&
      `Not checked, because Crowdmark doesn't have ${last.left_out.length > 1 ? "them" : "it"}: ${last.left_out.join(", ")}. Press “Change semester or courses” to add ${last.left_out.length > 1 ? "them" : "it"}.`,
  ].filter((m) => !!m) as string[];
  const todo = undated.length + saved.unclear.length;
  const needed = el("h2", "", "Needs a date from you");
  const retry = (site: Site) => () =>
    run(async () => {
      await signIn(site);
      await check();
    });

  // Kept, so that a stop on the map can lead to its place in the list.
  const rows = new Map<Shown, HTMLElement>();
  const listed = (m: Shown) => {
    const item = row(m);
    rows.set(m, item);
    return item;
  };
  const pastRow = (m: Shown) => {
    const { course, title, due_at } = m.deadline;
    const item = el(
      "li", `c${colours().get(course) ?? 0}`,
      el("span", "title", title),
      el("span", "time", day(due_at!)),
      el("span", "note", courseName(course)),
      m.own !== null && ownDate(m),
    );
    rows.set(m, item);
    return item;
  };

  const map = () => {
    const courses = [...colours()].map(([code, colour]) => {
      const mine = <T,>(all: T[], of: (x: T) => string) => all.filter((x) => of(x) === code);
      return {
        code,
        colour,
        items: mine(dated, (m) => m.deadline.course),
        needed: mine(undated, (m) => m.deadline.course).length + mine(saved.unclear, (u) => u.course).length,
        unchecked: !!last?.courses.some((c) => c.course === code && c.problems.length > 0),
      };
    });
    return courseMap(courses, mapStart ?? firstWeek(dated, now), now, {
      pick: (m) => reveal(rows.get(m)!),
      move: (start) => { mapStart = start; redraw(); },
      dates: (code) => {
        const name = [...app.querySelectorAll(".undated .course-name")].find((n) => n.textContent === code);
        reveal(name?.closest("li") ?? needed);
      },
    });
  };

  const retries = [
    all.some((t) => t.part === "Outline" && ["SignedOut", "Refused"].includes(t.problem)) &&
      button("Sign in to the outline site", retry("outline"), "main"),
    signedOut("Crowdmark") && button("Sign in to Crowdmark", retry("crowdmark"), "main"),
    signedOut("Odyssey") && button("Sign in to Odyssey", retry("odyssey"), "main"),
  ];
  const checkButton = saved.semester || saved.last_checked
    ? button(saved.semester ? "Check for changes" : "Choose your semester", () => run(connect), "main")
    : button("Connect to LEARN", () => connectScreen(), "main");
  const semester = saved.semester && button("Change semester or courses", () => run(changeSemester));
  if (checking) for (const b of [checkButton, semester]) if (b) b.disabled = true;
  const status = checking
    ? "Checking for changes..."
    : saved.last_checked ? `Last checked ${when(saved.last_checked, false)}` : "LEARN hasn't been checked yet";

  toast.hidden = true;
  app.replaceChildren(
    el(
      "header", "bar",
      el(
        "div", "",
        el("h1", "", coming.length ? count(coming.length, "deadline") + " coming up" : "No deadlines coming up"),
        el("p", "", saved.semester ? `${saved.semester.name}. ${status}` : status),
      ),
      el("div", "actions", semester, checkButton),
    ),
    ...(messages.length || last?.newer
      ? [el(
          "section", "messages",
          ...messages.map((m) => text(m, "alert")),
          last?.newer
            ? text(`Your ${last.newer.name} courses are listed now. Press “Change semester or courses” to switch.`)
            : null,
          ...retries,
        )]
      : []),
    ...(dated.length ? [map()] : []),
    el(
      "div", "lists",
      last !== null && last.courses.length === 0 &&
        text("No courses are ticked for this semester. Press “Change semester or courses” to pick some."),
      todo > 0 &&
        el(
          "p", "todo",
          `${count(todo, "thing needs", "things need")} a date from you. `,
          button("Add dates", () => reveal(needed)),
        ),
      ...[...days].map(([name, items]) =>
        el("section", "day", el("h2", "", name), el("ul", "list", ...items.map(listed))),
      ),
      todo > 0 && needed,
      undated.length > 0 && text("No exact date was given for these. Suggested dates come from the outline."),
      undated.length > 0 && el("ul", "list", ...undated.map(listed)),
      saved.unclear.length > 0 && el("h2", "", "Also in your outlines"),
      saved.unclear.length > 0 &&
        text("These lines may be deadlines, but the app couldn't tell exactly what is due or when."),
      saved.unclear.length > 0 && el("ul", "list", ...saved.unclear.map(unclearRow)),
      last !== null && last.courses.length > 0 &&
        el(
          "details", "",
          el("summary", "", "What was checked"),
          el("ul", "", ...last.courses.map((c) => el("li", "", courseSummary(c)))),
        ),
      past.length > 0 &&
        el(
          "details", "",
          el("summary", "", `${count(past.length, "past deadline")}`),
          el("ul", "list", ...past.map(pastRow)),
        ),
      saved.hidden.length > 0 &&
        el(
          "details", "",
          el("summary", "", "Hidden"),
          el(
            "ul", "list",
            ...saved.hidden.map((item) =>
              el(
                "li", "",
                el("span", "title", item.title),
                button("Show again", () => change("hide_item", { item, hide: false }, "It's back in the list.")),
                el("span", "note quiet", item.course),
              ),
            ),
          ),
        ),
      settings(),
      import.meta.env.DEV && debug(),
    ),
  );
}

/** Only while developing. */
const debug = () =>
  el(
    "details", "",
    el("summary", "", "Debug"),
    text("Reads this semester's outlines again and opens a report on what happened to every line.", "quiet"),
    button("Debug outlines", () =>
      run(async () => {
        if (!(await signInAll())) return home("Sign-in wasn't finished, so there is no debug report.");
        show(el("h1", "", "Reading your outlines..."));
        const report = await invoke<string>("debug_outlines");
        home(`The debug report should be open in your browser. It is saved at ${report}`);
      }),
    ),
  );

function settings() {
  const crowdmark = el("input", "");
  crowdmark.type = "checkbox";
  crowdmark.checked = saved.crowdmark ?? false;
  crowdmark.onchange = () => {
    saved.crowdmark = crowdmark.checked;
    invoke("include_crowdmark", { include: crowdmark.checked });
  };
  return el(
    "details", "",
    el("summary", "", "Settings"),
    text("Changes apply the next time you check.", "quiet"),
    el("label", "", crowdmark, " Also check Crowdmark"),
    button("Sign out of every site", () =>
      run(async () => {
        await invoke("disconnect");
        last = null;
        home("Disconnected. Your saved deadlines are still here.");
      }),
    ),
  );
}

async function start() {
  try {
    saved = await invoke<Saved>("saved");
  } catch (error) {
    const f = error as Failure;
    show(
      el("h1", "", "Your saved deadlines couldn't be opened"),
      text("detail" in f ? f.detail : String(error)),
      button("Try again", start),
    );
    return;
  }
  home();
  if (!saved.last_checked || !saved.semester) return;
  // Look for changes quietly, without opening a window.
  await run(async () => {
    checking = true;
    redraw();
    try {
      last = await invoke<Checked>("check");
      saved = last.saved;
      checking = false;
      redraw();
    } catch (error) {
      checking = false;
      const f = error as Failure;
      if (f.reason === "Problem") listScreen(failure(f.detail, "LEARN"));
      else throw error;
    }
  });
}

start();
