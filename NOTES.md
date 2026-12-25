# Notes

## Status

Work is on the branch `claude/deadline-poc`. The app signs in to LEARN, outline.uwaterloo.ca, Crowdmark and Odyssey, asks once whether the semester and classes are right, then collects, saves and shows the deadlines. It has the Planner design from `drafts/`, described in [DESIGN.md](DESIGN.md) and [PRODUCT.md](PRODUCT.md). How sign-in works is in [docs/learn-flow.md](docs/learn-flow.md).

**Passed**

- 239 Rust tests, 3 more that need private files.
- 135 frontend tests. Most open the built pages in Chromium, with the app's real security rules, and click through them against the real Rust code and a real SQLite file. Only the sites and the sign-in windows are made up.
- A random test: 1,160 made-up semesters of 25 steps each, with sites changing dates or failing while extensions are asked for, approved, refused and undone. After every step it checks that her date is never lost, that every new date is announced, and that Undo restores everything. Two faults put into the code on purpose were both caught.
- A whole made-up term with five first-year planning classes, from signing in to June: extensions, changed dates, sites that disagree or fail. The list, the calendar and Needs attention are compared with the database along the way.
- A random user on the built pages (`test/monkey.test.ts`): clicks, typing, resizing, sites changing and days passing. After each step nothing may be cut off, covered or outside the window, and the pages must match the database.
- Every page and pop-up at ten window sizes, with the scrollbar Windows shows, which takes room from the page.
- The whole app on Linux: it opens saved deadlines, takes an extension, and still has it after a restart. With no saved data, it shows the first page.
- The Windows installer builds on Linux. It has not been installed or run.
- Earlier, on the owner's Mac, as reported by the owner: signing in, and fetching from LEARN, Outline and Odyssey.

**Untested**

- The new design on a Mac or on Windows, including the window buttons in the top line.
- The new design with a real account.
- Weekly classes read from a real outline's Class Schedule. The reader was tested on made-up tables only.
- Winter 2027 pages from the real sites.

No Waterloo or Crowdmark site was contacted.

## Run the tests

```bash
npm test
```

```bash
(cd src-tauri && cargo test)
```

The first builds the pages and runs the frontend tests. It needs Playwright's Chromium once: `npx playwright install chromium`. The second runs the Rust tests. To run more random semesters, set `AUTOPLANNER_RUNS=300`. When one fails, it prints a seed; `AUTOPLANNER_SEED=926` repeats only that one. The random user takes `AUTOPLANNER_SEED`, `AUTOPLANNER_RUNS` and `AUTOPLANNER_STEPS` the same way.

## How dates and extensions work

The rules are in `src-tauri/src/own.rs` and, for what is shown, `src/plan.ts`.

- **What is dated already isn't asked about.** `src-tauri/src/noted.rs` compares what has no date, and unclear lines of an outline, with what has one in the same class. A line needs the same work on the same days, and the same time if it gives one. An item needs the same name and number. A step such as "Project 1: Proposal" is never taken for "Project 1". Nothing is thrown away: it stays under "already on your calendar".
- **Her date stays until she says otherwise.** If a site publishes another date later, both are shown, it is in Needs attention, and on the earlier of the two days the top of the window says it may be due.
- **Two sites, two dates: the earlier one counts** until she picks one.
- **Nothing is past until every date it might have is past.**
- **An extension she only asked for changes no date.** The old deadline still counts until she marks it approved.
- **A change is refused if the item changed since she saw it**, for example when a check finishes while she is choosing. The page refreshes and says so.
- **Setting a date equal to the only published one means "follow the site"**, so later moves are followed.
- **Done is hers alone.** No check ticks or unticks anything, and a moved date is still told. If done work joins something that was still to do, or turns out to be a test, it shows as not done, so that nothing left to do is hidden. LEARN's own "submitted" is not read.
- **Once her new date ends a question, all that the sites say then counts as seen.** Before, a date from an earlier question could come back later without her being told.
- **Finals come from Odyssey, not from the Registrar's page.** The Final Examination Schedule needs a sign-in and gives sections, not her seat. Waterloo says that Odyssey includes every final on it, with room and seat (uwaterloo.ca/odyssey/current-students). So a check finds them once Odyssey has them, and the undated "Final" of an outline gets that date. Cost if wrong: a final that Odyssey lacks stays in Needs attention until she gives it a date.
- **Her categories are kept by number** (`src-tauri/src/category.rs`), so renaming one, or a class with the same name, never mixes entries up. They stay from one semester to the next; what is in them belongs to its semester. No check touches them.
- **Work that a site stops listing stays.** It could be a failed page. Cost: cancelled work has to be deleted by hand.

