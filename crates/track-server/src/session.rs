use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use crate::log::{CallRecord, LogEntry, Record, Warning};
use crate::{timespan, Behavior, LessonMode, Save, Sco, Settings};

/// Courses often call `LMSFinish` while the page is unloading, so its last calls
/// can arrive just after it reports closing. Wait for this much silence.
const QUIET: Duration = Duration::from_millis(250);

type Values = BTreeMap<String, String>;
type Listener = Arc<dyn Fn() + Send + Sync>;

/// Current data-model values, by full element name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataSnapshot {
    pub values: Values,
    /// Elements changed since the last commit. A crash would lose them.
    pub uncommitted: BTreeSet<String>,
}

/// What the player page sends.
#[derive(Debug, Deserialize)]
pub struct Message {
    seq: u64,
    #[serde(flatten)]
    body: MessageBody,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum MessageBody {
    Call(Box<CallRecord>),
    Closing,
}

/// What the player page needs to run the course.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchInfo {
    launch: usize,
    title: String,
    course_url: String,
    data: Values,
    behavior: Behavior,
}

/// The learner's saved progress in one SCO.
struct Attempt {
    number: u32,
    /// Value for `cmi.core.entry` at the next launch.
    entry: &'static str,
    /// Values as of the last commit.
    saved: Values,
}

impl Attempt {
    fn new(number: u32) -> Self {
        Self {
            number,
            entry: "ab-initio",
            saved: Values::new(),
        }
    }
}

struct Launch {
    sco: String,
    attempt: u32,
    asset: bool,
    save: Save,
    keep_without_suspend: bool,
    data: DataSnapshot,
    next_seq: u64,
    /// Messages that arrived ahead of an earlier one.
    early: BTreeMap<u64, MessageBody>,
    last_heard: Instant,
    initialized: bool,
    finished: bool,
    /// Something was saved for the next visit.
    saved: bool,
    /// Values as the LMS has them.
    kept: Values,
    /// Ended as a crash would, so nothing more is heard from it.
    killed: bool,
    closing: bool,
    closed: bool,
}

struct Selection {
    sco: Sco,
    new_attempt: bool,
}

#[derive(Default)]
struct State {
    selection: Option<Selection>,
    attempts: HashMap<String, Attempt>,
    launches: Vec<Launch>,
    log: Vec<LogEntry>,
    listener: Option<Listener>,
}

pub struct Session {
    settings: Settings,
    state: Mutex<State>,
}

impl Session {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            state: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs the listener with the state unlocked, so it may read the session.
    fn notify(&self) {
        let listener = self.lock().listener.clone();
        if let Some(listener) = listener {
            listener();
        }
    }

    pub fn set_listener(&self, listener: Listener) {
        self.lock().listener = Some(listener);
    }

    pub fn select(&self, sco: Sco, new_attempt: bool) {
        self.lock().selection = Some(Selection { sco, new_attempt });
    }

    pub fn log_from(&self, first: usize) -> Vec<LogEntry> {
        self.lock().log.get(first..).unwrap_or_default().to_vec()
    }

    pub fn data(&self) -> DataSnapshot {
        let state = self.lock();
        state
            .launches
            .last()
            .map(|launch| launch.data.clone())
            .unwrap_or_default()
    }

    pub fn saved(&self) -> Values {
        let state = self.lock();
        state
            .launches
            .last()
            .map(|launch| launch.kept.clone())
            .unwrap_or_default()
    }

    pub fn is_open(&self) -> bool {
        self.lock()
            .launches
            .last()
            .is_some_and(|launch| !launch.closed)
    }

    pub fn kill(&self) {
        // A course that never stops calling is cut off in the middle.
        let deadline = Instant::now() + QUIET * 4;
        loop {
            let wait = {
                let mut state = self.lock();
                let number = state.launches.len();
                let Some(launch) = state.launches.last_mut() else {
                    return;
                };
                if launch.closed {
                    return;
                }
                let wait = QUIET.saturating_sub(launch.last_heard.elapsed());
                if wait.is_zero() || Instant::now() >= deadline {
                    launch.killed = true;
                    state.close(number);
                    break;
                }
                wait
            };
            std::thread::sleep(wait);
        }
        self.notify();
    }

    /// Marks the latest launch as closing and returns its number, if it is open.
    pub fn close_current(&self) -> Option<usize> {
        let mut state = self.lock();
        let number = state.launches.len();
        let launch = state.launches.last_mut()?;
        launch.closing = true;
        (!launch.closed).then_some(number)
    }

    /// Ends the previous launch, then begins one for the selected SCO.
    /// `course_base` is the address the package is served under.
    pub async fn start(&self, course_base: &str) -> Option<LaunchInfo> {
        if let Some(previous) = self.close_current() {
            self.settle(previous).await;
        }
        let info = self.lock().begin(&self.settings, course_base);
        self.notify();
        info
    }

