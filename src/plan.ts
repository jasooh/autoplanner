// What the Rust side sends, and what the planner works out from it. The Rust
// side decides every date. This only decides where things are shown.
import { add, between, compare, dayOfWeek, minutes, passed, type Now, type When } from "./days.ts";
import type { CourseReport, Term, Trouble } from "./words.ts";

export type Said = { from: string; when: When };
export type Fact = "title" | "room" | "seat";
export type Entry = {
  id: string;
  /** Which dates she was shown. Goes back with every answer. */
  mark: string;
  course: string;
  title: string;
  test: boolean;
  when: When | null;
  room: string | null;
  seat: string | null;
  sequence: string | null;
  directions: string[];
  worth: string | null;
  from: string | null;
  /** Every different date, if the sites disagree. */
  two: Said[];
  /** She has not chosen between them yet. */
  open: boolean;
  picked: boolean;
  was: { title: string; when: When | null; room: string | null; seat: string | null } | null;
  /** The date before an extension. */
  ext: When | null;
  ask: When | null;
  /** Published since she decided, and not hers. */
  clash: Said[];
  differs: { what: Fact; from: string; value: string }[];
  added: boolean;
  gone: boolean;
  /** She has finished it. Never a test. */
  done: boolean;
  closes: When | null;
  need: { says: string | null; days: { day: string; time: string | null }[]; later: boolean; line: boolean; noted: string[] } | null;
};
export type Meeting = {
  section: string;
  kind: string;
  /** Counted from 1, Monday. */
  days: number[];
  dates: [string, string][];
  from: string;
  until: string;
  room: string | null;
};
export type Choice = { course: string; kind: string; sections: [string, Meeting[]][]; chosen: string | null };
/** Something of her own besides the classes. Its entries have its name as their course. */
export type Category = { id: number; name: string; colour: number; gone: boolean; holds: number };
export type Saved = {
  semester: Term | null;
  span: { first: string; last: string } | null;
  courses: string[];
  categories: Category[];
  entries: Entry[];
  lessons: ({ course: string } & Meeting)[];
  sections: Choice[];
  last_checked: string | null;
  crowdmark: boolean | null;
  unread: string[];
  reports: CourseReport[];
  problems: Trouble[];
  toured: boolean;
};
export type News = { id: string; kind: "new" | "moved" | "needs" | "two" | "clash" | "differs" | "place"; was: When | null };

/** An entry with the date it is listed under now. */
export type Item = Entry & { at: When | null; past: boolean };

/** Between two sites, the earliest date that hasn't passed counts, so that she
 * never finds out too late. Her own date stays until she says otherwise, and
 * only gives way once it has passed. Nothing is past before every date is. */
export function stand(e: Entry, now: Now): Item {
  const [hers, ...others] = e.open ? e.two.map((s) => s.when).sort(compare) : [e.when, ...e.clash.map((s) => s.when).sort(compare)];
  if (!hers) return { ...e, at: null, past: !!e.closes && passed(e.closes, now) };
  const at = [hers, ...others].find((w) => w && !passed(w, now));
  return { ...e, at: at ?? hers, past: !at };
}

/** Whether it is due on a day, or a site says that it is. */
export const mayBeDue = (i: Item, day: string, now: Now) =>
  !i.gone && !i.done && !i.past && [i.at, ...(i.open ? i.two : i.clash).map((s) => s.when)].some((w) => w?.day === day && !passed(w, now));

export const byDate = (items: Item[]) =>
  items.filter((i) => i.at).sort((a, b) => compare(a.at!, b.at!) || a.course.localeCompare(b.course) || a.title.localeCompare(b.title));

type Kind = "date" | "two" | "clash" | "differs";
/** What only she can answer about it. */
export function question(i: Item): Kind | null {
  if (i.gone || i.done || i.past) return null;
  if (i.need) return i.need.noted.length ? null : "date";
  return i.open ? "two" : i.clash.length ? "clash" : i.differs.length ? "differs" : null;
}

