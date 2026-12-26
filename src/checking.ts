// A check, class by class, as the app reads them. Each class is a page.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { between, dated as dayName, full, inWaterloo, oclock } from "./days.ts";
import { html, put, type Html } from "./html.ts";
import { $, $$, beside, by, move, turn, wait } from "./motion.ts";
import { question, type News } from "./plan.ts";
import { draw, occupied, open, reading, visit } from "./planner.ts";
import { cancelWindow, DUO_HINT, DUO_HINT_AFTER, showWindow, signInAll, sites, TODO } from "./signin.ts";
import { app, colour, item, next, take, type Checked } from "./state.ts";
import { nameOf, tag } from "./views.ts";
import { count, gaps, refused, siteOf, siteResults, why, type CourseReport, type Failure, type Part, type SiteName } from "./words.ts";

type Step =
  | { step: "listed"; courses: string[]; crowdmark: boolean; failed: Part[] }
  | { step: "course"; report: CourseReport }
  | { step: "rest"; part: Part; ok: boolean };
type How = {
  /** Only the classes that were not read yet. */
  missing?: boolean;
  /** Only this one. */
  only?: string;
  /** Behind the page, with no window and no pop-up. */
  quiet?: boolean;
  signedIn?: boolean;
  /** During setup, where it fills the page. The pages after it say what was
   * found. Gives what each class is called. */
  setup?: Map<string, string>;
  /** For the tutorial: reads nothing. */
  pretend?: boolean;
};

const book = $(".checking"),
  button = $<HTMLButtonElement>("#check"),
  status = $(".top [role=status]");
const yes = html`<svg class="mark" viewBox="0 0 16 16" role="img" aria-label="Done"><path pathLength="1" d="M2.5 8.5l3.5 3.5 7.5-8"/></svg>`;
const no = html`<svg class="mark no" viewBox="0 0 16 16" role="img" aria-label="Failed"><path pathLength="1" d="M4 4l8 8M12 4l-8 8"/></svg>`;
export const state = { running: false, different: (_name: string) => {}, noSemester: () => {}, first: () => {}, finished: () => {} };
/** The first check of a semester has the page itself. */
export const GETTING = html`<div class="book"><div class="leaf"></div></div><div class="read"></div>`;
let root = ".checking";
export function openBook() {
  if (!document.body.classList.contains("setup")) beside(book, button);
}

/** What the top line says between checks. */
export function idle(trouble = false) {
  const { last_checked: at } = app.saved;
  if (trouble) return put(status, html`<button class="link">Couldn't check</button>`);
  if (!at) return put(status, html`Not checked yet`);
  const then = inWaterloo(new Date(at));
  put(status, html`Checked ${between(then.day, app.now.day) ? dayName(then.day) : oclock(then.minute)}`);
}

const leaf = () => $(`${root} .leaf:not(.leaving)`);
function page(body: Html, kind = "") {
  // How it went wrong is said beside the planner, which comes next.
  if (kind === " end" && root !== ".checking") {
    root = ".checking";
    put(book, GETTING);
  }
  if (!leaf()) return;
  const change = () => {
    const now = leaf();
    now.className = `leaf${kind}`;
    put(now, body);
  };
  if (root !== ".checking" || book.matches(":popover-open")) turn(`${root} .leaf:not(.leaving)`, change);
  else change();
}
const steps = (names: string[]) => html`<ul>${names.map((n) => html`<li><span>${n}</span></li>`)}</ul><div class="help"></div>`;
const lineAt = (n: number) => $$(`${root} .leaf:not(.leaving) li`)[n];
function mark(n: number, ok: boolean, note = "") {
  const li = lineAt(n);
  if (!li) return;
  li.classList.remove("going");
  put(li, html`<span>${li.querySelector("span")!.textContent}</span>${note && html`<em>${note}</em>`}${ok ? yes : no}`);
}

