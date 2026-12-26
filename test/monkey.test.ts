// Someone who clicks, types and resizes at random. Whatever she does, every page
// must agree with the database, and nothing may be cut off, covered or broken.
// Runs are repeatable: AUTOPLANNER_SEED=7 AUTOPLANNER_RUNS=1 repeats one.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Saved } from "../src/plan.ts";
import { on, settled } from "./bench.ts";
import { differences, stays } from "./look.ts";
import { planning, SECTIONS } from "./planning.ts";
import { b, page, reopen, start } from "./tools.ts";

const RUNS = +(process.env.AUTOPLANNER_RUNS ?? 3),
  SEED = +(process.env.AUTOPLANNER_SEED ?? 1),
  STEPS = +(process.env.AUTOPLANNER_STEPS ?? 90);
const random = (seed: number) => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const WORDS = [
  "plan 110 poster fri 5pm",
  "geog 101 midterm feb 25 5:30-6:50pm",
  "essay",
  "feb 30",
  "🌳🏙️ park",
  '<b>bold</b> & "quotes"',
  "x".repeat(180),
  "   ",
  "0",
  "tomorrow",
  "envs 178 lab 12pm",
  "25:99",
  "Équité à la carte",
];
const TIMES = ["09:00", "23:59", "00:00", "13:20", ""];
const SIZES = [
  [1200, 750],
  [960, 600],
  [1000, 620],
  [1366, 768],
  [1920, 1080],
  [2560, 1440],
  [960, 1000],
  [1500, 600],
  [760, 480],
  [640, 600],
];
const NOWS = [
  "2027-01-11T09:15:00-05:00",
  "2027-02-10T22:30:00-05:00",
  "2027-02-24T19:30:00-05:00",
  "2027-03-26T10:00:00-04:00",
  "2027-04-29T23:50:00-04:00",
];

export async function sections() {
  for (const [key, section] of Object.entries(SECTIONS)) {
    const [course, kind] = key.split("/");
    await b.call("choose_section", { course, kind, section });
  }
}

