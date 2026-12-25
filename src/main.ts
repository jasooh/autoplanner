import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  boxes, choiceNote, clock, count, courseProblem, courseSummary, day, facts, failure, generalNote, isPast, near, outlineChoice,
  shortDate, span, suggestion, upcoming, when,
  type About, type Choice, type CourseReport, type Failure, type Hidden, type Merged, type Semesters, type Shown,
  type Suggestion, type Term, type Trouble, type Unclear,
} from "./words";

type Saved = {
  /** Null until the student has chosen one. */
  semester: Term | null;
  deadlines: Shown[];
  unclear: Unclear[];
  hidden: Hidden[];
  last_checked: string | null;
  crowdmark: boolean | null;
  /** Ticked courses that were not read yet, or not completely. */
  unread: string[];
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
  problems: Trouble[];
  newer: Term | null;
  saved: Saved;
};

const app = document.querySelector<HTMLElement>("#app")!;
const toast = document.querySelector<HTMLElement>("#toast")!;
const DUO_HINT_AFTER = 3 * 60 * 1000;
/** Saved deadlines older than this are checked again when they are opened. */
const FRESH_FOR = 24 * 60 * 60 * 1000;

let saved: Saved;
let last: Checked | null = null;
let busy = false;
/** A check that runs behind the list. */
let checking = false;
/** What went wrong with the last thing she did. Stays until the next one. */
let notice: string | null = null;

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
function button(words: string, action: () => unknown) {
  const b = el("button", "", words);
  b.onclick = action;
  return b;
}
/** The one button on a page that moves things along. */
function mainButton(words: string, action: () => unknown) {
  const b = button(words, action);
  b.className = "main";
  return b;
}
function linkButton(words: string, action: () => unknown) {
  const b = button(words, action);
  b.className = "link";
  return b;
}
const show = (...children: Child[]) => {
  toast.hidden = true;
  app.className = "";
  app.ariaLive = "polite";
  app.replaceChildren(...children.filter((c) => c !== null && c !== false));
};

/** The first page. One button does everything. Crowdmark can be skipped on its
 * own page, or turned off in Settings later. */
function welcomeScreen(message?: string) {
  show(
    el("h1", "", saved.semester ? `No deadlines saved for ${saved.semester.name} yet` : "No terms recorded yet"),
    message ? text(message, "alert") : null,
    text("Press the button to collect all your deadlines, test dates, rooms and seats in one place."),
    mainButton("Get my deadlines", () =>
      run(async () => {
        if (saved.crowdmark === null) {
          await invoke("include_crowdmark", { include: true });
          saved.crowdmark = true;
        }
        await connect();
      }),
    ),
    text("You'll sign in with your Waterloo account, and may need your phone to approve it. The app goes through each site one at a time and tells you what to do."),
    text(
      "This app never sees your password. It only reads your courses. It can't submit or change anything.",
      "quiet",
    ),
  );
}

type Site = "learn" | "outline" | "crowdmark" | "odyssey";
type Step = Site | "courses";
const STEPS: Record<Step, { name: string; gives: string }> = {
  learn: { name: "LEARN", gives: "your assignments and quizzes" },
  outline: { name: "Course outlines", gives: "the dates your instructors wrote in the outline" },
  crowdmark: { name: "Crowdmark", gives: "work you hand in on Crowdmark" },
  odyssey: { name: "Odyssey", gives: "test times, rooms and seats" },
  courses: { name: "Your courses", gives: "a quick look to see that they're right" },
};
const WAITING: Record<Site, { todo: string; skip: string }> = {
  learn: { todo: "In the other window, sign in with your Waterloo account. Approve it on your phone if it asks.", skip: "Cancel" },
  outline: { todo: "If the other window asks, sign in the same way.", skip: "Skip course outlines" },
  crowdmark: { todo: "In the other window, press “Sign in with LEARN”.", skip: "Skip Crowdmark" },
  odyssey: { todo: "If the other window asks, sign in the same way.", skip: "Skip rooms and seats" },
};

/** The steps being gone through, and how the finished ones went. */
let steps: Step[] = [];
const finished = new Map<Step, boolean>();

