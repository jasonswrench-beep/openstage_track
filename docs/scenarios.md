# Scenario files

A scenario is a learner session written down as a JSON file. Track plays it and marks each check as pass, warning or
fail. Choose **Add file** in the scenario bar to use one. Track reads the file again at each run, so you can edit it
while Track is open.

The easiest way to make one is to run a built-in scenario, do your part in the course, and choose **Save scenario with my
clicks** in the results. The built-in ones are in [`crates/scenario/scenarios`](../crates/scenario/scenarios).

```json
{
  "id": "my-quiz",
  "name": "Quiz is passed after the last slide",
  "steps": [
    { "do": "open" },
    { "do": "click", "target": "text=Next" },
    { "do": "type", "target": "#answer", "text": "42" },
    { "do": "click", "target": "#submit" },
    {
      "do": "check",
      "name": "The lesson is completed after the last slide",
      "that": { "value": { "element": "completion", "oneOf": ["completed", "passed"] } },
      "seconds": 5
    },
    { "do": "close" }
  ]
}
```

A misspelled field is refused with a message that names the step.

## The file

| Field | Meaning |
| --- | --- |
| `id`, `name` | Required. Two files can't have the same `id`, and neither can one share it with a built-in scenario. |
| `description` | Shown in the scenario bar. |
| `learner` | `{ "id": "...", "name": "Last, First" }`, as the LMS tells the course. |
| `course` | What the LMS says in place of the package: `masteryScore`, `timeLimitSeconds`, `timeLimitAction`, `launchData`, `mode` (`normal`, `browse` or `review`), `credit` (true or false). See [below](#cmi5-and-xapi) for cmi5 and xAPI. |
| `steps` | What happens, in order. Every run starts with no saved data. |

## Steps

| `do` | What happens |
| --- | --- |
| `open` | Opens the course. With `"attempt": "new"` it starts over instead of continuing. |
| `close` | Closes it. With `"abrupt": true` it ends as a crash would. |
| `learner` | Shows `instructions` and waits for a person to play the course and choose **Done**. If it has `actions`, a list of the steps below, Track does those instead. |
| `click` | Clicks the `target`. `at` picks a place in it, such as `[0.5, 0.5]` for the middle. |
| `type` | Puts `text` in the `target` in place of what was there. |
| `choose` | Picks an `option` from a drop-down list, by its value or its text. |
| `press` | Presses a `key`, such as `ArrowRight` or `Escape`. |
| `wait` | Waits for a number of `seconds`. |
| `check` | Checks something, as below. |

Track waits up to 10 seconds for a target to appear. A `target` is one of these:

- `text=Next`: the control, or else any part, with that text
- `#next`: a CSS selector
- `frame 0 >>> #next`: only in the course's first frame. Without it, Track looks in every frame.
- `my-player >>> #next`: inside the shadow root of `my-player`

## Checks

| Field | Meaning |
| --- | --- |
| `name` | The sentence for the results. |
| `that` | One of the conditions below. |
| `seconds` | How long it may take to come true. 0 if left out. |
| `otherwise` | The result if it doesn't: `fail` (the default), `warning` or `skip`. |
| `onlyIf` | A second condition. Without it, the check is skipped. |

Conditions look at the latest visit, which starts at the last `open`.

| Condition | True when |
| --- | --- |
| `{ "value": { "element": "score", "atLeast": 80 } }` | The value passes one test: `is`, `oneOf`, `noneOf`, `contains`, `empty`, `atLeast`, `below` or `sameAsLastVisit`. `atLeast` and `below` also take an element, such as `"masteryScore"`. |
| `{ "called": { "function": "setValue", "element": "exit", "value": "suspend" } }` | The course made this call and the LMS accepted it. `element` and `value` may be left out. |
| `{ "notCalled": { "function": "commit" } }` | It did not. |
| `{ "notWarned": ["finish-missing"] }` | The call log has none of these [warnings](../crates/track-server/README.md#findings). |
| `{ "noErrors": true }` | The LMS accepted every call. In SCORM 2004, reading a value that is not set yet gives error 403, which doesn't count here. |
| `{ "screen": { "shows": ["Well done"] } }` | The course shows one of these texts. |
| `{ "screen": { "sameAsLastVisit": true } }` | At least 80 percent of the words are the same as when the learner last left. |
| `{ "packageSets": "timeLimit" }` | The package itself gives the lesson a time limit, whatever `course` in the scenario says. |
| `{ "any": [ ... ] }` | Any one of several conditions is true. |

While the course is open, a value is what the course set. After `close` it is what the LMS saved, which can be less.

Use the neutral names below and the scenario works for every standard. The standard's own names, such as
`cmi.core.lesson_status`, work too. A check is skipped when the standard has no such thing.

- Elements: `completion`, `success`, `score`, `masteryScore`, `progress`, `completionThreshold`, `location`,
  `suspendData`, `entry`, `exit`, `learnerName`, `learnerId`, `sessionTime`, `totalTime`, `timeLimit`, `timeLimitAction`
  - `score` and `masteryScore` are in the standard's own scale: 0 to 100 in SCORM 1.2, -1 to 1 in SCORM 2004 and
    xAPI, and 0 to 1 in cmi5.
- Functions: `initialize`, `terminate`, `getValue`, `setValue`, `commit`

## cmi5 and xAPI

These courses send statements instead of making calls, so some words mean something else and others nothing at all.
Checks that use the latter are skipped.

| In a scenario | cmi5 | xAPI |
| --- | --- | --- |
| `completion` | `completed`, or else `incomplete` | The last `completion` in a statement's result |
| `success` | `passed`, `failed` or `unknown` | The last `success` in a statement's result |
| `score`, `progress` | From the last statement that had one | The same |
| `masteryScore` | From the course structure, or `course` in the scenario | None |
| `suspendData` | Every document that the course saved as state | The same |
| `initialize` | An `initialized` statement | The first request that the store accepts |
| `terminate`, `finish-missing` | A `terminated` statement | None |

xAPI doesn't make a course report `completion` or `success`. When no stored statement has one in its result, a check
that fails says so instead of showing an empty value.

`called` with `getValue`, `setValue` or `commit` is always skipped. From `course` in the scenario, cmi5 gets `masteryScore`,
`mode`, and `launchData` as its launch parameters; xAPI has no place for any of them. A scenario with a time limit can't
run on these courses, nor one with a mastery score on xAPI.

A cmi5 course that asks for a window of its own stays in Track's window during a scenario, so that Track can click in it.

A lesson on another website opens and closes in a scenario like any other, and what it reports is checked. A browser
doesn't let Track look into its page, though. A scenario that clicks or types can't run on it, `screen` checks are
skipped, and what you do there can't be replayed or saved.

## Lessons that are locked at first

A SCORM 2004 course can keep a lesson closed until the learner has done another one. A scenario starts as a new learner,
so it can't test such a lesson. The result is **Locked at first**, which doesn't count against the course.

## What Track can't repeat

- **Dragging.** The run stops there and says so.
- **Courses that open in a window of their own.** Track doesn't see clicks in that window.
- **Message boxes.** A person has to answer them each time.
- **Random questions.** Track clicks the same places again, whatever they say this time.
