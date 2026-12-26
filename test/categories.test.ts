// Her own categories, and finals that are posted later. Run with `npm test`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { on, settled } from "./bench.ts";
import { differences, stays } from "./look.ts";
import { b, check, click, entry, has, lacks, one, page, pick, reopen, row, shut, side, start, text } from "./tools.ts";

const make = async (name: string) => {
  await click(".filter [data-new-category]");
  await page.fill(".category input", name);
  await page.keyboard.press("Enter");
  await page.waitForSelector(`.filter [data-class="${name}"][aria-pressed=true]`);
};
const write = async (words: string) => {
  await click("#list > .add");
  await page.fill(".line input", words);
  await page.keyboard.press("Enter");
};
const names = async () => page.locator(".filter [data-class]").allInnerTexts();

test("a final gets its date from Odyssey once it is posted", async () => {
  const sites = one("02-05 23:59");
  const undated = { source: "Outline" as const, course: "CS 136", title: "Final", when: undefined, says: "Scheduled by the Registrar" };
  sites.items.push(undated);
  await start(sites);
  await click("#tab-attention");
  await has("#attention .waiting", /CS 136 Final/);
  await check({
    ...sites,
    items: [
      ...sites.items,
      { source: "Odyssey", course: "CS 136", title: "Final Examination", when: on("04-14 16:00-18:30"), test: true, room: "PAC 7" },
    ],
  });
  await has(".checking .leaf.end", /Final/);
  await shut();
  await has("#attention h2", "Nothing needs a date");
  await click("#tab-list");
  await has("#list", /Wed, Apr 14 CS 136 Final.*Room PAC 7/);
  assert.equal((await text("#list")).match(/Final/g)!.length, 1);
});

test("she makes a category, adds to it, and sees only that", async () => {
  await start(one("02-05 23:59"));
  assert.deepEqual(await names(), ["All classes", "CS 136", "STAT 230"]);
  await make("Work");
  assert.deepEqual(await names(), ["Everything", "CS 136", "STAT 230", "Work"]);
  await has("#list", "Nothing left for Work");
  await write("hand in timesheet fri 5pm");
  await row("Hand in timesheet").waitFor();
  const e = await entry("Hand in timesheet");
  assert.deepEqual([e.course, e.test, e.when!.day, e.when!.time], ["Work", false, "2027-02-05", "17:00"]);
  await lacks("#list", /Essay/);
  await row("Hand in timesheet").click();
  await has("main > .detail", /Work.*From You\b/);
  await lacks("main > .detail", /You added it|Extension|Room|Seat/);
  await click('.filter [data-class=""]');
  await has("#list", /Essay.*Hand in timesheet|Hand in timesheet.*Essay/);
  await check();
  await shut();
  assert.deepEqual(await entry("Hand in timesheet"), e);
  await reopen();
  assert.deepEqual(await names(), ["Everything", "CS 136", "STAT 230", "Work"]);
  assert.deepEqual(await differences(b, page), []);
});

test("a name is used once, and is needed", async () => {
  await start(one("02-05 23:59"));
  await make("Work");
  await click(".filter [data-new-category]");
  for (const name of ["", "  ", " WORK ", "stat230"]) {
    await page.fill(".category input", name);
    await click(".category .check");
    assert.equal(await page.locator(".category input:invalid").count(), 1, name);
  }
  await page.fill(".category input", "Writing");
  await click(".category .check");
  await page.waitForSelector('.filter [data-class="Writing"]');
  assert.deepEqual(
    (await b.call("saved")).categories.map((c) => c.name),
    ["Work", "Writing"],
  );
});

test("renaming keeps what is in it, and she stays there", async () => {
  await start(one("02-05 23:59"));
  await make("Work");
  await write("shift sat 9am to 1pm");
  await row("Shift").waitFor();
  await click(".filter [data-rename]");
  await page.fill(".category input", "Bookshop");
  await click(".category .check");
  await page.waitForSelector('.filter [data-class="Bookshop"][aria-pressed=true]');
  await has("#list", "Bookshop Shift");
  assert.deepEqual(await names(), ["Everything", "CS 136", "STAT 230", "Bookshop"]);
});

test("a deleted category comes back with everything in it", async () => {
  await start(one("02-05 23:59"));
  await make("Work");
  await write("shift sat 9am");
  await row("Shift").waitFor();
  const remove = async () => {
    await click(".filter [data-rename]");
    await click(".category [data-drop]");
    await has(".toast", "Work deleted");
  };
  await remove();
  await lacks("#list .rows", /Shift/);
  assert.deepEqual(await names(), ["All classes", "CS 136", "STAT 230"]);
  await click(".toast button");
  await row("Shift").waitFor();
  await remove();
  await reopen();
  await click(".gone-list summary");
  await has(".gone-list", "Category Work 1 thing Put back");
  await click("[data-put-category]");
  await row("Shift").waitFor();
  assert.deepEqual(await differences(b, page), []);
});