/** One page per step: the same heading and list every time, so that only the
 * step changes. */
function stepScreen(step: Step, ...children: Child[]) {
  const state = (s: Step) =>
    s === step ? "now" : finished.has(s) ? (finished.get(s) ? "done" : "skipped") : "";
  show(
    el("h1", "", STEPS[step].name),
    ...children,
    steps.length > 1 &&
      el(
        "ol", "steps",
        ...steps.map((s) => {
          const item = el("li", state(s), STEPS[s].name, el("span", "quiet", `: ${state(s) || STEPS[s].gives}`));
          if (s === step) item.setAttribute("aria-current", "step");
          return item;
        }),
      ),
  );
}

function waitingScreen(site: Site) {
  const { todo, skip } = WAITING[site];
  const hint = text(
    "Didn't get a Duo request? Open Duo Mobile on your phone, or choose another way to approve on Waterloo's page.",
    "quiet",
  );
  hint.hidden = true;
  const timer = setTimeout(() => (hint.hidden = false), DUO_HINT_AFTER);
  stepScreen(
    site,
    text(`${todo} This page moves on by itself.`),
    mainButton("Show the sign-in window", () => invoke("show_sign_in").catch(() => {})),
    button(skip, () => invoke("cancel_sign_in")),
    hint,
  );
  return () => clearTimeout(timer);
}

/** Resolves to false if the student closed the window. */
async function signIn(site: Site): Promise<boolean> {
  stepScreen(site, text(`This step gets ${STEPS[site].gives}.`));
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
  const others: Site[] = saved.crowdmark ? ["outline", "crowdmark", "odyssey"] : ["outline", "odyssey"];
  steps = ["learn", ...others, ...(saved.semester ? [] : ["courses" as const])];
  finished.clear();
  if (!(await signIn("learn"))) return false;
  finished.set("learn", true);
  for (const site of others) finished.set(site, await signIn(site).catch(() => false));
  return true;
}
const NOT_SIGNED_IN = "Sign-in wasn't finished. Nothing was changed.";

async function connect() {
  if (!(await signInAll())) return home(NOT_SIGNED_IN);
  if (saved.semester) await check();
  else await readSemesters();
}

/** The course list is saved, so this needs no sign-in after the first time. */
async function changeSemester() {
  const known = await invoke<Semesters | null>("known_semesters");
  if (known) semesterScreen(known, false);
  else await refreshSemesters();
}

async function refreshSemesters() {
  if (!(await signInAll())) return home(NOT_SIGNED_IN);
  await readSemesters();
}

async function readSemesters(replace = false) {
  if (saved.semester) show(el("h1", "", "Looking up your courses..."));
  else stepScreen("courses", text("Looking up your courses..."));
  const found = await invoke<Semesters>("semesters", { replace });
  if (replace) saved = await invoke<Saved>("saved");
  if (saved.semester) semesterScreen(found, true);
  else confirmScreen(found);
}

const courseName = (c: Choice) =>
  c.name === c.code || c.name.startsWith(`${c.code} -`) ? c.code : `${c.code} ${c.name}`;
const listProblems = (found: Semesters) => [
  found.outline_problem && text(generalNote({ part: "Outline", problem: found.outline_problem }), "alert"),
  found.crowdmark_problem && text(generalNote({ part: "Crowdmark", problem: found.crowdmark_problem }), "alert"),
];

/** The first time, the app picks the term and the courses, and asks only
 * whether they are right. */
function confirmScreen(found: Semesters) {
  const { term, courses } = found.semesters.find((s) => s.term.code === found.suggested.code)!;
  const ticked = [...courses, ...found.other].filter((c) => c.checked);
  if (!ticked.length) return semesterScreen(found, true);
  stepScreen(
    "courses",
    text(`Are these your ${term.name} courses?`),
    ...listProblems(found),
    el("ul", "", ...ticked.map((c) => el("li", "", courseName(c)))),
    mainButton("Yes, get my deadlines", () => run(() => chooseSemester(term.code, {}, true))),
    button("No, change them", () => semesterScreen(found, true)),
  );
}

