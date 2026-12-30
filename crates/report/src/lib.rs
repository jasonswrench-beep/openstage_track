//! Turns the results of testing a course package into a report, and writes the
//! report as HTML, PDF or JSON.
//!
//! Nothing here needs the Track window, so the window and a command line give
//! the same report for the same results.

mod document;
mod html;
mod pdf;

use std::collections::BTreeMap;
use std::path::Path;

use jiff::Zoned;
use openstage_inspect::{Finding, Severity, Standard};
use openstage_scenario::{Outcome as RunOutcome, RunResult};
use serde::{Deserialize, Serialize};
use track_server::{LogEntry, Record, Warning};

pub use pdf::PdfError;

/// What a report is made from.
#[derive(Clone, Debug)]
pub struct Results<'a> {
    /// The package's file name.
    pub package: &'a str,
    pub inspection: &'a openstage_inspect::Report,
    /// Why nothing in the package can be played, if that is so.
    pub cannot_play: Option<&'a str>,
    /// Everything recorded while the author played the course by hand.
    pub log: &'a [LogEntry],
    pub scenarios: &'a [RunResult],
    /// When the report is made. The only part that differs between two runs
    /// with the same results.
    pub created: &'a Zoned,
    pub track_version: &'a str,
}

/// A finished report. Serialized, it is the JSON report, whose field names and
/// codes other programs may rely on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Goes up when a change could break a program that reads the JSON.
    pub schema_version: u32,
    /// ISO 8601, with the author's offset from UTC.
    pub created: String,
    pub track_version: String,
    pub package: Package,
    /// The worst outcome of everything below.
    pub outcome: Outcome,
    pub checks: Vec<Check>,
    pub cannot_play: Option<String>,
    pub scenarios: Vec<RunResult>,
    /// Each attempt the author made by hand, in the order they began.
    pub attempts: Vec<Attempt>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub name: String,
    pub standard: Option<Standard>,
    pub lessons: Vec<Lesson>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lesson {
    pub identifier: String,
    pub title: String,
}

/// How a check, a lesson or the whole package did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    // From best to worst, so that the greatest is the overall outcome.
    NotRun,
    Pass,
    Warning,
    Fail,
}

impl From<RunOutcome> for Outcome {
    fn from(outcome: RunOutcome) -> Self {
        match outcome {
            RunOutcome::Pass => Self::Pass,
            RunOutcome::Warning => Self::Warning,
            RunOutcome::Fail => Self::Fail,
            // The author stopped it, or the course has it locked at first. That says nothing about the package.
            RunOutcome::Stopped | RunOutcome::Locked => Self::NotRun,
        }
    }
}

/// Findings of one kind. A check without findings is listed too, so that the
/// report shows what was looked at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub id: String,
    pub title: String,
    /// `NotRun` when an earlier problem kept Track from getting this far. The
    /// `zip` check can fail without findings of its own, when a name listed under
    /// `paths` keeps the package from being unpacked.
    pub outcome: Outcome,
    pub findings: Vec<Finding>,
}

/// One attempt at a lesson, which can span several visits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub lesson: Lesson,
    pub number: u32,
    pub outcome: Outcome,
    pub visits: usize,
    pub calls: usize,
    /// The course was still open when the report was made.
    pub open: bool,
    /// The last status and score, by data-model element.
    pub results: BTreeMap<String, String>,
    pub problems: Vec<Problem>,
}

/// Something in the call log that the author should look at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// A warning's code, or `call-failed`.
    pub code: String,
    pub message: String,
    /// Line of the call log where it first happened, from 1.
    pub line: usize,
    /// How many times it happened in this attempt.
    pub count: usize,
}

/// The file types a report can be saved as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Html,
    Pdf,
    Json,
}

impl Format {
    pub const ALL: [Self; 3] = [Self::Html, Self::Pdf, Self::Json];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Pdf => "pdf",
            Self::Json => "json",
        }
    }

    /// The type that a file's name asks for.
    pub fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?;
        Self::ALL
            .into_iter()
            .find(|format| extension.eq_ignore_ascii_case(format.extension()))
    }
}

/// The checks in the order Track makes them, and how each one's codes begin.
const CHECKS: [(&str, &str, &[&str]); 7] = [
    ("zip", "The zip opens and unpacks safely", &["zip-"]),
    (
        "paths",
        "File names work on every system",
        &["path-", "file-case-mismatch"],
    ),
    (
        "manifest",
        "The manifest is valid",
        &["manifest-", "identifier-", "standard-", "reference-"],
    ),
    (
        "files",
        "Every file the manifest names is in the package",
        &["file-", "reference-outside-package"],
    ),
    ("launch", "Every lesson has a page that opens", &["launch-"]),
    (
        "metadata",
        "The manifest names its standard",
        &["metadata-"],
    ),
    (
        "sequencing",
        "The sequencing rules are valid",
        &["sequencing-"],
    ),
];

