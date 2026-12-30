# track-server

Plays an unpacked SCORM 1.2, SCORM 2004, cmi5 or xAPI package as an LMS would and records every call the
course makes. It has no Tauri dependency, so the app window, the command-line
runner and the tests can all use it.

- `src/` holds the local server, the call log, and what is saved between launches.
- `assets/player.js` is built from [`packages/scorm12`](../../packages/scorm12), which
  holds the API the course talks to, and [`packages/scorm2004`](../../packages/scorm2004).
  After changing either, run `npm run build` in `packages/scorm12` and commit the result.
  `assets/activity.js`, for cmi5 and xAPI, comes from `npm run build:activity` there.
- `src/lrs/` is the record store that cmi5 and xAPI courses talk to.

## Using it

```rust
let server = TrackServer::start(unpacked_folder, Settings::default())?;
server.on_update(move || { /* tell the window to refresh */ });
course_view.navigate(server.launch(sco)?);

server.log_from(next_index); // new call-log lines
server.data();               // current data-model values
```

- `launch` continues the SCO's current attempt. `launch_new_attempt` starts over.
- A page that closes normally reports it. If you destroy the course view, call
  `end_launch` as well.
- Dropping the `TrackServer` stops it.
- Text in the log comes from the course. Show it as text, never as HTML, and do not
  give the course view access to Tauri commands.

For a SCORM 2004 lesson, set `Sco::scorm2004` to the edition and the course's activity tree from
`crates/inspect`, and `Sco::id` to the activity to open. The page follows the sequencing rules and may
open another lesson than the one asked for, or none. The log then has a `navigation` line with the
request, what it opened and why. The page loads again by itself when the course moves on.

When the player page is shown in a frame, it passes the window's shortcut keys (F6,
Shift+F6, F1, Ctrl+1 to Ctrl+5, Ctrl+O and Ctrl+S) to the page around it with `postMessage`, unless the
course uses them itself. The message is `KeyMessage` in `packages/scorm12/src/keys.ts`.
A sandboxed frame needs at least `allow-scripts allow-same-origin`.

To try a package without the window:

```
cargo run --example play -- path/to/unpacked/package index.html
```

## Scenarios

`stage_url` is a page that holds the player and does what `ask_stage` says: open the course, click in it, close it, or
note what a person does. [`crates/scenario`](../scenario) drives it. `Settings::profile` makes the emulated LMS stricter
or looser. See [LMS profile files](../../docs/profiles.md).

## cmi5 and xAPI

```rust
course_view.navigate(server.launch_activity(&course, 0, false)?);
server.statements_from(next_index); // accepted and refused statements
```

`launch_activity` gives the course the address of the record store and the rest of the launch
parameters. Every request to the store is a line in the same call log, and the learner data holds
the registration, results and saved documents.

- **Data.** Everything is in memory and goes when the `TrackServer` is dropped. The store sends
  nothing to any other server.
- **Token.** Each launch has its own. A cmi5 course gets it once from the fetch address. It stops
  working when the launch ends.
- **What the LMS does.** For cmi5, Track saves `LMS.LaunchData` and the learner's preferences, and
  writes `launched`, `abandoned` and `satisfied`. A launch without `terminated` is abandoned.
- **A silent lesson.** If a lesson on another website has sent nothing after a few seconds, the page around it says so,
  because a website that can't be reached leaves its place empty, without words. Browsers don't tell that page what went
  wrong. `DataSnapshot::from_earlier_visit` says that the results are from before such a visit: the LMS keeps them.
- **Starting over.** A registration covers the whole course, so a new one starts all of it over.

## Who can connect

The server listens on 127.0.0.1 only, on a port the system picks, so other
computers cannot connect. Addresses also contain a random token, and requests with
another host name or origin are refused, which keeps web pages open in a browser on
the same computer out.

A cmi5 or xAPI lesson on another website has to connect from there. `src/outside.rs` makes room for that and no more:

- Its launch address holds another random token, which leads only to the token fetch, the record store and the page for
  `returnURL`. It never learns the one for the package, the player and the stage.
- That door is open only while the latest launch is such a lesson. The first website that shows it has the launch's
  secret keeps it, and all others are refused from then on. It isn't tied to the address in the course structure,
  because a website can send the browser on to another one.
- Only `http` and `https` addresses open.
- On a Mac, WebKit lets no `https` page reach `http://127.0.0.1`. So there, with the feature `https`, such lessons get a
  port of their own that speaks https, and the plain one no longer answers them. The rules above stay the same. The
  certificate is made each time Track starts, its key never leaves memory, and only Track's own web view accepts it,
  only from 127.0.0.1 (`src-tauri/src/mac_guard.rs`). Nothing is added to the Mac's trusted certificates.
- Chromium can ask the person before a website reaches a program on the same computer. WebView2 left that off by default
  as of November 2026. If it comes on, the window needs an answer from the person, and the command-line runner, where nobody can
  answer, has to handle WebView2's `PermissionRequested` for the lesson's website.

## Findings

Log entries carry `warnings`, each with a stable `code`:

