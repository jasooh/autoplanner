// Her planner: draws the page, and does what she clicks.
import { invoke } from "@tauri-apps/api/core";
import { add, addMonths, dated as dayName, earlier, later, monday, type When } from "./days.ts";
import { html, put } from "./html.ts";
import { $, $$, by, move, places, slide, still, turn, wait } from "./motion.ts";
import { apart, choose, clockFor, extend, pickOne } from "./pickers.ts";
import type { Fact, Item } from "./plan.ts";
import {
  act,
  app,
  dated,
  free,
  inList,
  item,
  onRefused,
  show,
  soonest,
  span,
  take,
  undo,
  type Action,
  type Done,
  type Tab,
  type Undo,
} from "./state.ts";
import {
  addForm,
  asked,
  attention,
  band,
  calendar,
  canFinish,
  cursor,
  details,
  filters,
  hints,
  lessonDetails,
  lessonOf,
  list,
  names,
  narrow,
  nameOf,
  order,
  pending,
  settled,
  tasks,
  upcoming,
  waiting,
  whole,
  type Hint,
} from "./views.ts";
import { ghost, line, stop } from "./adding.ts";

const tabs = $$("[role=tab]");
const where = () => (app.tab === "attention" ? "#attention" : narrow.matches && app.tab === "list" ? ".inside" : "main > .detail");
const focus = (what: string) => $(what)?.focus({ preventScroll: true });
/** Which class is being read again, "" for all of them. */
export const reading = { again: undefined as string | undefined };

/** She is in the middle of something that a new page would take away. */
export const occupied = () =>
  !!(
    app.editing ||
    app.adding ||
    app.practice ||
    $(".picker:popover-open:not(.checking)") ||
    document.activeElement?.matches(".says input")
  );

