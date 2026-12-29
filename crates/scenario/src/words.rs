//! Scenarios name data-model elements and functions in neutral words, so that
//! one scenario can test packages of any standard.

use std::collections::BTreeMap;

/// How a standard does what a neutral function stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function<'a> {
    /// A call of this name.
    Named(&'a str),
    /// A statement with this verb. Once the store accepts it, `element` is "true".
    Statement { verb: &'a str, element: &'a str },
    /// Any request that the record store accepts.
    Request,
}

/// An element that no single value in the learner data holds.
#[derive(Debug)]
pub struct Derived {
    pub name: &'static str,
    /// Whether it depends on a value in the learner data.
    pub from: fn(&str) -> bool,
    pub read: fn(&BTreeMap<String, String>) -> String,
    /// What an empty value means, for the results, if "(empty)" doesn't say it.
    pub unset: Option<&'static str>,
}

type Names<T> = &'static [(&'static str, Option<T>)];

/// The names that one standard uses for the neutral words.
#[derive(Debug)]
pub struct Vocabulary {
    /// For messages, such as "SCORM 1.2".
    pub standard: &'static str,
    /// Neutral word and real name, or `None` if the standard has no such thing.
    pub functions: Names<Function<'static>>,
    pub elements: Names<&'static str>,
    pub derived: &'static [Derived],
    /// Codes of warnings that differ from SCORM's.
    pub warnings: Names<&'static str>,
    /// Writes a number of seconds as the standard's time limit.
    pub time_limit: fn(u32) -> String,
    /// Errors that a well-made course causes too, as function and code.
    pub harmless_errors: &'static [(&'static str, &'static str)],
}

pub static SCORM_12: Vocabulary = Vocabulary {
    standard: "SCORM 1.2",
    functions: &[
        ("initialize", Some(Function::Named("LMSInitialize"))),
        ("terminate", Some(Function::Named("LMSFinish"))),
        ("getValue", Some(Function::Named("LMSGetValue"))),
        ("setValue", Some(Function::Named("LMSSetValue"))),
        ("commit", Some(Function::Named("LMSCommit"))),
    ],
    elements: &[
        // One element holds both in SCORM 1.2.
        ("completion", Some("cmi.core.lesson_status")),
        ("success", Some("cmi.core.lesson_status")),
        ("score", Some("cmi.core.score.raw")),
        ("masteryScore", Some("cmi.student_data.mastery_score")),
        ("progress", None),
        ("completionThreshold", None),
        ("location", Some("cmi.core.lesson_location")),
        ("suspendData", Some("cmi.suspend_data")),
        ("entry", Some("cmi.core.entry")),
        ("exit", Some("cmi.core.exit")),
        ("learnerName", Some("cmi.core.student_name")),
        ("learnerId", Some("cmi.core.student_id")),
        ("sessionTime", Some("cmi.core.session_time")),
        ("totalTime", Some("cmi.core.total_time")),
        ("timeLimit", Some("cmi.student_data.max_time_allowed")),
        (
            "timeLimitAction",
            Some("cmi.student_data.time_limit_action"),
        ),
    ],
    derived: &[],
    warnings: &[],
    time_limit: |seconds| {
        let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
        format!("{hours:04}:{minutes:02}:{:02}", seconds % 60)
    },
    harmless_errors: &[],
};

