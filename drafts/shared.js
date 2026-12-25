// The top line and the strip for comparing the new drafts.
import { days, near, weekday } from "./demo.js";
export const $ = (s) => document.querySelector(s);
/** "tonight", "tomorrow" or "on Friday". */
export const when = (i) => ["tonight", "tomorrow"][days(i.day)] ?? `on ${weekday(i.day)}`;
export const starts = (i) => i.time.split(" to ")[0];
export const left = (i) => ["Today", "Tomorrow"][days(i.day)] ?? `In ${days(i.day)} days`;
export const missing = "EARTH 121: LEARN couldn't be read this time, so newer assignments may be missing. Try “Check for changes” later.";
export { near };

export function frame(current) {
  $(".top").innerHTML = `<strong class="term">Fall 2026</strong><button class="link">Change semester or courses</button>
    <span role="status">Last checked today at 8:40 a.m.</span><button class="check">Check for changes</button>`;
  const check = $(".check"), status = $(".top [role=status]");
  check.onclick = () => {
    check.disabled = true; status.textContent = "Checking...";
    setTimeout(() => { check.disabled = false; status.textContent = "Checked just now. Nothing changed."; }, 1400);
  };
  const names = [["book", "Open book"], ["stack", "Book stack"], ["bakery", "Bakery"], ["night", "Night sky"], ["tickets", "Tickets"]];
  document.body.insertAdjacentHTML("beforeend", `<nav class="drafts" aria-label="Drafts"><span>Drafts with invented data:</span>${
    names.map(([f, n]) => `<a href="${f}.html"${f === current ? ' aria-current="page"' : ""}>${n}</a>`).join("")}</nav>`);
}
