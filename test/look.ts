// Two things that must hold on any page at any moment: every page says the same
// as the database, and nothing is cut off, covered or out of the window.
import type { Page } from "playwright";
import { dated as dayName, minutes, oclock, inWaterloo } from "../src/days.ts";
import { byDate, group, GROUPS, listed, mayBeDue, question, stand, type Saved } from "../src/plan.ts";
import type { Bench } from "./bench.ts";

const flat = (text: string) => text.replace(/\s+/g, " ").trim();

/** Goes through the list, all months of the calendar and the number on Needs
 * attention, and says where they differ from what is saved. */
export async function differences(b: Bench, page: Page): Promise<string[]> {
  const saved = await b.call<Saved>("saved"),
    now = inWaterloo(new Date(await page.evaluate(() => Date.now()))),
    found: string[] = [];
  const all = byDate(saved.entries.map((e) => stand(e, now)).filter((i) => !i.gone));
  const list = page.locator(".page:not(.leaving) #list");
  await page.click(".term");
  await page.waitForFunction(() => !document.querySelector(".leaving"));
  const rows = await list.locator("[data-id]").evaluateAll((n) =>
    n.map((x) => {
      const get = (c: string) => (x.querySelector(c) as HTMLElement | null)?.textContent ?? "";
      return {
        id: (x as HTMLElement).dataset.id!,
        day: get(".day"),
        course: get(".course"),
        title: get("strong"),
        time: get(".time"),
        what: get(".what"),
        past: !!x.closest(".past-list"),
        done: !!x.closest(".done-list"),
      };
    }),
  );
  const wanted = [
    ...GROUPS.flatMap((g) => all.filter((i) => listed(i) && group(i, now) === g)),
    ...all.filter((i) => i.done).reverse(),
    ...all.filter((i) => !listed(i) && !i.done).reverse(),
  ];
  if (rows.map((r) => r.id).join() !== wanted.map((i) => i.id).join())
    found.push(`the list has ${rows.map((r) => r.title).join(", ")}\n  instead of ${wanted.map((i) => i.title).join(", ")}`);
  for (const i of wanted) {
    const r = rows.find((x) => x.id === i.id);
    if (!r) continue;
    const time = i.at!.time ? `${oclock(minutes(i.at!.time))}${i.at!.until ? `to ${oclock(minutes(i.at!.until))}` : ""}` : "No time given";
    const is = [r.day, r.course, r.title, flat(r.time), r.past, r.done],
      should = [dayName(i.at!.day), i.course, flat(i.title), time, !listed(i) && !i.done, i.done];
    if (JSON.stringify([...is.slice(0, 2), flat(r.title), ...is.slice(3)]) !== JSON.stringify(should))
      found.push(`the row of ${i.title} says ${is} instead of ${should}`);
    if ((!!i.ext && !i.clash.length && !i.done) !== /Extended, was/.test(r.what))
      found.push(`${i.title}: extended ${!!i.ext}, but the row says "${r.what}"`);
    if ((!!i.ask && !i.done) !== /Asked for/.test(r.what)) found.push(`${i.title}: asked ${!!i.ask}, but the row says "${r.what}"`);
  }
  const band = await page.locator(".now").innerText(),
    due = all.filter((i) => mayBeDue(i, now.day, now));
  if (!due.length !== /Nothing is due today/.test(band)) found.push(`${due.length} due today, but the top says "${flat(band)}"`);
  for (const i of due) if (!flat(band).includes(flat(i.title))) found.push(`${i.title} is due today, but the top says "${flat(band)}"`);

  const badge = Number(await page.locator("#tab-attention b").textContent()),
    needs =
      saved.entries.map((e) => stand(e, now)).filter((i) => question(i) && !i.need?.later).length +
      saved.sections.filter((c) => !c.chosen).length;
  if (badge < needs || badge > needs + 1) found.push(`Needs attention says ${badge}, but ${needs} are open`);

  await page.click("#tab-calendar");
  await page.waitForFunction(() => !document.querySelector(".leaving"));
  await page.click('[data-view="month"]');
  for (let n = 0; n < 5 && (await page.locator('#calendar [data-step="-1"]:not(:disabled)').count()); n++)
    await page.click('#calendar [data-step="-1"]');
  const seen = new Set<string>();
  for (let n = 0; n < 5; n++) {
    await page.waitForFunction(() => !document.querySelector(".leaving"));
    for (const x of await page
      .locator("#calendar td:not(.other) [data-id]")
      .evaluateAll((all) =>
        all.map(
          (x) =>
            `${(x as HTMLElement).dataset.id} ${x.classList.contains("maybe") ? "maybe " : ""}${(x.closest("td") as HTMLElement).dataset.day}`,
        ),
      ))
      seen.add(x);
    if (!(await page.locator('#calendar [data-step="1"]:not(:disabled)').count())) break;
    await page.click('#calendar [data-step="1"]');
  }
  const should = new Set(
    all.flatMap((i) => {
      const main = i.open ? i.at!.day : i.when!.day,
        others =
          i.past || i.done
            ? []
            : (i.open ? i.two : i.clash)
                .filter((s) => s.when.day !== i.at!.day || s.when.time !== i.at!.time)
                .map((s) => s.when.day)
                .filter((d) => d !== main);
      return [`${i.id} ${i.open && !i.done ? "maybe " : ""}${main}`, ...others.map((d) => `${i.id} maybe ${d}`)];
    }),
  );
  for (const x of should) if (!seen.has(x)) found.push(`the calendar lacks ${x}`);
  for (const x of seen) if (!should.has(x)) found.push(`the calendar has ${x}, which is not saved`);
  return found;
}

