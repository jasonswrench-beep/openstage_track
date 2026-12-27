use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// How one kind of LMS behaves. Written as a JSON file, so that anyone can add
/// one without programming. `docs/profiles.md` explains every field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Profile {
    /// Stable name, for reports and the command line.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub behavior: Behavior,
}

impl Default for Profile {
    /// Follows the standard and warns about anything a stricter LMS would refuse.
    fn default() -> Self {
        Self {
            id: "standard".into(),
            name: "Follows the standard".into(),
            description: "Keeps text that is too long and warns about it.".into(),
            behavior: Behavior::default(),
        }
    }
}

/// Where an LMS differs from the plain standard. Elements have the names that
/// the course uses, with "n" for an index, such as "cmi.objectives.n.id". A name
/// that a lesson's standard doesn't have changes nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Behavior {
    pub over_limit: OverLimit,
    /// What the text limits count.
    pub length_in: LengthIn,
    /// Text limits that differ from the standard's, by element.
    pub limits: BTreeMap<String, usize>,
    /// Elements that this LMS lacks. Naming a group covers everything in it.
    pub unsupported: Vec<String>,
    pub ignored_changes: Vec<IgnoredChange>,
    pub call_order: CallOrder,
    /// The LMS sets passed or failed by comparing the score to the mastery score.
    pub score_decides_status: bool,
    /// A lesson that finishes without setting a status counts as completed.
    pub complete_on_terminate: bool,
    pub save: Save,
    /// Data survives a visit that ended without asking to suspend.
    pub keep_without_suspend: bool,
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            over_limit: OverLimit::Warn,
            length_in: LengthIn::Characters,
            limits: BTreeMap::new(),
            unsupported: Vec::new(),
            ignored_changes: Vec::new(),
            call_order: CallOrder::Strict,
            score_decides_status: true,
            complete_on_terminate: true,
            save: Save::Commit,
            keep_without_suspend: true,
        }
    }
}

/// What happens to text longer than its limit, such as suspend data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverLimit {
    /// Keep the text and add a warning to the log.
    Warn,
    /// Answer that all is well but keep only the start of the text.
    Truncate,
    /// Refuse the call, as a strict LMS does.
    Reject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LengthIn {
    Characters,
    /// As UTF-8, so an accented letter counts twice.
    Bytes,
}

/// Changes that the LMS answers with success and then doesn't make.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IgnoredChange {
    pub element: String,
    /// Current values that this covers. Empty means every value.
    #[serde(default)]
    pub from: Vec<String>,
    /// New values that this covers. Empty means every value.
    #[serde(default)]
    pub to: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CallOrder {
    /// Refuse calls before the course initializes and after it finishes.
    Strict,
    /// Answer them as if the course were running.
    Lenient,
}

/// When the values a course sets are saved for its next visit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Save {
    /// At once.
    Always,
    /// When the course commits or finishes.
    Commit,
    /// Only if the course finishes.
    Terminate,
}
