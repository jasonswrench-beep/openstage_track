# Expected findings, SCORM 1.2

Written from [expected.json](expected.json) by `build.mjs`. Edit that file, not this one.
"None" means that any finding is a failure of the checker.

## Good packages

| Package | What it covers | Inspection finding | Run-time finding |
| --- | --- | --- | --- |
| [single-sco](good/single-sco.zip) | One lesson and one handout. Every broken package starts from this one. | none | none |
| [multiple-scos](good/multiple-scos.zip) | Nested items, two lessons, an asset item, shared files through a dependency, `xml:base` on two levels, and all five ADL item elements. | none | none |
| [launch-parameters](good/launch-parameters.zip) | An item with launch parameters, which are not part of the file name. | none | none |
| [spaces-in-names](good/spaces-in-names.zip) | A file name with a space, written as `%20` in the manifest. | none | none |
| [accented-names](good/accented-names.zip) | A file name with accents, percent-encoded in the manifest and UTF-8 in the zip. | none | none |
| [external-link](good/external-link.zip) | A resource on another website, which is not a missing file. | none | none |
| [compressed-with-folders](good/compressed-with-folders.zip) | Compressed entries and separate folder entries. The other packages store files uncompressed. | none | none |
| [byte-order-mark](good/byte-order-mark.zip) | A manifest that starts with a UTF-8 byte order mark, as some Windows tools write it. | none | none |

## Broken packages

