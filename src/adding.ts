// Adding something: a line of shorthand on the list, a form on the calendar.
import { edit } from "./categories.ts";
import { compact, dated as dayName, field, minutes } from "./days.ts";
import { html, put } from "./html.ts";
import { $, $$, beside, by, move, pin, places, slide, still } from "./motion.ts";
import { choose, clockFor } from "./pickers.ts";
import { appear, draw, land, reveal } from "./planner.ts";
import { understand } from "./shorthand.ts";
import { app, categories, category, colour, create, free, known, span, type Adding } from "./state.ts";
import { addForm, belongs, narrow } from "./views.ts";

type Parts = Pick<Adding, "course" | "day" | "from" | "to">;
type Part = "title" | "course" | "day" | "from";
export const line = { open: false, fixed: {} as Partial<Parts>, asked: [] as Part[] };

const box = $(".line");
put(
  box,
  html`<div class="field"><div class="words"><div class="echo" aria-hidden="true"><span></span></div><input aria-label="Add an entry" placeholder="STAT 230 quiz 4 Fri 5pm" autocomplete="off" spellcheck="false" maxlength="300"></div><div class="parts"></div></div><button class="check">Add</button><button type="button" class="plain">Cancel</button>`,
);
const input = $<HTMLInputElement>(".line input");

const read = () => understand(input.value, { courses: app.saved.courses, first: span().first, now: app.now });
const typed = (): Adding => {
  const { name: _, ...got } = read();
  if (line.fixed.course && !known(line.fixed.course)) delete line.fixed.course;
  const words = ` ${got.title.toLowerCase()} `,
    named = categories().find((c) => words.includes(` ${c.name.toLowerCase()} `));
  const a: Adding = { ...got, course: got.course ?? (app.only || named?.name || ""), ...line.fixed };
  // Tests are of classes.
  if (category(a.course)) delete a.test;
  return a;
};
const backwards = (a: Parts) => !!a.to && (!a.from || a.to <= a.from);
/** Only what it understood, or what she still has to give. */
function parts() {
  if (!app.saved) return;
  const a = typed(),
    { value } = input;
  if (value.trim()) line.asked = line.asked.filter((p) => p !== "title" || !a.title);
  const all: [Part, string | undefined, string][] = [
    ["title", undefined, "Name"],
    ["course", a.course, belongs()],
    ["day", a.day && dayName(a.day), "Date"],
    ["from", a.from && compact({ time: a.from, until: a.to || null }), "Time"],
  ];
  const wrong = (p: Part) => (p === "day" && !free(a.day!)) || (p === "from" && backwards(a));
  put(
    $(".line .parts"),
    value.trim()
      ? html`${all
          .filter(([p, has]) => has || line.asked.includes(p))
          .map(
            ([p, has, none]) =>
              html`<button type="button" data-part="${p}" class="${!has ? "" : wrong(p) ? "off" : `on${p === "course" ? colour(a.course) : ""}`}">${has || none}</button>`,
          )}`
      : html``,
  );
  // The typed text again, with the words that become the name marked.
  let at = 0;
  const marked = read().name.map(([from, n]) => {
    const before = value.slice(at, from);
    at = from + n;
    return html`${before}<mark>${value.slice(from, at)}</mark>`;
  });
  put($(".line .echo span"), html`${marked}${value.slice(at)}`);
  follow();
}
const follow = () => {
  $(".line .echo span").style.transform = `translateX(${-input.scrollLeft}px)`;
};
for (const on of ["scroll", "keyup", "keydown", "pointermove", "blur", "select"])
  input.addEventListener(on, () => requestAnimationFrame(follow));

/** The list makes room before the card shows, and closes up once it has gone,
 * so the two never overlap. */
