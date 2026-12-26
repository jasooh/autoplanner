// A whole term of a Planning student, from the first click to the last exam.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Saved } from "../src/plan.ts";
import { on, settled, type Sites } from "./bench.ts";
import { differences, stays } from "./look.ts";
import { planning, SECTIONS } from "./planning.ts";
import { b, check, click, entry, first, has, lacks, page, pick, reopen, row, shut, side } from "./tools.ts";

/** Every page agrees with the database, and nothing is out of place. */
async function right(when: string) {
  await shut();
  assert.deepEqual(await differences(b, page), [], when);
  assert.deepEqual(await stays(page), [], when);
  await click("#tab-list");
}
const idOf = async (course: string, title: string) =>
  (await b.call<Saved>("saved")).entries.find((e) => e.course === course && e.title.startsWith(title))!;
const open = async (course: string, title: string) => {
  const { id } = await idOf(course, title),
    at = page.locator(`#list [data-id="${id}"]`);
  if (!(await at.isVisible())) await click(".past-list summary");
  await at.click();
  await has("main > .detail", title);
};
const extendTo = async (how: "yes" | "ask", quick?: string) => {
  await side().locator("[data-extend]").click();
  await click(`.extend [data-to="${quick}"]`);
  await click(`.extend [data-end="${how}"]`);
};
const day = async (now: string, sites?: Sites) => {
  await page.context().close();
  if (sites) await b.call("bench_sites", sites);
  await reopen({ now, width: 1200, height: 750 });
  await page.evaluate(() => document.querySelector<HTMLElement>(".checking:popover-open")?.hidePopover());
};

