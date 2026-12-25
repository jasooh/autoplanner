# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

One University of Waterloo student. She isn't technical and has trouble keeping track of all her deadlines. She uses the app on her own Windows PC. The developer tests it on a Mac. Other students are not a target for now.

## Product Purpose

Autoplanner is a desktop app (Tauri) that collects her deadlines, test dates, rooms and seats in one place. She presses one button and signs in the way she always does. On an ordinary day, the first thing it should show her is what's due next. It succeeds if she doesn't have to check each site herself and nothing is silently missing.

## Positioning

It reads the places where Waterloo deadlines really are: LEARN, the course outline site, Crowdmark and Odyssey. That includes dates that instructors wrote only in an outline.

## Operating Context

- **First run:** an opening page with one button, one page per site that moves on by itself, then one question on whether the term and courses are right.
- **Later:** the saved list opens at once and the app looks for changes behind it. When a sign-in has ended, she signs in again.
- She signs in on Waterloo's own pages in a second window and may approve it on her phone with Duo.

## Capabilities and Constraints

- Read only. It never submits, posts or opens a quiz.
- It never sees, stores or logs a password.
- No AI in the app.
- Dates are never guessed. Without a clear date, an item is shown under "Needs a date from you" with suggested dates and the outline's own words.
- A course or site that couldn't be read is named, never skipped silently.
- When sources disagree on a date, both are shown.
- Times are Waterloo time.
- The app loads nothing from the internet for its own pages, so fonts and images must be in the app.
- The main window opens at 1200 by 750 and can't be made smaller than 960 by 600, a laptop's shape.
- Terms used: "deadline", "term" or "semester", "course outline", "room", "seat".

## Evidence on Hand

- No testimonials, usage numbers or reviews exist. Don't invent any.
- The repository is public. Never put real course pages, seats or names in it, including in examples and tests.

## Brand Commitments

- Pastel purple is the accent. It is her favourite colour.
- The deadlines page is a list with the details of one item beside it, chosen because it isn't crowded and is easy to see and use.
- No captions that explain the interface, such as "Tests are dark" or "Click the right date". Small text is only for facts about her work, or for what is missing.
- Say "Outline", not "the outline".
- Controls of the same kind share one size and one style everywhere. Pop-ups reuse the page's own parts, so nothing is lined up by hand.
- After a day comes its time. The class's usual time and "No time" are one click; the app never fills one in by itself.
- She can edit any item, one fact at a time: click the name, date, time, room or seat in the details. Her version wins, the source's stays visible beside it, and one click undoes it. The details give each fact its own row, label on the left, with Extension and Delete as two equal buttons at the end. If the source later changes something she edited, Needs attention says so.
- Editing never moves anything: a fact becomes a field where it stands. Enter or a click elsewhere keeps it, Escape doesn't.
- On the list she types an entry in shorthand; on the calendar she fills in a form where the details are. Adding is one button until she presses it. The words that become the name are softly marked in what she typed; class, date and time show as tags. A single time stays one time and "2-3pm" becomes a range, which also sits on the calendar's hours. The list slides down to uncover the card she types in, and the details stay as they are. A new entry opens in a gap in the list and glows briefly. No help buttons.
- A tutorial starts by itself once and can be replayed from "Tutorial" under the class tabs (after them in a narrow window). She ticks off the practice quiz in it. It goes through Needs attention too: pick the day, the time, Undo, two dates that disagree, a class that could not be read. It greets her by name and sounds like a friend showing her around. The check she runs in it is only for practice. It highlights one thing at a time on her own page, she uses the real buttons, "Do it for me" is always there, and what she adds in it is removed at the end.
- She can add an entry on any day of the calendar from today on, and delete any entry. Undo shows right away; after that, deleted entries wait at the bottom of the list. A later check must not bring one back.
- She can mark work as done with one click: the box in front of it on the list, or "Mark done" in its details. It then waits under "N done" below the list, crossed out on the calendar, and can be unticked. Done work asks nothing, is not in the band at the top and does not count as crowding. No check unticks it, but a check still tells her if its date moved. Tests have no box, because they are over by themselves.
- Needs attention asks one question at a time ("When is Essay draft due?") above the calendar that answers it, then brings up the next one. "Don't know yet" stops something counting until a check finds a new date for it. "Try again" re-reads only the class that could not be read.
- The list in Needs attention only names things ("Essay draft, No date"). What the outline says shows once one is open, cut to the part around the date with "Read all". The days to choose from have a flashing outline, which stands still if the computer asks for less motion. Two dates that disagree can also be answered with a button each.
- Something that is on the calendar under another name is not asked about: "Lab 2" when LEARN has "Lab 2: Sensors", or "Assignments, 20%" when the assignments have dates. It is listed under "already on your calendar" with what it was taken for, and can still be given a date. If there is any doubt, it is asked about.
- The first check of a semester ends with what only she knows, one page to a question ("Which STAT 230 lecture is yours?"), and then a page with everything found: when classes run, and for each class its lecture, tests with date, time, room and seat, and its deadlines. Her planner opens from there. A section left for later is first in Needs attention.
- The name of the semester at the top left goes back to the whole list.
- The calendar works from the keyboard: arrows for days, Page Up and Page Down for the week or month, Home and End for the ends of a week, T or the Today button for today, Enter to open or add, Escape to go back. Needs attention takes the same keys, and up and down move through its list.
- There is one month calendar: Needs attention uses the same one as the Calendar tab. The week always shows the same hours, and changing view keeps the dates she is looking at.
- A check shows its real progress, class by class, and ends with what changed. It can be closed and keeps running.
- LEARN, Odyssey and Crowdmark open in her own browser. The app needs permission for only those three addresses.
- Dates she picks, and the calendar's pages, stay inside the chosen term.
- Each class has one colour, on its badge everywhere. Picking a class shows only that class.
- She can make her own categories, such as "Writing" or "Errands", with "+ Category" under the class tabs, on the form and while adding on the list. They work like a class: a colour, a tab, a badge. What is in them has no type, room, seat or extension. Names are used once. The pencil on an open one renames or deletes it. Deleting one hides what is in it, and Undo or "Put back" under deleted brings back both.
- What she added herself is from "You".
- Past work can be ticked off one by one, or all at once with "Mark all done", for the class shown. One Undo brings all of it back. Tests are over by themselves and stay under past.
- Sections to pick from are grouped by when they meet, earliest first, each with its number and room, because big classes have several at the same time.
- In lists, the badge comes right after the date, before the title. The columns have no headers. The classes are coloured tabs on the left edge of the window.
- An extension is not a correction: the app keeps the day it was due before. One she only asked for changes nothing until she marks it approved. Every day offered says what else is due then. If a new date is published later, hers stays until she picks one. Say "extension", never why she has one.
- The next class sits beside the tabs, as one short line.
- The app's top line is also the window's title bar, with minimize, maximize and close in it.
- What's due today is a dark block at the top of the list, with the time left.
- Tabs, weeks and months change with a flat page turn: a soft lilac fold sweeps across and the text stays still.
- Motion is under a quarter of a second, never tilts or moves text for show, and only shows what changed. It is off when the computer asks for less motion.
- The calendar shows her weekly classes, with times and rooms from Outline's Class Schedule table.

## Product Principles

1. As few clicks as possible. One button should do the work.
2. What's due next comes first.
3. One instruction at a time, in plain words.
4. Say what is missing or uncertain, and what to do about it.
5. Her saved deadlines are always shown, whatever went wrong.

## Open Decisions

- Whether to add a dark version. The app is light only for now.
