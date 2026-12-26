# Expected findings, SCORM 2004

Written from [expected.json](expected.json) by `build.mjs`. Edit that file, not this one.
"None" means that any finding is a failure of the checker.

## Good packages

| Package | What it covers | Inspection finding | Run-time finding |
| --- | --- | --- | --- |
| [single-sco-2nd](good/single-sco-2nd.zip) | One lesson with a passing score and an attempt limit, and one handout. The 2nd edition packages below start from this one. | none | none |
| [single-sco-3rd](good/single-sco-3rd.zip) | One lesson with a passing score and an attempt limit, and one handout. The 3rd edition packages below start from this one. | none | none |
| [single-sco-4th](good/single-sco-4th.zip) | One lesson with a passing score and an attempt limit, and one handout. The 4th edition packages below start from this one. | none | none |
| [unlocked-lesson-2nd](good/unlocked-lesson-2nd.zip) | The second lesson opens only once the first is passed, through a global objective. | none | none |
| [unlocked-lesson-3rd](good/unlocked-lesson-3rd.zip) | The second lesson opens only once the first is passed, through a global objective. | none | none |
| [unlocked-lesson-4th](good/unlocked-lesson-4th.zip) | The second lesson opens only once the first is passed, through a global objective. | none | none |
| [navigation-requests-2nd](good/navigation-requests-2nd.zip) | Lessons open in order only. The first asks for the next one, and the second one ends the course. | none | none |
| [navigation-requests-3rd](good/navigation-requests-3rd.zip) | Lessons open in order only. The first asks for the next one, and the second one ends the course. | none | none |
| [navigation-requests-4th](good/navigation-requests-4th.zip) | Lessons open in order only. The first asks for the next one, and the second one ends the course. | none | none |
| [navigation-buttons](good/navigation-buttons.zip) | Lessons open in order only, with the player's own buttons. The second lesson hides Previous. | none | none |
| [shared-data](good/shared-data.zip) | The first lesson writes to a shared data store, and the second reads it. | none | none |
| [shared-sequencing](good/shared-sequencing.zip) | Two lessons take their rules from a `sequencingCollection`. | none | none |
| [every-element](good/every-element.zip) | Every ADL item element, and the sequencing parts that ADL adds. | none | none |

## Broken packages