pub static SCORM_2004: Vocabulary = Vocabulary {
    standard: "SCORM 2004",
    functions: &[
        ("initialize", Some(Function::Named("Initialize"))),
        ("terminate", Some(Function::Named("Terminate"))),
        ("getValue", Some(Function::Named("GetValue"))),
        ("setValue", Some(Function::Named("SetValue"))),
        ("commit", Some(Function::Named("Commit"))),
    ],
    elements: &[
        ("completion", Some("cmi.completion_status")),
        ("success", Some("cmi.success_status")),
        // From -1 to 1, as is the score to pass.
        ("score", Some("cmi.score.scaled")),
        ("masteryScore", Some("cmi.scaled_passing_score")),
        ("progress", Some("cmi.progress_measure")),
        ("completionThreshold", Some("cmi.completion_threshold")),
        ("location", Some("cmi.location")),
        ("suspendData", Some("cmi.suspend_data")),
        ("entry", Some("cmi.entry")),
        ("exit", Some("cmi.exit")),
        ("learnerName", Some("cmi.learner_name")),
        ("learnerId", Some("cmi.learner_id")),
        ("sessionTime", Some("cmi.session_time")),
        ("totalTime", Some("cmi.total_time")),
        ("timeLimit", Some("cmi.max_time_allowed")),
        ("timeLimitAction", Some("cmi.time_limit_action")),
    ],
    derived: &[],
    warnings: &[],
    time_limit: |seconds| format!("PT{seconds}S"),
    harmless_errors: &[
        // The standard has no other way to say that nothing is saved yet.
        ("GetValue", "403"),
    ],
};

/// Warnings about calls that only SCORM has.
const NO_COMMIT: (&str, Option<&str>) = ("data-not-committed", None);
const NO_LOST_CALLS: (&str, Option<&str>) = ("calls-missing", None);