for (let run = 0; run < RUNS; run++) {
  const seed = SEED + run;
  test(`clicking anything, seed ${seed}`, { timeout: 180_000 }, async () => {
    const next = random(seed),
      one = <T>(all: readonly T[]) => all[Math.floor(next() * all.length)];
    const reached = new Set<string>(),
      log: string[] = [],
      sites = planning();
    let now = NOWS[seed % NOWS.length];
    await start(sites, { now, width: 1200, height: 750, motion: seed % 2 ? "no-preference" : "reduce" }, seed % 3 !== 0);
    if (next() < 0.6) await sections();
    await reopen({ now, width: 1200, height: 750, motion: seed % 2 ? "no-preference" : "reduce" });
    const quiet = async () => {
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
      await settled(page).catch(() => {});
      await page
        .waitForFunction(
          () =>
            !document.querySelector(".leaving") &&
            !document.getAnimations().some((a) => a.playState !== "finished" && a.effect?.getTiming().iterations !== Infinity),
          undefined,
          { timeout: 4000 },
        )
        .catch(() => {});
    };
    const say = (what: string) => `${what}\nseed ${seed}, after:\n${log.slice(-14).join("\n")}`;
    /** Opens it again, and compares every page with the database. */
    const same = async (when: string) => {
      await quiet();
      const before = await b.call<Saved>("saved");
      await page.context().close();
      await reopen({ now, width: 1200, height: 750, motion: seed % 2 ? "no-preference" : "reduce" });
      await page.evaluate(() => document.querySelectorAll<HTMLElement>(".picker:popover-open").forEach((x) => x.hidePopover()));
      if (!before.toured) {
        await page.waitForSelector(".tour:not([hidden]) [data-end]");
        await page.click(".tour [data-end]");
        await page.waitForSelector(".tour", { state: "hidden" });
      }
      // Her last click may still have been on its way when the window closed.
      let found = await differences(b, page);
      if (found.length) {
        await page.context().close();
        await reopen({ now, width: 1200, height: 750, motion: seed % 2 ? "no-preference" : "reduce" });
        found = await differences(b, page);
      }
      assert.deepEqual(found, [], say(`${when}, the pages and the database differ`));
      log.push("opens it again");
      for (const e of (await b.call<Saved>("saved")).entries)
        for (const k of ["open", "clash", "gone", "was", "ext", "ask", "added", "picked", "done"] as const)
          if (Array.isArray(e[k]) ? e[k].length : e[k]) reached.add(k);
    };
    /** Something she came to do, from start to end. */
    const press = async (what: string) => {
      const all = page.locator(`.page:not(.leaving) ${what}, .picker:popover-open ${what}, .toast ${what}`).filter({ visible: true }),
        many = await all.count();
      if (!many) return false;
      const at = all.nth(Math.floor(next() * many)),
        name = await at.innerText({ timeout: 500 }).catch(() => "");
      log.push(`does ${what} ${name.replace(/\s+/g, " ").slice(0, 40)}`);
      return at.click({ timeout: 700 }).then(
        () => true,
        () => false,
      );
    };
    let named = 0;
    const task = async () => {
      if (await page.evaluate(() => document.body.classList.contains("setup")))
        return void (await page
          .locator('#setup [data-does="back"], #setup [data-does="open"], #setup [data-does="later"]')
          .first()
          .click({ timeout: 500 })
          .catch(() => {}));
      if (await page.locator(".tour:not([hidden])").count())
        return void (await page
          .locator(".tour [data-end]")
          .click({ timeout: 700 })
          .catch(() => {}));
      await page.keyboard.press("Escape");
      const kind = one(["extend", "extend", "answer", "add", "form", "settle", "finish", "category"]);
      if (kind === "category") {
        const old = next() < 0.4 && (await press(".filter .open [data-class], .filter [data-class]")) && (await press("[data-rename]"));
        if (!old && !(await press(".filter [data-new-category]"))) return;
        if (old && next() < 0.4) return void (await press("[data-drop]"));
        await page
          .locator(".category input")
          .fill(one(["Work", "Gym", "Family", "My own writing projects!", "Errands", "<i>Book</i> club & co"]), { timeout: 500 })
          .catch(() => {});
        return void (await press(".category .check"));
      }
      if (kind === "answer") {
        await page
          .locator("#tab-attention")
          .click({ timeout: 700 })
          .catch(() => {});
        await press("[data-at]");
        await quiet();
        return void (await press(
          one([
            "#attention [data-answer]",
            "#attention [data-pick]",
            "#attention [data-theirs]",
            "#attention [data-hers]",
            "#attention [data-not]",
            "#attention [data-later]",
            "#attention [data-undo-answer]",
          ]),
        ));
      }
      await page
        .locator(kind === "form" ? "#tab-calendar" : "#tab-list")
        .click({ timeout: 700 })
        .catch(() => {});
      await quiet();
      if (kind === "add" || kind === "form") {
        if (!(await press(kind === "add" ? "#list > .add" : "#calendar .month .add"))) return;
        const name = `${one(["Poster", "Reading", "Midterm", "Essay"])} ${++named}`;
        if (kind === "add")
          await page
            .locator(".line input")
            .fill(`${one([...sites.courses, "", ""])} ${name} ${one(["apr 14", "apr 20 5pm", "april 29", "apr 9 2-3pm"])}`, {
              timeout: 500,
            })
            .catch(() => {});
        else {
          await page
            .locator(".new [name=title]")
            .fill(name, { timeout: 500 })
            .catch(() => {});
          await press(".new fieldset label");
          if (await press(".new [data-pick]")) {
            const c = await page.locator("calendar-date").boundingBox();
            if (c) await page.mouse.click(c.x + next() * c.width, c.y + c.height * (0.4 + next() * 0.5));
          }
          await page
            .locator(".new [name=from]")
            .fill(one(TIMES), { timeout: 500 })
            .catch(() => {});
        }
        return void (await press(kind === "add" ? ".line .check" : ".new .check"));
      }
      if (kind === "finish") return void (await press("[data-tick]"));
      if (!(await press("#list .rows [data-id]"))) return;
      await quiet();
      if (kind === "settle") return void (await press("[data-do]"));
      if ((await press("[data-extend]")) && (await press('[data-to]:not(:disabled):not([data-to=""])'))) await press("[data-end]");
    };
    for (let n = 0; n < STEPS; n++) {
      if (n % 30 === 29) await same(`After ${n} steps`);
      const dice = next();
      if (next() < 0.25) await task();
      else if (dice < 0.62) {
        const all = await page.evaluate(() => {
          const seen = [...document.querySelectorAll<HTMLElement>("button, summary, input, select, [data-day], calendar-date")].map((n) => {
            const r = n.getBoundingClientRect(),
              x = r.left + r.width / 2,
              y = r.top + r.height / 2,
              top = r.width > 1 ? document.elementFromPoint(x, y) : null;
            const kind = `${n.localName} ${Object.keys(n.dataset)
              .filter((k) => k !== "css")
              .sort()} ${n.closest(".picker, .tour, .toast, #setup, .detail, #list, #calendar, #attention, .line")?.className ?? ""} ${n.dataset.do ?? n.dataset.end ?? n.dataset.does ?? ""}`;
            return top && !n.matches(":disabled") && (top === n || n.contains(top))
              ? {
                  x,
                  y,
                  w: r.width,
                  h: r.height,
                  kind,
                  local: n.localName,
                  name: `${n.localName}.${n.className} ${JSON.stringify(n.dataset)} ${(n.innerText ?? "").replace(/\s+/g, " ").slice(0, 30)}`,
                }
              : null;
          });
          return seen.filter((x) => x !== null);
        });
        if (!all.length) continue;
        // One of every kind of button is as likely as the next, so that she gets to the rare ones.
        const often = all.filter(
            (x) => !/data|"change"|"tour"|"site"/.test(x.name) || !/"change"|"tour"|"site"/.test(x.name) || next() < 0.15,
          ),
          from = often.length ? often : all;
        const at = {
            ...one(
              from.filter(
                (
                  (kind) => (x: { kind: string }) =>
                    x.kind === kind
                )(one([...new Set(from.map((x) => x.kind))])),
              ),
            ),
          },
          times = next() < 0.15 ? 2 : 1;
        log.push(`click${times > 1 ? " twice" : ""} ${at.name}`);
        if (at.local === "calendar-date") {
          at.x += (next() - 0.5) * at.w;
          at.y += (next() - 0.4) * at.h * 0.8;
        }
        await page.mouse.click(at.x, at.y, { clickCount: times });
      } else if (dice < 0.68) {
        const size = page.viewportSize()!,
          x = Math.floor(next() * size.width),
          y = Math.floor(next() * size.height);
        log.push(`click at ${x}, ${y}`);
        await page.mouse.click(x, y);
      } else if (dice < 0.8) {
        const word = one(WORDS),
          kind = await page.evaluate(() => (document.activeElement as HTMLInputElement | null)?.type ?? "");
        const into = kind === "time" ? one(TIMES) : word;
        log.push(`type ${JSON.stringify(into.slice(0, 40))} into ${kind || "nothing"}`);
        if (kind === "time")
          await page
            .locator(":focus")
            .fill(into, { timeout: 500 })
            .catch(() => {});
        else if (kind === "text") {
          if (next() < 0.6)
            await page
              .locator(":focus")
              .fill(into, { timeout: 500 })
              .catch(() => {});
          else await page.keyboard.insertText(into);
        }
      } else if (dice < 0.87) {
        const key = one([
          "Escape",
          "Enter",
          "Tab",
          "Shift+Tab",
          "ArrowDown",
          "ArrowUp",
          "ArrowLeft",
          "ArrowRight",
          "PageDown",
          "PageUp",
          "Home",
          "End",
          "Space",
          "Delete",
        ]);
        log.push(`press ${key}`);
        await page.keyboard.press(key);
      } else if (dice < 0.94) {
        // The sites change under her, or can't be read.
        // Mostly what she has changed herself, where her date and theirs can differ.
        const hers = (await b.call<Saved>("saved")).entries.filter((e) => e.was || e.ext || e.ask || e.picked),
          mine = sites.items.filter((x) => hers.some((e) => e.id === `${x.source}/${x.course} ${x.title}/${x.course}`));
        const i = one(mine.length && next() < 0.7 ? mine : sites.items);
        if (next() < 0.7) {
          const day = `${one(["01", "02", "03", "04"])}-${10 + Math.floor(next() * 18)}`;
          i.when = next() < 0.15 ? undefined : on(i.test ? `${day} 14:30-15:20` : `${day} ${one(["09:00", "17:00", "23:59"])}`);
          if (i.when && !i.test && next() < 0.3) i.when = on(day);
        } else if (i.test) {
          i.room = one(["QX 1", "QX 2", undefined]);
          i.seat = one(["A 1", "B 2", undefined]);
        } else sites.failing = next() < 0.5 ? { [i.course]: [{ part: "Assignments", problem: "Down" }] } : {};
        log.push(
          `${i.source} now says ${i.course} ${i.title} ${JSON.stringify(i.when)} ${i.room} ${i.seat}, failing ${JSON.stringify(sites.failing ?? {})}`,
        );
        await b.call("bench_sites", sites);
        if (next() < 0.5) {
          const days = Math.floor(next() * 9);
          now = new Date(Date.parse(now) + days * 864e5).toISOString();
          log.push(`closes it, and opens it ${days} days later`);
          const size = page.viewportSize()!;
          await quiet();
          await page.context().close();
          await reopen({ now, ...size, motion: seed % 2 ? "no-preference" : "reduce" });
        }
      } else if (dice < 0.965) {
        const [width, height] = one(SIZES);
        log.push(`window ${width} by ${height}`);
        await page.setViewportSize({ width, height });
      } else {
        const y = one([-2000, 400, 5000]);
        log.push(`scroll ${y}`);
        await page.mouse.wheel(0, y);
      }
      // Sometimes she doesn't wait for anything to finish.
      if (next() < 0.35) continue;
      await quiet();
      const wrong = await stays(page);
      if (wrong.length && process.env.AUTOPLANNER_SHOTS)
        await page.screenshot({ path: `${process.env.AUTOPLANNER_SHOTS}/seed${seed}.png` });
      assert.deepEqual(wrong, [], say("Out of place"));
      const shown = await page.evaluate(() => document.body.innerText);
      assert.doesNotMatch(shown, /undefined|NaN|\[object|Invalid Date/, say("Not meant for her"));
    }
    await same("At the end");
    if (process.env.AUTOPLANNER_SHOTS) console.log("reached", seed, [...reached].sort().join(" "));
  });
}