/** What is out of the window, covered or cut off right now. */
export const broken = (page: Page) =>
  page.evaluate(() => {
    const found: string[] = [],
      W = innerWidth,
      H = innerHeight;
    if (document.querySelector(".leaving")) return found;
    const name = (n: Element) =>
      `${n.localName}${n.id && `#${n.id}`}${[...n.classList].map((c) => `.${c}`).join("")}${Object.entries((n as HTMLElement).dataset)
        .filter(([k]) => k !== "css")
        .map(([k, v]) => `[${k}=${v}]`)
        .join("")} "${((n as HTMLElement).innerText ?? "").replace(/\s+/g, " ").slice(0, 40)}"`;
    const inner = document.querySelector("#scroll")!;
    for (const n of [document.documentElement, inner])
      if (n.scrollWidth > n.clientWidth) found.push(`the page is ${n.scrollWidth}px wide in ${n.clientWidth}px`);
    for (const p of document.querySelectorAll(":popover-open, .tour:not([hidden]), .toast:not([hidden])")) {
      const r = p.getBoundingClientRect();
      if (r.width && (r.left < -1 || r.top < -1 || r.right > W + 1 || r.bottom > H + 1))
        found.push(`${name(p)} is out of the window: ${[r.left, r.top, r.right, r.bottom].map(Math.round)} of ${W} by ${H}`);
    }
    const over = ":popover-open, .tour, .toast, .veil, .top, .tabs",
      parts = [...document.querySelectorAll<HTMLElement>("button, input, select, summary, [role=tab]")].filter(
        (n) => n.checkVisibility({ visibilityProperty: true, opacityProperty: true }) && !n.closest("[inert], .leaving"),
      );
    for (const n of parts) {
      const r = n.getBoundingClientRect();
      if (r.width < 2 || r.height < 2 || n.matches("input[type=radio], input[type=checkbox]")) continue;
      if (r.left < -14 || r.right > (inner.contains(n) ? inner.clientWidth : W) + 1)
        found.push(`${name(n)} is out of the window: ${Math.round(r.left)} to ${Math.round(r.right)} of ${W}`);
      const x = r.left + r.width / 2,
        y = r.top + r.height / 2;
      if (x < 0 || y < 0 || x > W || y > H) continue;
      // Scrolled out of its own small list.
      const small = [n.closest(".shelf"), n.closest(".filter"), n.closest(".timer .quick")].map((s) => s?.getBoundingClientRect());
      if (small.some((s) => s && s.height && (y < s.top + 2 || y > s.bottom - 2))) continue;
      const top = document.elementFromPoint(x, y);
      if (top && top !== n && !n.contains(top) && !top.contains(n) && !top.closest(over))
        found.push(`${name(n)} is covered by ${name(top)}`);
      // A long name of hers ends in dots, and shows whole when she points at it.
      const dots = !!n.title && getComputedStyle(n).textOverflow === "ellipsis";
      // The words of a button stay on one line, and inside it.
      if (
        n.matches("button") &&
        getComputedStyle(n).borderTopStyle !== "none" &&
        !n.closest(".cal, .week") &&
        !n.children.length &&
        n.textContent!.trim()
      ) {
        const words = document.createRange();
        words.selectNodeContents(n);
        const w = words.getBoundingClientRect();
        if (w.top < r.top - 1 || w.bottom > r.bottom + 1 || w.left < r.left - 1 || (!dots && w.right > r.right + 1))
          found.push(`${name(n)} does not fit in its button`);
        else if (n.textContent!.trim().length < 16 && w.height > parseFloat(getComputedStyle(n).fontSize) * 2.2)
          found.push(`${name(n)} is on two lines`);
      }
      if (
        !n.matches("input, select") &&
        !n.closest(".cal, .week") &&
        getComputedStyle(n).overflow !== "visible" &&
        !dots &&
        n.scrollWidth > n.clientWidth + 1
      )
        found.push(`${name(n)} is cut off`);
    }
    for (const row of document.querySelectorAll<HTMLElement>(".month, .bar, .top")) {
      if (!row.checkVisibility() || row.closest(".leaving")) continue;
      const r = row.getBoundingClientRect();
      for (const n of row.children) {
        const c = n.getBoundingClientRect();
        if (c.width && (c.right > r.right + 1 || c.left < r.left - 1))
          found.push(`${name(n)} sticks out of its row by ${Math.round(Math.max(c.right - r.right, r.left - c.left))}px`);
      }
    }
    // Words that run out of what they are in, onto something else.
    const lines = [...document.querySelectorAll<HTMLElement>("h1, h2, h3, p, dd, dt, b, strong, span, small, em, label, legend")].filter(
      (n) =>
        n.checkVisibility() &&
        !n.closest(".leaving, .echo, .cal, .week") &&
        [...n.childNodes].some((c) => c.nodeType === 3 && c.textContent!.trim()),
    );
    for (const n of lines) {
      const range = document.createRange();
      range.selectNodeContents(n);
      const r = range.getBoundingClientRect();
      if (r.width && r.right > W + 1) found.push(`${name(n)} runs out of the window`);
      const row = n.closest("button, li, .row, .card, td, dd")?.getBoundingClientRect();
      if (row && r.width && r.right > row.right + 2 && getComputedStyle(n).overflow === "visible")
        found.push(`${name(n)} runs ${Math.round(r.right - row.right)}px out of its place`);
    }
    return [...new Set(found)].slice(0, 6);
  });

/** What is still wrong after a moment. A busy computer can be late with a save
 * or with the size of the window, and rows still glide then. */
export async function stays(page: Page): Promise<string[]> {
  if (!(await broken(page)).length) return [];
  await page.waitForTimeout(400);
  return broken(page);
}
