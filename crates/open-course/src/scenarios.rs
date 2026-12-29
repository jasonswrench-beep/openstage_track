use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;

use openstage_inspect::Report;
use openstage_scenario::{
    Host, Lesson, Named, Plan, RunResult, Scenario, SessionStep, Step, run_profiles,
};
use serde::Serialize;
use track_server::{Profile, TrackServer};

use crate::{Listener, Player, Track, lock, next_source, nothing_open};

/// Where the latest scenario run is.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStatus {
    pub running: bool,
    /// Position of the lesson in `report.items`.
    pub item: usize,
    pub scenario: Option<Named>,
    /// The profiles it runs against, in order.
    pub profiles: Vec<Named>,
    /// How many of them are done.
    pub done: usize,
    /// The page to show in the course view while the run goes on. Each profile has
    /// a page of its own.
    pub stage_url: Option<String>,
    pub step: Option<StepStatus>,
    pub learner: Option<Learner>,
    /// Scenarios that can be repeated without the person, by lesson.
    pub recorded: Vec<(usize, String)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StepStatus {
    pub number: usize,
    pub total: usize,
    pub text: String,
}

/// The run waits for the person to play the course and say that they are done.
#[derive(Clone, Debug, Serialize)]
pub struct Learner {
    pub instructions: String,
}

/// A run in progress, as its own thread and the window both see it.
struct Progress {
    status: Mutex<RunStatus>,
    /// The person said that they are done, or the run should stop.
    answered: Condvar,
    stop: AtomicBool,
    server: Mutex<Option<(u64, Arc<TrackServer>)>>,
    results: Arc<Mutex<Vec<(usize, RunResult)>>>,
    recordings: Recordings,
    on_update: Listener,
}

/// By place of the lesson in the report, and scenario.
type Recordings = Arc<Mutex<HashMap<(usize, String), Scenario>>>;

/// The scenario runs of one open package.
#[derive(Default)]
pub struct Runs {
    latest: Option<Arc<Progress>>,
    thread: Option<JoinHandle<()>>,
    /// The newest result for each lesson, scenario and profile.
    results: Arc<Mutex<Vec<(usize, RunResult)>>>,
    recordings: Recordings,
}

impl Runs {
    fn is_running(&self) -> bool {
        self.latest
            .as_ref()
            .is_some_and(|run| lock(&run.status).running)
    }

    /// Lets a lesson be played by hand again, unless a scenario is still running.
    pub(crate) fn make_way(&mut self) -> io::Result<()> {
        if self.is_running() {
            return Err(io::Error::other("a scenario is running, so stop it first"));
        }
        self.latest = None;
        Ok(())
    }

    /// The server whose log and data the window should show, if a run's.
    pub(crate) fn shown(&self) -> Option<(u64, Arc<TrackServer>)> {
        let run = self.latest.as_ref()?;
        lock(&run.server).clone()
    }

    fn stop(&self) {
        if let Some(run) = &self.latest {
            run.stop.store(true, Ordering::SeqCst);
            // Taken so that a run about to wait can't miss this.
            let _status = lock(&run.status);
            run.answered.notify_all();
        }
    }

