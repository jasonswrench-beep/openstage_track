# Real exports

The specification asks for known-good packages from OpenStage Author, OpenStage Scroll and
public sample content. None are here yet. Put each zip in this folder under the name shown.

| File name | Export from | What the course should have |
| --- | --- | --- |
| `author-basic-scorm12.zip` | OpenStage Author | A short course with a few pages and no quiz |
| `author-quiz-scorm12.zip` | OpenStage Author | A quiz with a passing score |
| `author-media-scorm12.zip` | OpenStage Author | Images, audio or video, and a file name with spaces or accents |
| `scroll-basic-scorm12.zip` | OpenStage Scroll | A short course with no quiz |
| `scroll-quiz-scorm12.zip` | OpenStage Scroll | A quiz with a passing score |

Skip a row if the tool cannot make that export. SCORM 2004 and cmi5 versions of the same
courses will be useful when Track reaches those phases.

Before adding a package:

- Use made-up course content. Leave out anything private, such as names or unpublished material.
- Export it straight from the tool and do not re-zip it, so that the packaging is tested too.
- Note the tool's version, and write the expected result by hand in `expected.json` in this
  folder, in the same form as `scorm12/expected.json`. A real export can have real problems, so
  look into any finding before assuming that Track is wrong.

Public samples need a licence that allows them to be stored here. Otherwise, link to them.
