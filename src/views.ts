// The three pages and the details, as they stand. Nothing here changes
// anything.
import {
  add,
  between,
  compact,
  date,
  dated as dayName,
  field,
  full,
  later,
  long,
  minutes,
  monday,
  monthName,
  oclock,
  short,
  starts,
  weekday,
  type When,
} from "./days.ts";
import { html, type Html } from "./html.ts";
import {
  abreast,
  byDate,
  group,
  GROUPS,
  hasHours,
  kindName,
  lessonsOn,
  mayBeDue,
  nextLesson,
  question,
  usual,
  type Choice,
  type Fact,
  type Item,
  type Lesson,
  type Said,
} from "./plan.ts";
import { apart, clocks, others } from "./pickers.ts";
import { app, categories, category, colour, dated, free, inList, item, soonest, span } from "./state.ts";
import { and, count, gaps, sentences, type SiteName } from "./words.ts";

export const narrow = matchMedia("(max-width: 919px)");
const pen = html`<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 13.5l.7-3L11 2.7l2.3 2.3-7.8 7.8z"/></svg>`;
const tick = html`<svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 8.5l3.5 3.5 7.5-8"/></svg>`;
const out = html`<svg viewBox="0 0 10 10" width="9" height="9" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M3 1h6v6M9 1L1 9"/></svg>`;
export const site = (name: SiteName) => html`<button data-site="${name}">${name}${out}</button>`;
export const tag = (course: string) => html`<span class="course${colour(course)}" title="${course}">${course}</span>`;
/** Something without a name of its own goes by the first words of Outline. */
export const nameOf = (i: Item) => i.title || (i.need?.says ? `“${clip(i.need.says, 26)}”` : "No name");
/** The start of a text, cut between two words. */
const clip = (text: string, most: number) => (text.length <= most ? text : `${text.slice(0, most + 1).replace(/[\s,;:.(]+\S*$/, "")}…`);

const away = (n: number) => ["Today", "Tomorrow"][n] ?? (n < 0 ? "Past" : `${n} days`);
const left = (n: number) => (n < 0 ? "Past" : n < 2 ? away(n) : `In ${n} days`);
const seat = (i: Item) => {
  if (i.directions.length && !i.room) return i.directions[0];
  return `${i.room ? `Room ${i.room}` : "Room not posted yet"}, ${i.seat ? `seat ${i.seat}` : "seat not posted yet"}`;
};
/** How long is left of today for it. */
const until = (when: When) => {
  if (!when.time) return "Today";
  const m = minutes(when.time) - app.now.minute;
  return m < 0 ? (when.until ? "Now" : "Past") : m < 60 ? `${m} min` : `${Math.floor(m / 60)} h${m % 60 ? ` ${m % 60} min` : ""}`;
};
/** The dates that are in question besides the one it is listed under. */
const rest = (i: Item): Said[] => (i.open ? i.two : i.clash).filter((s) => s.when.day !== i.at!.day || s.when.time !== i.at!.time);

// The details. Each fact can be changed on its own, where it stands.
type Part = Fact | "day" | "time";
function piece(i: Item, name: Part, label: string, value: Html | string) {
  const top = name === "title" && !(narrow.matches && app.tab === "list");
  const kind = `piece${top ? " name" : ""}`,
    above = top ? "" : html`<span>${label}</span>`;
  return app.editing?.part === name && app.editing.id === i.id
    ? html`<form class="${kind} typing" data-css="height: ${app.editing.high}px"><label>${above}<input name="${name}" aria-label="${label}" value="${i[name as Fact] ?? ""}" autocomplete="off" maxlength="200"></label><button aria-label="Save">${tick}</button></form>`
    : html`<button class="${kind}" data-piece="${name}">${above}<b>${value}</b>${pen}</button>`;
}
const fact = (name: string, value: Html | string | null | false | undefined) =>
  value ? html`<div><dt>${name}</dt><dd>${value}</dd></div>` : "";
const two = (i: Item) =>
  i.picked
    ? html`<div class="two"><p>You chose ${long((i.ext ?? i.when)!.day)}. ${sentences(i.two.map((s) => `${s.from} says ${full(s.when)}`))}</p><button class="link" data-do="unanswer">Undo</button></div>`
    : html`<div class="two">${i.two.map((s, n) => html`<button class="date" data-use="${n}">${s.from} says<b>${long(s.when.day)}${s.when.time && html`<br>${oclock(minutes(s.when.time))}`}</b><span>Use</span></button>`)}
      <button class="link" data-piece="day">Another date</button></div>`;

/** An extension is not a correction: it keeps the day it was due before. A
 * day she asked for counts for nothing until it is approved. */
