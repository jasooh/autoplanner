// Opens the built app in a browser, with the real Rust side and SQLite behind
// it. Only the websites and the sign-in windows are made up.
import { spawn } from "node:child_process";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join } from "node:path";
import { chromium, type Page } from "playwright";
import type { Saved } from "../src/plan.ts";

const root = join(import.meta.dirname, "..");
type When = { day: string; time?: string; until?: string };
export type Item = {
  source: "LearnDropbox" | "Outline" | "Crowdmark" | "Odyssey";
  course: string;
  title: string;
  when?: When;
  closes?: When;
  says?: string;
  worth?: string;
  test?: boolean;
  room?: string;
  seat?: string;
};
type Trouble = { part: string; problem: string };
export type Sites = {
  courses: string[];
  names?: Record<string, string>;
  items: Item[];
  lines?: Record<string, string[]>;
  problems?: Trouble[];
  failing?: Record<string, Trouble[]>;
  newer?: string;
  meetings?: Record<
    string,
    { section: string; kind: string; days: number[]; dates: [string, string][]; from: string; until: string; room: string | null }[]
  >;
};

/** "02-05", "02-05 23:59" or "02-05 14:30-15:20", in 2027. */
export function on(text: string): When {
  const [day, times = ""] = text.split(" "),
    [time, until] = times.split("-");
  return { day: `2027-${day}`, ...(time && { time }), ...(until && { until }) };
}

export async function startBench() {
  const child = spawn("cargo", ["test", "--quiet", "--lib", "bench::bench", "--", "--ignored", "--nocapture"], {
    cwd: join(root, "src-tauri"),
    stdio: ["pipe", "pipe", "inherit"],
  });
  const port = await new Promise<string>((done, fail) => {
    let said = "";
    child.stdout.on("data", (d) => {
      said += d;
      const m = /bench on (\d+)/.exec(said);
      if (m) done(m[1]);
    });
    child.on("exit", () => fail(new Error(`The Rust side didn't start: ${said}`)));
  });
  const ask = async (name: string, args: unknown = {}) =>
    (await (await fetch(`http://127.0.0.1:${port}`, { method: "POST", body: JSON.stringify({ name, args }) })).json()) as {
      ok?: unknown;
      error?: { reason: string };
    };
  const call = async <T = Saved>(name: string, args: unknown = {}): Promise<T> => {
    const { ok, error } = await ask(name, args);
    if (error) throw new Error(`${name}: ${JSON.stringify(error)}`);
    return ok as T;
  };

  const { csp } = JSON.parse(await readFile(join(root, "src-tauri/tauri.conf.json"), "utf8")).app.security;
  const types: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2" };
  const server = createServer(async (request, reply) => {
    const file = request.url === "/" ? "/index.html" : request.url!;
    const body = await readFile(join(root, "dist", file)).catch(() => undefined);
    reply.writeHead(body ? 200 : 404, { "content-type": types[extname(file)] ?? "text/plain", "content-security-policy": csp }).end(body);
  }).listen(0, "127.0.0.1");
  await new Promise((r) => server.once("listening", r));
  const url = `http://127.0.0.1:${(server.address() as { port: number }).port}/`;
  // With real scrollbars, which take their width from the page on Windows.
  const browser = await chromium.launch({ ignoreDefaultArgs: ["--hide-scrollbars"] });

  type Look = { now?: string; width?: number; height?: number; motion?: boolean; agent?: string; scale?: number; zone?: string };
  /** What went wrong on a page: errors, and anything the CSP blocked. */
  const open = async ({
    now = "2027-02-03T10:00:00-05:00",
    width = 1120,
    height = 780,
    motion,
    agent,
    scale,
    zone = "Asia/Tokyo",
  }: Look = {}) => {
    const context = await browser.newContext({
      viewport: { width, height },
      reducedMotion: motion ? "no-preference" : "reduce",
      timezoneId: zone,
      deviceScaleFactor: scale,
      userAgent: agent,
    });
    const page = await context.newPage(),
      wrong: string[] = [];
    page.setDefaultTimeout(5000);
    page.on("pageerror", (e) => wrong.push(String(e.stack ?? e)));
    page.on("console", (m) => {
      if (m.type() === "error" || m.type() === "warning") wrong.push(m.text());
    });
    await page.clock.setFixedTime(new Date(now));
    await page.exposeFunction("bench", ask);
    await page.addInitScript(() => {
      const w = window as any,
        calls: unknown[][] = [],
        heard = new Map<string, number>(),
        back = new Map<number, (x: unknown) => void>();
      let last = 0;
      // The tests set these to hold up or change what the app gets.
      w.fake = { calls, signIn: {}, slow: 0, before: undefined };
      w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
      w.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
        transformCallback: (f: (x: unknown) => void) => {
          back.set(++last, f);
          return last;
        },
        invoke: async (name: string, args: any) => {
          calls.push([name, args]);
          if (name === "plugin:event|listen") {
            heard.set(args.event, args.handler);
            return ++last;
          }
          if (name.startsWith("plugin:")) return null;
          if (["open_site", "show_sign_in", "disconnect"].includes(name)) return null;
          if (name === "cancel_sign_in") {
            w.fake.cancel?.();
            return null;
          }
          if (name === "sign_in")
            return typeof w.fake.signIn[args.site] === "function" ? w.fake.signIn[args.site]() : (w.fake.signIn[args.site] ?? true);
          const { ok, error } = w.fake.fail?.[name] ? { ok: null, error: w.fake.fail[name] } : await w.bench(name, args);
          if (error) throw error;
          if (name !== "check") return ok;
          for (const payload of ok.events) {
            if (w.fake.slow) await new Promise((r) => setTimeout(r, w.fake.slow));
            back.get(heard.get("progress")!)!({ event: "progress", id: 1, payload });
          }
          await w.fake.before;
          return ok.checked;
        },
      };
    });
    await page.goto(url);
    return { page, wrong };
  };

  /** A planner that has been set up and checked, and shown around. */
  const seed = async (sites: Sites, toured = true) => {
    await call("bench_reset");
    await call("bench_sites", sites);
    await call("include_crowdmark", { include: true });
    await call("semesters", { replace: false });
    await call("choose_semester", { term: "1271", courses: {} });
    await call("check", { missing: false, only: null });
    return toured ? call("practise", { start: false }) : call("saved");
  };
  const stop = async () => {
    await browser.close();
    server.close();
    child.stdin.end();
  };
  return { ask, call, seed, open, stop };
}
export type Bench = Awaited<ReturnType<typeof startBench>>;

