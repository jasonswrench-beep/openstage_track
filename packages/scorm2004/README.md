# SCORM 2004

Emulates the LMS side of SCORM 2004, 2nd, 3rd and 4th editions: the API that the course calls, its data model, and
the sequencing that decides which lesson opens next. The player page in `packages/scorm12` includes it, so after a
change here, run `npm run build` there and commit the result.

| File | What it does |
| --- | --- |
| `src/api.ts` | `window.API_1484_11` and its error codes |
| `src/model.ts`, `src/datatypes.ts` | The elements, their types, limits and defaults |
| `src/sequencing.ts`, `src/tracking.ts` | The sequencing rules, and what they know about the learner |
| `src/visit.ts` | Carries one lesson's results over to the next page load |
| `src/player.ts` | The part of the player page: opens the lesson and shows the navigation buttons |

`crates/inspect` reads the activity tree from the manifest. `crates/track-server` remembers the learner's state.

## What sequencing covers

The Track specification asks for "simple" sequencing without listing behaviors. **This selection is Claude's choice, not
the specification's.** It covers what a course needs to control the order of its lessons, and leaves out what depends on
chance or on the calendar, because a test should give the same result each time.

| Covered | |
| --- | --- |
| Moving around | Start, resume, continue, previous, choice, exit, abandon, suspend all, exit all, and jump (4th edition) |
| Control modes | Choice, choice exit, flow, forward only, and whether earlier attempts count |
| Rules | Conditions before, after and at the exit of a lesson, with every action |
| Limits | Number of attempts |
| Rollup | Rules, weights, and ADL's rollup considerations |
| Objectives | Local and global, with a passing score, and the 4th edition's extra values |
| Choice limits | `constrainChoice` and `preventActivation` |
| Shared data | `adl.data` (4th edition) |
| Learner interface | `hideLMSUI` |

| Not covered | What Track does instead |
| --- | --- |
| Random order and random selection of lessons | Keeps the order of the manifest. If the course selects some of its lessons, the first ones are used |
| Time limits and date ranges | Conditions about them count as unknown. The course can read `cmi.max_time_allowed`, but Track doesn't end a lesson |
| Auxiliary resources | Ignored |
| Manifests inside the manifest | Each is a course of its own in the package pane. An item that stands for one is left out |

## Differences between the editions

| | 2nd | 3rd | 4th |
| --- | --- | --- | --- |
| Limit of `cmi.suspend_data` | 4,000 | 64,000 | 64,000 |
| Continuing past the last lesson | Refused | Ends the course | Ends the course |
| `suspendAll` as a navigation request | No | Yes | Yes |
| `jump`, `adl.data`, progress that counts towards the whole course | No | No | Yes |

## Choices where the standard is open

- **A status that Track overrules.** With a passing score in the manifest, the score decides whether the lesson is
  passed. If the course says something else and never sends a score that agrees, the log warns with `status-overridden`
  when the course ends.
- **Losing the learner's place.** Without `cmi.exit` set to `suspend`, the next visit is a new attempt. If the course
  had saved a place, the log warns with `data-not-resumed`.
- **Ending without `Terminate`.** Data that was saved is kept and the attempt continues at the next visit.
- **Choosing a lesson in the window** is a choice request. If the course's rules refuse it, Track says why and stays
  where it was.

## Sources

ADL's SCORM 2004 books: Run-Time Environment, Sequencing and Navigation, and Content Aggregation Model, with the 3rd
Edition Impact Summary and the 4th Edition Testing Requirements. The published schemas (`imsss`, `adlseq`, `adlnav`,
`adlcp_v1p3`) give the defaults. Process names in the code, such as SB.2.9, are the standard's own.
