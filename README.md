![OpenStage Track: test a course locally and see what it reports to a learning platform.](branding/openstage-track-banner.png)

# OpenStage Track

A free desktop app for course authors. It will run a course package the way a learning management system would, so you
can see exactly what the package reports before it reaches a real one. Windows first, Apache 2.0, part of the OpenStage
suite.

**Where this stands:** the window is built, with its four panes, light and dark themes and keyboard operation. It can't
open or play a package yet.

## Running it

On Windows, install [Node.js](https://nodejs.org) 22.18 or later and [Rust](https://rustup.rs), then double-click
`Run OpenStage Track.bat`.

| Command | What it does |
| --- | --- |
| `npm run tauri dev` | Opens the app from source |
| `npm run tauri build -- --no-bundle` | Builds `src-tauri/target/release/openstage-track.exe` |
| `npm test` | Checks sizes, log text and colour contrast |
| `npm run test:ui` | Checks the page in a browser: keyboard, themes, accessibility (first run `npx playwright install chromium`) |
| `npm run test:app -- <path to the exe>` | Opens the built Windows app and checks its real window |

To see the panes filled with invented content, run `npm run dev` and open <http://localhost:1432/?sample>.

## Connecting the panes

| Pane | Fill it with |
| --- | --- |
| Package | `showTree(body, nodes, onChoose)` in `src/tree.ts` |
| Learner data | `showData(body, values)` in `src/datamodel.ts` |
| Call log | `showLog(body)` in `src/calllog.ts`, which returns a function that adds lines |
| Course | Not decided. It holds a placeholder |

`src/sample.ts` shows each one in use. Two things to settle when the course view is added:

- **Keyboard.** While the focus is inside a course, the window doesn't see key presses, so F6 will not leave the course
  unless the player page passes it on. Tab must also be able to leave.
- **Safety.** A course is not trusted. Its view gets no Tauri capability, its text is only ever shown as text, and the
  content security policy in `src-tauri/tauri.conf.json` has to allow the local server's address and nothing wider.
