# openstage-inspect

Checks a SCORM 1.2, SCORM 2004, cmi5 or xAPI package before OpenStage Track plays it, following "Package inspection" in
the Track specification.

```rust
let report = openstage_inspect::inspect_file("course.zip")?;
for finding in &report.findings {
    println!("{:?} {:?}: {}", finding.file, finding.line, finding.message);
}
// The player needs the files on disk, and one of report.items to launch.
openstage_inspect::extract_file("course.zip", "empty-folder", &Default::default())?;
```

The manifest's name decides the standard: `cmi5.xml`, `imsmanifest.xml` or `tincan.xml`. If a
package has more than one, one in its proper place comes first, then cmi5, SCORM and xAPI in that
order. `report.course` and each item's `activity` are filled in for cmi5 and xAPI only.

A file whose name ends in `.xml` is taken as a cmi5 course structure without a zip, which cmi5 allows. All its lessons
must have whole addresses. `extract_file` then leaves the folder empty.

To see a report as JSON, run `cargo run --example inspect course.zip`.

## Findings

Each finding has a code, a severity, a message, and where possible the file, line and subject
(the path or identifier at fault). One defect should give one finding, so a problem that follows
from another is left out.

| Code | Meaning |
| --- | --- |
| `zip-invalid` | Not a zip, or an entry is damaged, encrypted, repeated or overlapping |
| `zip-unsafe-path` | An entry would unpack outside the package, or is a link |
| `zip-limit-exceeded` | Larger than the limits below |
| `path-too-long` (warning) | Over 200 characters |
| `path-illegal-character` | A file or empty folder whose name Windows refuses, or a backslash |
| `path-case-collision` | Two files whose names differ only in case |
| `manifest-missing`, `manifest-not-at-root` | No manifest, or an XML file that isn't a course structure, or it is in a subfolder, or there are several courses in subfolders |
| `manifest-malformed` | Not well-formed XML |
| `manifest-invalid` | Breaks the schema (error) or a SCORM rule beyond it (warning) |
| `metadata-missing` | No schema name or version. A warning in SCORM 1.2 |
| `identifier-duplicate`, `identifier-invalid` | Used twice, or not a legal XML ID (in cmi5 and xAPI, not a full address) |
| `reference-unresolved` | Points at an identifier that doesn't exist |
| `reference-outside-package` | A file reference that leaves the package |
| `file-missing`, `file-case-mismatch` | Not in the package, or there with different case. Also a lesson without a whole address when there is no zip |
| `launch-missing` | An item, or the whole package, has nothing to open |
| `launch-not-loadable` | The launch file is empty |
| `launch-parameter-conflict` | The launch address of a cmi5 or xAPI activity already has a parameter that the LMS adds |
| `sequencing-unreachable` (warning) | SCORM 2004: choice and flow are both off for a group of items, so nothing in it can be opened |

## Standards

`Report::standard` is the standard and edition found. The schema version decides: `CAM 1.3` is SCORM 2004 2nd edition,
`2004 3rd Edition` and `2004 4th Edition` are what they say, and anything else in a SCORM 2004 namespace is checked as the
4th edition, which allows the most. For SCORM 2004, `Report::courses` holds the activity tree with its sequencing rules,
defaults filled in, for the player.

For SCORM 2004 the same checks run against that edition's schemas, and also:

- every element and attribute of `imsss`, `adlseq`, `adlnav` and `adlcp`: names, order, values and ranges;
- parts that came with a later edition, such as `<adlcp:data>` in a 3rd edition course;
- objectives that rules refer to, and shared rules that `IDRef` names.

## Handling untrusted packages

Inspection writes nothing to disk. `extract_file` checks the whole zip first, refuses unsafe ones
outright, and only writes to an empty folder. Real unpacked bytes are counted, because the sizes a
zip declares can be false. By default a package can have 50,000 entries, 2 GiB in one file, 4 GiB
in total and a 16 MiB manifest. A manifest with a DOCTYPE is refused, and nothing is fetched from
the network.

## Limits of the checks

- The rules restate `imscp_rootv1p1p2.xsd` and `adlcp_rootv1p2.xsd` in Rust, and for SCORM 2004 `imscp_v1p1`,
  `adlcp_v1p3`, `adlseq_v1p3`, `adlnav_v1p3` and `imsss_v1p0`. Learning object
  metadata and vendor extensions are not checked.
- These are warnings until they are confirmed in the SCORM 1.2 Content Aggregation Model: missing
  metadata, titles, `adlcp:scormtype`, or default organization, and a resource type other than
  `webcontent`.
- For cmi5, the rules restate `CourseStructure.xsd` from the published specification. xAPI itself
  defines no packages, so `tincan.xml` is checked against the published convention for it.
- SCORM 1.2 gives no path length limit. 200 is this library's choice and can be changed in `Limits`.
- Manifests inside the manifest are not read in SCORM 2004.
- Files that are in the zip but not in the manifest are not reported.
