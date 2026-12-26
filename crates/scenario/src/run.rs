use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use track_server::{Action, Profile, Record, Settings, StageCommand, StageReply, TrackServer};

use crate::check::{Facts, Holds, Verdict, Visit, warnings_of};
use crate::lesson::{Lesson, Ready};
use crate::result::{Item, LogWarning, Named, Outcome, RunResult, StepOutcome, StepResult};
use crate::scenario::{Attempt, Check, Condition, Otherwise, Scenario, SessionStep, Step};

/// A little longer than the stage itself waits, so that its reason is heard.
const OPENING: Duration = Duration::from_secs(40);
const CLOSING: Duration = Duration::from_secs(10);
const ACTING: Duration = Duration::from_secs(15);
/// A message box in the course holds up everything until the person answers it.
const AFTER_PERSON: Duration = Duration::from_secs(120);
/// Calls reach the log a moment after the course makes them.
const SETTLED: Duration = Duration::from_millis(200);

/// Shows the course and speaks for the person. The window is one, and a
/// command-line runner with a hidden browser can be another.
pub trait Host {
    /// Loads `server.stage_url()` in a browser view, which must keep it open until
    /// the run ends. Called once in each run.
    fn show(&self, server: &Arc<TrackServer>) -> Result<(), String>;

    /// Asks the person to play the course, and returns when they are done.
    /// Returns false if there is nobody to ask.
    fn learner(&self, instructions: &str) -> bool;

    /// A step begins. `number` counts from 1.
    fn step(&self, _number: usize, _text: &str) {}

    /// Whether the person wants the run to end now.
    fn stopped(&self) -> bool {
        false
    }
}

/// One scenario to run on one lesson, in one kind of LMS.
pub struct Plan<'a> {
    /// The unpacked package.
    pub root: &'a Path,
    pub lesson: &'a Lesson,
    pub scenario: &'a Scenario,
    pub profile: &'a Profile,
}

pub struct Run {
    pub result: RunResult,
    /// The scenario with everything the person did written into it, so that it can
    /// run again without them.
    pub recorded: Scenario,
}

/// Runs a scenario from a clean start. Blocks until it ends.
pub fn run(plan: &Plan, host: &dyn Host) -> Run {
    let settings = settings_for(plan);
    let mut result = RunResult {
        scenario: Named {
            id: plan.scenario.id.clone(),
            name: plan.scenario.name.clone(),
        },
        profile: Named {
            id: plan.profile.id.clone(),
            name: plan.profile.name.clone(),
        },
        item: Item {
            identifier: plan.lesson.id().into(),
            title: plan.lesson.title().into(),
        },
        outcome: Outcome::Fail,
        problem: None,
        steps: Vec::new(),
        warnings: Vec::new(),
        data: Default::default(),
        log: Vec::new(),
    };
    let mut recorded = plan.scenario.clone();

    let server = TrackServer::start(plan.root, settings)
        .map(Arc::new)
        .map_err(|error| format!("Track could not start its local server: {error}."));
    let shown = server.and_then(|server| host.show(&server).map(|()| server));
    let server = match shown {
        Ok(server) => server,
        Err(problem) => {
            result.problem = Some(problem);
            return Run { result, recorded };
        }
    };

    let mut session = Session {
        plan,
        lesson: plan.lesson.ready(&plan.scenario.course),
        host,
        server: &server,
        visit_start: 0,
        last_visit: None,
        closed_as: None,
        abrupt: Vec::new(),
    };
    let mut ended = None;
    for (at, step) in recorded.steps.iter_mut().enumerate() {
        let text = describe(step);
        let mut done = StepResult {
            number: at + 1,
            check: matches!(step, Step::Session(SessionStep::Check(_))),
            text,
            outcome: StepOutcome::Skipped,
            expected: None,
            actual: None,
            log_index: None,
        };
        if ended.is_none() {
            host.step(done.number, &done.text);
            match session.take(step, &mut done) {
                Ok(()) => {}
                Err(end) => {
                    if let End::Problem(_) = end {
                        done.outcome = StepOutcome::Fail;
                    }
                    ended = Some(end);
                }
            }
        }
        result.steps.push(done);
    }

    result.data = session.values();
    let abrupt = session.abrupt;
    let unfinished = plan.lesson.words().warning("finish-missing");
    result.log = server.log();
    result.warnings = result
        .log
        .iter()
        .flat_map(|entry| {
            warnings_of(entry)
                .iter()
                .map(move |warning| (entry, warning))
        })
        // The scenario itself kept the course from finishing.
        .filter(|(entry, warning)| {
            Some(warning.code.as_str()) != unfinished || !abrupt.contains(&entry.launch)
        })
        .map(|(entry, warning)| LogWarning {
            code: warning.code.clone(),
            message: warning.message.clone(),
            log_index: entry.index,
        })
        .collect();
    let any = |outcome| result.steps.iter().any(|step| step.outcome == outcome);
    result.outcome = match &ended {
        Some(End::Stopped) => Outcome::Stopped,
        Some(End::Locked(_)) => Outcome::Locked,
        Some(End::Problem(_)) => Outcome::Fail,
        None if any(StepOutcome::Fail) => Outcome::Fail,
        None if any(StepOutcome::Warning) || !result.warnings.is_empty() => Outcome::Warning,
        None => Outcome::Pass,
    };
    if let Some(End::Problem(problem) | End::Locked(problem)) = ended {
        result.problem = Some(problem);
    }
    Run { result, recorded }
}