/** Shows which class it is at. */
const reads = (name: string) => $$(`${root} [data-read]`).forEach((n) => n.classList.toggle("here", n.dataset.read === name));

/** What a check found out about one entry. */
function told({ id, kind }: News): string {
  const i = item(id);
  if (!i) return "Changed";
  const place = [i.room && `Room ${i.room}`, i.seat && `seat ${i.seat}`].filter(Boolean).join(", ");
  switch (kind) {
    case "new":
      return i.at ? `New, due ${dayName(i.at.day)}` : "New";
    case "moved":
      return i.at ? `Now ${full(i.at)}` : "The date is gone";
    case "needs":
      return "Needs a date from you";
    case "two":
      return "Two dates found";
    case "clash":
      return i.clash[0] ? `${i.clash[0].from} now says ${full(i.clash[0].when)}` : "The date changed";
    case "differs":
      return i.differs[0] ? `${i.differs[0].from} now says ${i.differs[0].what} ${i.differs[0].value}` : "The room or seat changed";
    case "place":
      return place || "The room or seat changed";
  }
}

/** Says whether everything went as it should. */
export async function checkAll(how: How = {}): Promise<boolean> {
  if (state.running) {
    if (!how.quiet) openBook();
    return false;
  }
  state.running = true;
  const { quiet, pretend, only } = how,
    crowdmark = !!app.saved.crowdmark,
    before = [...status.childNodes];
  const say = (text: string) => put(status, html`${text}`);
  const pause = (ms: number) => (quiet ? Promise.resolve() : wait(ms));
  button.classList.add("busy");
  button.textContent = "Checking";
  if (only !== undefined || how.missing) {
    reading.again = only ?? "";
    draw();
  }

  const reports = new Map<string, CourseReport>(),
    rest = new Map<Part, boolean>();
  let listed: Extract<Step, { step: "listed" }> | undefined,
    over = false,
    wake = () => {};
  /** Waits for news from the check, until there is some or it is over. */
  const until = async (there: () => boolean) => {
    while (!there() && !over)
      await new Promise<void>((r) => {
        wake = r;
      });
  };
  const hear = (s: Step) => {
    if (s.step === "listed") listed = s;
    else if (s.step === "course") reports.set(s.report.course, s.report);
    else rest.set(s.part, s.ok);
    wake();
  };
  let stop = () => {},
    result: Checked | undefined;
  root = how.setup ? "#setup .getting" : ".checking";
  if (!how.setup) put(book, GETTING);
  try {
    if (!quiet && !pretend && !how.signedIn) {
      const names = sites(crowdmark);
      put(leaf(), html`<h2>Signing in</h2>${steps(names)}`);
      openBook();
      say("Signing in");
      const help = () => $(`${root} .leaf:not(.leaving) .help`),
        nth = (s: SiteName) => names.indexOf(s);
      const ok = await signInAll(crowdmark, {
        start: (s) => lineAt(nth(s))?.classList.add("going"),
        waiting: (s) => {
          put(
            help(),
            html`<p>${TODO[s].todo}</p><div class="acts"><button class="check" data-window>Show the window</button><button class="plain" data-skip>${TODO[s].skip}</button></div>`,
          );
          if (!book.matches(":popover-open")) openBook();
          const hint = setTimeout(
            () =>
              put(
                help(),
                html`<p>${DUO_HINT}</p><div class="acts"><button class="check" data-window>Show the window</button><button class="plain" data-skip>${TODO[s].skip}</button></div>`,
              ),
            DUO_HINT_AFTER,
          );
          return () => {
            clearTimeout(hint);
            if (help()) put(help(), html``);
          };
        },
        done: (s, good) => {
          mark(nth(s), good, good ? "" : "Skipped");
          return pause(120);
        },
      });
      if (!ok) {
        page(
          html`<h2>Not signed in</h2><p>Nothing was checked, and nothing changed.</p><div class="acts"><button class="check" data-again>Try again</button></div>`,
          " end",
        );
        idle(true);
        return false;
      }
      page(html`<h2>Your classes</h2>${steps(["LEARN", "Outline"])}`);
    } else {
      put(leaf(), html`<h2>Your classes</h2>${steps(["LEARN", "Outline"])}`);
      if (!quiet) openBook();
    }

    let failed: Failure | undefined;
    const work = pretend
      ? (async () => {
          await wait(500);
          hear({ step: "listed", courses: app.saved.courses, crowdmark, failed: [] });
          for (const course of app.saved.courses)
            hear({ step: "course", report: { course, on_learn: "Open", found: 0, outline: "NoDates", mentions: [], problems: [] } });
          hear({ step: "rest", part: "Odyssey", ok: true });
        })()
      : (async () => {
          stop = await listen<Step>("progress", ({ payload }) => hear(payload));
          result = await invoke<Checked>("check", { missing: !!how.missing, only: only ?? null });
        })();
    void work
      .catch((e: Failure) => {
        failed = e;
      })
      .then(() => {
        over = true;
        wake();
      });

    say("Finding your classes");
    lineAt(0)?.classList.add("going");
    lineAt(1)?.classList.add("going");
    await until(() => !!listed);
    const { courses, failed: silent } = listed ?? { courses: [], failed: [] };
    mark(0, !failed);
    mark(1, !failed && !silent.some((p) => siteOf(p) === "Outline"));
    if (!failed) {
      put(
        $(`${root} .read`),
        html`${courses.map((c) => html`<span class="course${colour(c)}" data-read="${c}">${c}</span>`)}${how.setup && html`<span class="course" data-read="">Exams and seats</span>`}`,
      );
      await pause(300);
    }
    for (const course of failed ? [] : courses) {
      const names = sites(!!listed?.crowdmark).filter((s) => s !== "Odyssey");
      say(`Reading ${course}`);
      page(
        html`<h2${course.length > 12 ? html` class="long"` : ""}>${course}</h2>${how.setup && html`<p class="title">${how.setup.get(course) ?? ""}</p>`}${steps(names)}`,
        colour(course),
      );
      reads(course);
      await pause(260);
      lineAt(0)?.classList.add("going");
      await until(() => reports.has(course));
      const report = reports.get(course);
      if (failed || !report) break;
      for (const [n, r] of siteResults(report, !!listed?.crowdmark).entries()) {
        lineAt(n)?.classList.add("going");
        await pause(130);
        mark(n, r.ok, r.note);
      }
      $(`${root} ${by("read", course)}`)?.classList.add("done");
      await pause(180);
    }
    if (!failed && !only) {
      say("Reading Odyssey");
      page(html`<h2${how.setup ? html` class="long"` : ""}>Exams and seats</h2>${steps(["Odyssey"])}`);
      reads("");
      lineAt(0)?.classList.add("going");
      await until(() => rest.has("Odyssey"));
      mark(0, rest.get("Odyssey") ?? !failed);
      await pause(260);
    }
    await until(() => over);
    if (failed) throw failed;

    if (pretend) {
      page(html`<h2>Nothing changed</h2>`, " end");
      status.replaceChildren(...before);
      return true;
    }
    const { news, first, newer } = result!;
    app.newer = newer;
    // Anything she changed meanwhile is in there too.
    const fresh = await next(() => invoke<typeof app.saved>("saved"));
    if (fresh) {
      if (occupied()) app.incoming = fresh;
      else take(fresh);
    }
    reading.again = undefined;
    if (!app.incoming) {
      draw();
      if (!first && !quiet) move("#attention .notice", { opacity: 0 });
    }
    ending(news, first, !!how.setup);
    return true;
  } catch (error) {
    const f = error as Failure;
    if (f.reason === "DifferentStudent" && !quiet) {
      book.hidePopover();
      idle(true);
      state.different(f.detail);
      return false;
    }
    if (f.reason === "NoSemester") {
      if (book.matches(":popover-open")) book.hidePopover();
      state.noSemester();
      return false;
    }
    const text =
      f.reason === "Problem" ? (f.detail === "SignedOut" ? "Sign in again to look for changes." : why(f.detail, "LEARN")) : refused(f);
    page(
      html`<h2>Couldn't check</h2><p>${text}</p><p>Everything you have is still here.</p><div class="acts"><button class="check" data-again>${f.reason === "Problem" && f.detail === "SignedOut" ? "Sign in" : "Try again"}</button></div>`,
      " end",
    );
    idle(true);
    return false;
  } finally {
    stop();
    state.running = false;
    reading.again = undefined;
    button.classList.remove("busy");
    button.textContent = "Check for changes";
    if (!pretend) {
      if (!occupied() && !document.body.classList.contains("setup")) draw();
      state.finished();
    }
  }
}

