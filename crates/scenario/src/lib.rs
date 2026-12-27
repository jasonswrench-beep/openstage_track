//! Runs learner sessions, called scenarios, against a course and checks what
//! the course reported. `docs/scenarios.md` explains scenario files, and
//! `docs/profiles.md` the files that describe how an LMS behaves.
//!
//! [`run`] does one scenario in one kind of LMS, and [`run_profiles`] does it in
//! several. Both need a [`Host`] that can show a web page, because the course
//! runs in a real browser view.

mod builtin;
mod check;
mod elements;
mod lesson;
mod library;
mod result;
mod run;
mod scenario;
mod words;

pub use builtin::{profiles, read_profile, read_scenario, scenarios};
pub use lesson::Lesson;
pub use library::{Problem, check_files, check_library};
pub use result::{Item, LogWarning, Named, Outcome, RunResult, StepOutcome, StepResult};
pub use run::{Host, Plan, Run, describe, run, run_profiles};
pub use scenario::{
    Attempt, CallTest, Check, Condition, Learner, Number, Otherwise, Overrides, Scenario,
    ScreenTest, SessionStep, Step, ValueTest,
};
pub use words::{CMI5, Derived, Function, SCORM_12, SCORM_2004, Vocabulary, XAPI};
