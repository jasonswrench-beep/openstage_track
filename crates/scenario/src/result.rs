use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use track_server::LogEntry;

/// What happened when one scenario ran against one LMS profile.
///
/// Clock times appear only in `log`, so that two runs that went alike give
/// results that differ only there. Much of the text comes from the course, so
/// show it as text and never as HTML.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub scenario: Named,
    pub profile: Named,
    /// The lesson that was played.
    pub item: Item,
    pub outcome: Outcome,
    /// Why the run could not go on to its end, if that is so.
    pub problem: Option<String>,
    pub steps: Vec<StepResult>,
    /// Everything the call log warned about, in order.
    pub warnings: Vec<LogWarning>,
    /// Data-model values at the end.
    pub data: BTreeMap<String, String>,
    pub log: Vec<LogEntry>,
}

impl RunResult {
    /// The steps that check something, which are the scenario's assertions.
    pub fn checks(&self) -> impl Iterator<Item = &StepResult> {
        self.steps.iter().filter(|step| step.check)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub identifier: String,
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Pass,
    /// Something the author should look at, though it may be meant.
    Warning,
    Fail,
    /// The person stopped the run.
    Stopped,
    /// The course's own rules keep the lesson closed until the learner has done
    /// something else, so there was nothing to test.
    Locked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepResult {
    /// Position in the scenario, from 1.
    pub number: usize,
    /// What the step does or checks, in plain words.
    pub text: String,
    pub outcome: StepOutcome,
    pub expected: Option<String>,
    pub actual: Option<String>,
    /// Whether the step checks something rather than doing something.
    pub check: bool,
    /// `LogEntry::index` of the call that decided it, if one did.
    pub log_index: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepOutcome {
    Pass,
    Warning,
    Fail,
    /// The step does not apply to this lesson, or the run ended before it.
    Skipped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogWarning {
    /// Stable name, such as "value-too-long".
    pub code: String,
    pub message: String,
    /// `LogEntry::index` of the entry that carries it.
    pub log_index: usize,
}
