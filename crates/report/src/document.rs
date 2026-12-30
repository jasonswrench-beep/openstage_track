//! What a report says, before it takes the form of a web page or a PDF. Both
//! are made from this, so they always say the same.

use serde::Serialize;

use crate::{Attempt, Check, Outcome, RESULTS, Report, code_name};
use openstage_inspect::{Finding, Severity};
use openstage_scenario::{Outcome as RunOutcome, RunResult, StepOutcome, StepResult};

#[derive(Serialize)]
pub struct Document {
    pub title: String,
    pub outcome: Mark,
    /// One sentence that sums the report up.
    pub summary: String,
    pub blocks: Vec<Block>,
    pub footer: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Block {
    /// Level 2 or 3. The document's title is the only level 1.
    Heading {
        level: u8,
        text: String,
        mark: Option<Mark>,
    },
    Paragraph {
        text: String,
    },
    /// Names and their values.
    Facts {
        rows: Vec<(String, String)>,
    },
    Checklist {
        items: Vec<Item>,
    },
    /// The first column names the rows.
    Table {
        caption: String,
        columns: Vec<String>,
        rows: Vec<(String, Vec<Option<Mark>>)>,
    },
}

#[derive(Serialize)]
pub struct Item {
    pub mark: Mark,
    pub text: String,
    /// Where to look, and the code.
    pub detail: Option<String>,
    pub items: Vec<Item>,
}

/// A state in words, with a tone that gives it a colour and a symbol.
#[derive(Clone, Copy, Serialize)]
pub struct Mark {
    pub tone: Tone,
    pub word: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Tone {
    Good,
    Caution,
    Bad,
    Neutral,
}

/// More findings than this in one check are only counted. The JSON has them all.
const MOST_LISTED: usize = 200;

const ERROR: Mark = Mark {
    tone: Tone::Bad,
    word: "Error",
};
const WARNING: Mark = Mark {
    tone: Tone::Caution,
    word: "Warning",
};

fn mark(outcome: Outcome, not_run: &'static str) -> Mark {
    let (tone, word) = match outcome {
        Outcome::Pass => (Tone::Good, "Passed"),
        Outcome::Warning => return WARNING,
        Outcome::Fail => (Tone::Bad, "Failed"),
        Outcome::NotRun => (Tone::Neutral, not_run),
    };
    Mark { tone, word }
}

fn run_mark(run: &RunResult) -> Mark {
    let not_run = match run.outcome {
        RunOutcome::Locked => "Locked at first",
        _ => "Stopped",
    };
    mark(run.outcome.into(), not_run)
}

impl Document {
    pub fn new(report: &Report) -> Self {
        let mut blocks = Vec::new();
        about(report, &mut blocks);
        checks(report, &mut blocks);
        scenarios(&report.scenarios, &mut blocks);
        attempts(report, &mut blocks);
        Self {
            title: format!("Test report: {}", report.package.name),
            outcome: mark(report.outcome, "Not checked"),
            summary: summary(report),
            blocks,
            footer: format!(
                "Made by OpenStage Track {}. A report covers only what is listed in it.",
                report.track_version
            ),
        }
    }
}

fn heading(level: u8, text: impl Into<String>, mark: Option<Mark>) -> Block {
    Block::Heading {
        level,
        text: text.into(),
        mark,
    }
}

fn paragraph(text: impl Into<String>) -> Block {
    Block::Paragraph { text: text.into() }
}

fn count(number: usize, one: &str) -> String {
    match number {
        0 => format!("no {one}s"),
        1 => format!("1 {one}"),
        _ => format!("{number} {one}s"),
    }
}

/// Joins the parts that aren't about nothing: "1 error and 2 warnings".
fn counts(parts: &[(usize, &str)]) -> String {
    let parts: Vec<_> = parts.iter().filter(|(number, _)| *number > 0).collect();
    let parts: Vec<_> = parts
        .iter()
        .map(|(number, one)| count(*number, one))
        .collect();
    match parts.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, others)) => format!("{} and {last}", others.join(", ")),
    }
}

fn summary(report: &Report) -> String {
    let findings = || report.checks.iter().flat_map(|check| &check.findings);
    let errors = findings().filter(|finding| finding.severity == Severity::Error);
    let errors = errors.count();
    let failed = report.scenarios.iter();
    let failed = failed.filter(|run| run.outcome == RunOutcome::Fail).count();
    let warnings = findings().count() - errors
        + (report.scenarios.iter())
            .map(|run| run.warnings.len())
            .sum::<usize>()
        + (report.attempts.iter())
            .map(|attempt| attempt.problems.len())
            .sum::<usize>();
    let found = counts(&[
        (errors, "error"),
        (failed, "failed scenario"),
        (warnings, "warning"),
    ]);
    if !found.is_empty() {
        format!("Track found {found}.")
    } else if report.outcome == Outcome::Pass {
        "Track found no problems.".into()
    } else {
        "See the details below.".into()
    }
}

