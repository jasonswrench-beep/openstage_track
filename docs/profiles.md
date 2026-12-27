# LMS profile files

Real systems differ in how strictly they follow the standards. A profile is a JSON file that makes Track behave like one
kind of system. It holds only data, so anyone can write one. Choose **Add file** in the scenario bar to use it. The
built-in ones are in [`crates/scenario/profiles`](../crates/scenario/profiles), and
more are in the [profile library](../profiles).

Profiles are about how a system answers SCORM calls, so they don't apply to cmi5 and xAPI courses.

```json
{
  "id": "small-suspend-data",
  "name": "Small suspend data",
  "description": "Keeps the first 1,000 characters of suspend data.",
  "behavior": {
    "overLimit": "truncate",
    "limits": { "cmi.suspend_data": 1000 }
  }
}
```

What you leave out follows the standard. A misspelled field is refused.

| Field in `behavior` | Values, with the default first |
| --- | --- |
| `overLimit` | Text over its limit: `warn` keeps it and adds a warning, `truncate` cuts it off and tells the course that all is well, `reject` refuses it. |
| `lengthIn` | What limits count: `characters` or `bytes`. |
| `limits` | Text limits that differ from the standard's, by element. |
| `unsupported` | Elements that the system lacks. The name of a group, such as `cmi.interactions`, covers everything in it. |
| `ignoredChanges` | Changes that the system accepts and then doesn't make, such as `{ "element": "cmi.core.lesson_status", "from": ["passed"], "to": ["incomplete"] }`. Leave out `from` or `to` to cover every value. |
| `callOrder` | `strict` refuses calls before the course starts and after it finishes. `lenient` accepts them. |
| `scoreDecidesStatus` | `true`: the system sets passed or failed by comparing the score to the mastery score. In SCORM 2004 this is the score to pass in the manifest. |
| `completeOnTerminate` | `true`: a lesson that finishes without a status counts as completed. In SCORM 2004 it also counts as passed. |
| `save` | When values are saved: `commit` (at each commit and at the end), `always` (at once) or `terminate` (only if the course finishes properly). |
| `keepWithoutSuspend` | `true`: the learner's place survives even if the course didn't ask to be resumed. |

Elements have the names that the course uses, with `n` for a number, as in `cmi.objectives.n.id`. SCORM 1.2 and SCORM 2004
have different names, so list both if a profile is for both. A name that a standard doesn't have does nothing there.

## Share it

The [profile library](../profiles/README.md) collects profiles from everyone, and says how to add yours. Please describe
behavior rather than name a product, and base it on something you have seen the system do.