    /// Waits for a closing launch to go quiet, then closes it.
    pub async fn settle(&self, number: usize) {
        loop {
            let wait = {
                let mut state = self.lock();
                let Some(launch) = number.checked_sub(1).and_then(|i| state.launches.get(i)) else {
                    return;
                };
                if launch.closed {
                    return;
                }
                let wait = QUIET.saturating_sub(launch.last_heard.elapsed());
                if wait.is_zero() {
                    state.close(number);
                }
                wait
            };
            if wait.is_zero() {
                self.notify();
                return;
            }
            tokio::time::sleep(wait).await;
        }
    }

    /// Takes messages from the player page. Returns whether the launch is now
    /// waiting to be settled, or `None` if there is no such launch.
    pub fn receive(&self, number: usize, messages: Vec<Message>) -> Option<bool> {
        let settling = self.lock().receive(number, messages)?;
        self.notify();
        Some(settling)
    }
}

impl State {
    fn begin(&mut self, settings: &Settings, course_base: &str) -> Option<LaunchInfo> {
        let Selection { sco, new_attempt } = self.selection.as_mut()?;
        let attempt = self
            .attempts
            .entry(sco.id.clone())
            .or_insert_with(|| Attempt::new(1));
        // Only the first page load starts over. Reloading it continues.
        if std::mem::take(new_attempt) && attempt.entry != "ab-initio" {
            *attempt = Attempt::new(attempt.number + 1);
        }

        let mut values = initial_values(settings, sco);
        values.extend(attempt.saved.clone());
        values.insert("cmi.core.entry".into(), attempt.entry.into());

        let (sco_id, number, entry) = (sco.id.clone(), attempt.number, attempt.entry);
        let asset = sco.asset;
        let info = LaunchInfo {
            launch: self.launches.len() + 1,
            title: sco.title.clone(),
            course_url: format!("{course_base}{}", sco.launch),
            data: values.clone(),
            behavior: settings.profile.behavior.clone(),
        };
        self.launches.push(Launch {
            sco: sco_id,
            attempt: number,
            asset,
            save: settings.profile.behavior.save,
            keep_without_suspend: settings.profile.behavior.keep_without_suspend,
            kept: values.clone(),
            killed: false,
            data: DataSnapshot {
                values,
                uncommitted: BTreeSet::new(),
            },
            next_seq: 1,
            early: BTreeMap::new(),
            last_heard: Instant::now(),
            initialized: false,
            finished: false,
            saved: false,
            closing: false,
            closed: false,
        });
        self.push(
            info.launch,
            Record::Launched {
                time: now(),
                entry: entry.into(),
            },
        );
        Some(info)
    }

    fn receive(&mut self, number: usize, messages: Vec<Message>) -> Option<bool> {
        let launch = self.launches.get_mut(number.checked_sub(1)?)?;
        if launch.killed {
            return Some(false);
        }
        launch.last_heard = Instant::now();
        for message in messages {
            // The page repeats what it could not confirm, so skip known numbers.
            if message.seq >= launch.next_seq {
                launch.early.entry(message.seq).or_insert(message.body);
            }
        }
        while let Some(body) = {
            let launch = &mut self.launches[number - 1];
            launch.early.remove(&launch.next_seq)
        } {
            self.launches[number - 1].next_seq += 1;
            self.apply(number, body);
        }
        let launch = &self.launches[number - 1];
        Some(launch.closing && !launch.closed)
    }

    fn apply(&mut self, number: usize, body: MessageBody) {
        let launch = &mut self.launches[number - 1];
        let mut call = match body {
            MessageBody::Closing => {
                launch.closing = true;
                return;
            }
            MessageBody::Call(call) => *call,
        };
        if launch.closed {
            call.warnings.push(Warning::new(
                "call-after-close",
                "This call arrived after the launch had ended, so its data was not kept.",
            ));
            self.push(number, Record::Call(call));
            return;
        }

        for (name, value) in &call.changes {
            launch.data.values.insert(name.clone(), value.clone());
            launch.data.uncommitted.insert(name.clone());
        }
        if call.returned == "true" {
            match call.function.as_str() {
                "LMSInitialize" => launch.initialized = true,
                "LMSFinish" => launch.finished = true,
                _ => {}
            }
            let saves = match launch.save {
                Save::Always => true,
                Save::Commit => matches!(call.function.as_str(), "LMSCommit" | "LMSFinish"),
                Save::Terminate => call.function == "LMSFinish",
            };
            if saves {
                launch.saved = true;
                launch.kept = launch.data.values.clone();
                launch.data.uncommitted.clear();
                if let Some(attempt) = self.attempts.get_mut(&launch.sco) {
                    attempt.saved = launch.kept.clone();
                }
            }
        }
        self.push(number, Record::Call(call));
    }

