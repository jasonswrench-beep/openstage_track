//! The rules that cmi5 adds to xAPI for statements from an activity: sections
//! 7.1, 9 and 10 of the cmi5 specification.
//!
//! Section 6.3 lets an LMS refuse statements that break them. Track does, and
//! says why, so that the author sees the same failure that a strict LMS gives.

use serde_json::Value;

use super::store::agent_key;
use super::time;
use crate::log::Warning;

pub const CATEGORY: &str = "https://w3id.org/xapi/cmi5/context/categories/cmi5";
pub const MOVE_ON_CATEGORY: &str = "https://w3id.org/xapi/cmi5/context/categories/moveon";
pub const SESSION_ID: &str = "https://w3id.org/xapi/cmi5/context/extensions/sessionid";
pub const MASTERY_SCORE: &str = "https://w3id.org/xapi/cmi5/context/extensions/masteryscore";
pub const PROGRESS: &str = "https://w3id.org/xapi/cmi5/result/extensions/progress";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Initialized,
    Completed,
    Passed,
    Failed,
    Terminated,
    /// One that only the LMS may use.
    Lms,
}

impl Verb {
    pub fn of(statement: &Value) -> Option<Self> {
        match statement["verb"]["id"].as_str()? {
            "http://adlnet.gov/expapi/verbs/initialized" => Some(Self::Initialized),
            "http://adlnet.gov/expapi/verbs/completed" => Some(Self::Completed),
            "http://adlnet.gov/expapi/verbs/passed" => Some(Self::Passed),
            "http://adlnet.gov/expapi/verbs/failed" => Some(Self::Failed),
            "http://adlnet.gov/expapi/verbs/terminated" => Some(Self::Terminated),
            "http://adlnet.gov/expapi/verbs/launched"
            | "https://w3id.org/xapi/adl/verbs/abandoned"
            | "https://w3id.org/xapi/adl/verbs/waived"
            | "https://w3id.org/xapi/adl/verbs/satisfied" => Some(Self::Lms),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Initialized => "initialized",
            Self::Completed => "completed",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Terminated => "terminated",
            Self::Lms => "LMS",
        }
    }
}

/// Whether the statement says that it is one of cmi5's own.
pub fn is_defined(statement: &Value) -> bool {
    has_activity(statement, "category", CATEGORY)
}

fn has_activity(statement: &Value, list: &str, id: &str) -> bool {
    match &statement["context"]["contextActivities"][list] {
        Value::Array(list) => list.iter().any(|activity| activity["id"] == id),
        single => single["id"] == id,
    }
}

/// What is known about the launch when a statement arrives.
pub struct Situation<'a> {
    pub actor: &'a Value,
    pub activity: &'a str,
    pub publisher_id: &'a str,
    pub registration: &'a str,
    pub session: &'a str,
    pub mastery_score: Option<f64>,
    /// `false` in browse and review mode.
    pub is_normal: bool,
    /// Verbs of cmi5's own statements that were accepted in this session.
    pub used: &'a [Verb],
    /// Whether the course has sent "initialized", even if it was refused. This
    /// keeps one mistake from being reported again for every later statement.
    pub tried_to_initialize: bool,
    /// Whether an earlier session of this registration passed or completed.
    pub was_passed: bool,
    pub was_completed: bool,
    pub initialized_at: Option<i64>,
    pub terminated_at: Option<i64>,
    /// Latest time in any statement so far.
    pub latest: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Verdict {
    /// Reasons to refuse the statement.
    pub refusals: Vec<Warning>,
    /// Things to improve in a statement that is accepted.
    pub advice: Vec<Warning>,
}

impl Verdict {
    fn refuse(&mut self, code: &str, message: impl Into<String>) {
        self.refusals.push(Warning::new(code, message));
    }

    fn advise(&mut self, code: &str, message: impl Into<String>) {
        self.advice.push(Warning::new(code, message));
    }
}

