// The tutorial: one thing at a time on her own page, with the real buttons.
// Everything is saved to a copy that goes at the end, so nothing she tries
// changes her planner.
import { invoke } from "@tauri-apps/api/core";
import { html, put } from "./html.ts";
import { line, shutLine, stop } from "./adding.ts";
import { $, $$, by, still, turn, wait } from "./motion.ts";
import type { Item, Saved } from "./plan.ts";
import { draw, go, hush, toast } from "./planner.ts";
import { app, inList, item, next, take } from "./state.ts";
import { hints, narrow, nameOf, pending, unsure, wanted } from "./views.ts";

type Step = {
  title: string;
  text: string | (() => string);
  /** What it is about. Nothing for a card in the middle. */
  on?: string | (() => string);
  all?: boolean;
  /** Left out unless this holds. */
  when?: () => unknown;
  start?: () => unknown;
  /** Moves on by itself once she has done it. */
  done?: () => unknown;
  /** Does it for her. Without it, "Do it for me" clicks the thing. */
  help?: () => unknown;
  /** How many steps to go back if she closes what it is about. */
  lost?: number;
  leave?: () => void;
  /** A moment to see what happened. */
  rest?: number;
  next?: string;
};
type Tour = {
  n: number;
  step?: Step;
  had: Set<string>;
  was: object;
  hit: boolean;
  busy: boolean;
  helping: boolean;
  gone: number;
  since: number;
  tidied: boolean;
  need?: string;
  two?: string;
};
let tour: Tour | undefined;
export const touring = () => !!tour;

const card = $(".tour"),
  ring = $(".ring"),
  book = $(".checking");
const example = () => `${(app.saved.courses.find((c) => /^STAT/.test(c)) ?? app.saved.courses[0] ?? "").toLowerCase()} quiz 4 fri 5pm`;
const isOpen = (box: string) => $(box).matches(":popover-open");
const side = () => (narrow.matches ? ".inside" : "main > .detail");
const practice = () => app.items.find((i) => !tour!.had.has(i.id) && !i.gone);
/** The box in front of it, while it is still to do. */
const ticked = () => `#list > .rows ${by("tick", practice()?.id ?? "")}`;
const second = () => inList().find((i) => i.at!.day > app.now.day)?.id;
/** What it can show in Needs attention. Left out if there is none. */
const vague = (): Item | undefined => wanted().find((i) => unsure(i) && i.need && !i.need.line && i.need.days.length > 0);
const split = (): Item | undefined => wanted().find((i) => pending(i) && i.open);
const cover = async () => {
  target()?.querySelector<HTMLElement>(".cover")?.click();
  await wait(150);
  $(".one:popover-open button, .timer:popover-open .one button")?.click();
};

