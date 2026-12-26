//! Scenarios name data-model elements and functions in neutral words, so that
//! one scenario can test packages of any standard.

/// The names that one standard uses for the neutral words.
#[derive(Debug)]
pub struct Vocabulary {
    /// For messages, such as "SCORM 1.2".
    pub standard: &'static str,
    /// Neutral word and real name, or `None` if the standard has no such thing.
    pub functions: &'static [(&'static str, Option<&'static str>)],
    pub elements: &'static [(&'static str, Option<&'static str>)],
    /// Writes a number of seconds as the standard's time limit.
    pub time_limit: fn(u32) -> String,
    /// Errors that a well-made course causes too, as function and code.
    pub harmless_errors: &'static [(&'static str, &'static str)],
}

pub static SCORM_12: Vocabulary = Vocabulary {
    standard: "SCORM 1.2",
    functions: &[
        ("initialize", Some("LMSInitialize")),
        ("terminate", Some("LMSFinish")),
        ("getValue", Some("LMSGetValue")),
        ("setValue", Some("LMSSetValue")),
        ("commit", Some("LMSCommit")),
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
    time_limit: |seconds| {
        let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
        format!("{hours:04}:{minutes:02}:{:02}", seconds % 60)
    },
    harmless_errors: &[],
};

pub static SCORM_2004: Vocabulary = Vocabulary {
    standard: "SCORM 2004",
    functions: &[
        ("initialize", Some("Initialize")),
        ("terminate", Some("Terminate")),
        ("getValue", Some("GetValue")),
        ("setValue", Some("SetValue")),
        ("commit", Some("Commit")),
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
    time_limit: |seconds| format!("PT{seconds}S"),
    harmless_errors: &[
        // The standard has no other way to say that nothing is saved yet.
        ("GetValue", "403"),
    ],
};

impl Vocabulary {
    /// The real name of an element. A name that is not a neutral word is taken
    /// as it is. An `Err` says why it can't apply to this standard.
    pub fn element<'a>(&self, word: &'a str) -> Result<&'a str, String> {
        self.look_up(self.elements, word)
    }

    pub fn function<'a>(&self, word: &'a str) -> Result<&'a str, String> {
        self.look_up(self.functions, word)
    }

    fn look_up<'a>(
        &self,
        words: &'static [(&'static str, Option<&'static str>)],
        word: &'a str,
    ) -> Result<&'a str, String> {
        match words.iter().find(|(neutral, _)| *neutral == word) {
            Some((_, Some(name))) => Ok(name),
            Some((_, None)) => Err(format!("{} has no \"{word}\".", self.standard)),
            None => Ok(word),
        }
    }
}