/// Checks a statement that already has the right structure for xAPI.
pub fn check(statement: &Value, now: &Situation) -> Verdict {
    let mut verdict = Verdict::default();
    let verb = Verb::of(statement);
    if statement["verb"]["id"] == super::VOIDED {
        verdict.refuse(
            "verb-not-allowed",
            "A cmi5 activity must not void statements.",
        );
        return verdict;
    }
    let defined = is_defined(statement);
    check_common(&mut verdict, statement, now);
    let forgotten = verb
        .filter(|verb| !defined && *verb != Verb::Lms && statement["object"]["id"] == now.activity);
    if let Some(verb) = forgotten {
        let message = format!(
            "This \"{}\" statement doesn't have cmi5's category ({CATEGORY}), so it doesn't count \
             for the LMS.",
            verb.name()
        );
        if verb == Verb::Initialized && !now.tried_to_initialize {
            verdict.refuse("category-missing", message);
            return verdict;
        }
        verdict.advise("category-missing", message);
    }
    check_order(&mut verdict, statement, now, defined, verb);
    if defined {
        match verb {
            None => verdict.refuse(
                "verb-not-allowed",
                "Only cmi5's own verbs may have cmi5's category.",
            ),
            Some(Verb::Lms) => verdict.refuse(
                "verb-not-allowed",
                "Only the LMS may use this verb, not the course.",
            ),
            Some(verb) => {
                check_verb(&mut verdict, statement, now, verb);
                check_result(&mut verdict, statement, now, verb);
            }
        }
    } else if has_activity(statement, "category", MOVE_ON_CATEGORY) {
        verdict.refuse(
            "moveon-category-wrong",
            "Only cmi5's own statements may have the moveon category.",
        );
    }
    verdict
}

/// Rules for every statement in a session, with cmi5's verbs or not.
fn check_common(verdict: &mut Verdict, statement: &Value, now: &Situation) {
    if statement["id"].is_null() {
        verdict.refuse("statement-id-missing", "cmi5 statements need an id.");
    }
    match statement["timestamp"].as_str().and_then(time::timestamp) {
        None => verdict.refuse("timestamp-missing", "cmi5 statements need a timestamp."),
        Some(timestamp) if !timestamp.utc => verdict.refuse(
            "timestamp-not-utc",
            "The timestamp must be in UTC, ending in Z.",
        ),
        Some(_) => {}
    }
    if agent_key(&statement["actor"]) != agent_key(now.actor)
        || statement["actor"]["objectType"] == "Group"
    {
        verdict.refuse(
            "actor-wrong",
            "The actor must be the one from the launch address.",
        );
    }
    let context = &statement["context"];
    if !context["registration"]
        .as_str()
        .is_some_and(|id| id.eq_ignore_ascii_case(now.registration))
    {
        verdict.refuse(
            "registration-wrong",
            "context.registration must be the registration from the launch address.",
        );
    }
    let session = &context["extensions"][SESSION_ID];
    let is_grouped = has_activity(statement, "grouping", now.publisher_id);
    if session.is_null() && !is_grouped {
        verdict.refuse(
            "context-template-missing",
            "The context must start from contextTemplate in LMS.LaunchData.",
        );
        return;
    }
    if session != now.session {
        verdict.refuse(
            "session-id-wrong",
            "The context must have the session ID from contextTemplate in LMS.LaunchData.",
        );
    }
    if !is_grouped {
        verdict.refuse(
            "context-template-missing",
            "The context must keep the grouping activity from contextTemplate in LMS.LaunchData.",
        );
    }
}

/// The first statement must be "initialized" and the last one "terminated".
/// cmi5 goes by their timestamps.
fn check_order(
    verdict: &mut Verdict,
    statement: &Value,
    now: &Situation,
    defined: bool,
    verb: Option<Verb>,
) {
    let at = statement["timestamp"].as_str().and_then(time::timestamp);
    let at = at.map(|at| at.millis);
    let is = |wanted: Verb| defined && verb == Some(wanted);
    if now.terminated_at.is_some_and(|end| at >= Some(end)) {
        verdict.refuse(
            "statement-after-terminated",
            "\"terminated\" must be the last statement in a session.",
        );
    } else if !is(Verb::Initialized) {
        if !now.tried_to_initialize {
            verdict.refuse(
                "initialized-not-first",
                "\"initialized\" must be the first statement in a session.",
            );
        } else if at.is_some() && at < now.initialized_at {
            verdict.refuse(
                "timestamp-out-of-order",
                "The timestamp is before the one of \"initialized\".",
            );
        }
    }
    if is(Verb::Terminated) && at.is_some() && at < now.latest {
        verdict.refuse(
            "timestamp-out-of-order",
            "The timestamp of \"terminated\" is before the one of an earlier statement.",
        );
    }
}

