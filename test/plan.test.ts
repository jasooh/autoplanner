import assert from "node:assert/strict";
import { test } from "node:test";
import { add, addMonths, between, compact, dated, dayOfWeek, full, inWaterloo, monday, passed, spoken, type When } from "../src/days.ts";
import {
  abreast,
  byDate,
  group,
  hasHours,
  lessonsOn,
  listed,
  mayBeDue,
  nextLesson,
  question,
  stand,
  usual,
  type Entry,
  type Meeting,
} from "../src/plan.ts";
import { Html, html } from "../src/html.ts";

/** "02-05", "02-05 23:59" or "02-05 14:30-15:20", in 2027. */
const when = (text: string): When => {
  const [day, times = ""] = text.split(" "),
    [time, until] = times.split("-");
  return { day: `2027-${day}`, time: time || null, until: until ?? null };
};
const entry = (text: string | null, more: Partial<Entry> = {}): Entry => ({
  id: "x",
  mark: "",
  course: "CS 136",
  title: "A3",
  test: false,
  when: text ? when(text) : null,
  room: null,
  seat: null,
  sequence: null,
  directions: [],
  worth: null,
  from: "LEARN",
  two: [],
  open: false,
  picked: false,
  was: null,
  ext: null,
  ask: null,
  clash: [],
  differs: [],
  added: false,
  gone: false,
  done: false,
  closes: null,
  need: null,
  ...more,
});
const said = (...dates: string[]) => dates.map((d, n) => ({ from: ["LEARN", "Outline", "Crowdmark"][n], when: when(d) }));
const now = { day: "2027-02-05", minute: 600 };
const at = (e: Entry) => {
  const i = stand(e, now);
  return `${i.at?.day.slice(5) ?? "none"}${i.past ? " past" : ""}`;
};

test("now is Waterloo's, whatever the computer says", () => {
  assert.deepEqual(inWaterloo(new Date("2027-02-06T04:59:00Z")), { day: "2027-02-05", minute: 1439 });
  assert.deepEqual(inWaterloo(new Date("2027-02-06T05:00:00Z")), { day: "2027-02-06", minute: 0 });
  // The clocks go forward at 2 on March 14.
  assert.deepEqual(inWaterloo(new Date("2027-03-14T07:00:00Z")), { day: "2027-03-14", minute: 180 });
  assert.deepEqual(inWaterloo(new Date("2027-03-15T03:59:00Z")), { day: "2027-03-14", minute: 1439 });
});

test("days are counted across months and the clock change", () => {
  assert.equal(add("2027-02-28", 1), "2027-03-01");
  assert.equal(add("2027-03-13", 2), "2027-03-15");
  assert.equal(between("2027-03-13", "2027-03-15"), 2);
  assert.equal(between("2026-12-25", "2027-01-04"), 10);
  assert.deepEqual([dayOfWeek("2027-02-01"), dayOfWeek("2027-02-07")], [1, 7]);
  assert.deepEqual([monday("2027-02-07"), monday("2027-02-08")], ["2027-02-01", "2027-02-08"]);
  assert.deepEqual([addMonths("2027-01", -1), addMonths("2027-04", 1)], ["2026-12", "2027-05"]);
});

test("dates in words", () => {
  assert.equal(dated("2027-02-05"), "Fri, Feb 5");
  assert.equal(full(when("02-05 23:59")), "Fri, Feb 5, 11:59 p.m.");
  assert.equal(full(when("02-05")), "Fri, Feb 5");
  assert.equal(spoken(when("02-05 00:00")), "12:00 a.m.");
  assert.equal(spoken(when("02-05 12:00-13:20")), "12:00 p.m. to 1:20 p.m.");
  assert.equal(compact(when("02-05 12:00-13:20")), "12:00 to 1:20 p.m.");
  assert.equal(compact(when("02-05 11:00-12:20")), "11:00 a.m. to 12:20 p.m.");
});