export type Lesson = {
  id: string;
  course: string;
  kind: string;
  section: string;
  day: string;
  from: number;
  to: number;
  room: string | null;
  often: number[];
};
const KINDS: Record<string, string> = {
  LEC: "Lecture",
  TUT: "Tutorial",
  LAB: "Lab",
  SEM: "Seminar",
  DIS: "Discussion",
  STU: "Studio",
  PRJ: "Project",
  WRK: "Work term",
  CLN: "Clinic",
};
export const kindName = (kind: string) => KINDS[kind] ?? "Class";

export function lessonsOn(all: Saved["lessons"], day: string): Lesson[] {
  const meets = (m: Meeting) => m.dates.some(([a, b]) => (a === b ? a === day : a <= day && day <= b && m.days.includes(dayOfWeek(day))));
  const found = new Map<string, Lesson>();
  for (const l of all.filter(meets)) {
    const id = `class/${l.course}/${l.kind}${l.section}/${day}/${l.from}`;
    found.set(id, {
      id,
      day,
      course: l.course,
      kind: kindName(l.kind),
      section: l.section,
      from: minutes(l.from),
      to: minutes(l.until),
      room: l.room,
      often: l.days,
    });
  }
  return [...found.values()].sort((a, b) => a.from - b.from);
}

/** The class she is in or goes to next. */
export function nextLesson(all: Saved["lessons"], now: Now, last: string): Lesson | undefined {
  for (let day = now.day; day <= last; day = add(day, 1)) {
    const l = lessonsOn(all, day).find((x) => day > now.day || x.to > now.minute);
    if (l) return l;
  }
}

/** Something with a place on the hours of a day. */
type Block = { from: number; to: number; lane: number; of: number };
/** Things at the same time share the width of the day, side by side. Short ones
 * are drawn taller than they are, so they count as 44 minutes. */
export function abreast<T extends { from: number; to: number }>(day: T[]): (T & Block)[] {
  const all = day.map((e) => ({ ...e, lane: 0, of: 1 })).sort((a, b) => a.from - b.from || b.to - a.to);
  const end = (e: Block) => Math.max(e.to, e.from + 44);
  let group: (T & Block)[] = [],
    until = 0;
  const close = () => {
    const of = Math.max(0, ...group.map((e) => e.lane)) + 1;
    for (const e of group) e.of = of;
    group = [];
  };
  for (const e of all) {
    if (e.from >= until) close();
    const taken = group.filter((x) => end(x) > e.from).map((x) => x.lane);
    while (taken.includes(e.lane)) e.lane++;
    group.push(e);
    until = Math.max(until, end(e));
  }
  close();
  return all;
}

/** A test, or work with a start and an end, sits on the hours of the calendar.
 * A test without a time can't. */
export const hasHours = (i: Item) => !!i.at?.time && (i.test || !!i.at.until);

/** The time most of a class's work is due, to offer as one click. */
export function usual(items: Item[], course: string): string | undefined {
  const seen = new Map<string, number>();
  for (const { at, test, ...i } of items) {
    if (i.course === course && !i.gone && !test && at?.time && !at.until) seen.set(at.time, (seen.get(at.time) ?? 0) + 1);
  }
  return [...seen].sort((a, b) => b[1] - a[1])[0]?.[0];
}

/** The heading an entry goes under. */
export function group(i: Item, now: Now): string {
  const n = between(now.day, i.at!.day);
  // Past, but still waiting for an answer about it.
  if (i.past) return "Waiting to hear";
  return n < 1 ? "Today" : n < 7 ? "This week" : n < 14 ? "Next week" : "Later";
}
export const GROUPS = ["Today", "Waiting to hear", "This week", "Next week", "Later"];
/** Whether it belongs in the list, and not under what is done or over. */
export const listed = (i: Item) => !i.gone && !i.done && !!i.at && (!i.past || !!i.ask);
