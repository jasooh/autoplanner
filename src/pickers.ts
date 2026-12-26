// The small pop-ups: a date, a time, and an extension.
import "cally";
import { add, addMonths, compact, dated as dayName, minutes, monthName, oclock, later, type When } from "./days.ts";
import { html, put, type Html } from "./html.ts";
import { $, beside, pin, type Where } from "./motion.ts";
import { usual, type Item } from "./plan.ts";
import { app, colour, dated, free, soonest, span } from "./state.ts";

type Cal = HTMLElement & { value: string; min: string; max: string; today: string; focusedDate?: string };
type Clock = { time: string | null; until: string | null };

const cal = () => $<Cal>("calendar-date");
function title(day: string) {
  $(".dates h2").textContent = monthName(day.slice(0, 7));
  $<HTMLButtonElement>("[data-flip='-1']").disabled = day.slice(0, 7) <= cal().min.slice(0, 7);
  $<HTMLButtonElement>("[data-flip='1']").disabled = day.slice(0, 7) >= cal().max.slice(0, 7);
}
cal().addEventListener("focusday", (e) => title((e as CustomEvent<Date>).detail.toISOString().slice(0, 10)));
$(".dates .month").onclick = ({ target }) => {
  const button = target as HTMLButtonElement,
    step = Number(button.dataset.flip);
  if (!step) return;
  const c = cal(),
    to = later(`${addMonths((c.focusedDate ?? c.min).slice(0, 7), step)}-01`, c.min);
  c.focusedDate = to;
  title(to);
  if (button.disabled) $(`[data-flip="${-step}"]`).focus();
};

/** A small calendar next to what opened it. */
export function choose(link: Where, day: string | undefined, done: (day: string) => void, { empty = false, first = soonest() } = {}) {
  const box = $(".dates"),
    c = cal(),
    { last } = span();
  c.today = app.now.day;
  c.min = first < last ? first : last;
  c.max = last;
  const start = day && day >= c.min && day <= last ? day : c.min;
  c.value = !empty && start === day ? day : "";
  c.focusedDate = start;
  title(start);
  c.onchange = () => {
    box.hidePopover();
    done(c.value);
  };
  beside(box, link);
  c.focus();
}

/** Boxes for one time, or two when it has an end. */
export const clocks = (from: string, to: string, test: boolean) => html`
  <label><span class="starts">${test || to ? "Starts" : "Time"}</span><input type="time" name="from" value="${from}"${test ? html` required` : ""}></label>
  <label><span>${test ? "Ends" : "Ends (optional)"}</span><input type="time" name="to" value="${to}"></label>`;
document.addEventListener("input", ({ target }) => {
  const box = target as HTMLInputElement,
    form = box.name === "to" && box.closest<HTMLFormElement>(".edit");
  if (form)
    form.querySelector(".starts")!.textContent =
      box.value || form.querySelector<HTMLInputElement>("[name=from]")!.required ? "Starts" : "Time";
});

/** Nothing ends before it starts. */
function fine(from: HTMLInputElement, to: HTMLInputElement): boolean {
  const say = (box: HTMLInputElement, words: string) => {
    box.setCustomValidity(words);
    box.reportValidity();
    box.oninput = () => box.setCustomValidity("");
    return false;
  };
  if (to.value && !from.value) return say(from, "Give it a start time.");
  if (to.value && to.value <= from.value) return say(to, "This is before it starts.");
  return true;
}

/** A time: the class's usual one, none, or any other. */
export function clockFor(link: Where, i: { course: string; test: boolean } & Clock, done: (time: Clock) => void) {
  const box = $(".timer"),
    common = usual(app.items, i.course);
  put(
    box,
    html`${i.test ? "" : html`<div class="quick">${common && html`<button data-time="${common}">${oclock(minutes(common))}</button>`}<button data-time="">No time</button></div>`}
    <form class="edit">${clocks(i.time ?? "", i.until ?? "", i.test)}<button class="check">Save</button></form>`,
  );
  const give = (time: string, until = "") => {
    box.hidePopover();
    done({ time: time || null, until: (time && until) || null });
  };
  box.onclick = ({ target }) => {
    const time = (target as HTMLElement).dataset.time;
    if (time !== undefined) give(time);
  };
  box.onsubmit = (e) => {
    e.preventDefault();
    const [from, to] = box.querySelectorAll("input");
    if (fine(from, to)) give(from.value, to.value);
  };
  beside(box, link);
  box.querySelector<HTMLElement>("button, input")!.focus();
}

