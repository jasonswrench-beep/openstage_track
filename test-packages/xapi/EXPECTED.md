# Expected findings, xAPI

Written from [expected.json](expected.json) by `build-xapi.mjs`. Edit that file, not this one.
"None" means that any finding is a failure of the checker.

## Good packages

| Package | What it covers | Inspection finding | Run-time finding |
| --- | --- | --- | --- |
| [single-activity](good/single-activity.zip) | One activity to launch | none | none |
| [in-folder](good/in-folder.zip) | Everything is in one folder, which the convention for these packages allows | none | none |
| [several-activities](good/several-activities.zip) | A second activity that is only described, not launched | none | none |
| [save-and-read-state](good/save-and-read-state.zip) | Looks for a bookmark, saves one, and reads it back | none | none |

## Broken packages

| Package | The one defect | Inspection finding | Run-time finding |
| --- | --- | --- | --- |
| [manifest-malformed](broken/manifest-malformed.zip) | tincan.xml is not well-formed XML | `manifest-malformed` | not played |
| [manifest-not-alone-in-folder](broken/manifest-not-alone-in-folder.zip) | tincan.xml is in a folder, and there are files outside it | `manifest-not-at-root` | not played |
| [manifest-wrong-namespace](broken/manifest-wrong-namespace.zip) | The namespace is not the one for tincan.xml | `manifest-invalid` at tincan.xml line 2 (xmlns) | not played |
| [manifest-no-name](broken/manifest-no-name.zip) | The activity has no name | `manifest-invalid` at tincan.xml line 4 (https://example.com/course) | not played |
| [id-not-an-address](broken/id-not-an-address.zip) | The id of the activity is not a full address | `identifier-invalid` at tincan.xml line 4 (course) | not played |
| [launch-missing](broken/launch-missing.zip) | No activity has a launch address | `launch-missing` at tincan.xml line 4 (https://example.com/course) | not played |
| [launch-parameter-conflict](broken/launch-parameter-conflict.zip) | The launch address already has a parameter that the LMS adds | `launch-parameter-conflict` at tincan.xml line 7 (actor) | not played |
| [launch-file-missing](broken/launch-file-missing.zip) | The launch file is not in the package | `file-missing` at tincan.xml line 7 (index.html) | not played |
| [launch-file-wrong-case](broken/launch-file-wrong-case.zip) | The launch file is called Index.html | `file-case-mismatch` at tincan.xml line 7 (index.html) | not played |
| [runtime-no-statements](broken/runtime-no-statements.zip) | Sends nothing | none | `statements-missing` |
| [runtime-no-version-header](broken/runtime-no-version-header.zip) | Sends one request without the xAPI version | none | `version-header-missing` |
| [runtime-score-out-of-range](broken/runtime-score-out-of-range.zip) | Sends a scaled score of 90 instead of 0.9 | none | `statement-invalid` |
| [runtime-verb-not-an-address](broken/runtime-verb-not-an-address.zip) | Sends a verb whose id is not a full address | none | `statement-invalid` |