## Test it on Windows

The installer can be built on Linux:

```bash
npx tauri build --target x86_64-pc-windows-gnu --bundles nsis
```

This needs `nsis`, `gcc-mingw-w64-x86-64` and the Rust target `x86_64-pc-windows-gnu`. The installer is not signed, so Windows SmartScreen warns about it. Steps 5 to 10 below are the same on Windows. Nothing has been run on Windows yet.

## Test it on your Mac

1. Install the tools if you don't have them. Node must be 22.12 or newer.

   ```bash
   xcode-select --install
   ```

   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

2. Open a new terminal, then get the code.

   ```bash
   git clone -b claude/deadline-poc https://github.com/jasooh/autoplanner.git
   ```

   ```bash
   cd autoplanner && npm install
   ```

3. Check that the tests pass on a Mac. Expect 239 passed and 3 ignored.

   ```bash
   (cd src-tauri && cargo test)
   ```

4. Start the app. The first build takes a few minutes.

   ```bash
   npm run tauri dev
   ```

5. Press **Get my deadlines**, sign in and approve Duo. **Pass:** the window closes by itself when your LEARN home page loads.
6. The outline site opens next. **Pass:** it signs in with little or no typing and closes by itself. On the Crowdmark page, press **Sign in with LEARN**. **Pass:** that window closes by itself too. Odyssey is last. **Pass:** it closes by itself, and your exams show a room and seat.
7. The last page asks if these are your courses. **Pass:** it names the term at the top of outline.uwaterloo.ca and your courses. Press **Yes, get my deadlines**, then compare the list with LEARN and Crowdmark for two courses. Look for missing items, wrong times, duplicates and odd course names.
8. Quit with Cmd+Q and run step 4 again. The saved list should appear at once. Note whether it checks by itself or asks you to sign in.
9. Open any deadline, press **Extension**, choose **+2 days** and **It's approved**. Quit, open the app again and press **Check for changes**. **Pass:** the new date is still there, with the old one beside it.
10. Open **Calendar**, week view. **Pass:** your classes show at the right times and rooms. Your section was asked for after the first check. If it still says "Pick your sections", click that.

If something fails, write down the exact sentence on screen:

| What you see | Likely cause |
|---|---|
| The window stays open on your LEARN or Crowdmark home page | The session cookies did not carry over. See `cookies_for` in `src-tauri/src/session.rs` |
| "LEARN won't share your deadlines with this app" | Both ways of asking failed. Copy the `[check]` lines from the terminal: they show which request was refused. They hold addresses, status codes and cookie names, never cookie values or page contents |
| "sent something this app couldn't read" | LEARN or Crowdmark answers in a different shape than expected |
| "Crowdmark wasn't checked" | Skipped, signed out, or its private data format changed |
| "Course outlines weren't checked" | The same, for the outline site |
| A course is under "Other LEARN pages" instead of its semester | LEARN names no semester for it. See `Term::find` in `src-tauri/src/term.rs` |

---

Below are the decisions made while building, each with its reason and, where it matters, the cost if wrong.

## Setup

