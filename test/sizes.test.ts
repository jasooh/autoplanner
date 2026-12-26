// Every page and pop-up at every size of the window, from the smallest one a
// laptop with large text can leave to a big monitor.
import assert from "node:assert/strict";
import { test } from "node:test";
import { on, settled } from "./bench.ts";
import { stays } from "./look.ts";
import { planning, SECTIONS } from "./planning.ts";
import { b, click, first, has, page, reopen, row, shut, side, start } from "./tools.ts";

const SIZES = [
  [2560, 1440],
  [1920, 1080],
  [1366, 768],
  [1200, 750],
  [1101, 700],
  [960, 600],
  [920, 600],
  [910, 512],
  [760, 480],
  [640, 600],
] as const;
const now = "2027-02-10T10:00:00-05:00";
const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140 Safari/537.36 Edg/140";
/** Goes from big to small and back with the same thing open. */
async function everySize(what: string, checking = false) {
  for (const [width, height] of [...SIZES, ...[...SIZES].reverse()]) {
    await page.setViewportSize({ width, height });
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    if (!checking) await settled(page);
    assert.deepEqual(await stays(page), [], `${what} at ${width} by ${height}`);
  }
  await page.setViewportSize({ width: 1200, height: 750 });
}
async function planner(sites = planning(), picked = true) {
  await start(sites, { now, width: 1200, height: 750, agent: WINDOWS });
  if (picked)
    for (const [key, section] of Object.entries(SECTIONS))
      await b.call("choose_section", { course: key.split("/")[0], kind: key.split("/")[1], section });
  return reopen({ now, width: 1200, height: 750, agent: WINDOWS });
}

test("the list, an entry, a line of shorthand and its pop-ups fit every window", async () => {
  await planner();
  await everySize("the list");
  await row("Policy brief").click();
  await everySize("an entry");
  await click("#list .add");
  await page.fill(".line input", `plan 110 ${"a very long name ".repeat(12)} fri 5pm`);
  await everySize("a line of shorthand");
  await click('.line [data-part="course"]');
  await everySize("its classes");
});

test("the calendar and its form fit every window", async () => {
  await planner();
  await click("#tab-calendar");
  await click('[data-view="week"]');
  await everySize("the week");
  await click('[data-view="month"]');
  await everySize("the month");
  await click("#calendar .month .add");
  await everySize("the form");
  await click(".new [data-pick]");
  await everySize("its small calendar");
});

for (const [what, open] of [
  [
    "a small calendar",
    async () => {
      await side().locator('[data-piece="day"]').click();
    },
  ],
  [
    "a time",
    async () => {
      await side().locator('[data-piece="time"]').click();
    },
  ],
  [
    "an extension",
    async () => {
      await side().locator("[data-extend]").click();
      await click('.extend [data-to="2027-03-06"]');
    },
  ],
  [
    "a check",
    async () => {
      await click("#check");
      await page.waitForSelector(".checking .leaf.end:not(.leaving)");
    },
  ],
] as const) {
  test(`${what} stays in the window when its size changes`, async () => {
    await planner();
    await row("Equity audit").click();
    await open();
    await page.waitForSelector(".picker:popover-open");
    await everySize(what);
  });
}

test("everything that needs her fits every window", async () => {
  await planner(planning(), false);
  await click("#tab-attention");
  for (let n = 0, all = await page.locator("[data-at]").count(); n < all; n++) {
    await page.locator("[data-at]").nth(n).click();
    const what = await page.locator("[data-at]").nth(n).innerText();
    await everySize(what.replace(/\s+/g, " "));
  }
});

test("a pop-up for a day at the edge of the window opens inside it", async () => {
  await start(
    { courses: ["CS 136"], items: [{ source: "Outline", course: "CS 136", title: "Quiz", test: true, says: "Some time in March" }] },
    { now, width: 960, height: 600 },
  );
  await click("#tab-attention");
  await click('[data-sheet="1"]');
  await page.locator('[data-answer="2027-03-31"]').focus();
  await page.evaluate(() => document.querySelector("#scroll")!.scrollTo(0, 0));
  await page.locator('[data-answer="2027-03-31"]').dispatchEvent("click");
  await page.waitForSelector(".timer:popover-open");
  assert.deepEqual(await stays(page), []);
});

test("a word without spaces never runs out of its place", async () => {
  const long = "Neighbourhood_".repeat(12);
  await start(
    {
      courses: ["CS 136"],
      items: [
        { source: "LearnDropbox", course: "CS 136", title: long, when: on("02-10 23:59") },
        { source: "Odyssey", course: "CS 136", title: `Test ${long}`, when: on("02-11 14:30-15:20"), test: true, room: long, seat: long },
        { source: "Outline", course: "CS 136", title: `Undated ${long}`, says: long },
      ],
    },
    { now, width: 1200, height: 750 },
  );
  await everySize("the list");
  await page.locator("#list [data-id]").first().click();
  await everySize("an entry");
  await click("#tab-calendar");
  await everySize("the calendar");
  await page.locator('[data-add="2027-02-12"]').first().dispatchEvent("click");
  await page.fill("[name=title]", long);
  await everySize("the form");
  await click("#tab-attention");
  await everySize("Needs attention");
  await shut();
});

