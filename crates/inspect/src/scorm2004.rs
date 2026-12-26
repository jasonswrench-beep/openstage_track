//! What a SCORM 2004 manifest says about sequencing and navigation.
//!
//! The rules restate the published schemas `imsss_v1p0*.xsd`,
//! `adlseq_v1p3.xsd` and `adlnav_v1p3.xsd`. The activity tree has every default
//! from those schemas filled in, so that the player need not know them.

use serde::{Deserialize, Serialize};

use crate::{
    Standard,
    manifest::{Child, many, one, optional, some},
};

pub(crate) const IMSSS: &str = "http://www.imsglobal.org/xsd/imsss";
pub(crate) const ADLSEQ: &str = "http://www.adlnet.org/xsd/adlseq_v1p3";
pub(crate) const ADLNAV: &str = "http://www.adlnet.org/xsd/adlnav_v1p3";

/// One organization of a SCORM 2004 package, as the player needs it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    /// Identifier of the organization.
    pub id: String,
    pub root: Activity,
}

/// An organization or item in the activity tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    /// The item's identifier. If a faulty package repeats one, later ones get a
    /// number at the end, so this is unique in the course.
    pub id: String,
    pub title: String,
    pub visible: bool,
    /// Position in [`Report::items`](crate::Report::items), if this launches.
    pub item: Option<usize>,
    /// As in [`LaunchItem::href`](crate::LaunchItem::href).
    pub launch: Option<String>,
    /// False for an asset, which makes no API calls.
    pub sco: bool,
    pub data_from_lms: Option<String>,
    pub time_limit_action: Option<String>,
    pub completion: Completion,
    /// Navigation buttons that the LMS must hide, such as `continue`.
    pub hide_lms_ui: Vec<String>,
    pub shared_data: Vec<DataMap>,
    pub sequencing: Sequencing,
    pub children: Vec<Activity>,
}

impl Activity {
    /// The activity, here or below, that launches an item of the report.
    pub fn find(&self, item: usize) -> Option<&Self> {
        if self.item == Some(item) {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(item))
    }

    /// The activity, here or below, with this id.
    pub fn with_id(&self, id: &str) -> Option<&Self> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.with_id(id))
    }
}

/// When progress alone decides completion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Completion {
    pub by_measure: bool,
    pub min_measure: f64,
    pub weight: f64,
}

/// A 4th edition data store that several activities can use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataMap {
    pub target: String,
    pub read: bool,
    pub write: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sequencing {
    pub choice: bool,
    pub choice_exit: bool,
    pub flow: bool,
    pub forward_only: bool,
    pub use_current_attempt_objective_info: bool,
    pub use_current_attempt_progress_info: bool,
    pub constrain_choice: bool,
    pub prevent_activation: bool,
    pub pre_rules: Vec<Rule>,
    pub exit_rules: Vec<Rule>,
    pub post_rules: Vec<Rule>,
    pub attempt_limit: Option<u32>,
    /// `attemptAbsoluteDurationLimit`, which a course sees as
    /// `cmi.max_time_allowed`.
    pub time_limit: Option<String>,
    pub rollup_objective_satisfied: bool,
    pub rollup_progress_completion: bool,
    pub objective_measure_weight: f64,
    pub rollup_rules: Vec<RollupRule>,
    pub required_for_satisfied: String,
    pub required_for_not_satisfied: String,
    pub required_for_completed: String,
    pub required_for_incomplete: String,
    pub measure_satisfaction_if_active: bool,
    /// The primary objective is first and always there.
    pub objectives: Vec<Objective>,
    /// `never`, `once` or `onEachNewAttempt`.
    pub selection_timing: String,
    pub select_count: Option<u32>,
    pub randomization_timing: String,
    pub reorder_children: bool,
    pub tracked: bool,
    pub completion_set_by_content: bool,
    pub objective_set_by_content: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub action: String,
    /// Every condition must hold, rather than any one.
    pub all: bool,
    pub conditions: Vec<Condition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub condition: String,
    pub not: bool,
    /// `None` means the primary objective.
    pub objective: Option<String>,
    pub threshold: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollupRule {
    pub action: String,
    /// `all`, `any`, `none`, `atLeastCount` or `atLeastPercent`.
    pub children: String,
    pub minimum_count: u32,
    pub minimum_percent: f64,
    pub all: bool,
    pub conditions: Vec<Condition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Objective {
    pub id: Option<String>,
    pub satisfied_by_measure: bool,
    pub min_measure: f64,
    pub maps: Vec<ObjectiveMap>,
}

/// What an objective shares with others through a global objective. `read` and
/// `write` hold any of `satisfied`, `measure`, `raw`, `min`, `max`,
/// `completion` and `progress`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectiveMap {
    pub target: String,
    pub read: Vec<String>,
    pub write: Vec<String>,
}

/// The values an attribute, or an element that holds only text, may have.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Text,
    /// Any text, but not blank.
    Name,
    Bool,
    Count,
    Number(f64, f64),
    Duration,
    DateTime,
    Words(&'static [&'static str]),
}