function deals(i: Item) {
  const all = [i.when!, ...i.clash.map((s) => s.when)];
  const clash = i.clash.map(
    (s, n) =>
      html`<div class="deal"><p><span>${s.from} now says</span>${full(s.when)}</p>${
        n ? "" : html`<button data-do="keep">Keep ${apart(i.when!, all)}</button>`
      }<button data-clash="${n}">Use ${apart(s.when, all)}</button></div>`,
  );
  const differs = i.differs.map(
    (d) => html`<div class="deal"><p><span>${d.from} now says</span>${d.what === "seat" ? "Seat" : "Room"} ${d.value}</p>
    <button data-hers="${d.what}">Keep yours</button><button data-theirs="${d.what}">Use this</button></div>`,
  );
  const ext =
    i.ext &&
    !i.clash.length &&
    html`<div class="deal"><p><span>Extended</span>Was due ${dayName(i.ext.day)}</p><button class="link" data-do="end_extension">Undo</button></div>`;
  const ask =
    i.ask &&
    !i.clash.length &&
    html`<div class="deal"><p><span>Asked for</span>${dayName(i.ask.day)}</p><button data-do="approve">Approved</button><button data-do="refuse">Not approved</button><button class="link" data-extend>Another day</button></div>`;
  return html`${clash}${differs}${ext}${ask}`;
}
/** A test is over by itself. */
export const canFinish = (i: Item) => !i.test && !!i.when;
/** Nobody gives extensions on her own things. She just moves them. */
const extendable = (i: Item) =>
  !category(i.course) &&
  !i.done &&
  !!i.when &&
  !i.clash.length &&
  !i.ask &&
  !i.open &&
  i.when.day < span().last &&
  soonest() <= span().last;
function origin(i: Item) {
  const w = i.was;
  // Both dates, and whose they are, are right below.
  if (!w && i.open) return html``;
  if (!w)
    return html`${fact("From", i.added ? "You" : i.picked && !i.two.length ? html`You chose the date<br><button class="link" data-do="unanswer">Undo</button>` : (i.from ?? "You"))}`;
  const base = i.ext ?? i.when;
  const said = [
    w.title !== i.title && w.title,
    w.when && (w.when.day !== base?.day || w.when.time !== base?.time) && full(w.when) + (w.when.time ? "" : ", no time"),
    w.room !== i.room && `room ${w.room ?? "not posted"}`,
    w.seat !== i.seat && `seat ${w.seat ?? "not posted"}`,
  ].filter((x): x is string => !!x);
  return fact(
    i.from ? `${i.from} says` : "Before your changes",
    html`${said.map((s) => html`${s}<br>`)}<button class="link" data-do="restore">Undo my changes</button>`,
  );
}
export function details(i: Item) {
  // Hers, even while a site says something else.
  const when = i.open ? i.at! : i.when!;
  return html`<div class="look">${piece(i, "title", "Name", i.title)}<p>${i.course}</p>
    <div class="pieces">${piece(i, "day", "Date", html`${dayName(when.day)}<br><small>${left(between(app.now.day, when.day))}</small>`)}${piece(i, "time", "Time", when.time ? compact(when) : "No time given")}${
      i.test && [piece(i, "room", "Room", i.room ?? "Not posted"), piece(i, "seat", "Seat", i.seat ?? "Not posted")]
    }</div>
    <dl>${fact("Row", i.sequence)}${i.directions.length > 0 && fact("Way", html`${i.directions.map((d) => html`${d}<br>`)}`)}${fact("Worth", i.worth)}${
      i.closes && (i.closes.day !== when.day || i.closes.time !== when.time) && fact("Closes", full(i.closes))
    }${origin(i)}</dl>
    ${!i.done && i.two.length > 0 && !i.was && two(i)}${!i.done && deals(i)}
    <div class="tools">${canFinish(i) && html`<button class="finish" data-do="${i.done ? "undone" : "done"}">${i.done ? "Not done" : "Mark done"}</button>`}${extendable(i) && html`<button data-extend>Extension</button>`}<button class="delete" data-do="delete">Delete</button></div></div>`;
}
export const lessonDetails = (l: Lesson) => html`<div class="look"><h2>${l.kind}</h2><p>${l.course}</p>
  <dl>${fact("Date", dayName(l.day))}${fact("Time", compact({ time: field(l.from), until: field(l.to) }))}${fact("Room", l.room)}${fact(
    "Every",
    l.often.length > 0 && l.often.map((n) => short(add("2027-01-03", n))).join(", "),
  )}${fact("Section", l.section)}${fact("From", "Outline")}</dl></div>`;

// The list.
const plus = html`<button class="add" data-add="">+ Add</button>`;
function flags(i: Item) {
  const hers = i.at === i.when;
  const clash =
    i.clash.length > 0 &&
    (hers
      ? i.clash.map(
          (s) => html`<span class="flag">${s.from} now says ${s.when.day === i.when!.day ? full(s.when) : date(s.when.day)}</span>`,
        )
      : html`<span class="flag">${i.clash[0].from} says this now. Yours was ${date(i.when!.day)}</span>`);
  return html`${i.open && html`<span class="flag">Two dates found</span>`}${clash}${i.differs.map(
    (d) => html`<span class="flag">${d.from} now says ${d.what} ${d.value}</span>`,
  )}${
    i.ext && !i.clash.length && html`<span class="moved">Extended, was ${date(i.ext.day)}</span>`
  }${i.ask && html`<span class="moved">Asked for ${dayName(i.ask.day)}</span>`}`;
}
export const isOpen = (i: Item) => i.id === app.chosen && !(narrow.matches && app.shut);
const box = (i: Item) =>
  html`<button class="box" role="checkbox" data-tick="${i.id}" aria-checked="${i.done}" aria-label="${nameOf(i)}, done">${tick}</button>`;