test("adding on the calendar can make a category on the way", async () => {
  await start(one("02-05 23:59"));
  await click("#tab-calendar");
  await settled(page);
  await click("#calendar .month .add");
  await page.fill(".new [name=title]", "Chapter 3");
  await click(".new [data-new-category]");
  await page.fill(".category input", "Writing");
  await click(".category .check");
  await page.waitForSelector('.new [name=course][value="Writing"]:checked');
  assert.equal(await page.inputValue(".new [name=title]"), "Chapter 3");
  assert.equal(await page.locator(".new .kinds").count(), 0);
  // It looks like a button, under its name.
  assert.ok(
    await page
      .locator(".new [data-pick]")
      .evaluate(
        (n) =>
          n.previousSibling &&
          getComputedStyle(n).borderTopStyle === "solid" &&
          n.getBoundingClientRect().top - n.parentElement!.getBoundingClientRect().top > 10,
      ),
  );
  await click(".new [data-pick]");
  await pick("February 10");
  await click(".new .check");
  await has("main > .detail", /Chapter 3 Writing/);
  assert.equal((await entry("Chapter 3")).course, "Writing");
});

test("the line on the list asks for a class or category, and can make one", async () => {
  await start(one("02-05 23:59"));
  await make("Writing");
  await click('.filter [data-class=""]');
  await click("#list > .add");
  await page.fill(".line input", "writing group thu 7pm");
  await has(".line .parts", "Writing");
  await page.fill(".line input", "buy a present thu");
  await page.keyboard.press("Enter");
  await has(".line .parts", "Class or category");
  await click(".timer [data-new-category]");
  await page.fill(".category input", "Family");
  await click(".category .check");
  await has(".line .parts", "Family");
  await page.keyboard.press("Enter");
  await row("Buy a present").waitFor();
  assert.equal((await entry("Buy a present")).course, "Family");
  assert.equal((await b.call("saved")).entries.length, 2);
});

test("many categories scroll in a place of their own, at every size", async () => {
  await start(one("02-05 23:59"), { width: 1200, height: 750 });
  for (let n = 1; n <= 18; n++)
    await b.call("category", { action: { add: n % 3 ? `Thing ${n}` : `WWWWWW a long name no ${n}` }, practice: false });
  for (const [k, course] of ["Thing 1", "WWWWWW a long name no 18"].entries()) {
    await b.call("add", {
      new: { course, title: "Errand", when: { day: `2027-02-0${5 + k}`, time: k ? null : "15:00", until: null }, test: false },
      practice: false,
    });
  }
  await reopen({ width: 1200, height: 750 });
  for (const [width, height] of [
    [1200, 750],
    [960, 600],
    [1920, 1080],
    [760, 600],
    [600, 600],
  ]) {
    await page.setViewportSize({ width, height });
    await page.evaluate(() => document.querySelector("#scroll")!.scrollTo({ top: 0 }));
    for (const tab of ["list", "calendar"]) {
      await click(`#tab-${tab}`);
      await settled(page);
      assert.deepEqual(await stays(page), [], `${width} by ${height}, ${tab}`);
      const last = page.locator('.filter [data-class="WWWWWW a long name no 18"]');
      await last.scrollIntoViewIfNeeded();
      const at = () => page.evaluate(() => document.querySelector(".shelf")!.scrollTop || document.querySelector(".filter")!.scrollTop);
      const before = await at();
      await last.click();
      await settled(page);
      assert.ok(Math.abs((await at()) - before) < 40, "the bookmarks jump");
      assert.deepEqual(await stays(page), [], `${width} by ${height}, ${tab}, chosen`);
      await click(".filter [data-rename]");
      await page.keyboard.press("Escape");
      if (width >= 960)
        for (const x of ['[data-class=""]', "[data-new-category]", ".replay"]) {
          const r = (await page.locator(`.filter ${x}`).boundingBox())!;
          assert.ok(r.y > 0 && r.y + r.height <= height, `${x} is out of a window of ${width} by ${height}`);
        }
      await click('.filter [data-class=""]');
    }
  }
  assert.deepEqual(await differences(b, page), []);
  if (process.env.AUTOPLANNER_SHOTS) {
    await page.setViewportSize({ width: 1200, height: 750 });
    await click("#tab-list");
    await settled(page);
    await page.screenshot({ path: `${process.env.AUTOPLANNER_SHOTS}/many.png` });
  }
});
