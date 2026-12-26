// The app's top line is also the window's: on Windows it holds its buttons,
// and on a Mac it makes room for them.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { html, put } from "./html.ts";
import { $ } from "./motion.ts";

const shape = (d: string) =>
  html`<svg viewBox="0 0 10 10" width="10" height="10" fill="none" stroke="currentColor" aria-hidden="true"><path d="${d}"/></svg>`;
export function titleBar(agent = navigator.userAgent) {
  if (/Mac OS/.test(agent)) return $(".top").classList.add("mac");
  if (!/Windows/.test(agent)) return;
  $(".top").classList.add("windows");
  const box = $(".window"),
    all = [
      ["Minimize", "M0 5.5h10", "minimize"],
      ["Maximize", "M.5.5h9v9h-9z", "toggleMaximize"],
      ["Close", "M0 0l10 10M10 0L0 10", "close"],
    ] as const;
  box.hidden = false;
  put(box, html`${all.map(([name, d, does]) => html`<button aria-label="${name}" data-does="${does}">${shape(d)}</button>`)}`);
  box.onclick = ({ target }) => {
    const does = (target as HTMLElement).closest<HTMLElement>("[data-does]")?.dataset.does as (typeof all)[number][2] | undefined;
    if (does) void getCurrentWindow()[does]();
  };
}
