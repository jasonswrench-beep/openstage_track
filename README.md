![OpenStage Track: test a course locally and see what it reports to a learning platform.](branding/openstage-track-banner.png)

# OpenStage Track

A free desktop app for course authors. It runs a course package the way a learning management system would, so you
can see exactly what the package reports before it reaches a real one. Windows first, Apache 2.0, part of the OpenStage
suite.

**Where this stands:** Track opens a SCORM 1.2 package, lists its problems, plays its lessons, shows every call and
value, runs scenarios against different kinds of LMS, and saves a test report. The other standards are still to come.

Choose **Open package**, then a lesson. Choosing the lesson again continues the same attempt, as a second visit would in
an LMS. **Start over** begins a new attempt.

## Scenarios

A scenario is a learner session that Track plays and checks, such as leaving partway and coming back. Choose one in the
scenario bar, choose which kinds of LMS to act like, and choose **Run**. If it says **Your turn**, do what it asks in the
course and choose **Done**. Track repeats your clicks for the other kinds of LMS and shows the results side by side.
**Replay** repeats them again.

You can write your own [scenarios](docs/scenarios.md) and [LMS profiles](docs/profiles.md).

## Reports

**Save report** (Ctrl+S) writes a web page, PDF or JSON with what Track found: the package checks, the scenario results,
and what each lesson you played reported. The web page and the PDF are made for screen readers. The JSON is for other
programs.

## Without a window

`openstage-track-cli course.zip --report report.html` runs scenarios and writes the same report without opening a window,
for builds and other programs. [How to call it](docs/command-line.md).

## Running it

On Windows, install [Node.js](https://nodejs.org) 22.18 or later and [Rust](https://rustup.rs), then double-click
`Run OpenStage Track.bat`.

| Command | What it does |
| --- | --- |
| `npm run tauri dev` | Opens the app from source |
| `npm run tauri build -- --no-bundle` | Builds `src-tauri/target/release/openstage-track.exe` |
| `openstage-track.exe course.zip` | Opens the built app with a package |
| `openstage-track-cli.exe course.zip --report report.html` | Tests a package without opening a window |
| `npm test` | Checks sizes, log text and colour contrast |
| `npm run test:ui` | Checks the page in a browser: keyboard, themes, accessibility, and every package in `test-packages` (needs Rust; first run `npx playwright install chromium`) |
| `npm run test:app -- <path to the exe>` | Opens the built Windows app and checks its real window |
| `npm run test:app:course -- <path to the exe>` | Plays a course in the built Windows app |
| `npm run test:app:runner -- <path to the cli exe> <path to the exe>` | Checks that the command-line runner and the window give the same results |

To see the panes filled with invented content, run `npm run dev` and open <http://localhost:1432/?sample>.

## How it fits together

| Part | What it does |
| --- | --- |
| `crates/inspect` | Checks a package and unpacks it safely |
| `crates/track-server` | Serves the course on this computer only and records its calls |
| `crates/scenario` | Plays scenarios, checks what the course reported, and holds the LMS profiles |
| `packages/stage` | The page that clicks in the course for a scenario |
| `crates/report` | Writes the test report. It needs no window |
| `crates/open-course` | Joins those. Both the window and the browser tests run it |
| `src-tauri` | The window, the file dialog, and the few commands the page may use |
| `src-tauri/src/cli.rs` | The command-line runner, a second program that plays courses in a hidden window |
| `src/course.ts` | Opens packages, plays lessons and fills the panes |

Two rules for the course view:

- **Keyboard.** While the focus is inside a course, the window sees no key presses. The player page passes on F6,
  Shift+F6, F1 and Ctrl+1 to Ctrl+5, unless the course uses them itself.
- **Safety.** A course is not trusted. It runs in a frame from another origin, so it can't reach Track's page, and Tauri
  refuses its commands. Never give that origin a capability. `may_navigate` in `src-tauri/src/main.rs` stops a course
  from replacing the window. Its text is only ever shown as text.
