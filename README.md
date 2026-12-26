# Autoplanner

A desktop app for one University of Waterloo student. She presses one button, signs in the way she always does, and sees her deadlines, test dates, rooms and seats in one place.

It reads LEARN, course outlines, Crowdmark and Odyssey. It only reads: it never submits or posts anything, and it never sees or stores a password. Everything it finds stays in a file on her computer.

## What it does

- Lists what's due next, with a week and month calendar that also shows classes.
- Reads dates from course outlines, including those only written in a sentence or a table.
- Asks for a date when a site gives none, or when two sites disagree. It never guesses.
- Checks again with one button and says what changed. Midterms and finals come from Odyssey once they are posted.
- Keeps extensions, tasks she adds, and what she has marked done. No check changes those.
- Has her own categories for what isn't a class.

It uses no AI.

## Install it on Windows

1. Build the installer as below, or get it from the owner.
2. Open `Autoplanner_<version>_x64-setup.exe`. It isn't signed, so Windows may warn about it: choose **More info**, then **Run anyway**.

To update, run the newer installer over the old version. Saved deadlines stay.

## Run it from the code

You need Node 22.12 or newer, Rust, and what [Tauri needs](https://tauri.app/start/prerequisites/) on your system.

```bash
git clone https://github.com/jasooh/autoplanner.git
```

```bash
cd autoplanner && npm install
```

```bash
npm run tauri dev
```

## Test it

The frontend tests need Playwright's browser once:

```bash
npx playwright install chromium
```

```bash
npm test
```

```bash
(cd src-tauri && cargo test)
```

The tests never contact a real site. They run the real Rust code and a real database against made-up pages.

## Build it

On a Mac, or on Windows, this builds for that system:

```bash
npm run tauri build
```

The Windows installer can also be built on Linux. It needs `nsis`, `gcc-mingw-w64-x86-64` and the Rust target `x86_64-pc-windows-gnu`.

```bash
npx tauri build --target x86_64-pc-windows-gnu --bundles nsis
```

## Where things are

| Folder or file | What it holds |
|---|---|
| `src/` | The pages, in TypeScript without a framework |
| `src/planner.ts`, `src/views.ts` | What happens on a click, and what each page shows |
| `src/setup.ts`, `src/checking.ts`, `src/signin.ts` | The first run, checking for changes, signing in |
| `src/plan.ts`, `src/state.ts` | What an entry is, and what the app holds now |
| `src-tauri/src/lib.rs` | The commands the pages can call |
| `src-tauri/src/session.rs`, `sign_in.rs`, `access.rs` | Signing in and asking a site for data |
| `src-tauri/src/learn.rs`, `outline_site.rs`, `outline.rs`, `lessons.rs`, `crowdmark.rs`, `odyssey.rs` | Reading each site |
| `src-tauri/src/check.rs`, `merge.rs` | A whole check, and combining what the sites say |
| `src-tauri/src/own.rs`, `category.rs`, `store.rs` | Her own changes, her categories, and the database |
| `src-tauri/installer/` | The words and pictures of the Windows installer |
| `test/` | Frontend tests. `bench.ts` connects them to the Rust code |

## Read more

- [PRODUCT.md](PRODUCT.md): who it is for and how it should behave
- [DESIGN.md](DESIGN.md): how it looks
- [NOTES.md](NOTES.md): what was tested, and the reason for each decision
- [docs/learn-flow.md](docs/learn-flow.md): how signing in and reading works

Saved course pages hold personal data. Keep them in `fixtures/private/`, which git ignores.
