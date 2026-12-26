//! Checks a package and writes its report. The file's ending picks the type:
//! `cargo run --example report course.zip report.pdf`
//!
//! With `--sample`, adds invented scenarios and play, to see every part.

use std::error::Error;
use std::path::Path;

use openstage_report::{Format, Report, Results};

#[path = "../tests/sample/mod.rs"]
mod sample;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let with_sample = args.iter().any(|arg| arg == "--sample");
    args.retain(|arg| arg != "--sample");
    let [package, output] = args.as_slice() else {
        return Err("give a package and the file to write".into());
    };
    let (package, output) = (Path::new(package), Path::new(output));
    let format = Format::of(output).ok_or("the file must end in .html, .pdf or .json")?;

    let (log, scenarios) = if with_sample {
        (sample::log(), sample::scenarios())
    } else {
        Default::default()
    };
    let report = Report::new(&Results {
        package: &package.file_name().unwrap_or_default().to_string_lossy(),
        inspection: &openstage_inspect::inspect_file(package)?,
        cannot_play: None,
        log: &log,
        scenarios: &scenarios,
        created: &jiff::Zoned::now(),
        track_version: "example",
    });
    std::fs::write(output, report.write(format)?)?;
    Ok(())
}