const plan: Step[] = [
  { title: "Hey Isabella!", text: "This planner was made just for you, let's go through your dashboard together.", next: "Let's go" },
  {
    on: "#check",
    title: "This is the big one",
    text: "It gets all your deadlines, test dates and seats in one go. Give it a press!",
    done: () => isOpen(".checking"),
  },
  {
    on: ".checking",
    title: "Now it reads for you",
    text: "It's going through each of your classes. If something's new or a date moved, you'll see it right here.",
    lost: 1,
    leave: () => {
      if (isOpen(".checking")) book.hidePopover();
    },
  },
  {
    when: () => app.saved.courses.length > 1,
    on: () => `.filter ${by("class", app.saved.courses[0])}`,
    title: "Too much at once?",
    text: () => `Click ${app.saved.courses[0]} and the other classes step aside. Click it again to bring them back.`,
    done: () => app.only,
    leave: () => {
      app.only = "";
      draw();
    },
  },
  {
    on: ".filter [data-new-category]",
    title: "Life isn't all classes",
    text: "Press + Category whenever you want a spot for something else, like work, errands or your writing. It gets its own tab here.",
  },
  {
    when: second,
    on: () => `#list ${by("id", second() ?? "")}`,
    title: "Want to know more?",
    text: "Click this one to see when it is, where it is and how much it's worth.",
    start: () => {
      app.shut = true;
      if (app.chosen === second()) app.chosen = undefined;
    },
    done: () => tour!.hit,
  },
  {
    when: second,
    on: () => `${side()} [data-piece="day"]`,
    title: "Something look off?",
    text: "Click a pencil to fix it. Your change stays put, even after the next check.",
  },
  {
    on: "#list > .add",
    title: "Got something to add?",
    text: "Press + Add. We're only practising, so it won't stay on your list.",
    done: () => line.open,
  },
  {
    on: ".line",
    title: "Jot it down like a note",
    text: () => `Try “${example()}” and press Enter. It figures out the class, day and time.`,
    done: practice,
    rest: 1100,
    lost: 1,
    help: async () => {
      const box = $<HTMLInputElement>(".line input"),
        words = example();
      box.focus();
      for (let k = 1; k <= words.length; k++) {
        box.value = words.slice(0, k);
        box.dispatchEvent(new Event("input", { bubbles: true }));
        await wait(35);
      }
      await wait(400);
      if (tour && line.open) $<HTMLFormElement>(".line").requestSubmit();
    },
  },
  {
    when: practice,
    on: () => `${side()} [data-extend]`,
    title: "Got an extension?",
    text: "Let's pretend you got more time for this quiz. Press Extension.",
    start: () => {
      app.chosen = practice()!.id;
      app.shut = false;
    },
    done: () => isOpen(".extend"),
  },
  {
    when: practice,
    on: ".extend",
    title: "When's it due now?",
    text: "Pick a day, then say if it's approved. If you're still waiting to hear, the old date stays for now.",
    done: () => practice()?.ext || practice()?.ask,
    rest: 1100,
    lost: 1,
    help: async () => {
      if (!isOpen(".extend")) $(`${side()} [data-extend]`).click();
      $$(".extend [data-to]:not(:disabled)")
        .filter((b) => b.dataset.to)
        .at(-1)
        ?.click();
      await wait(500);
      $('.extend [data-end="yes"]').click();
    },
  },
  {
    when: () => $(ticked()),
    on: ticked,
    title: "Finished it?",
    text: "Tick the box and it's off your list. Oops? Undo brings it right back.",
    done: () => practice()?.done,
    rest: 1100,
  },
  {
    on: "#tab-calendar",
    title: "Rather see your week?",
    text: "Click Calendar. Your classes are on there too.",
    done: () => app.tab === "calendar",
    rest: 1300,
  },
  {
    on: "#tab-attention",
    title: "Some dates need you",
    text: "The planner never guesses a date. If it isn't sure, it asks you in Needs attention. Click it to see.",
    done: () => app.tab === "attention",
    rest: 700,
  },
  {
    when: vague,
    on: "#attention .hint:has(.cover)",
    all: true,
    title: "Pick the day",
    text: () => {
      const i = item(tour!.need)!;
      return `${i.from ?? "Outline"} doesn't give an exact date for ${nameOf(i)}, so the days it could be are flashing. Click the one it's due.`;
    },
    start: () => {
      tour!.need = app.at = vague()!.id;
      app.sheet = undefined;
    },
    done: () => {
      const i = item(tour!.need);
      return i && !pending(i);
    },
    help: cover,
  },
  {
    when: () => isOpen(".timer"),
    on: ".timer",
    title: "And what time?",
    text: "Pick one. If you don't know yet, No time is fine.",
    done: () => !isOpen(".timer"),
    rest: 700,
    help: () => $(".timer [data-time]").click(),
  },
  {
    when: () => tour!.need,
    on: () => `#attention .row:has(${by("at", tour!.need!)})`,
    title: "Sorted!",
    text: "It's on your list and calendar now. Wrong day? Press Undo. And if you can't tell when something's due, press Don't know yet and it'll wait.",
  },
  {
    when: split,
    on: () => `#attention ${by("at", tour!.two!)}`,
    title: "Two different dates?",
    text: () => `Sometimes two places disagree. Click ${nameOf(item(tour!.two)!)} to see both.`,
    start: () => {
      tour!.two = split()!.id;
    },
    done: () => tour!.hit,
  },
  {
    when: () => tour!.two,
    on: "#attention .hint:has(.cover)",
    all: true,
    title: "You pick the right one",
    text: () => {
      const [a, b] = hints(item(tour!.two)!);
      return `${a?.from} says one day and ${b?.from} says the other. Click the one you trust, and that's the date the planner keeps.`;
    },
    done: () => {
      const i = item(tour!.two);
      return !i || !pending(i);
    },
    rest: 1100,
    help: cover,
  },
  {
    when: () => $(by("at", "gaps")),
    start: () => {
      app.at = "gaps";
    },
    on: "#gaps",
    title: "Couldn't get in?",
    text: "If a class couldn't be read, it says so here. Press Try again, or open the site and have a look yourself.",
  },
  {
    on: ".replay",
    title: "That's it, you're all set!",
    text: "Everything we practised with is back the way it was. If you ever want to do this again, it's right here.",
    next: "Done",
    start: () => tidy(),
  },
];
const last = plan.length - 1;
const live = (x: string | (() => string)) => (typeof x === "function" ? x() : x);
const targets = () => {
  const q = tour?.step?.on;
  const found = q ? $$(live(q)) : [];
  return tour?.step?.all ? found : found.slice(0, 1);
};
const target = (): HTMLElement | undefined => targets()[0];
/** The space they take up together. */
function around() {
  const all = targets()
    .map((x) => x.getBoundingClientRect())
    .filter((r) => r.width);
  if (!all.length) return;
  const left = Math.min(...all.map((r) => r.left)),
    top = Math.min(...all.map((r) => r.top)),
    right = Math.max(...all.map((r) => r.right)),
    bottom = Math.max(...all.map((r) => r.bottom));
  return { left, top, right, bottom, width: right - left, height: bottom - top };
}