impl Kind {
    /// Why the value is not allowed, to follow "is "x" but must be".
    pub(crate) fn problem(self, value: &str) -> Option<String> {
        let value = value.trim();
        let (ok, wanted) = match self {
            Self::Text => return None,
            Self::Name => (!value.is_empty(), "something other than blank".into()),
            Self::Bool => (parse_bool(value).is_some(), "true or false".into()),
            Self::Count => (
                value.parse::<u32>().is_ok(),
                "a whole number, 0 or more".into(),
            ),
            Self::Number(min, max) => (
                parse_number(value).is_some_and(|number| (min..=max).contains(&number)),
                format!("a number from {min} to {max}"),
            ),
            Self::Duration => (
                is_duration(value),
                "a time span such as PT1H30M, meaning 1 hour 30 minutes".into(),
            ),
            Self::DateTime => (
                value.contains('T') && value.len() >= 19 && value.is_ascii(),
                "a date and time such as 2026-01-31T09:00:00".into(),
            ),
            Self::Words(words) => (words.contains(&value), words.join(", ")),
        };
        (!ok).then_some(wanted)
    }
}

pub(crate) fn parse_bool(value: &str) -> Option<bool> {
    match value.trim() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// An `xs:decimal`, which has no exponent, unlike what Rust accepts.
pub(crate) fn parse_number(value: &str) -> Option<f64> {
    let value = value.trim();
    value
        .bytes()
        .all(|byte| byte.is_ascii_digit() || b"+-.".contains(&byte))
        .then(|| value.parse().ok())?
}

/// An `xs:duration` that is not negative.
pub(crate) fn is_duration(value: &str) -> bool {
    let Some(rest) = value.strip_prefix('P') else {
        return false;
    };
    let (date, time) = match rest.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (rest, None),
    };
    let parts = |text: &str, units: &str, fraction_in: char| {
        let mut allowed = units.chars();
        let mut number = String::new();
        let mut count = 0;
        for c in text.chars() {
            if c.is_ascii_digit() || c == '.' {
                number.push(c);
                continue;
            }
            let whole = !number.contains('.') || c == fraction_in;
            let numeric = number.starts_with(|c: char| c.is_ascii_digit())
                && number.ends_with(|c: char| c.is_ascii_digit())
                && number.matches('.').count() < 2;
            if !whole || !numeric || !allowed.any(|unit| unit == c) {
                return None;
            }
            number.clear();
            count += 1;
        }
        number.is_empty().then_some(count)
    };
    match (
        parts(date, "YMD", ' '),
        time.map(|time| parts(time, "HMS", 'S')),
    ) {
        (Some(days), None) => days > 0,
        (Some(_), Some(Some(times))) => times > 0,
        _ => false,
    }
}

pub(crate) struct Attribute {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
}

const fn may(name: &'static str, kind: Kind) -> Attribute {
    Attribute {
        name,
        kind,
        required: false,
    }
}

const fn must(name: &'static str, kind: Kind) -> Attribute {
    Attribute {
        name,
        kind,
        required: true,
    }
}

