//! Prints a package's report as JSON: `cargo run --example inspect course.zip`.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("give the path of a zip")?;
    let report = openstage_inspect::inspect_file(path)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