/** Puts her page back the way it was. */
async function tidy() {
  if (!tour || tour.tidied) return;
  tour.tidied = true;
  const { was } = tour;
  $$(".picker:popover-open").forEach((b) => b.hidePopover());
  hush();
  app.shut = true;
  app.editing = undefined;
  if (app.adding) stop();
  if (line.open) shutLine();
  const saved = await next(() => invoke<Saved>("practise", { start: false }));
  app.practice = false;
  if (saved) take(saved);
  Object.assign(app, was);
  go("list", () => {
    app.tab = "list";
    draw();
  });
  $("#scroll").scrollTo({ top: 0 });
}
export async function begin() {
  if (tour || document.body.classList.contains("setup")) return;
  $$(".picker:popover-open").forEach((b) => b.hidePopover());
  if (app.adding) stop();
  if (line.open) shutLine();
  app.editing = undefined;
  const copy = await next(() => invoke<Saved>("practise", { start: true }));
  if (!copy) return toast("The tutorial couldn't start.");
  app.practice = true;
  take(copy);
  const { only, chosen, view, month, week, at, sheet } = app;
  tour = {
    n: -1,
    had: new Set(app.items.map((i) => i.id)),
    was: { only, chosen, view, month, week, at, sheet },
    hit: false,
    busy: false,
    helping: false,
    gone: 0,
    since: 0,
    tidied: false,
  };
  Object.assign(app, { only: "", shut: true });
  go("list", () => {
    app.tab = "list";
    draw();
  });
  card.hidden = false;
  put(card, html`<div class="book"><div class="leaf"></div></div><div class="way"><i></i></div>`);
  step(0);
  watch();
}
async function finished() {
  await tidy();
  tour = undefined;
  card.hidden = ring.hidden = true;
  $("#check").focus({ preventScroll: true });
}
function step(n: number) {
  if (!tour) return;
  const back = n < tour.n,
    first = tour.n < 0;
  tour.step?.leave?.();
  while (n < last && plan[n].when && !plan[n].when!()) n += back ? -1 : 1;
  Object.assign(tour, { n, hit: false, busy: false, gone: 0, since: performance.now() });
  hush();
  const now = (tour.step = plan[n]);
  if (now.start) {
    void now.start();
    draw();
  }
  const paint = () =>
    put(
      card.querySelector(".leaf:not(.leaving)")!,
      html`<h2>${now.title}</h2><p>${live(now.text)}</p><div class="acts">${n < last && html`<button class="link" data-end>Skip tutorial</button>`}
    ${now.done ? html`<button class="plain" data-help>Do it for me</button>` : html`<button class="check" data-next>${now.next ?? "Next"}</button>`}</div>`,
    );
  if (first) paint();
  else turn(".tour .leaf:not(.leaving)", paint, back);
  $(".way i").style.width = `${(n / last) * 100}%`;
  const at = target();
  if (at && !at.closest(".picker")) {
    const r = at.getBoundingClientRect();
    if (r.top < 100 || r.bottom > innerHeight - 190) at.scrollIntoView({ block: "center", behavior: still.matches ? "auto" : "smooth" });
  }
  if (now.done && at) (at.matches("button") ? at : at.querySelector<HTMLElement>("input, button"))?.focus({ preventScroll: true });
  else card.querySelector<HTMLElement>("[data-next]")?.focus({ preventScroll: true });
}
/** Keeps the highlight and the card on the thing they are about, wherever it
 * moves, and notices when she has done it. */
