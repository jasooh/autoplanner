// What is on the screen, and the one way to change what is saved.
import { invoke } from "@tauri-apps/api/core";
import { inWaterloo, later, monday, type When } from "./days.ts";
import { byDate, listed, question, stand, type Category, type Entry, type Fact, type Item, type News, type Saved } from "./plan.ts";
import { refused, type Failure, type Term } from "./words.ts";

export type Action =
  | "approve"
  | "refuse"
  | "end_extension"
  | "keep"
  | "delete"
  | "put_back"
  | "restore"
  | "unanswer"
  | { write: { what: Fact; value: string } }
  | { date: { when: When; title?: string; settle?: boolean } }
  | { extend: string }
  | { ask: string }
  | { use: { day: string; time: string | null } }
  | { keep_written: Fact }
  | { use_written: Fact }
  | { later: boolean }
  | { done: boolean };
export type New = { course: string; title: string; when: When; test: boolean; room?: string; seat?: string };
export type Undo = { id: number; rev: number };
export type Done = { id: string | null; undo: Undo; saved: Saved };
export type Checked = { name: string; news: News[]; first: boolean; newer: Term | null; saved: Saved };
export type Tab = "list" | "calendar" | "attention";
export type Adding = {
  title: string;
  course: string;
  day?: string;
  from?: string;
  to?: string;
  test?: boolean;
  room?: string;
  seat?: string;
};

export const app = {
  saved: undefined as unknown as Saved,
  now: inWaterloo(new Date()),
  items: [] as Item[],
  /** The tutorial works on a copy. */
  practice: false,
  /** Something new to show, once she is not in the middle of something. */
  incoming: undefined as Saved | undefined,
  tab: "list" as Tab,
  view: "week" as "week" | "month",
  /** The entry or class whose details are open. */
  chosen: undefined as string | undefined,
  /** The one class shown, or all of them. */
  only: "",
  /** The day that the keyboard is on. */
  day: undefined as string | undefined,
  month: "",
  week: "",
  /** The question on the page of Needs attention, and the month beside it. */
  at: undefined as string | undefined,
  sheet: undefined as string | undefined,
  /** In a narrow window the details open under the row, once she clicks it. */
  shut: true,
  editing: undefined as { id: string; part: Fact; high: number } | undefined,
  adding: undefined as Adding | undefined,
  binOpen: false,
  notedOpen: false,
  pastOpen: false,
  doneOpen: false,
  /** Later semester she could switch to. */
  newer: null as Term | null,
};

export const span = () => app.saved.span ?? { first: app.now.day, last: app.now.day };
/** Only days left in the semester can be picked. */
export const soonest = () => later(app.now.day, span().first);
export const free = (day: string) => day >= soonest() && day <= span().last;
export const item = (id: string | undefined) => app.items.find((i) => i.id === id);
export const dated = () => byDate(app.items.filter((i) => !i.gone));
export const inList = () => dated().filter(listed);
export const categories = () => app.saved.categories.filter((c) => !c.gone);
/** Her own category of this name. Nothing for a class. */
export const category = (name: string | undefined): Category | undefined => categories().find((c) => c.name === name);
export const known = (name: string) => app.saved.courses.includes(name) || !!category(name);
/** Each class and category keeps one colour. */
export const colour = (course: string) => {
  const n = app.saved.courses.indexOf(course);
  const c = n < 0 ? category(course)?.colour : n % 8;
  return c === undefined ? "" : ` c${c}`;
};

export function show(day: string) {
  app.month = day.slice(0, 7);
  app.week = monday(day);
}

export function take(saved: Saved) {
  // A category that has another name now is still the same one.
  const same = (name: string) => {
    const id = app.saved ? category(name)?.id : undefined;
    return saved.categories.find((c) => c.id === id && !c.gone)?.name ?? name;
  };
  app.only = same(app.only);
  if (app.adding) app.adding.course = same(app.adding.course);
  app.saved = saved;
  app.incoming = undefined;
  app.items = saved.entries.map((e) => stand(e, app.now));
  if (!known(app.only)) app.only = "";
  if (app.adding && !known(app.adding.course)) app.adding.course = "";
}

/** Moves on with the time. Says whether that changes more than the clock. */
export function tick(): boolean {
  const before = JSON.stringify(app.items.map((i) => [i.at, i.past, question(i)])),
    day = app.now.day;
  app.now = inWaterloo(new Date());
  app.items = app.saved.entries.map((e) => stand(e, app.now));
  return day !== app.now.day || before !== JSON.stringify(app.items.map((i) => [i.at, i.past, question(i)]));
}

let queue: Promise<unknown> = Promise.resolve();
let report = (_text: string) => {};
export const onRefused = (f: (text: string) => void) => {
  report = f;
};

/** One thing after the other, so that a click never overtakes another. If one
 * is refused she is told, and sees how it really is now. */
export function next<T>(job: () => Promise<T>): Promise<T | undefined> {
  const run = queue.then(job);
  queue = run.catch(() => {});
  return run.catch(async (error: Failure) => {
    if (!app.practice)
      await invoke<Saved>("saved")
        .then(take)
        .catch(() => {});
    report(refused(error));
    return undefined;
  });
}

const kept = async (change: Promise<Done | undefined>) => {
  const done = await change;
  if (done) take(done.saved);
  return done;
};
/** Does one thing to an entry, as she sees it now. */
export function act(i: Entry, action: Action) {
  const { id, mark } = i,
    { practice } = app;
  return kept(next(() => invoke<Done>("change", { id, mark, action, practice })));
}
export function create(entry: New) {
  const { practice } = app;
  return kept(next(() => invoke<Done>("add", { new: entry, practice })));
}
export async function undo(what: Undo) {
  const { practice } = app;
  const saved = await next(() => invoke<Saved>("undo", { what, practice }));
  if (saved) take(saved);
  return !!saved;
}