test("a Planning student's term, from signing in to the last exam", { timeout: 120_000 }, async () => {
  const sites = planning(),
    find = (course: string, title: string) => sites.items.filter((i) => i.course === course && i.title === title);
  await first(sites, { now: "2027-01-11T09:15:00-05:00", width: 1200, height: 750 });

  // Signing in, her classes, her sections.
  await click('[data-does="start"]');
  await has("#setup", "Are these your Winter 2027 classes?");
  await has("#setup .classes", "PLAN 133 Planning for Equity, Justice and the Public Interest");
  assert.equal(await page.locator("#setup .classes li").count(), 5);
  await click('[data-does="yes"]');
  for (let n = 0; n < 3; n++) {
    await page.waitForSelector("#setup .sections");
    const { of, kind } = (await page
      .locator("#setup [data-section]")
      .first()
      .evaluate((x) => ({ ...(x as HTMLElement).dataset }))) as { of: string; kind: string };
    assert.deepEqual(await stays(page), []);
    await click(`#setup [data-section="${SECTIONS[`${of}/${kind}`]}"]`);
    await page.waitForFunction(([o, k]) => !document.querySelector(`#setup [data-of="${o}"][data-kind="${k}"]`), [of, kind]);
  }
  await has("#setup h1", "Here's your Winter 2027");
  await has("#setup", "Classes run from Mon, Jan 11 to Mon, Apr 12");
  await has("#setup .cards", "Studio 201 Wed, Fri 1:30 to 4:20 p.m., QX 3103");
  assert.deepEqual(await stays(page), []);
  await click('[data-does="open"]');
  await has(".tour", "Hey Isabella!");
  await click(".tour [data-end]");
  await page.waitForSelector(".tour", { state: "hidden" });
  await page.waitForTimeout(50);
  if (await page.isVisible(".tour")) await click(".tour [data-end]");
  await right("on the first day");

  // The two dates of the policy brief: nothing is picked for her.
  await click("#tab-attention");
  await page.locator("[data-at]", { hasText: "Policy brief" }).click();
  await page.locator("#attention .picks button", { hasText: "Outline" }).click();
  await has("#attention", "Policy brief is due Wed, Feb 10");
  await right("after choosing Outline's date");

  // An extension that is approved, one she only asked for, and her own work.
  await open("PLAN 110", "Project 1");
  await extendTo("yes", "2027-01-29");
  await has(".toast", "is now due Fri, Jan 29");
  await open("PLAN 133", "Positionality statement");
  await extendTo("ask", "2027-02-06");
  await right("after two extensions");
  await click("#list .add");
  await page.fill(".line input", "plan 110 buy foam board feb 3 5pm");
  await click(".line .check");
  await has("#list", "Buy foam board");
  await right("after adding");

  // January 28: a site moves something, and Odyssey posts a seat.
  find("ENVS 178", "Assignment 1")[0].when = on("02-03 23:59");
  find("GEOG 101", "Midterm")[0].seat = "F 14";
  // LEARN gives another day for what she has an extension on.
  find("PLAN 110", "Project 1: Neighbourhood photo essay")[0].when = on("01-28 13:30");
  await day("2027-01-28T10:00:00-05:00", sites);
  assert.equal((await idOf("ENVS 178", "Assignment 1")).when!.day, "2027-02-03");
  assert.equal((await idOf("PLAN 110", "Project 1")).when!.day, "2027-01-29", "her extension stays");
  await has(".now", "Project 1: Neighbourhood photo essay may be due today");
  await right("on January 28");
  await click("#tab-attention");
  await page.locator("[data-at]", { hasText: "Project 1" }).click();
  await page.locator("#attention .picks button", { hasText: "Yours" }).click();
  await has("#attention", "is due Fri, Jan 29");
  await right("after keeping hers");
  await open("GEOG 101", "Midterm");
  await has("main > .detail", "Seat F 14");

  // The instructor says yes, but to one day less, and then she changes her mind.
  await open("PLAN 133", "Positionality statement");
  await side().locator('[data-do="approve"]').click();
  await has(".toast", "Sat, Feb 6");
  await right("after the approval");
  await click("#tab-list");
  await open("PLAN 133", "Positionality statement");
  await side().locator('[data-do="end_extension"]').click();
  await has("main > .detail", "Fri, Feb 5");
  await right("after undoing it");

  // One is finished on the list, one in the details, and one was not after all.
  await click("#tab-list");
  await page.locator("#list > .rows [data-tick]").first().click();
  await has(".done-list summary", "1 done");
  await right("after finishing one");
  await open("GEOG 101", "Reading quiz 2");
  await side().locator('[data-do="done"]').click();
  await has(".done-list summary", "2 done");
  await right("after finishing two");
  await click(".toast button");
  await has(".done-list summary", "1 done");
  await right("after taking one back");

  // Deleting, putting back, renaming, a new time.
  await open("GEOG 101", "Reading quiz 2");
  await side().locator('[data-do="delete"]').click();
  await has(".toast", "Reading quiz 2 deleted");
  await right("after deleting");
  await click(".gone-list summary");
  await page.locator(".gone-list [data-put]").click();
  await has("#list .rows", "Reading quiz 2");
  await open("PLAN 103", "Official plan amendment");
  await side().locator('[data-piece="title"]').click();
  await page.fill(".typing input", "Staff report");
  await page.keyboard.press("Enter");
  await has("main > .detail", "Staff report");
  await right("after renaming");

  // February 12, before reading week. LEARN is down for one class.
  sites.failing = { "PLAN 110": [{ part: "Assignments", problem: "Down" }] };
  const before = await b.call<Saved>("saved");
  await day("2027-02-12T16:00:00-05:00", sites);
  const after = await b.call<Saved>("saved");
  assert.deepEqual(
    after.entries.filter((e) => e.course === "PLAN 110"),
    before.entries.filter((e) => e.course === "PLAN 110"),
    "nothing of a class that couldn't be read is lost",
  );
  await right("with one class unread");
  await click("#tab-calendar");
  await click('[data-view="week"]');
  await click('#calendar [data-step="1"]');
  await has("#calendar", "Feb 15 to 19");
  await has("#calendar", "No classes this week");

  // March 24: she answers what is left, and the rest of the term is quiet.
  delete sites.failing;
  await day("2027-03-22T08:00:00-04:00", sites);
  await right("on March 22");
  await click("#tab-attention");
  await page.locator("[data-at]", { hasText: "Community engagement critique" }).click();
  await click('#attention [data-answer="2027-03-26"]');
  await page.fill(".timer [name=from]", "13:20");
  await click(".timer .check");
  await has("#attention", "Fri, Mar 26, 1:20 p.m.");
  await right("after giving a date");
  await click("#tab-list");
  await open("PLAN 133", "Community engagement critique");
  await extendTo("yes", "2027-04-02");
  await has("#list", "Extended, was Mar 26");
  // Her date passes while LEARN gives a later one: the later one counts.
  await open("ENVS 178", "Lab 9");
  await extendTo("yes", "2027-04-03");
  find("ENVS 178", "Lab 9")[0].when = on("04-08 23:59");
  await day("2027-04-05T10:00:00-04:00", sites);
  assert.equal((await idOf("ENVS 178", "Lab 9")).when!.day, "2027-04-03");
  await has("#list .rows", "Thu, Apr 8 ENVS 178 Lab 9");
  await right("after her date has passed");
  // The end of the term is the last day there is.
  await open("PLAN 133", "Take-home final");
  await side().locator("[data-extend]").click();
  assert.ok(await page.locator('.extend [data-to="2027-04-27"]').isEnabled());
  await click('.extend [data-to=""]');
  await pick("April 30");
  await click('.extend [data-end="yes"]');
  await has(".toast", "Fri, Apr 30");
  await right("after the last extension");

  // The make-up day for Good Friday, and the last evening.
  await day("2027-04-12T11:00:00-04:00");
  await has(".next", "PLAN 133");
  await has(".now", "Portfolio is due today");
  await right("on the last day of classes");
  await day("2027-04-30T13:00:00-04:00");
  await has("#list", "Nothing left");
  await right("when it is all over");
  await day("2027-06-01T13:00:00-04:00");
  await right("a month later");
  assert.equal((await entry("Buy foam board")).when!.time, "17:00");
  await lacks("#list", /undefined|null|NaN/);
});
