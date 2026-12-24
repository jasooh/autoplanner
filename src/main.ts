import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  count, courseNote, day, failure, generalNote, isPast, notes, outlineFailure, time, when,
  type CourseChoice, type CourseReport, type Failure, type Merged, type Trouble,
} from "./words";

type Saved = { deadlines: Merged[]; last_checked: string | null; crowdmark: boolean | null };
type Change =
  | { New: Merged }
  | { Moved: { from: Merged; to: Merged } }
  | { DateNeeded: Merged }
  | { Conflict: Merged };
type Checked = {
  name: string;
  changes: Change[];
  first: boolean;
  courses: CourseReport[];
  choices: CourseChoice[];
  problems: Trouble[];
  saved: Saved;
};

type AddedOutline = { course: string; term: string; found: number; saved: Saved };

const app = document.querySelector<HTMLElement>("#app")!;
const DUO_HINT_AFTER = 3 * 60 * 1000;

let saved: Saved;
let last: Checked | null = null;
let busy = false;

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
const show = (...children: Child[]) =>
  app.replaceChildren(...children.filter((c) => c !== null && c !== false));

function connectScreen(message?: string) {
  const box = el("input", "");
  box.type = "checkbox";
  box.checked = saved.crowdmark ?? true;
  show(
    el("h1", "", "See all your deadlines in one place"),
    message ? text(message, "alert") : null,
    el(
      "ol", "",
      el("li", "", "Sign in on Waterloo's own page"),
      el("li", "", "Approve the Duo request on your phone"),
      el("li", "", "Your deadlines are collected here"),
    ),
    el("label", "", box, " Also check Crowdmark"),
    button("Connect to LEARN", () =>
      run(async () => {
        await invoke("include_crowdmark", { include: box.checked });
        saved.crowdmark = box.checked;
        await connect();
      }),
    ),
    text(
      "This app never sees your password. It only reads your courses. It can't submit or change anything.",
      "quiet",
    ),
    outlineButton(),
  );
}

/** Reads outline pages the student has saved. */
function outlineButton() {
  const files = el("input", "");
  files.type = "file";
  files.accept = ".html,.htm";
  files.multiple = true;
  files.hidden = true;
  files.onchange = () =>
    run(async () => {
      const results: string[] = [];
      for (const file of files.files ?? []) {
        try {
          const added = await invoke<AddedOutline>("add_outline", { html: await file.text() });
          saved = added.saved;
          results.push(`${added.course} (${added.term}): ${count(added.found, "item")} read from the outline.`);
        } catch (error) {
          results.push(outlineFailure(file.name, error as Failure));
        }
      }
      if (results.length) home(results.join(" "));
    });
  return el("span", "", files, button("Add a course outline", () => files.click()));
}

function waitingScreen(crowdmark: boolean) {
  const hint = text(
    "Didn't get a Duo request? Open Duo Mobile on your phone, or choose another way to approve on Waterloo's page.",
    "quiet",
  );
  hint.hidden = true;
  const timer = setTimeout(() => (hint.hidden = false), DUO_HINT_AFTER);
  show(
    el("h1", "", crowdmark ? "Now sign in to Crowdmark" : "Finish signing in in the other window"),
    crowdmark
      ? text("In the other window, press “Sign in with LEARN”. This page moves on by itself.")
      : text("This page moves on by itself."),
    button("Show the sign-in window", () => invoke("show_sign_in").catch(() => {})),
    button(crowdmark ? "Skip Crowdmark" : "Cancel", () => invoke("cancel_sign_in")),
    hint,
  );
  return () => clearTimeout(timer);
}

/** Resolves to false if the student closed the window. */
async function signIn(site: "learn" | "crowdmark"): Promise<boolean> {
  show(el("h1", "", "Opening the sign-in page..."));
  // An earlier sign-in often still works, and then no window opens.
  let stop = () => {};
  const timer = setTimeout(() => (stop = waitingScreen(site === "crowdmark")), 1500);
  try {
    return await invoke<boolean>("sign_in", { site });
  } finally {
    clearTimeout(timer);
    stop();
  }
}

async function connect() {
  if (!(await signIn("learn"))) return home("Sign-in wasn't finished. Nothing was changed.");
  // Crowdmark is extra. Whatever happens there, LEARN is still checked, and
  // the check reports Crowdmark's state.
  if (saved.crowdmark) await signIn("crowdmark").catch(() => false);
  await check();
}

async function check(replace = false) {
  const progress = el("ul", "");
  show(el("h1", "", "Checking your courses..."), progress);
  const stop = await listen<CourseReport>("course-checked", ({ payload: c }) => {
    progress.append(el("li", "", courseNote(c) ?? `${c.course}: ${count(c.found, "item")}`));
  });
  try {
    last = await invoke<Checked>("check", { replace });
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
    else if (f.reason === "Busy") home("A check is already running. Try again in a moment.");
    else home(`Something went wrong in the app: ${f.detail ?? String(error)}`);
  } finally {
    busy = false;
  }
}

