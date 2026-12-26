// "stat 230 quiz 4 fri 5pm" as an entry. Plain matching: whatever was not
// understood is the name, and she sees all of it before it is added.
import { add, between, dayOfWeek, field, later, type Now } from "./days.ts";

type Understood = {
  course?: string;
  day?: string;
  from?: string;
  to?: string;
  test?: true;
  title: string;
  /** Which characters of the text are the name: where each part starts, and its length. */
  name: [number, number][];
};
type Known = { courses: string[]; first: string; now: Now };

const DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const MONTH =
  "(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)";
const WEEKDAY = "(mon|tue|wed|thu|fri|sat|sun)(?:day|s|sday|nesday|r|rs|rsday|urday)?";
const LEAD = String.raw`\b(?:(?:on|due|by) )*`;
const plain = (text: string) => text.replace(/[^\w ]/g, "\\$&");

export function understand(typed: string, { courses, first, now }: Known): Understood {
  const got: Omit<Understood, "title" | "name"> = {};
  // Words that were understood are blanked out, so what is left is the name
  // and keeps its place in the text.
  let text = typed;
  const take = (re: RegExp, use: (m: RegExpExecArray) => unknown) => {
    const m = re.exec(text);
    if (m && use(m) !== false) text = text.slice(0, m.index) + "\0".repeat(m[0].length) + text.slice(m.index + m[0].length);
  };

  for (const c of courses) {
    const [subject, ...rest] = c.split(" ");
    if (!got.course && rest.length)
      take(new RegExp(String.raw`(?<!\w)${plain(subject)} ?${plain(rest.join(" "))}(?!\w)`, "i"), () => {
        got.course = c;
      });
  }
  // "CS" alone only if it can't mean two classes.
  for (const c of courses) {
    const subject = c.split(" ")[0];
    const only = courses.filter((x) => x.split(" ")[0] === subject).length === 1;
    if (!got.course && only)
      take(new RegExp(String.raw`(?<!\w)${plain(subject)}(?!\w)`, "i"), () => {
        got.course = c;
      });
  }

  // A semester is within one year.
  const year = first.slice(0, 4);
  const day = (m: number, d: number, y = year) => {
    if (m < 1 || m > 12 || d < 1 || d > new Date(Date.UTC(+y, m, 0)).getUTCDate()) return false;
    got.day = `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
  };
  const monthly = (name: string) => MONTHS.indexOf(name.slice(0, 3).toLowerCase()) + 1;
  const dates: [string, (m: RegExpExecArray) => unknown][] = [
    [String.raw`(20\d\d)-(\d\d)-(\d\d)\b`, (m) => day(+m[2], +m[3], m[1])],
    [String.raw`${MONTH}\.? (\d{1,2})(?:st|nd|rd|th)?\b(?!:)`, (m) => day(monthly(m[1]), +m[2])],
    [String.raw`(\d{1,2})(?:st|nd|rd|th)? (?:of )?${MONTH}\b`, (m) => day(monthly(m[2]), +m[1])],
    [String.raw`(\d{1,2})\/(\d{1,2})\b(?!\/)`, (m) => (+m[1] > 12 ? day(+m[2], +m[1]) : day(+m[1], +m[2]))],
    [
      "(today|tomorrow|tonight)\\b",
      (m) => {
        got.day = add(now.day, m[1].toLowerCase() === "tomorrow" ? 1 : 0);
      },
    ],
  ];
  for (const [re, use] of dates) if (!got.day) take(new RegExp(LEAD + re, "i"), use);
  let named: string | undefined;
  if (!got.day) {
    take(new RegExp(String.raw`${LEAD}(?:(next|this) )?${WEEKDAY}\b`, "i"), (m) => {
      const n = DAYS.indexOf(m[2].toLowerCase()) + 1,
        from = later(now.day, first);
      // "Next Friday" is the one of next week. Before the semester begins,
      // the days are those of its first week.
      got.day = m[1]?.toLowerCase() === "next" ? add(from, 7 - dayOfWeek(from) + n) : add(from, (n - dayOfWeek(from) + 7) % 7);
      if (!m[1]) named = got.day;
    });
  }

  // One time ("5pm", "17:00", "at 5", "noon") or two ("2-3pm", "6 to 7:30pm").
  const T = String.raw`(?:(\d{1,2})(?::([0-5]\d))? ?(?:([ap])\.?m\b\.?)?|(noon|midnight))`;
  type Time = { at: number; open?: boolean };
  const read = ([h, m, half, word]: (string | undefined)[], end = false): Time | undefined => {
    if (word) return word.toLowerCase() === "noon" ? { at: 720 } : { at: end ? 1439 : 0 };
    if (!h || +h > (half ? 12 : 23) || (half && !+h)) return undefined;
    const at = (+h % (half ? 12 : 24)) * 60 + +(m ?? 0);
    return half ? { at: at + (half.toLowerCase() === "p" ? 720 : 0) } : { at, open: +h < 13 && +h > 0 && h[0] !== "0" };
  };
  // No a.m. or p.m.: 8 to 11 is morning, the rest is afternoon.
  const likely = (t: Time) => (t.open && t.at < 480 ? t.at + 720 : t.at);
  take(
    new RegExp(String.raw`(?:\b(from|at|by|on|due) |@ ?)*(?<![\w:/.])${T} ?(?:-|–|—|to\b|until\b|till?\b) ?${T}(?![\w:/])`, "i"),
    (m) => {
      const a = read(m.slice(2, 6)),
        b = read(m.slice(6, 10), true);
      const sure = m[1] || m[3] || m[4] || m[5] || m[7] || m[8] || m[9];
      if (!sure || !a || !b) return false;
      if (b.open && !a.open) {
        const same = (b.at % 720) + (a.at < 720 ? 0 : 720);
        b.at = same <= a.at ? same + 720 : same;
      } else if (a.open && !b.open) {
        const same = (a.at % 720) + (b.at < 720 ? 0 : 720);
        a.at = same < b.at ? same : a.at % 720;
      } else if (a.open && b.open) {
        a.at = likely(a);
        b.at = (b.at % 720) + (b.at % 720 > a.at ? 0 : 720);
      }
      got.from = field(a.at);
      got.to = field(Math.min(b.at, 1439));
    },
  );
  const before = String.raw`(?:\b(?:from|at|by|on|due) |@ ?)*`;
  for (const re of [
    String.raw`${before}(?<![\w:/.])(\d{1,2})(?::([0-5]\d))? ?([ap])\.?m\b\.?`,
    String.raw`${before}(?<![\w:/.])(\d{1,2}):([0-5]\d)(?![\w:/])()`,
    String.raw`${before}\b()()()(noon|midnight)\b`,
    String.raw`(?:\b(?:at|by) |@ ?)(\d{1,2})(?![\w:/])`,
  ]) {
    if (!got.from)
      take(new RegExp(re, "i"), (m) => {
        const t = read(m.slice(1), true);
        if (!t) return false;
        got.from = field(likely(t));
      });
  }
  // On a Friday evening, "Fri 5pm" is not today any more.
  if (named && got.from && between(named, now.day) === 0 && (got.to ?? got.from) < field(now.minute)) got.day = add(named, 7);

  const name: [number, number][] = [];
  for (const m of text.matchAll(/[^\0]+/g)) {
    const cut = m.index + m[0].length < text.length ? m[0].replace(/(^|\s)(?:on|at|by|due|from|for)\s*$/i, "$1") : m[0];
    const words = cut.replace(/^[\s,\-–]+|[\s,\-–]+$/g, "");
    if (words) name.push([m.index + m[0].indexOf(words), words.length]);
  }
  const title = name
    .map(([at, n]) => text.slice(at, at + n))
    .join(" ")
    .replace(/\s+/g, " ");
  return {
    ...got,
    ...(got.from && /\b(test|mid-?term|exam)\b/i.test(title) ? { test: true as const } : {}),
    title: title.charAt(0).toUpperCase() + title.slice(1),
    name,
  };
}