function roll(change: () => void) {
  const page = $("#list"),
    top = page.getBoundingClientRect().top,
    main = $("main");
  const old = !box.hidden && !still.matches ? (box.cloneNode(true) as HTMLElement) : undefined;
  if (old) {
    old.className = "line gone";
    old.inert = true;
    old.querySelector("input")!.value = input.value;
    Object.assign(old.style, { left: `${box.offsetLeft}px`, top: `${box.offsetTop}px`, width: `${box.offsetWidth}px` });
  }
  change();
  const gap = top - page.getBoundingClientRect().top;
  if (!gap || still.matches || page.hidden) return;
  if (old) {
    main.append(old);
    old
      .animate({ opacity: [1, 0] }, { duration: 110, fill: "forwards" })
      .finished.catch(() => {})
      .then(() => old.remove());
  } else
    box.animate([{ opacity: 0, transform: "translateY(-6px)" }, {}], { duration: 170, delay: 130, easing: "ease-out", fill: "backwards" });
  page.animate([{ transform: `translateY(${gap}px)` }, { transform: "none" }], {
    duration: 260,
    easing: "cubic-bezier(.3, .7, .2, 1)",
    fill: "backwards",
    delay: old ? 100 : 0,
  });
}
function openLine() {
  line.open = true;
  roll(draw);
  parts();
  input.focus({ preventScroll: true });
}
export function shutLine() {
  const reset = () => {
    Object.assign(line, { open: false, fixed: {}, asked: [] });
    last = {};
    input.value = "";
    parts();
    draw();
  };
  if (app.tab !== "list") return reset();
  roll(reset);
  $("#list .add")?.focus({ preventScroll: true });
}
let last: Partial<Parts> = {};
input.oninput = () => {
  // Typing a new class, day or time replaces one she had picked.
  const now = read();
  const keys: (keyof Parts)[][] = [["course"], ["day"], ["from", "to"]];
  for (const all of keys) if (now[all[0]] && all.some((k) => now[k] !== last[k])) for (const k of all) delete line.fixed[k];
  last = now;
  parts();
};
$(".line .plain").onclick = shutLine;
// The whole box is one field to her, so a click on any empty part of it counts.
box.addEventListener("mousedown", (e) => {
  if ((e.target as HTMLElement).closest("input, button")) return;
  e.preventDefault();
  input.focus();
});
document.addEventListener("pointerdown", ({ target }) => {
  // Clicking elsewhere puts an empty line away.
  if (
    !line.open ||
    app.practice ||
    app.tab !== "list" ||
    input.value.trim() ||
    (target as HTMLElement).closest(".line, .picker, .top, .tabs")
  )
    return;
  setTimeout(() => {
    if (line.open && !input.value.trim()) {
      line.open = false;
      roll(draw);
    }
  }, 200);
});
addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || $(".picker:popover-open")) return;
  if (line.open && app.tab === "list" && document.activeElement?.closest(".line")) shutLine();
  else if (app.adding) {
    stop();
    $(by("add", from))?.focus({ preventScroll: true });
  }
});

function fix(part: Part) {
  if (!line.asked.includes(part)) line.asked.push(part);
  parts();
  const link = $(`.line [data-part=${part}]`),
    a = typed(),
    back = () => {
      parts();
      input.focus();
    };
  if (part === "title") return input.focus();
  if (part === "course") {
    const pick = $(".timer");
    put(
      pick,
      html`<div class="quick">${[...app.saved.courses, ...categories().map((c) => c.name)].map((c) => html`<button class="${colour(c)}" data-c="${c}" title="${c}">${c}</button>`)}</div><button class="link" data-new-category>+ Category</button>`,
    );
    pick.onsubmit = null;
    pick.onclick = ({ target }) => {
      const { c, newCategory } = (target as HTMLElement).dataset;
      if (newCategory !== undefined) {
        const at = pin(link);
        pick.hidePopover();
        return edit(at, undefined, (name) => {
          draw();
          line.fixed.course = name;
          back();
        });
      }
      if (c) {
        line.fixed.course = c;
        pick.hidePopover();
        back();
      }
    };
    beside(pick, link);
    return pick.querySelector("button")?.focus();
  }
  if (part === "day")
    return choose(link, a.day, (day) => {
      line.fixed.day = day;
      back();
    });
  clockFor(link, { course: a.course, test: !!a.test, time: a.from ?? null, until: a.to ?? null }, (t) => {
    line.fixed.from = t.time ?? undefined;
    line.fixed.to = t.until ?? undefined;
    back();
  });
}
box.onclick = ({ target }) => {
  const part = (target as HTMLElement).closest<HTMLElement>("[data-part]")?.dataset.part;
  if (part) fix(part as Part);
};
box.onsubmit = async (e) => {
  e.preventDefault();
  const a = typed();
  if (!a.title) return fix("title");
  if (!a.course) return fix("course");
  if (!a.day || !free(a.day)) return fix("day");
  if (backwards(a)) return fix("from");
  const before = places();
  await finish(a, before);
};

