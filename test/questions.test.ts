// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { on, semester, settled, type Item, type Sites } from "./bench.ts";
import { b, check, click, entry, has, lacks, one, page, reopen, row, shut, side, start } from "./tools.ts";

// Needs attention

test("two dates: nothing is picked for her, and the earlier one counts", async () => {
  await start(semester());
  await has("#list", "Wed, Feb 10 CS 136 Lab 5 Two dates found");
  await row("Lab 5").click();
  await has("main > .detail", "LEARN says");
  await click('[data-use="1"]');
  await has("#list", "Fri, Feb 12 CS 136 Lab 5");
  await has("main > .detail", "You chose");
  await check();
  await shut();
  await has("#list", "Fri, Feb 12 CS 136 Lab 5");
  await click('main > .detail [data-do="unanswer"]');
  await has("#list", "Wed, Feb 10 CS 136 Lab 5 Two dates found");
});

test("a chosen date is asked about again when a site moves it", async () => {
  await start(semester());
  await row("Lab 5").click();
  await click('[data-use="1"]');
  await has("#list", "Fri, Feb 12 CS 136 Lab 5");
  const sites = semester();
  sites.items.find((i) => i.title === "Lab 5")!.when = on("02-06 23:59");
  await check(sites);
  await shut();
  await has("#list", "Fri, Feb 12 CS 136 Lab 5 LEARN now says Feb 6");
  await has("#tab-attention", "4");
});

test("the list of questions stays short, and the words show once one is open", async () => {
  const says =
    "Week 6 (Feb 8 to 12), bring two copies of your draft to class and give one to your partner, who reads it before the next class and writes a page about it. Drafts are not graded, but they count for taking part.";
  const sites = semester();
  sites.items.find((i) => i.title === "Essay draft")!.says = says;
  await start(sites);
  await click("#tab-attention");
  await lacks("#attention .waiting", /says|bring two copies|Field trip form due the week/);
  await has("#attention .waiting", "Essay draft No date");
  await has("#attention .waiting", "Lab 5 Two dates");
  for (const h of await page.locator("#attention .waiting li").evaluateAll((all) => all.map((n) => n.getBoundingClientRect().height)))
    assert.ok(h < 72, `${h}px high`);
  await page.locator("[data-at]", { hasText: "Essay draft" }).click();
  await has("#attention .says", "Week 6 (Feb 8 to 12)");
  await has("#attention .says mark", "Feb 8 to 12");
  await lacks("#attention .says", /taking part/);
  await click("#attention [data-all]");
  await has("#attention .says", "taking part");
});

test("two dates can be answered with a button as well as on the calendar", async () => {
  await start(semester());
  await click("#tab-attention");
  await page.locator("[data-at]", { hasText: "Lab 5" }).click();
  await has("#attention .picks", "LEARN Wed, Feb 10, 11:59 p.m. Outline Fri, Feb 12");
  await click('#attention .picks [data-pick="1"]');
  await has("#attention .waiting", "Lab 5 Fri, Feb 12");
  assert.equal((await entry("Lab 5")).when!.day, "2027-02-12");
});

test("the days to choose from flash, and stand out without motion too", async () => {
  await start(semester(), { motion: true });
  await click("#tab-attention");
  await settled(page);
  await page.locator("[data-at]", { hasText: "Essay draft" }).click();
  await settled(page);
  const look = (what: string) =>
    page
      .locator(what)
      .first()
      .evaluate((n) => {
        const s = getComputedStyle(n);
        return [s.animationName, s.outlineStyle, s.outlineWidth];
      });
  assert.deepEqual(await look("#attention .hint .cover"), ["flash", "solid", "3px"]);
  assert.equal((await look("#attention td:not(.hint) .cover"))[0], "none");
  await click('[data-answer="2027-02-10"]');
  await has(".timer", "No time");
  assert.equal(await page.locator("#attention .hint").count(), 0, "it stops once it is answered");
  await page.context().close();
  await reopen();
  await click("#tab-attention");
  await page.locator("[data-at]", { hasText: "Lab 5" }).click();
  assert.deepEqual(await look("#attention .hint .cover"), ["none", "solid", "3px"]);
});

test("the days to choose from are on the screen, even in the smallest window", async () => {
  await start(semester(), { width: 960, height: 600 });
  await click("#tab-attention");
  await page.locator("[data-at]", { hasText: "Essay draft" }).click();
  const all = await page.locator("#attention .hint").evaluateAll((n) => n.map((x) => x.getBoundingClientRect().bottom <= innerHeight));
  assert.deepEqual(all, [true, true, true, true, true]);
});

