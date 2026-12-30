# openstage-report

Turns what Track found out about a package into a test report, and writes it as HTML, PDF or JSON.
It doesn't need the window, so the window and a command line give the same report for the same results.

```rust
let report = Report::new(&Results {
    package: "course.zip",
    inspection: &openstage_inspect::inspect_file("course.zip")?,
    cannot_play: None,
    log: &[],       // what the author played by hand
    scenarios: &[], // openstage_scenario::RunResult
    created: &jiff::Zoned::now(),
    track_version: "0.1.0",
});
std::fs::write("report.pdf", report.write(Format::Pdf)?)?;
```

With a package already open, `Track::report` and `Track::save_report` in `crates/open-course` do this.
To see a report, run `cargo run --example report -- --sample course.zip report.html`, which adds
invented scenarios and play. Without `--sample` it has only the package checks.

## What a report says

- **Outcome.** `fail` if the package has an error, can't be played, or fails a scenario. `warning` if there
  is anything to look at. Otherwise `pass`. A scenario that the author stopped counts for nothing.
- **Package checks.** Every kind of check is listed, also those that found nothing. A check that Track could
  not reach, because the package is too broken, says so and never counts as passed. If a file or folder name keeps
  Track from unpacking the package, the name is listed under "File names work on every system", and "The zip opens and
  unpacks safely" fails too.
- **Scenarios.** Each run's checks and warnings, and a table by LMS profile when there are several.
- **Lessons played by hand.** The last status and score of each attempt, and each warning and failed call,
  once, with its first line in the call log and how often it happened.

The web page and PDF list at most 200 findings for one check. The JSON has them all.

## The JSON

It is `Report` in `src/lib.rs`. Field names, codes and outcomes are stable. `schemaVersion` goes up when a
change could break a program that reads it. New fields can appear without that.

## How it works

`src/document.rs` holds all the wording. `src/html.rs` and `src/report.typ` only lay it out, so the web page and
the PDF always say the same. A new finding code needs a place in `CHECKS` in `src/lib.rs` if no beginning there
fits it, and a test says so.

- **HTML.** One file with no script, which loads nothing. It follows the reader's light or dark theme and prints.
- **PDF.** Laid out and tagged by [Typst](https://typst.app), to PDF/UA-1. PDF/UA forbids characters that no font
  can show, so if a course uses one that this computer has no font for, the PDF is still tagged but doesn't claim PDF/UA.
- **Fonts.** The PDF uses Noto Sans from `fonts/`, then the computer's own fonts for other scripts. Never turn on
  Typst's `embedded-fonts` feature: one of those fonts is under the GPL.
- **Safety.** Text from a package is escaped in HTML and reaches Typst only as data. Typst can read nothing from the
  disk or the network except fonts. Characters that reverse the direction of text are replaced.