async function chooseSemester(term: string, courses: Record<string, boolean>, signedIn: boolean) {
  last = null;
  chosen = null;
  saved = await invoke<Saved>("choose_semester", { term, courses });
  await openSemester(signedIn);
}

/** Shows what is saved, and reads only the courses that are not. */
async function openSemester(signedIn: boolean) {
  if (saved.unread.length) {
    if (!signedIn && !(await signInAll())) {
      return home("Sign-in wasn't finished, so some courses are not here yet.");
    }
    return check(true);
  }
  if (saved.last_checked && Date.now() - Date.parse(saved.last_checked) < FRESH_FOR) listScreen();
  else await checkQuietly();
}

/** Looks for changes behind the list, without opening a window. */
async function checkQuietly() {
  checking = true;
  listScreen();
  try {
    last = await invoke<Checked>("check", { missing: false });
    saved = last.saved;
    checking = false;
    refresh();
  } catch (error) {
    checking = false;
    const f = error as Failure;
    if (f.reason === "Problem") home(failure(f.detail, "LEARN"));
    else throw error;
  }
}

/** `signedIn` if the list was read just now. */
function semesterScreen(found: Semesters, signedIn: boolean) {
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
    return el("label", "", box, ` ${courseName(c)}`, note ? el("span", "quiet", ` (${note})`) : null);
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
    ...listProblems(found),
    courses,
    found.other.length > 0 && el("fieldset", "", el("legend", "", "Other courses and pages"), ...found.other.map(line)),
    mainButton("Get my deadlines", () =>
      run(async () => {
        const term = pick.value;
        const shown = [...found.semesters.find((s) => s.term.code === term)!.courses, ...found.other];
        const changed = shown.filter((c) => ticked.has(c.id)).map((c) => [c.id, ticked.get(c.id)!]);
        await chooseSemester(term, Object.fromEntries(changed), signedIn);
      }),
    ),
    saved.semester && button("Cancel", () => home()),
    !signedIn && text(`Course list last read ${when(found.listed_at, false)}`, "quiet"),
    !signedIn && button("Read the course list again", () => run(refreshSemesters)),
  );
}

/** With `missing`, reads only the courses that are not saved yet. */
async function check(missing = false) {
  const progress = el("ul", "");
  show(
    el("h1", "", "Collecting your deadlines..."),
    text("This can take a minute. There's nothing you need to do."),
    progress,
  );
  const stop = await listen<CourseReport>("course-checked", ({ payload: c }) => {
    progress.append(el("li", "", courseSummary(c)));
  });
  try {
    last = await invoke<Checked>("check", { missing });
    saved = last.saved;
    listScreen();
  } finally {
    stop();
  }
}

/** Runs one thing at a time, and puts any failure into words. */
async function run(action: () => Promise<void>) {
  if (busy) {
    if (checking) say("Still checking for changes. Try again in a moment.");
    return;
  }
  busy = true;
  notice = null;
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
    button("Replace saved deadlines", () => run(() => readSemesters(true))),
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
  if (!saved.last_checked && !saved.deadlines.length) return welcomeScreen(message);
  if (message) notice = message;
  refresh();
}

/** Draws the list, unless that would lose a half-typed date. Then closing the
 * form draws it. */
