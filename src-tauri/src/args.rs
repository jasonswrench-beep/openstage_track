use std::ffi::OsString;
use std::path::{Path, PathBuf};

use lexopt::prelude::*;
use openstage_report::Format;

pub const HELP: &str = "\
Tests a course package without opening a window, and writes a report.

openstage-track-cli <package.zip> --report <file> [options]
openstage-track-cli --list

The package can also be a cmi5.xml by itself.

  --report <file>      Where to write the report. The end of the name picks the
                       type: .html, .pdf or .json. Can be given more than once.
  --scenario <which>   A scenario's id, or a scenario file ending in .json. Can
                       be given more than once. Without it, Track runs every
                       built-in scenario that needs no person.
  --profile <which>    An LMS profile's id, or a profile file ending in .json.
                       Can be given more than once. Without it: standard.
  --lesson <which>     A lesson's identifier, or its number in the package. Can
                       be given more than once. Without it, Track runs every
                       lesson that talks to an LMS.
  --checks-only        Check the package, and don't play it.
  --list               List the built-in scenarios and profiles.
  --help, --version

It ends with code 0 if nothing failed, 1 if something did, and 2 if the test
could not be made. Warnings do not count as failures.
";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    List,
    Test(Test),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Test {
    pub package: PathBuf,
    pub reports: Vec<(PathBuf, Format)>,
    pub scenarios: Vec<Choice>,
    pub profiles: Vec<Choice>,
    pub lessons: Vec<String>,
    pub checks_only: bool,
}

/// A scenario or an LMS profile.
#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    Id(String),
    File(PathBuf),
}

impl Choice {
    fn new(value: OsString) -> Result<Self, lexopt::Error> {
        let is_file = Path::new(&value)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
        Ok(if is_file {
            Self::File(value.into())
        } else {
            Self::Id(value.string()?)
        })
    }
}

/// Reads the words after the program's name.
pub fn parse(words: impl IntoIterator<Item = OsString>) -> Result<Command, lexopt::Error> {
    let mut parser = lexopt::Parser::from_args(words);
    let mut package = None;
    let mut test = Test::default();
    while let Some(word) = parser.next()? {
        match word {
            Short('h') | Long("help") => return Ok(Command::Help),
            Short('V') | Long("version") => return Ok(Command::Version),
            Long("list") => return Ok(Command::List),
            Long("report") => {
                let file = PathBuf::from(parser.value()?);
                let format = Format::of(&file)
                    .ok_or("the name of the report must end in .html, .pdf or .json")?;
                test.reports.push((file, format));
            }
            Long("scenario") => test.scenarios.push(Choice::new(parser.value()?)?),
            Long("profile") => test.profiles.push(Choice::new(parser.value()?)?),
            Long("lesson") => test.lessons.push(parser.value()?.string()?),
            Long("checks-only") => test.checks_only = true,
            Value(value) if package.is_none() => package = Some(PathBuf::from(value)),
            _ => return Err(word.unexpected()),
        }
    }
    test.package = package.ok_or("say which package to test")?;
    if test.reports.is_empty() {
        return Err("say where to write the report, such as --report report.html".into());
    }
    let plays = !(test.scenarios.is_empty() && test.profiles.is_empty() && test.lessons.is_empty());
    if test.checks_only && plays {
        return Err(
            "--checks-only plays nothing, so it can't go with a scenario, profile or lesson".into(),
        );
    }
    Ok(Command::Test(test))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Command, String> {
        parse(line.split(' ').map(OsString::from)).map_err(|error| error.to_string())
    }

    #[test]
    fn reads_a_whole_command() {
        let command = read(
            "course.zip --report=a.html --report b.JSON --scenario pass --scenario my/quiz.json --profile strict --lesson 2",
        );
        let expected = Test {
            package: "course.zip".into(),
            reports: vec![
                ("a.html".into(), Format::Html),
                ("b.JSON".into(), Format::Json),
            ],
            scenarios: vec![
                Choice::Id("pass".into()),
                Choice::File("my/quiz.json".into()),
            ],
            profiles: vec![Choice::Id("strict".into())],
            lessons: vec!["2".into()],
            checks_only: false,
        };
        assert_eq!(command, Ok(Command::Test(expected)));
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for (line, reason) in [
            ("--report a.html", "which package"),
            ("course.zip", "where to write"),
            ("course.zip --report a.docx", "must end in"),
            ("course.zip other.zip --report a.html", "other.zip"),
            ("course.zip --report a.html --profil strict", "--profil"),
            (
                "course.zip --report a.html --checks-only --scenario pass",
                "plays nothing",
            ),
        ] {
            let error = read(line).unwrap_err();
            assert!(error.contains(reason), "{line}: {error}");
        }
    }
}
