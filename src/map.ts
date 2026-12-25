// The next four weeks as a transit map: a line for each course, a stop for
// each day with something due.

import { boxes, day, isPast, when, type Shown } from "./words";

const DAYS = 28;
const DAY_MS = 86_400_000;
/** The days a label needs, and the most it can have. */
const [LABEL, WIDEST] = [4.6, 8];
const RING = 11;

/** Whole days, so that clock changes don't matter. */
const number = (date: string) => Date.parse(`${date}T00:00:00Z`) / DAY_MS;
const dayOf = (at: string) => number(boxes(at, true).day);
const monday = (n: number) => n - ((((n + 3) % 7) + 7) % 7);
const name = (n: number, options: Intl.DateTimeFormatOptions) =>
  new Intl.DateTimeFormat("en-CA", { timeZone: "UTC", ...options }).format(new Date(n * DAY_MS));

type Course = { code: string; colour: number; items: Shown[]; needed: number; unchecked: boolean };
type Stop = { x: number; items: Shown[]; other: number | null };
type Label = { stop: Stop; above: boolean; from: number; to: number; right: boolean };

function div(className: string, ...children: (Node | string)[]) {
  const node = document.createElement("div");
  node.className = className;
  node.append(...children);
  return node;
}
const percent = (days: number) => `${(days / DAYS) * 100}%`;

/** Where to start: this week, or the week of the next deadline if that is
 * further away than the map reaches. */
export function firstWeek(items: Shown[], now: Date): number {
  const week = monday(dayOf(now.toISOString()));
  const coming = items.filter((m) => m.deadline.due_at && !isPast(m, now)).map((m) => dayOf(m.deadline.due_at!));
  const next = Math.min(...coming);
  return coming.length && next >= week + DAYS ? monday(next) : week;
}

function stopsOf(items: Shown[], start: number): Stop[] {
  const stops = new Map<number, Stop>();
  for (const m of items) {
    const x = dayOf(m.deadline.due_at!) - start + 0.5;
    if (x < 0 || x > DAYS) continue;
    const stop = stops.get(x) ?? { x, items: [], other: null };
    stop.items.push(m);
    if (m.other_date) {
      const other = dayOf(m.other_date.due_at) - start + 0.5;
      if (other !== x && other > 0 && other < DAYS) stop.other = other;
    }
    stops.set(x, stop);
  }
  return [...stops.values()].sort((a, b) => a.x - b.x);
}

/** Puts names under the line, or above it where there is no room. Some get
 * none: the list below has them all. */
function labels(stops: Stop[]): Label[] {
  const placed: Label[] = [];
  const forks = stops.filter((s) => s.other !== null).map((s) => [Math.min(s.x, s.other!), Math.max(s.x, s.other!) + 3]);
  const free = (above: boolean, from: number, to: number) =>
    placed.every((l) => l.above !== above || to <= l.from || from >= l.to) &&
    (above || forks.every(([a, b]) => to <= a || from >= b));
  for (const stop of stops) {
    const right = stop.x + LABEL > DAYS;
    const from = right ? stop.x + 0.5 - LABEL : stop.x - 0.5;
    const above = [false, true].find((a) => free(a, from, from + LABEL));
    if (above !== undefined) placed.push({ stop, above, from, to: from + LABEL, right });
  }
  // Then let each one grow into the room that is left.
  for (const l of placed) {
    while (!l.right && l.to - l.from < WIDEST && l.to + 0.5 <= DAYS) {
      if (!placed.every((o) => o === l || o.above !== l.above || l.to + 0.5 <= o.from || l.from >= o.to)) break;
      if (!l.above && !forks.every(([a, b]) => l.to + 0.5 <= a || l.from >= b)) break;
      l.to += 0.5;
    }
  }
  return placed;
}

function line(d: string, className: string) {
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", d);
  path.setAttribute("class", className);
  path.setAttribute("vector-effect", "non-scaling-stroke");
  return path;
}

