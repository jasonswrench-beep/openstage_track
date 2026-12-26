![OpenStage Track: test a course locally and see what it reports to a learning platform.](branding/openstage-track-banner.png)

# OpenStage Track

A free desktop app for course authors. It runs a course package the way a learning management system would, so you
can see exactly what the package reports before it reaches a real one. Windows first, Apache 2.0, part of the OpenStage
suite.

**Where this stands:** Track opens a SCORM 1.2, cmi5 or xAPI package, lists its problems, plays its lessons, and shows
every call and value. Scenarios, reports and SCORM 2004 are still to come.

Choose **Open package**, then a lesson. Choosing the lesson again continues the same attempt, as a second visit would in
an LMS. **Start over** begins a new attempt; in a cmi5 or xAPI course, that
starts the whole course over.

For cmi5 and xAPI courses, **Statements** beside the call log lists every statement the course sent, says what is wrong
with it, and filters by verb, actor and time. **Export JSON** saves the ones shown that the store accepted. Statements
stay on this computer, and are gone when the package closes unless you export them.

## Running it

On Windows, install [Node.js](https://nodejs.org) 22.18 or later and [Rust](https://rustup.rs), then double-click
`Run OpenStage Track.bat`.

| Command | What it does |
| --- | --- |
| `npm run tauri dev` | Opens the app from source |
| `npm run tauri build -- --no-bundle` | Builds `src-tauri/target/release/openstage-track.exe` |
| `openstage-track.exe course.zip` | Opens the built app with a package |
| `npm test` | Checks sizes, log text and colour contrast |
| `npm run test:ui` | Checks the page in a browser: keyboard, themes, accessibility, and every package in `test-packages` (needs Rust; first run `npx playwright install chromium`) |
| `npm run test:app -- <path to the exe>` | Opens the built Windows app and checks its real window |
| `npm run test:app:course -- <path to the exe>` | Plays a course in the built Windows app |

To see the panes filled with invented content, run `npm run dev` and open <http://localhost:1432/?sample>.

## How it fits together

| Part | What it does |
| --- | --- |
| `crates/inspect` | Checks a package and unpacks it safely |
| `crates/track-server` | Serves the course on this computer only, records its calls, and holds the record store for cmi5 and xAPI |
| `crates/open-course` | Joins those two. Both the window and the browser tests run it |
| `src-tauri` | The window, the file dialog, and the few commands the page may use |
| `src/course.ts` | Opens packages, plays lessons and fills the panes |
| `src/statements.ts` | Lists, filters and exports statements |

Two rules for the course view:

- **Keyboard.** While the focus is inside a course, the window sees no key presses. The player page passes on F6,
  Shift+F6, F1 and Ctrl+1 to Ctrl+4, unless the course uses them itself.
- **Safety.** A course is not trusted. It runs in a frame from another origin, so it can't reach Track's page, and Tauri
  refuses its commands. Never give that origin a capability. `may_navigate` in `src-tauri/src/main.rs` stops a course
  from replacing the window. Its text is only ever shown as text.
