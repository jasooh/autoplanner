// Turns what the Rust side reports into words for the student.

export type Problem = "SignedOut" | "Offline" | "Down" | "Refused" | "Unreadable" | "Blocked";
export type Part = "Assignments" | "Quizzes" | "Calendar" | "Content" | "Crowdmark";
export type Trouble = { part: Part; problem: Problem };

export type Failure =
  | { reason: "Problem"; detail: Problem }
  | { reason: "Outline"; detail: "NotAnOutline" | "NoTable" }
  | { reason: "Busy" }
  | { reason: "DifferentStudent"; detail: string }
  | { reason: "Internal"; detail: string };

export type Merged = {
  deadline: {
    source: string;
    course: string;
    title: string;
    due_at: string | null;
    all_day: boolean;
    closes_at: string | null;
    weight: string | null;
    date_text: string | null;
  };
  other_date: { source: string; due_at: string; all_day: boolean } | null;
};

export type CourseReport = { id: number; course: string; found: number; problems: Trouble[] };
export type CourseChoice = {
  id: number;
  name: string;
  when: "Current" | "Older" | { OpensLater: string | null };
  checked: boolean;
};

const format = (options: Intl.DateTimeFormatOptions) =>
  new Intl.DateTimeFormat("en-CA", { timeZone: "America/Toronto", ...options });
const DAY = format({ weekday: "short", month: "short", day: "numeric" });
const TIME = format({ hour: "numeric", minute: "2-digit" });
/** Ends a sentence, which may already end in "p.m." */
const sentence = (words: string) => (words.endsWith(".") ? words : `${words}.`);

export const day = (at: string) => DAY.format(new Date(at));
export const time = (at: string) => TIME.format(new Date(at));
export const when = (at: string, allDay: boolean) =>
  allDay ? day(at) : `${day(at)}, ${time(at)}`;

export const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** An all-day deadline lasts until the day ends in Toronto. */
export function isPast(m: Merged, now: Date): boolean {
  const { due_at, all_day } = m.deadline;
  if (!due_at) return false;
  const due = new Date(due_at);
  return all_day ? due < now && DAY.format(due) !== DAY.format(now) : due < now;
}

const SOURCES: Record<string, string> = { Crowdmark: "Crowdmark", Outline: "The outline" };
const sourceName = (source: string) => SOURCES[source] ?? "LEARN";

/** Extra lines under a deadline. */
export function notes(m: Merged): string[] {
  const { due_at, all_day, closes_at, source, weight, date_text } = m.deadline;
  const lines = [];
  if (due_at && m.other_date) {
    const other = m.other_date;
    const [a, b] = [when(due_at, all_day), when(other.due_at, other.all_day)];
    lines.push(
      sourceName(source) === sourceName(other.source)
        ? `${sourceName(source)} shows two dates: ${sentence(`${a} and ${b}`)} Check with your instructor.`
        : `${sourceName(source)} says ${sentence(a)} ${sourceName(other.source)} says ${sentence(b)}`,
    );
  }
  if (closes_at && !due_at) lines.push(sentence(`No due date. Closes ${when(closes_at, false)}`));
  if (date_text) lines.push(`The outline says “${date_text}”`);
  if (weight) lines.push(`Worth ${weight}`);
  return lines;
}

/** Why one outline file was not added. */
export function outlineFailure(file: string, f: Failure): string {
  if (f.reason !== "Outline") return `${file} couldn't be added.`;
  return f.detail === "NoTable"
    ? `${file} has no table of dates and marks, so nothing was added.`
    : `${file} isn't a page saved from outline.uwaterloo.ca. PDFs can't be read.`;
}

/** Why nothing could be checked. */
export function failure(problem: Problem, site: string): string {
  switch (problem) {
    case "SignedOut":
      return `Sign in again to check ${site} for changes.`;
    case "Offline":
      return `Couldn't reach ${site}. Check your internet connection, then try again.`;
    case "Down":
      return `${site} isn't responding. Try again later.`;
    case "Blocked":
      return `You're signed in, but ${site} won't share your deadlines with this app.`;
    default:
      return `${site} sent something this app couldn't read. Try again later.`;
  }
}

const PARTS: Record<Part, string> = {
  Assignments: "assignments",
  Quizzes: "quizzes",
  Calendar: "calendar",
  Content: "course content",
  Crowdmark: "Crowdmark",
};

/** What to say about a finished course, or null if there is nothing to say. */
export function courseNote(c: CourseReport): string | null {
  if (c.problems.length > 1) return `${c.course} couldn't be checked.`;
  if (c.problems.length === 1) return `${c.course}: ${PARTS[c.problems[0].part]} couldn't be checked.`;
  if (c.found === 0) return `${c.course} has no assignments or quizzes you can see in LEARN yet.`;
  return null;
}

/** For problems that are not about one course. */
export function generalNote({ part, problem }: Trouble): string {
  if (part === "Crowdmark") {
    return problem === "SignedOut"
      ? "Crowdmark wasn't checked, because you're not signed in to it."
      : `Crowdmark wasn't checked. ${failure(problem, "Crowdmark")}`;
  }
  return part === "Calendar"
    ? "The LEARN calendar couldn't be checked, so exam dates may be missing."
    : "Dates inside course content couldn't be checked.";
}