- **Branch `claude/deadline-poc`.** The repo was empty, so there was no `main` to branch from.
- **Tauri 2, pinned to major version 2.** Version 3 is alpha only, and the plan says 2.
- **Bundle target is `.app` only.** Simplest for a proof of concept. A DMG can come later.
- **Logo.** A page with a bookmark, drawn in `src-tauri/icons/logo.svg`. The other icons are made from it with `npx tauri icon`; the Mac one has a margin around it (824 of 1024).
- **Installer.** Its words for Isabella are in `src-tauri/installer/isabella.nsh`, its pictures beside it at twice the size Windows asks for. The small "Made for Isabella" line is `copyright` in `tauri.conf.json`.
- **Window size.** `tauri.windows.conf.json` and `tauri.macos.conf.json` replace the shared list of windows, so sizes have to be changed in all three. A test compares them.
- **Only what is under the top line scrolls** (`#scroll`). When the whole page did, the scrollbar on Windows pushed the close button out of the corner and moved everything 15px between a long page and a short one.
- **Pop-ups follow what they belong to** when the window changes size, and always stay inside it.

## Task 4: combine and save

- **Punctuation becomes a space when matching titles.** Plainly deleting it would make "Quiz 1.0" equal "Quiz 10". Short names are written out, so "A3", "A-03" and "Asn#3" all match "Assignment 3".
- **A title repeated within one source is never combined.** With two "Reflection" dropboxes there is no telling which one the outline means, so all of them stay separate.
- **A day agrees with any time on that day in Toronto.** Outlines give days and LEARN gives times. Without this, nearly every item would be a conflict. The timed date is kept.
- **Only one second date is kept**, as the plan says. If three sources give three dates, the third is dropped, but the item is still marked as a conflict.
- **`source` on a combined item is the source that supplied the date**, so it can be the outline when LEARN has no date.
- **If one source fails, its saved date and weight are kept.** The outline alone cannot "move" a LEARN date; it creates a conflict instead.
- **A settled conflict, or a day that gains a time, is reported as `Moved`.** The plan has no separate kind for these.
- **Deadlines removed from LEARN are not reported or deleted.** They look the same as a failed check. Cost: cancelled work stays in the list.
- **For Task 6: pass unchanged items to `save` too.** `diff` does not report a new weight or title, but `save` stores it.

## Task 5: calendar feed

- **Keychain storage was not written.** It needs a Mac to check. `feed_deadlines` takes the link as an argument and nothing stores it yet.
- **The feed layout is a guess until you try a real one.** I assumed the course is in `LOCATION`, the due time is `DTSTART`, and titles end in " - Due" (which is removed so they match the dropbox title). Cost if wrong: duplicate items or odd course names, not wrong dates, unless `DTSTART` is not the due time. Check that one first.
- **"Availability Ends" is a closing date, not a due date.** Opening times are left out. Other events stay in with their full title.
- **A time with no time zone, or an unknown one, becomes "date needed"**, following the "never guess" rule.
- **A partly unreadable calendar is an error**, not a shorter list.
- **Repeating events show their first date only.** Due dates should not repeat.

## Task 1: log in

- **Cookies are read through the main window.** Windows share one cookie store, so it works after the login window is closed.
- **The web view itself keeps cookies on disk**, like a browser does. The app never writes them, but this is what lets a login survive a restart. If you want nothing on disk, both windows need to be private ones, and you would log in on every launch.
- **Cookies go only to the exact same site and port**, and redirects to other sites are not followed. An expired session therefore shows up as an error.
- **New cookies from LEARN are ignored** by the borrowed session. Cost: if LEARN renews sessions that way, a long check could expire early.
- **Only the sign-in window can say LEARN blocks the app.** The app used to decide this from `/d2l/home` loading, but LEARN may answer a signed-out visit there with status 200. That could show "You're signed in, but..." to someone who wasn't. Now it says so only after four refusals while the window stays on the home page.
- **Two ways to ask for data** (`access.rs`). The app first borrows the session's cookies. If LEARN refuses, it hides the signed-in window instead of closing it and has that page make the same GET requests. A Waterloo browser extension gets its data this way. Scripts run only on LEARN's or Crowdmark's own pages, never on Waterloo's sign-in page. Untested on a Mac.
- **Playwright was not used.** It would drive a second browser that has to be shipped with the app. The window does the same job with the web view the app already has.
- **The app's commands are listed in `build.rs`** and granted only to the main window.