/** What had the focus, as a way to find it again. */
function held(): string | undefined {
  const node = document.activeElement as HTMLElement | null,
    box = node?.closest<HTMLElement>("#list, #calendar, #attention, main > .detail, .filter, .next, .now");
  if (!node || !box) return undefined;
  const root = box.id ? `#${box.id}` : box.localName === "aside" ? "main > .detail" : `.${box.classList[0]}`;
  const data = Object.entries(node.dataset).map(([k, v]) =>
    by(
      k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`),
      v ?? "",
    ),
  );
  return data.length ? `${root} ${node.localName}${data.join("")}` : undefined;
}

export function draw() {
  if (app.incoming && !occupied()) take(app.incoming);
  const last = held(),
    typing = $<HTMLInputElement>(".typing input"),
    typed = typing?.value,
    { first, last: end } = span();
  if (!app.week) show(earlier(later(app.now.day, first), end));
  const mine = (i: Item) => !app.only || i.course === app.only,
    all = inList().filter(mine),
    any = dated().filter(mine);
  const l = app.tab === "calendar" && app.view === "week" ? lessonOf(app.chosen) : undefined;
  const lesson = l && (!app.only || l.course === app.only) ? l : undefined;
  const now = lesson ? undefined : (any.find((i) => i.id === app.chosen) ?? all[0]);
  app.chosen = lesson?.id ?? now?.id;
  if (app.editing && app.editing.id !== app.chosen) app.editing = undefined;

  $(".term").textContent = app.saved.semester?.name ?? "Autoplanner";
  put($(".now"), band());
  put($(".next"), upcoming());
  put($("#list"), list(line.open));
  put($("#calendar"), calendar());
  put($("#attention"), attention(reading.again));
  shelve();
  $(".filter").hidden = app.tab === "attention";
  $(".line").hidden = !(app.tab === "list" && line.open);
  $(".page").classList.toggle("marks", !narrow.matches && app.tab !== "attention");

  const n = waiting(),
    badge = $("#tab-attention b");
  if (badge.textContent && +badge.textContent !== n) move("#tab-attention b", { transform: "scale(1.35)" }, 260);
  badge.textContent = n ? String(n) : "";
  badge.hidden = !n;

  const side = $("main > .detail"),
    form = !!app.adding && app.tab === "calendar";
  put(side, form ? addForm() : lesson ? lessonDetails(lesson) : now ? details(now) : html``);
  side.hidden = app.tab === "attention" || (app.tab === "list" && narrow.matches);
  side.classList.toggle("first", form);
  for (const t of tabs) {
    const on = t.id === `tab-${app.tab}`;
    t.setAttribute("aria-selected", String(on));
    t.tabIndex = on ? 0 : -1;
    $(`#${t.getAttribute("aria-controls")}`).hidden = !on;
  }
  $("main").className = app.tab;
  ghost();
  underline();
  const again = $<HTMLInputElement>(".typing input");
  if (again && typing?.name === again.name) {
    again.value = typed!;
    again.focus({ preventScroll: true });
  }
  if (last && document.activeElement === document.body) focus(last);
}
/** The bookmarks. If there are many they scroll, and stay where they were. */
let opened = "";
function shelve() {
  const at = $(".shelf")?.scrollTop ?? 0;
  put($(".filter"), filters());
  const shelf = $(".shelf"),
    mark = shelf.querySelector<HTMLElement>("[aria-pressed=true]");
  shelf.scrollTop = at;
  if (mark && app.only !== opened) {
    const r = mark.getBoundingClientRect(),
      box = shelf.getBoundingClientRect();
    if (box.height) shelf.scrollTop += Math.min(0, r.top - box.top) + Math.max(0, r.bottom - box.bottom);
  }
  opened = app.only;
}
function underline() {
  const on = $("[role=tab][aria-selected=true]"),
    under = $(".tabs i");
  if (!on) return;
  under.style.width = `${on.offsetWidth}px`;
  under.style.transform = `translateX(${on.offsetLeft}px)`;
}

// Small messages, with a way back.
let fade = 0;
export function toast(text: string, back?: () => unknown) {
  const box = $(".toast");
  clearTimeout(fade);
  box.hidden = false;
  put(box, html`${text}${back && html` <button class="link">Undo</button>`}`);
  if (back)
    box.querySelector("button")!.onclick = () => {
      box.hidden = true;
      back();
    };
  move(".toast", { opacity: 0, transform: "translate(-50%, 8px)" });
  fade = window.setTimeout(hush, 8000);
}
export function hush() {
  clearTimeout(fade);
  $(".toast").hidden = true;
}
onRefused((text) => {
  app.editing = undefined;
  draw();
  toast(text);
});

const position = (name: Tab) => tabs.findIndex((t) => t.id === `tab-${name}`);
export const go = (name: Tab, change: () => void) =>
  app.tab === name ? change() : turn(".page", change, position(name) < position(app.tab));
export const appear = () => move("main > .detail, .inside", { opacity: 0, transform: "translateX(-8px)" }, 140);

export function open(name: Tab) {
  if (app.tab === name) return;
  go(name, () => {
    const day = item(app.chosen)?.at?.day;
    if (name === "calendar" && day) show(day);
    if (name === "attention") {
      if (!tasks().some((t) => t.id === app.at && t.open)) turnedTo(following());
    }
    app.tab = name;
    draw();
  });
  if (name === "attention") toHints();
}
$(".term").onclick = () => {
  if (document.body.classList.contains("setup")) return;
  if (app.adding) stop();
  app.only = "";
  if (app.tab === "list") draw();
  else open("list");
  $("#scroll").scrollTo({ top: 0 });
};
$(".tabs").onclick = ({ target }) => {
  const t = (target as HTMLElement).closest("[role=tab]");
  if (t) open(t.id.slice(4) as Tab);
};
$(".tabs").onkeydown = (e) => {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
  if (!step) return;
  const t = tabs[(tabs.indexOf(e.target as HTMLElement) + step + tabs.length) % tabs.length];
  open(t.id.slice(4) as Tab);
  t.focus();
};

/** Shows where something went. */
export function land(id: string) {
  const here = `#${app.tab} ${by("id", id)}`,
    at = $(here);
  at?.scrollIntoView({ block: "nearest" });
  at?.focus({ preventScroll: true });
  if (app.tab === "list") move(here, { backgroundColor: "#cdbdf5" }, 700);
  else move(here, { transform: "scale(.92)" });
}
/** Opens the week or month that an entry is in, if it isn't on the page. */
export function reveal(id: string) {
  app.chosen = id;
  const i = item(id);
  if (i && app.only && app.only !== i.course) app.only = "";
  draw();
  if (i?.when && app.tab === "calendar" && !$(`#calendar ${by("id", id)}`)) {
    show(i.when.day);
    draw();
  }
}
/** Goes to an entry in the list, wherever she is. */
export function visit(id: string) {
  const i = item(id);
  if (!i) return;
  if (app.adding) stop();
  if (!i.when && !i.done) {
    go("attention", () => {
      app.tab = "attention";
      turnedTo(id);
      draw();
    });
    return focus(by("at", id));
  }
  if (app.only !== i.course) app.only = "";
  if (i.done) app.doneOpen = true;
  else if (i.past && !i.ask) app.pastOpen = true;
  go("list", () => {
    app.tab = "list";
    app.chosen = id;
    app.shut = false;
    draw();
  });
  appear();
  const at = $(`#list ${by("id", id)}`);
  at?.focus({ preventScroll: true });
  at?.scrollIntoView({ block: "nearest" });
}

/** Does something to an entry, and shows where it is then. */
async function answer(i: Item, action: Action, back?: string): Promise<Done | undefined> {
  const before = places(),
    done = await act(i, action);
  if (!done) return;
  const id = done.id ?? i.id,
    now = item(id),
    moved = !!now?.at && (now.at.day !== i.at?.day || now.at.time !== i.at?.time);
  // Unless she has gone on to something else.
  if (now?.gone === false && app.chosen === i.id) app.chosen = id;
  if (app.tab === "calendar" && moved) show(now!.at!.day);
  if (now?.past && !now.done && !now.ask) app.pastOpen = true;
  draw();
  if (moved) {
    if (app.tab === "list") slide(before, 0, id);
    land(id);
  }
  if (back) focus(`${where()} ${back}`);
  return done;
}
const revert = (what: Undo) => async () => {
  if (await undo(what)) draw();
};

/** An answer about an extension or a new date, said in words. */
async function agree(i: Item, action: Action) {
  const done = await answer(i, action);
  const now = done && item(done.id ?? i.id);
  if (!now?.when) return;
  const moved = now.when.day !== i.when!.day || now.when.time !== i.when!.time;
  const when = now.when.day === i.when!.day && moved ? `${dayName(now.when.day)}, ${apart(now.when, [now.when])}` : dayName(now.when.day);
  toast(
    moved ? `${now.title} is now due ${when}` : now.ask ? `Still due ${when} until it's approved` : `Still due ${when}`,
    revert(done!.undo),
  );
  if (!moved) focus(`${where()} [data-extend], ${where()} [data-do]`);
}
function askExtension(link: HTMLElement, i: Item) {
  extend(link, i, (day, approved) => agree(i, approved ? { extend: day } : { ask: day }));
}

async function remove(i: Item) {
  const all = inList().filter((x) => !app.only || x.course === app.only),
    n = all.findIndex((x) => x.id === i.id);
  const near = (all[n + 1] ?? all[n - 1])?.id,
    done = await act(i, "delete");
  if (!done) return;
  Object.assign(app, { editing: undefined, shut: true, chosen: near });
  draw();
  appear();
  toast(`${nameOf(i)} deleted`, () => putBack(item(i.id) ?? i));
  focus(near ? `#${app.tab} ${by("id", near)}` : ".filter button");
}
async function putBack(i: Item) {
  hush();
  const done = await act(i, "put_back");
  if (!done) return;
  const id = done.id ?? i.id;
  if (!item(id)?.when) return draw();
  app.shut = true;
  reveal(id);
  appear();
  land(id);
}

/** Finishes something, or not after all. On the list it goes under what is
 * done, and the focus to the next one. */
async function finish(i: Item, yes: boolean, back = false) {
  const boxes = $$("#list [data-tick]")
      .filter((n) => n.checkVisibility())
      .map((n) => n.dataset.tick),
    at = boxes.indexOf(i.id);
  const near = boxes[at + 1] ?? boxes[at - 1],
    fromBox = !!document.activeElement?.closest("[data-tick]");
  // It is ticked at once, and leaves when she has seen that.
  $(`#list ${by("tick", i.id)}`)?.setAttribute("aria-checked", String(yes));
  const [done] = await Promise.all([act(i, { done: yes }), app.tab === "list" && wait(160)]);
  if (!done) return;
  hush();
  const before = places(),
    now = item(i.id);
  if (now?.past && !now.done && !now.ask) app.pastOpen = true;
  draw();
  slide(before, 0, i.id);
  if (!back) toast(yes ? `${nameOf(i)} is done` : `${nameOf(i)} isn't done yet`, () => finish(item(i.id) ?? i, !yes, true));
  if (app.tab !== "list" || !(fromBox || back)) focus(`${where()} .finish`);
  else focus(back ? `#list ${by("tick", i.id)}` : near ? `#list ${by("tick", near)}` : ".filter button");
}

/** Everything that is past, of what the list shows now. Tests are over by
 * themselves. Undo opens the same ones again. */
async function finishPast(yes: boolean, ids: string[]) {
  const did: string[] = [];
  hush();
  for (const id of ids) {
    const i = item(id);
    if (!i || i.gone || i.done === yes) continue;
    // One that can't be saved says why, and the rest waits for her.
    if (!(await act(i, { done: yes }))) break;
    did.push(id);
  }
  if (!yes) app.pastOpen = true;
  draw();
  if (did.length && yes) toast(`${did.length} marked done`, () => finishPast(false, did));
  focus(yes ? ".done-list summary" : "[data-finish-past]");
}

// Editing where a fact stands. Clicking anywhere else keeps what she typed,
// like Enter does.
function edit(i: Item, part: Fact) {
  app.editing = { id: i.id, part, high: $(`${where()} [data-piece="${part}"]`).getBoundingClientRect().height };
  draw();
  const input = $<HTMLInputElement>(`${where()} .typing input`);
  input.focus({ preventScroll: true });
  input.select();
}
async function keep(back?: string) {
  const { editing } = app,
    input = $<HTMLInputElement>(".typing input"),
    i = item(editing?.id);
  app.editing = undefined;
  if (!editing || !input || !i) return;
  const { part } = editing,
    value = input.value.trim();
  if (value === (i[part] ?? "") || (part === "title" && !value)) draw();
  else await answer(i, { write: { what: part, value } });
  if (back) focus(`${where()} [data-piece="${back}"]`);
}
document.addEventListener(
  "click",
  ({ target }) => {
    if (app.editing && !(target as HTMLElement).closest(".typing")) {
      // The click still does what it is for, on the page as it is now.
      void keep();
    }
  },
  true,
);
$("main").addEventListener("submit", (e) => {
  if (!(e.target as HTMLElement).matches(".typing")) return;
  e.preventDefault();
  void keep(app.editing?.part);
});
$("main").addEventListener("keydown", (e) => {
  if (!app.editing) return;
  const { part } = app.editing;
  if (e.key === "Escape") {
    app.editing = undefined;
    draw();
    focus(`${where()} [data-piece="${part}"]`);
  }
  if (e.key === "Tab") {
    e.preventDefault();
    void keep(part);
  }
});

$(".filter").onclick = ({ target }) => {
  const c = (target as HTMLElement).closest<HTMLElement>("[data-class]")?.dataset.class;
  if (c === undefined) return;
  app.only = c === app.only ? "" : c;
  draw();
  move(`#${app.tab}, main > .detail`, { opacity: 0.25 });
  focus(`.filter ${by("class", c)}`);
};
document.addEventListener("click", ({ target }) => {
  const hit = (target as HTMLElement).closest<HTMLElement>("[data-go], [data-lesson], [data-site]"),
    d = hit?.dataset;
  if (d?.go) return visit(d.go);
  if (d?.site) return void invoke("open_site", { site: d.site }).catch(() => toast(`${d.site} couldn't be opened.`));
  const l = lessonOf(d?.lesson);
  if (!l) return;
  if (app.adding) stop();
  if (app.only !== l.course) app.only = "";
  go("calendar", () => {
    Object.assign(app, { tab: "calendar", view: "week", chosen: l.id });
    show(l.day);
    draw();
  });
  appear();
  focus(`#calendar ${by("id", l.id)}`);
});

const grid = "#calendar > :is(.week, table)";
function changeView(next: "week" | "month") {
  if (next !== app.view)
    turn(
      grid,
      () => {
        // Stay where she is looking. The selected entry only decides the week if
        // it is on the page already.
        const on = item(app.chosen)?.when?.day ?? lessonOf(app.chosen)?.day ?? app.now.day,
          { week, month, now } = app;
        const middle = later(earlier(add(week, 4), span().last), span().first);
        if (next === "month") app.month = (on >= week && on <= add(week, 6) && on <= span().last ? on : middle).slice(0, 7);
        else app.week = monday([on, now.day].find((day) => day.slice(0, 7) === month) ?? `${month}-01`);
        app.view = next;
        draw();
      },
      next === "week",
    );
  focus(`[data-view="${next}"]`);
}
function step(n: number) {
  turn(
    grid,
    () => {
      if (app.view === "week") app.week = add(app.week, 7 * n);
      else app.month = add(`${app.month}-15`, 30 * n).slice(0, 7);
      draw();
    },
    n < 0,
  );
  const same = $<HTMLButtonElement>(`[data-step="${n}"]`);
  (same.disabled ? $(`[data-step="${-n}"]`) : same).focus();
}

$("main").addEventListener("click", ({ target }) => {
  const node = target as HTMLElement;
  if (node.closest("#attention, .new, .typing")) return;
  const box = item(node.closest<HTMLElement>("[data-tick]")?.dataset.tick);
  if (box) return void finish(box, !box.done);
  const put_ = node.closest<HTMLElement>("[data-put]")?.dataset.put;
  if (put_) {
    app.binOpen = true;
    return void putBack(item(put_)!);
  }
  const fold = node.closest("summary")?.parentElement;
  if (fold) {
    const opens = !fold.hasAttribute("open");
    if (fold.matches(".past-list")) app.pastOpen = opens;
    else if (fold.matches(".done-list")) app.doneOpen = opens;
    else app.binOpen = opens;
    return;
  }
  if (node.closest("[data-finish-past]")) {
    const past = dated().filter((i) => i.past && !i.ask && !i.done && canFinish(i) && (!app.only || i.course === app.only));
    return void finishPast(
      true,
      past.map((i) => i.id),
    );
  }
  if (node.closest("[data-sections]")) {
    app.at = undefined;
    return open("attention");
  }
  if (node.closest("[data-today]")) return goTo(app.now.day);
  const hit = node.closest<HTMLElement>(
    "[data-id], [data-step], [data-view], [data-piece], [data-do], [data-use], [data-clash], [data-hers], [data-theirs], [data-extend]",
  );
  if (!hit) return;
  const d = hit.dataset;
  if (d.view) return changeView(d.view as "week" | "month");
  if (d.step) return step(+d.step);
  if (d.id) return select(d.id);
  const i = item(app.chosen);
  if (!i) return;
  const when = i.open ? i.at! : i.when!;
  if (d.piece === "day")
    return choose(hit, when.day, (day) => {
      if (day !== when.day || i.open) void answer(i, { date: { when: { ...when, day } } }, '[data-piece="day"]');
    });
  if (d.piece === "time")
    return clockFor(hit, { ...i, ...when }, (t) => void answer(i, { date: { when: { day: when.day, ...t } } }, '[data-piece="time"]'));
  if (d.piece) return edit(i, d.piece as Fact);
  if (d.use) return void agreeTwo(i, i.two[+d.use].when);
  if (d.clash) return void agree(i, { use: pick(i.clash[+d.clash].when) });
  if (d.hers) return void answer(i, { keep_written: d.hers as Fact });
  if (d.theirs) return void answer(i, { use_written: d.theirs as Fact });
  if ("extend" in d) return askExtension(hit, i);
  if (d.do === "delete") return void remove(i);
  if (d.do === "done" || d.do === "undone") return void finish(i, d.do === "done");
  if (d.do === "restore" || d.do === "unanswer") return void answer(i, d.do, "[data-piece]");
  if (d.do) return void agree(i, d.do as Action);
});
const pick = ({ day, time }: When) => ({ day, time });
const agreeTwo = (i: Item, when: When) => answer(i, { use: pick(when) }, '[data-do="unanswer"]');

function select(id: string) {
  if (app.adding) stop();
  if (app.tab === "list" && narrow.matches) {
    // The details open under the row. The row itself stays where it is.
    const at = () => $(`#list ${by("id", id)}`).getBoundingClientRect().top,
      top = () => $("#list").getBoundingClientRect().top;
    const was = at(),
      from = top(),
      before = places();
    app.shut = app.chosen === id && !app.shut;
    app.chosen = id;
    draw();
    $("#scroll").scrollBy(0, at() - was);
    slide(before, from - top());
  } else {
    app.chosen = id;
    draw();
  }
  appear();
  focus(`#${app.tab} ${by("id", id)}`);
  if (app.tab !== "list" && narrow.matches) $("main > .detail").scrollIntoView({ block: "nearest" });
}

// Needs attention.
function turnedTo(id: string) {
  app.at = id;
  app.sheet = undefined;
}
/** What needs her next, after one thing or from the top. */
function following(id?: string): string {
  const all = tasks(),
    k = all.findIndex((t) => t.id === id);
  return [...all.slice(k + 1), ...all.slice(0, Math.max(k, 0))].find((t) => t.open)?.id ?? "";
}
function turnTo(id: string) {
  const month = app.sheet,
    i = item(id),
    to = (i && !pending(i) ? i.at?.day : undefined)?.slice(0, 7);
  const change = () => {
    turnedTo(id);
    draw();
  };
  if (narrow.matches || !$(".sheet table") || to === month) change();
  else turn("#attention .sheet:not(.leaving)", change);
  toHints();
}
/** The days she can choose from are never below the edge of the window. */
function toHints() {
  const last = $$("#attention .sheet:not(.leaving) .hint").at(-1);
  if (last && !narrow.matches) last.scrollIntoView({ block: "nearest", behavior: still.matches ? "auto" : "smooth" });
}
/** Once one is settled and she has seen it land, the next one comes up. */
function onward(id: string) {
  setTimeout(() => {
    if (app.tab !== "attention" || app.at !== id || tasks().some((t) => t.id === id && t.open) || $(".picker:popover-open")) return;
    const next = following(id);
    if (!next) return;
    turnTo(next);
    if (narrow.matches) $(by("at", next)).scrollIntoView({ block: "start", behavior: still.matches ? "auto" : "smooth" });
    if (!app.practice) focus(by("at", next));
  }, 900);
}
/** An answer on this page. The entry keeps its place among the others. */
async function settle(i: Item, action: Action, kind: "date" | "two" | "clash" | "differs"): Promise<string | undefined> {
  const done = await act(i, action);
  if (!done) return;
  const id = done.id ?? i.id,
    k = order.indexOf(i.id);
  // A line can give several dates, so it may still be there to ask about.
  if (id !== i.id && k >= 0 && !order.includes(id)) order.splice(k, item(i.id) ? 0 : 1, id);
  settled.set(id, { kind, undo: done.undo });
  asked.delete(i.id);
  names.delete(i.id);
  app.at = id;
  app.sheet = item(id)?.at?.day.slice(0, 7) ?? app.sheet;
  draw();
  move(".mine", { transform: "scale(.92)" });
  focus(`${by("undo-answer", id)}, ${by("at", id)}`);
  return id;
}
/** Takes one of the dates that are given. */
async function takeOne(i: Item, h: Hint) {
  const id = await settle(i, h.hers ? "keep" : { use: { day: h.when.day, time: h.when.time } }, i.open ? "two" : "clash");
  if (id) onward(id);
}
async function reply(i: Item, day: string) {
  const kind = pending(i) ? (i.need ? "date" : i.open ? "two" : "clash") : (settled.get(i.id)?.kind ?? "date");
  const here: Hint[] = pending(i) ? hints(i).filter((h) => h.when.day === day) : [];
  const link = $(`#attention ${by("answer", day)}`);
  if (kind !== "date" && here.length > 1)
    return pickOne(
      link,
      here.map((h) => ({
        text: `${h.from}: ${apart(
          h.when as When,
          here.map((x) => x.when as When),
        )}`,
        is: () => void takeOne(i, h),
      })),
    );
  if (kind !== "date" && here.length) return void takeOne(i, here[0]);

  let title: string | undefined;
  if (i.need?.line) {
    title = (names.get(i.id) ?? i.title).trim();
    if (!title) {
      const box = $<HTMLInputElement>(".says input");
      box.setCustomValidity("Give it a name first.");
      box.reportValidity();
      return box.focus();
    }
  }
  const before = i.open ? i.at : i.when,
    time = here[0]?.when.time ?? before?.time ?? null;
  const id = await settle(i, { date: { when: { day, time, until: before?.until ?? null }, title, settle: true } }, kind);
  if (!id) return;
  if (item(id)?.at?.time) return onward(id);
  askTime(id, $("#attention .mine") ?? link);
  const box = $(".timer"),
    shut = (e: Event) => {
      if ((e as ToggleEvent).newState !== "closed") return;
      box.removeEventListener("toggle", shut);
      onward(id);
    };
  box.addEventListener("toggle", shut);
}
function askTime(id: string, link: HTMLElement) {
  const i = item(id)!;
  clockFor(link, { ...i, time: i.when?.time ?? null, until: i.when?.until ?? null }, async (t) => {
    if (t.time) await settle(item(id)!, { date: { when: { day: item(id)!.when!.day, ...t } } }, settled.get(id)?.kind ?? "date");
  });
}
async function askAgain(i: Item) {
  const was = settled.get(i.id);
  let id = i.id;
  if (was?.kind === "clash" || was?.kind === "differs") {
    if (!was.undo || !(await undo(was.undo))) return draw();
  } else {
    const before = new Set(app.items.map((x) => x.id)),
      done = await act(i, "unanswer");
    if (!done) return;
    // The line it came from is asked about again.
    id = item(id)?.id ?? app.items.find((x) => x.need?.line && !before.has(x.id))?.id ?? id;
  }
  settled.delete(i.id);
  // A line has its own name again, and keeps its place.
  if (id !== i.id) {
    const k = order.indexOf(i.id);
    if (k >= 0) order.splice(k, 1, ...(order.includes(id) ? [] : [id]));
  }
  const now = item(id);
  turnedTo(now && pending(now) ? id : following());
  draw();
  focus(by("at", app.at ?? ""));
}
$("#attention").addEventListener("input", ({ target }) => {
  const box = target as HTMLInputElement;
  if (box.dataset.called) {
    names.set(box.dataset.called, box.value);
    box.setCustomValidity("");
  }
});
$("#attention").onclick = ({ target }) => {
  const hit = (target as HTMLElement).closest("button"),
    d = hit?.dataset;
  const fold = (target as HTMLElement).closest("summary")?.parentElement;
  if (fold) {
    app.notedOpen = !fold.hasAttribute("open");
    return;
  }
  if (!hit || !d) return;
  const on = (id: string | undefined, f: (i: Item) => unknown) => {
    const i = item(id);
    if (i) void f(i);
  };
  if (d.answer) on(d.need, (i) => reply(i, d.answer!));
  else if (d.pick) on(d.need, (i) => takeOne(i, hints(i)[+d.pick!]));
  else if (d.all) {
    whole.add(d.all);
    draw();
    focus(by("at", d.all));
  } else if (d.ask) {
    asked.add(d.ask);
    turnedTo(d.ask);
    draw();
    focus(by("at", d.ask));
  } else if (d.hers || d.theirs)
    on(d.need, async (i) => {
      const id = await settle(i, d.hers ? { keep_written: d.hers as Fact } : { use_written: d.theirs as Fact }, "differs");
      if (id) onward(id);
    });
  else if (d.addTime) on(d.addTime, (i) => askTime(i.id, hit));
  else if (d.undoAnswer) on(d.undoAnswer, askAgain);
  else if (d.at) {
    turnTo(d.at);
    focus(by("at", d.at));
  } else if (d.later)
    on(d.later, async (i) => {
      if (await act(i, { later: true })) {
        app.at = i.id;
        draw();
        focus(by("back", i.id));
        onward(i.id);
      }
    });
  else if (d.back)
    on(d.back, async (i) => {
      if (await act(i, { later: false })) {
        turnedTo(i.id);
        draw();
        focus(by("at", i.id));
      }
    });
  else if (d.not)
    on(d.not, async (i) => {
      const done = await act(i, "delete");
      if (!done) return;
      asked.delete(i.id);
      turnedTo(following());
      draw();
      toast(`${nameOf(i)} deleted`, async () => {
        if (await undo(done.undo)) {
          turnedTo(i.id);
          draw();
        }
      });
      focus(by("at", app.at ?? ""));
    });
  else if (d.sheet) {
    const n = +d.sheet;
    turnSheet(n);
    const same = $<HTMLButtonElement>(`[data-sheet="${n}"]`);
    focus(same.disabled ? `[data-sheet="${-n}"]` : `[data-sheet="${n}"]`);
  }
};
document.addEventListener("click", async ({ target }) => {
  const d = (target as HTMLElement).closest<HTMLElement>("#planner [data-section]")?.dataset;
  if (!d) return;
  await pickSection(d.of!, d.kind!, d.section!);
  turnedTo(following());
  draw();
  focus(by("at", app.at ?? ""));
});
export async function pickSection(course: string, kind: string, section: string | null) {
  await invoke<typeof app.saved>("choose_section", { course, kind, section }).then(take, () => toast("That couldn't be saved."));
  if (!document.body.classList.contains("setup")) draw();
}

function turnSheet(n: number) {
  turn(
    ".sheet table:not(.leaving)",
    () => {
      app.sheet = addMonths(app.sheet!, n);
      draw();
    },
    n < 0,
  );
}

// The keyboard. The arrows go from day to day, Page Up and Page Down by a week
// or month, Home and End to the ends of a week, and T to today.
const shown = (day: string) => (app.view === "week" ? day >= app.week && day <= add(app.week, 6) : day.slice(0, 7) === app.month);
const dayCell = (day: string) => $(`#calendar :is(td, .due)[data-day="${day}"]`);
/** Shows a day of the calendar, turning to its page if it is on another. */
function goTo(day: string, back?: string) {
  const { first, last } = span();
  app.day = earlier(later(day, first), last);
  const before = app.view === "week" ? app.week : `${app.month}-01`;
  if (shown(app.day)) draw();
  else
    turn(
      grid,
      () => {
        show(app.day!);
        draw();
      },
      app.day < before,
    );
  (back ? $(back) : (dayCell(app.day) ?? $("[data-step]:not(:disabled)")))?.focus();
}
const NEAR: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 };
function toDay(key: string, from: string, month: boolean): string | undefined {
  if (NEAR[key]) return add(from, NEAR[key]);
  if (key === "Home") return monday(from);
  if (key === "End") return add(monday(from), 6);
  if (key === "t" || key === "T") return app.now.day;
  const n = { PageUp: -1, PageDown: 1 }[key];
  if (!n) return undefined;
  if (!month) return add(from, 7 * n);
  const to = addMonths(from.slice(0, 7), n),
    end = add(`${addMonths(to, 1)}-01`, -1);
  return earlier(`${to}${from.slice(7)}`, end);
}
function onCalendar(e: KeyboardEvent, node: HTMLElement) {
  const at = node.closest<HTMLElement>("#calendar [data-day]"),
    on = node === at;
  if (at && !on && e.key === "Escape") return goTo(at.dataset.day!);
  if (on && (e.key === "Enter" || e.key === " ")) {
    const day = at.dataset.day!,
      first = $(`#calendar [data-day="${day}"] [data-id]`);
    return first ? select(first.dataset.id!) : $(`#calendar [data-day="${day}"] [data-add]`)?.click();
  }
  // From outside, the first key only gets to the day.
  const from = at?.dataset.day ?? cursor(),
    to = toDay(e.key, from, app.view === "month");
  if (to) return goTo(at || !NEAR[e.key] ? to : from);
  return false;
}
function onSheet(e: KeyboardEvent, node: HTMLElement) {
  const at = node.closest<HTMLElement>("#attention .cover"),
    row = node.closest<HTMLElement>("[data-at]"),
    i = item(app.at);
  if (row && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
    const all = tasks(),
      to = all[all.findIndex((t) => t.id === row.dataset.at) + Math.sign(NEAR[e.key])];
    if (to) {
      turnTo(to.id);
      focus(by("at", to.id));
    }
    return;
  }
  if (at && e.key === "Escape") return focus(by("at", app.at ?? ""));
  const first = $("#attention .cover[tabindex='0']");
  if (!i || !(at ?? first)) return false;
  const go_ = (day: string) => {
    app.day = day;
    const n = day.slice(0, 7).localeCompare(app.sheet!);
    if (n)
      turn(
        ".sheet table:not(.leaving)",
        () => {
          app.sheet = day.slice(0, 7);
          draw();
        },
        n < 0,
      );
    else draw();
    $(`#attention ${by("answer", day)}`)?.focus();
  };
  if (!at) return NEAR[e.key] ? go_(first!.dataset.answer!) : false;
  const from = at.dataset.answer!,
    days = pending(i) ? hints(i).map((h) => h.when.day) : [],
    can = (day: string) => free(day) || days.includes(day);
  let to = toDay(e.key, from, true);
  if (!to) return false;
  // Over the days that can't be picked, to the next one that can.
  const by_ = NEAR[e.key] ?? (to < from ? 1 : -1),
    edge = [soonest(), span().last, ...days].sort();
  if (!NEAR[e.key]) to = earlier(later(to, edge[0]), edge.at(-1)!);
  while (!can(to) && to >= edge[0] && to <= edge.at(-1)!) to = add(to, by_);
  if (can(to)) go_(to);
}
document.addEventListener("keydown", (e) => {
  const node = e.target as HTMLElement;
  if (
    e.defaultPrevented ||
    e.ctrlKey ||
    e.metaKey ||
    e.altKey ||
    app.practice ||
    app.editing ||
    app.adding ||
    document.body.classList.contains("setup")
  )
    return;
  if (
    $(".picker:popover-open") ||
    (node.closest(".top, .tabs, .filter, input, select, textarea") && !(node.closest(".tabs") && e.key === "ArrowDown"))
  )
    return;
  const done = app.tab === "calendar" ? onCalendar(e, node) : app.tab === "attention" ? onSheet(e, node) : false;
  if (done !== false) e.preventDefault();
});

// Whatever came in while she was busy shows as soon as she is done.
for (const box of $$(".picker"))
  box.addEventListener("toggle", (e) => {
    if ((e as ToggleEvent).newState === "closed" && app.incoming)
      setTimeout(() => {
        if (!occupied()) draw();
      });
  });
narrow.addEventListener("change", () => {
  if (!document.body.classList.contains("setup")) draw();
});
addEventListener("resize", underline);
document.fonts.ready.then(underline);
