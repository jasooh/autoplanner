// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { on, semester, settled } from "./bench.ts";
import { b, check, click, entry, extend, has, lacks, one, page, pick, reopen, row, shut, side, start } from "./tools.ts";

// Her own changes

test("her date wins over the old one, and a newly published one is asked about", async () => {
  await start(one("02-05 23:59"));
  await click('[data-piece="day"]');
  await pick("February 10");
  await has("#list", "Wed, Feb 10 CS 136 Essay");
  await check();
  await shut();
  await lacks("#list", /now/);
  await check(one("02-08 23:59"));
  await shut();
  await has("#list", "Wed, Feb 10 CS 136 Essay LEARN now says Feb 8");
  await click("#tab-attention");
  await has("#attention .ask", "Which date is right for Essay?");
  await click('[data-answer="2027-02-10"]');
  await has("#attention", "Wed, Feb 10, 11:59 p.m.");
  assert.deepEqual([(await entry("Essay")).when!.day, (await entry("Essay")).clash.length], ["2027-02-10", 0]);
});

test("a disagreement can be settled with a third day, keeping her time", async () => {
  await start(one("02-05 23:59"));
  await click('[data-piece="day"]');
  await pick("February 10");
  await has("#list", "Wed, Feb 10");
  await check(one("02-08 18:00"));
  await shut();
  await click("#tab-attention");
  await click('[data-answer="2027-02-11"]');
  await has("#attention .waiting", "Thu, Feb 11, 11:59 p.m.");
  await check();
  await shut();
  await has("#attention h2", "Nothing needs a date");
  await click("[data-undo-answer]");
  await has("#attention .ask", "Which date is right for Essay?");
});

test("a new time on the same day is asked about by its time", async () => {
  await start(one("02-05 23:59"));
  await click('[data-piece="time"]');
  await page.fill(".timer [name=from]", "22:00");
  await click(".timer .check");
  await has("#list", "10:00 p.m.");
  await check(one("02-05 17:00"));
  await shut();
  await has("#list", "5:00 p.m.");
  await has("main > .detail", "Keep 10:00 p.m. Use 5:00 p.m.");
  await click("#tab-attention");
  await click('[data-answer="2027-02-05"]');
  await has(".timer", "Yours: 10:00 p.m. LEARN: 5:00 p.m.");
  await click('.timer [data-n="1"]');
  await has("#attention .waiting", "Fri, Feb 5, 5:00 p.m.");
  assert.equal((await entry("Essay")).when!.time, "17:00");
});

test("a disagreement is only past once every date is", async () => {
  await start(one("02-05 23:59"));
  await click('[data-piece="day"]');
  await pick("February 10");
  await has("#list", "Wed, Feb 10");
  await check(one("02-04 23:59"));
  await page.context().close();
  await reopen({ now: "2027-02-06T09:00:00-05:00" });
  await has("#list", "Wed, Feb 10 CS 136 Essay LEARN now says Feb 4");
  await page.context().close();
  await reopen({ now: "2027-02-11T09:00:00-05:00" });
  await has("#list", "1 past");
  await lacks("#tab-attention", /\d/);
});

test("facts are edited in place and survive a check", async () => {
  await start({ ...one("02-08 19:00-20:50", { source: "Odyssey", title: "Midterm", test: true, room: "QX 1" }) });
  const was = await side().boundingBox();
  await click('[data-piece="seat"]');
  assert.deepEqual(await side().boundingBox(), was);
  await page.keyboard.type("C 12");
  await page.keyboard.press("Enter");
  await has("#list", "Room QX 1, seat C 12");
  await click('[data-piece="title"]');
  await page.keyboard.type("Big test");
  await page.keyboard.press("Tab");
  await has("#list", "Big test");
  await check();
  await shut();
  await has("#list", "Big test Room QX 1, seat C 12");
  await click('[data-do="restore"]');
  await has("#list", "Midterm Room QX 1, seat not posted yet");
});

test("escape and an empty name change nothing", async () => {
  await start(one("02-05 23:59"));
  await click('[data-piece="title"]');
  await page.keyboard.type("Oops");
  await page.keyboard.press("Escape");
  await has("#list", "Essay");
  await click('[data-piece="title"]');
  await page.fill(".typing input", "  ");
  await page.keyboard.press("Enter");
  await has("main > .detail", "Essay");
  assert.equal((await entry("Essay")).was, null);
});

test("clicking away from an edit keeps it, and goes where she clicked", async () => {
  await start(semester());
  await click('[data-piece="title"]');
  await page.keyboard.type("Renamed");
  await row("Lab report 1").click();
  await has("#list", "Renamed");
  await has("main > .detail", "Lab report 1 EARTH 121");
  await click('[data-piece="title"]');
  await page.keyboard.type("Doomed");
  await click('[data-do="delete"]');
  await has(".toast", "deleted");
  await has("#list", "1 deleted");
  assert.equal((await b.call("saved")).entries.filter((e) => e.gone).length, 1);
});