| Package | The one defect | Inspection finding | Run-time finding |
| --- | --- | --- | --- |
| [zip-truncated](broken/zip-truncated.zip) | The second half of the zip is cut off. | `zip-invalid` | not played |
| [zip-not-a-zip](broken/zip-not-a-zip.zip) | A web page renamed to `.zip`. | `zip-invalid` | not played |
| [zip-unsafe-path](broken/zip-unsafe-path.zip) | An extra entry that would unpack outside the package folder. | `zip-unsafe-path` (../outside.html) | not played |
| [zip-backslash-path](broken/zip-backslash-path.zip) | A zip entry that uses a backslash as the folder separator. | `path-illegal-character` (extras\handout.html) | not played |
| [manifest-missing](broken/manifest-missing.zip) | There is no `imsmanifest.xml` anywhere. | `manifest-missing` (imsmanifest.xml) | not played |
| [published-for-web](broken/published-for-web.zip) | A course published for the web, in a folder, with no manifest. | `manifest-missing` (imsmanifest.xml) | not played |
| [zip-in-a-zip](broken/zip-in-a-zip.zip) | The real package is a zip inside this zip. | `manifest-missing` (imsmanifest.xml) | not played |
| [several-courses](broken/several-courses.zip) | Two whole courses, each in a folder. | `manifest-not-at-root` | not played |
| [manifest-in-subfolder](broken/manifest-in-subfolder.zip) | The whole course sits one folder down. | `manifest-not-at-root` (course/imsmanifest.xml) | not played |
| [manifest-wrong-case](broken/manifest-wrong-case.zip) | The manifest is named `IMSManifest.xml`. | `file-case-mismatch` (IMSManifest.xml) | not played |
| [manifest-malformed](broken/manifest-malformed.zip) | A `<title>` is never closed. The parser notices at the next closing tag. | `manifest-malformed` at imsmanifest.xml line 14 | not played |
| [manifest-elements-out-of-order](broken/manifest-elements-out-of-order.zip) | `<resources>` comes before `<organizations>`. | `manifest-invalid` at imsmanifest.xml line 9 (resources) | not played |
| [manifest-resource-type-missing](broken/manifest-resource-type-missing.zip) | A resource has no `type` attribute. | `manifest-invalid` at imsmanifest.xml line 25 (RES-2) | not played |
| [manifest-scormtype-wrong-case](broken/manifest-scormtype-wrong-case.zip) | `adlcp:scormtype` is `SCO` instead of `sco`. | `manifest-invalid` at imsmanifest.xml line 18 (RES-1) | not played |
| [metadata-missing](broken/metadata-missing.zip) | The manifest has no `<metadata>`, so nothing states the SCORM version. | `metadata-missing` (metadata) | not played |
| [identifier-duplicate-item](broken/identifier-duplicate-item.zip) | Two items share one identifier. | `identifier-duplicate` at imsmanifest.xml line 15 (ITEM-1) | not played |
| [identifier-duplicate-across-elements](broken/identifier-duplicate-across-elements.zip) | An item reuses the identifier of the manifest itself. | `identifier-duplicate` at imsmanifest.xml line 12 (MANIFEST-1) | not played |
| [identifier-starts-with-digit](broken/identifier-starts-with-digit.zip) | An identifier starts with a digit. | `identifier-invalid` at imsmanifest.xml line 12 (1-ITEM) | not played |
| [identifier-contains-space](broken/identifier-contains-space.zip) | An identifier contains a space. | `identifier-invalid` at imsmanifest.xml line 12 (ITEM 1) | not played |
| [reference-item-unresolved](broken/reference-item-unresolved.zip) | An item points at a resource that does not exist. | `reference-unresolved` at imsmanifest.xml line 15 (RES-9) | not played |
| [reference-dependency-unresolved](broken/reference-dependency-unresolved.zip) | A dependency points at a resource that does not exist. | `reference-unresolved` at imsmanifest.xml line 23 (RES-9) | not played |
| [reference-default-organization-unresolved](broken/reference-default-organization-unresolved.zip) | The default organization does not exist. | `reference-unresolved` at imsmanifest.xml line 9 (ORG-9) | not played |
| [file-missing](broken/file-missing.zip) | A listed file is not in the zip. | `file-missing` at imsmanifest.xml line 26 (extras/handout.html) | not played |
| [file-missing-launch](broken/file-missing-launch.zip) | The launch file is not in the zip. | `file-missing` at imsmanifest.xml line 19 (index.html) | not played |
| [file-wrong-case](broken/file-wrong-case.zip) | The zip has `extras/Handout.html`. | `file-case-mismatch` at imsmanifest.xml line 26 (extras/handout.html) | not played |
| [file-wrong-case-folder](broken/file-wrong-case-folder.zip) | The zip has `Extras/handout.html`. | `file-case-mismatch` at imsmanifest.xml line 26 (extras/handout.html) | not played |
| [file-wrong-case-launch](broken/file-wrong-case-launch.zip) | The zip has `Index.html`. | `file-case-mismatch` at imsmanifest.xml line 19 (index.html) | not played |
| [path-too-long](broken/path-too-long.zip) | A path of 324 characters, past the 260 that Windows allows by default. | `path-too-long` (a-folder-name-that-is-exactly-fifty-characters-long/a-folder-name-that-is-exactly-fifty-characters-long/a-folder-name-that-is-exactly-fifty-characters-long/a-folder-name-that-is-exactly-fifty-characters-long/a-folder-name-that-is-exactly-fifty-characters-long/a-folder-name-that-is-exactly-fifty-characters-long/handout.html) | not played |
| [path-illegal-character](broken/path-illegal-character.zip) | A file name contains a colon, which Windows does not allow. | `path-illegal-character` (extras/part:1.html) | not played |
| [launch-no-href](broken/launch-no-href.zip) | The lesson's resource names no launch file. | `launch-missing` at imsmanifest.xml line 18 (RES-1) | not played |
| [launch-no-item](broken/launch-no-item.zip) | No item points at a resource, so nothing can be launched. | `launch-missing` (ORG-1) | not played |
| [launch-file-empty](broken/launch-file-empty.zip) | The launch file is there but has no content. | `launch-not-loadable` (index.html) | not played |
| [runtime-suspend-data-too-long](broken/runtime-suspend-data-too-long.zip) | Suspend data of 4,097 characters. The limit is 4,096. | none | `value-too-long` (cmi.suspend_data) |
| [runtime-lesson-location-too-long](broken/runtime-lesson-location-too-long.zip) | A lesson location of 256 characters. The limit is 255. | none | `value-too-long` (cmi.core.lesson_location) |
| [runtime-score-out-of-range](broken/runtime-score-out-of-range.zip) | A score of 150. The range is 0 to 100. | none | `value-out-of-range` (cmi.core.score.raw) |
| [runtime-no-finish](broken/runtime-no-finish.zip) | The course never calls `LMSFinish`. | none | `finish-missing` (LMSFinish) |
