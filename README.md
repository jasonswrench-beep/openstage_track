![OpenStage Track: test a course locally and see what it reports to a learning platform.](branding/openstage-track-banner.png)

# OpenStage Track

A free desktop app for course authors. It runs a course package the way a learning management system would, so you
can see exactly what the package reports before it reaches a real one. For Windows and Mac, Apache 2.0, part of the
OpenStage suite.

**Where this stands:** Track opens a SCORM 1.2, SCORM 2004, cmi5 or xAPI package, lists its problems, plays its lessons,
shows every call, value and statement, runs scenarios against different kinds of LMS, and saves a test report.

Choose **Open package**, then a lesson. Choosing the lesson again continues the same attempt, as a second visit would in
an LMS. **Start over** begins a new attempt; in a cmi5 or xAPI
course, that starts the whole course over.

**Problems** lists what is wrong with the package as soon as it opens. While you play it, warnings about what the course
does join that list, with the line of the call log to look at.

For cmi5 and xAPI courses, **Statements** beside the call log lists every statement the course sent, says what is wrong
with it, and filters by verb, actor and time. **Export JSON** saves the ones shown that the store accepted. Statements
stay on this computer, and are gone when the package closes unless you export them.

A cmi5 course can also be a `cmi5.xml` by itself, without a zip, and its lessons can be on other websites. The package
tree names the website beside such a lesson. Nothing goes there until you play the lesson or run a scenario on it. Then
Track opens the page there and gives it a made-up learner's name and ID, as an LMS would. Track can't see into such a
page, so scenarios that click in the course can't run on it, and Track's keyboard shortcuts don't work while the focus
is in it. On a Mac, a lesson at an `https` address may not be able to report, because Safari's engine can keep such pages
from reaching programs on the computer.

A SCORM 2004 course can decide the order of its lessons. Track follows its rules, shows buttons such as **Continue** above
the lesson, and logs each move. If the rules don't let a lesson open, Track says why. **Start over** begins the whole
course again. [What Track covers](packages/scorm2004/README.md) lists the rules it follows and the few it leaves out.

## Scenarios

A scenario is a learner session that Track plays and checks, such as leaving partway and coming back. Choose one in the
scenario bar, choose which kinds of LMS to act like, and choose **Run**. If it says **Your turn**, do what it asks in the
course and choose **Done**. Track repeats your clicks for the other kinds of LMS and shows the results side by side.
**Replay** repeats them again.

You can write your own [scenarios](docs/scenarios.md) and [LMS profiles](docs/profiles.md), and share profiles in the
[profile library](profiles/README.md).

## Reports

**Save report** (Ctrl+S) writes a web page, PDF or JSON with what Track found: the package checks, the scenario results,
and what each lesson you played reported. The web page and the PDF are made for screen readers. The JSON is for other
programs.

## Without a window

`openstage-track-cli course.zip --report report.html` runs scenarios and writes the same report without opening a window,
for builds and other programs. [How to call it](docs/command-line.md).

## Running it

On Windows, install [Node.js](https://nodejs.org) 22.18 or later and [Rust](https://rustup.rs), then double-click
`Run OpenStage Track.bat`. On a Mac (macOS 13 or later), install the same two and Apple's command line tools
(`xcode-select --install`), then run `npm install` and `npm run tauri dev`.

| Command | What it does |
| --- | --- |
| `npm run tauri dev` | Opens the app from source |
| `npm run tauri build -- --no-bundle` | Builds `src-tauri/target/release/openstage-track.exe` |
| `npm run tauri build -- --bundles app` | On a Mac, builds `OpenStage Track.app` under `src-tauri/target/release/bundle` |
| `openstage-track.exe course.zip` | Opens the built app with a package |
| `openstage-track-cli.exe course.zip --report report.html` | Tests a package without opening a window |
| `npm test` | Checks sizes, log text and colour contrast |
| `npm run test:ui` | Checks the page in a browser: keyboard, themes, accessibility, and every package in `test-packages` (needs Rust; first run `npx playwright install chromium`) |
| `npm run test:app -- <path to the exe>` | Opens the built Windows app and checks its real window |
| `npm run test:app:course -- <path to the exe>` | Plays a course in the built Windows app |
| `tests/app/mac/check.sh <path to the app>` | Opens the built Mac app, plays courses in it and runs a scenario |
| `npm run test:app:runner -- <path to the cli exe> <path to the exe>` | Checks that the command-line runner and the window give the same results |
| `npm run test:app:standards -- <path to the exe> <path to the cli exe>` | Plays a course of every standard in both, and compares the results |

To see the panes filled with invented content, run `npm run dev` and open <http://localhost:1432/?sample>.

## The Mac test build

GitHub builds one app for Apple and Intel Macs and keeps it with each run of the **Mac app** workflow, as
`openstage-track-mac`. It is not signed by Apple yet. The first time, macOS refuses to open it: choose **Done**, then
**Open Anyway** under System Settings > Privacy & Security.

[Making a release](docs/releasing.md) says how the signed Windows installer is made.

## How it fits together

| Part | What it does |
| --- | --- |
| `crates/inspect` | Checks a package and unpacks it safely |
| `crates/track-server` | Serves the course on this computer only and records its calls, and holds the record store for cmi5 and xAPI |
| `crates/scenario` | Plays scenarios, checks what the course reported, and holds the LMS profiles |
| `packages/scorm12`, `packages/scorm2004` | The LMS side that a course talks to, for each standard |
| `packages/stage` | The page that clicks in the course for a scenario |
| `crates/report` | Writes the test report. It needs no window |
| `crates/open-course` | Joins those. Both the window and the browser tests run it |
| `profiles` | LMS profiles that people contributed. Track includes every file in it |
| `src-tauri` | The window, the file dialog, and the few commands the page may use. `src/mac.rs` adds what a Mac's web view lacks |
| `src-tauri/src/cli.rs` | The command-line runner, a second program that plays courses in a hidden window |
| `src/course.ts` | Opens packages, plays lessons and fills the panes |
| `src/statements.ts` | Lists, filters and exports statements |

Two rules for the course view:

- **Keyboard.** While the focus is inside a course, the window sees no key presses. The player page passes on F6,
  Shift+F6, F1, Ctrl+1 to Ctrl+5, Ctrl+O and Ctrl+S, unless the course uses them itself. On a Mac, Command works as Ctrl does.
- **Safety.** A course is not trusted. It runs in a frame from another origin, so it can't reach Track's page, and Tauri
  refuses its commands. Never give that origin a capability. `may_navigate` in `src-tauri/src/navigation.rs` stops a course
  from replacing the window. A lesson on another website gets a secret address of its own, which leads only to its token
  and the record store (`crates/track-server/src/outside.rs`). Its text is only ever shown as text.
