# Test packages

Course packages with known contents, for testing OpenStage Track, with a folder for each standard.

| Path | What it is |
| --- | --- |
| [scorm12/EXPECTED.md](scorm12/EXPECTED.md) | Every package and the findings it should give, for reading |
| [scorm12/expected.json](scorm12/expected.json) | The same, for tests. Written by hand |
| scorm12/good | 8 packages that should give no findings |
| scorm12/broken | 33 packages with one defect each: 29 found by inspection, 4 found by playing the course |
| [scorm2004](scorm2004/EXPECTED.md) | The same for SCORM 2004, 2nd to 4th editions: 13 good packages and 26 broken ones, 6 of them found by playing |
| [cmi5/EXPECTED.md](cmi5/EXPECTED.md), [xapi/EXPECTED.md](xapi/EXPECTED.md) | The same for cmi5 and xAPI, 58 packages. Each folder has its own expected.json |
| [real](real/README.md) | Place for real exports from Author, Scroll and others |
| build.mjs, scorm2004/build.mjs, build-xapi.mjs | Build the zips and EXPECTED.md: for SCORM 1.2, for SCORM 2004, and for cmi5 and xAPI |
| finish.mjs | Writes or checks the files, for SCORM |
| zip.mjs | Writes the zips, for every standard |

## Using them in a test

For each entry in `expected.json`, compare the findings that Track gives with the ones listed.
A missing finding is a failure, and so is an extra one.

| Field | Meaning |
| --- | --- |
| `inspection` | Findings before the course is played |
| `runtime` | Findings when it is played; `null` means the package is not meant to be played |
| `code` | The finding's name |
| `subject` | The file, identifier or data element at fault; `null` means the test should not check it |
| `file`, `line` | Where the finding points; `null` means the test should not check it |
| `standard` | The standard and edition that Track should find. Only in SCORM 2004 |
| `play` | How to play a course that moves between its lessons by itself; without it, open each lesson in turn |
| `launches` | Each playable item, the address it opens, and the name of its call list in `sessions` |

A listed file that is missing or in the wrong case is reported at its `<file>` line. In
`sessions`, `{ "repeat": "x", "times": 4097 }` stands for a string of 4,097 x characters.
Each course makes all its calls as soon as it loads. For cmi5 and xAPI, `sessions` lists the
requests to the record store as the call log names them.

Identifier defects, and some reference defects, also break the manifest schema. Only the specific
finding is expected, not `manifest-invalid` as well.

## Changing them

Edit the standard's `build.mjs` and `expected.json`, then run, for example:

```
node test-packages/build.mjs
node test-packages/build.mjs --check
node test-packages/scorm2004/build.mjs
node test-packages/scorm2004/build.mjs --check
```

For cmi5 and xAPI, use `build-xapi.mjs` in the same way.

Do not unpack and re-zip a package by hand. Some have file names that Windows cannot store.

## Points to know

- **Missing metadata.** The SCORM 1.2 schema makes `<metadata>` optional. `metadata-missing`
  is expected because the Track specification asks for a metadata check. Whether SCORM 1.2
  itself requires it still has to be confirmed in the published Content Aggregation Model.
- **Schema files.** SCORM packages normally carry copies of the standard's `.xsd` files. These
  do not, because the IMS files have a copyright notice and no licence to redistribute them.
  Track should not report their absence here.
- **Zip bombs.** There is no oversized archive here. Tests for size limits should make their own.
