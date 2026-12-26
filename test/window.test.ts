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
  await has("#setup", "January to April 2027");
  await click('[data-does="yes"]');
  // Her section is asked for here, not later among the deadlines.
  await has("#setup h1", "Which STAT 230 lecture is yours?");
  await click('[data-section="002"]');
  await has("#setup h1", "Here's your Winter 2027");
  await has("#setup", "Classes run from Tue, Jan 5 to Tue, Apr 6");
  const card = (c: string) => `#setup .card:nth-child(${semester().courses.indexOf(c) + 1})`;
  await has(card("STAT 230"), "Lecture 002 Mon, Wed, Fri 2:30 to 3:20 p.m., QX 0350");
  await has(card("STAT 230"), "Midterm Mon, Feb 8, 7:00 to 8:50 p.m., Room QX 204, seat not posted yet");
  await has(card("CS 136"), "2 deadlines, next is Assignment 3 on Wed, Feb 3");
  await page.click(`${card("CS 136")} summary`);
  await has(card("CS 136"), "Wed, Feb 10, 11:59 p.m. Lab 5 Two dates found");
  await has("#setup", "3 things need a date or an answer from you");
  await click('[data-does="open"]');
  await has("#list", "Assignment 3");
  await has(".tour", "Hey Isabella!");
  await has("#tab-attention", "3");
});

test("a section can be left for later, and changed before the planner opens", async () => {
  await first(semester());
  await click('[data-does="start"]');
  await click('[data-does="yes"]');
  await click('[data-does="later"]');
  await has("#setup .card", "Not picked yet");
  await page.locator("#setup [data-pick-section]").click();
  await click('[data-section="001"]');
  await has("#setup .card", "Lecture 001 Mon, Wed, Fri 11:30 a.m. to 12:20 p.m.");
  await click('[data-does="change"]');
  await has("#setup h1", "Semester and classes");
});

test("a first check that fails says so, with the planner behind it", async () => {
  await first(semester());
  await click('[data-does="start"]');
  await page.evaluate(() => {
    (window as any).fake.fail = { check: { reason: "Problem", detail: "Offline" } };
  });
  await click('[data-does="yes"]');
  await has(".checking", "Couldn't check");
  assert.ok(await page.isVisible("#planner"));
  await page.evaluate(() => {
    (window as any).fake.fail = {};
  });
  await click(".checking [data-again]");
  await has("#setup h1", "Which STAT 230 lecture is yours?");
});

test("while her first deadlines are read, each class fills the page", async () => {
  await first(
    {
      ...semester(),
      names: { "CS 136": "Elementary Algorithm Design" },
      failing: { "EARTH 121": [{ part: "Assignments", problem: "Down" }] },
    },
    { motion: true },
  );
  await click('[data-does="start"]');
  await page.evaluate(() => {
    (window as any).fake.slow = 900;
  });
  await click('[data-does="yes"]');
  const leaf = ".getting .leaf:not(.leaving)";
  await has(`${leaf} h2`, "CS 136");
  await has(leaf, "Elementary Algorithm Design");
  await has("#setup h1", "Getting your Winter 2027 deadlines");
  await has(".getting .read", /CS 136.*EARTH 121.*ENGL 119.*STAT 230.*Exams and seats/);
  assert.equal(await page.locator(".checking:popover-open").count(), 0, "no pop-up on top of it");
  const at = () =>
      page.locator(".getting h1, .getting .read > *").evaluateAll((all) =>
        all.map((n) => {
          const r = n.getBoundingClientRect();
          return [r.left, r.top, r.width];
        }),
      ),
    was = await at();
  await has(`${leaf} h2`, "EARTH 121");
  await has(leaf, "Couldn't be read");
  assert.deepEqual(await at(), was, "what stays on the page doesn't move");
  await page.waitForSelector('.getting [data-read="CS 136"].done');
  await has(`${leaf} h2`, "Exams and seats");
  await has("#setup h1", "Which STAT 230 lecture is yours?");
});

