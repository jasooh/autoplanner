// What the tests of the app share: opening it, and reading what it shows.
import assert from "node:assert/strict";
import { after, afterEach, before } from "node:test";
import type { Page } from "playwright";
import type { Entry, Saved } from "../src/plan.ts";
import { on, settled, startBench, type Bench, type Item, type Sites } from "./bench.ts";

export let b: Bench, page: Page;
let wrong: string[][] = [];
before(
  async () => {
    b = await startBench();
  },
  { timeout: 300_000 },
);
after(() => b?.stop());
// Whatever a test is about, nothing may fail or be blocked on the way.
afterEach(async () => {
  const w = wrong;
  wrong = [];
  await page
    ?.context()
    .close()
    .catch(() => {});
  assert.deepEqual(w.flat(), []);
});

type Look = Parameters<Bench["open"]>[0];
export async function start(sites: Sites, look?: Look, toured = true) {
  await b.seed(sites, toured);
  return reopen(look);
}
/** What went wrong in every window of a test counts, also one closed since. */
async function show(look?: Look) {
  const opened = await b.open(look);
  page = opened.page;
  wrong.push(opened.wrong);
}
export async function reopen(look?: Look) {
  await show(look);
  await settled(page);
  return page;
}
export const entry = async (title: string) => (await b.call("saved")).entries.find((e) => e.title === title) as Entry;
export const row = (title: string) =>
  page.locator(".page:not(.leaving) #list .rows [data-id]", { has: page.locator(`strong:text-is("${title}")`) });
export const side = () => page.locator(".page:not(.leaving) main > .detail");
export const click = (what: string) => page.click(what);
export const text = async (what: string) => (await page.locator(what).allInnerTexts()).join(" | ").replace(/\s+/g, " ").trim();
export const has = async (what: string, words: string | RegExp) => {
  const wanted = typeof words === "string" ? new RegExp(words.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")) : words;
  await page
    .waitForFunction(
      ([w, r, f]) =>
        new RegExp(r, f).test(
          [...document.querySelectorAll<HTMLElement>(w)]
            .map((n) => n.innerText)
            .join(" | ")
            .replace(/\s+/g, " "),
        ),
      [what, wanted.source, wanted.flags] as const,
    )
    .catch(async () => assert.match(await text(what), wanted));
};
export const lacks = async (what: string, words: RegExp) => assert.doesNotMatch(await text(what), words);
/** Picks a day in the small calendar. */
export const pick = (name: string) => page.locator(".dates").getByRole("button", { name }).click();
export const check = async (sites?: Sites) => {
  if (sites) await b.call("bench_sites", sites);
  await click("#check");
  await page.waitForSelector(".checking .leaf.end:not(.leaving)");
  await settled(page);
};
export const shut = () =>
  page.evaluate(() => document.querySelectorAll<HTMLElement>(".picker:popover-open").forEach((x) => x.hidePopover()));
export const one = (when: string, more: Partial<Item> = {}): Sites => ({
  courses: ["CS 136", "STAT 230"],
  items: [{ source: "LearnDropbox", course: "CS 136", title: "Essay", when: on(when), ...more }],
});
export const extend = async (day: string, how: "yes" | "ask" = "yes") => {
  await side().locator("[data-extend]").click();
  await click(`.extend [data-to="${day}"]`);
  await click(`.extend [data-end="${how}"]`);
};

/** Opens the app before it has been set up. */
export async function first(sites: Sites, look?: Look) {
  await b.call("bench_reset");
  await b.call("bench_sites", sites);
  await show(look);
}