const row = (i: Item) => {
  const at = i.at!,
    n = between(app.now.day, at.day);
  return html`<li>${canFinish(i) && box(i)}<button data-id="${i.id}" data-course="${i.course}" aria-pressed="${isOpen(i)}">
      <span class="day">${dayName(at.day)}</span>${tag(i.course)}
      <span class="what"><strong>${i.title}</strong>${i.test && html`<span class="place">${seat(i)}</span>`}${!i.done && flags(i)}</span>
      <span class="time">${at.time ? html`${oclock(minutes(at.time))}${at.until && html`<small>to ${oclock(minutes(at.until))}</small>`}` : "No time given"}</span><span class="away">${i.done ? "Done" : i.past ? "Past" : n ? away(n) : until(at)}</span></button>
    ${narrow.matches && isOpen(i) && html`<div class="detail inside">${details(i)}</div>`}</li>`;
};
export function list(typing: boolean) {
  const mine = (i: Item) => !app.only || i.course === app.only,
    all = inList().filter(mine);
  const past = dated()
    .filter((i) => mine(i) && !i.done && !all.includes(i))
    .reverse();
  const done = app.items.filter((i) => i.done && !i.gone && mine(i));
  const gone = app.items.filter((i) => i.gone && mine(i));
  const dropped = app.only ? [] : app.saved.categories.filter((c) => c.gone && c.holds > 0);
  const groups = GROUPS.map((name) => {
    const here = all.filter((i) => group(i, app.now) === name);
    return here.length > 0 && html`<h2>${name}</h2><ul class="rows${name === "Today" ? " hot" : ""}">${here.map(row)}</ul>`;
  });
  return html`${!typing && plus}${all.length ? groups : html`<p class="empty">${app.saved.last_checked ? `Nothing left${app.only && ` for ${app.only}`}` : "Your deadlines will show up here"}</p>`}
    ${
      done.length > 0 &&
      html`<details class="bin done-list"${app.doneOpen ? html` open` : ""}><summary>${done.length} done</summary><ul class="rows">${byDate(done).reverse().map(row)}${done
        .filter((i) => !i.at)
        .map(
          (i) =>
            html`<li>${box(i)}<div class="dateless"><span class="day">No date</span>${tag(i.course)}<strong>${nameOf(i)}</strong></div></li>`,
        )}</ul></details>`
    }
    ${past.length > 0 && html`<details class="bin past-list"${app.pastOpen ? html` open` : ""}><summary>${past.length} past</summary>${past.some(canFinish) && html`<button class="link" data-finish-past>Mark all done</button>`}<ul class="rows">${past.map(row)}</ul></details>`}
    ${
      gone.length + dropped.length > 0 &&
      html`<details class="bin gone-list"${app.binOpen ? html` open` : ""}><summary>${gone.length + dropped.length} deleted</summary><ul>${dropped.map(
        (c) =>
          html`<li><span>Category</span><span class="course c${c.colour}" title="${c.name}">${c.name}</span><b>${count(c.holds, "thing")}</b><button class="link" data-put-category="${c.id}" aria-label="Put back ${c.name}">Put back</button></li>`,
      )}${gone.map(
        (i) =>
          html`<li><span>${i.at ? dayName(i.at.day) : "No date"}</span>${tag(i.course)}<b>${nameOf(i)}</b><button class="link" data-put="${i.id}" aria-label="Put back ${nameOf(i)}">Put back</button></li>`,
      )}</ul></details>`
    }`;
}

// The calendar. Whole weeks from Monday, so a week here is the same week as in
// the list.
type Cell = { kind?: string; inside: Html | Html[]; note?: Html | string | false };
function monthOf(name: string, cell: (day: string) => Cell, keys = false) {
  const cells: Html[] = [],
    today = app.now.day;
  for (let day = monday(`${name}-01`); day.slice(0, 7) <= name || cells.length % 7; day = add(day, 1)) {
    const { kind = "", inside, note } = cell(day);
    const label = keys && dayLabel(day);
    cells.push(
      html`<td data-day="${day}" ${label} class="${day === today ? "today" : day < today ? "past" : ""}${day.slice(0, 7) !== name && " other"}${free(day) && " free"} ${kind}"><span class="n">${+day.slice(8)}</span>${note}${inside}</td>`,
    );
  }
  return html`<table class="cal"><thead><tr>${["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map((w) => html`<th scope="col">${w}</th>`)}</tr></thead><tbody>${Array.from(
    { length: cells.length / 7 },
    (_, k) => html`<tr>${cells.slice(k * 7, k * 7 + 7)}</tr>`,
  )}</tbody></table>`;
}
/** The day that the keyboard is on. Tab gets to one day of a page, and the
 * arrows to the others. */