test("something is over only after its time", () => {
  const over = (text: string, minute = 600) => passed(when(text), { day: "2027-02-05", minute });
  assert.deepEqual([over("02-05 10:00"), over("02-05 10:00", 601), over("02-05 09:59")], [false, true, true]);
  assert.deepEqual([over("02-05", 1439), over("02-04"), over("02-06 00:00")], [false, true, false]);
  // A test, until it ends.
  assert.deepEqual([over("02-05 09:30-10:20"), over("02-05 09:30-10:20", 621)], [false, true]);
});

test("while two dates are in question, the earliest one ahead counts", () => {
  assert.equal(at(entry("02-08", { open: true, two: said("02-09", "02-08") })), "02-08");
  assert.equal(at(entry("02-04", { open: true, two: said("02-09", "02-04") })), "02-09");
  assert.equal(at(entry("02-03", { open: true, two: said("02-04", "02-03") })), "02-03 past");
  assert.equal(at(entry("02-05 09:00", { open: true, two: said("02-05 23:59", "02-05 09:00") })), "02-05");
  // Once she has chosen, only hers counts.
  assert.equal(at(entry("02-04", { picked: true, two: said("02-09", "02-04") })), "02-04 past");
});

test("a new date keeps something from being over", () => {
  assert.equal(at(entry("02-08", { clash: said("02-06") })), "02-08");
  assert.equal(at(entry("02-04", { clash: said("02-09") })), "02-09");
  assert.equal(at(entry("02-04", { clash: said("02-03") })), "02-04 past");
  assert.equal(question(stand(entry("02-04", { clash: said("02-09") }), now)), "clash");
  assert.equal(question(stand(entry("02-04", { clash: said("02-03") }), now)), null);
});

test("what is done asks nothing, isn't due and isn't in the list", () => {
  const done = (text: string | null, more: Partial<Entry> = {}) => stand(entry(text, { done: true, ...more }), now);
  assert.ok(!mayBeDue(done("02-05 23:59"), "2027-02-05", now));
  assert.ok(!listed(done("02-08")) && !listed(done("02-04", { ask: when("02-09") })));
  for (const more of [{ clash: said("02-09") }, { open: true, two: said("02-08", "02-09") }])
    assert.equal(question(done("02-08", more)), null);
  assert.equal(question(done(null, { need: { says: null, days: [], later: false, line: false, noted: [] } })), null);
});

test("something that may be due today shows today", () => {
  const today = (e: Entry) => mayBeDue(stand(e, now), "2027-02-05", now);
  assert.ok(today(entry("02-05 23:59")));
  assert.ok(today(entry("02-08", { clash: said("02-05 23:59") })), "her extension says Monday, LEARN says today");
  assert.ok(today(entry("02-05", { open: true, two: said("02-09", "02-05") })));
  assert.ok(!today(entry("02-08", { clash: said("02-05 09:00") })), "that has passed");
  assert.ok(!today(entry("02-05", { gone: true })));
  assert.ok(!today(entry("02-08", { picked: true, two: said("02-05", "02-08") })));
});

test("an unanswered request stays in the list after the date", () => {
  const waiting = stand(entry("02-04", { ask: when("02-08") }), now);
  assert.deepEqual([listed(waiting), group(waiting, now)], [true, "Waiting to hear"]);
  assert.equal(listed(stand(entry("02-04"), now)), false);
});

test("groups of the list", () => {
  const name = (d: string) => group(stand(entry(d), now), now);
  assert.deepEqual(["02-05", "02-06", "02-11", "02-12", "02-18", "02-19"].map(name), [
    "Today",
    "This week",
    "This week",
    "Next week",
    "Next week",
    "Later",
  ]);
  const order = byDate([entry("02-06"), entry("02-06 17:00"), entry("02-05 23:59"), entry(null)].map((e) => stand(e, now)));
  assert.deepEqual(
    order.map((i) => i.at),
    [when("02-05 23:59"), when("02-06 17:00"), when("02-06")],
  );
});