function refresh() {
  if (!app.querySelector(".date-form")) return redraw();
  app.querySelector(".status")!.textContent = notice ? "The check didn't finish" : "Finished checking";
  app.querySelector<HTMLButtonElement>(".bar .main")!.disabled = false;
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
/** The key of the item whose details are open, or null for what's due next. */
let chosen: string | null = null;
/** Where it was in the list, to open its neighbour if it goes away. */
let chosenAt = 0;
const keyOf = (course: string, about: About, id: number | null = null) => JSON.stringify([course, about, id]);
const shownKey = (m: Shown) => keyOf(m.deadline.course, m.about, m.own);

/** Changes the student's own dates, then says what happened, with a way back. */
async function change(command: string, args: object, said: string, undo?: () => unknown) {
  try {
    const before = new Set(saved.deadlines.map((d) => d.own));
    saved = await invoke<Saved>(command, args as Record<string, unknown>);
    editing = null;
    // A date that was just added is shown where it is now.
    const added = saved.deadlines.find((d) => d.own !== null && !before.has(d.own));
    if (added) chosen = shownKey(added);
    redraw();
    focusChosen();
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

/** Draws the list again, and keeps the page, the focus and any message with
 * its Undo as they were. */
function redraw() {
  if (!app.classList.contains("board")) return listScreen();
  const open = new Set([...app.querySelectorAll("details[open] > summary")].map((s) => s.textContent));
  const said = !toast.hidden;
  const focused = document.activeElement as HTMLElement;
  const sameAsFocused = (b: HTMLElement) =>
    focused.dataset.key ? b.dataset.key === focused.dataset.key : b.textContent === focused.textContent;
  const lines = () => [...app.querySelectorAll<HTMLElement>(".item")];
  const at = window.scrollY;
  const first = lines().find((l) => l.getBoundingClientRect().top >= 0);
  const top = first?.getBoundingClientRect().top;
  listScreen();
  toast.hidden = !said;
  for (const s of app.querySelectorAll("details > summary")) {
    if (open.has(s.textContent)) s.parentElement!.setAttribute("open", "");
  }
  window.scrollTo(0, at);
  const now = at > 0 && lines().find((l) => l.dataset.key === first?.dataset.key);
  if (now) window.scrollBy(0, now.getBoundingClientRect().top - top!);
  if (focused.matches("button")) {
    [...app.querySelectorAll("button")].find(sameAsFocused)?.focus({ preventScroll: true });
  }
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
    el("div", "wide", save, button("Cancel", () => { editing = null; toast.hidden = true; redraw(); })),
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
    el(
      "div", "others",
      (dates.length ? linkButton : button)(dates.length ? "Another date" : "Add a date", () =>
        edit({ ...entry, day: "", time: "" }),
      ),
      linkButton(hideWords, () => hide({ course, about, title: "Line" in about ? about.Line : title })),
    ),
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

/** One line of the list, and what opens beside it. */
type Entry = {
  key: string;
  group: string;
  day: [string, string];
  title: string;
  about: string;
  /** Said in the colour of a warning. */
  alert?: string;
  time: string;
  detail: () => Child[];
};

function entry(m: Shown, now: Date): Entry {
  const d = m.deadline;
  const due = d.due_at ? upcoming(m, now) : null;
  const changed = changeNote(m);
  return {
    key: shownKey(m),
    group: due ? span(due.due_at, now) : "Needs a date from you",
    day: due ? [near(due.due_at, now), shortDate(due.due_at)] : ["No date", ""],
    title: d.title,
    about: [d.course, d.sitting && "test", changed?.toLowerCase()].filter((s) => !!s).join(", "),
    alert: d.due_at && m.other_date ? "Two dates" : undefined,
    time: due ? clock(due) : "",
    detail: () => [
      el("h2", "", d.title),
      el("p", "where", d.course),
      el(
        "dl", "",
        ...facts(m, m.own !== null, now).flatMap(([name, lines]) => [
          el("dt", "", name),
          el("dd", "", ...lines.map((line) => el("div", "", line))),
        ]),
      ),
      d.due_at && m.other_date && text("These dates don't match. Check with your instructor.", "alert"),
      d.due_at && d.all_day && (d.sitting || /\b(test|quiz|exam|midterm|final)\b/i.test(d.title)) &&
        text("Check the time with your instructor.", "alert"),
      changed && text(`${changed}.`),
      m.replaced && replacedDate(m),
      m.own !== null && ownDate(m),
      !d.due_at && text("No exact date was given."),
      !d.due_at && datePicker(d.course, m.about, d.title, m.suggested, "Hide"),
    ],
  };
}

function unclearEntry(u: Unclear): Entry {
  const about = { Line: u.line };
  return {
    key: keyOf(u.course, about),
    group: "Might be a deadline",
    day: ["Not sure", ""],
    title: u.title ?? `“${u.line}”`,
    about: u.course,
    time: "",
    detail: () => [
      el("h2", "", u.title ?? "Is this a deadline?"),
      el("p", "where", u.course),
      text(`The outline says “${u.line}”`),
      text("The app couldn't tell exactly what is due or when."),
      datePicker(u.course, about, u.title ?? "", u.suggested, "Not a deadline"),
    ],
  };
}

const narrow = matchMedia("(max-width: 760px)");
narrow.onchange = () => app.classList.contains("board") && redraw();

const chosenRow = () => app.querySelector<HTMLElement>('.item[aria-pressed="true"]');
const focusChosen = () => chosenRow()?.focus({ preventScroll: true });

/** Opens an item, and keeps its line where it was on the screen. */
function choose(key: string, line?: HTMLElement) {
  const before = line?.getBoundingClientRect().top;
  chosen = key;
  redraw();
  focusChosen();
  const after = chosenRow()?.getBoundingClientRect().top;
  if (before !== undefined && after !== undefined) window.scrollBy(0, after - before);
}

/** The list by week. In a narrow window the details open inside it. */
function groups(entries: Entry[], open: Entry | undefined) {
  const names = [...new Set(entries.map((e) => e.group))];
  return names.flatMap((name) => [
    el("h2", "", name),
    el(
      "ul", "items",
      ...entries.filter((e) => e.group === name).map((e) => {
        const line = el(
          "button", "item",
          el("span", "day", e.day[0], el("small", "", e.day[1])),
          el("span", "what", el("strong", "", e.title), el("small", "", e.about), e.alert ? el("small", "alert", e.alert) : null),
          el("span", "time", e.time),
        );
        line.ariaPressed = String(e === open);
        line.dataset.key = e.key;
        line.onclick = () => choose(e.key, line);
        return el("li", "", line, e === open && narrow.matches && el("div", "detail", ...e.detail()));
      }),
    ),
  ]);
}

function listScreen() {
  const now = new Date();
  const dated = saved.deadlines
    .filter((m) => m.deadline.due_at)
    .sort((a, b) => a.deadline.due_at!.localeCompare(b.deadline.due_at!));
  const coming = dated
    .filter((m) => !isPast(m, now))
    .sort((a, b) => upcoming(a, now).due_at.localeCompare(upcoming(b, now).due_at));
  const past = dated.filter((m) => isPast(m, now)).reverse();
  // Something that closed long ago without a due date needs no attention.
  const undated = saved.deadlines.filter(
    ({ deadline: d }) => !d.due_at && !(d.closes_at && new Date(d.closes_at) < now),
  );

  const entries = [...coming, ...undated].map((m) => entry(m, now)).concat(saved.unclear.map(unclearEntry));
  const at = chosen === null ? 0 : entries.findIndex((e) => e.key === chosen);
  const open: Entry | undefined = entries[at < 0 ? Math.min(chosenAt, entries.length - 1) : at];
  chosenAt = Math.max(0, entries.indexOf(open));

  const all = last ? [...last.courses.flatMap((c) => c.problems), ...last.problems] : [];
  const signedOut = (part: Trouble["part"]) =>
    all.some((t) => t.part === part && t.problem === "SignedOut");
  const cutOff = (["Assignments", "Quizzes", "Calendar", "Content"] as const).some(signedOut);
  const messages = [
    cutOff && "LEARN signed you out before everything was checked. Sign in to finish.",
    ...(last?.courses.map(courseProblem) ?? []),
    ...(last?.problems.map(generalNote) ?? []),
    ...(last?.courses.map(outlineChoice) ?? []),
    // After a check, its own messages say more.
    !last && saved.last_checked && saved.unread.length > 0 &&
      `Not read yet: ${saved.unread.join(", ")}. ${checking ? "The app is reading them now." : "Press “Check for changes”."}`,
  ].filter((m) => !!m) as string[];
  const todo = [
    undated.length > 0 && `${count(undated.length, "thing needs", "things need")} a date from you.`,
    saved.unclear.length > 0 && `${count(saved.unclear.length, "line", "lines")} in your outlines might be ${saved.unclear.length === 1 ? "a deadline" : "deadlines"}.`,
  ].filter((s) => s !== false).join(" ");
  const retry = (site: Site) => () =>
    run(async () => {
      steps = [site];
      await signIn(site);
      await check();
    });

  const placed = coming.filter((m) => m.deadline.sitting?.room || m.deadline.sitting?.directions.length).length;

  const signIns = [
    all.some((t) => t.part === "Outline" && ["SignedOut", "Refused"].includes(t.problem)) && button("Sign in to the outline site", retry("outline")),
    signedOut("Crowdmark") && button("Sign in to Crowdmark", retry("crowdmark")),
    signedOut("Odyssey") && button("Sign in to Odyssey", retry("odyssey")),
  ].filter((b) => b !== false);
  const start = saved.semester
    ? mainButton("Check for changes", () => run(connect))
    : saved.last_checked
      ? mainButton("Choose your semester", () => run(connect))
      : mainButton("Get my deadlines", () => welcomeScreen());
  start.disabled = checking;
  const status = el(
    "span", "status",
    (checking ? "Checking now... " : "") +
      (saved.last_checked ? `Last checked ${when(saved.last_checked, false)}` : "LEARN hasn't been checked yet"),
  );
  status.role = "status";

  // What's due next comes before anything that went wrong.
  const soonest = entries.filter((e) => coming.length > 0 && e.group === entries[0].group);
  const list = el(
    "section", "all",
    notice ? el("div", "warn", text(notice)) : null,
    // A long group would push the warnings out of sight.
    (messages.length > 0 || signIns.length > 0) && soonest.length > 3 &&
      el(
        "div", "warn",
        "Some things couldn't be checked. ",
        linkButton("See what", () => app.querySelector(".problems")!.scrollIntoView({ block: "center" })),
      ),
    last?.first
      ? text(
        `All done. ${placed ? `Rooms are posted for ${count(placed, "test")}. ` : ""}Open the app any time to see what's new.`,
        "good",
      )
      : null,
    ...groups(soonest, open),
    coming.length === 0 && el("h2", "", checking ? "Nothing saved is coming up" : "No deadlines coming up"),
    coming.length === 0 &&
      text(
        checking
          ? "The app is still checking for changes."
          : last?.courses.length ? "The app found nothing due. “What was checked” below shows where it looked." : "Press “Check for changes” to look again.",
      ),
    (messages.length > 0 || signIns.length > 0) && el("div", "warn problems", ...messages.map((m) => text(m)), ...signIns),
    last?.newer
      ? text(`Your ${last.newer.name} courses are listed now. Press “Change semester or courses” to switch.`, "good")
      : null,
    last !== null && last.courses.length === 0 &&
      text("No courses are ticked for this semester. Press “Change semester or courses” to pick some."),
    todo !== "" &&
      el(
        "p", "todo",
        `${todo} `,
        linkButton(undated.length ? "Add dates" : "Take a look", () => {
          choose(entries[coming.length].key);
          chosenRow()?.scrollIntoView({ block: "center" });
        }),
      ),
    ...groups(entries.filter((e) => !soonest.includes(e)), open),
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
        el(
          "ul", "list",
          ...past.map((m) =>
            el(
              "li", "",
              el("span", "quiet", m.deadline.course),
              el("span", "", m.deadline.title),
              el("span", "", day(m.deadline.due_at!)),
              m.own !== null && ownDate(m),
            ),
          ),
        ),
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
              el("span", "quiet", item.course),
              el("span", "", item.title),
              button("Show again", () => change("hide_item", { item, hide: false }, "It's back in the list.")),
            ),
          ),
        ),
      ),
    settings(),
    import.meta.env.DEV && debug(),
  );
  const pane = open && !narrow.matches && el("section", "detail", ...open.detail());
  if (pane) pane.ariaLive = "polite";
  show(
    el(
      "header", "bar",
      el("h1", "", saved.semester?.name ?? "Your deadlines"),
      saved.semester && linkButton("Change semester or courses", () => run(changeSemester)),
      status,
      start,
    ),
    el("div", pane ? "panes" : "panes single", list, pane || null),
  );
  app.className = "board";
  app.ariaLive = "off";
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
  await run(checkQuietly);
}

start();