export function cursor(): string {
  const { first, last } = span(),
    week = app.view === "week",
    from = week ? app.week : `${app.month}-01`,
    to = week ? add(app.week, 6) : `${app.month}-31`;
  const here = (day: string | undefined) => !!day && day >= from && day <= to && day >= first && day <= last;
  return [app.day, item(app.chosen)?.at?.day, lessonOf(app.chosen)?.day, app.now.day].find(here) ?? later(from, first);
}
function dayLabel(day: string) {
  const { first, last } = span();
  if (day < first || day > last) return html``;
  const n = on(day).filter((x) => !x.i.done).length;
  return html`tabindex="${day === cursor() ? 0 : -1}" aria-label="${weekday(day)}, ${date(day)}, ${n ? `${n} due` : "nothing due"}"`;
}
/** What is on a day, and what may be, while its dates are in question. */
function on(day: string): { i: Item; sure: boolean }[] {
  return dated()
    .filter((i) => !app.only || i.course === app.only)
    .flatMap((i) => {
      const hers = i.open ? i.at! : i.when!;
      if (hers.day === day) return [{ i, sure: !i.open || i.done }];
      return !i.past && !i.done && rest(i).some((s) => s.when.day === day) ? [{ i, sure: false }] : [];
    });
}
const chip = (
  { i, sure }: { i: Item; sure: boolean },
  day: string,
  kind = "",
) => html`<button data-id="${i.id}" class="${kind}${i.test ? " test" : ""}${colour(i.course)}${sure ? "" : " maybe"}${i.done ? " done" : ""}" aria-pressed="${i.id === app.chosen}"
  aria-label="${i.title}, ${i.course}${i.test ? ", test" : ""}, ${sure ? "" : "may be due "}${weekday(day)}, ${date(day)}${i.done ? ", done" : ""}"><b>${i.course}</b><span>${sure ? "" : "? "}${i.title}</span></button>`;
const plusHere = (day: string) =>
  free(day) && html`<button class="plus" data-add="${day}" tabindex="-1" aria-label="Add to ${weekday(day)}, ${date(day)}">+</button>`;
const heading = (name: string, first: boolean, last: boolean, now: boolean) => html`<div class="month"><h2>${name}</h2>
  <div class="views" role="group" aria-label="Show">${(["week", "month"] as const).map((v) => html`<button data-view="${v}" aria-pressed="${v === app.view}">${v === "week" ? "Week" : "Month"}</button>`)}</div>
  <button data-step="-1"${first ? html` disabled` : ""}>Previous</button><button data-today${now || app.now.day < span().first || app.now.day > span().last ? html` disabled` : ""}>Today</button><button data-step="1"${last ? html` disabled` : ""}>Next</button>${plus}</div>`;

function calendarWeek() {
  const { first, last } = span(),
    week = Array.from({ length: 7 }, (_, n) => add(app.week, n)),
    { lessons } = app.saved;
  const classes = (day: string) => lessonsOn(lessons, day).filter((l) => !app.only || l.course === app.only);
  const busy = (day: string) => on(day).length + classes(day).length > 0;
  const days = week.filter((_, n) => n < 5 || busy(week[5]) || busy(week[6]));
  const onHours = (x: { i: Item; sure: boolean }) => x.sure && hasHours({ ...x.i, at: x.i.when });
  const spanOf = (w: When) => {
    const from = minutes(w.time!);
    return { from, to: w.until ? minutes(w.until) : Math.min(from + 60, 1440) };
  };
  const events = days.map((day) =>
    abreast([
      ...classes(day).map((l) => ({
        id: l.id,
        course: l.course,
        small: l.room ?? l.kind,
        name: `${l.kind}, ${l.course}`,
        test: false,
        done: false,
        from: l.from,
        to: l.to,
      })),
      ...on(day)
        .filter(onHours)
        .map(({ i }) => ({
          id: i.id,
          course: i.course,
          small: i.title,
          name: `${i.title}, ${i.course}${i.done ? ", done" : ""}`,
          test: i.test,
          done: i.done,
          ...spanOf(i.when!),
        })),
    ]),
  );
  // The same hours every week, so nothing jumps from one week to the next.
  const hours = [
    ...lessons.map((l) => ({ from: minutes(l.from), to: minutes(l.until) })),
    ...dated()
      .filter((i) => onHours({ i, sure: !i.open || i.done }))
      .map((i) => spanOf(i.when!)),
  ];
  const open = Math.floor(Math.min(...hours.map((e) => e.from), 9 * 60) / 60),
    close = Math.ceil(Math.max(...hours.map((e) => e.to), 17 * 60) / 60);
  const px = (m: number) => Math.round(m * 0.85),
    end = days.at(-1)!,
    { now } = app;
  return html`${heading(`${date(app.week)} to ${app.week.slice(5, 7) === end.slice(5, 7) ? +end.slice(8) : date(end)}`, app.week <= monday(first), app.week >= monday(last), app.week === monday(now.day))}
    ${unsettled().length > 0 && html`<p class="pick-section"><button class="link" data-sections>Pick your sections</button> to see all your classes.</p>`}
    <div class="week" data-css="--days: ${days.length}">
      <span></span>${days.map((day) => html`<h3 class="${day === now.day ? "today" : ""}">${short(day)} <span class="n">${+day.slice(8)}</span></h3>`)}
      <span class="hour">Due</span>${days.map(
        (day) =>
          html`<div class="due${free(day) && " free"}" data-day="${day}" role="group" ${dayLabel(day)}>${plusHere(day)}${on(day)
            .filter((x) => !onHours(x))
            .map((x) => chip(x, day))}</div>`,
      )}
      <div class="hours" data-css="height: ${px((close - open) * 60)}px">${Array.from(
        { length: close - open },
        (_, n) => html`<span data-css="top: ${px(n * 60)}px">${((open + n + 11) % 12) + 1} ${open + n < 12 ? "a.m." : "p.m."}</span>`,
      )}</div>
      ${days.map(
        (day, n) =>
          html`<div class="hold${day === now.day && " today"}${free(day) && " free"}" data-day="${day}" data-open="${open}" data-css="--hour: ${px(60)}px">${
            !n &&
            !events.flat().length &&
            !category(app.only) &&
            html`<p class="none">${app.only ? `No ${app.only} classes this week` : "No classes this week"}</p>`
          }${events[n].map(
            (e) =>
              html`<button data-id="${e.id}" class="${e.of > 1 && "shared "}${e.test && "test"}${colour(e.course)}${e.done && " done"}" aria-pressed="${e.id === app.chosen}"
          data-css="top: ${px(e.from - open * 60)}px; height: ${px(e.to - e.from)}px${e.of > 1 ? `; left: calc(${(e.lane / e.of) * 100}% + 3px); right: calc(${(1 - (e.lane + 1) / e.of) * 100}% + ${e.lane + 1 < e.of ? 0 : 3}px)` : ""}"
          aria-label="${e.name}, ${weekday(day)} ${oclock(e.from)}"><b>${e.course}</b><span>${e.small}</span></button>`,
          )}${
            day === now.day &&
            now.minute > open * 60 &&
            now.minute < close * 60 &&
            html`<i data-css="top: ${px(now.minute - open * 60)}px"></i>`
          }</div>`,
      )}
    </div>`;
}
const calendarMonth =
  () => html`${heading(monthName(app.month), app.month <= span().first.slice(0, 7), app.month >= span().last.slice(0, 7), app.month === app.now.day.slice(0, 7))}
  ${monthOf(app.month, (day) => ({ inside: on(day).map((x) => chip(x, day, "ev")), note: plusHere(day) }), true)}`;
