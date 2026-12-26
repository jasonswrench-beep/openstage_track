//! The names that a profile may use, to catch misspelled ones. A profile covers every standard, so these are the
//! elements of SCORM 1.2 and of all editions of SCORM 2004 together.

const ELEMENTS: &[&str] = &[
    // SCORM 1.2
    "cmi.core.student_id",
    "cmi.core.student_name",
    "cmi.core.lesson_location",
    "cmi.core.credit",
    "cmi.core.lesson_status",
    "cmi.core.entry",
    "cmi.core.score.raw",
    "cmi.core.score.min",
    "cmi.core.score.max",
    "cmi.core.total_time",
    "cmi.core.lesson_mode",
    "cmi.core.exit",
    "cmi.core.session_time",
    "cmi.suspend_data",
    "cmi.launch_data",
    "cmi.comments",
    "cmi.comments_from_lms",
    "cmi.objectives.n.id",
    "cmi.objectives.n.score.raw",
    "cmi.objectives.n.score.min",
    "cmi.objectives.n.score.max",
    "cmi.objectives.n.status",
    "cmi.student_data.mastery_score",
    "cmi.student_data.max_time_allowed",
    "cmi.student_data.time_limit_action",
    "cmi.student_preference.audio",
    "cmi.student_preference.language",
    "cmi.student_preference.speed",
    "cmi.student_preference.text",
    "cmi.interactions.n.id",
    "cmi.interactions.n.objectives.n.id",
    "cmi.interactions.n.time",
    "cmi.interactions.n.type",
    "cmi.interactions.n.correct_responses.n.pattern",
    "cmi.interactions.n.weighting",
    "cmi.interactions.n.student_response",
    "cmi.interactions.n.result",
    "cmi.interactions.n.latency",
    // SCORM 2004, where it differs
    "cmi.comments_from_learner.n.comment",
    "cmi.comments_from_learner.n.location",
    "cmi.comments_from_learner.n.timestamp",
    "cmi.comments_from_lms.n.comment",
    "cmi.comments_from_lms.n.location",
    "cmi.comments_from_lms.n.timestamp",
    "cmi.completion_status",
    "cmi.completion_threshold",
    "cmi.credit",
    "cmi.entry",
    "cmi.exit",
    "cmi.interactions.n.timestamp",
    "cmi.interactions.n.learner_response",
    "cmi.interactions.n.description",
    "cmi.learner_id",
    "cmi.learner_name",
    "cmi.learner_preference.audio_level",
    "cmi.learner_preference.language",
    "cmi.learner_preference.delivery_speed",
    "cmi.learner_preference.audio_captioning",
    "cmi.location",
    "cmi.max_time_allowed",
    "cmi.mode",
    "cmi.objectives.n.score.scaled",
    "cmi.objectives.n.success_status",
    "cmi.objectives.n.completion_status",
    "cmi.objectives.n.progress_measure",
    "cmi.objectives.n.description",
    "cmi.progress_measure",
    "cmi.scaled_passing_score",
    "cmi.score.scaled",
    "cmi.score.raw",
    "cmi.score.min",
    "cmi.score.max",
    "cmi.session_time",
    "cmi.success_status",
    "cmi.time_limit_action",
    "cmi.total_time",
    "adl.nav.request",
    "adl.data.n.id",
    "adl.data.n.store",
];

/// The last part of an element whose values are fixed words, and those words.
const WORDS: &[(&str, &[&str])] = &[
    (
        "lesson_status",
        &[
            "passed",
            "completed",
            "failed",
            "incomplete",
            "browsed",
            "not attempted",
        ],
    ),
    (
        "completion_status",
        &["completed", "incomplete", "not attempted", "unknown"],
    ),
    ("success_status", &["passed", "failed", "unknown"]),
    ("exit", &["time-out", "suspend", "logout", "normal", ""]),
];

pub fn is_element(name: &str) -> bool {
    ELEMENTS.contains(&name)
}

/// Whether this is the first part of an element's name, such as "cmi.interactions".
pub fn is_group(name: &str) -> bool {
    let start = format!("{name}.");
    ELEMENTS.iter().any(|element| element.starts_with(&start))
}

/// The values that an element can have, if they are fixed words.
pub fn words_of(name: &str) -> Option<&'static [&'static str]> {
    let last = name.rsplit('.').next()?;
    WORDS
        .iter()
        .find(|(element, _)| *element == last)
        .map(|(_, words)| *words)
}
