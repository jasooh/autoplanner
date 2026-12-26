import { invoke } from "@tauri-apps/api/core";
import { html, put } from "./html.ts";
import { checkAll, idle, state } from "./checking.ts";
import { line } from "./adding.ts";
import { $ } from "./motion.ts";
import type { Saved } from "./plan.ts";
import { draw, occupied } from "./planner.ts";
import { change, fresh, planner, welcome } from "./setup.ts";
import { app, take, tick } from "./state.ts";
import { begin, touring } from "./tutorial.ts";
import { band, site, upcoming } from "./views.ts";
import { refused, type Failure } from "./words.ts";
import { titleBar } from "./window.ts";

const inPlanner = () => !document.body.classList.contains("setup");
titleBar();
put($(".sites"), html`${(["LEARN", "Odyssey", "Crowdmark"] as const).map(site)}`);
document.addEventListener("click", ({ target }) => {
  if ((target as HTMLElement).closest("[data-change]") && !touring() && !state.running) void change();
});

/** Shows her around, the first time there is something to show. */
let touched = 0;
for (const kind of ["pointerdown", "keydown"])
  addEventListener(
    kind,
    () => {
      touched++;
    },
    true,
  );
const greet = () => {
  const then = touched;
  setTimeout(() => {
    // Not while she is doing something. It waits for the next time.
    if (
      then === touched &&
      app.tab === "list" &&
      inPlanner() &&
      !app.saved.toured &&
      app.saved.entries.length &&
      !state.running &&
      !occupied() &&
      !line.open &&
      !$(".picker:popover-open")
    )
      void begin();
  }, 500);
};
$(".checking").addEventListener("toggle", (e) => {
  if ((e as ToggleEvent).newState === "closed") greet();
});
state.finished = greet;

// The day goes on while the window is open.
let tried = Date.now();
setInterval(() => {
  if (!app.saved || !inPlanner()) return;
  const minute = app.now.minute,
    more = tick();
  if (more && !occupied()) draw();
  else if (minute !== app.now.minute) {
    put($(".now"), band());
    put($(".next"), upcoming());
  }
  if (minute !== app.now.minute && !state.running && more) idle();
  // Look for changes once a day, and again an hour later if that didn't work.
  if (!fresh() && !state.running && !app.practice && Date.now() - tried > 60 * 60 * 1000) {
    tried = Date.now();
    void checkAll({ quiet: true });
  }
}, 15_000);

async function start() {
  try {
    take(await invoke<Saved>("saved"));
  } catch (error) {
    put(
      $("#setup .step"),
      html`<h1>Your planner couldn't be opened</h1><p class="wrong">${refused(error as Failure)}</p><div class="acts"><button class="check">Try again</button></div>`,
    );
    $("#setup .check").onclick = start;
    return;
  }
  if (!app.saved.semester) return welcome();
  planner();
  if (fresh()) greet();
  else void checkAll({ quiet: true });
}
void start();