export const calendar = () => (app.view === "week" ? calendarWeek() : calendarMonth());

// The band: everything due today, then the next test after today.
const whenever = (w: When) => {
  const n = between(app.now.day, w.day);
  return n === 0
    ? starts(w) >= 17 * 60
      ? "tonight"
      : "today"
    : n === 1
      ? "tomorrow"
      : n < 7
        ? `on ${weekday(w.day)}`
        : `on ${dayName(w.day)}`;
};
export function band() {
  const { now } = app,
    due = app.items.filter((i) => i.at && mayBeDue(i, now.day, now)).sort((a, b) => starts(a.at!) - starts(b.at!));
  const ahead = dated().filter((i) => !i.past && !i.done),
    test = ahead.find((i) => i.test && i.at!.day > now.day),
    next = ahead.find((i) => !i.test && i.at!.day > now.day);
  const go = (i: Item) => html`<button data-go="${i.id}">${i.title}</button>`;
  const sure = (i: Item) => !i.open && !i.clash.length;
  const facts = (i: Item) =>
    i.test
      ? html`${i.course}, ${i.at!.time ? compact(i.at!) : "no time given"}<br><strong>${seat(i)}</strong>`
      : `${i.course}, ${i.at!.time ? `${i.at!.until ? "" : "by "}${compact(i.at!)}` : "no time given"}`;
  const is = (i: Item) => (i.test || i.at!.until ? "is" : "is due");
  const conflict = (i: Item) => {
    const said = i.open ? i.two : [{ from: "Yours", when: i.when! }, ...i.clash];
    return html`${i.course}. ${sentences(said.map((s) => `${s.from}${s.from === "Yours" ? " is" : " says"} ${full(s.when)}`))}`;
  };
  const [first] = due;
  const today = !due.length
    ? html`<h1>Nothing is due today</h1>${next && html`<p>${go(next)} ${is(next)} ${whenever(next.at!)}</p>`}`
    : due.length > 1
      ? html`<h1>${count(due.length, "thing")} ${due.every(sure) ? "are" : "may be"} due today</h1><p>${due.map((i, n) => html`${n > 0 && (n === due.length - 1 ? " and " : ", ")}${go(i)}`)}</p>`
      : html`<h1>${go(first)} ${sure(first) ? is(first) : "may be due"} today</h1><p>${sure(first) ? facts(first) : conflict(first)}</p>`;
  return html`<div>${today}</div>${test && html`<div><h1>${go(test)} is ${whenever(test.at!)}</h1><p>${facts(test)}</p></div>`}`;
}
/** The class she is in or goes to next, with how long until it starts. */
export function upcoming() {
  const { now } = app,
    l = nextLesson(app.saved.lessons, now, span().last);
  if (!l) return html``;
  const n = between(now.day, l.day),
    wait = l.from - now.minute;
  const start =
    n > 6
      ? dayName(l.day)
      : n > 1
        ? `${weekday(l.day)} at ${oclock(l.from)}`
        : n
          ? `tomorrow at ${oclock(l.from)}`
          : wait <= 0
            ? `until ${oclock(l.to)}`
            : wait < 60
              ? `in ${count(wait, "minute")}`
              : `at ${oclock(l.from)}`;
  return html`<button data-lesson="${l.id}">${tag(l.course)} <strong>${start}</strong> ${l.room}</button>`;
}

