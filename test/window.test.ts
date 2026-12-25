// Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Saved } from "../src/plan.ts";
import { on, semester, settled } from "./bench.ts";
import { b, click, extend, first, has, lacks, one, page, reopen, row, shut, side, start, text } from "./tools.ts";

// First run, tutorial, window

test("the first run goes from nothing to her deadlines and the tutorial", async () => {
  await first(semester());
  await has("#setup", "All your deadlines in one place");
  await click('[data-does="start"]');
  await has("#setup", "Are these your Winter 2027 classes?");
  await has("#setup .classes", "CS 136");
  await click('[data-does="yes"]');
  await has(".checking", /deadlines found/);
  await settled(page);
  await has("#list", "Assignment 3");
  await click(".checking [data-tour]");
  await has(".tour", "Hey Isabella!");
});

test("closing the window on the first run says that nothing changed", async () => {
  await first(semester());
  await page.evaluate(() => { (window as any).fake.signIn.learn = false; });
  await click('[data-does="start"]');
  await has("#setup", "Sign-in wasn't finished. Nothing was changed.");
  assert.ok(await page.isEnabled('[data-does="start"]'));
});

test("the sign-in page says what to do, and a site can be skipped", async () => {
  await first(semester());
  await page.evaluate(() => { const f = (window as any).fake; f.signIn.outline = () => new Promise((r) => { f.cancel = () => r(false); }); });
  await click('[data-does="start"]');
  await has("#setup", "If the other window asks, sign in the same way.");
  await click('[data-does="skip"]');
  await has("#setup", "Are these your Winter 2027 classes?");
});

test("the tutorial does every step and leaves her planner as it was", { timeout: 90_000 }, async () => {
  await start(semester());
  const before = await b.call<Saved>("saved"), seen: string[] = [];
  await click("[data-tour]");
  await page.waitForSelector(".tour h2");
  for (let k = 0; k < 40 && (await page.isVisible(".tour")); k++) {
    const title = await page.locator(".tour .leaf:not(.leaving) h2").innerText();
    if (seen.at(-1) !== title) seen.push(title);
    const next = page.locator(".tour [data-next], .tour [data-help]").first();
    await next.click();
    await page.waitForFunction((t) => { const c = document.querySelector<HTMLElement>(".tour")!; return c.hidden || c.querySelector(".leaf:not(.leaving) h2")!.textContent !== t; }, title, { timeout: 8000 })
      .catch(() => assert.fail(`The tutorial stops at "${title}"`));
  }
  assert.deepEqual([seen[0], seen.at(-1)], ["Hey Isabella!", "That's it, you're all set!"]);
  assert.ok(seen.length >= 17, seen.join(", "));
  assert.deepEqual(await b.call("saved"), before);
  await lacks("#list", /quiz 4/i);
});

test("skipping the tutorial half way puts everything back", async () => {
  await start(semester(), undefined, false);
  await has(".tour", "Hey Isabella!");
  await click(".tour [data-next]");
  await click(".tour [data-end]");
  await page.waitForSelector(".tour", { state: "hidden" });
  assert.equal((await b.call("saved")).toured, true);
  await row("Lab report 1").click();
  await has("main > .detail", "Lab report 1");
});