test("the class tabs stay next to the page on a big screen", async () => {
  await planner();
  for (const [width, height] of [
    [1200, 750],
    [1366, 768],
    [1920, 1080],
    [2560, 1440],
  ]) {
    await page.setViewportSize({ width, height });
    const gap = await page.evaluate(
      () =>
        document.querySelector("#list h2")!.getBoundingClientRect().left -
        document.querySelector('.filter [data-class="ENVS 178"]')!.getBoundingClientRect().right,
    );
    assert.ok(gap > 8 && gap < 40, `${gap}px apart at ${width}`);
  }
});

test("no short word is split in the month, on any day of the smallest window", async () => {
  await planner();
  await page.setViewportSize({ width: 960, height: 600 });
  await click("#tab-calendar");
  await click('[data-view="month"]');
  const split = await page.locator("#calendar .ev span, #calendar .ev b").evaluateAll((all) =>
    all.flatMap((n) => {
      const text = [...n.childNodes].filter((c) => c.nodeType === 3).at(-1) as Text;
      return [...text.data.matchAll(/[\w:]{1,10}(?![\w:])/g)]
        .filter((m) => !/[\w:]/.test(text.data[m.index - 1] ?? ""))
        .filter((m) => {
          const r = document.createRange();
          r.setStart(text, m.index);
          r.setEnd(text, m.index + m[0].length);
          return r.getClientRects().length > 1;
        })
        .map((m) => m[0]);
    }),
  );
  assert.deepEqual(split, []);
});

test("on Windows, the buttons of the calendar keep their size whatever the week is called", async () => {
  await planner();
  await reopen({ now: "2027-03-30T10:00:00-04:00", width: 960, height: 600, agent: WINDOWS });
  await click("#tab-calendar");
  await click('[data-view="week"]');
  assert.match(await page.locator("#calendar .month h2").innerText(), /Mar 29 to Apr 2/);
  const at = () =>
    page.locator("#calendar .month > *").evaluateAll((all) =>
      all.slice(1).map((n) => {
        const r = n.getBoundingClientRect();
        return [Math.round(r.top), Math.round(r.width), Math.round(r.height)];
      }),
    );
  const wide = await at(),
    grid = async () => (await page.locator("#calendar .week").boundingBox())!.y,
    y = await grid();
  await everySize("a week over two months");
  await page.setViewportSize({ width: 960, height: 600 });
  await click('#calendar [data-step="-1"]');
  await page.waitForFunction(() => !document.querySelector(".leaving"));
  assert.deepEqual(await at(), wide);
  assert.equal(await grid(), y, "the week stays in its place");
});

test("on Windows, the top line stays put and whole, and nothing moves sideways, whether a page is long or short", async () => {
  await planner();
  await reopen({ now: "2027-03-30T10:00:00-04:00", width: 960, height: 600, agent: WINDOWS });
  const at = () =>
    page.evaluate(() =>
      [".window button:last-child", "#check", ".top [role=status]", "#tab-list", ".next", "main > .detail"].map((n) => {
        const r = document.querySelector(n)!.getBoundingClientRect();
        return [r.left, r.right];
      }),
    );
  const list = await at();
  assert.equal(list[0][1], 960, "the close button is in the corner");
  const long = () =>
    page.evaluate(() => {
      const n = document.querySelector("#scroll")!;
      return n.scrollHeight > n.clientHeight;
    });
  assert.equal(await long(), false);
  assert.ok(
    await page.locator(".top [role=status]").evaluate((n) => n.scrollWidth <= n.clientWidth),
    "all of when it was checked can be read",
  );
  await click("#tab-calendar");
  assert.equal(await long(), true);
  assert.deepEqual(await at(), list);
  await page.keyboard.press("PageDown");
  await page.waitForFunction(() => document.querySelector("#scroll")!.scrollTop > 100);
  assert.equal((await at())[0][1], 960);
  assert.equal(await page.locator(".top").evaluate((n) => n.getBoundingClientRect().top), 0);
});

test("the page that gets her deadlines fits every window, with eight classes and a long name", async () => {
  const sites = planning(),
    extra = ["ECON 101", "PSYCH 101", "Faculty of Environment First Year Orientation"];
  await first({ ...sites, courses: [...sites.courses, ...extra] }, { now, width: 960, height: 600, agent: WINDOWS });
  await click('[data-does="start"]');
  await has("#setup", "Are these your Winter 2027 classes?");
  await page.evaluate(() => {
    (window as any).fake.before = new Promise(() => {});
  });
  await click('[data-does="yes"]');
  await has(".getting .leaf:not(.leaving) h2", "Exams and seats");
  assert.ok(
    await page.evaluate(() => {
      const r = document.querySelector(".getting")!.getBoundingClientRect();
      return r.left === 0 && r.right === innerWidth && r.bottom >= innerHeight;
    }),
    "the colour fills the window",
  );
  await everySize("getting her deadlines", true);
});