fn settings_for(plan: &Plan) -> Settings {
    let mut settings = Settings {
        profile: plan.profile.clone(),
        ..Settings::default()
    };
    if let Some(learner) = &plan.scenario.learner {
        settings.student_id = learner.id.clone();
        settings.student_name = learner.name.clone();
    }
    let course = &plan.scenario.course;
    settings.lesson_mode = course.mode.unwrap_or(settings.lesson_mode);
    settings.credit = course.credit.unwrap_or(settings.credit);
    settings
}

/// Why a run ended before its last step.
enum End {
    Stopped,
    Problem(String),
    /// SCORM 2004 sequencing didn't let a new learner into the lesson, and why.
    Locked(String),
}

struct Session<'a> {
    plan: &'a Plan<'a>,
    /// The lesson, with what the scenario changes about it.
    lesson: Ready,
    host: &'a dyn Host,
    server: &'a TrackServer,
    /// Where the latest visit begins in the log.
    visit_start: usize,
    last_visit: Option<Visit>,
    /// How the latest visit ended, once it has.
    closed_as: Option<Visit>,
    /// Launches that the scenario ended with no goodbye.
    abrupt: Vec<usize>,
}

impl Session<'_> {
    fn take(&mut self, step: &mut Step, done: &mut StepResult) -> Result<(), End> {
        match step {
            Step::Session(SessionStep::Open { attempt }) => self.open(*attempt)?,
            Step::Session(SessionStep::Close { abrupt }) => self.close(*abrupt)?,
            Step::Session(SessionStep::Learner {
                instructions,
                actions,
            }) => match actions {
                Some(actions) => {
                    for action in actions {
                        self.act(action)?;
                    }
                }
                None => *actions = Some(self.person(instructions)?),
            },
            Step::Session(SessionStep::Check(check)) => return self.check(check, done),
            Step::Act(action) => self.act(action)?,
        }
        done.outcome = StepOutcome::Pass;
        Ok(())
    }

    fn ask(&self, command: StageCommand, patience: Duration) -> Result<StageReply, End> {
        let stopped = || self.host.stopped();
        match self.server.ask_stage(command, patience, &stopped) {
            Some(StageReply::Failed { problem }) => Err(End::Problem(problem)),
            Some(reply) => Ok(reply),
            None if stopped() => Err(End::Stopped),
            None => Err(End::Problem(
                "The course view stopped answering. A message box in the course can cause this."
                    .into(),
            )),
        }
    }

    fn act(&self, action: &Action) -> Result<(), End> {
        if let Action::Drag { .. } = action {
            // Said here too, so that it doesn't take a browser to find out.
            return Err(End::Problem(
                "The learner dragged something here, and Track can't repeat that. This part has to be played by hand.".into(),
            ));
        }
        let patience = match action {
            Action::Wait { seconds } => ACTING + Duration::from_secs_f64(*seconds),
            _ => ACTING,
        };
        let action = action.clone();
        self.ask(StageCommand::Act { action }, patience).map(drop)
    }

    fn person(&self, instructions: &str) -> Result<Vec<Action>, End> {
        self.ask(StageCommand::Record, ACTING)?;
        if !self.host.learner(instructions) {
            return Err(if self.host.stopped() {
                End::Stopped
            } else {
                End::Problem("A person has to play this step. Run the scenario once in the window and save it with what you did, and then it runs by itself.".into())
            });
        }
        match self.ask(StageCommand::EndRecording, AFTER_PERSON)? {
            StageReply::Recorded { actions } => Ok(actions),
            _ => Ok(Vec::new()),
        }
    }

    fn open(&mut self, attempt: Attempt) -> Result<(), End> {
        self.last_visit = self.closed_as.take();
        self.visit_start = self.server.log().len();
        let url = self.lesson.launch(self.server, attempt == Attempt::New);
        let url = url.map_err(|error| End::Problem(format!("{error}.")))?;
        self.ask(StageCommand::Open { url }, OPENING)?;
        match self.locked() {
            Some(reason) => Err(End::Locked(reason)),
            None => Ok(()),
        }
    }

    /// Why the course's rules kept the lesson closed at the first visit, if they
    /// did. At a later one, the learner's own session caused it, and the checks
    /// that follow say what is wrong.
    fn locked(&self) -> Option<String> {
        if self.visit_start > 0 || !self.plan.lesson.has_sequencing() {
            return None;
        }
        self.wait_until(SETTLED * 5, || !self.server.log().is_empty());
        let log = self.server.log();
        match &log.first()?.record {
            Record::Navigation {
                opened: None,
                notes,
                ..
            } => Some(format!(
                "The course's own rules keep this lesson closed for a new learner. {}",
                notes.join(" ")
            )),
            _ => None,
        }
    }

    fn close(&mut self, abrupt: bool) -> Result<(), End> {
        let screen = self.read_screen()?;
        if abrupt {
            self.server.kill_launch();
            let launches = self.server.log().last().map(|entry| entry.launch);
            self.abrupt.extend(launches);
        }
        self.ask(StageCommand::Close, CLOSING)?;
        // The course's last calls may still be on their way.
        if !self.wait_until(CLOSING, || !self.server.launch_is_open()) {
            self.server.end_launch();
            self.wait_until(CLOSING, || !self.server.launch_is_open());
        }
        self.closed_as = Some(Visit {
            values: self.server.saved(),
            screen,
        });
        Ok(())
    }

    fn read_screen(&self) -> Result<String, End> {
        match self.ask(StageCommand::Read, ACTING)? {
            StageReply::Text { text } => Ok(text),
            _ => Ok(String::new()),
        }
    }

    /// Values as the course sees them or, after it closed, as the LMS saved them.
    fn values(&self) -> BTreeMap<String, String> {
        match &self.closed_as {
            Some(visit) => visit.values.clone(),
            None => self.server.data().values,
        }
    }

    fn check(&self, check: &Check, done: &mut StepResult) -> Result<(), End> {
        if self.closed_as.is_none() {
            self.settle();
        }
        if let Some(condition) = &check.only_if {
            let verdict = self.test(condition)?;
            if verdict.holds != Holds::Yes {
                done.actual = Some(match verdict.holds {
                    Holds::NotApplicable(reason) => reason,
                    _ => format!("Only checked when {}.", verdict.expected),
                });
                return Ok(());
            }
        }

        let deadline = Instant::now() + Duration::from_secs_f64(check.seconds);
        let verdict = loop {
            let verdict = self.test(&check.that)?;
            if verdict.holds != Holds::No || Instant::now() >= deadline {
                break verdict;
            }
            if self.host.stopped() {
                return Err(End::Stopped);
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        if let Holds::NotApplicable(reason) = verdict.holds {
            done.actual = Some(reason);
            return Ok(());
        }
        done.outcome = match (verdict.holds, check.otherwise) {
            (Holds::Yes, _) => StepOutcome::Pass,
            (_, Otherwise::Fail) => StepOutcome::Fail,
            (_, Otherwise::Warning) => StepOutcome::Warning,
            (_, Otherwise::Skip) => StepOutcome::Skipped,
        };
        done.expected = Some(verdict.expected);
        done.actual = verdict.actual;
        done.log_index = verdict.log_index;
        Ok(())
    }

    fn test(&self, condition: &Condition) -> Result<Verdict, End> {
        let screen = match &self.closed_as {
            _ if !condition.needs_screen() => String::new(),
            Some(visit) => visit.screen.clone(),
            None => self.read_screen()?,
        };
        Ok(condition.test(&Facts {
            words: self.plan.lesson.words(),
            lesson: self.plan.lesson,
            values: &self.values(),
            log: &self.server.log_from(self.visit_start),
            screen: &screen,
            last_visit: self.last_visit.as_ref(),
        }))
    }

    /// Waits until the course has been quiet for a moment, or it never is.
    fn settle(&self) {
        let deadline = Instant::now() + SETTLED * 5;
        let mut length = self.server.log().len();
        while Instant::now() < deadline {
            std::thread::sleep(SETTLED);
            let now = self.server.log().len();
            if now == length {
                return;
            }
            length = now;
        }
    }

    fn wait_until(&self, patience: Duration, ready: impl Fn() -> bool) -> bool {
        let deadline = Instant::now() + patience;
        while !ready() {
            if self.host.stopped() || Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }
}

/// What a step does, for the results.
pub fn describe(step: &Step) -> String {
    match step {
        Step::Session(SessionStep::Open {
            attempt: Attempt::Same,
        }) => "Open the course".into(),
        Step::Session(SessionStep::Open { .. }) => "Open the course as a new attempt".into(),
        Step::Session(SessionStep::Close { abrupt: false }) => "Close the course".into(),
        Step::Session(SessionStep::Close { .. }) => "End the course as a crash would".into(),
        Step::Session(SessionStep::Learner { instructions, .. }) => instructions.clone(),
        Step::Session(SessionStep::Check(check)) => check.name.clone(),
        Step::Act(action) => match action {
            Action::Click { target, label, .. } => {
                format!("Click \"{}\"", label.as_ref().unwrap_or(target))
            }
            Action::Type { target, text } => format!("Type \"{text}\" in \"{target}\""),
            Action::Choose { target, option } => format!("Choose \"{option}\" in \"{target}\""),
            Action::Press { key, .. } => format!("Press {key}"),
            Action::Wait { seconds: 1.0 } => "Wait 1 second".into(),
            Action::Wait { seconds } => format!("Wait {seconds} seconds"),
            Action::Drag { target } => format!("Drag \"{target}\""),
        },
    }
}

/// Runs a scenario against several profiles in a row. What a person does in the
/// first run is repeated in the others. `each` gets every result as it comes.
/// Returns the scenario with everything the person did written into it.
pub fn run_profiles(
    plan: &Plan,
    profiles: &[Profile],
    host: &dyn Host,
    mut each: impl FnMut(RunResult),
) -> Scenario {
    let mut scenario = plan.scenario.clone();
    for profile in profiles {
        if host.stopped() {
            break;
        }
        let run = run(
            &Plan {
                scenario: &scenario,
                profile,
                ..*plan
            },
            host,
        );
        scenario = run.recorded;
        each(run.result);
    }
    scenario
}
