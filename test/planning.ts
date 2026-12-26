// A first-year Planning student's second term. The classes and the dates of
// the term are the ones Waterloo publishes for Winter 2027. The work, times,
// rooms and seats are made up.
import { on, type Item, type Sites } from "./bench.ts";

const weeks: [string, string][] = [
  ["2027-01-11", "2027-02-12"],
  ["2027-02-22", "2027-04-09"],
];
const meet = (section: string, kind: string, days: number[], from: string, until: string, room: string | null) => ({
  section,
  kind,
  days,
  dates: weeks,
  from,
  until,
  room,
});
const learn = (course: string, title: string, when: string, worth?: string): Item => ({
  source: "LearnDropbox",
  course,
  title,
  when: on(when),
  worth,
});
const outline = (course: string, title: string, more: Partial<Item>): Item => ({ source: "Outline", course, title, ...more });

export const planning = (): Sites => ({
  courses: ["ENVS 178", "GEOG 101", "PLAN 103", "PLAN 110", "PLAN 133"],
  names: {
    "ENVS 178": "Environmental Applications of Data Management and Statistics",
    "PLAN 103": "Planning Governance and Administration",
    "PLAN 110": "Visual Communication and Design for Planners",
    "PLAN 133": "Planning for Equity, Justice and the Public Interest",
  },
  items: [
    // Every week something small, under the same names as in other classes.
    ...["01-22", "01-29", "02-05", "02-12", "02-26", "03-05", "03-12", "03-19", "04-02"].map((d, n) =>
      learn("ENVS 178", `Lab ${n + 1}`, `${d} 23:59`, "3%"),
    ),
    learn("ENVS 178", "Assignment 1", "02-01 23:59", "10%"),
    learn("ENVS 178", "Assignment 2", "03-15 23:59", "10%"),
    { source: "Odyssey", course: "ENVS 178", title: "Midterm", when: on("02-24 19:00-20:50"), test: true, worth: "25%" },
    outline("ENVS 178", "Final Exam", { says: "Scheduled by the Registrar during the final examination period", worth: "35%" }),
    learn("GEOG 101", "Reading quiz 1", "01-24 23:59", "2%"),
    learn("GEOG 101", "Reading quiz 2", "02-07 23:59", "2%"),
    learn("GEOG 101", "Reading quiz 3", "03-07 23:59", "2%"),
    learn("GEOG 101", "Reading quiz 4", "03-28 23:59", "2%"),
    { source: "Crowdmark", course: "GEOG 101", title: "Assignment 1", when: on("02-05 17:00"), worth: "15%" },
    { source: "Odyssey", course: "GEOG 101", title: "Midterm", when: on("02-25 17:30-18:50"), test: true, room: "QX 1350", worth: "30%" },
    learn("PLAN 103", "Council meeting reflection", "01-29 23:59", "10%"),
    // LEARN and Outline disagree.
    learn("PLAN 103", "Policy brief", "02-12 23:59", "20%"),
    outline("PLAN 103", "Policy brief", { when: on("02-10"), worth: "20%" }),
    learn(
      "PLAN 103",
      "Official plan amendment staff report and presentation slides (group submission, one per team)",
      "03-26 16:30",
      "30%",
    ),
    outline("PLAN 103", "Participation", { says: "Assessed throughout the term in tutorials", worth: "10%" }),
    learn("PLAN 110", "Project 1: Neighbourhood photo essay", "01-27 13:30", "10%"),
    learn("PLAN 110", "Project 2: Site analysis poster", "02-22 13:30", "20%"),
    outline("PLAN 110", "Project 2: Pin-up", { says: "In studio, week of February 8", worth: "5%" }),
    learn("PLAN 110", "Project 3: Streetscape model", "03-17 13:30", "25%"),
    learn("PLAN 110", "Portfolio", "04-12 23:59", "25%"),
    learn("PLAN 133", "Positionality statement", "02-05 23:59", "10%"),
    learn("PLAN 133", "Equity audit", "03-05 23:59", "30%"),
    outline("PLAN 133", "Community engagement critique", {
      says: "Due in week 10 (March 22 - 26), bring a printed copy to lecture and hand in the same file on LEARN before you leave. Work handed in after the lecture is late, and loses 5% for each day, weekends too.",
      worth: "25%",
    }),
    outline("PLAN 133", "Take-home final", { when: on("04-20 12:00"), worth: "35%" }),
  ],
  lines: {
    "PLAN 133": ["Guest lecture reflections are due one week after each guest visits, the first of them by February 17"],
    "GEOG 101": ["Field trip consent form due the week of March 8"],
  },
  meetings: {
    "ENVS 178": [
      meet("001", "LEC", [1, 3], "08:30", "09:50", "QX 1048"),
      meet("101", "LAB", [2], "08:30", "10:20", "QX 1020"),
      meet("102", "LAB", [2], "10:30", "12:20", "QX 1020"),
      meet("103", "LAB", [4], "14:30", "16:20", "QX 1020"),
    ],
    "GEOG 101": [meet("001", "LEC", [2, 4], "13:00", "14:20", "QX 2066")],
    "PLAN 103": [
      meet("001", "LEC", [1], "14:30", "16:20", "QX 1408"),
      meet("101", "TUT", [5], "09:30", "10:20", "QX 1408"),
      meet("102", "TUT", [5], "10:30", "11:20", "QX 1408"),
    ],
    "PLAN 110": [
      meet("001", "LEC", [3], "10:30", "11:20", "QX 2103"),
      meet("201", "STU", [3, 5], "13:30", "16:20", "QX 3103"),
      meet("202", "STU", [2, 4], "14:30", "17:20", "QX 3103"),
    ],
    "PLAN 133": [{ ...meet("001", "LEC", [5], "11:30", "13:20", "QX 1408"), dates: [...weeks, ["2027-04-12", "2027-04-12"]] }],
  },
});
export const SECTIONS: Record<string, string> = { "ENVS 178/LAB": "102", "PLAN 103/TUT": "101", "PLAN 110/STU": "201" };
