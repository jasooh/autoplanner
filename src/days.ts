// Days and times, always Waterloo's, whatever the computer is set to. A day is
// "2027-02-05" and a time "17:00", as the Rust side gives them.

export type When = { day: string; time: string | null; until: string | null };
export type Now = { day: string; minute: number };

const TORONTO = new Intl.DateTimeFormat("en-US", {
  timeZone: "America/Toronto",
  hourCycle: "h23",
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
});

export function inWaterloo(at: Date): Now {
  const part = Object.fromEntries(TORONTO.formatToParts(at).map((p) => [p.type, p.value]));
  return { day: `${part.year}-${part.month}-${part.day}`, minute: +part.hour * 60 + +part.minute };
}

// Counting in UTC, so that no day has 23 hours.
const number = (day: string) => Date.parse(`${day}T00:00Z`) / 864e5;
export const add = (day: string, n: number) => new Date((number(day) + n) * 864e5).toISOString().slice(0, 10);
/** How many days from the first to the second. */
export const between = (a: string, b: string) => number(b) - number(a);
/** 1 is Monday, 7 is Sunday. */
export const dayOfWeek = (day: string) => ((number(day) + 3) % 7) + 1;
export const monday = (day: string) => add(day, 1 - dayOfWeek(day));
export const later = (a: string, b: string) => (a > b ? a : b);
export const earlier = (a: string, b: string) => (a < b ? a : b);

const names = (options: Intl.DateTimeFormatOptions) => {
  const format = new Intl.DateTimeFormat("en-US", { timeZone: "UTC", ...options });
  return (day: string) => format.format(new Date(`${day}T00:00Z`));
};
export const weekday = names({ weekday: "long" });
export const short = names({ weekday: "short" });
/** "Feb 5" */
export const date = names({ month: "short", day: "numeric" });
/** "Friday, February 5" */
export const long = names({ weekday: "long", month: "long", day: "numeric" });
const month = names({ month: "long", year: "numeric" });
/** "February 2027", of "2027-02". */
export const monthName = (name: string) => month(`${name}-01`);
export function addMonths(name: string, n: number): string {
  const [y, m] = name.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1 + n, 1)).toISOString().slice(0, 7);
}

export const minutes = (time: string) => +time.slice(0, 2) * 60 + +time.slice(3, 5);
/** "17:00", of 1020. */
export const field = (m: number) => `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
/** "5:00 p.m." */
export const oclock = (m: number) =>
  `${((Math.floor(m / 60) + 11) % 12) + 1}:${String(m % 60).padStart(2, "0")} ${m < 720 ? "a.m." : "p.m."}`;

type Clock = Pick<When, "time" | "until">;
/** "5:00 p.m." or "2:30 p.m. to 3:20 p.m." */
export const spoken = ({ time, until }: Clock) =>
  !time ? "No time given" : until ? `${oclock(minutes(time))} to ${oclock(minutes(until))}` : oclock(minutes(time));
/** The same, but "2:30 to 3:20 p.m." */
export const compact = (when: Clock) => spoken(when).replace(/ ([ap]\.m\.)( to .* \1)$/, "$2");

/** "Fri, Feb 5" */
export const dated = (day: string) => `${short(day)}, ${date(day)}`;
/** "Fri, Feb 5, 5:00 p.m." */
export const full = (when: When) => dated(when.day) + (when.time ? `, ${compact(when)}` : "");

/** When it happens within a day. Work with no time has until the day ends. */
export const starts = (when: When) => (when.time ? minutes(when.time) : 1440);
export const compare = (a: When, b: When) => a.day.localeCompare(b.day) || starts(a) - starts(b);
/** Due at 5:00 means that at 5:01 it is over. A test is over when it ends. */
export const passed = (when: When, now: Now) =>
  when.day < now.day || (when.day === now.day && !!when.time && minutes(when.until ?? when.time) < now.minute);