/// Data-model elements that hold a lesson's outcome, and what to call them.
const RESULTS: [(&str, &str); 15] = [
    ("cmi.core.lesson_status", "Status"),
    ("cmi.core.score.raw", "Score"),
    ("cmi.completion_status", "Completion"),
    ("cmi.success_status", "Success"),
    ("cmi.score.raw", "Score"),
    ("cmi.score.scaled", "Scaled score"),
    ("cmi5.completed", "Completed"),
    ("cmi5.passed", "Passed"),
    ("cmi5.failed", "Failed"),
    ("cmi5.satisfied", "Satisfied"),
    ("cmi5.course.satisfied", "Course satisfied"),
    ("cmi5.score.scaled", "Scaled score"),
    ("xapi.completion", "Completion"),
    ("xapi.success", "Success"),
    ("xapi.score.scaled", "Scaled score"),
];

impl Report {
    pub fn new(results: &Results) -> Self {
        let lessons = results.inspection.items.iter().map(|item| Lesson {
            identifier: item.identifier.clone(),
            title: match item.title.as_deref().map(str::trim) {
                Some(title) if !title.is_empty() => title.into(),
                _ => item.identifier.clone(),
            },
        });
        let package = Package {
            name: results.package.into(),
            standard: results.inspection.standard,
            lessons: lessons.collect(),
        };
        let checks = checks(results.inspection);
        let attempts = attempts(results.log, &package.lessons);
        let cannot_play = results.cannot_play.map(|_| Outcome::Fail);
        let outcome = (checks.iter().map(|check| check.outcome))
            .chain(cannot_play)
            .chain(
                results
                    .scenarios
                    .iter()
                    .map(|run| Outcome::from(run.outcome)),
            )
            .chain(attempts.iter().map(|attempt| attempt.outcome))
            .max()
            .unwrap_or(Outcome::NotRun);
        Self {
            schema_version: 1,
            created: results.created.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
            track_version: results.track_version.into(),
            package,
            outcome,
            checks,
            cannot_play: results.cannot_play.map(Into::into),
            scenarios: results.scenarios.to_vec(),
            attempts,
        }
    }

    /// The contents of a file of the given type.
    pub fn write(&self, format: Format) -> Result<Vec<u8>, PdfError> {
        match format {
            Format::Html => Ok(self.to_html().into_bytes()),
            Format::Pdf => self.to_pdf(),
            Format::Json => Ok(self.to_json().into_bytes()),
        }
    }

    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self).expect("a report has only string keys");
        json.push('\n');
        json
    }

    /// One page that needs no other file, follows the reader's light or dark
    /// theme and can be printed.
    pub fn to_html(&self) -> String {
        html::render(&document::Document::new(self))
    }

    /// A tagged PDF that follows PDF/UA-1.
    pub fn to_pdf(&self) -> Result<Vec<u8>, PdfError> {
        pdf::render(&document::Document::new(self))
    }
}

fn checks(inspection: &openstage_inspect::Report) -> Vec<Check> {
    let mut groups: [Vec<Finding>; CHECKS.len()] = Default::default();
    let mut other = Vec::new();
    for finding in &inspection.findings {
        match check_of(&code_name(finding)) {
            Some(at) => groups[at].push(finding.clone()),
            None => other.push(finding.clone()),
        }
    }

    // A package that is too broken to go on with has findings only from the
    // checks that were made. The later ones must not look as if they passed.
    let found = |at: usize| !groups[at].is_empty();
    let read_manifest = !inspection.items.is_empty() || (3..CHECKS.len()).any(found);
    let read_names = read_manifest || inspection.manifest.is_some() || !found(0);
    let refused = (inspection.findings.iter()).any(Finding::stops_unpacking);
    let sequenced = inspection.standard.is_some_and(|standard| {
        !matches!(
            standard,
            Standard::Scorm12 | Standard::Cmi5 | Standard::Xapi
        )
    });

    let mut checks = Vec::new();
    for (at, ((id, title, _), findings)) in CHECKS.into_iter().zip(groups).enumerate() {
        // Only SCORM 2004 has sequencing rules.
        if id == "sequencing" && !sequenced && findings.is_empty() {
            continue;
        }
        let made = match at {
            0 => true,
            1 => read_names,
            _ => read_manifest,
        };
        let outcome = if findings.is_empty() && !made {
            Outcome::NotRun
        } else if id == "zip" && refused {
            Outcome::Fail
        } else {
            outcome_of(&findings)
        };
        checks.push(Check {
            id: id.into(),
            title: title.into(),
            outcome,
            findings,
        });
    }
    if !other.is_empty() {
        checks.push(Check {
            id: "other".into(),
            title: "Other checks".into(),
            outcome: outcome_of(&other),
            findings: other,
        });
    }
    checks
}