    pub(crate) fn stop_and_wait(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Runs {
    fn drop(&mut self) {
        // The thread ends by itself soon after.
        self.stop();
    }
}

impl Host for Progress {
    fn show(&self, server: &Arc<TrackServer>) -> Result<(), String> {
        let listener = Arc::clone(&self.on_update);
        server.on_update(move || listener());
        *lock(&self.server) = Some((next_source(), Arc::clone(server)));
        lock(&self.status).stage_url = Some(server.stage_url());
        (self.on_update)();
        Ok(())
    }

    fn learner(&self, instructions: &str) -> bool {
        let mut status = lock(&self.status);
        status.learner = Some(Learner {
            instructions: instructions.into(),
        });
        drop(status);
        (self.on_update)();
        let mut status = lock(&self.status);
        while status.learner.is_some() && !self.stopped() {
            status = self
                .answered
                .wait(status)
                .unwrap_or_else(PoisonError::into_inner);
        }
        status.learner = None;
        drop(status);
        (self.on_update)();
        !self.stopped()
    }

    fn step(&self, number: usize, text: &str) {
        if let Some(step) = &mut lock(&self.status).step {
            step.number = number;
            step.text = text.into();
        }
        (self.on_update)();
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

impl Track {
    /// Runs a scenario on a lesson against one or more profiles, in the
    /// background. With `replay`, it repeats what the person did last time.
    pub fn run_scenario(
        &self,
        item: usize,
        scenario: &str,
        profiles: &[String],
        replay: bool,
    ) -> Result<(), String> {
        let profiles: Vec<Profile> = profiles
            .iter()
            .map(|id| self.profile(id))
            .collect::<Result<_, _>>()?;
        if profiles.is_empty() {
            return Err("choose at least one LMS profile".into());
        }
        let mut open = lock(&self.open);
        let package = open.as_mut().ok_or_else(|| nothing_open().to_string())?;
        package.runs.make_way().map_err(|error| error.to_string())?;
        let player = package.player.as_ref();
        let player = player.ok_or_else(|| nothing_open().to_string())?;
        let lesson = lesson_for(player, &package.report, item, &profiles)?;
        let scenario = if replay {
            let recordings = lock(&package.runs.recordings);
            let recording = recordings.get(&(item, scenario.to_string())).cloned();
            recording.ok_or("run this scenario once before you replay it")?
        } else {
            self.scenario(scenario)?
        };
        if let Some(reason) = lesson.refuses(&scenario) {
            return Err(reason);
        }

        let named = |id: &str, name: &str| Named {
            id: id.into(),
            name: name.into(),
        };
        let progress = Arc::new(Progress {
            status: Mutex::new(RunStatus {
                running: true,
                item,
                scenario: Some(named(&scenario.id, &scenario.name)),
                profiles: profiles.iter().map(|p| named(&p.id, &p.name)).collect(),
                step: Some(StepStatus {
                    number: 0,
                    total: scenario.steps.len(),
                    text: String::new(),
                }),
                ..RunStatus::default()
            }),
            answered: Condvar::new(),
            stop: AtomicBool::new(false),
            server: Mutex::new(None),
            results: Arc::clone(&package.runs.results),
            recordings: Arc::clone(&package.runs.recordings),
            on_update: Arc::clone(&package.on_update),
        });
        package.runs.latest = Some(Arc::clone(&progress));
        let folder = Arc::clone(&player.folder);
        // Track couldn't see what the person did there, so it can't repeat it.
        let can_repeat = !lesson.is_outside();
        let thread = std::thread::Builder::new()
            .name("scenario".into())
            .spawn(move || {
                let recorded = run_profiles(
                    &Plan {
                        root: folder.path(),
                        lesson: &lesson,
                        scenario: &scenario,
                        profile: &profiles[0],
                    },
                    &profiles,
                    &*progress,
                    |result| progress.add(item, result),
                );
                progress.finish(item, recorded, can_repeat);
            })
            .map_err(|error| error.to_string())?;
        package.runs.thread = Some(thread);
        Ok(())
    }

    /// Whether [`run_scenario`](Self::run_scenario) would take this, or why not.
    pub fn can_run(&self, item: usize, scenario: &str, profiles: &[String]) -> Result<(), String> {
        let profiles = profiles.iter().map(|id| self.profile(id));
        let profiles: Vec<Profile> = profiles.collect::<Result<_, _>>()?;
        let scenario = self.scenario(scenario)?;
        let open = lock(&self.open);
        let package = open.as_ref().ok_or_else(|| nothing_open().to_string())?;
        let player = package.player.as_ref();
        let player = player.ok_or_else(|| nothing_open().to_string())?;
        let lesson = lesson_for(player, &package.report, item, &profiles)?;
        lesson.refuses(&scenario).map_or(Ok(()), Err)
    }

    pub fn scenario_status(&self) -> RunStatus {
        let open = lock(&self.open);
        let Some(package) = open.as_ref() else {
            return RunStatus::default();
        };
        let latest = package.runs.latest.as_ref();
        let mut status = latest.map_or_else(RunStatus::default, |run| lock(&run.status).clone());
        status.recorded = lock(&package.runs.recordings).keys().cloned().collect();
        status
    }

    /// The person has played the part that the run was waiting for.
    pub fn learner_done(&self) {
        if let Some(run) = self.latest_run() {
            lock(&run.status).learner = None;
            run.answered.notify_all();
        }
    }

    /// Ends the run. Its results so far are kept.
    pub fn stop_scenario(&self) {
        if let Some(package) = lock(&self.open).as_ref() {
            package.runs.stop();
        }
    }

    /// The newest result for each lesson, scenario and profile since the package
    /// was opened, in the order they were run.
    pub fn results(&self) -> Vec<RunResult> {
        let open = lock(&self.open);
        let results = open.as_ref().map(|package| lock(&package.runs.results));
        results.map_or_else(Vec::new, |results| {
            results.iter().map(|(_, result)| result.clone()).collect()
        })
    }

    /// The results of the latest run, one for each profile that it got to.
    pub fn latest_results(&self) -> Vec<RunResult> {
        let Some(run) = self.latest_run() else {
            return Vec::new();
        };
        let status = lock(&run.status).clone();
        let results = lock(&run.results);
        let newest = |profile: &Named| {
            results.iter().find(|(item, result)| {
                *item == status.item
                    && status.scenario.as_ref() == Some(&result.scenario)
                    && result.profile == *profile
            })
        };
        let profiles = status.profiles.iter().take(status.done);
        profiles
            .filter_map(newest)
            .map(|(_, result)| result.clone())
            .collect()
    }

    /// Writes a scenario with what the person did in it, so that it can run by
    /// itself, and adds that file to the list of scenarios.
    pub fn save_recording(&self, item: usize, scenario: &str, file: &Path) -> Result<(), String> {
        let recording = {
            let open = lock(&self.open);
            let package = open.as_ref().ok_or_else(|| nothing_open().to_string())?;
            let recordings = lock(&package.runs.recordings);
            let recording = recordings.get(&(item, scenario.to_string())).cloned();
            recording.ok_or("run this scenario once before you save it")?
        };
        let recorded = Scenario {
            id: format!("{}-recorded", recording.id),
            name: format!("{} (recorded)", recording.name),
            ..recording
        };
        let text = serde_json::to_string_pretty(&recorded).map_err(|error| error.to_string())?;
        std::fs::write(file, text + "\n").map_err(|error| error.to_string())?;
        self.add_file(file.to_path_buf()).map(drop)
    }

    fn latest_run(&self) -> Option<Arc<Progress>> {
        let open = lock(&self.open);
        open.as_ref()?.runs.latest.clone()
    }
}

/// The lesson to run a scenario on, if that makes sense with these profiles.
fn lesson_for(
    player: &Player,
    report: &Report,
    item: usize,
    profiles: &[Profile],
) -> Result<Lesson, String> {
    let lesson = player.lesson(report, item);
    let lesson = lesson.ok_or_else(|| nothing_open().to_string())?;
    if matches!(&lesson, Lesson::Sco(sco) if sco.asset) {
        return Err("this page never talks to an LMS, so a scenario has nothing to check".into());
    }
    if !lesson.has_profiles() && profiles.iter().any(|profile| profile.id != "standard") {
        return Err(format!(
            "LMS profiles are about SCORM calls, so in {} only \"standard\" can be chosen",
            lesson.words().standard
        ));
    }
    Ok(lesson)
}

impl Progress {
    fn add(&self, item: usize, result: RunResult) {
        let same = |(other, old): &(usize, RunResult)| {
            *other == item
                && old.scenario.id == result.scenario.id
                && old.profile.id == result.profile.id
        };
        let mut results = lock(&self.results);
        results.retain(|entry| !same(entry));
        results.push((item, result));
        drop(results);
        lock(&self.status).done += 1;
        (self.on_update)();
    }

    fn finish(&self, item: usize, recorded: Scenario, can_repeat: bool) {
        let learner_actions = |step: &Step| match step {
            Step::Session(SessionStep::Learner { actions, .. }) => Some(actions.is_some()),
            _ => None,
        };
        let mut played = recorded.steps.iter().filter_map(learner_actions).peekable();
        // Only a session that was played to its end can be repeated.
        if can_repeat && played.peek().is_some() && played.all(|done| done) {
            lock(&self.recordings).insert((item, recorded.id.clone()), recorded);
        }
        let mut status = lock(&self.status);
        status.running = false;
        status.stage_url = None;
        status.step = None;
        drop(status);
        (self.on_update)();
    }
}
