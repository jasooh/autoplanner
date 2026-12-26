// Turns what the Rust side reports into words for the student.

export type Problem = "SignedOut" | "Offline" | "Down" | "Refused" | "Unreadable" | "Blocked";
export type Part = "Assignments" | "Quizzes" | "Calendar" | "Content" | "Outline" | "Crowdmark" | "Odyssey";
export type Trouble = { part: Part; problem: Problem };
export type SiteName = "LEARN" | "Outline" | "Odyssey" | "Crowdmark";

export type Failure =
  | { reason: "Problem"; detail: Problem }
  | { reason: "NoSemester" | "Busy" | "BadDate" | "NoName" | "NameTaken" | "Changed" }
  | { reason: "DifferentStudent" | "Internal"; detail: string };

type OnLearn = "Open" | "Closed" | "Missing" | { OpensLater: string | null };
export type CourseReport = {
  course: string;
  on_learn: OnLearn;
  found: number;
  outline: "NoDates" | "Missing" | "Unknown" | { Read: { found: number; undated: number } } | { Several: number };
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
  /** Set if Outline has other courses of this semester, but not this one. */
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

export const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
export const and = (names: string[]) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);

/** "p.m." already ends a sentence. */
export const sentences = (all: string[]) => all.map((s) => (s.endsWith(".") ? s : `${s}.`)).join(" ");

/** The site that a part of a check reads. */
export const siteOf = (part: Part): SiteName => (part === "Outline" || part === "Crowdmark" || part === "Odyssey" ? part : "LEARN");

/** Why a site gave nothing, and what to do about it. */
export function why(problem: Problem, site: string): string {
  switch (problem) {
    case "SignedOut":
      return `You're not signed in to ${site}.`;
    case "Offline":
      return `${site} couldn't be reached. Check your internet connection, then try again.`;
    case "Down":
      return `${site} isn't responding. Try again later.`;
    case "Refused":
      return `${site} wouldn't open this for you.`;
    case "Blocked":
      return `${site} won't share this with the app. Look there yourself.`;
    default:
      return `The app couldn't read what ${site} sent. Look there yourself.`;
  }
}

type Gap = { course: string | null; text: string; sites: SiteName[]; retry: boolean };
/** What was not read, and may be missing. */
export function gaps(reports: CourseReport[], problems: Trouble[], unread: string[]): Gap[] {
  const found: Gap[] = [];
  for (const r of reports) {
    const bad = new Map(r.problems.map((t) => [siteOf(t.part), t.problem]));
    if (bad.size) {
      const sites = [...bad.keys()];
      found.push({
        course: r.course,
        sites,
        retry: true,
        text: `${and(sites)} couldn't be read. ${[...bad].map(([s, p]) => why(p, s)).join(" ")}`,
      });
    }
    if (typeof r.outline === "object" && "Several" in r.outline) {
      found.push({
        course: r.course,
        sites: ["Outline"],
        retry: false,
        text: `Outline has ${r.outline.Several} different ones for this class, so none was read. Look at yours there.`,
      });
    }
  }
  for (const course of unread) {
    if (!reports.some((r) => r.course === course)) found.push({ course, sites: [], retry: true, text: "This class hasn't been read yet." });
  }
  const WHAT: Partial<Record<Part, string>> = {
    Calendar: "The LEARN calendar",
    Content: "Dates inside LEARN's course content",
    Odyssey: "Exam times and seats",
    Crowdmark: "Crowdmark",
    Outline: "Outline",
  };
  for (const t of problems) {
    const site = siteOf(t.part);
    found.push({ course: null, sites: [site], retry: true, text: `${WHAT[t.part] ?? site} couldn't be read. ${why(t.problem, site)}` });
  }
  return found;
}

export const TAKEN = "You already use that name.";
/** Why something she did was not done. */
export function refused(f: Failure): string {
  switch (f.reason) {
    case "Changed":
      return "This just changed. Have another look.";
    case "BadDate":
      return "That date doesn't fit in this semester.";
    case "NoName":
      return "It needs a name.";
    case "NameTaken":
      return TAKEN;
    case "NoSemester":
      return "Choose your semester first.";
    case "Busy":
      return "Something is still running. Try again in a moment.";
    case "Problem":
      return why(f.detail, "LEARN");
    case "DifferentStudent":
      return `You're signed in as ${f.detail}.`;
    default:
      return `That didn't work: ${"detail" in f ? f.detail : String(f)}`;
  }
}

const DAY = new Intl.DateTimeFormat("en-US", { timeZone: "America/Toronto", month: "short", day: "numeric" });
const notOnLearn = (state: OnLearn): string | null => {
  if (state === "Open") return null;
  if (state === "Closed") return "closed to you in LEARN";
  if (state === "Missing") return "not in LEARN";
  return state.OpensLater ? `opens in LEARN ${DAY.format(new Date(state.OpensLater))}` : "not open in LEARN yet";
};
/** What to expect of a class, before it is chosen. */
export const choiceNote = (c: Choice) =>
  [c.added_from && `added from ${c.added_from}`, notOnLearn(c.on_learn)].filter((s) => !!s).join(", ");

/** What each site had for a class: whether it was read, and a note if it had
 * nothing to read. */
export function siteResults(r: CourseReport, crowdmark: boolean): { site: SiteName; ok: boolean; note: string }[] {
  const failed = (site: SiteName) => r.problems.some((t) => siteOf(t.part) === site);
  const learn = r.on_learn === "Open" ? "" : r.on_learn === "Missing" ? "Not there" : r.on_learn === "Closed" ? "Closed" : "Not open yet";
  const outline = r.outline === "Missing" ? "None yet" : typeof r.outline === "object" && "Several" in r.outline ? "Several" : "";
  const all = [
    { site: "LEARN" as const, note: learn },
    { site: "Outline" as const, note: outline },
    ...(crowdmark ? [{ site: "Crowdmark" as const, note: "" }] : []),
  ];
  return all.map((x) => ({ ...x, ok: !failed(x.site), note: failed(x.site) ? "Couldn't be read" : x.note }));
}