test("a day can be chosen with the keyboard", async () => {
  await start(semester());
  await click("#tab-attention");
  await page.locator("[data-at]", { hasText: "Essay draft" }).click();
  await page.keyboard.press("ArrowRight");
  const at = () => page.evaluate(() => (document.activeElement as HTMLElement).dataset.answer);
  assert.equal(await at(), "2027-02-08", "the first day it may be");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  assert.equal(await at(), "2027-03-02");
  await has("#attention .month", "March 2027");
  await page.keyboard.press("PageUp");
  assert.equal(await at(), "2027-02-03", "days that are over can't be picked");
  for (const k of ["ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight"]) await page.keyboard.press(k);
  await page.keyboard.press("Enter");
  await has(".timer", "No time");
  await page.keyboard.press("Escape");
  assert.equal((await entry("Essay draft")).when!.day, "2027-02-09");
});

test("what is on the calendar already isn't asked about, but can be", async () => {
  await start({
    courses: ["CS 136"],
    items: [
      { source: "LearnDropbox", course: "CS 136", title: "Lab 2: Sensors", when: on("02-05 23:59") },
      { source: "Outline", course: "CS 136", title: "Lab 2" },
    ],
    lines: { "CS 136": ["Hand in lab 2 on Feb 5"] },
  });
  assert.ok(await page.locator("#tab-attention b").isHidden());
  await click("#tab-attention");
  await has("#attention h2", "Nothing needs a date");
  await click("#attention .noted-list summary");
  await has("#attention .noted-list", "Lab 2 Lab 2: Sensors, Fri, Feb 5");
  await page.locator("#attention .noted-list [data-ask]").first().click();
  await has("#attention .ask", "When is Lab 2 due?");
  await click('[data-answer="2027-02-10"]');
  await click('.timer [data-time=""]');
  assert.equal((await entry("Lab 2")).when!.day, "2027-02-10");
});

test("a date of her own that is undone from the list leaves nothing behind", async () => {
  await start({
    courses: ["CS 136"],
    items: [
      { source: "LearnDropbox", course: "CS 136", title: "Lab 2: Sensors", when: on("02-05 23:59") },
      { source: "Outline", course: "CS 136", title: "Lab 2" },
    ],
  });
  await click("#tab-attention");
  await click("#attention .noted-list summary");
  await click("#attention .noted-list [data-ask]");
  await click('[data-answer="2027-02-10"]');
  await click('.timer [data-time=""]');
  await has("#attention .waiting", "Lab 2 Wed, Feb 10");
  await click("#tab-list");
  await row("Lab 2").click();
  await side().locator('[data-do="unanswer"]').click();
  await page.waitForFunction(() => !document.querySelector("#list")!.textContent!.includes("Feb 10"));
  await click("#tab-attention");
  await has("#attention h2", "Nothing needs a date");
  await has("#attention .noted-list", "Lab 2 Lab 2: Sensors, Fri, Feb 5");
});

test("something with no date gets a day, then a time", async () => {
  await start(semester());
  await click("#tab-attention");
  await page.locator("#attention .row [data-at]", { hasText: "Essay draft" }).click();
  await has("#attention .ask", "When is Essay draft due?");
  assert.equal(await page.locator("#attention .hint").count(), 5);
  await click('[data-answer="2027-02-10"]');
  await has(".timer", "No time");
  await click('.timer [data-time="23:59"]');
  await has("#attention .waiting", "Essay draft Wed, Feb 10, 11:59 p.m.");
  assert.deepEqual((await entry("Essay draft")).when, { day: "2027-02-10", time: "23:59", until: null });
  await page.locator("#attention .row", { hasText: "Essay draft" }).locator("[data-undo-answer]").click();
  await has("#attention .ask", "When is Essay draft due?");
  assert.equal((await entry("Essay draft")).when, null);
});

test("later waits without counting, and a day in the past can't be picked", async () => {
  await start(semester());
  await click("#tab-attention");
  await page.locator("[data-at]", { hasText: "Essay draft" }).click();
  assert.equal(await page.locator('[data-answer="2027-02-01"]').count(), 0);
  await has("#tab-attention", "4");
  await click("[data-later]");
  await has("#attention .waiting", "Waiting for a date");
  await has("#tab-attention", "3");
  await click("[data-back]");
  await has("#tab-attention", "4");
});

test("a line needs a name before its date is kept, and may not be a deadline", async () => {
  await start(semester());
  await click("#tab-attention");
  await page.locator("[data-at]", { hasText: "Field trip" }).click();
  await has("#attention .ask", "Is this a deadline?");
  const first = page.locator("#attention .hint [data-answer]").first();
  await first.click();
  assert.ok(await page.evaluate(() => document.activeElement?.matches("[data-called]")));
  await page.keyboard.type("Trip form");
  await first.click();
  await click('.timer [data-time=""]');
  await has("#attention .waiting", /Trip form \w+, Mar \d/);
  assert.equal((await entry("Trip form")).when!.time, null);
  await page.locator("#attention .row", { hasText: "Trip form" }).locator("[data-undo-answer]").click();
  await has("#attention .ask", "Is this a deadline?");
  await click("[data-not]");
  await has(".toast", "deleted");
  await has("#tab-attention", "3");
  await click(".toast button");
  await has("#tab-attention", "4");
});