/// What a course saved as documents in the record store. It has no other place
/// for the learner's progress.
const SAVED_STATE: Derived = Derived {
    name: "suspendData",
    from: |name| name.starts_with("state."),
    read: |values| {
        let saved = values.iter().filter(|(name, _)| name.starts_with("state."));
        saved
            .map(|(_, value)| value.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    },
    unset: None,
};

fn is_true(values: &BTreeMap<String, String>, name: &str) -> bool {
    values.get(name).is_some_and(|value| value == "true")
}

pub static CMI5: Vocabulary = Vocabulary {
    standard: "cmi5",
    functions: &[
        (
            "initialize",
            Some(Function::Statement {
                verb: "initialized",
                element: "cmi5.initialized",
            }),
        ),
        (
            "terminate",
            Some(Function::Statement {
                verb: "terminated",
                element: "cmi5.terminated",
            }),
        ),
        ("getValue", None),
        ("setValue", None),
        ("commit", None),
    ],
    elements: &[
        ("completion", Some("completion")),
        ("success", Some("success")),
        // From 0 to 1, as is the score to pass.
        ("score", Some("cmi5.score.scaled")),
        ("masteryScore", Some("cmi5.masteryScore")),
        // From 0 to 100.
        ("progress", Some("cmi5.progress")),
        ("completionThreshold", None),
        ("location", None),
        ("suspendData", Some("suspendData")),
        ("entry", None),
        ("exit", None),
        ("learnerName", None),
        ("learnerId", None),
        ("sessionTime", None),
        ("totalTime", None),
        ("timeLimit", None),
        ("timeLimitAction", None),
    ],
    derived: &[
        Derived {
            name: "completion",
            from: |name| name == "cmi5.completed",
            read: |values| {
                let completed = is_true(values, "cmi5.completed");
                if completed { "completed" } else { "incomplete" }.into()
            },
            unset: None,
        },
        Derived {
            name: "success",
            from: |name| matches!(name, "cmi5.passed" | "cmi5.failed"),
            read: |values| {
                // A learner may fail first and pass later. The reverse can't be.
                if is_true(values, "cmi5.passed") {
                    "passed"
                } else if is_true(values, "cmi5.failed") {
                    "failed"
                } else {
                    "unknown"
                }
                .into()
            },
            unset: None,
        },
        SAVED_STATE,
    ],
    warnings: &[
        ("initialize-missing", Some("initialized-missing")),
        ("finish-missing", Some("terminated-missing")),
        NO_COMMIT,
        NO_LOST_CALLS,
    ],
    time_limit: |_| String::new(),
    harmless_errors: &[],
};

pub static XAPI: Vocabulary = Vocabulary {
    standard: "xAPI",
    functions: &[
        // xAPI has no statement that every course must begin or end with.
        ("initialize", Some(Function::Request)),
        ("terminate", None),
        ("getValue", None),
        ("setValue", None),
        ("commit", None),
    ],
    elements: &[
        ("completion", Some("completion")),
        ("success", Some("success")),
        ("score", Some("xapi.score.scaled")),
        ("masteryScore", None),
        ("progress", Some("xapi.progress")),
        ("completionThreshold", None),
        ("location", None),
        ("suspendData", Some("suspendData")),
        ("entry", None),
        ("exit", None),
        ("learnerName", None),
        ("learnerId", None),
        ("sessionTime", None),
        ("totalTime", None),
        ("timeLimit", None),
        ("timeLimitAction", None),
    ],
    derived: &[
        Derived {
            name: "completion",
            from: |name| name == "xapi.completion",
            read: |values| match values.get("xapi.completion").map(String::as_str) {
                Some("true") => "completed".into(),
                Some("false") => "incomplete".into(),
                _ => String::new(),
            },
            unset: Some(
                "no statement that the LMS stored says in its result whether the lesson is completed",
            ),
        },
        Derived {
            name: "success",
            from: |name| name == "xapi.success",
            read: |values| match values.get("xapi.success").map(String::as_str) {
                Some("true") => "passed".into(),
                Some("false") => "failed".into(),
                _ => String::new(),
            },
            unset: Some(
                "no statement that the LMS stored says in its result whether the learner passed",
            ),
        },
        SAVED_STATE,
    ],
    warnings: &[
        ("initialize-missing", Some("statements-missing")),
        ("finish-missing", None),
        NO_COMMIT,
        NO_LOST_CALLS,
    ],
    time_limit: |_| String::new(),
    harmless_errors: &[],
};

impl Vocabulary {
    /// The real name of an element. A name that is not a neutral word is taken
    /// as it is. An `Err` says why it can't apply to this standard.
    pub fn element<'a>(&self, word: &'a str) -> Result<&'a str, String> {
        self.look_up(self.elements, word, |word| word)
    }

    pub fn function<'a>(&self, word: &'a str) -> Result<Function<'a>, String> {
        self.look_up(self.functions, word, Function::Named)
    }

    /// The standard's own code for a warning, or `None` if it has no such warning.
    pub fn warning<'a>(&self, code: &'a str) -> Option<&'a str> {
        self.look_up(self.warnings, code, |code| code).ok()
    }

    /// An element's value, by the name that [`element`](Self::element) gives.
    pub fn read(&self, values: &BTreeMap<String, String>, name: &str) -> String {
        match self.derived.iter().find(|derived| derived.name == name) {
            Some(derived) => (derived.read)(values),
            None => values.get(name).cloned().unwrap_or_default(),
        }
    }

    /// What to show for an element that has no value.
    pub fn unset(&self, name: &str) -> &'static str {
        let derived = self.derived.iter().find(|derived| derived.name == name);
        derived
            .and_then(|derived| derived.unset)
            .unwrap_or("(empty)")
    }

    /// Whether a change of the value `changed` can change the element `name`.
    pub fn depends(&self, name: &str, changed: &str) -> bool {
        match self.derived.iter().find(|derived| derived.name == name) {
            Some(derived) => (derived.from)(changed),
            None => name == changed,
        }
    }

    fn look_up<'a, T: Copy>(
        &self,
        words: &[(&'static str, Option<T>)],
        word: &'a str,
        own: impl Fn(&'a str) -> T,
    ) -> Result<T, String> {
        match words.iter().find(|(neutral, _)| *neutral == word) {
            Some((_, Some(name))) => Ok(*name),
            Some((_, None)) => Err(format!("{} has no \"{word}\".", self.standard)),
            None => Ok(own(word)),
        }
    }
}