/// What the schemas allow for one element.
pub(crate) struct ElementRule {
    pub children: &'static [Child],
    pub attributes: &'static [Attribute],
    /// Set for an element that holds only text.
    pub text: Option<Kind>,
}

const MEASURE: Kind = Kind::Number(-1.0, 1.0);
const SHARE: Kind = Kind::Number(0.0, 1.0);
const COMBINATION: Kind = Kind::Words(&["all", "any"]);
const OPERATOR: Kind = Kind::Words(&["not", "noOp"]);
const TIMING: Kind = Kind::Words(&["never", "once", "onEachNewAttempt"]);
const REQUIRED_FOR: Kind =
    Kind::Words(&["always", "ifAttempted", "ifNotSkipped", "ifNotSuspended"]);

/// Attributes of `<adlcp:completionThreshold>` in the 4th edition.
pub(crate) const COMPLETION_THRESHOLD: &[Attribute] = &[
    may("completedByMeasure", Kind::Bool),
    may("minProgressMeasure", SHARE),
    may("progressWeight", SHARE),
];
/// Attributes of `<adlcp:map>`.
pub(crate) const DATA_MAP: &[Attribute] = &[
    must("targetID", Kind::Name),
    may("readSharedData", Kind::Bool),
    may("writeSharedData", Kind::Bool),
];

const OBJECTIVE: &[Child] = &[optional("minNormalizedMeasure"), many("mapInfo")];
const RULE: &[Child] = &[optional("ruleConditions"), one("ruleAction")];

const HIDE_2ND: &[&str] = &["previous", "continue", "exit", "abandon"];
const HIDE_LATER: &[&str] = &[
    "previous",
    "continue",
    "exit",
    "abandon",
    "suspendAll",
    "exitAll",
    "abandonAll",
];