fn check_verb(verdict: &mut Verdict, statement: &Value, now: &Situation, verb: Verb) {
    let name = verb.name();
    if statement["object"]["id"] != now.activity {
        verdict.refuse(
            "object-wrong",
            "The object's id must be the activityId from the launch address.",
        );
    }
    if !now.is_normal && !matches!(verb, Verb::Initialized | Verb::Terminated) {
        verdict.refuse(
            "launch-mode-ignored",
            format!("\"{name}\" is not allowed when the course is launched to browse or review."),
        );
    }
    let other = match verb {
        Verb::Passed => Some(Verb::Failed),
        Verb::Failed => Some(Verb::Passed),
        _ => None,
    };
    if now.used.contains(&verb) {
        // After "terminated" the order is what's wrong.
        if verb != Verb::Terminated {
            verdict.refuse(
                "verb-repeated",
                format!("\"{name}\" can be used only once in a session."),
            );
        }
    } else if other.is_some_and(|other| now.used.contains(&other)) {
        verdict.refuse(
            "passed-and-failed",
            "A session can have \"passed\" or \"failed\", not both.",
        );
    } else if (verb == Verb::Passed && now.was_passed)
        || (verb == Verb::Completed && now.was_completed)
    {
        verdict.refuse(
            "verb-repeated",
            format!("The learner has already {name} this activity in this registration."),
        );
    } else if verb == Verb::Failed && now.was_passed {
        verdict.refuse(
            "failed-after-passed",
            "\"failed\" can't follow \"passed\" in the same registration.",
        );
    }
}

fn check_result(verdict: &mut Verdict, statement: &Value, now: &Situation, verb: Verb) {
    let name = verb.name();
    let result = &statement["result"];
    let must_be = |wanted: Option<bool>| match wanted {
        Some(value) => format!("must be {value}"),
        None => "is not allowed".to_string(),
    };

    let success = match verb {
        Verb::Passed => Some(true),
        Verb::Failed => Some(false),
        _ => None,
    };
    let completion = (verb == Verb::Completed).then_some(true);
    let mut right = true;
    for (property, wanted) in [("success", success), ("completion", completion)] {
        // xAPI's own check has made sure that these are true or false.
        if result[property].as_bool() != wanted {
            right = false;
            verdict.refuse(
                &format!("{property}-wrong"),
                format!("result.{property} {} in \"{name}\".", must_be(wanted)),
            );
        }
    }
    let needs_category = success.is_some() || completion.is_some();
    if right && has_activity(statement, "category", MOVE_ON_CATEGORY) != needs_category {
        let rule = if needs_category {
            "needs"
        } else {
            "can't have"
        };
        verdict.refuse(
            "moveon-category-wrong",
            format!("\"{name}\" {rule} the category {MOVE_ON_CATEGORY}."),
        );
    }
    if verb != Verb::Initialized && result["duration"].is_null() {
        verdict.refuse(
            "duration-missing",
            format!("\"{name}\" needs result.duration."),
        );
    }
    check_score(verdict, statement, now, verb);

    let progress = &result["extensions"][PROGRESS];
    if !progress.is_null() {
        if !progress.as_u64().is_some_and(|progress| progress <= 100) {
            verdict.refuse(
                "progress-invalid",
                "The progress must be a whole number from 0 to 100.",
            );
        } else if verb == Verb::Completed
            || now.was_completed
            || now.used.contains(&Verb::Completed)
        {
            verdict.advise(
                "progress-after-completed",
                "Progress shouldn't be sent with \"completed\" or after it.",
            );
        }
    }
}

fn check_score(verdict: &mut Verdict, statement: &Value, now: &Situation, verb: Verb) {
    let name = verb.name();
    let score = &statement["result"]["score"];
    if score.is_null() {
        return;
    }
    if !matches!(verb, Verb::Passed | Verb::Failed) {
        verdict.refuse(
            "score-not-allowed",
            format!("A score is allowed only in \"passed\" and \"failed\", not in \"{name}\"."),
        );
        return;
    }
    if !score["raw"].is_null() && (score["min"].is_null() || score["max"].is_null()) {
        verdict.refuse(
            "score-range-missing",
            "A score with raw also needs min and max.",
        );
    }
    let Some(scaled) = score["scaled"].as_f64() else {
        return;
    };
    if scaled < 0.0 {
        verdict.refuse(
            "score-out-of-range",
            format!("The scaled score is {scaled}. cmi5 allows 0 to 1."),
        );
        return;
    }
    let Some(mastery) = now.mastery_score else {
        return;
    };
    let reached = scaled >= mastery;
    if reached != (verb == Verb::Passed) {
        let side = if reached { "at or above" } else { "below" };
        verdict.refuse(
            "score-against-mastery",
            format!(
                "\"{name}\" has a scaled score of {scaled}, which is {side} the mastery score of \
                 {mastery}."
            ),
        );
    } else if statement["context"]["extensions"][MASTERY_SCORE].as_f64() != Some(mastery) {
        verdict.refuse(
            "mastery-score-missing",
            format!("\"{name}\" must repeat the mastery score, {mastery}, in context.extensions."),
        );
    }
}
