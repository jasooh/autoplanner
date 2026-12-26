// Her own categories, for what isn't a class: making one, and changing it.
import { invoke } from "@tauri-apps/api/core";
import { html, put } from "./html.ts";
import { $, beside, by, move, type Where } from "./motion.ts";
import type { Saved } from "./plan.ts";
import { draw, hush, toast } from "./planner.ts";
import { app, categories, category, next, take } from "./state.ts";
import { TAKEN } from "./words.ts";

type Change = { add: string } | { rename: { id: number; name: string } } | { delete: number } | { put_back: number };

async function save(action: Change): Promise<boolean> {
  const { practice } = app,
    saved = await next(() => invoke<Saved>("category", { action, practice }));
  if (saved) take(saved);
  return !!saved;
}
const plain = (name: string) => name.replace(/\s+/g, "").toLowerCase();
const taken = (name: string, id?: number) =>
  app.saved.courses.some((c) => plain(c) === plain(name)) || categories().some((c) => c.id !== id && plain(c.name) === plain(name));

/** Shows one, and nothing else. */
function open(name: string) {
  app.only = name;
  draw();
  move(`#${app.tab}, main > .detail`, { opacity: 0.25 });
  $(`.filter ${by("class", name)}`)?.focus({ preventScroll: true });
}

/** A new one, or `name` to change that one. `then` gets the new one's name. */
export function edit(link: Where, name?: string, then: (name: string) => void = open) {
  const box = $(".category"),
    was = name === undefined ? undefined : category(name);
  if (name !== undefined && !was) return;
  put(
    box,
    html`<form class="edit"><label>${was ? "Name" : "New category"}<input name="category" value="${was?.name ?? ""}" autocomplete="off" maxlength="24"></label>
    <div class="acts"><button class="check">${was ? "Save" : "Add"}</button>${was && html`<button type="button" class="plain" data-drop>Delete</button>`}</div></form>`,
  );
  const input = box.querySelector("input")!;
  input.oninput = () => input.setCustomValidity("");
  box.onclick = async ({ target }) => {
    if (!was || !(target as HTMLElement).closest("[data-drop]")) return;
    box.hidePopover();
    if (!(await save({ delete: was.id }))) return draw();
    draw();
    toast(`${was.name} deleted`, () => putBack(was.id));
    $('.filter [data-class=""]').focus({ preventScroll: true });
  };
  box.onsubmit = async (e) => {
    e.preventDefault();
    const text = input.value.trim().replace(/\s+/g, " ");
    const no = !text ? "Give it a name first." : taken(text, was?.id) ? TAKEN : "";
    if (no) {
      input.setCustomValidity(no);
      input.reportValidity();
      return input.focus();
    }
    box.hidePopover();
    if (was && was.name === text) return;
    const known = new Set(app.saved.categories.map((c) => c.id));
    if (!(await save(was ? { rename: { id: was.id, name: text } } : { add: text }))) return draw();
    if (was) {
      draw();
      return $(`.filter ${by("class", app.only)}`)?.focus({ preventScroll: true });
    }
    then(categories().find((c) => !known.has(c.id))?.name ?? "");
  };
  beside(box, link);
  input.focus();
  input.select();
}

/** Everything that was in it comes back too. */
export async function putBack(id: number) {
  hush();
  const done = await save({ put_back: id }),
    c = categories().find((x) => x.id === id);
  if (done && c) open(c.name);
  else draw();
}

document.addEventListener("click", ({ target }) => {
  const node = target as HTMLElement,
    link = node.closest<HTMLElement>("[data-new-category]"),
    old = node.closest<HTMLElement>("[data-rename]");
  if (link && link.closest(".filter")) edit(link);
  if (old) edit(old, old.dataset.rename);
  const back = node.closest<HTMLElement>("[data-put-category]");
  if (back) void putBack(+back.dataset.putCategory!);
});