    /// Ends a launch and works out what the next one will start with.
    fn close(&mut self, number: usize) {
        let mut warnings = Vec::new();
        let early = std::mem::take(&mut self.launches[number - 1].early);
        if !early.is_empty() {
            warnings.push(Warning::new(
                "calls-missing",
                "Some calls made while the page was closing were lost, so the log has a gap.",
            ));
            for body in early.into_values() {
                self.apply(number, body);
            }
        }

        let launch = &mut self.launches[number - 1];
        launch.closed = true;
        let finished = launch.finished;
        if !launch.initialized {
            if !launch.asset {
                warnings.push(Warning::new(
                    "initialize-missing",
                    "The course never called LMSInitialize successfully.",
                ));
            }
        } else if !finished {
            warnings.push(Warning::new(
                "finish-missing",
                "The course closed without calling LMSFinish.",
            ));
            if !launch.data.uncommitted.is_empty() {
                let names: Vec<_> = launch.data.uncommitted.iter().cloned().collect();
                warnings.push(Warning::new(
                    "data-not-committed",
                    format!(
                        "These values were set but never saved, so they are lost: {}.",
                        names.join(", ")
                    ),
                ));
            }
        }

        if launch.initialized || launch.saved {
            if let Some(attempt) = self.attempts.get_mut(&launch.sco) {
                attempt.settle(launch.keep_without_suspend);
            }
        }
        self.push(
            number,
            Record::Closed {
                time: now(),
                finished,
                warnings,
            },
        );
    }

    fn push(&mut self, number: usize, record: Record) {
        let launch = &self.launches[number - 1];
        self.log.push(LogEntry {
            index: self.log.len(),
            launch: number,
            sco: launch.sco.clone(),
            attempt: launch.attempt,
            record,
        });
    }
}

impl Attempt {
    /// Applies the rules for the end of a launch: the session time joins the
    /// total, and only an exit of "suspend" makes the next entry "resume".
    fn settle(&mut self, keep_without_suspend: bool) {
        let exit = self.saved.remove("cmi.core.exit").unwrap_or_default();
        if exit != "suspend" && !keep_without_suspend {
            self.saved.remove("cmi.suspend_data");
            self.saved.remove("cmi.core.lesson_location");
        }
        self.entry = if exit == "suspend" { "resume" } else { "" };

        let session_time = self.saved.remove("cmi.core.session_time");
        if let (Some(session), Some(total)) =
            (session_time, self.saved.get_mut("cmi.core.total_time"))
        {
            *total = timespan::add(total, &session);
        }
    }
}

fn initial_values(settings: &Settings, sco: &Sco) -> Values {
    let optional = |value: &Option<String>| value.clone().unwrap_or_default();
    let credit = if settings.credit {
        "credit"
    } else {
        "no-credit"
    };
    let mode = match settings.lesson_mode {
        LessonMode::Browse => "browse",
        LessonMode::Normal => "normal",
        LessonMode::Review => "review",
    };
    [
        ("cmi.core.student_id", settings.student_id.clone()),
        ("cmi.core.student_name", settings.student_name.clone()),
        ("cmi.core.lesson_location", String::new()),
        ("cmi.core.credit", credit.into()),
        ("cmi.core.lesson_status", "not attempted".into()),
        ("cmi.core.entry", String::new()),
        ("cmi.core.score.raw", String::new()),
        ("cmi.core.score.min", String::new()),
        ("cmi.core.score.max", String::new()),
        ("cmi.core.total_time", "0000:00:00.00".into()),
        ("cmi.core.lesson_mode", mode.into()),
        ("cmi.core.exit", String::new()),
        ("cmi.core.session_time", String::new()),
        ("cmi.suspend_data", String::new()),
        ("cmi.launch_data", optional(&sco.data_from_lms)),
        ("cmi.comments", String::new()),
        ("cmi.comments_from_lms", String::new()),
        (
            "cmi.student_data.mastery_score",
            optional(&sco.mastery_score),
        ),
        (
            "cmi.student_data.max_time_allowed",
            optional(&sco.max_time_allowed),
        ),
        (
            "cmi.student_data.time_limit_action",
            optional(&sco.time_limit_action),
        ),
        ("cmi.student_preference.audio", "0".into()),
        ("cmi.student_preference.language", String::new()),
        ("cmi.student_preference.speed", "0".into()),
        ("cmi.student_preference.text", "0".into()),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect()
}

fn now() -> String {
    humantime::format_rfc3339_millis(SystemTime::now()).to_string()
}
