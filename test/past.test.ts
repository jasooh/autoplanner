// Finishing what is past, and telling sections apart. Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { on } from "./bench.ts";
import { differences, stays } from "./look.ts";
import { b, check, click, entry, has, lacks, page, reopen, shut, start, text } from "./tools.ts";

const old = (title: string, when: string, more = {}) => ({
  source: "LearnDropbox" as const,
  course: "CS 136",
  title,
  when: on(when),
  ...more,
});
const sites = () => ({
  courses: ["CS 136", "STAT 230"],
  items: [
    old("Lab 1", "01-12 17:00"),
    old("Lab 2", "01-19 17:00"),
    old("Quiz A", "01-20 17:00", { course: "STAT 230" }),
    old("Midterm", "01-27 19:00-20:50", { source: "Odyssey", test: true }),
    old("Lab 9", "03-19 17:00"),
  ],
});

test("everything past is marked done at once, and undone at once", async () => {
  await start(sites());
  await click(".past-list summary");
  assert.equal(await page.locator(".past-list [data-tick]").count(), 3, "a test has no box");
  assert.deepEqual(await stays(page), []);
  await click("[data-finish-past]");
  await has(".toast", "3 marked done");
  await has("#list", "3 done");
  await has(".past-list", "1 past");
  assert.equal(await page.locator("[data-finish-past]").count(), 0);
  assert.equal((await entry("Lab 9")).done, false, "what is still ahead stays");
  await click(".toast button");
  await has("#list", "4 past");
  await lacks("#list", /\d done/);
  await click("[data-finish-past]");
  await has("#list", "3 done");
  await check();
  await shut();
  await reopen();
  await has("#list", "3 done");
  assert.deepEqual(await differences(b, page), []);
});

test("only the class she is looking at, or only one", async () => {
  await start(sites());
  await click('.filter [data-class="STAT 230"]');
  await click(".past-list summary");
  await click("[data-finish-past]");
  await has("#list", "1 done");
  assert.deepEqual([(await entry("Quiz A")).done, (await entry("Lab 1")).done], [true, false]);
  await click('.filter [data-class=""]');
  await page.locator(".past-list li", { hasText: "Lab 1" }).locator("[data-tick]").click();
  await has("#list", "2 done");
  assert.equal((await entry("Lab 1")).done, true);
});

test("sections are listed by time, with the room that tells them apart", async () => {
  const at = (section: string, from: string, until: string, room: string | null, days = [1, 3, 5]) => ({
    section,
    kind: "LEC",
    days,
    dates: [["2027-01-04", "2027-04-05"]] as [string, string][],
    from,
    until,
    room,
  });
  const all = ["001", "009", "010"].map((s, n) => at(s, "09:30", "10:20", ["MC 1", "MC 2", null][n]));
  await start({
    ...sites(),
    meetings: {
      "CS 136": [
        at("002", "14:30", "15:20", "QX 5"),
        ...all,
        at("008", "08:30", "09:20", "QX 6"),
        at("011", "14:30", "15:50", "QX 7", [2, 4]),
      ],
    },
  });
  for (const [width, height] of [
    [1200, 750],
    [960, 600],
    [600, 600],
  ]) {
    await page.setViewportSize({ width, height });
    await click("#tab-attention");
    assert.deepEqual(await stays(page), []);
  }
  assert.equal(
    await text(".sections"),
    "Mon, Wed, Fri 8:30 to 9:20 a.m. 008 QX 6 Mon, Wed, Fri 9:30 to 10:20 a.m. 001 MC 1 009 MC 2 010 No room Mon, Wed, Fri 2:30 to 3:20 p.m. 002 QX 5 Tue, Thu 2:30 to 3:50 p.m. 011 QX 7",
  );
  if (process.env.AUTOPLANNER_SHOTS) {
    await page.setViewportSize({ width: 1200, height: 750 });
    await page.waitForTimeout(400);
    await page.screenshot({ path: `${process.env.AUTOPLANNER_SHOTS}/sections.png` });
  }
  await click('[data-section="009"]');
  await page.waitForSelector("[data-section]", { state: "detached" });
  assert.equal((await b.call("saved")).sections[0].chosen, "009");
  if (process.env.AUTOPLANNER_SHOTS) {
    await click("#tab-list");
    await click(".past-list summary");
    await page.waitForTimeout(500);
    await page.screenshot({ path: `${process.env.AUTOPLANNER_SHOTS}/past.png` });
  }
});