/// The rule for an element in one of the sequencing or navigation namespaces.
/// `parent` tells the two kinds of `ruleAction` and similar apart.
pub(crate) fn element_rule(
    namespace: &str,
    name: &str,
    parent: &str,
    standard: Standard,
) -> Option<ElementRule> {
    let (children, attributes): (&[Child], &[Attribute]) = match (namespace, name) {
        (IMSSS, "sequencingCollection") => (const { &[some("sequencing")] }, &[]),
        (IMSSS, "sequencing") => (
            const {
                &[
                    optional("controlMode"),
                    optional("sequencingRules"),
                    optional("limitConditions"),
                    optional("auxiliaryResources"),
                    optional("rollupRules"),
                    optional("objectives"),
                    optional("randomizationControls"),
                    optional("deliveryControls"),
                ]
            },
            const { &[may("ID", Kind::Name), may("IDRef", Kind::Name)] },
        ),
        (IMSSS, "controlMode") => (
            &[],
            const {
                &[
                    may("choice", Kind::Bool),
                    may("choiceExit", Kind::Bool),
                    may("flow", Kind::Bool),
                    may("forwardOnly", Kind::Bool),
                    may("useCurrentAttemptObjectiveInfo", Kind::Bool),
                    may("useCurrentAttemptProgressInfo", Kind::Bool),
                ]
            },
        ),
        (IMSSS, "sequencingRules") => (
            const {
                &[
                    many("preConditionRule"),
                    many("exitConditionRule"),
                    many("postConditionRule"),
                ]
            },
            &[],
        ),
        (IMSSS, "preConditionRule" | "exitConditionRule" | "postConditionRule") => (RULE, &[]),
        (IMSSS, "ruleConditions") => (
            const { &[some("ruleCondition")] },
            const { &[may("conditionCombination", COMBINATION)] },
        ),
        (IMSSS, "ruleCondition") => (
            &[],
            const {
                &[
                    may("referencedObjective", Kind::Text),
                    may("measureThreshold", MEASURE),
                    may("operator", OPERATOR),
                    must(
                        "condition",
                        Kind::Words(&[
                            "satisfied",
                            "objectiveStatusKnown",
                            "objectiveMeasureKnown",
                            "objectiveMeasureGreaterThan",
                            "objectiveMeasureLessThan",
                            "completed",
                            "activityProgressKnown",
                            "attempted",
                            "attemptLimitExceeded",
                            "timeLimitExceeded",
                            "outsideAvailableTimeRange",
                            "always",
                        ]),
                    ),
                ]
            },
        ),
        (IMSSS, "ruleAction") => (
            &[],
            match parent {
                "preConditionRule" => {
                    const {
                        &[must(
                            "action",
                            Kind::Words(&[
                                "skip",
                                "disabled",
                                "hiddenFromChoice",
                                "stopForwardTraversal",
                            ]),
                        )]
                    }
                }
                "exitConditionRule" => const { &[must("action", Kind::Words(&["exit"]))] },
                _ => {
                    const {
                        &[must(
                            "action",
                            Kind::Words(&[
                                "exitParent",
                                "exitAll",
                                "retry",
                                "retryAll",
                                "continue",
                                "previous",
                            ]),
                        )]
                    }
                }
            },
        ),
        (IMSSS, "limitConditions") => (
            &[],
            const {
                &[
                    may("attemptLimit", Kind::Count),
                    may("attemptAbsoluteDurationLimit", Kind::Duration),
                    may("attemptExperiencedDurationLimit", Kind::Duration),
                    may("activityAbsoluteDurationLimit", Kind::Duration),
                    may("activityExperiencedDurationLimit", Kind::Duration),
                    may("beginTimeLimit", Kind::DateTime),
                    may("endTimeLimit", Kind::DateTime),
                ]
            },
        ),
        (IMSSS, "auxiliaryResources") => (const { &[many("auxiliaryResource")] }, &[]),
        (IMSSS, "auxiliaryResource") => (
            &[],
            const {
                &[
                    must("auxiliaryResourceID", Kind::Text),
                    must("purpose", Kind::Text),
                ]
            },
        ),
        (IMSSS, "rollupRules") => (
            const { &[many("rollupRule")] },
            const {
                &[
                    may("rollupObjectiveSatisfied", Kind::Bool),
                    may("rollupProgressCompletion", Kind::Bool),
                    may("objectiveMeasureWeight", SHARE),
                ]
            },
        ),
        (IMSSS, "rollupRule") => (
            const { &[one("rollupConditions"), one("rollupAction")] },
            const {
                &[
                    may(
                        "childActivitySet",
                        Kind::Words(&["all", "any", "none", "atLeastCount", "atLeastPercent"]),
                    ),
                    may("minimumCount", Kind::Count),
                    may("minimumPercent", SHARE),
                ]
            },
        ),
        (IMSSS, "rollupConditions") => (
            const { &[some("rollupCondition")] },
            const { &[may("conditionCombination", COMBINATION)] },
        ),
        (IMSSS, "rollupCondition") => (
            &[],
            const {
                &[
                    may("operator", OPERATOR),
                    must(
                        "condition",
                        Kind::Words(&[
                            "satisfied",
                            "objectiveStatusKnown",
                            "objectiveMeasureKnown",
                            "completed",
                            "activityProgressKnown",
                            "attempted",
                            "attemptLimitExceeded",
                            "timeLimitExceeded",
                            "outsideAvailableTimeRange",
                        ]),
                    ),
                ]
            },
        ),
        (IMSSS, "rollupAction") => (
            &[],
            const {
                &[must(
                    "action",
                    Kind::Words(&["satisfied", "notSatisfied", "completed", "incomplete"]),
                )]
            },
        ),
        (IMSSS, "objectives") => (const { &[one("primaryObjective"), many("objective")] }, &[]),
        (IMSSS, "primaryObjective") => (
            OBJECTIVE,
            const {
                &[
                    may("satisfiedByMeasure", Kind::Bool),
                    may("objectiveID", Kind::Text),
                ]
            },
        ),
        (IMSSS, "objective") => (
            OBJECTIVE,
            const {
                &[
                    may("satisfiedByMeasure", Kind::Bool),
                    must("objectiveID", Kind::Name),
                ]
            },
        ),
        (IMSSS, "minNormalizedMeasure") => {
            return Some(ElementRule {
                children: &[],
                attributes: &[],
                text: Some(MEASURE),
            });
        }
        (IMSSS, "mapInfo") => (
            &[],
            const {
                &[
                    must("targetObjectiveID", Kind::Name),
                    may("readSatisfiedStatus", Kind::Bool),
                    may("readNormalizedMeasure", Kind::Bool),
                    may("writeSatisfiedStatus", Kind::Bool),
                    may("writeNormalizedMeasure", Kind::Bool),
                ]
            },
        ),
        (IMSSS, "randomizationControls") => (
            &[],
            const {
                &[
                    may("randomizationTiming", TIMING),
                    may("selectCount", Kind::Count),
                    may("reorderChildren", Kind::Bool),
                    may("selectionTiming", TIMING),
                ]
            },
        ),
        (IMSSS, "deliveryControls") => (
            &[],
            const {
                &[
                    may("tracked", Kind::Bool),
                    may("completionSetByContent", Kind::Bool),
                    may("objectiveSetByContent", Kind::Bool),
                ]
            },
        ),
        (ADLSEQ, "constrainedChoiceConsiderations") => (
            &[],
            const {
                &[
                    may("preventActivation", Kind::Bool),
                    may("constrainChoice", Kind::Bool),
                ]
            },
        ),
        (ADLSEQ, "rollupConsiderations") => (
            &[],
            const {
                &[
                    may("requiredForSatisfied", REQUIRED_FOR),
                    may("requiredForNotSatisfied", REQUIRED_FOR),
                    may("requiredForCompleted", REQUIRED_FOR),
                    may("requiredForIncomplete", REQUIRED_FOR),
                    may("measureSatisfactionIfActive", Kind::Bool),
                ]
            },
        ),
        (ADLSEQ, "objectives") if is_4th(standard) => (const { &[some("objective")] }, &[]),
        (ADLSEQ, "objective") if is_4th(standard) => (
            const { &[some("mapInfo")] },
            const { &[must("objectiveID", Kind::Name)] },
        ),
        (ADLSEQ, "mapInfo") if is_4th(standard) => (
            &[],
            const {
                &[
                    must("targetObjectiveID", Kind::Name),
                    may("readRawScore", Kind::Bool),
                    may("readMinScore", Kind::Bool),
                    may("readMaxScore", Kind::Bool),
                    may("readCompletionStatus", Kind::Bool),
                    may("readProgressMeasure", Kind::Bool),
                    may("writeRawScore", Kind::Bool),
                    may("writeMinScore", Kind::Bool),
                    may("writeMaxScore", Kind::Bool),
                    may("writeCompletionStatus", Kind::Bool),
                    may("writeProgressMeasure", Kind::Bool),
                ]
            },
        ),
        (ADLNAV, "presentation") => (const { &[optional("navigationInterface")] }, &[]),
        (ADLNAV, "navigationInterface") => (const { &[many("hideLMSUI")] }, &[]),
        (ADLNAV, "hideLMSUI") => {
            let words = if standard == Standard::Scorm2004Second {
                HIDE_2ND
            } else {
                HIDE_LATER
            };
            return Some(ElementRule {
                children: &[],
                attributes: &[],
                text: Some(Kind::Words(words)),
            });
        }
        _ => return None,
    };
    Some(ElementRule {
        children,
        attributes,
        text: None,
    })
}

pub(crate) fn is_4th(standard: Standard) -> bool {
    standard == Standard::Scorm2004Fourth
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        for good in [
            "PT1H30M",
            "P1D",
            "P1Y2M3DT4H5M6.5S",
            "PT0S",
            "PT90M",
            "PT0.25S",
        ] {
            assert!(is_duration(good), "{good}");
        }
        for bad in [
            "", "P", "PT", "1H", "P1H", "PT1M1H", "PT1.5H", "P1DT", "-P1D", "PTS", "PT1..5S",
        ] {
            assert!(!is_duration(bad), "{bad}");
        }
    }

    #[test]
    fn numbers_have_no_exponent() {
        assert_eq!(parse_number(" 0.70 "), Some(0.7));
        for bad in ["", "1e-1", "inf", "NaN", "0,7", "70%"] {
            assert_eq!(parse_number(bad), None, "{bad}");
        }
    }
}
