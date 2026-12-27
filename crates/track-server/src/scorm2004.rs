//! The server's part in SCORM 2004. The player page emulates the LMS and follows
//! the sequencing rules (see `packages/scorm2004`). The server remembers what the
//! page needs when it loads again, and does not look inside the JSON.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::session::Values;
use crate::{LessonMode, Sco, Settings};

/// A course as the manifest describes it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Scorm2004 {
    /// `2nd`, `3rd` or `4th`.
    pub edition: String,
    /// One of the `courses` in the report of `crates/inspect`.
    pub course: Value,
}

impl Scorm2004 {
    /// The identifier of the course's organization.
    pub(crate) fn id(&self) -> &str {
        self.course["id"].as_str().unwrap_or_default()
    }
}

/// What the LMS knows about a learner in one course.
#[derive(Default)]
pub struct Course {
    /// Tracking data, as the page left it.
    pub state: Option<Value>,
    /// The lesson that was opened last, if one is still open or has yet to be
    /// taken into account.
    pub open: Option<Visit>,
    /// Where the learner or the lesson wants to go next.
    pub request: Option<Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Visit {
    pub activity: String,
    /// As the LMS saved them.
    pub values: Values,
    pub initialized: bool,
    pub terminated: bool,
}

/// `CourseVisit` in `packages/scorm2004/src/visit.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisitInfo {
    #[serde(flatten)]
    manifest: Scorm2004,
    learner: Learner,
    state: Option<Value>,
    previous: Option<Visit>,
    request: Option<Value>,
    start_over: bool,
    overrides: Overrides,
}

#[derive(Debug, Serialize)]
struct Learner {
    id: String,
    name: String,
    credit: bool,
    mode: LessonMode,
}

#[derive(Debug, Serialize)]
struct Overrides {
    activity: String,
    values: Values,
}

impl Course {
    /// `fresh` means that a person chose `sco` just now. Otherwise the page
    /// loaded again by itself.
    pub(crate) fn visit(
        &self,
        settings: &Settings,
        sco: &Sco,
        manifest: &Scorm2004,
        fresh: bool,
        start_over: bool,
    ) -> VisitInfo {
        let chosen = serde_json::json!({ "type": "open", "target": sco.id });
        let values = [
            ("cmi.launch_data", &sco.data_from_lms),
            ("cmi.max_time_allowed", &sco.max_time_allowed),
            ("cmi.time_limit_action", &sco.time_limit_action),
            ("cmi.scaled_passing_score", &sco.mastery_score),
        ];
        VisitInfo {
            manifest: manifest.clone(),
            learner: Learner {
                id: settings.student_id.clone(),
                name: settings.student_name.clone(),
                credit: settings.credit,
                mode: settings.lesson_mode,
            },
            state: self.state.clone(),
            previous: self.open.clone(),
            request: if fresh {
                Some(chosen)
            } else {
                self.request.clone()
            },
            start_over,
            overrides: Overrides {
                activity: sco.id.clone(),
                values: values
                    .into_iter()
                    .filter_map(|(name, value)| Some((name.to_string(), value.clone()?)))
                    .collect(),
            },
        }
    }
}

/// What the page opened, and what is known about the learner by now.
#[derive(Debug, Deserialize)]
pub struct Opened {
    pub state: Value,
    pub navigation: Option<Navigation>,
    pub delivery: Option<Delivery>,
}

#[derive(Debug, Deserialize)]
pub struct Navigation {
    pub request: String,
    pub opened: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Delivery {
    pub activity: String,
    pub attempt: u32,
    pub asset: bool,
    pub entry: String,
    pub values: Values,
    /// Elements to show as empty, because the lesson has not set them.
    pub unset: Vec<String>,
}
