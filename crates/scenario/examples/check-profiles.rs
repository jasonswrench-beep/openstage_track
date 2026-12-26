//! Checks the profile library: `cargo run --example check-profiles`. On GitHub, each problem also shows beside the file.

use std::path::Path;
use std::process::ExitCode;

use openstage_scenario::check_library;

fn main() -> ExitCode {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profiles");
    let (count, problems) = match check_library(&folder) {
        Ok(checked) => checked,
        Err(error) => {
            eprintln!("The profiles folder can't be read: {error}");
            return ExitCode::FAILURE;
        }
    };
    let on_github = std::env::var_os("GITHUB_ACTIONS").is_some();
    for problem in &problems {
        let line = problem.line.unwrap_or(1);
        println!("profiles/{}: {}", problem.file, problem.message);
        if on_github {
            println!(
                "::error file=profiles/{},line={line}::{}",
                escaped(&problem.file)
                    .replace(',', "%2C")
                    .replace(':', "%3A"),
                escaped(&problem.message)
            );
        }
    }
    if problems.is_empty() {
        println!("The profile library is fine. Profiles in it: {count}.");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// So that text from a file can't give GitHub a command of its own.
fn escaped(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}