let busy = false;
/** Saves it, and shows where it went. What she typed stays if it can't be. */
async function finish(a: Adding, before?: Map<string, number>) {
  if (busy) return;
  busy = true;
  const done = await create({
    title: a.title,
    course: a.course,
    test: !!a.test,
    room: a.room,
    seat: a.seat,
    when: { day: a.day!, time: a.from || null, until: a.to || null },
  });
  busy = false;
  if (!done?.id) return;
  app.adding = undefined;
  if (before) shutLine();
  if (app.only && app.only !== a.course) before &&= new Map();
  app.shut = true;
  reveal(done.id);
  if (before && app.tab === "list") void arrive(done.id, before);
  else land(done.id);
}
/** The rows below make room, it opens in the gap, then glows and fades. */
async function arrive(id: string, before: Map<string, number>) {
  const at = $(`#list ${by("id", id)}`);
  if (!at) return;
  const glow = (ms: number) =>
    at.animate([{ backgroundColor: at.closest(".hot") ? "#8463cc" : "#b7a0ee" }, {}], { duration: ms, easing: "ease-out" });
  const r = at.getBoundingClientRect(),
    hidden = r.top < 100 || r.bottom > innerHeight - 24;
  if (still.matches || !before.size) {
    if (hidden) at.scrollIntoView({ block: "center" });
    return glow(1500);
  }
  const held = [
    ...slide(before, 0, id),
    at
      .closest("li")!
      .animate([{ opacity: 0, transform: "translateY(-10px)" }, {}], { duration: 260, easing: "cubic-bezier(.2, .7, .2, 1)" }),
  ];
  held.forEach((a) => a.pause());
  if (hidden) {
    // Wait for the page to get there, so she sees it happen.
    const there = new Promise((r) => {
      $("#scroll").addEventListener("scrollend", r, { once: true });
      setTimeout(r, 700);
    });
    at.scrollIntoView({ block: "center", behavior: "smooth" });
    await there;
  }
  held.forEach((a) => a.play());
  if (at.isConnected) glow(1300);
}