test("the window's own buttons are there on Windows only", async () => {
  await start(semester(), { agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" });
  await click('[aria-label="Minimize"]');
  await click('[aria-label="Maximize"]');
  await click('[data-site="Odyssey"]');
  const calls = (await page.evaluate(() => (window as any).fake.calls)) as [string, any][];
  for (const name of ["plugin:window|minimize", "plugin:window|toggle_maximize"]) assert.ok(calls.some((c) => c[0] === name), name);
  assert.deepEqual(calls.find((c) => c[0] === "open_site")![1], { site: "Odyssey" });
  await page.context().close();
  await reopen({ agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)" });
  assert.equal(await page.isVisible(".window"), false);
});

// Showing it

test("names from a site are shown as text, never run", async () => {
  const nasty = `<img src=x onerror=alert(1)> "A" & 'B'`;
  await start({ courses: ["CS 136"], items: [
    { source: "LearnDropbox", course: "CS 136", title: nasty, when: on("02-05 23:59") },
    { source: "Outline", course: "CS 136", title: `${nasty} 2`, says: `<b>"Soon"</b>` }] });
  await has("#list strong", nasty);
  await click('[data-piece="title"]');
  assert.equal(await page.inputValue(".typing input"), nasty);
  await page.keyboard.press("Escape");
  await side().locator("[data-extend]").click();
  await has(".extend h2", nasty);
  await shut();
  await click("#tab-attention");
  await has("#attention", `<b>"Soon"</b>`);
  assert.equal(await page.locator("#planner img").count(), 0);
});

test("days and times are Waterloo's, whatever the computer's zone", async () => {
  for (const zone of ["Asia/Tokyo", "America/Vancouver"]) {
    await start(one("02-05 23:59"), { zone, now: "2027-02-05T23:30:00-05:00" });
    await has(".now", "Essay is due today CS 136, by 11:59 p.m.");
    await has("#list", "29 min");
    await page.context().close();
  }
  await reopen({ now: "2027-02-06T00:01:00-05:00" });
  await has("#list", "1 past");
});

test("a day without a time is due all day", async () => {
  await start(one("02-05"), { now: "2027-02-05T22:00:00-05:00" });
  await has(".now", "Essay is due today CS 136, no time given");
  await has("#list", "Essay No time given Today");
});

test("everything fits a narrow and a wide window", async () => {
  for (const width of [420, 700, 920, 1600]) {
    await start(semester(), { width, height: 700 });
    for (const tab of ["list", "calendar", "attention"]) {
      await click(`#tab-${tab}`);
      const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      assert.ok(over <= 0, `${tab} at ${width} is ${over}px too wide`);
    }
    await click("#tab-calendar");
    await click('[data-view="month"]');
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), `month at ${width}`);
    await page.context().close();
  }
});

test("one class at a time, and the calendar stays inside the semester", async () => {
  await start(semester());
  await click('[data-class="STAT 230"]');
  await lacks("#list", /CS 136/);
  await click("#tab-calendar");
  await click('[data-view="month"]');
  await has("#calendar h2", "February 2027");
  await click('[data-step="-1"]');
  await has("#calendar h2", "January 2027");
  assert.ok(await page.isDisabled('[data-step="-1"]'));
  await click('[data-step="1"]'); await click('[data-step="1"]'); await click('[data-step="1"]');
  await has("#calendar h2", "April 2027");
  assert.ok(await page.isDisabled('[data-step="1"]'));
});

test("what is selected shows, and is read out", async () => {
  await start(semester());
  await row("Lab report 1").click();
  assert.equal(await row("Lab report 1").getAttribute("aria-pressed"), "true");
  assert.equal(await row("Midterm").getAttribute("aria-pressed"), "false");
  assert.notEqual(...(await Promise.all(["Lab report 1", "Midterm"].map((t) => row(t).evaluate((n) => getComputedStyle(n).backgroundColor)))) as [string, string]);
  assert.equal(await page.getAttribute('[data-class=""]', "aria-pressed"), "true");
  await click("#tab-calendar");
  assert.deepEqual([await page.getAttribute('[data-view="week"]', "aria-pressed"), await page.getAttribute('[data-view="month"]', "aria-pressed")], ["true", "false"]);
});

test("with animations on, and clicked faster than they run, everything ends up right", async () => {
  await start(semester(), { motion: true });
  for (const tab of ["calendar", "attention", "list", "calendar", "list"]) await click(`#tab-${tab}`);
  await row("Lab report 1").click();
  await side().locator("[data-extend]").click();
  await click('.extend [data-to="2027-02-11"]');
  await page.dblclick('.extend [data-end="yes"]');
  await has("#list", "Thu, Feb 11 EARTH 121 Lab report 1 Extended, was Feb 9");
  await click("#list > .add");
  await page.keyboard.type("cs 136 quiz tomorrow 5pm");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await has("#list .rows", "Thu, Feb 4 CS 136 Quiz");
  await page.waitForFunction(() => !document.querySelector(".leaving, .gone"));
  assert.equal((await b.call("saved")).entries.filter((e) => e.added).length, 1, "added once");
  assert.equal(await page.locator("#list .rows [data-id]").count(), 8);
});

test("left open overnight, it moves on to the new day by itself", { timeout: 40_000 }, async () => {
  await start(semester());
  await has(".now", "Assignment 3 is due today");
  await page.clock.setFixedTime(new Date("2027-02-04T08:00:00-05:00"));
  await page.waitForFunction(() => document.querySelector(".now")!.textContent!.includes("Assignment 2 is due today"), undefined, { timeout: 20_000 });
  await has("#list", "2 past");
});