test("a time can't end before it starts, and a test always has one", async () => {
  await start(one("02-08 19:00-20:50", { source: "Odyssey", title: "Midterm", test: true }));
  await click('[data-piece="time"]');
  await page.fill(".timer [name=to]", "18:00");
  await click(".timer .check");
  assert.ok(await page.isVisible(".timer"));
  await page.fill(".timer [name=from]", "");
  await click(".timer .check");
  assert.ok(await page.isVisible(".timer"));
  assert.equal((await entry("Midterm")).when!.time, "19:00");
});

test("deleting can be undone, and stays through a check", async () => {
  await start(semester());
  await row("Lab report 1").click();
  await click('[data-do="delete"]');
  await has(".toast", "Lab report 1 deleted");
  await click(".toast button");
  await has("#list .rows", "Lab report 1");
  await row("Lab report 1").click();
  await click('[data-do="delete"]');
  await has(".toast", "deleted");
  await check();
  await shut();
  assert.equal(await row("Lab report 1").count(), 0);
  await click(".gone-list summary");
  await click("[data-put]");
  await has("#list .rows", "Lab report 1");
});

test("an answer to a date she didn't see is refused, and shows the new one", async () => {
  await start(one("02-05 23:59"));
  await click('[data-piece="day"]');
  await pick("February 10");
  await has("#list", "Wed, Feb 10");
  // Something else changes the date behind the page.
  await b.call("bench_sites", one("02-04 23:59"));
  await b.call("check", { missing: false, only: null });
  await extend("2027-02-12");
  await has(".toast", "This just changed. Have another look.");
  await has("#list", "Wed, Feb 10 CS 136 Essay LEARN now says Feb 4");
  assert.equal((await entry("Essay")).ext, null);
});

// Adding

test("a line of shorthand is added to her class and day", async () => {
  await start(semester());
  await click("#list > .add");
  await page.keyboard.type("stat 230 quiz 4 fri 5pm-6pm");
  await has(".line .parts", "STAT 230 Fri, Feb 5 5:00 to 6:00 p.m.");
  await page.keyboard.press("Enter");
  await has("#list .rows", "Fri, Feb 5 STAT 230 Quiz 4");
  const e = (await b.call("saved")).entries.find((x) => x.added)!;
  assert.deepEqual([e.course, e.when], ["STAT 230", { day: "2027-02-05", time: "17:00", until: "18:00" }]);
  await check();
  await shut();
  await has("#list .rows", "Quiz 4");
});

test("shorthand asks for what is missing, and never takes a day that is over", async () => {
  await start(semester());
  await click("#list > .add");
  await page.keyboard.type("report jan 12");
  await page.keyboard.press("Enter");
  await has(".timer", "STAT 230");
  await click('.timer [data-c="CS 136"]');
  await page.keyboard.press("Enter");
  assert.ok(await page.isVisible(".dates"));
  await pick("February 18");
  await page.keyboard.press("Enter");
  await has("#list .rows", /Thu, Feb 18 CS 136 Report/i);
});

test("the calendar's form says what is wrong and keeps what she typed", async () => {
  await start(semester());
  await click("#tab-calendar");
  await click("#calendar .month .add");
  await page.fill(".new [name=title]", "Oral");
  await click(".new .check");
  await has(".new .wrong", "Pick a class.");
  await page.locator(".new label", { hasText: "ENGL 119" }).click();
  await click(".new .check");
  await has(".new .wrong", "Pick a date.");
  await click(".new [data-pick]");
  await pick("February 4");
  await page.locator(".new label", { hasText: "Test" }).click();
  await click(".new .check");
  await has(".new .wrong", "Give it a start time.");
  await page.fill(".new [name=from]", "15:00");
  await page.fill(".new [name=to]", "14:00");
  await click(".new .check");
  await has(".new .wrong", "It ends before it starts.");
  assert.equal(await page.inputValue(".new [name=title]"), "Oral");
  await page.fill(".new [name=to]", "16:00");
  await click(".new .check");
  await has("#calendar .hold", "Oral");
  assert.equal((await entry("Oral")).test, true);
});

test("what she adds later turns up on a site without a double", async () => {
  await start(one("02-05 23:59"));
  await click("#list > .add");
  await page.keyboard.type("cs 136 a4 feb 11 23:59");
  await page.keyboard.press("Enter");
  await has("#list .rows", "Thu, Feb 11 CS 136 A4");
  const sites = one("02-05 23:59");
  sites.items.push({ source: "LearnDropbox", course: "CS 136", title: "A4", when: on("02-11 23:59") });
  await check(sites);
  await shut();
  assert.equal(await page.locator("#list .rows [data-id]").count(), 2);
  sites.items[1].when = on("02-13 23:59");
  await check(sites);
  await shut();
  await has("#list .rows", "Sat, Feb 13 CS 136 A4");
});
