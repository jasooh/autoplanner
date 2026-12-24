# Notes

Decisions made while building overnight. Each says why, and what it costs if wrong.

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
