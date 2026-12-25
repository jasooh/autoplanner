// Turns what the Rust side reports into words for the student.

export type Problem = "SignedOut" | "Offline" | "Down" | "Refused" | "Unreadable" | "Blocked";
export type Part = "Assignments" | "Quizzes" | "Calendar" | "Content" | "Outline" | "Crowdmark" | "Odyssey";
export type Trouble = { part: Part; problem: Problem };

export type Failure =
  | { reason: "Problem"; detail: Problem }
  | { reason: "NoSemester" }
  | { reason: "Busy" }
  | { reason: "DifferentStudent"; detail: string }
  | { reason: "BadDate" }
  | { reason: "Internal"; detail: string };

export type Sitting = {
  ends_at: string | null;
  room: string | null;
  seat: string | null;
  sequence: string | null;
  directions: string[];
};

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
    /** For an assessment written in person. */
    sitting: Sitting | null;
  };
  other_date: { source: string; due_at: string; all_day: boolean } | null;
};

/** What the student gives a date to: [source, id], or a line of an outline. */
export type About = { Item: [string, string] } | { Line: string };
export type Suggestion = { day: string; time: string | null };
export type Shown = Merged & {
  about: About;
  /** The ID of the student's own date, if that is what is shown. */
  own: number | null;
  /** The student's own date, if another has been published since. */
  replaced: { id: number; due_at: string; all_day: boolean } | null;
  suggested: Suggestion[];
};
export type Unclear = { course: string; line: string; title: string | null; suggested: Suggestion[] };
export type Hidden = { course: string; about: About; title: string };