function ending(news: News[], first: boolean, setup = false) {
  const { reports, problems, unread, toured } = app.incoming ?? app.saved,
    gap = gaps(reports, problems, unread);
  const title = first
    ? `${count(app.saved.entries.filter((e) => !e.need).length, "deadline")} found`
    : news.length
      ? count(news.length, "change")
      : "Nothing changed";
  const asking = app.items.filter((i) => question(i) === "date" && !i.need!.later).length;
  if (!setup)
    page(
      html`<h2>${title}</h2>
    ${
      first
        ? asking > 0 && html`<p>${asking === 1 ? "One thing needs" : `${asking} things need`} a date from you.</p>`
        : news.length > 0 &&
          html`<div class="found">${news.map((n) => {
            const i = item(n.id);
            return i && html`<button data-news="${n.id}">${tag(i.course)}<b>${nameOf(i)}</b><small>${told(n)}</small></button>`;
          })}</div>`
    }
    ${gap.slice(0, 3).map((g) => html`<p>${g.course && tag(g.course)} ${g.text.split(". ")[0].replace(/\.$/, "")}</p>`)}
    ${(gap.length > 0 || !toured) && html`<div class="acts">${!toured && html`<button class="check" data-tour>Show me around</button>`}${gap.length > 0 && html`<button class="plain" data-gaps>See what to do</button>`}</div>`}`,
      " end",
    );
  if (gap.length) put(status, html`<button class="link">Something may be missing</button>`);
  else if (news.length && !first) put(status, html`<button class="link">${title}</button>`);
  else idle();
}

