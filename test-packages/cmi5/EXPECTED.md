# Expected findings, cmi5

Written from [expected.json](expected.json) by `build-xapi.mjs`. Edit that file, not this one.
"None" means that any finding is a failure of the checker.

## Good packages

| Package | What it covers | Inspection finding | Run-time finding |
| --- | --- | --- | --- |
| [single-au](good/single-au.zip) | One lesson with an objective, a mastery score and launch parameters | none | none |
| [blocks](good/blocks.zip) | Blocks inside each other, three lessons with different rules, and a launch address with parameters of its own | none | none |
| [own-window](good/own-window.zip) | A lesson that asks for a window of its own | none | none |
| [extra-statements-and-state](good/extra-statements-and-state.zip) | Saves a bookmark, and sends a statement with a verb that is not one of those cmi5 defines | none | none |
| [with-scorm-manifest](good/with-scorm-manifest.zip) | Also has a SCORM manifest, which must be passed over | none | none |

## Broken packages

| Package | The one defect | Inspection finding | Run-time finding |
| --- | --- | --- | --- |
| [manifest-malformed](broken/manifest-malformed.zip) | The course structure is not well-formed XML | `manifest-malformed` | not played |
| [manifest-in-folder](broken/manifest-in-folder.zip) | cmi5.xml is in a folder | `manifest-not-at-root` | not played |
| [manifest-wrong-case](broken/manifest-wrong-case.zip) | The course structure is called CMI5.xml | `file-case-mismatch` | not played |
| [manifest-wrong-namespace](broken/manifest-wrong-namespace.zip) | The namespace is not the one for cmi5 | `manifest-invalid` at cmi5.xml line 2 (xmlns) | not played |
| [manifest-no-description](broken/manifest-no-description.zip) | A lesson has no description, which cmi5 requires | `manifest-invalid` at cmi5.xml line 13 (https://example.com/course/lesson-1) | not played |
| [manifest-wrong-order](broken/manifest-wrong-order.zip) | The url comes after launchParameters | `manifest-invalid` at cmi5.xml line 18 (url) | not played |
| [manifest-move-on-unknown](broken/manifest-move-on-unknown.zip) | moveOn is not one of the words that cmi5 allows | `manifest-invalid` at cmi5.xml line 13 (https://example.com/course/lesson-1) | not played |
| [manifest-mastery-score-percent](broken/manifest-mastery-score-percent.zip) | masteryScore is 80 instead of 0.8 | `manifest-invalid` at cmi5.xml line 13 (https://example.com/course/lesson-1) | not played |
| [id-not-an-address](broken/id-not-an-address.zip) | The id of a lesson is not a full address | `identifier-invalid` at cmi5.xml line 13 (lesson-1) | not played |
| [id-duplicate](broken/id-duplicate.zip) | A lesson has the same id as the course | `identifier-duplicate` at cmi5.xml line 13 (https://example.com/course) | not played |
| [objective-unresolved](broken/objective-unresolved.zip) | A lesson points to an objective that the course does not list | `reference-unresolved` at cmi5.xml line 16 (https://example.com/course/objective-9) | not played |
| [launch-empty](broken/launch-empty.zip) | The url of a lesson is empty | `launch-missing` at cmi5.xml line 17 (https://example.com/course/lesson-1) | not played |
| [launch-outside-package](broken/launch-outside-package.zip) | The url leads out of the package | `reference-outside-package` at cmi5.xml line 17 (../index.html) | not played |
| [launch-parameter-conflict](broken/launch-parameter-conflict.zip) | The url already has a parameter that the LMS adds | `launch-parameter-conflict` at cmi5.xml line 17 (registration) | not played |
| [launch-file-missing](broken/launch-file-missing.zip) | The launch file is not in the package | `file-missing` at cmi5.xml line 17 (index.html) | not played |
| [launch-file-wrong-case](broken/launch-file-wrong-case.zip) | The launch file is called Index.html | `file-case-mismatch` at cmi5.xml line 17 (index.html) | not played |
| [launch-file-empty](broken/launch-file-empty.zip) | The launch file is empty | `launch-not-loadable` at cmi5.xml line 17 (index.html) | not played |
| [runtime-token-never-fetched](broken/runtime-token-never-fetched.zip) | Never asks for its authorization token | none | `token-not-fetched` |
| [runtime-token-fetched-twice](broken/runtime-token-fetched-twice.zip) | Asks for its token twice | none | `token-fetched-twice` |
| [runtime-token-without-basic](broken/runtime-token-without-basic.zip) | Sends one request without the word Basic before the token | none | `authorization-wrong` |
| [runtime-no-version-header](broken/runtime-no-version-header.zip) | Sends one request without the xAPI version | none | `version-header-missing` |
| [runtime-launch-data-not-read](broken/runtime-launch-data-not-read.zip) | Never reads LMS.LaunchData, so its two statements lack what the LMS put there | none | `context-template-missing`<br>`context-template-missing`<br>`launch-data-not-read` |
| [runtime-preferences-not-read](broken/runtime-preferences-not-read.zip) | Never reads the learner's preferences | none | `preferences-not-read` |
| [runtime-no-initialized](broken/runtime-no-initialized.zip) | Never sends initialized, so its three statements are refused | none | `initialized-not-first`<br>`initialized-not-first`<br>`initialized-not-first`<br>`initialized-missing` |
| [runtime-no-terminated](broken/runtime-no-terminated.zip) | Never sends terminated | none | `terminated-missing` |
| [runtime-after-terminated](broken/runtime-after-terminated.zip) | Sends completed after terminated | none | `statement-after-terminated` |
| [runtime-passed-and-failed](broken/runtime-passed-and-failed.zip) | Sends failed and then passed in one session | none | `passed-and-failed` |
| [runtime-completed-twice](broken/runtime-completed-twice.zip) | Sends completed twice | none | `verb-repeated` |
| [runtime-passed-below-mastery](broken/runtime-passed-below-mastery.zip) | Sends passed with a score below the mastery score | none | `score-against-mastery` |
| [runtime-mastery-score-not-repeated](broken/runtime-mastery-score-not-repeated.zip) | Sends passed without the mastery score in its context | none | `mastery-score-missing` |
| [runtime-no-duration](broken/runtime-no-duration.zip) | Sends completed without a duration | none | `duration-missing` |
| [runtime-no-category](broken/runtime-no-category.zip) | Sends completed without the category that makes it count | none | `category-missing` |
| [runtime-no-context-template](broken/runtime-no-context-template.zip) | Sends completed without the context from LMS.LaunchData | none | `context-template-missing` |
| [runtime-publisher-id-as-object](broken/runtime-publisher-id-as-object.zip) | Uses the lesson's id from cmi5.xml instead of the activityId from the launch address | none | `object-wrong` |
| [runtime-timestamp-not-utc](broken/runtime-timestamp-not-utc.zip) | Sends completed with a time that is not in UTC | none | `timestamp-not-utc` |
| [runtime-statement-invalid](broken/runtime-statement-invalid.zip) | Sends completed with a duration that is not in the ISO 8601 form | none | `statement-invalid` |