function differentStudent(name: string) {
  show(
    el("h1", "", "This is a different LEARN account"),
    text(`You're signed in as ${name}, but the saved deadlines belong to someone else. Replace them?`),
    button("Replace saved deadlines", () => run(() => check(true))),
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
    if ("Moved" in c && same(c.Moved.to, m)) {
      const from = c.Moved.from.deadline;
      return from.due_at ? `Changed from ${when(from.due_at, from.all_day)}` : "Now has a date";
    }
  }
  return null;
}

function row(m: Merged) {
  const d = m.deadline;
  const extra = [changeNote(m), ...notes(m)].filter((n) => n !== null);
  return el(
    "li", "",
    el("span", "quiet", d.course),
    el("span", "", d.title),
    el("span", "", d.due_at ? (d.all_day ? "Any time" : time(d.due_at)) : ""),
    ...extra.map((n) => el("span", "note quiet", n)),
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

  const days = new Map<string, Merged[]>();
  for (const m of coming) {
    const key = day(m.deadline.due_at!);
    days.set(key, [...(days.get(key) ?? []), m]);
  }

  const all = last ? [...last.courses.flatMap((c) => c.problems), ...last.problems] : [];
  const cutOff = all.find((t) => t.part !== "Crowdmark" && t.problem === "SignedOut");
  const crowdmarkOut = all.some((t) => t.part === "Crowdmark" && t.problem === "SignedOut");
  const messages = [
    message,
    cutOff && "LEARN signed you out before everything was checked. Sign in to finish.",
    ...(last?.courses.filter((c) => c.problems.length).map(courseNote) ?? []),
    ...(last?.problems.map(generalNote) ?? []),
  ].filter((m) => !!m) as string[];
  const empty = last?.courses.filter((c) => !c.problems.length && !c.found).map(courseNote) ?? [];

  show(
    el("h1", "", coming.length ? count(coming.length, "deadline") + " coming up" : "No deadlines coming up"),
    text(
      saved.last_checked ? `Last checked ${when(saved.last_checked, false)}` : "LEARN hasn't been checked yet.",
      "quiet",
    ),
    ...messages.map((m) => text(m, "alert")),
    saved.last_checked
      ? button("Check for changes", () => run(connect))
      : button("Connect to LEARN", () => connectScreen()),
    outlineButton(),
    crowdmarkOut &&
      button("Sign in to Crowdmark", () =>
        run(async () => {
          await signIn("crowdmark");
          await check();
        }),
      ),
    last !== null && last.courses.length === 0 &&
      text("You have no current courses in LEARN. New ones appear when they open. You can pick older ones below."),
    ...[...days].flatMap(([name, items]) => [
      el("h2", "", name),
      el("ul", "list", ...items.map(row)),
    ]),
    undated.length > 0 && el("h2", "", "No due date given"),
    undated.length > 0 && el("ul", "list", ...undated.map(row)),
    ...empty.map((m) => text(m!, "quiet")),
    text(
      "Some courses post dates only in the course outline. To add one, save the page from " +
        "outline.uwaterloo.ca as a web page, then press “Add a course outline”.",
      "quiet",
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
            ),
          ),
        ),
      ),
    settings(),
  );
}

function settings() {
  const choice = (c: CourseChoice) => {
    const later = typeof c.when === "object" ? c.when.OpensLater : undefined;
    if (later !== undefined) {
      return el("p", "quiet", `${c.name}: ${later ? `opens ${day(later)}` : "not open yet"}`);
    }
    const box = el("input", "");
    box.type = "checkbox";
    box.checked = c.checked;
    box.onchange = () => {
      c.checked = box.checked;
      invoke("choose_course", { id: c.id, checked: box.checked });
    };
    return el("label", "", box, ` ${c.name}`);
  };
  const older = last?.choices.filter((c) => c.when === "Older") ?? [];
  const current = last?.choices.filter((c) => c.when !== "Older") ?? [];
  const crowdmark = el("input", "");
  crowdmark.type = "checkbox";
  crowdmark.checked = saved.crowdmark ?? false;
  crowdmark.onchange = () => {
    saved.crowdmark = crowdmark.checked;
    invoke("include_crowdmark", { include: crowdmark.checked });
  };
  return el(
    "details", "",
    el("summary", "", "Courses and settings"),
    text("Changes apply the next time you check.", "quiet"),
    el("label", "", crowdmark, " Also check Crowdmark"),
    ...current.map(choice),
    older.length > 0 && el("details", "", el("summary", "", "Older or other courses"), ...older.map(choice)),
    button("Disconnect LEARN and Crowdmark", () =>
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
  if (!saved.last_checked) return;
  // Look for changes quietly, without opening a window.
  await run(async () => {
    try {
      last = await invoke<Checked>("check", { replace: false });
      saved = last.saved;
      listScreen();
    } catch (error) {
      const f = error as Failure;
      if (f.reason === "Problem") listScreen(failure(f.detail, "LEARN"));
      else throw error;
    }
  });
}

start();