function watch() {
  if (!tour?.step) return;
  requestAnimationFrame(watch);
  const { step: now, n } = tour,
    r = around();
  if (now.done?.() && !tour.busy) {
    tour.busy = true;
    ring.classList.add("rest");
    setTimeout(() => {
      if (tour?.n === n) {
        ring.classList.remove("rest");
        step(n + 1);
      }
    }, now.rest ?? 450);
  }
  // She closed what this step is about: ask for it again.
  if (now.lost && !r && !tour.busy && !tour.helping) {
    if (++tour.gone > 30) return step(n - now.lost);
  } else tour.gone = 0;
  if (tour.busy) return;
  ring.hidden = !r && !!now.on;
  const w = card.offsetWidth,
    h = card.offsetHeight,
    gap = 16;
  const fit = (x: number, y: number) => [Math.max(10, Math.min(x, innerWidth - w - 10)), Math.max(10, Math.min(y, innerHeight - h - 10))];
  let to = fit((innerWidth - w) / 2, (innerHeight - h) / 2),
    hole = [innerWidth / 2, innerHeight / 2, 0, 0];
  if (r) {
    hole = [r.left - 5, r.top - 5, r.width + 10, r.height + 10];
    to =
      r.bottom + gap + h < innerHeight - 10
        ? fit(r.left, r.bottom + gap)
        : r.left - gap - w > 10
          ? fit(r.left - gap - w, r.top)
          : r.right + gap + w < innerWidth - 10
            ? fit(r.right + gap, r.top)
            : r.top - gap - h > 10
              ? fit(r.left, r.top - gap - h)
              : fit(r.left, r.top > innerHeight - r.bottom ? 10 : innerHeight);
  }
  // It glides to a new step, then sticks to it while the page scrolls.
  for (const x of [ring, card]) x.classList.toggle("stuck", performance.now() - tour.since > 280);
  (["left", "top", "width", "height"] as const).forEach((k, j) => {
    const v = `${Math.round(hole[j])}px`;
    if (ring.style[k] !== v) ring.style[k] = v;
  });
  card.style.left = `${Math.round(to[0])}px`;
  card.style.top = `${Math.round(to[1])}px`;
}
card.onclick = async ({ target: t }) => {
  const d = (t as HTMLElement).dataset;
  if (!tour) return;
  if ("end" in d) await finished();
  else if ("next" in d) {
    if (tour.n === last) await finished();
    else step(tour.n + 1);
  } else if ("help" in d && !tour.helping && !tour.busy) {
    tour.helping = tour.hit = true;
    card.classList.add("helping");
    try {
      await (tour.step!.help ?? (() => target()?.click()))();
    } finally {
      if (tour) tour.helping = false;
      card.classList.remove("helping");
    }
  }
};
// Only the highlighted thing can be used. If there is nothing to do yet,
// clicking it means "next". The window's own buttons always work.
for (const kind of ["pointerdown", "click"])
  addEventListener(
    kind,
    (e) => {
      const at = e.target as HTMLElement;
      if (!tour || at.closest(".window")) return;
      if (at.closest(".tour")) {
        if (kind === "pointerdown") e.stopImmediatePropagation();
        return;
      }
      const inside = targets().some((x) => x.contains(at));
      if (at.closest(".picker") || tour.helping || (inside && tour.step?.done && !tour.busy)) {
        if (inside && kind === "click") tour.hit = true;
        return;
      }
      e.preventDefault();
      e.stopImmediatePropagation();
      if (inside && kind === "click" && !tour.step?.done) card.querySelector<HTMLElement>("[data-next]")?.click();
    },
    true,
  );
addEventListener(
  "keydown",
  (e) => {
    if (tour && e.key === "Escape" && !line.open && !$(".picker:popover-open")) {
      e.stopImmediatePropagation();
      void finished();
    }
  },
  true,
);
document.addEventListener("click", ({ target: t }) => {
  if ((t as HTMLElement).closest("[data-tour]")) void begin();
});
