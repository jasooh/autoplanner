# Notes

## Status

Work is on the branch `claude/deadline-poc`. Done: project setup, Task 4 and the parts of Tasks 1 and 5 that need no Mac or real login. Tasks 2, 3 and 6 are not started.

**Passed**

- 37 Rust tests (`cd src-tauri && cargo test`) and the TypeScript build. All data is made up and all servers are local.
- A one-off run of the real app on Linux against a fake local LEARN page. The login window opened, its session cookie reached `whoami`, and the page was refused when it tried to call the app. The printed name was not checked by eye. This run is not part of the test suite.

**Untested**

- Anything on a Mac, including the build and Mac cookie handling.
- The real login, Duo, `whoami` on the real LEARN, and how long a session lasts.
- A real calendar feed. The made-up data follows my guess at its layout (see Task 5 below).
- A release build.

**Skipped on purpose:** Keychain storage for the feed link, and every "Pass" step that needs your account.

No Waterloo site was contacted.

## Test the login on your Mac

First, from the plan: read Waterloo's guidelines on automated access. If they prohibit it, stop here and use the calendar feed.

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

3. Check that the tests pass on a Mac. Expect 37 passed.

   ```bash
   (cd src-tauri && cargo test)
   ```

4. Start the app. The first build takes a few minutes.

   ```bash
   npm run tauri dev
   ```

5. Press **Who am I** before logging in. Expect a line starting with `FAILED`.
6. Press **Log in**. Sign in and approve Duo in the new window. Wait for your LEARN home page.
7. Press **Who am I** in the first window. **Pass:** `Logged in as <your name>`.
8. Close the login window and press **Who am I** again. It should still work.
9. Quit with Cmd+Q, run step 4 again and press **Who am I** without logging in. Write down whether it works, then try again later to see how long the session lasts.

If step 7 fails, the message says what to do:

| Message contains | Meaning | Next |
|---|---|---|
| `only the API is blocked` | The login works | Continue with Task 2's fallback |
| `you are not logged in` or `not logged in yet` | The cookies did not carry over | See below |
| `/d2l/api/versions/` | LEARN refused or changed the first request | Note the status code |

For "not logged in", check that the login window really shows your home page. If it does, the likely cause is that `cookies_for_url` on a Mac only returns cookies set for exactly `learn.uwaterloo.ca`, not for all of `uwaterloo.ca`. Try `window.cookies()` filtered by domain in `src-tauri/src/session.rs` before moving to Electron.

---

Below are the decisions made while building overnight, each with its reason and, where it matters, the cost if wrong.

## Setup

- **Branch `claude/deadline-poc`.** The repo was empty, so there was no `main` to branch from.
- **Tauri 2, pinned to major version 2.** Version 3 is alpha only, and the plan says 2.
- **Bundle target is `.app` only.** Simplest for a proof of concept. A DMG can come later.
- **Placeholder icon.** Tauri needs one to build.

## Task 4: combine and save

- **Punctuation becomes a space when matching titles.** Plainly deleting it would make "Quiz 1.0" equal "Quiz 10". Cost: "A-3" and "A3" stay as two items.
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
- **Other events stay in, with their full title**, such as "Quiz 1 - Availability Ends". Nothing is dropped silently.
- **A time with no time zone, or an unknown one, becomes "date needed"**, following the "never guess" rule.
- **A partly unreadable calendar is an error**, not a shorter list.
- **Repeating events show their first date only.** Due dates should not repeat.

## Task 1: log in

- **Cookies are read through the main window.** Windows share one cookie store, so it works after the login window is closed.
- **The web view itself keeps cookies on disk**, like a browser does. The app never writes them, but this is what lets a login survive a restart. If you want nothing on disk, both windows need to be private ones, and you would log in on every launch.
- **Cookies go only to the exact same site and port**, and redirects to other sites are not followed. An expired session therefore shows up as an error.
- **New cookies from LEARN are ignored** by the borrowed session. Cost: if LEARN renews sessions that way, a long check could expire early.
- **When `whoami` fails, the app also tries `/d2l/home`**, because the plan uses that to tell a blocked API from a failed login.
- **The app's commands are listed in `build.rs`** and granted only to the main window.