// Needs attention: pick the work on the left, then its day on the same
// calendar as the Calendar tab. The list only names things. What is known
// about one shows once it is open.
/** What she settled just now stays in its place, with a way back. */
export const settled = new Map<string, { kind: "date" | "two" | "clash" | "differs"; undo?: { id: number; rev: number } }>();
/** The order things came in, so that nothing jumps when one is settled. */
export const order: string[] = [];
/** On the calendar as something else, but she wants to give it a date. */
export const asked = new Set<string>();
export function wanted(): Item[] {
  const all = app.items.filter((i) => !i.gone && (pending(i) || (settled.has(i.id) && i.at)));
  for (const i of all) if (!order.includes(i.id)) order.push(i.id);
  return all.sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id));
}
export const pending = (i: Item) => question(i) !== null || (asked.has(i.id) && !!i.need && !i.gone && !i.done && !i.past);
/** Still up to her. What she doesn't know yet waits, and stops counting. */
export const unsure = (i: Item) => pending(i) && !i.need?.later;
export const unsettled = (): Choice[] => app.saved.sections.filter((c) => !c.chosen);
const missing = () => gaps(app.saved.reports, app.saved.problems, app.saved.unread);
export const waiting = () => wanted().filter(unsure).length + unsettled().length + (missing().length ? 1 : 0);
export const sectionId = (c: Choice) => `section/${c.course}/${c.kind}`;
/** Everything on the page, from top to bottom, and whether it needs her. */
export const tasks = (): { id: string; open: boolean }[] => [
  ...unsettled().map((c) => ({ id: sectionId(c), open: true })),
  ...(missing().length ? [{ id: "gaps", open: true }] : []),
  ...wanted().map((i) => ({ id: i.id, open: unsure(i) })),
];

export type Hint = { when: { day: string; time: string | null }; from: string; hers?: true; n?: number };
export function hints(i: Item): Hint[] {
  if (i.need) return i.need.days.map((when) => ({ when, from: "Outline" }));
  if (i.open) return i.two.map((s) => ({ when: s.when, from: s.from }));
  return i.clash.length
    ? [{ when: i.when!, from: "Yours", hers: true }, ...i.clash.map((s, n) => ({ when: s.when, from: s.from, n }))]
    : [];
}
/** Why it is here, in a word or two. */
function reason(i: Item): string {
  if (i.need) return i.need.line ? "Is this a deadline?" : "No date";
  return i.open ? "Two dates" : i.clash.length ? "New date" : `New ${i.differs[0]?.what ?? "room"}`;
}
/** Outlines can have a whole paragraph in one place. Only the part around the
 * date shows at first. */
const DATE =
  /\b(?:jan|feb|mar|apr|may|june?|july?|aug|sept?|oct|nov|dec)[a-z]*\.? \d{1,2}(?:st|nd|rd|th)?\b(?:(?: ?[-–] ?| to )(?:[a-z]{3,9}\.? )?\d{1,2}(?:st|nd|rd|th)?\b)?|\b\d{1,2} (?:jan|feb|mar|apr|may|june?|july?|aug|sept?|oct|nov|dec)[a-z]*\b/gi;
export const whole = new Set<string>();
function quote(i: Item): Html | string {
  const says = i.need?.says;
  if (!says) return "";
  const long = says.length > 150 && !whole.has(i.id),
    at = says.search(DATE);
  const from = long && at > 90 ? says.indexOf(" ", at - 50) + 1 : 0;
  const text = long ? clip(says.slice(from), 130) : says;
  const parts: (Html | string)[] = [];
  let end = 0;
  for (const m of text.matchAll(DATE)) {
    parts.push(text.slice(end, m.index), html`<mark>${m[0]}</mark>`);
    end = m.index + m[0].length;
  }
  return html`<p>${from > 0 && "…"}${parts}${text.slice(end)}${long && html` <button class="link" data-all="${i.id}">Read all</button>`}</p>`;
}
export const names = new Map<string, string>();
const SITES = ["LEARN", "Outline", "Odyssey", "Crowdmark"];
function sheet(i: Item) {
  const waits = pending(i),
    kind = question(i) ?? (waits ? "date" : null),
    good = waits ? hints(i) : [],
    held = waits ? "" : (i.at?.day ?? "");
  const from = [...new Set(good.length ? good.map((h) => h.from) : [i.from ?? ""])].filter((f): f is SiteName => SITES.includes(f));
  if (kind === "differs") {
    return html`<div class="sheet"><div class="ask"><h2>Which ${i.differs[0].what} is right for ${i.title}?</h2><div class="sites">${from.map(site)}</div></div>
      ${i.differs.map((d) => html`<div class="picks"><button data-hers="${d.what}" data-need="${i.id}">Yours<b>${i[d.what] ?? "None"}</b></button><button data-theirs="${d.what}" data-need="${i.id}">${d.from}<b>${d.value}</b></button></div>`)}</div>`;
  }
  app.sheet ??= (held || good.map((h) => h.when.day).find((d) => d >= app.now.day) || good[0]?.when.day || soonest()).slice(0, 7);
  const { sheet: month } = app,
    earliest = [soonest(), ...good.map((h) => h.when.day)].sort()[0].slice(0, 7);
  const days = good.map((h) => h.when.day),
    inMonth = (d: string | undefined) => d?.startsWith(month) && (free(d) || days.includes(d));
  const key = [app.day, held, ...days, soonest()].find(inMonth) ?? `${month}-01`;
  const cell = (day: string): Cell => {
    const here = good.filter((h) => h.when.day === day),
      due = others(day, i.id),
      mine = day === held;
    return {
      kind: here.length ? "hint" : "",
      note: !!kind && !i.need && here.length > 0 && html`<em>${and([...new Set(here.map((h) => h.from))])}</em>`,
      inside: html`${mine && html`<span class="ev mine${i.test && " test"}${colour(i.course)}"><b>${i.course}</b><span>${i.title}</span></span>`}${due.map(
        (x) => html`<span class="ev${x.test && " test"}${colour(x.course)}"><b>${x.course}</b><span>${x.title}</span></span>`,
      )}
        ${(free(day) || here.length > 0) && html`<button class="cover" data-answer="${day}" data-need="${i.id}" tabindex="${day === key ? 0 : -1}" aria-pressed="${mine}" aria-label="${weekday(day)}, ${date(day)}${here.length > 0 && `, from ${and(here.map((h) => h.from))}`}, ${due.length} due"></button>`}`,
    };
  };
  const line = kind === "date" && i.need!.line,
    name = nameOf(i);
  return html`<div class="sheet${kind && !good.length ? " anywhere" : ""}"><div class="ask"><h2>${line && !i.title ? "Is this a deadline?" : kind === "clash" || kind === "two" ? `Which date is right for ${name}?` : kind ? `When is ${name} due?` : `${name} is due ${dayName(held)}`}</h2>
      <div class="sites">${kind === "date" && html`${unsure(i) && html`<button class="plain" data-later="${i.id}">Don't know yet</button>`}<button class="plain" data-not="${i.id}">Not a deadline</button>`}${from.map(site)}</div></div>
    ${kind === "date" && (i.need!.says || line) && html`<div class="says">${quote(i)}${line && html`<label>Name<input name="called" data-called="${i.id}" value="${names.get(i.id) ?? i.title}" autocomplete="off" maxlength="200"></label>`}</div>`}
    ${(kind === "two" || kind === "clash") && html`<div class="picks">${good.map((h, n) => html`<button data-pick="${n}" data-need="${i.id}">${h.from}<b>${full(h.when as When)}</b></button>`)}</div>`}
    <div class="month"><h3>${monthName(month)}</h3>
      <button data-sheet="-1"${month <= earliest ? html` disabled` : ""}>Previous</button><button data-sheet="1"${month >= span().last.slice(0, 7) ? html` disabled` : ""}>Next</button></div>
    ${monthOf(month, cell)}</div>`;
}
/** "Mon, Wed, Fri 11:30 a.m. to 12:20 p.m." */
export const meets = (m: Pick<Choice["sections"][number][1][number], "days" | "dates" | "from" | "until">) =>
  `${m.days.map((n) => short(add("2027-01-03", n))).join(", ") || date(m.dates[0]?.[0] ?? span().first)} ${compact({ time: m.from, until: m.until })}`;