| Code | Meaning |
| --- | --- |
| `value-too-long` | Text is over the limit of the standard. By default it is kept, so the test can go on. A profile can cut it off or refuse it (error 405, or 406 in SCORM 2004) instead. |
| `value-near-limit` | Text is at 90% of the limit or more, or over it when counted in bytes. |
| `value-out-of-range` | A number is outside its range. The call is refused with error 405, or 407 in SCORM 2004. |
| `initialize-missing` | The page closed and `LMSInitialize` or `Initialize` never succeeded. Not reported when `Sco::asset` is set. |
| `finish-missing` | The page closed without `LMSFinish` or `Terminate`. |
| `data-not-committed` | Values were set but not committed before the page closed, so they are lost. |
| `calls-missing` | Some calls made while the page closed never arrived. |
| `call-after-close` | A call arrived after its launch had ended. |
| `status-overridden` | SCORM 2004: the course set a status, but the score or progress decides it and says otherwise. |
| `data-not-resumed` | SCORM 2004: the course saved the learner's place, but didn't ask to be resumed. |

These come from cmi5 and xAPI courses. A statement that breaks a rule is refused, as cmi5 lets an
LMS do, except where the table says "warning".

| Code | Meaning |
| --- | --- |
| `token-not-fetched`, `token-fetched-twice`, `fetch-not-post` | The course must fetch its token once, with POST. |
| `authorization-wrong` | The Authorization header is missing or isn't `Basic` and the launch's token. |
| `version-header-missing`, `version-unsupported` | `X-Experience-API-Version` must be 1.0 or 1.0.x. |
| `request-invalid` | xAPI has no such request, or a parameter or the body is wrong. |
| `request-after-close` | A request arrived after its launch had ended. |
| `statement-invalid` | The statement breaks xAPI's rules for its structure. |
| `statement-conflict` | Another statement has the same id. |
| `refused-with-batch` | Nothing is wrong with this statement, but it was sent together with one that was refused. Only in the statement list. |
| `document-conflict` | A saved document has changed since the course read it, or was not read first. |
| `precondition-missing` (warning) | A profile was written without `If-Match` or `If-None-Match`. |
| `statements-missing` | An xAPI course closed without a statement that could be stored. |
| `launch-data-not-read`, `preferences-not-read` | A cmi5 course must read both. |
| `launch-data-mismatch` (warning), `launch-data-changed` | `LMS.LaunchData` was asked for with the wrong activity, agent or registration, or the course tried to write it. |
| `initialized-missing`, `initialized-not-first` | `initialized` must come, and come first. |
| `terminated-missing`, `statement-after-terminated` | `terminated` must come, and come last. |
| `timestamp-missing`, `timestamp-not-utc`, `timestamp-out-of-order` | Each statement needs a time in UTC, between `initialized` and `terminated`. |
| `statement-id-missing`, `actor-wrong`, `registration-wrong`, `object-wrong` | These must be there and match the launch address. |
| `session-id-wrong`, `context-template-missing` | The context must start from `contextTemplate`. |
| `category-missing` (warning, but refused for `initialized`), `moveon-category-wrong` | The categories that make a statement count are missing or misplaced. |
| `verb-not-allowed` | The verb is only for the LMS, or isn't one that cmi5 defines. |
| `verb-repeated`, `passed-and-failed`, `failed-after-passed` | A verb came where cmi5 no longer allows it. |
| `launch-mode-ignored` | A result was sent in browse or review mode. |
| `success-wrong`, `completion-wrong`, `duration-missing` | `result` doesn't fit the verb. |
| `score-not-allowed`, `score-range-missing`, `score-out-of-range` | The score is misplaced, incomplete or below 0. |
| `score-against-mastery`, `mastery-score-missing` | `passed` or `failed` contradicts the mastery score, or doesn't repeat it. |
| `progress-invalid`, `progress-after-completed` (warning) | The progress is not from 0 to 100, or comes too late. |

## Choices where the standard is open

For SCORM 2004, see [`packages/scorm2004`](../../packages/scorm2004/README.md). For SCORM 1.2:

- An unknown `cmi` element gives error 201. A name outside `cmi` gives 401.
- A second `LMSInitialize`, or one after `LMSFinish`, gives error 101. Other calls
  after `LMSFinish` give 301.
- A skipped array index gives error 201.
- If a course closes without `LMSFinish`, committed data is kept and its session time
  counts, but the status is left as the course set it. The standard would have the LMS
  mark an unset status as completed; doing that would hide the problem.
- The course view keeps the browser's own rules for closing pages. Chrome no longer
  sends pages the `unload` event, so a course that calls `LMSFinish` only from there
  gets `finish-missing`, as it would lose data in a real LMS.

For cmi5 and xAPI:

- The store sends 100 statements at a time, so courses get to follow `more`.
- `waived` is never written, because Track has no way to excuse a learner from a lesson.
- An address with another scheme, which cmi5 allows for programs that aren't browsers, can't be played.
- JSON that repeats a property is not reported. The last value counts.