test("a room she wrote is asked about when Odyssey posts another", async () => {
  const midterm = (more: Partial<Item>): Sites => one("02-08 19:00-20:50", { source: "Odyssey", title: "Midterm", test: true, ...more });
  await start(midterm({}));
  await click('[data-piece="room"]');
  await page.keyboard.type("AB 1");
  await page.keyboard.press("Enter");
  await has("#list", "Room AB 1");
  await check(midterm({ room: "CD 2", seat: "F 4" }));
  await shut();
  await has("#list", "Room AB 1, seat F 4 Odyssey now says room CD 2");
  await click("#tab-attention");
  await click('[data-theirs="room"]');
  await has("#attention h2", "Nothing needs a date");
  assert.equal((await entry("Midterm")).room, "CD 2");
});

test("picking her section settles the classes on the calendar", async () => {
  await start(semester());
  await click("#tab-calendar");
  await lacks("#calendar", /QX 0350/);
  await click("[data-sections]");
  await has("#attention .waiting li:first-child", "STAT 230 Which lecture?");
  await has("#attention .sheet h2", "Which lecture is yours?");
  await click('[data-section="002"]');
  await page.waitForSelector("[data-section]", { state: "detached" });
  await lacks("#attention .waiting", /Which lecture/);
  await click("#tab-calendar");
  await has("#calendar .hold", "QX 0350");
  assert.equal((await b.call("saved")).sections[0].chosen, "002");
  await check();
  await shut();
  await has("#calendar .hold", "QX 0350");
});

// Checking

test("news waits while she is typing, and shows after", async () => {
  await start(one("02-05 23:59"));
  await b.call("bench_sites", one("02-09 23:59"));
  await page.evaluate(() => {
    (window as any).fake.slow = 150;
  });
  await click("#check");
  await shut();
  await click('[data-piece="title"]');
  await page.keyboard.type("My essay");
  await settled(page);
  assert.equal(await page.inputValue(".typing input"), "My essay");
  await has("#list", "Fri, Feb 5");
  await page.keyboard.press("Enter");
  await has("#list", "Tue, Feb 9 CS 136 My essay");
});

test("a class that fails is named, keeps its work, and can be tried again", async () => {
  await start(semester());
  await check({
    ...semester(),
    items: semester().items.filter((i) => i.course !== "CS 136"),
    failing: { "CS 136": [{ part: "Assignments", problem: "Down" }] },
  });
  await has(".checking", "CS 136 LEARN couldn't be read");
  await shut();
  await has("#list", "Assignment 3");
  await click("#tab-attention");
  await page.locator("[data-at=gaps]").click();
  await has("#gaps", "CS 136 LEARN couldn't be read. LEARN isn't responding. Try again later.");
  await b.call("bench_sites", semester());
  await click('[data-retry="CS 136"]');
  await settled(page);
  await page.waitForSelector("#gaps", { state: "detached" });
});

test("closing LEARN's window checks nothing and keeps everything", async () => {
  await start(semester());
  await page.evaluate(() => {
    (window as any).fake.signIn.learn = false;
  });
  await check();
  await has(".checking", "Not signed in Nothing was checked, and nothing changed.");
  await shut();
  await has(".top [role=status]", "Couldn't check");
  await has("#list", "Assignment 3");
  await page.evaluate(() => {
    (window as any).fake.signIn = { crowdmark: false };
  });
  await check();
  await has(".checking", "Nothing changed");
});

test("being offline says so, and the button works again", async () => {
  await start(semester());
  await page.evaluate(() => {
    (window as any).fake.fail = { check: { reason: "Problem", detail: "Offline" } };
  });
  await check();
  await has(".checking", "Couldn't check LEARN couldn't be reached.");
  await page.evaluate(() => {
    (window as any).fake.fail = {};
  });
  await click(".checking [data-again]");
  await has(".checking", "Nothing changed");
});

test("another student's account never mixes with her planner", async () => {
  await start(semester());
  await page.evaluate(() => {
    (window as any).fake.fail = { check: { reason: "DifferentStudent", detail: "Someone Else" } };
  });
  await click("#check");
  await has("#setup", "You're signed in as Someone Else");
  await click('[data-does="keep"]');
  await has("#list", "Assignment 3");
  assert.equal((await b.call("saved")).entries.length, 9);
});

test("while two sites disagree, neither one is named as where the date is from", async () => {
  await start({
    courses: ["PLAN 103"],
    items: [
      { source: "LearnDropbox", course: "PLAN 103", title: "Policy brief", when: on("02-12 23:59") },
      { source: "Outline", course: "PLAN 103", title: "Policy brief", when: on("02-10") },
    ],
  });
  await row("Policy brief").click();
  await has("main > .detail", "LEARN says");
  await has("main > .detail", "Outline says");
  await lacks("main > .detail", /\bFrom\b/);
});