## Signing in and checking

Differences from the design are listed in section 11 of docs/learn-flow.md.

- **All window cookies are read, then filtered** to what a browser would send to that site. On a Mac, `cookies_for_url` leaves out cookies set for the whole of `uwaterloo.ca`.
- **Seconds are ignored when comparing dates**, because one site may say 11:59:00 and another 11:59:59.
- **If the calendar shows both a due date and a closing date for a quiz**, they are one item.
- **Deadlines that disappear from LEARN are still kept**, as in Task 4.

## Task 3: course outlines

- **Written in Rust with `scraper`, not Python with Scrapling.** The plan allows this. It avoids bundling Python into the Mac app.
- **Outlines are fetched after signing in, and nothing is uploaded.** The list comes from `/viewer/api/search/?q=`, the request behind "My Enrolled Courses" on the site. It is undocumented. Several student tools use it, such as [waterloo-learn-mcp](https://github.com/petersenmatthew/waterloo-learn-mcp) and [WatDesk](https://github.com/Jelly-RayTian/WatDesk). Cost if it changes: outlines stop, LEARN keeps working.
- **"My Enrolled Courses" can be empty for a signed-in student.** It was for the owner, and then no outline was read. So if a course is not in that list, the app searches the site for its code and takes the outline for that semester. If sections have different outlines, nothing says which one is the student's, so none is read and the app says so.
- **An empty course list doesn't prove a sign-in to the outline site.** The site's front page must also offer "Log Out". Before this, the app could close the sign-in window too early, find outlines by searching and then fail to open them. This is the likely cause of the owner's "the course outline couldn't be checked", not a confirmed one. The message now gives the reason.
- **An outline from another semester is refused**, even if the site's list says it belongs.
- **The year comes from the term** ("Fall 2026"), and only for months in that term. If the weekday doesn't match the date, the date is not used.
- **A date is used only if the whole line is understood.** "Week of Oct 5" or "Nov 16-27" keeps the outline's words and no date.
- **A clear day with an unclear time**, such as "Oct 6 at 7:00", becomes a day without a time, and the outline's words are shown.
- **One row can give several deadlines.** "A01" in the row "Assignments #1-5" becomes "Assignment 1". The row's weight is shown as shared.
- **"Throughout term" rows, such as participation, are left out.** They are not deadlines.
- **Rows with joined cells give no date**, because the columns can't be trusted.
- **Dates are looked for in the whole outline**, not only the marks table, because many instructors leave its date column empty. Also read: tables with a "due" or "deadline" column, lines such as "Assignment #1 due Sunday Sept 20", sentences such as "due by the end of September 24", and tests marked [TST] in the class schedule.
- **Class plans are read row by row.** "Assignment 1 due" or "Midterm 1" in a row about one day gets that day. In a row about a week it gets no date, only the row's words. "Midterm review" and "Assignment 2 released" are not deadlines.
- **A test from the class schedule is its own item**, "Test in the class schedule". The outline doesn't say which test it is. It is left out if a test is already listed on that day.
- **No AI reads the outlines.** The owner ruled it out. Rules can't cover every way of writing, so the promise is different: anything that looks like a deadline and was not understood is shown as it is, under "Might be a deadline". That includes "week 8", "every Friday" and "9/25", which never become a date. Showing a line too many is better than hiding a deadline.
- **An item that was only in an outline is removed** once the outline is read again without it.
- **Checked by eye on 11 real outlines.** One is the owner's, and the rest were published by other student projects. To try more, save them in `fixtures/private/` and run `cargo test real_outline -- --ignored --nocapture` in `src-tauri`.
- **Debug report.** With `npm run tauri dev`, the list of deadlines has **Debug > Debug outlines** at the bottom. It reads the semester's outlines again and opens a page that shows which outlines were found, how each table was read and what happened to every line. The report and the outline pages are saved in `fixtures/private/outline-debug/`. They hold instructors' names, so don't commit them. The finished app has no such button, and its command refuses to run. `cargo test real_left_out -- --ignored --nocapture` prints only the dated lines that were left out.

## Dates the student adds

- **Items without a date, and outline lines the app couldn't read, get date buttons.** The dates come from the outline's own words. A week such as "Oct 5-9" offers its weekdays. Nothing is filled in until the student presses one. A time is offered only if the line gives one clear time.
- **These dates are kept apart from the collected ones** (`own.rs`, setting `own <term>`), so a check can't change or remove them. If an official date is published later, that one is shown, with a note of what the student had.
- **Unclear lines are saved**, so they are still there after a restart. A line with several dates stays until each is used or the line is hidden.
- **Hiding applies only while there is no date.** If one is published, the item comes back.
- **An item takes one date.** If one item stands for several deadlines, add the others with **+ Add**.

## Semesters

- **The outline site's courses come first, and LEARN fills the gaps.** The owner asked for both. A course that the outline site doesn't list is added from LEARN, then from Crowdmark, ticked, and marked "added from LEARN" or "added from Crowdmark". If the outline site lists nothing or can't be read, the courses are LEARN's and Crowdmark's.
- **Pages without a semester** are ticked only if their name has a course code and they are open. Clubs and co-op pages are not.
- **A Crowdmark course's semester** comes from its name ("CS 246 (Fall 2026)"), then its ID, then its latest due date. With none of these it is listed under "Other courses and pages", unticked.
- **The first run is one page per site.** The opening page says "No terms recorded yet" and has one button. LEARN, course outlines, Crowdmark and Odyssey follow, each with one instruction, and each page moves on by itself. The app is for someone who isn't technical and has trouble keeping track of deadlines, so it should need as few clicks as possible.
- **The app picks the term and courses, and asks only whether they are right.** "No, change them" opens the full list. Cost: one click, but a wrong term would hide real deadlines.
- **Crowdmark is included without asking.** It can be skipped on its page or turned off in Settings.
- **The app asks once and remembers.** "Change semester or courses" asks again. If a later semester appears, the list says so but does not switch by itself.
- **The semester at the top of the outline site is picked first.** Without its list, it is the newest one in Crowdmark that isn't over, then the newest one anywhere. LEARN comes last because it lists courses long before they start.
- **A LEARN course's semester comes from its name** ("CS 136 - Winter 2027") or the number in its code (1271). Pages with neither are listed under "Other LEARN pages".
- **Each semester is saved separately**, so a retaken course doesn't mix with the first try, and switching back loses nothing.
- **Deadlines saved before this change** can't be sorted by semester. They stay in the file but are no longer shown once a semester is chosen.
- **Crowdmark work with no semester in its name** is kept only if it is due within the chosen semester or has no date.
- **Courses that are not open in LEARN yet are not asked about.** Their outline is still read, and the opening date is shown.

### What is saved, and when it is read again

- **Saved per semester:** deadlines, unclear outline lines, the student's own dates, and which courses were read without a problem. The course list of every semester is saved too. Pages, cookies and passwords are not.
- **"Change semester or courses" opens from the saved list**, without signing in. "Read the course list again" updates it, and so does every check.
- **After a change, only ticked courses that aren't saved are read.** Unticked ones are hidden and come back at once. A course with a problem is tried again the next time.
- **Everything is read again** by "Check for changes", when the app starts, and when a semester was last checked more than a day ago.
- **A course list without the outline site's courses doesn't replace one that has them.**
- **Another student's sign-in clears all of it**, after asking.

### Odyssey

- **Odyssey is trusted most** for dates, because it is the university's own schedule. If LEARN or the outline gives another day, both are shown.
- **An exam is joined with an item of another name** ("Final" with "Final examination") if the kind and number match, or if it is the same kind of test on the same day. It takes the exam's name. If two items could match, none is joined.
- **Odyssey's page lists its own semester.** Only rows within the chosen semester are kept. A row without a date counts as the newest semester listed.
- **An exam taken off Odyssey stays in the list**, like anything else that LEARN or Crowdmark removes.