export type OnLearn = "Open" | "Closed" | "Missing" | { OpensLater: string | null };
export type CourseReport = {
  course: string;
  on_learn: OnLearn;
  found: number;
  outline:
    | "NoDates" | "Missing" | "Unknown"
    | { Read: { found: number; undated: number } }
    | { Several: number };
  /** Lines of the outline with a date that the app could not place. */
  mentions: string[];
  problems: Trouble[];
};
export type Term = { code: string; name: string };
export type Choice = {
  id: string;
  code: string;
  name: string;
  checked: boolean;
  on_learn: OnLearn;
  /** Set if the outline site has other courses of this semester, but not this one. */
  added_from: string | null;
};
export type Semesters = {
  semesters: { term: Term; courses: Choice[] }[];
  suggested: Term;
  other: Choice[];
  outline_problem: Problem | null;
  crowdmark_problem: Problem | null;
  listed_at: string;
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

/** "2026-10-05" and "23:59" are Waterloo time already. */
export function suggestion({ day: date, time: clock }: Suggestion): string {
  const at = new Date(`${date}T${clock ?? "00:00"}:00Z`);
  const utc = (o: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat("en-CA", { timeZone: "UTC", ...o }).format(at);
  const name = utc({ weekday: "short", month: "short", day: "numeric" });
  return clock ? `${name}, ${utc({ hour: "numeric", minute: "2-digit" })}` : name;
}

/** A saved date as the form's two boxes need it, in Waterloo time. */
export function boxes(at: string, allDay: boolean): { day: string; time: string } {
  const parts = Object.fromEntries(
    format({ year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hourCycle: "h23" })
      .formatToParts(new Date(at)).map((p) => [p.type, p.value]),
  );
  return { day: `${parts.year}-${parts.month}-${parts.day}`, time: allDay ? "" : `${parts.hour}:${parts.minute}` };
}

/** An all-day deadline lasts until the day ends in Toronto. If two sources
 * disagree, it is past only when both dates are. */
export function isPast(m: Merged, now: Date): boolean {
  const passed = ({ due_at, all_day }: { due_at: string; all_day: boolean }) => {
    const due = new Date(due_at);
    return due < now && !(all_day && DAY.format(due) === DAY.format(now));
  };
  const { due_at, all_day } = m.deadline;
  return due_at !== null && passed({ due_at, all_day }) && (!m.other_date || passed(m.other_date));
}

const SOURCES: Record<string, string> = { Crowdmark: "Crowdmark", Outline: "The outline", Odyssey: "The exam schedule" };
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

/** "6:00 p.m. to 7:10 p.m.", for something written in person. */
export function hours({ due_at, all_day, sitting }: Merged["deadline"]): string {
  if (!due_at) return "";
  if (all_day) return "Any time";
  return sitting?.ends_at ? `${time(due_at)} to ${time(sitting.ends_at)}` : time(due_at);
}

/** The room and seat, and how to find it. */
export function seat({ sitting }: Merged["deadline"]): string[] {
  if (!sitting) return [];
  const { room, seat, sequence, directions } = sitting;
  const facts = [room && `Room ${room}`, seat && `Seat ${seat}`, sequence && `Sequence ${sequence}`].filter((s) => !!s);
  const waiting = !seat && !directions.length;
  return [
    ...(facts.length ? [facts.join(", ")] : []),
    ...directions.map((d, i) => `${i + 1}. ${d}`),
    ...(waiting ? [`${room ? "Your seat isn't" : "Your room and seat aren't"} posted yet. Seats usually appear 3 business days before.`] : []),
  ];
}

/** Why nothing could be checked. */
export function failure(problem: Problem, site: string): string {
  switch (problem) {
    case "SignedOut":
      return `Sign in again to check ${site} for changes.`;
    case "Offline":
      return `Couldn't reach ${site === "The outline site" ? "the outline site" : site}. Check your internet connection, then try again.`;
    case "Down":
      return `${site} isn't responding. Try again later.`;
    case "Blocked":
      return `You're signed in, but ${site === "The outline site" ? "the outline site" : site} won't share your deadlines with this app.`;
    default:
      return `${site} sent something this app couldn't read. Try again later.`;
  }
}

const PARTS: Record<Part, string> = {
  Assignments: "assignments",
  Quizzes: "quizzes",
  Calendar: "calendar",
  Content: "course content",
  Outline: "the course outline",
  Crowdmark: "Crowdmark",
  Odyssey: "the exam schedule",
};

const list = (words: string[]) =>
  words.length < 2 ? words.join("") : `${words.slice(0, -1).join(", ")} and ${words.at(-1)}`;

/** What went wrong with a course, or null if nothing did. */
export function courseProblem(c: CourseReport): string | null {
  const parts = [...new Set(c.problems.map((t) => PARTS[t.part]))];
  const outline = c.problems.find((t) => t.part === "Outline");
  const why = outline ? ` ${OUTLINE_WHY[outline.problem]}` : "";
  return parts.length ? `${c.course}: ${list(parts)} couldn't be checked.${why}` : null;
}

const OUTLINE_WHY: Record<Problem, string> = {
  SignedOut: "You're not signed in to the outline site.",
  Offline: "The outline site couldn't be reached.",
  Down: "The outline site isn't responding.",
  Refused: "The outline site wouldn't open the outline for you.",
  Blocked: "The outline site won't share the outline with this app.",
  Unreadable: "The outline site sent something this app couldn't read.",
};

const notOnLearn = (state: OnLearn): string | null => {
  if (state === "Open") return null;
  if (state === "Closed") return "closed to you in LEARN";
  if (state === "Missing") return "not in LEARN";
  return state.OpensLater ? `opens in LEARN ${day(state.OpensLater)}` : "not open in LEARN yet";
};

/** What each site had for a course. */
export function courseSummary(c: CourseReport): string {
  const failed = (...parts: Part[]) => c.problems.some((t) => parts.includes(t.part));
  const said = [notOnLearn(c.on_learn)];
  if (c.on_learn === "Open") {
    if (c.found) said.push(`${count(c.found, "item")} in LEARN`);
    else if (!failed("Assignments", "Quizzes")) said.push("nothing visible in LEARN yet");
  }
  if (typeof c.outline === "object" && "Several" in c.outline) {
    said.push(`${c.outline.Several} different outlines on the outline site, and the app can't tell which is yours`);
  } else if (typeof c.outline === "object") {
    const { found, undated } = c.outline.Read;
    said.push(`${count(found, "item")} in the outline${undated ? ` (${undated} without a date)` : ""}`);
  } else if (c.outline === "NoDates") said.push("the outline gives no dates");
  else if (c.outline === "Missing") said.push("no outline on the outline site");
  const problem = courseProblem(c);
  const found = said.filter((s) => s !== null).join(", ");
  return [found && `${c.course}: ${sentence(found)}`, problem].filter((s) => !!s).join(" ");
}

/** What to expect of a course, before it is chosen. */
export function choiceNote(c: Choice): string {
  return [c.added_from && `added from ${c.added_from}`, notOnLearn(c.on_learn)].filter((s) => !!s).join(", ");
}

/** Outlines that could not be chosen, for the student to look at. */
export function outlineChoice(c: CourseReport): string | null {
  return typeof c.outline === "object" && "Several" in c.outline
    ? `${c.course} has ${c.outline.Several} different outlines for its sections, so none was read. Check yours on outline.uwaterloo.ca.`
    : null;
}

/** For problems that are not about one course. */
export function generalNote({ part, problem }: Trouble): string {
  if (part === "Crowdmark") {
    return problem === "SignedOut"
      ? "Crowdmark wasn't checked, because you're not signed in to it."
      : `Crowdmark wasn't checked. ${failure(problem, "Crowdmark")}`;
  }
  if (part === "Odyssey") {
    return problem === "SignedOut"
      ? "Exam times and seats weren't checked, because you're not signed in to Odyssey."
      : `Exam times and seats weren't checked. ${failure(problem, "Odyssey")}`;
  }
  if (part === "Outline") {
    return problem === "SignedOut"
      ? "Course outlines weren't checked, because you're not signed in to the outline site."
      : `Course outlines weren't checked. ${failure(problem, "The outline site")}`;
  }
  return part === "Calendar"
    ? "The LEARN calendar couldn't be checked, so exam dates may be missing."
    : "Dates inside course content couldn't be checked.";
}