test("a first check that has to sign in again asks on the page itself", async () => {
  await first(semester());
  await click('[data-does="start"]');
  await page.evaluate(() => {
    (window as any).fake.fail = { check: { reason: "Problem", detail: "SignedOut" } };
  });
  await click('[data-does="yes"]');
  await has(".checking", "Sign in again to look for changes.");
  await page.evaluate(() => {
    const f = (window as any).fake;
    f.fail = {};
    f.signIn.learn = () =>
      new Promise((r) => {
        f.done = r;
      });
  });
  await click(".checking [data-again]");
  await has(".getting .leaf", "In the other window, sign in with your Waterloo account.");
  assert.equal(await page.locator(".checking:popover-open").count(), 0);
  await click(".getting [data-window]");
  assert.ok(await page.evaluate(() => (window as any).fake.calls.some(([n]: [string]) => n === "show_sign_in")));
  await page.evaluate(() => (window as any).fake.done(false));
  await has(".checking", "Not signed in Nothing was checked, and nothing changed.");
  assert.ok(await page.isVisible("#planner"));
});

test("a class that couldn't be read is named before the planner opens", async () => {
  await first({ ...semester(), failing: { "CS 136": [{ part: "Assignments", problem: "Down" }] } });
  await click('[data-does="start"]');
  await click('[data-does="yes"]');
  await click('[data-section="001"]');
  await has("#setup .card:first-child", "LEARN couldn't be read");
});

test("the name of the semester goes back to the list", async () => {
  await start(semester());
  await click('[data-class="CS 136"]');
  await click("#tab-calendar");
  await click(".term");
  assert.ok(await page.isVisible("#list"));
  await has("#list", "Lab report 1");
  await click("#tab-attention");
  await click(".term");
  assert.ok(await page.isVisible("#list"));
});