/// The check a code belongs to: the one that names the most of it.
fn check_of(code: &str) -> Option<usize> {
    let named = |prefixes: &[&str]| {
        let matching = prefixes.iter().filter(|prefix| code.starts_with(**prefix));
        matching.map(|prefix| prefix.len()).max()
    };
    (0..CHECKS.len())
        .filter_map(|at| Some((named(CHECKS[at].2)?, at)))
        .max()
        .map(|(_, at)| at)
}

/// The stable name of a finding's code, such as `file-missing`.
fn code_name(finding: &Finding) -> String {
    match serde_json::to_value(finding.code) {
        Ok(serde_json::Value::String(name)) => name,
        _ => format!("{:?}", finding.code),
    }
}

fn outcome_of(findings: &[Finding]) -> Outcome {
    let worst = findings.iter().map(|finding| match finding.severity {
        Severity::Error => Outcome::Fail,
        Severity::Warning => Outcome::Warning,
    });
    worst.max().unwrap_or(Outcome::Pass)
}

fn attempts(log: &[LogEntry], lessons: &[Lesson]) -> Vec<Attempt> {
    let mut attempts: Vec<Attempt> = Vec::new();
    for entry in log {
        // A move between SCORM 2004 lessons belongs to the course. What the
        // lesson that it opens then does has lines of its own.
        if let Record::Navigation { .. } = entry.record {
            continue;
        }
        let known = attempts.iter().position(|known| {
            known.lesson.identifier == entry.sco && known.number == entry.attempt
        });
        let at = known.unwrap_or_else(|| {
            let lesson = lessons.iter().find(|lesson| lesson.identifier == entry.sco);
            attempts.push(Attempt {
                lesson: lesson.cloned().unwrap_or_else(|| Lesson {
                    identifier: entry.sco.clone(),
                    title: entry.sco.clone(),
                }),
                number: entry.attempt,
                outcome: Outcome::Pass,
                visits: 0,
                calls: 0,
                open: false,
                results: BTreeMap::new(),
                problems: Vec::new(),
            });
            attempts.len() - 1
        });
        attempts[at].add(entry);
    }
    attempts
}

impl Attempt {
    fn add(&mut self, entry: &LogEntry) {
        match &entry.record {
            Record::Navigation { .. } => {}
            Record::Launched { .. } => {
                self.visits += 1;
                self.open = true;
            }
            Record::Closed { warnings, .. } => {
                self.open = false;
                self.warn(entry.index, warnings);
            }
            Record::Call(call) => {
                self.calls += 1;
                for (element, value) in &call.changes {
                    if RESULTS.iter().any(|(name, _)| name == element) {
                        self.results.insert(element.clone(), value.clone());
                    }
                }
                // SCORM 2004 has no other way to say that nothing is saved yet, so
                // well-made courses cause this error at every first visit.
                let harmless = call.function == "GetValue" && call.error_code == "403";
                if call.error_code != "0" && !harmless {
                    let mut message =
                        format!("{} returned error {}", call.function, call.error_code);
                    if call.diagnostic.is_empty() {
                        message.push('.');
                    } else {
                        message.push_str(": ");
                        message.push_str(&call.diagnostic);
                    }
                    self.problem(entry.index, "call-failed", &message);
                }
                self.warn(entry.index, &call.warnings);
            }
        }
    }

    fn warn(&mut self, index: usize, warnings: &[Warning]) {
        for warning in warnings {
            self.problem(index, &warning.code, &warning.message);
        }
    }

    fn problem(&mut self, index: usize, code: &str, message: &str) {
        self.outcome = Outcome::Warning;
        let known = self
            .problems
            .iter_mut()
            .find(|known| known.code == code && known.message == message);
        match known {
            Some(known) => known.count += 1,
            None => self.problems.push(Problem {
                code: code.into(),
                message: message.into(),
                line: index + 1,
                count: 1,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_finding_code_belongs_to_a_check() {
        let readme = include_str!("../../inspect/README.md");
        let rows = readme.lines().filter(|line| line.starts_with("| `"));
        let codes: Vec<&str> = rows
            .flat_map(|row| row.split('|').nth(1).unwrap().split('`').skip(1).step_by(2))
            .collect();
        assert!(codes.len() > 15, "{codes:?}");
        for code in codes {
            assert!(check_of(code).is_some(), "{code} needs a place in CHECKS");
        }
    }

    #[test]
    fn a_code_goes_to_the_check_that_names_the_most_of_it() {
        let id = |code| check_of(code).map(|at| CHECKS[at].0);
        assert_eq!(id("file-missing"), Some("files"));
        assert_eq!(id("file-case-mismatch"), Some("paths"));
        assert_eq!(id("reference-unresolved"), Some("manifest"));
        assert_eq!(id("reference-outside-package"), Some("files"));
        assert_eq!(id("something-new"), None);
    }
}
