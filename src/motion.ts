// Short movements that show what changed. None if she asked for less motion.
export const $ = <T extends HTMLElement = HTMLElement>(what: string): T => document.querySelector<T>(what)!;
export const $$ = (what: string) => [...document.querySelectorAll<HTMLElement>(what)];
/** Finds a node by one of its data values, whatever characters are in it. */
export const by = (name: string, value: string) => `[data-${name}="${CSS.escape(value)}"]`;

export const still = matchMedia("(prefers-reduced-motion: reduce)");
export const wait = (ms: number) => new Promise((r) => setTimeout(r, still.matches ? 0 : ms));

export function move(what: string, from: Keyframe, ms = 190) {
  if (!still.matches) for (const node of $$(what)) node.animate([from, {}], { duration: ms, easing: "cubic-bezier(.2, .7, .2, 1)" });
}

/** Changes a page, then moves the old one off it. Going back runs in reverse. */
export function turn(what: string, change: () => void, back = false) {
  $$(".leaving").forEach((n) => n.remove());
  $$(".turning").forEach((n) => {
    n.classList.remove("turning");
    n.style.minHeight = "";
  });
  const now = $(what),
    was = now.getBoundingClientRect(),
    old = now.cloneNode(true) as HTMLElement;
  change();
  const page = $(what),
    stage = page.parentElement!;
  if (still.matches) return;
  const at = stage.getBoundingClientRect();
  old.classList.add("leaving");
  old.inert = true;
  Object.assign(old.style, {
    left: `${was.left - at.left}px`,
    top: `${was.top - at.top}px`,
    width: `${was.width}px`,
    zIndex: back ? 0 : 2,
  });
  stage.classList.add("turning");
  stage.append(old);
  page.classList.add("arriving");
  stage.style.minHeight = `${Math.max(at.height, was.bottom - at.top)}px`;
  // Both pages lie flat. The upper one is uncovered or covered from its right
  // edge, and a soft fold follows that edge like a turning leaf.
  const [upper, under] = back ? [page, old] : [old, page];
  const timing: KeyframeAnimationOptions = {
    duration: 230,
    easing: "cubic-bezier(.45, .05, .35, 1)",
    direction: back ? "reverse" : "normal",
    fill: "both",
  };
  const fold = document.createElement("div");
  fold.className = "leaving fold";
  const end = was.width,
    wide = Math.min(90, end * 0.12);
  Object.assign(fold.style, {
    left: old.style.left,
    top: old.style.top,
    width: `${wide}px`,
    height: `${Math.max(old.offsetHeight, page.offsetHeight)}px`,
  });
  stage.append(fold);
  const runs = [
    upper.animate({ clipPath: ["inset(0)", "inset(0 100% 0 0)"] }, timing),
    under.animate({ clipPath: ["inset(0 0 0 100%)", "inset(0)"] }, timing),
    fold.animate(
      [
        { transform: `translateX(${end}px) scaleX(0)` },
        { transform: `translateX(${end / 2 - wide}px) scaleX(1)`, offset: 0.5 },
        { transform: "translateX(0) scaleX(0)" },
      ],
      timing,
    ),
  ];
  Promise.allSettled(runs.map((r) => r.finished)).then(() => {
    runs.forEach((r) => r.cancel());
    if (!old.isConnected) return;
    stage.querySelectorAll(":scope > .leaving").forEach((n) => n.remove());
    stage.classList.remove("turning");
    stage.style.minHeight = "";
    page.classList.remove("arriving");
  });
}

/** Where every heading and row of the list is, to see what moved. */
export function places(): Map<string, number> {
  const top = $("#list").getBoundingClientRect().top;
  return new Map($$("#list > h2, #list > ul > li").map((n) => [rowKey(n), n.getBoundingClientRect().top - top]));
}
const rowKey = (n: HTMLElement) => n.querySelector<HTMLElement>("[data-id]")?.dataset.id ?? n.textContent!;
/** Rows glide from where they were. */
export function slide(before: Map<string, number>, scrolled = 0, skip?: string): Animation[] {
  if (still.matches) return [];
  const now = places();
  return $$("#list > h2, #list > ul > li").flatMap((n) => {
    const key = rowKey(n),
      moved = (before.get(key) ?? NaN) - now.get(key)! + scrolled;
    if (key === skip || !(Math.abs(moved) > 0.5)) return [];
    return [n.animate([{ transform: `translateY(${moved}px)` }, {}], { duration: 260, easing: "cubic-bezier(.2, .7, .2, 1)" })];
  });
}

export type Where = { getBoundingClientRect(): DOMRect };
/** Where something is or, once the page has been drawn anew, last was. */
export function pin(at: Where): Where {
  let last = at.getBoundingClientRect();
  return { getBoundingClientRect: () => (at instanceof Element && !at.isConnected ? last : (last = at.getBoundingClientRect())) };
}
const pinned = new Map<HTMLElement, Where>();
const inside = (at: number, size: number, room: number) => Math.max(8, Math.min(at, room - size - 8));
/** Opens a pop-up next to what it is about. */
export function beside(box: HTMLElement, at: Where) {
  if (!pinned.has(box)) grown.observe(box);
  pinned.set(box, pin(at));
  if (!box.matches(":popover-open")) box.showPopover();
  place(box);
}
function place(box: HTMLElement) {
  const at = pinned.get(box)!.getBoundingClientRect(),
    high = box.offsetHeight;
  box.style.left = `${inside(at.left, box.offsetWidth, innerWidth)}px`;
  box.style.top = `${inside(at.bottom + 6 + high > innerHeight ? at.top - high - 6 : at.bottom + 6, high, innerHeight)}px`;
}
// It stays next to it when the window changes, and in the window as it grows.
addEventListener("resize", () => $$(".picker:popover-open").forEach(place));
const grown = new ResizeObserver((all) => {
  for (const { target } of all) {
    const box = target as HTMLElement;
    if (box.matches(":popover-open")) box.style.top = `${inside(parseFloat(box.style.top), box.offsetHeight, innerHeight)}px`;
  }
});
