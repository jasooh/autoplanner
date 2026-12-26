import assert from "node:assert/strict";
import { test } from "node:test";
import { understand } from "../src/shorthand.ts";

// A Wednesday morning.
const known = { courses: ["CS 136", "CS 246", "STAT 230", "ENGL 119"], first: "2027-01-01", now: { day: "2027-01-13", minute: 600 } };
const read = (text: string, more: object = {}) => {
  const { name, ...got } = understand(text, { ...known, ...more });
  return got;
};
const is = (text: string, got: object, more?: object) => assert.deepEqual(read(text, more), got, text);

test("the example of the tutorial", () => {
  is("stat 230 quiz 4 fri 5pm", { course: "STAT 230", day: "2027-01-15", from: "17:00", title: "Quiz 4" });
});

test("classes", () => {
  is("STAT230 quiz", { course: "STAT 230", title: "Quiz" });
  is("quiz for stat", { course: "STAT 230", title: "Quiz" });
  is("cs136 a4", { course: "CS 136", title: "A4" });
  // There are two CS classes, so it doesn't guess.
  is("cs quiz", { title: "Cs quiz" });
  is("statistics reading", { title: "Statistics reading" });
  is("stat 2300 quiz", { course: "STAT 230", title: "2300 quiz" });
});

test("days of the week", () => {
  is("essay wed", { day: "2027-01-13", title: "Essay" });
  is("essay Thursday", { day: "2027-01-14", title: "Essay" });
  is("essay tues", { day: "2027-01-19", title: "Essay" });
  is("essay next fri", { day: "2027-01-22", title: "Essay" });
  is("essay next mon", { day: "2027-01-18", title: "Essay" });
  is("essay this friday", { day: "2027-01-15", title: "Essay" });
  is("essay due by monday", { day: "2027-01-18", title: "Essay" });
  is("essay tomorrow", { day: "2027-01-14", title: "Essay" });
  is("essay tonight", { day: "2027-01-13", title: "Essay" });
  is("monthly sunny money report", { title: "Monthly sunny money report" });
});

test("a time that is over means next week", () => {
  is("essay wed 9am", { day: "2027-01-20", from: "09:00", title: "Essay" });
  is("essay wed 5pm", { day: "2027-01-13", from: "17:00", title: "Essay" });
  is("essay today 9am", { day: "2027-01-13", from: "09:00", title: "Essay" });
});

test("before the semester, days are those of its first week", () => {
  const now = { day: "2026-12-25", minute: 600 };
  is("essay fri", { day: "2027-01-01", title: "Essay" }, { now });
  is("essay mon", { day: "2027-01-04", title: "Essay" }, { now });
  is("essay jan 10", { day: "2027-01-10", title: "Essay" }, { now });
});

test("dates", () => {
  for (const text of ["feb 5", "February 5th", "5 feb", "5th of february", "2/5", "2027-02-05", "Feb. 5"]) {
    is(`lab report ${text}`, { day: "2027-02-05", title: "Lab report" });
  }
  is("lab report 15/3", { day: "2027-03-15", title: "Lab report" });
  is("lab 2 mar 4 5pm", { day: "2027-03-04", from: "17:00", title: "Lab 2" });
  is("lab feb 30", { title: "Lab feb 30" });
  is("lab feb 29", { title: "Lab feb 29" });
  is("may 1 essay", { day: "2027-05-01", title: "Essay" });
  is("marking 5 essays", { title: "Marking 5 essays" });
});

test("one time", () => {
  for (const [text, from] of [
    ["5pm", "17:00"],
    ["5 p.m.", "17:00"],
    ["at 5", "17:00"],
    ["at 9", "09:00"],
    ["17:00", "17:00"],
    ["11:59pm", "23:59"],
    ["noon", "12:00"],
    ["midnight", "23:59"],
    ["12pm", "12:00"],
    ["12am", "00:00"],
    ["@ 5:30", "17:30"],
    ["08:30", "08:30"],
    ["8:30", "08:30"],
  ]) {
    is(`essay ${text}`, { from, title: "Essay" });
  }
  is("essay 13pm", { title: "Essay 13pm" });
  is("essay 25:00", { title: "Essay 25:00" });
  is("quiz 4", { title: "Quiz 4" });
  is("chapter 4.5", { title: "Chapter 4.5" });
});

test("a start and an end", () => {
  for (const [text, from, to] of [
    ["2-3pm", "14:00", "15:00"],
    ["2:30 to 3:20pm", "14:30", "15:20"],
    ["11am-1pm", "11:00", "13:00"],
    ["11-1pm", "11:00", "13:00"],
    ["from 6 to 7:30", "18:00", "19:30"],
    ["9:30-11", "09:30", "11:00"],
    ["7pm - midnight", "19:00", "23:59"],
    ["14:00-15:20", "14:00", "15:20"],
    ["9am to 11", "09:00", "11:00"],
  ]) {
    is(`review ${text}`, { from, to, title: "Review" });
  }
  is("read chapters 3-4", { title: "Read chapters 3-4" });
});

test("a test needs its word and a time", () => {
  is("cs 136 midterm feb 5 7pm-8:50pm", { course: "CS 136", day: "2027-02-05", from: "19:00", to: "20:50", test: true, title: "Midterm" });
  is("midterm feb 5", { day: "2027-02-05", title: "Midterm" });
  is("contest 5pm", { from: "17:00", title: "Contest" });
});

test("what is left is the name, where it stands in the text", () => {
  const text = "read on fri, for stat 230 chapter 2";
  const { name, title } = understand(text, known);
  assert.deepEqual(
    name.map(([at, n]) => text.slice(at, at + n)),
    ["read", "chapter 2"],
  );
  assert.equal(title, "Read chapter 2");
  for (const odd of ["", "   ", "fri", '<b>x</b> & "y"', "\0", "🎉 party 5pm", "(((", "at", "stat 230"]) {
    const got = understand(odd, known);
    for (const [at, n] of got.name) assert.ok(at >= 0 && at + n <= odd.length);
  }
});
