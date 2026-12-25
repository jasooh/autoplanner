---
name: Autoplanner
description: One student's deadlines, test dates, rooms and seats, in one window.
colors:
  lilac: "#cdbdf5"
  ink: "#1e1a26"
  plum: "#55359a"
  quiet: "#5f5a6b"
  line: "#e4e1ea"
  paper: "#ffffff"
typography:
  title:
    fontFamily: "Literata, Georgia, serif"
    fontWeight: 600
  body:
    fontFamily: "Instrument Sans, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.45
rounded:
  control: "5px"
components:
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    rounded: "{rounded.control}"
  button-primary-hover:
    backgroundColor: "{colors.plum}"
---

## Overview

A planner page for a student who writes. It is quiet, easy to read and light only. PRODUCT.md holds the rules on wording and behaviour. The styles are in `src/style.css`.

## Colors

Lilac fills the band that says what's due today and which test is next. Lighter tints of it mark the open line and the day being pointed at. Plum is for links, focus and today's block. Ink is for text, the main button and the chosen view. Each class has one pale colour, used on its badge, its tab and its calendar entries. Colour is never the only sign: a class shows its name, and an uncertain date has a dashed edge and a "?".

## Typography

Names of work and page headings are in Literata, a book serif. Dates, times and controls are in Instrument Sans, with figures that line up. Both fonts are in the app. No capitals-only labels.

## Layout

The top line is also the title bar. Under it are the lilac band, the tabs with the next class beside them, and the page: class tabs on the left edge, the list or calendar, then the details. The top line never scrolls, and the scrollbar starts under it. On a wide window the class tabs stay beside the page and get round corners on both sides. Buttons keep their size and their words on one line. Below 920px the details open inside the list. The smallest window is 960 by 600, so the narrow layout only shows on a screen smaller than that.

## Elevation & Depth

Flat. Only things that float have a shadow: pop-ups, pickers, the tutorial card and the Undo message.

## Shapes

Small corners on controls. Lines separate rows; rows are not cards. Class tabs are square where they meet the window's edge.

## Components

- **Details:** one row per fact, label on the left, a pencil to change it in place. Extension and Delete are equal buttons, under a wide "Mark done". Without Extension, "Mark done" stands beside Delete.
- **Box:** in front of work on the list, 20px, in a column of its own so that every date lines up. Tests leave the column empty. Ticked is plum with a white tick, and the row leaves a moment later.
- **Month calendar:** one, shared by Calendar and Needs attention. A day that answers the open question has a 3px plum outline that flashes (1.1s), still with reduced motion. It is the only thing that moves by itself.
- **Her categories:** below the classes, in the same shape. With many, only that list scrolls, with a 4px bar beside it; "Everything", "+ Category" and "Tutorial" keep their place. Long names end in dots and show whole when she points at them.
- **Class cards:** only on the page before the planner opens. The class's deep colour on the left edge, a tint behind it, facts in two columns.
- **Getting her deadlines the first time:** one class to a page, filling the window in its light colour with its name at 84px. The title above and the tabs below keep their place while the pages turn. Later checks use the small pop-up.
- **Undo message:** after every change she makes.

## Do's and Don'ts

- Do keep things where they are while she edits.
- Do keep motion under a quarter of a second, and off when the computer asks for less.
- Don't add captions that explain the interface, column headers or help buttons.
- Don't put `style=""` in HTML. The window blocks it; use `data-css`.

**Logo:** a white page with a plum bookmark on a lilac tile. No words in it, and no other colours.