function track(course: Course, start: number, now: Date, pick: (m: Shown) => void) {
  const stops = stopsOf(course.items, start);
  const names = labels(stops);
  const y = names.some((l) => l.above) ? 52 : 16;
  const forked = stops.some((s) => s.other !== null);
  const height = y + (names.some((l) => !l.above) ? 54 : forked ? 40 : 18);

  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", `0 0 ${DAYS} ${height}`);
  svg.setAttribute("preserveAspectRatio", "none");
  svg.setAttribute("aria-hidden", "true");
  svg.append(line(`M0 ${y}H${DAYS}`, "line"));

  const box = div("track", svg);
  box.style.height = `${height}px`;
  const place = (node: HTMLElement, x: number, top: number) => {
    node.style.left = percent(x);
    node.style.top = `${top}px`;
    box.append(node);
  };
  for (const { x, items, other } of stops) {
    if (other !== null) {
      const low = y + 26;
      const turn = x + Math.sign(other - x) * Math.min(1, Math.abs(other - x));
      svg.append(line(`M${x} ${y}L${turn} ${low}H${other}`, "line fork"));
      place(div("stop other"), other, low);
      place(div("or", `or ${name(start + other - 0.5, { weekday: "short", day: "numeric" })}`), other, low);
    }
    const stop = document.createElement("button");
    const exam = items.some((m) => m.deadline.sitting);
    stop.className = `stop${exam ? " exam" : ""}${items.every((m) => isPast(m, now)) ? " past" : ""}`;
    const words = items
      .map((m) => `${course.code} ${m.deadline.title}, ${when(m.deadline.due_at!, m.deadline.all_day)}`)
      .join("\n");
    stop.title = words;
    stop.setAttribute("aria-label", words);
    if (items.length > 1) stop.textContent = String(items.length);
    stop.onclick = () => pick(items.find((m) => !isPast(m, now)) ?? items[0]);
    place(stop, x, y);
  }
  for (const { stop, above, from, to, right } of names) {
    const strong = document.createElement("strong");
    strong.textContent = stop.items.map((m) => m.deadline.title).join(", ");
    const date = name(start + stop.x - 0.5, { weekday: "short", day: "numeric" });
    const label = div(`label${above ? " above" : ""}${right ? " right" : ""}`, strong, div("", date));
    label.setAttribute("aria-hidden", "true");
    // Kept inside the map at both ends.
    label.style.left = percent(Math.max(0, from));
    label.style.width = percent(Math.min(DAYS, to) - Math.max(0, from));
    label.style.top = `${above ? y - RING - 40 : y + RING + 4}px`;
    if (stop.items.every((m) => isPast(m, now))) label.classList.add("past");
    box.append(label);
  }
  return { box, y };
}

export function courseMap(
  courses: Course[], start: number, now: Date,
  { pick, move, dates }: { pick: (m: Shown) => void; move: (start: number) => void; dates: (course: string) => void },
): HTMLElement {
  const today = dayOf(now.toISOString()) - start + 0.5;
  const full = (n: number) => name(n, { month: "long", day: "numeric" });
  const heading = document.createElement("h2");
  heading.textContent = `${full(start)} to ${full(start + DAYS - 1)}`;
  const go = (words: string, by: number) => {
    const b = document.createElement("button");
    b.textContent = words;
    b.onclick = () => move(start + by);
    return b;
  };

  const weeks = div("weeks");
  const mark = (x: number, words: string, className: string) => {
    const node = div(className, words && div("", words));
    node.style.left = percent(x);
    weeks.append(node);
  };
  for (let w = 0; w < DAYS; w += 7) {
    // "Today" needs the room of the week before it and the one after.
    const ahead = w + 0.5 - today;
    const hidden = today > 0 && today < DAYS && ahead > -5 && ahead < 7.5;
    mark(w + 0.5, hidden ? "" : name(start + w, { weekday: "short", month: "short", day: "numeric" }), "week");
  }
  if (today > 0 && today < DAYS) {
    mark(today, `Today, ${day(now.toISOString())}`, today > DAYS - 5 ? "week today right" : "week today");
  }

  const rows = courses.map((c) => {
    const end = div("end");
    if (c.unchecked) end.append("Couldn't be checked");
    else if (c.needed) {
      const b = document.createElement("button");
      b.textContent = `${c.needed} need${c.needed > 1 ? "" : "s"} a date`;
      b.onclick = () => dates(c.code);
      end.append(b);
    }
    const { box, y } = track(c, start, now, pick);
    const pill = div("pill", c.code);
    // On the line, wherever it runs.
    for (const side of [pill, end]) side.style.marginTop = `${y - 15}px`;
    return div(
      `course c${c.colour}${c.unchecked ? " unchecked" : ""}${c.needed ? " needed" : ""}`,
      pill, box, end,
    );
  });
  const section = document.createElement("section");
  section.className = "map";
  section.append(div("map-head", heading, go("Earlier", -DAYS), go("Later", DAYS)), div("rows", weeks, ...rows));
  return section;
}