fn about(report: &Report, blocks: &mut Vec<Block>) {
    let lessons = &report.package.lessons;
    let played = lessons.iter().filter(|lesson| {
        let mut attempts = report.attempts.iter();
        attempts.any(|attempt| attempt.lesson.identifier == lesson.identifier)
    });
    let mut rows = vec![
        ("Package", report.package.name.clone()),
        ("Standard", standard(report)),
        ("Lessons", lessons.len().to_string()),
        ("Lessons played by hand", played.count().to_string()),
        ("Scenarios run", report.scenarios.len().to_string()),
        ("Report made", date(&report.created)),
    ];
    if let Some(reason) = &report.cannot_play {
        rows.push(("Can't be played", reason.clone()));
    }
    let rows = rows.into_iter().map(|(name, value)| (name.into(), value));
    blocks.push(Block::Facts {
        rows: rows.collect(),
    });
}

fn standard(report: &Report) -> String {
    let Some(standard) = report.package.standard else {
        return "Unknown".into();
    };
    let name = serde_json::to_value(standard).unwrap_or_default();
    let name = name.as_str().unwrap_or_default();
    match name {
        "scorm-1.2" => "SCORM 1.2",
        "scorm-2004-2nd" => "SCORM 2004, 2nd Edition",
        "scorm-2004-3rd" => "SCORM 2004, 3rd Edition",
        "scorm-2004-4th" => "SCORM 2004, 4th Edition",
        "xapi" => "xAPI",
        other => other,
    }
    .into()
}

/// "December 26, 2026 at 10:04 AM (UTC-05:00)".
fn date(created: &str) -> String {
    let Ok(date) = jiff::fmt::strtime::parse("%Y-%m-%dT%H:%M:%S%:z", created) else {
        return created.into();
    };
    date.to_string("%B %-d, %Y at %-I:%M %p (UTC%:z)")
        .unwrap_or_else(|_| created.into())
}

fn checks(report: &Report, blocks: &mut Vec<Block>) {
    blocks.push(heading(2, "Package checks", None));
    if report
        .checks
        .iter()
        .any(|check| check.outcome == Outcome::NotRun)
    {
        blocks.push(paragraph(
            "Some checks could not be made, because Track could not read enough of the package. \
             Fix the errors below, then check it again.",
        ));
    }
    let item = |check: &Check| {
        let mut findings: Vec<_> = check.findings.iter().collect();
        findings.sort_by_key(|finding| finding.severity == Severity::Warning);
        let more = findings.len().saturating_sub(MOST_LISTED);
        let detail = if more > 0 {
            Some(format!(
                "The first {MOST_LISTED} are listed. A JSON report also lists the other {more}."
            ))
        } else if check.outcome == Outcome::Fail && findings.is_empty() {
            Some("Track refuses to unpack it, because of a name in the next check.".into())
        } else {
            None
        };
        Item {
            mark: mark(check.outcome, "Not checked"),
            text: check.title.clone(),
            detail,
            items: findings
                .into_iter()
                .take(MOST_LISTED)
                .map(finding)
                .collect(),
        }
    };
    blocks.push(Block::Checklist {
        items: report.checks.iter().map(item).collect(),
    });
}

fn finding(finding: &Finding) -> Item {
    let code = code_name(finding);
    Item {
        mark: match finding.severity {
            Severity::Error => ERROR,
            Severity::Warning => WARNING,
        },
        text: finding.message.clone(),
        detail: Some(match (&finding.file, finding.line) {
            (Some(file), Some(line)) => format!("{file}, line {line} ({code})"),
            (Some(file), None) => format!("{file} ({code})"),
            (None, _) => format!("({code})"),
        }),
        items: Vec::new(),
    }
}

/// The distinct values, in the order they first appear.
fn distinct<T: PartialEq>(values: impl Iterator<Item = T>) -> Vec<T> {
    let mut seen = Vec::new();
    for value in values {
        if !seen.contains(&value) {
            seen.push(value);
        }
    }
    seen
}