| Package | The one defect | Inspection finding | Run-time finding |
| --- | --- | --- | --- |
| [metadata-missing](broken/metadata-missing.zip) | No `<metadata>`, so the edition is not stated. | `metadata-missing` at imsmanifest.xml line 2 (metadata) | none |
| [schemaversion-unknown](broken/schemaversion-unknown.zip) | The schema version is "2004 5th Edition". | `manifest-invalid` at imsmanifest.xml line 10 (schemaversion) | none |
| [namespace-from-1.2](broken/namespace-from-1.2.zip) | The content packaging namespace of SCORM 1.2. | `manifest-invalid` at imsmanifest.xml line 2 | none |
| [scormtype-lowercase](broken/scormtype-lowercase.zip) | `adlcp:scormtype`, as SCORM 1.2 spells it, in place of `adlcp:scormType`. | `manifest-invalid` at imsmanifest.xml line 37 (RES-1) | none |
| [mastery-score-from-1.2](broken/mastery-score-from-1.2.zip) | `<adlcp:masteryscore>`, which SCORM 2004 replaced with an objective. | `manifest-invalid` at imsmanifest.xml line 17 (masteryscore) | none |
| [time-limit-action-unknown](broken/time-limit-action-unknown.zip) | `<adlcp:timeLimitAction>` is "stop". | `manifest-invalid` at imsmanifest.xml line 17 (timeLimitAction) | none |
| [organization-empty](broken/organization-empty.zip) | A second organization without items. | `manifest-invalid` at imsmanifest.xml line 35 (ORG-2) | none |
| [file-missing](broken/file-missing.zip) | The handout is not in the zip. | `file-missing` at imsmanifest.xml line 45 (extras/handout.html) | none |
| [reference-item-unresolved](broken/reference-item-unresolved.zip) | An item points to a resource that does not exist. | `reference-unresolved` at imsmanifest.xml line 34 (RES-9) | none |
| [edition-shared-data-in-3rd](broken/edition-shared-data-in-3rd.zip) | `<adlcp:data>`, which came with the 4th edition. | `manifest-invalid` at imsmanifest.xml line 17 (data) | none |
| [edition-completion-threshold-in-3rd](broken/edition-completion-threshold-in-3rd.zip) | An attribute of `<adlcp:completionThreshold>` that came with the 4th edition. | `manifest-invalid` at imsmanifest.xml line 17 (minProgressMeasure) | none |
| [edition-hide-suspend-all-in-2nd](broken/edition-hide-suspend-all-in-2nd.zip) | Hides the `suspendAll` button, which came with the 3rd edition. | `manifest-invalid` at imsmanifest.xml line 19 (hideLMSUI) | none |
| [sequencing-condition-unknown](broken/sequencing-condition-unknown.zip) | A rule with a condition that SCORM does not have. | `manifest-invalid` at imsmanifest.xml line 21 (condition) | none |
| [sequencing-attribute-wrong-case](broken/sequencing-attribute-wrong-case.zip) | `attemptlimit` in place of `attemptLimit`. | `manifest-invalid` at imsmanifest.xml line 26 (attemptlimit) | none |
| [sequencing-measure-out-of-range](broken/sequencing-measure-out-of-range.zip) | A passing score of 80. The range is -1 to 1. | `manifest-invalid` at imsmanifest.xml line 29 (minNormalizedMeasure) | not played |
| [sequencing-elements-out-of-order](broken/sequencing-elements-out-of-order.zip) | `<imsss:limitConditions>` comes before `<imsss:sequencingRules>`. | `manifest-invalid` at imsmanifest.xml line 18 (limitConditions) | none |
| [sequencing-objective-unresolved](broken/sequencing-objective-unresolved.zip) | A rule about an objective that the activity does not have. | `reference-unresolved` at imsmanifest.xml line 21 (OBJ-9) | none |
| [sequencing-objective-duplicate](broken/sequencing-objective-duplicate.zip) | Two objectives of one activity have the same ID. | `identifier-duplicate` at imsmanifest.xml line 31 (OBJ-1) | none |
| [sequencing-shared-unresolved](broken/sequencing-shared-unresolved.zip) | Rules taken from a shared set that does not exist. | `reference-unresolved` at imsmanifest.xml line 17 (NOT-THERE) | none |
| [sequencing-unreachable](broken/sequencing-unreachable.zip) | Choice and flow are both off for a module, so nothing in it can be opened. | `sequencing-unreachable` at imsmanifest.xml line 18 (MODULE-1) | not played |
| [runtime-suspend-data-too-long-2nd](broken/runtime-suspend-data-too-long-2nd.zip) | Suspend data of 4,001 characters. The 2nd edition's limit is 4,000. | none | `value-too-long` (cmi.suspend_data) |
| [runtime-suspend-data-too-long-4th](broken/runtime-suspend-data-too-long-4th.zip) | Suspend data of 64,001 characters. The limit is 64,000. | none | `value-too-long` (cmi.suspend_data) |
| [runtime-location-too-long](broken/runtime-location-too-long.zip) | A location of 1,001 characters. The limit is 1,000. | none | `value-too-long` (cmi.location) |
| [runtime-score-out-of-range](broken/runtime-score-out-of-range.zip) | A scaled score of 90. The range is -1 to 1, so the LMS refuses it, and without a score the "passed" does not count. | none | `value-out-of-range` (cmi.score.scaled)<br>`status-overridden` (cmi.success_status) |
| [runtime-status-overridden](broken/runtime-status-overridden.zip) | The course says "passed" with a score below the passing score. | none | `status-overridden` (cmi.success_status) |
| [runtime-no-terminate](broken/runtime-no-terminate.zip) | The course never calls `Terminate`. | none | `finish-missing` (Terminate) |