test("the calendar can be used with the keyboard", async () => {
  await start(semester());
  await click("#tab-calendar");
  await click('[data-view="month"]');
  const at = () => page.evaluate(() => (document.activeElement as HTMLElement).closest<HTMLElement>("[data-day]")?.dataset.day);
  const press = async (...keys: string[]) => {
    for (const k of keys) await page.keyboard.press(k);
    return at();
  };
  assert.equal(await press("ArrowRight"), "2027-02-03", "starts at today");
  assert.equal(await press("ArrowRight"), "2027-02-04");
  assert.equal(await press("ArrowDown"), "2027-02-11");
  assert.equal(await press("Home"), "2027-02-08");
  assert.equal(await press("End"), "2027-02-14");
  assert.equal(await press("PageDown"), "2027-03-14");
  await has("#calendar h2", "March 2027");
  assert.equal(await press("t"), "2027-02-03");
  await has("#calendar h2", "February 2027");
  assert.equal(await press("ArrowUp", "ArrowUp", "ArrowUp", "ArrowUp", "ArrowUp", "ArrowUp"), "2027-01-01", "stops at the semester");
  assert.equal(await press("t", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight", "Enter"), "2027-02-09");
  await has("main > .detail", "Lab report 1");
  assert.equal(await press("Escape"), "2027-02-09");
  assert.ok(await page.evaluate(() => document.activeElement!.matches("td")));
  // A free day opens the form to add something on it.
  await press("ArrowLeft", "ArrowLeft", "ArrowLeft", "ArrowLeft", "Enter");
  await has(".new", "Fri, Feb 5");
  await page.keyboard.press("t");
  assert.equal(await page.inputValue(".new [name=title]"), "t", "typing is typing");
});

test("the week answers to the same keys, and Today comes back", async () => {
  await start(semester());
  await click("#tab-calendar");
  const at = () => page.evaluate(() => (document.activeElement as HTMLElement).closest<HTMLElement>("[data-day]")?.dataset.day);
  assert.ok(await page.isDisabled("[data-today]"));
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  assert.equal(await at(), "2027-02-10");
  await has("#calendar h2", "Feb 8 to 12");
  await page.keyboard.press("PageUp");
  await page.keyboard.press("PageUp");
  assert.equal(await at(), "2027-01-27");
  await click("[data-today]");
  await has("#calendar h2", "Feb 1 to 5");
});

test("the window can't be made smaller than its pages need", async () => {
  const { readFile } = await import("node:fs/promises");
  // The Windows and Mac files have a list of windows that replaces the shared one.
  const [w, ...others] = await Promise.all(
    ["", ".windows", ".macos"].map(
      async (os) => JSON.parse(await readFile(new URL(`../src-tauri/tauri${os}.conf.json`, import.meta.url), "utf8")).app.windows[0],
    ),
  );
  assert.ok(w.minWidth >= 960 && w.minHeight >= 600 && w.minWidth / w.minHeight >= 1.5);
  for (const other of others) for (const key of Object.keys(w)) assert.deepEqual(other[key], w[key], key);
  await start(semester(), { width: w.minWidth, height: w.minHeight });
  await click("#tab-calendar");
  assert.ok(
    await page.evaluate(() => [document.documentElement, document.querySelector("#scroll")!].every((n) => n.scrollWidth <= n.clientWidth)),
  );
});

test("closing the window on the first run says that nothing changed", async () => {
  await first(semester());
  await page.evaluate(() => {
    (window as any).fake.signIn.learn = false;
  });
  await click('[data-does="start"]');
  await has("#setup", "Sign-in wasn't finished. Nothing was changed.");
  assert.ok(await page.isEnabled('[data-does="start"]'));
});

test("the sign-in page says what to do, and a site can be skipped", async () => {
  await first(semester());
  await page.evaluate(() => {
    const f = (window as any).fake;
    f.signIn.outline = () =>
      new Promise((r) => {
        f.cancel = () => r(false);
      });
  });
  await click('[data-does="start"]');
  await has("#setup", "If the other window asks, sign in the same way.");
  await click('[data-does="skip"]');
  await has("#setup", "Are these your Winter 2027 classes?");
});

test("the tutorial does every step and leaves her planner as it was", { timeout: 90_000 }, async () => {
  await start(semester());
  const before = await b.call<Saved>("saved"),
    seen: string[] = [];
  await click("[data-tour]");
  await page.waitForSelector(".tour h2");
  for (let k = 0; k < 40 && (await page.isVisible(".tour")); k++) {
    const title = await page.locator(".tour .leaf:not(.leaving) h2").innerText();
    if (seen.at(-1) !== title) seen.push(title);
    const next = page.locator(".tour [data-next], .tour [data-help]").first();
    await next.click();
    await page
      .waitForFunction(
        (t) => {
          const c = document.querySelector<HTMLElement>(".tour")!;
          return c.hidden || c.querySelector(".leaf:not(.leaving) h2")!.textContent !== t;
        },
        title,
        { timeout: 8000 },
      )
      .catch(() => assert.fail(`The tutorial stops at "${title}"`));
  }
  assert.deepEqual([seen[0], seen.at(-1)], ["Hey Isabella!", "That's it, you're all set!"]);
  assert.ok(seen.length >= 18, seen.join(", "));
  assert.ok(
    seen.indexOf("Finished it?") > seen.indexOf("When's it due now?") &&
      seen.indexOf("Finished it?") < seen.indexOf("Rather see your week?"),
    seen.join(", "),
  );
  assert.deepEqual(await b.call("saved"), before);
  await lacks("#list", /quiz 4/i);
});

test("in the tutorial she ticks off the practice quiz herself, and nothing stays ticked", { timeout: 60_000 }, async () => {
  await start(semester());
  const before = await b.call<Saved>("saved"),
    title = ".tour .leaf:not(.leaving) h2";
  await click("[data-tour]");
  await page.waitForSelector(title);
  while ((await page.locator(title).innerText()) !== "Finished it?") {
    const was = await page.locator(title).innerText();
    await page.locator(".tour [data-next], .tour [data-help]").first().click();
    await page.waitForFunction(([q, t]) => document.querySelector(q)!.textContent !== t, [title, was]);
  }
  await page.getByRole("checkbox", { name: /quiz 4, done/i }).click();
  await has("#list .done-list summary", "1 done");
  await has(title, "Rather see your week?");
  await click(".tour [data-end]");
  await page.waitForSelector(".tour", { state: "hidden" });
  assert.deepEqual(await b.call("saved"), before);
  assert.equal(await page.locator(".done-list").count(), 0);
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
  for (const name of ["plugin:window|minimize", "plugin:window|toggle_maximize"])
    assert.ok(
      calls.some((c) => c[0] === name),
      name,
    );
  assert.deepEqual(calls.find((c) => c[0] === "open_site")![1], { site: "Odyssey" });
  await page.context().close();
  await reopen({ agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)" });
  assert.equal(await page.isVisible(".window"), false);
});

// Showing it

test("names from a site are shown as text, never run", async () => {
  const nasty = `<img src=x onerror=alert(1)> "A" & 'B'`;
  await start({
    courses: ["CS 136"],
    items: [
      { source: "LearnDropbox", course: "CS 136", title: nasty, when: on("02-05 23:59") },
      { source: "Outline", course: "CS 136", title: `${nasty} 2`, says: `<b>"Soon"</b>` },
    ],
  });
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
      const over = await page.evaluate(() =>
        Math.max(...[document.documentElement, document.querySelector("#scroll")!].map((n) => n.scrollWidth - n.clientWidth)),
      );
      assert.ok(over <= 0, `${tab} at ${width} is ${over}px too wide`);
    }
    await click("#tab-calendar");
    await click('[data-view="month"]');
    assert.ok(
      await page.evaluate(() =>
        [document.documentElement, document.querySelector("#scroll")!].every((n) => n.scrollWidth <= n.clientWidth),
      ),
      `month at ${width}`,
    );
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
  await click('[data-step="1"]');
  await click('[data-step="1"]');
  await click('[data-step="1"]');
  await has("#calendar h2", "April 2027");
  assert.ok(await page.isDisabled('[data-step="1"]'));
});

test("what is selected shows, and is read out", async () => {
  await start(semester());
  await row("Lab report 1").click();
  assert.equal(await row("Lab report 1").getAttribute("aria-pressed"), "true");
  assert.equal(await row("Midterm").getAttribute("aria-pressed"), "false");
  assert.notEqual(
    ...((await Promise.all(["Lab report 1", "Midterm"].map((t) => row(t).evaluate((n) => getComputedStyle(n).backgroundColor)))) as [
      string,
      string,
    ]),
  );
  assert.equal(await page.getAttribute('[data-class=""]', "aria-pressed"), "true");
  await click("#tab-calendar");
  assert.deepEqual(
    [await page.getAttribute('[data-view="week"]', "aria-pressed"), await page.getAttribute('[data-view="month"]', "aria-pressed")],
    ["true", "false"],
  );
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
  await page.waitForFunction(() => document.querySelector(".now")!.textContent!.includes("Assignment 2 is due today"), undefined, {
    timeout: 20_000,
  });
  await has("#list", "2 past");
});

test("the tutorial never starts in the middle of something", async () => {
  await b.seed(semester(), false);
  await reopen();
  await page.waitForSelector(".tour:not([hidden])");
  // Back in her planner before it has started: it waits for another time.
  await reopen();
  await click("#tab-calendar");
  await page.waitForTimeout(900);
  assert.equal(await page.isVisible(".tour"), false);
  await has("#calendar .month", "Feb 1 to 5");
  await click("#tab-list");
  await click("[data-tour]");
  await has(".tour", "Hey Isabella!");
});