test("without a date it is a question until it has closed", () => {
  const need = { says: null, days: [], later: false, line: false, noted: [] };
  assert.equal(question(stand(entry(null, { need }), now)), "date");
  assert.equal(question(stand(entry(null, { need, closes: when("02-09") }), now)), "date");
  assert.equal(question(stand(entry(null, { need, closes: when("02-01") }), now)), null);
});

const meeting = (more: Partial<Meeting> = {}): { course: string } & Meeting => ({
  course: "CS 136",
  section: "001",
  kind: "LEC",
  days: [2, 4],
  dates: [
    ["2027-01-05", "2027-02-12"],
    ["2027-02-22", "2027-04-06"],
  ],
  from: "10:00",
  until: "11:20",
  room: "QX 1",
  ...more,
});

test("classes skip the break, and one-time classes are on their day", () => {
  const on = (d: string, all = [meeting()]) => lessonsOn(all, `2027-${d}`).length;
  assert.deepEqual(
    [on("01-05"), on("02-11"), on("02-16"), on("02-23"), on("04-06"), on("04-08"), on("01-04"), on("02-10")],
    [1, 1, 0, 1, 1, 0, 0, 0],
  );
  const once = meeting({ days: [], dates: [["2027-02-12", "2027-02-12"]] });
  assert.deepEqual([on("02-12", [once]), on("02-13", [once])], [1, 0]);
  assert.equal(on("01-05", [meeting(), meeting()]), 1, "listed twice");
});

test("the next class", () => {
  const all = [meeting(), meeting({ kind: "TUT", days: [5], from: "09:30", until: "10:20" })];
  const next = (day: string, minute: number) => {
    const l = nextLesson(all, { day: `2027-${day}`, minute }, "2027-04-30");
    return l && `${l.day.slice(5)} ${l.kind}`;
  };
  assert.equal(next("02-05", 600), "02-05 Tutorial", "she is in it");
  assert.equal(next("02-05", 620), "02-09 Lecture");
  assert.equal(next("02-12", 700), "02-23 Lecture", "after the break");
  assert.equal(next("04-09", 0), undefined);
  assert.equal(nextLesson([], now, "2027-04-30"), undefined);
  assert.equal(next("04-30", 0), undefined);
});

test("things at the same time are side by side", () => {
  const lanes = (...all: [number, number][]) => abreast(all.map(([from, to]) => ({ from, to }))).map((e) => `${e.lane}/${e.of}`);
  assert.deepEqual(lanes([600, 680], [680, 760]), ["0/1", "0/1"]);
  assert.deepEqual(lanes([600, 680], [630, 700], [690, 760]), ["0/2", "1/2", "0/2"]);
  assert.deepEqual(lanes([600, 800], [600, 650], [600, 620]), ["0/3", "1/3", "2/3"]);
  assert.deepEqual(lanes([600, 610], [620, 680]), ["0/2", "1/2"], "a short one is drawn taller");
  assert.deepEqual(lanes(), []);
});

test("a test without a time is not put on the hours", () => {
  const sits = (d: string, test: boolean) => hasHours(stand(entry(d, { test }), now));
  assert.deepEqual(
    [sits("02-08", true), sits("02-08 14:30", true), sits("02-08 14:30-15:20", false), sits("02-08 23:59", false)],
    [false, true, true, false],
  );
});

test("the usual time of a class", () => {
  const items = [
    entry("02-08 21:00"),
    entry("02-09 21:00"),
    entry("02-10 23:59"),
    entry("02-11 23:59", { gone: true }),
    entry("02-11 23:59", { test: true }),
  ].map((e) => stand(e, now));
  assert.equal(usual(items, "CS 136"), "21:00");
  assert.equal(usual(items, "STAT 230"), undefined);
});

test("nothing from a course can become part of the page", () => {
  const evil = `<img src=x onerror="alert('1')">`;
  assert.equal(html`<b title="${evil}">${evil}</b>`.text.match(/[<>"]/g)!.length, 6);
  assert.equal(html`${[html`<i>${1}</i>`, "a&b"]}${null}${false}${undefined}${0}`.text, "<i>1</i>a&#38;b0");
  assert.ok(html`` instanceof Html);
});
