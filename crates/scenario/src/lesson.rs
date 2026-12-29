use std::io;
use std::sync::Arc;

use track_server::{Action, Course, Kind, Sco, TrackServer};

use crate::scenario::{Overrides, Scenario, SessionStep, Setting, Step};
use crate::words::{CMI5, SCORM_12, SCORM_2004, Vocabulary, XAPI};

/// What a scenario plays.
#[derive(Clone, Debug)]
pub enum Lesson {
    Sco(Box<Sco>),
    /// The activity at a place in a cmi5 or xAPI course.
    Activity {
        course: Arc<Course>,
        at: usize,
    },
}

/// A lesson with a scenario's changes in it.
pub(crate) struct Ready(Lesson);

impl Lesson {
    pub fn id(&self) -> &str {
        match self {
            Self::Sco(sco) => &sco.id,
            Self::Activity { course, at } => &course.activities[*at].id,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Self::Sco(sco) => &sco.title,
            Self::Activity { course, at } => &course.activities[*at].title,
        }
    }

    /// The names that this lesson's standard uses.
    pub fn words(&self) -> &'static Vocabulary {
        match self {
            Self::Sco(sco) if sco.scorm2004.is_some() => &SCORM_2004,
            Self::Sco(_) => &SCORM_12,
            Self::Activity { course, .. } => match course.kind {
                Kind::Cmi5 => &CMI5,
                Kind::Xapi => &XAPI,
            },
        }
    }

    /// Whether LMS profiles make a difference. They describe how systems answer
    /// SCORM calls. A record store has no such freedom.
    pub fn has_profiles(&self) -> bool {
        matches!(self, Self::Sco(_))
    }

    /// Whether the course can keep a learner out of a lesson.
    pub fn has_sequencing(&self) -> bool {
        matches!(self, Self::Sco(sco) if sco.scorm2004.is_some())
    }

    /// Whether the lesson is on another website. A browser lets Track open such a
    /// page, but not look into it or act in it.
    pub fn is_outside(&self) -> bool {
        matches!(self, Self::Activity { course, at } if course.activities[*at].is_outside())
    }

    /// Why a scenario can't be run on this lesson, if it needs something that the
    /// standard doesn't have or that Track can't do there.
    pub fn refuses(&self, scenario: &Scenario) -> Option<String> {
        if self.is_outside() && scenario.steps.iter().any(acts) {
            return Some(
                "it clicks or types in the course, and Track can't do that in a lesson on another \
                 website"
                    .into(),
            );
        }
        let changes = &scenario.course;
        let words = self.words();
        let timed = changes.time_limit_seconds.is_some() || changes.time_limit_action.is_some();
        let needs = [
            ("timeLimit", timed, "a time limit"),
            (
                "masteryScore",
                changes.mastery_score.is_some(),
                "a mastery score",
            ),
        ];
        let missing = needs
            .into_iter()
            .find(|(word, needed, _)| *needed && words.element(word).is_err());
        missing.map(|(_, _, what)| {
            format!(
                "it sets {what}, and {} has nothing to tell a course about that",
                words.standard
            )
        })
    }

    /// Whether the package gives the lesson this.
    pub(crate) fn sets(&self, setting: Setting) -> bool {
        let Self::Sco(sco) = self else {
            return false;
        };
        let value = match setting {
            Setting::TimeLimit => &sco.max_time_allowed,
        };
        value.as_ref().is_some_and(|value| !value.trim().is_empty())
    }

    pub(crate) fn ready(&self, changes: &Overrides) -> Ready {
        let mut lesson = self.clone();
        match &mut lesson {
            Self::Sco(sco) => {
                if let Some(score) = &changes.mastery_score {
                    sco.mastery_score = Some(score.clone());
                }
                if let Some(seconds) = changes.time_limit_seconds {
                    sco.max_time_allowed = Some((self.words().time_limit)(seconds));
                }
                if let Some(action) = &changes.time_limit_action {
                    sco.time_limit_action = Some(action.clone());
                }
                if let Some(data) = &changes.launch_data {
                    sco.data_from_lms = Some(data.clone());
                }
            }
            Self::Activity { course, at } => {
                let activity = &mut Arc::make_mut(course).activities[*at];
                if let Some(score) = &changes.mastery_score {
                    activity.mastery_score = score.trim().parse().ok();
                }
                if let Some(data) = &changes.launch_data {
                    activity.launch_parameters = Some(data.clone());
                }
            }
        }
        Ready(lesson)
    }
}

/// Whether Track itself has to do something in the course's page.
fn acts(step: &Step) -> bool {
    let acts = |action: &Action| !matches!(action, Action::Wait { .. });
    match step {
        Step::Act(action) => acts(action),
        Step::Session(SessionStep::Learner { actions, .. }) => actions.iter().flatten().any(acts),
        Step::Session(_) => false,
    }
}

impl Ready {
    /// The address that plays the lesson.
    pub fn launch(&self, server: &TrackServer, new_attempt: bool) -> io::Result<String> {
        match &self.0 {
            Lesson::Sco(sco) if new_attempt => server.launch_new_attempt((**sco).clone()),
            Lesson::Sco(sco) => server.launch((**sco).clone()),
            Lesson::Activity { course, at } => server.launch_activity(course, *at, new_attempt),
        }
    }
}
