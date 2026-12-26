// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { on, semester } from "./bench.ts";
import { b, check, click, entry, extend, has, lacks, one, page, pick, reopen, row, shut, side, start } from "./tools.ts";

// Extensions

test("an approved extension moves it, says so, and can be undone", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-07");
  await has(".toast", "Essay is now due Sun, Feb 7");
  await has("#list", "Sun, Feb 7 CS 136 Essay Extended, was Feb 5 11:59 p.m. 4 days");
  await has("main > .detail", "Extended Was due Fri, Feb 5");
  assert.deepEqual((await entry("Essay")).when, { day: "2027-02-07", time: "23:59", until: null });
  await click(".toast button");
  await has("#list", "Fri, Feb 5 CS 136 Essay 11:59 p.m. 2 days");
  await lacks("#list", /Extended/);
});

test("an extension stays through a check, a restart and the old date", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-12");
  await has("#list", "Extended, was Feb 5");
  await check();
  await has(".checking", "Nothing changed");
  await page.context().close();
  await reopen({ now: "2027-02-08T09:00:00-05:00" });
  await has("#list", "Fri, Feb 12 CS 136 Essay Extended, was Feb 5");
  await lacks("#list", /past/);
});

test("a day she only asked for changes nothing until it is approved", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-07", "ask");
  await has(".toast", "Still due Fri, Feb 5 until it's approved");
  await has("#list", "Fri, Feb 5 CS 136 Essay Asked for Sun, Feb 7");
  assert.equal((await entry("Essay")).when!.day, "2027-02-05");
  await click('[data-do="refuse"]');
  await has(".toast", "Still due Fri, Feb 5");
  await lacks("#list", /Asked/);
  await extend("2027-02-07", "ask");
  await has("#list", "Asked for");
  await click('[data-do="approve"]');
  await has("#list", "Sun, Feb 7 CS 136 Essay Extended, was Feb 5");
});

test("the approved day can differ from the one she asked for", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-12", "ask");
  await has("#list", "Asked for");
  await side().locator("[data-extend]").click();
  await click('.extend [data-to=""]');
  await pick("February 9");
  await has(".extend", "Another day Tue, Feb 9");
  await click('.extend [data-end="yes"]');
  await has("#list", "Tue, Feb 9 CS 136 Essay Extended, was Feb 5");
  await lacks("#list", /Asked/);
});

test("while she waits to hear, it stays on the list after it was due", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-12", "ask");
  await has("#list", "Asked for");
  await page.context().close();
  await reopen({ now: "2027-02-06T09:00:00-05:00" });
  await has("#list h2", "Waiting to hear");
  await has("#list", "Essay Asked for Fri, Feb 12");
  await click('[data-do="approve"]');
  await has("#list", "Fri, Feb 12 CS 136 Essay Extended, was Feb 5");
});

test("a second extension still knows the first date, and undoing it goes all the way back", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-07");
  await has("#list", "Sun, Feb 7");
  await extend("2027-02-14");
  await has("#list", "Sun, Feb 14 CS 136 Essay Extended, was Feb 5");
  await click('[data-do="end_extension"]');
  await has("#list", "Fri, Feb 5 CS 136 Essay 11:59 p.m.");
  assert.equal((await entry("Essay")).ext, null);
});

test("an extension can't go past the end of the semester or into the past", async () => {
  const sites = one("04-20 23:59");
  sites.items.push({ source: "LearnDropbox", course: "CS 136", title: "Late one", when: on("01-28 23:59") });
  const { span } = await b.seed(sites);
  await reopen();
  await side().locator("[data-extend]").click();
  assert.ok(span!.last < "2027-05-01");
  for (const day of ["2027-04-21", "2027-04-22", "2027-04-27"])
    assert.equal(await page.isDisabled(`.extend [data-to="${day}"]`), day > span!.last, day);
  await shut();
  await click(".past-list summary");
  await row("Late one").click();
  await side().locator("[data-extend]").click();
  assert.ok(await page.isDisabled('.extend [data-to="2027-01-29"]'));
  await has(".extend", "Already past");
  await click('.extend [data-to="2027-02-04"]');
  await click('.extend [data-end="yes"]');
  await has("#list h2 + .rows", "Thu, Feb 4 CS 136 Late one Extended, was Jan 28");
});