fn scenarios(runs: &[RunResult], blocks: &mut Vec<Block>) {
    blocks.push(heading(2, "Scenarios", None));
    if runs.is_empty() {
        blocks.push(paragraph("No scenarios were run."));
        return;
    }

    let profiles = distinct(runs.iter().map(|run| &run.profile));
    let rows = distinct(runs.iter().map(|run| (&run.scenario, &run.item)));
    let several_items = distinct(runs.iter().map(|run| &run.item)).len() > 1;
    if profiles.len() > 1 {
        blocks.push(Block::Table {
            caption: "Results by LMS profile".into(),
            columns: std::iter::once("Scenario".to_string())
                .chain(profiles.iter().map(|profile| profile.name.clone()))
                .collect(),
            rows: (rows.iter())
                .map(|&(scenario, item)| {
                    let name = if several_items {
                        format!("{}, {}", scenario.name, item.title)
                    } else {
                        scenario.name.clone()
                    };
                    let cell = |profile| {
                        // The last one, if a scenario was run again.
                        let mut runs = runs.iter().rev();
                        let run = runs.find(|run| {
                            (&run.scenario, &run.item, &run.profile) == (scenario, item, profile)
                        });
                        run.map(run_mark)
                    };
                    (
                        name,
                        profiles.iter().map(|&profile| cell(profile)).collect(),
                    )
                })
                .collect(),
        });
    }

    for run in runs {
        blocks.push(heading(3, &run.scenario.name, Some(run_mark(run))));
        blocks.push(paragraph(format!(
            "Lesson: {}. LMS profile: {}.",
            run.item.title, run.profile.name
        )));
        if let Some(problem) = &run.problem {
            blocks.push(paragraph(problem));
        }
        // A step that only does something matters when it went wrong.
        let shown = |step: &&StepResult| step.check || step.outcome != StepOutcome::Pass;
        let steps = run.steps.iter().filter(shown).map(step);
        let warnings = run.warnings.iter().map(|warning| Item {
            mark: WARNING,
            text: warning.message.clone(),
            detail: Some(format!("({})", warning.code)),
            items: Vec::new(),
        });
        let items: Vec<_> = steps.chain(warnings).collect();
        if !items.is_empty() {
            blocks.push(Block::Checklist { items });
        }
    }
}

fn step(step: &StepResult) -> Item {
    let outcome = match step.outcome {
        StepOutcome::Pass => Outcome::Pass,
        StepOutcome::Warning => Outcome::Warning,
        StepOutcome::Fail => Outcome::Fail,
        StepOutcome::Skipped => Outcome::NotRun,
    };
    let mut detail = Vec::new();
    if matches!(step.outcome, StepOutcome::Fail | StepOutcome::Warning) {
        if let Some(expected) = &step.expected {
            detail.push(format!("Expected: {}.", value(expected)));
        }
        if let Some(actual) = &step.actual {
            detail.push(format!("Actual: {}.", value(actual)));
        }
    }
    // A step that was reached but doesn't fit this lesson gives its reason.
    let reason = (step.actual.as_ref()).filter(|_| step.outcome == StepOutcome::Skipped);
    detail.extend(reason.cloned());
    let skipped = if reason.is_some() {
        "Does not apply"
    } else {
        "Skipped"
    };
    Item {
        mark: mark(outcome, skipped),
        text: step.text.clone(),
        detail: (!detail.is_empty()).then(|| detail.join(" ")),
        items: Vec::new(),
    }
}

fn value(value: &str) -> &str {
    if value.is_empty() { "(empty)" } else { value }
}

fn attempts(report: &Report, blocks: &mut Vec<Block>) {
    blocks.push(heading(2, "Lessons played by hand", None));
    if report.attempts.is_empty() {
        blocks.push(paragraph("No lesson was played by hand."));
    }
    for attempt in &report.attempts {
        blocks.push(heading(
            3,
            format!("{}, attempt {}", attempt.lesson.title, attempt.number),
            // "Passed" beside the learner's own status would read as that status.
            Some(match attempt.outcome {
                Outcome::Pass => Mark {
                    tone: Tone::Good,
                    word: "No problems",
                },
                outcome => mark(outcome, "Not checked"),
            }),
        ));
        blocks.push(Block::Facts {
            rows: attempt_facts(attempt),
        });
        if !attempt.problems.is_empty() {
            let items = attempt.problems.iter().map(|problem| {
                let line = format!("Call log line {}", problem.line);
                let times = match problem.count {
                    1 => String::new(),
                    count => format!(", {count} times in all"),
                };
                Item {
                    mark: WARNING,
                    text: problem.message.clone(),
                    detail: Some(format!("{line}{times} ({})", problem.code)),
                    items: Vec::new(),
                }
            });
            blocks.push(Block::Checklist {
                items: items.collect(),
            });
        }
    }
}

fn attempt_facts(attempt: &Attempt) -> Vec<(String, String)> {
    let mut rows = vec![
        ("Visits".into(), attempt.visits.to_string()),
        ("Calls to the LMS".into(), attempt.calls.to_string()),
    ];
    for (element, name) in RESULTS {
        if let Some(result) = attempt.results.get(element) {
            rows.push((name.into(), value(result).into()));
        }
    }
    if attempt.open {
        let open = "Yes, so it may not have reported everything";
        rows.push(("Still open".into(), open.into()));
    }
    rows
}