/** One of a few, when a click could mean any of them. */
export function pickOne(link: Where, all: { text: Html | string; is: () => void }[]) {
  const box = $(".timer");
  put(box, html`<div class="quick one">${all.map((a, n) => html`<button data-n="${n}">${a.text}</button>`)}</div>`);
  box.onsubmit = null;
  box.onclick = ({ target }) => {
    const n = (target as HTMLElement).closest<HTMLElement>("[data-n]")?.dataset.n;
    if (n) {
      box.hidePopover();
      all[+n].is();
    }
  };
  beside(box, link);
  box.querySelector("button")!.focus();
}

/** Everything else that is still to do and is, or may be, due on a day. */
export const others = (day: string, id: string) =>
  dated().filter((i) => i.id !== id && !i.done && (i.at!.day === day || i.when?.day === day));

/** An extension: the new day, with what else is due then, and whether it is
 * approved. Only an approved one moves the entry. */
export function extend(link: Where, i: Item, done: (day: string, approved: boolean) => void) {
  const box = $(".extend"),
    due = i.when!.day,
    first = later(add(due, 1), soonest()),
    at = pin(link);
  let picked: string | undefined,
    own = false;
  const load = (day: string) => {
    const n = others(day, i.id).length;
    return html`${dayName(day)}<small class="${n > 1 ? "crowded" : ""}">${n ? `${n} other${n > 1 ? "s" : ""} due` : "Nothing else due"}</small>`;
  };
  const quick = (
    [
      ["+1 day", 1],
      ["+2 days", 2],
      ["+1 week", 7],
    ] as const
  ).map(([name, n]) => [name, add(due, n)] as const);
  const paint = () => {
    const with_ = picked ? others(picked, i.id) : [];
    put(
      box,
      html`<h2>${i.title}</h2><p>Due ${dayName(due)}</p>
      <div class="days">${quick.map(
        ([name, day]) =>
          html`<button data-to="${day}" aria-pressed="${!own && day === picked}"${free(day) ? "" : html` disabled`}><b>${name}</b>${
            free(day) ? load(day) : day > span().last ? "After the term" : "Already past"
          }</button>`,
      )}
        <button data-to="" aria-pressed="${own}"><b>Another day</b>${own && picked ? load(picked) : "Pick a date"}</button></div>
      <div class="load" aria-live="polite">${
        with_.length
          ? html`<h3>Also due ${dayName(picked!)}</h3><ul>${with_.map((x) => html`<li><span class="course${colour(x.course)}">${x.course}</span>${x.title}</li>`)}</ul>`
          : picked && html`<h3>Nothing else due ${dayName(picked)}</h3>`
      }</div>
      <div class="acts"><button class="yes" data-end="yes"${picked ? "" : html` disabled`}>It's approved</button><button data-end="ask"${picked ? "" : html` disabled`}>Waiting to hear</button></div>`,
    );
  };
  const open = () => {
    paint();
    beside(box, at);
    box.querySelector<HTMLElement>(own ? '[data-end="yes"]' : ".days button:not(:disabled)")!.focus();
  };
  box.onclick = ({ target }) => {
    const hit = (target as HTMLElement).closest("button");
    if (!hit) return;
    if (hit.dataset.end) {
      box.hidePopover();
      return done(picked!, hit.dataset.end === "yes");
    }
    if (hit.dataset.to) {
      picked = hit.dataset.to;
      own = false;
      paint();
      return box.querySelector<HTMLElement>(`[data-to="${picked}"]`)!.focus();
    }
    box.hidePopover();
    choose(
      at,
      own ? picked : undefined,
      (day) => {
        picked = day;
        own = true;
        open();
      },
      { empty: !own, first },
    );
  };
  open();
}

/** "Fri, Feb 5" or, if they are all on one day, the time. */
export const apart = (when: When, all: When[]) =>
  all.every((w) => w.day === when.day) ? (when.time ? compact(when) : "No time") : dayName(when.day).replace(/^\w+, /, "");