/** Waits until a check that runs behind the page is over. */
export const settled = (page: Page) =>
  page.waitForFunction(() => document.querySelector("#check")?.textContent === "Check for changes" && !document.querySelector(".leaving"));

const every: [string, string][] = [
  ["2027-01-05", "2027-02-12"],
  ["2027-02-22", "2027-04-06"],
];
/** A made-up semester. */
export const semester = (): Sites => ({
  courses: ["CS 136", "EARTH 121", "ENGL 119", "STAT 230"],
  items: [
    { source: "LearnDropbox", course: "CS 136", title: "Assignment 3", when: on("02-03 21:00"), worth: "4%" },
    { source: "Crowdmark", course: "STAT 230", title: "Assignment 2", when: on("02-04 23:59"), worth: "5%" },
    { source: "Odyssey", course: "STAT 230", title: "Midterm", when: on("02-08 19:00-20:50"), test: true, room: "QX 204", worth: "25%" },
    { source: "LearnDropbox", course: "EARTH 121", title: "Lab report 1", when: on("02-09 17:00") },
    { source: "LearnDropbox", course: "CS 136", title: "Lab 5", when: on("02-10 23:59") },
    { source: "Outline", course: "CS 136", title: "Lab 5", when: on("02-12") },
    { source: "Outline", course: "ENGL 119", title: "Essay draft", says: "Week 6, Feb 8-12", worth: "10%" },
    { source: "LearnDropbox", course: "ENGL 119", title: "Peer review", when: on("01-20 23:59") },
    { source: "Outline", course: "ENGL 119", title: "Final essay", when: on("04-01 23:59"), worth: "30%" },
  ],
  lines: { "EARTH 121": ["Field trip form due the week of March 1"] },
  meetings: {
    "CS 136": [{ section: "001", kind: "LEC", days: [2, 4], dates: every, from: "10:00", until: "11:20", room: "QX 2012" }],
    "ENGL 119": [{ section: "001", kind: "LEC", days: [1, 3], dates: every, from: "13:00", until: "14:20", room: "QX 3410" }],
    "STAT 230": [
      { section: "001", kind: "LEC", days: [1, 3, 5], dates: every, from: "11:30", until: "12:20", room: "QX 0350" },
      { section: "002", kind: "LEC", days: [1, 3, 5], dates: every, from: "14:30", until: "15:20", room: "QX 0350" },
    ],
  },
});