button.onclick = () =>
  app.practice && !state.running
    ? void checkAll({ pretend: true })
    : state.running
      ? openBook()
      : app.saved.last_checked
        ? void checkAll()
        : state.first();
status.onclick = ({ target }) => {
  if ((target as HTMLElement).closest("button")) openBook();
};
document.addEventListener("click", ({ target }) => {
  const d = (target as HTMLElement).closest<HTMLElement>(":is(.checking, .getting) button")?.dataset;
  if (!d) return;
  if ("window" in d) void showWindow();
  else if ("skip" in d) void cancelWindow();
});
book.addEventListener("click", ({ target }) => {
  const d = (target as HTMLElement).closest("button")?.dataset;
  if (!d) return;
  if ("again" in d) {
    book.hidePopover();
    if (app.saved.last_checked) void checkAll();
    else state.first();
  } else if ("gaps" in d) {
    book.hidePopover();
    app.at = "gaps";
    open("attention");
    draw();
    $("#gaps")?.scrollIntoView({ block: "nearest" });
  } else if (d.news) {
    book.hidePopover();
    visit(d.news);
  }
});
document.addEventListener("click", ({ target }) => {
  const course = (target as HTMLElement).closest<HTMLElement>("#planner [data-retry]")?.dataset.retry;
  if (course !== undefined) void checkAll(course ? { only: course } : {});
});