/** The sections by when they meet, earliest first. Big classes have several at
 * the same time, which only their number and room tell apart. */
export function sectionPicker(c: Choice) {
  const times = new Map<string, { at: string; when: string[]; all: { name: string; rooms: string }[] }>();
  for (const [name, m] of c.sections) {
    const when = [...new Set(m.map(meets))],
      key = when.join("|");
    const at = m.map((x) => `${x.from} ${x.days.join("")}`).sort()[0] ?? "";
    if (!times.has(key)) times.set(key, { at, when, all: [] });
    times.get(key)!.all.push({ name, rooms: [...new Set(m.flatMap((x) => x.room ?? []))].join(", ") });
  }
  return html`<div class="sections">${[...times.values()]
    .sort((a, b) => a.at.localeCompare(b.at))
    .map(
      (t) =>
        html`<div role="group" aria-label="${t.when.join(", ")}"><h3>${t.when.map((w) => html`<span>${w}</span>`)}</h3>${t.all.map(
          (x) =>
            html`<button data-section="${x.name}" data-of="${c.course}" data-kind="${c.kind}" aria-pressed="${x.name === c.chosen}"><b>${x.name}</b><span>${x.rooms || "No room"}</span></button>`,
        )}</div>`,
    )}</div>`;
}
export const kindOf = (c: Choice) => kindName(c.kind).toLowerCase();

