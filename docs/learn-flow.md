# LEARN login and fetch flow

Status: **proposal, not approved, nothing built.** Goal: a student who isn't technical presses one button, signs in the way they always do, and sees every deadline LEARN knows about. They are never shown an empty list that is really an error.

No Waterloo page was opened for this research. Facts about Waterloo's own pages come from search results. Brightspace request details were checked against [D2L's developer docs](https://docs.valence.desire2learn.com/). Real-world behaviour comes from reading the code of open-source tools. Anything marked **[check]** needs one real login to confirm.

## 1. What others do

| Tool | How it connects | Lesson |
|---|---|---|
| [MySemester](https://github.com/mijnap1/mysemester) (UofT) | Student pastes their Quercus calendar link | Simple and stable, but shows only what is in the calendar |
| [CSC207 course tracker](https://github.com/vitali-undex/CSC207_team-project) (UofT) | Student pastes a Quercus personal access token | Quercus is Canvas, which has these tokens. LEARN has none for students, so this route can't be copied |
| [LEARN Assignment Dashboard](https://github.com/gurshh-rain/uwlearn_assignment_extension) (Waterloo) | Browser extension, uses the student's open LEARN session | The closest match. Reads assignments and quizzes per course through the same API we plan to use |
| [waterloo-deadline-aggregator](https://github.com/crab-oxop/waterloo-deadline-aggregator) (Waterloo) | LEARN calendar link, plus a sign-in window for Crowdmark | Its author reports the calendar link working with real LEARN data |
| [d2l-cli](https://github.com/BalajiLeninrajan/d2l-cli), [brightspace-mcp-server](https://github.com/matthewliu10/brightspace-mcp-server) (Waterloo) | Sign-in window, student does the password and Duo | Same approach as our Task 1. Both detect the end of the login by themselves |

The Waterloo tools are good evidence that LEARN answers a logged-in student's requests. They are not proof that it will for this app, and not proof that Waterloo permits it.

## 2. Approaches

- **A. Sign-in window, then read LEARN's API (recommended).** One familiar step, and the most complete data. Cost: the session expires, so the student signs in again from time to time.
- **B. Calendar link only.** No repeat login, and it is a feature Waterloo documents. Cost: the student must turn on a setting and copy a link, and [Waterloo says](https://uwaterloo.ca/learn-help/students/calendar) not all instructors put due dates in the calendar. In Brightspace, showing an assignment's date in the calendar is [off by default](https://docs.valence.desire2learn.com/res/dropbox.html), so even dated assignments can be missing.
- **C. Browser extension.** Avoids handling the session at all. Cost: it is a different product, and installing one in Safari is hard for this audience.

**Recommendation: A first, with B offered afterwards** as "keep this up to date without signing in". The login gives a full check. The link gives quiet daily updates between logins. Task 5 already reads the link.

## 3. What the student sees

### Step 1: Connect

```
  See all your LEARN deadlines in one place

  1. Sign in on Waterloo's own page
  2. Approve the Duo request on your phone
  3. We collect your deadlines

  [ Connect to LEARN ]

  We never see your password. We only read your
  courses. We can't submit or change anything.
```

### Step 2: Sign in

Waterloo's page opens in its own window. The window title shows the site currently open, so it's clear where the password is going. The first window says:

```
  Finish signing in in the other window.
  This page moves on by itself.

  [ Show the sign-in window ]   [ Cancel ]
```

There is **no "I'm done" button**. The app notices and closes the sign-in window itself.

If nothing has happened after 3 minutes, add: "Didn't get a Duo request? Open Duo Mobile on your phone, or choose another way to approve on Waterloo's page." It never times out while the window is open.

### Step 3: Collect

```
  Hi Alex. Checking your courses...

  ✓ CS 136      6 deadlines
  ✓ MATH 138    4 deadlines
  … STAT 230    checking
```

Each course fills in as it finishes, so a slow one doesn't look like a freeze.

### Step 4: Results

```
  14 deadlines from 5 courses

  ! STAT 230 couldn't be checked.   [ Try again ]
  ! 2 items have no date in LEARN.  [ Add dates ]
  ENGL 119 has nothing posted in LEARN yet.

  Some courses post dates only in the outline or on
  Crowdmark. Check those too.
```

Then one optional offer: **"Keep this up to date without signing in"**. It opens LEARN's calendar page beside three short instructions. The student turns on the setting themselves, because the app must stay read-only.

### Later launches

Saved deadlines appear at once with "Last checked today at 9:12". If the session has ended, one quiet line says "Sign in again to check for changes", with one button. Old data is never hidden or cleared because of an expired login.

## 4. How the app knows the login worked

Two things that look like proof are not:

- **Having cookies.** One tool's author found that Brightspace sets both session cookies [even when a login is refused](https://github.com/cu-cs-courses/brightspace-cli).
- **A "200 OK" answer.** An expired session can answer 200 with a small page that redirects to `/d2l/login?sessionExpired=1`.

So: when the window finishes loading a page under `learn.uwaterloo.ca/d2l/home`, call `whoami`. Only a real name counts as success. Until then, wait and try again on the next page load. Never read or script the login page.

**Weak spot in today's code:** `home_loads` in `session.rs` accepts any 200 at `/d2l/home`. If LEARN sends that small redirect page there, an expired login would be reported as "only the API is blocked". It must also look for the expired marker. Write that test first.

## 5. What to fetch

In order, all read-only GET requests:

1. **API versions**, then **who is signed in**.
2. **Courses:** `enrollments/myenrollments/?orgUnitTypeId=3`, following every page.
3. **Per course:** assignments (`dropbox/folders/`, one plain list) and quizzes (`quizzes/`, following every page).
4. **Calendar events** for the chosen courses (`calendar/events/myEvents/`). It needs a list of course IDs and a start and end time. This picks up exams and hand-made events that step 3 misses. Each event has a type: only type 6, `DueDate`, is a due date. Types 2 to 5 are opening and closing times.
5. **Scheduled items** (`content/myItems/`, up to 100 courses at once). This covers dated items in a course's content, and D2L says it takes a student's special access into account.

Steps 4 and 5 add to step 3 and never replace it. A developer [reported](https://community.d2l.com/brightspace/discussion/comment/6337) `myItems/due` returning one item when several were due.

Limits: 3 courses at a time, a 30-second timeout, up to 2 retries for network errors and 5xx answers. For 429 (too many requests), wait as long as LEARN asks.

**Choosing courses.** An enrolment can stay "active" for years after the course ends, so that flag is not enough. Use the access flag and the course dates. Tick current courses, and list the rest under "Older or other courses", unticked. If the dates are missing, D2L treats the course as always open, so tick it: an extra course is easier to spot than a missing one.

**Dates.**

- Only a **due date** is a deadline. If there is only an end date, show "No due date. Closes 8 March", never a guessed deadline.
- A calendar entry is not always a due date. With no due date set, Brightspace puts the **end date, or even the start date,** in the calendar instead. Go by the event type, not the fact that an entry exists.
- **Personal extensions:** the docs don't say whether the assignment list shows a student's own extended date or the class date. If step 5 disagrees with step 3, show both dates and mark the item, rather than picking one. **[check]**
- Store UTC, show Toronto time.
- Skip items LEARN marks hidden.

## 6. Every way it can go wrong

| What happens | What the app does | What the student reads |
|---|---|---|
| Closes the sign-in window early | Back to step 1 | "Sign-in wasn't finished. Nothing was changed." |
| Wrong password, Duo denied | Nothing. Waterloo's page explains it | (Waterloo's message) |
| Duo request never arrives | Hint after 3 minutes | "Open Duo Mobile, or choose another way..." |
| Passkey or security key doesn't work in the window | Same hint. These are unreliable inside app windows **[check]** | "Choose Duo Push or a passcode instead." |
| A link opens a new window during login | Open it in the same window | |
| Offline | Keep saved list, retry on request | "You're offline. Showing deadlines from 9:12." |
| LEARN down or under maintenance | Keep saved list | "LEARN isn't responding. Try again later." |
| Session ends midway | Stop, keep finished courses, ask for login, then do only the rest | "LEARN signed you out. Sign in to finish 2 courses." |
| Login works, API is blocked | Offer the calendar link | "LEARN won't share assignments directly. Use your calendar instead." |
| One course refuses or fails | Continue, name it, keep its saved items | "STAT 230 couldn't be checked." |
| Assignments load but quizzes fail | Keep the assignments, say which part is missing | "CS 136: quizzes couldn't be checked." |
| Course has nothing | Say so by name | "Nothing posted in LEARN yet." |
| Quizzes are hidden from students | LEARN sends an empty list, the same as "no quizzes", so the app can't tell. Never claim there are none | "No quizzes visible in LEARN." |
| Extension or conflicting dates | Show both | "LEARN shows two dates: 6 March and 9 March." |
| No current courses (between terms) | Offer the older list | "No current courses. New ones appear when they open." |
| Course not open yet | List it | "Opens 6 January." |
| Date moved | Update, show old and new | "Moved from Fri 6 to Mon 9 March" |
| Item vanishes from LEARN | Keep it, as today | |
| Unexpected answer | Treat as failed, never as empty | "STAT 230 couldn't be checked." |
| A different student signs in | Compare the account ID with the saved one, and ask | "This is a different LEARN account. Replace the saved deadlines?" |
| Double click, or a check already running | Ignore the second | |
| Mac sleeps midway | Treat like a lost connection, resume | |
| Calendar link turned off or reset | Keep saved list | "Your calendar link stopped working. Get a new one." |

**The rule behind the table:** failed, empty and expired are three different results, and only a complete, readable answer may count as empty. Even then, say what was visible, not what exists.

## 7. Privacy

- Password and Duo stay on Waterloo's page. The app never reads that page.
- The app copies the session into memory for one check, sends it only to LEARN, and drops it.
- Add **Disconnect LEARN** in settings: clears the sign-in window's data and the calendar link. Deadlines are kept unless the student asks to delete them.
- No keep-alive requests to stretch a session.
- Errors and logs contain course names and status codes, never page contents, cookies or the link.

## 8. Changes to the existing code

| File | Change |
|---|---|
| `session.rs` | Detect login on page load, close the window, recognise the expired page, return typed errors instead of text |
| `learn.rs` (new, Task 2) | Courses, assignments, quizzes, calendar events, paging, retries |
| `types.rs` | Result per course **and per part** (assignments, quizzes, calendar), so half a course can succeed. Add a closing date. Add a calendar event source |
| `store.rs` | Saved account ID, last-checked time, course choices |
| `lib.rs` | `connect`, `check`, `cancel`, `disconnect`, plus progress events to the main window |
| `main.ts` | The four steps above, in whichever UI direction you choose |

`feed.rs` also needs a fix. It currently keeps entries such as "Quiz 1 - Availability Ends" as ordinary deadlines. They should become closing dates.

`merge.rs` needs to match calendar events with the same assignment or quiz, so nothing shows twice.

**Tests**, all against the local test server: every row of the table in section 6 that involves LEARN's answers, plus two pages of courses, the 200 "expired" page, 11:59 PM across the clock change, an end date without a due date, a calendar entry that is only a start or end date, and two different dates for one item.

**Build order:** 1) automatic login detection and the expired-page fix, 2) fetching with per-part results, 3) the four screens, 4) calendar link and Disconnect.

## 9. Your decisions

1. **Is this allowed?** My searches found Waterloo's [computing guidelines](https://uwaterloo.ca/information-systems-technology/about/policies-standards-and-guidelines/campus-computing-and-network/guidelines-use-waterloo-computing-and-network-resources), but nothing that clearly permits or bans reading LEARN with an app. Read them, and ask IST before giving this to other students. If the answer is no, build approach B alone.
2. **Should the sign-in window remember the student?** Your plan says session cookies never reach disk, but a normal web view stores cookies like a browser does. Recommended: allow it, because "remember this device" can then save a Duo approval. The alternative is a private window, with a full login on every launch.
3. **Crowdmark.** Some courses post work there and not in LEARN. It is outside your plan, so the results screen only mentions it. "Every deadline" isn't true without it.

## 10. To confirm in your first real login

- `whoami` succeeds after Duo, and the session cookie is readable on a Mac.
- How long a session lasts. Brightspace's default is [180 idle minutes](https://community.d2l.com/brightspace/kb/articles/4397-sessiontimeout-configuration-variables) and schools change it.
- Whether a login survives quitting the app. Brightspace's session cookies have no expiry date, so they may be lost on quit.
- Whether calendar events and scheduled items come back, and whether an extension shows the student's own date.
- How course names look, so "CS 136" can be picked out of them.