test("it warns when other work is due on the new day", async () => {
  const sites = one("02-05 23:59");
  sites.items.push(
    { source: "LearnDropbox", course: "STAT 230", title: "Quiz", when: on("02-07 12:00") },
    { source: "LearnDropbox", course: "CS 136", title: "Lab", when: on("02-07 17:00") },
  );
  await start(sites);
  await side().locator("[data-extend]").click();
  await has('.extend [data-to="2027-02-07"]', "2 others due");
  await has('.extend [data-to="2027-02-06"]', "Nothing else due");
  await click('.extend [data-to="2027-02-07"]');
  await has(".extend .load", "Also due Sun, Feb 7 STAT 230 Quiz CS 136 Lab");
});

test("a new date after her extension: hers stays, and she is asked", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-12");
  await has("#list", "Extended");
  await check(one("02-09 23:59"));
  await has(".checking", "1 change CS 136 Essay LEARN now says Tue, Feb 9");
  await shut();
  await has("#list", "Fri, Feb 12 CS 136 Essay LEARN now says Feb 9");
  await has("#tab-attention", "1");
  await lacks("main > .detail .tools", /Extension/);
  await click('[data-do="keep"]');
  await has("#list", "Fri, Feb 12 CS 136 Essay Extended");
  await check();
  await has(".checking", "Nothing changed");
  await shut();
  await lacks("#list", /now/);
  await lacks("#tab-attention", /\d/);
});

test("a new date after her extension can be taken instead, and undone", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-12");
  await has("#list", "Extended");
  await check(one("02-09 23:59"));
  await shut();
  await click('[data-clash="0"]');
  await has("#list", "Tue, Feb 9 CS 136 Essay 11:59 p.m.");
  await lacks("#list", /Extended|now/);
  await click(".toast button");
  await has("#list", "Fri, Feb 12 CS 136 Essay LEARN now says Feb 9");
});

test("a new date before hers is not missed on the day itself", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-12");
  await has("#list", "Extended");
  await check(one("02-09 23:59"));
  await page.context().close();
  await reopen({ now: "2027-02-09T09:00:00-05:00" });
  await has(".now", "Essay may be due today CS 136. Yours is Fri, Feb 12, 11:59 p.m. LEARN says Tue, Feb 9, 11:59 p.m.");
  await click("#tab-calendar");
  await has('#calendar .due[data-day="2027-02-09"]', "? Essay");
  await has('#calendar .due[data-day="2027-02-12"]', "Essay");
});

test("the site giving the extended date is no disagreement", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-12");
  await has("#list", "Extended");
  await check(one("02-12 23:59"));
  await shut();
  await lacks("#list", /now/);
  await lacks("#tab-attention", /\d/);
  assert.equal((await entry("Essay")).when!.day, "2027-02-12");
});

test("a new date while she waits to hear is not missed", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-12", "ask");
  await has("#list", "Asked for");
  await check(one("02-04 23:59"));
  await shut();
  await has("#list", "Thu, Feb 4 CS 136 Essay");
  const e = await entry("Essay");
  assert.ok(e.when!.day === "2027-02-04" || e.clash.some((c) => c.when.day === "2027-02-04"));
});

test("an extended entry that disappears from the site stays", async () => {
  await start(one("02-05 23:59"));
  await extend("2027-02-12");
  await has("#list", "Extended");
  await check({ ...one("02-05"), items: [] });
  await shut();
  await has("#list", "Fri, Feb 12 CS 136 Essay Extended, was Feb 5");
});