// The form on the calendar.
const side = () => $("main > .detail");
let from = "";
export function start(link: string, seed: Partial<Adding> = {}) {
  app.editing = undefined;
  app.adding = { title: "", course: app.only, ...seed };
  if (category(app.adding.course)) app.adding.test = false;
  from = link;
  draw();
  move(".new", { opacity: 0, transform: "translateY(-18px)" }, 240);
  if (narrow.matches) side().scrollIntoView({ block: "nearest" });
  side().querySelector<HTMLElement>("[name=title]")!.focus({ preventScroll: true });
}
export function stop() {
  if (!app.adding) return;
  app.adding = undefined;
  draw();
  appear();
}
function refill(focus: string) {
  put(side(), addForm());
  ghost();
  side().querySelector<HTMLElement>(focus)?.focus({ preventScroll: true });
}
/** The new entry shows on its day while she fills it in. */
export function ghost() {
  $$(".ghost").forEach((n) => n.remove());
  $$(".hold .shoved").forEach((b) => {
    b.classList.remove("shoved");
    b.classList.toggle("shared", b.dataset.of !== undefined);
    b.style.left = b.dataset.left ?? "";
    b.style.right = b.dataset.right ?? "";
  });
  const a = app.adding;
  if (!a?.day || app.tab !== "calendar") return;
  const hour = (a.test || a.to) && a.from ? $(`#calendar .hold[data-day="${a.day}"]`) : null;
  const cell = hour ?? $(`#calendar :is(td, .due)[data-day="${a.day}"]`);
  if (!cell) return;
  const node = document.createElement("span");
  node.className = `ev ghost${colour(a.course)}`;
  put(node, html`<b>${a.course || "New"}</b><span>${a.title || "\u00a0"}</span>`);
  if (hour) {
    const px = parseFloat(getComputedStyle(hour).getPropertyValue("--hour")) / 60,
      first = minutes(a.from!);
    const top = (first - +hour.dataset.open! * 60) * px,
      tall = Math.max(37, ((a.to && a.to > a.from! ? minutes(a.to) : first + 60) - first) * px);
    // Whatever is on then, and whatever shares the day with that, makes room.
    const all = [...hour.querySelectorAll("button")].map((b) => ({ b, top: b.offsetTop, end: b.offsetTop + b.offsetHeight }));
    const near: typeof all = [],
      reach = [{ top, end: top + tall }];
    for (const r of reach)
      for (const e of all)
        if (!near.includes(e) && e.top < r.end - 1 && e.end > r.top + 1) {
          near.push(e);
          reach.push(e);
        }
    const wide = hour.clientWidth,
      of = Math.max(1, Math.round(wide / Math.min(wide, ...near.map(({ b }) => b.offsetWidth))));
    for (const { b } of near) {
      const lane = Math.round(((b.offsetLeft - 3) / wide) * of);
      Object.assign(b.dataset, { left: b.style.left, right: b.style.right }, b.classList.contains("shared") ? { of: "" } : {});
      b.classList.add("shared", "shoved");
      b.style.left = `calc(${(lane / (of + 1)) * 100}% + 3px)`;
      b.style.right = `${(1 - (lane + 1) / (of + 1)) * 100}%`;
    }
    Object.assign(
      node.style,
      { top: `${top}px`, height: `${tall}px` },
      near.length ? { left: `calc(${(of / (of + 1)) * 100}% + 3px)` } : {},
    );
  }
  cell.append(node);
}
const wrong = (text: string, focus: string) => {
  side().querySelector(".wrong")!.textContent = text;
  side().querySelector<HTMLElement>(focus)!.focus({ preventScroll: true });
};
document.addEventListener("input", ({ target }) => {
  const box = target as HTMLInputElement,
    a = app.adding;
  if (!a || !box.closest(".new")) return;
  side().querySelector(".wrong")!.textContent = "";
  if (box.name === "test") {
    a.test = !!box.value;
    return refill("[name=test]:checked");
  }
  a[box.name as "title"] = box.value;
  if (category(a.course)) a.test = false;
  if (box.name === "course") return refill("[name=course]:checked");
  ghost();
});
document.addEventListener("submit", (e) => {
  const a = app.adding;
  if (!a || !(e.target as HTMLElement).matches(".new")) return;
  e.preventDefault();
  if (!a.title.trim()) return wrong("Give it a name.", "[name=title]");
  if (!a.course) return wrong(`Pick a ${belongs().toLowerCase()}.`, "[name=course]");
  if (!a.day) return wrong("Pick a date.", "[data-pick]");
  if (!free(a.day)) return wrong("Pick a day that's still ahead.", "[data-pick]");
  if ((a.test || a.to) && !a.from) return wrong("Give it a start time.", "[name=from]");
  if (backwards(a)) return wrong("It ends before it starts.", "[name=to]");
  void finish({ ...a, title: a.title.trim() });
});
document.addEventListener("click", ({ target, clientY }) => {
  const node = target as HTMLElement;
  if (node.closest(".new")) {
    if (node.closest("[data-stop]")) {
      stop();
      return $(by("add", from))?.focus({ preventScroll: true });
    }
    const now = node.closest<HTMLElement>("[data-usual]"),
      day = node.closest<HTMLElement>("[data-pick]");
    const more = node.closest<HTMLElement>("[data-new-category]");
    if (more)
      return edit(more, undefined, (name) => {
        Object.assign(app.adding ?? {}, { course: name, test: false });
        draw();
        side().querySelector<HTMLElement>("[name=course]:checked")?.focus({ preventScroll: true });
      });
    if (now) {
      app.adding!.from = now.dataset.usual;
      return refill("[name=from]");
    }
    if (day)
      return choose(day, app.adding!.day, (d) => {
        app.adding!.day = d;
        refill("[data-pick]");
      });
    return;
  }
  const link = node.closest<HTMLElement>("main [data-add]");
  if (link) return app.tab === "list" ? openLine() : start(link.dataset.add!, { day: link.dataset.add || undefined });
  // The empty part of a day adds to that day. An hour starts a test there.
  const cell = node.closest<HTMLElement>("#calendar .free[data-day]");
  if (!cell || node.closest("[data-id], .ghost")) return;
  const { day, open } = cell.dataset;
  if (!open) return start(day!, { day });
  const hour =
    Math.floor((clientY - cell.getBoundingClientRect().top) / parseFloat(getComputedStyle(cell).getPropertyValue("--hour"))) + +open;
  const m = Math.min(Math.max(hour, 0), 23) * 60;
  start(day!, { day, test: true, from: field(m), to: field(Math.min(m + 60, 1439)) });
});