export function attention(busy: string | undefined) {
  const all = wanted(),
    gap = missing(),
    choices = unsettled(),
    rows = tasks();
  const n = waiting(),
    title = n > 1 ? `${n} things need you` : n ? "One thing needs you" : "Nothing needs a date";
  const noted = app.items.filter((i) => i.need?.noted.length && !i.gone && !i.done && !i.past && !asked.has(i.id));
  const also = html`${app.newer && html`<div class="notice"><h2>${app.newer.name} is listed now</h2><div class="sites"><button class="plain" data-change>Switch semester</button></div></div>`}${
    noted.length > 0 &&
    html`<details class="bin noted-list"${app.notedOpen ? html` open` : ""}><summary>${noted.length} already on your calendar</summary><ul>${noted.map(
      (i) => {
        const as = i.need!.noted.map(item).filter((x) => !!x);
        return html`<li>${tag(i.course)}<b>${nameOf(i)}</b><span>${as.length === 1 ? `${as[0].title}, ${dayName(as[0].at!.day)}` : `${as.length} with dates`}</span><button class="link" data-ask="${i.id}" aria-label="Give ${nameOf(i)} its own date">Give it a date</button></li>`;
      },
    )}</ul></details>`
  }`;
  if (!rows.length) return html`<h2>${title}</h2><div class="alone">${also}</div>`;
  const now = rows.find((r) => r.id === app.at) ?? rows.find((r) => r.open) ?? rows[0];
  app.at = now.id;
  const links = (i: Item) => {
    if (i.need?.later) return html`<button class="link" data-back="${i.id}" aria-label="Undo waiting for ${nameOf(i)}">Undo</button>`;
    if (pending(i)) return "";
    return html`${!i.at?.time && !i.test && html`<button class="link" data-add-time="${i.id}" aria-label="Add a time for ${i.title}">Add time</button> `}<button class="link" data-undo-answer="${i.id}" aria-label="Undo the answer for ${i.title}">Undo</button>`;
  };
  const choice = choices.find((c) => sectionId(c) === now.id),
    i = item(now.id);
  const page = choice
    ? html`<div class="sheet"><div class="ask"><h2>Which ${kindOf(choice)} is yours?</h2></div>${sectionPicker(choice)}</div>`
    : now.id === "gaps"
      ? html`<div class="sheet" id="gaps"><div class="ask"><h2>Something may be missing</h2></div>${gap.map(
          (g) => html`<div class="gap"><p>${g.course && tag(g.course)} ${g.text}</p>
        <div class="sites">${g.retry && html`<button class="plain" data-retry="${g.course ?? ""}"${busy === undefined ? "" : html` disabled`}>${busy === (g.course ?? "") ? "Trying" : "Try again"}</button>`}${g.sites.map(site)}</div></div>`,
        )}</div>`
      : i
        ? sheet(i)
        : "";
  const under = narrow.matches;
  const line = (id: string, badge: Html | string | null, name: string, why: string, sure = false, more: Html | string = "") =>
    html`<li><div class="row"><button data-at="${id}" aria-pressed="${id === app.at}">${
      badge
    }<b>${name}</b><span>${sure ? html`<strong>${why}</strong>` : why}</span></button>${more && html`<span class="more-links">${more}</span>`}</div>${under && id === app.at && page}</li>`;
  return html`<h2>${title}</h2><div class="desk"><div class="waiting"><ul>${choices.map((c) => line(sectionId(c), tag(c.course), `Which ${kindOf(c)}?`, "Pick yours"))}${
    gap.length > 0 &&
    line("gaps", null, "Something may be missing", gap.length === 1 && gap[0].course ? gap[0].course : `${gap.length} not read`)
  }${all.map((i) =>
    line(
      i.id,
      tag(i.course),
      nameOf(i),
      i.need?.later ? "Waiting for a date" : pending(i) ? reason(i) : i.at ? full(i.at) : "No date",
      !!i.need?.later || !pending(i),
      links(i),
    ),
  )}</ul>${also}</div>${!under && page}</div>`;
}

export const filters =
  () => html`<button data-class="" aria-pressed="${!app.only}">${categories().length ? "Everything" : "All classes"}</button>
  <div class="shelf">${[...app.saved.courses, ...categories().map((c) => c.name)].map((c) => {
    const mark = html`<button data-class="${c}" class="${colour(c)}" aria-pressed="${c === app.only}" title="${c}">${c}</button>`;
    return c === app.only && category(c)
      ? html`<div class="open${colour(c)}">${mark}<button class="pen" data-rename="${c}" aria-label="Change ${c}">${pen}</button></div>`
      : mark;
  })}</div><button class="link" data-new-category>+ Category</button><button class="link replay" data-tour>Tutorial</button>`;

/** What the thing is called that an entry belongs to. */
export const belongs = () => (categories().length ? "Class or category" : "Class");
/** Adding from the calendar: a form where the details are. */
export function addForm() {
  const a = app.adding!,
    common = a.course && !a.test ? usual(app.items, a.course) : undefined;
  return html`<form class="edit new" novalidate>
    <label class="wide">Name<input name="title" value="${a.title}" autocomplete="off" maxlength="200"></label>
    <fieldset class="wide"><legend>${belongs()}</legend>${[...app.saved.courses, ...categories().map((c) => c.name)].map((c) => html`<label class="${colour(c)}"><input type="radio" name="course" value="${c}"${c === a.course ? html` checked` : ""}><span title="${c}">${c}</span></label>`)}<button type="button" class="link" data-new-category>+ Category</button></fieldset>
    ${
      !category(a.course) &&
      html`<fieldset class="wide kinds"><legend>Type</legend>${(
        [
          ["", "Work"],
          ["1", "Test"],
        ] as const
      ).map(
        ([v, n]) =>
          html`<label><input type="radio" name="test" value="${v}"${!!v === !!a.test ? html` checked` : ""}><span>${n}</span></label>`,
      )}</fieldset>`
    }
    <div class="label">Date<button type="button" class="box" data-pick>${a.day ? dayName(a.day) : "Pick a date"}</button></div>
    ${clocks(a.from ?? "", a.to ?? "", !!a.test)}
    ${a.test && html`<label>Room<input name="room" value="${a.room ?? ""}" autocomplete="off"></label><label>Seat<input name="seat" value="${a.seat ?? ""}" autocomplete="off"></label>`}
    ${common && html`<button type="button" class="link usual" data-usual="${common}">Usually ${oclock(minutes(common))}</button>`}
    <p class="wrong wide" role="alert"></p>
    <div class="acts wide"><button class="check">Add</button><button type="button" class="plain" data-stop>Cancel</button></div></form>`;
}
/** Which class a class's block stands for. */
export function lessonOf(id: string | undefined): Lesson | undefined {
  const day = id?.startsWith("class/") ? /\/(\d{4}-\d\d-\d\d)\/\d+$/.exec(id)?.[1] : undefined;
  return day ? lessonsOn(app.saved.lessons, day).find((l) => l.id === id) : undefined;
}
