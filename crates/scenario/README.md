# openstage-scenario

Plays learner sessions against a course and checks what it reported. The window uses it through
[`crates/open-course`](../open-course), and a command-line runner can use it without a window.

- [Scenario files](../../docs/scenarios.md) and [LMS profile files](../../docs/profiles.md) explain the formats.
- `run` plays one scenario in one kind of LMS. `run_profiles` plays it in several, and repeats for the others what a
  person did in the first.
- Every run has a server of its own and starts with no saved data. `RunResult` has clock times only in `log`.

## Showing the course

The course needs a real browser view. Implement `Host`:

- `show` loads `server.stage_url()` in the view, and keeps it open until the run ends. That page opens, plays and closes
  the course by itself. A runner with no window can load it in a hidden browser, and should accept the course's message
  boxes, because they stop everything else.
- `learner` waits for a person. Return `false` if there is none. Scenarios with recorded `actions` never ask.

The page is built from [`packages/stage`](../../packages/stage) into `crates/track-server/assets/stage.js`. After changing
that package, run `npm run build` there and commit the result.

## Another standard

Add a `Vocabulary` in `src/words.rs` that maps the neutral names to the standard's own, and return it from
`Lesson::words`.
