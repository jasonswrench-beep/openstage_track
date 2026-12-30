//! Plays cmi5 and xAPI courses: launches them, and keeps the local record
//! store that they talk to.
//!
//! Everything is held in memory for one test session. Requests arrive through
//! `http.rs`, and every one becomes a line in the call log.

mod answer;
mod cmi5;
mod request;
mod statement;
mod store;
mod time;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use base64::prelude::{Engine, BASE64_STANDARD};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::Serialize;
use serde_json::{json, Value};

use crate::log::{CallRecord, LogEntry, Record, Warning};
use crate::outside;
use crate::session::DataSnapshot;
use crate::{LessonMode, Settings};
use answer::{Remarks, LAUNCH_DATA, PREFERENCES};
use cmi5::Verb;
use request::Refusal;
pub use request::{parse_query, Request, Response};
use store::{agent_key, Document, Owner, Shelf, Store};
pub use store::{Source, StatementEntry};

const VOIDED: &str = "http://adlnet.gov/expapi/verbs/voided";
const XAPI_VERSION: &str = "1.0.3";
/// Addresses in the `.invalid` domain never lead anywhere, so nothing here can
/// be mistaken for a real site.
const HOME: &str = "https://openstage-track.invalid/";
/// Courses often send their last statements while the page is closing. Wait for
/// this much silence before ending the launch.
const QUIET: Duration = Duration::from_millis(500);

type Listener = Arc<dyn Fn() + Send + Sync>;

/// A cmi5 or xAPI course, as its package describes it.
#[derive(Clone, Debug, Default)]
pub struct Course {
    pub kind: Kind,
    /// The publisher's identifier.
    pub id: String,
    pub title: String,
    pub activities: Vec<Activity>,
    /// Every cmi5 block.
    pub blocks: Vec<Block>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Cmi5,
    Xapi,
}

/// Something in the course that can be launched: an assignable unit in cmi5.
#[derive(Clone, Debug, Default)]
pub struct Activity {
    /// The publisher's identifier.
    pub id: String,
    pub title: String,
    /// Relative to the package root, or the whole address of a page on another
    /// website.
    pub launch: String,
    pub move_on: MoveOn,
    pub mastery_score: Option<f64>,
    pub launch_parameters: Option<String>,
    pub entitlement_key: Option<String>,
    /// The course asks for a browser window of its own.
    pub own_window: bool,
    /// Places in [`Course::blocks`] of the blocks around it.
    pub blocks: Vec<usize>,
}

impl Activity {
    /// Whether the course is on another website, not in the package.
    pub fn is_outside(&self) -> bool {
        outside::site_of(&self.launch).is_ok_and(|site| site.is_some())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Block {
    /// The publisher's identifier.
    pub id: String,
    pub title: String,
}

/// What a learner must do in an activity before cmi5 counts it as satisfied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveOn {
    #[default]
    NotApplicable,
    Passed,
    Completed,
    CompletedAndPassed,
    CompletedOrPassed,
}

impl MoveOn {
    /// Reads the value from a course structure. Anything else is the default.
    pub fn parse(text: &str) -> Self {
        [
            Self::Passed,
            Self::Completed,
            Self::CompletedAndPassed,
            Self::CompletedOrPassed,
        ]
        .into_iter()
        .find(|rule| rule.name() == text)
        .unwrap_or_default()
    }

    fn name(self) -> &'static str {
        match self {
            Self::NotApplicable => "NotApplicable",
            Self::Passed => "Passed",
            Self::Completed => "Completed",
            Self::CompletedAndPassed => "CompletedAndPassed",
            Self::CompletedOrPassed => "CompletedOrPassed",
        }
    }

    fn is_met(self, completed: bool, passed: bool) -> bool {
        match self {
            Self::NotApplicable => true,
            Self::Passed => passed,
            Self::Completed => completed,
            Self::CompletedAndPassed => completed && passed,
            Self::CompletedOrPassed => completed || passed,
        }
    }
}

/// What the player page needs to open the course.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchInfo {
    launch: usize,
    title: String,
    course_url: String,
    own_window: bool,
    /// The course is on another website.
    outside: bool,
}

/// One enrolment of the learner in the course. "Start over" makes a new one.
struct Registration {
    id: String,
    progress: Vec<Progress>,
    satisfied_blocks: BTreeSet<usize>,
    satisfied: bool,
}

#[derive(Clone, Default)]
struct Progress {
    launched: bool,
    completed: bool,
    passed: bool,
    failed: bool,
    /// Latest results that the course reported, by data element.
    results: BTreeMap<String, String>,
}

/// What has happened in one launch, as far as cmi5's rules need it.
#[derive(Clone, Default)]
struct SessionState {
    used: Vec<Verb>,
    tried_to_initialize: bool,
    tried_to_terminate: bool,
    initialized_at: Option<i64>,
    terminated_at: Option<i64>,
    latest: Option<i64>,
    read_launch_data: bool,
    read_preferences: bool,
}

impl SessionState {
    /// Takes note of an accepted statement.
    fn note(&mut self, statement: &Value) {
        let at = statement["timestamp"].as_str().and_then(time::timestamp);
        let at = at.map(|at| at.millis);
        self.latest = self.latest.max(at);
        if let Some(verb) = Verb::of(statement).filter(|_| cmi5::is_defined(statement)) {
            self.used.push(verb);
            match verb {
                Verb::Initialized => self.initialized_at = at,
                Verb::Terminated => self.terminated_at = at,
                _ => {}
            }
        }
    }

    /// Takes note of what a statement was meant to be, accepted or not.
    fn tried(&mut self, statement: &Value) {
        let verb = Verb::of(statement);
        self.tried_to_initialize |= verb == Some(Verb::Initialized);
        self.tried_to_terminate |= verb == Some(Verb::Terminated);
    }
}

struct Launch {
    /// Counts launches from 1, as in the call log.
    number: usize,
    activity: usize,
    registration: usize,
    session_id: String,
    /// Credentials, as they stand after "Basic " in the Authorization header.
    token: String,
    /// The last part of the address where a cmi5 course gets its token.
    fetch_key: String,
    fetched: bool,
    session: SessionState,
    statements: usize,
    started: i64,
    last_statement: Option<i64>,
    last_heard: Instant,
    /// The lesson has sent at least one request, even a wrong one.
    heard: bool,
    closing: bool,
    closed: bool,
    /// Ended as a crash would, so nothing more is heard from it.
    killed: bool,
    /// The website that the lesson is on, if it is not in the package.
    site: Option<String>,
    /// The origin that has shown it knows this launch's secret. Only for a lesson
    /// on another website, which may have moved on from `site`.
    origin: Option<String>,
}

impl Launch {
    /// Takes note of the origin that has just shown it knows the secret.
    fn know(&mut self, origin: Option<&str>) {
        if self.site.is_some() && self.origin.is_none() {
            self.origin = origin.map(Into::into);
        }
    }

    /// What else to look at if nothing came from a lesson on another website.
    fn unheard(&self) -> String {
        self.site.as_ref().map_or_else(String::new, |site| {
            format!(
                " The lesson is on {site}, so first check that its page opened, and that the \
                 browser let it send requests to this computer."
            )
        })
    }
}

struct Selection {
    course: Arc<Course>,
    activity: usize,
    new_registration: bool,
}

struct State {
    settings: Settings,
    /// Such as `http://127.0.0.1:50123`.
    origin: String,
    /// The same for lessons on other websites.
    outside_origin: String,
    /// The secret part of the server's addresses.
    token: String,
    /// Another one, for lessons on other websites. It leads only to what they
    /// need, so that they never learn `token`.
    outside_token: String,
    selection: Option<Selection>,
    registrations: Vec<Registration>,
    launches: Vec<Launch>,
    store: Store,
    log: Vec<LogEntry>,
    listener: Option<Listener>,
}

pub struct Lrs {
    state: Mutex<State>,
}

impl Lrs {
    pub fn new(
        settings: Settings,
        (origin, token): (&str, &str),
        (outside_origin, outside_token): (&str, &str),
    ) -> Self {
        Self {
            state: Mutex::new(State {
                settings,
                origin: origin.into(),
                outside_origin: outside_origin.into(),
                token: token.into(),
                outside_token: outside_token.into(),
                selection: None,
                registrations: Vec::new(),
                launches: Vec::new(),
                store: Store::default(),
                log: Vec::new(),
                listener: None,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs the listener with the state unlocked, so it may read the store.
    fn notify(&self) {
        let listener = self.lock().listener.clone();
        if let Some(listener) = listener {
            listener();
        }
    }

    pub fn set_listener(&self, listener: Listener) {
        self.lock().listener = Some(listener);
    }

    /// Chooses what the next [`start`](Self::start) launches.
    pub fn select(&self, course: Arc<Course>, activity: usize, new_registration: bool) {
        self.lock().selection = Some(Selection {
            course,
            activity,
            new_registration,
        });
    }

    /// Whether an activity was ever chosen, rather than a SCORM item.
    pub fn is_in_use(&self) -> bool {
        self.lock().selection.is_some()
    }

    pub fn log_from(&self, first: usize) -> Vec<LogEntry> {
        self.lock().log.get(first..).unwrap_or_default().to_vec()
    }

    pub fn statements_from(&self, first: usize) -> Vec<StatementEntry> {
        let state = self.lock();
        state
            .store
            .entries
            .get(first..)
            .unwrap_or_default()
            .to_vec()
    }

    pub fn data(&self) -> DataSnapshot {
        let state = self.lock();
        DataSnapshot {
            values: state.values(state.launches.len().checked_sub(1)),
            from_earlier_visit: state.is_from_earlier_visit(),
            ..DataSnapshot::default()
        }
    }

    /// Whether the lesson of a launch has sent anything. `None` if there is no
    /// such launch, or it has ended.
    pub fn is_heard(&self, number: usize) -> Option<bool> {
        let state = self.lock();
        let launch = state.launches.get(number.checked_sub(1)?)?;
        (!launch.closed).then_some(launch.heard)
    }

    pub fn is_open(&self) -> bool {
        let state = self.lock();
        state.launches.last().is_some_and(|launch| !launch.closed)
    }

    /// Ends the latest launch as a crash would, once it is quiet for a moment.
    pub fn kill(&self) {
        // A course that never stops asking is cut off in the middle.
        let deadline = Instant::now() + QUIET * 4;
        loop {
            let wait = {
                let mut state = self.lock();
                let Some(launch) = state.launches.last_mut() else {
                    return;
                };
                if launch.closed {
                    return;
                }
                let wait = QUIET.saturating_sub(launch.last_heard.elapsed());
                if wait.is_zero() || Instant::now() >= deadline {
                    launch.killed = true;
                    let at = state.launches.len() - 1;
                    state.end(at);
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
        let number = self.lock().launches.len();
        self.close(number)
    }

    /// Marks a launch as closing. Returns its number if it still has to end.
    pub fn close(&self, number: usize) -> Option<usize> {
        let mut state = self.lock();
        let launch = state.launches.get_mut(number.checked_sub(1)?)?;
        launch.closing = true;
        launch.last_heard = Instant::now();
        (!launch.closed).then_some(number)
    }

    /// Waits for a closing launch to go quiet, then ends it.
    pub async fn settle(&self, number: usize) {
        loop {
            let wait = {
                let mut state = self.lock();
                let Some(launch) = number.checked_sub(1).and_then(|at| state.launches.get(at))
                else {
                    return;
                };
                if launch.closed {
                    return;
                }
                let wait = QUIET.saturating_sub(launch.last_heard.elapsed());
                if wait.is_zero() {
                    state.end(number - 1);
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

    /// Ends the previous launch, then begins one for the chosen activity.
    pub async fn start(&self) -> Option<LaunchInfo> {
        if let Some(previous) = self.close_current() {
            self.settle(previous).await;
        }
        let info = self.lock().begin();
        self.notify();
        info
    }

    /// Whether a page of this origin may talk to Track as a lesson on another
    /// website. Any may until one has shown that it has the launch's secret,
    /// because a website can send the browser on to another address.
    pub fn admits(&self, origin: &str) -> bool {
        let state = self.lock();
        state.launches.last().is_some_and(|launch| {
            launch.site.is_some() && launch.origin.as_ref().is_none_or(|own| own == origin)
        })
    }

    /// Answers a course that asks for its authorization token. `origin` is the
    /// one that the browser gives for the course.
    pub fn fetch(&self, key: &str, method: &str, origin: Option<&str>) -> Response {
        let response = self.lock().fetch(key, method, origin);
        self.notify();
        response
    }

    /// Answers a request to the record store.
    pub fn handle(&self, request: Request) -> Response {
        let response = self.lock().handle(request);
        self.notify();
        response
    }
}

impl State {
    fn course(&self) -> Option<&Course> {
        Some(&self.selection.as_ref()?.course)
    }

    fn kind(&self) -> Kind {
        self.course().map_or(Kind::Cmi5, |course| course.kind)
    }

    fn activity(&self, launch: &Launch) -> Option<&Activity> {
        self.course()?.activities.get(launch.activity)
    }

    /// The activity's ID at run time. In cmi5 the LMS makes one, which must
    /// differ from the publisher's.
    fn activity_id(&self, activity: usize) -> String {
        match self.course() {
            Some(course) if course.kind == Kind::Xapi => course.activities[activity].id.clone(),
            _ => format!("{HOME}activity/{}", activity + 1),
        }
    }

    /// Path of the server's addresses for the course in a launch.
    fn path_for(&self, launch: &Launch) -> String {
        let token = match launch.site {
            Some(_) => &self.outside_token,
            None => &self.token,
        };
        format!("/{token}/")
    }

    fn base_url(&self, at: usize) -> String {
        let launch = &self.launches[at];
        let origin = match launch.site {
            Some(_) => &self.outside_origin,
            None => &self.origin,
        };
        format!("{origin}{}", self.path_for(launch))
    }

    /// Path to the record store for the latest launch, the only one that can
    /// still use it.
    fn endpoint_path(&self) -> String {
        let launch = self.launches.last();
        launch.map_or_else(String::new, |launch| self.path_for(launch) + "xapi/")
    }

    fn actor(&self) -> Value {
        json!({
            "objectType": "Agent",
            "name": self.settings.student_name,
            "account": { "homePage": HOME, "name": self.settings.student_id },
        })
    }

    // Launching

    fn begin(&mut self) -> Option<LaunchInfo> {
        let selection = self.selection.as_mut()?;
        let new_registration = std::mem::take(&mut selection.new_registration);
        let index = selection.activity;
        let course = Arc::clone(&selection.course);
        let activity = course.activities.get(index)?;

        // The launch was refused earlier if this fails.
        let site = outside::site_of(&activity.launch).ok()?;

        let is_used = self
            .registrations
            .last()
            .is_some_and(|registration| registration.progress.iter().any(|item| item.launched));
        let number = self.launches.len() + 1;
        let is_new = self.registrations.is_empty() || (new_registration && is_used);
        if is_new {
            self.registrations.push(Registration {
                id: uuid(),
                progress: vec![Progress::default(); course.activities.len()],
                satisfied_blocks: BTreeSet::new(),
                satisfied: false,
            });
        }
        let registration = self.registrations.len() - 1;
        let progress = &mut self.registrations[registration].progress[index];
        let resuming = std::mem::replace(&mut progress.launched, true);

        let launch = Launch {
            number,
            activity: index,
            registration,
            session_id: uuid(),
            // "track:" and a secret, as Basic credentials have a name and a password.
            token: BASE64_STANDARD.encode(format!("track:{}", uuid())),
            fetch_key: uuid(),
            fetched: false,
            session: SessionState::default(),
            statements: 0,
            started: now_millis(),
            last_statement: None,
            last_heard: Instant::now(),
            heard: false,
            closing: false,
            closed: false,
            killed: false,
            site: site
                .as_ref()
                .map(|site| site.origin().ascii_serialization()),
            origin: None,
        };
        self.launches.push(launch);
        let at = number - 1;
        self.push(
            at,
            Record::Launched {
                time: now(),
                entry: if resuming { "resume" } else { "ab-initio" }.into(),
            },
        );

        let page = match &site {
            Some(address) => address.to_string(),
            None => format!("{}course/{}", self.base_url(at), activity.launch),
        };
        if course.kind == Kind::Cmi5 {
            if is_new {
                // Activities that ask nothing of the learner are satisfied from
                // the start, outside of any launch session.
                self.record_satisfied(at, &uuid());
            }
            self.write_launch_data(at, activity);
            self.record_launched(at, activity, &page);
        }
        Some(LaunchInfo {
            launch: number,
            title: activity.title.clone(),
            course_url: self.launch_url(at, &page),
            own_window: activity.own_window,
            outside: site.is_some(),
        })
    }

    fn launch_url(&self, at: usize, page: &str) -> String {
        let launch = &self.launches[at];
        let base = self.base_url(at);
        let endpoint = format!("{base}xapi/");
        let actor = self.actor().to_string();
        let registration = self.registrations[launch.registration].id.clone();
        let id = self.activity_id(launch.activity);
        let (secret, id_name) = match self.kind() {
            Kind::Cmi5 => {
                let address = format!("{base}activity/fetch/{}", launch.fetch_key);
                (("fetch", address), "activityId")
            }
            Kind::Xapi => (("auth", format!("Basic {}", launch.token)), "activity_id"),
        };
        let parameters: Vec<String> = [
            ("endpoint", endpoint),
            secret,
            ("actor", actor),
            ("registration", registration),
            (id_name, id),
        ]
        .into_iter()
        .map(|(name, value)| format!("{name}={}", encode(&value)))
        .collect();

        let (address, fragment) = match page.split_once('#') {
            Some((address, fragment)) => (address, format!("#{fragment}")),
            None => (page, String::new()),
        };
        let joiner = match address.split_once('?') {
            None => "?",
            Some((_, query)) if query.is_empty() || query.ends_with('&') => "",
            Some(_) => "&",
        };
        format!("{address}{joiner}{}{fragment}", parameters.join("&"))
    }

    fn launch_mode(&self) -> &'static str {
        match self.settings.lesson_mode {
            LessonMode::Browse => "Browse",
            LessonMode::Normal => "Normal",
            LessonMode::Review => "Review",
        }
    }

    /// What cmi5's own statements about this launch have in their context.
    fn context(&self, at: usize, session_id: &str, publisher_id: &str) -> Value {
        let registration = &self.registrations[self.launches[at].registration].id;
        json!({
            "registration": registration,
            "contextActivities": {
                "category": [{ "id": cmi5::CATEGORY }],
                "grouping": [{ "objectType": "Activity", "id": publisher_id }],
            },
            "extensions": { cmi5::SESSION_ID: session_id },
        })
    }

    /// Saves the documents that cmi5 has an LMS write before a launch.
    fn write_launch_data(&mut self, at: usize, activity: &Activity) {
        let mut template = self.context(at, &self.launches[at].session_id, &activity.id);
        // Not every statement is one of cmi5's own, so the course adds this.
        if let Some(lists) = template["contextActivities"].as_object_mut() {
            lists.remove("category");
        }
        let mut data = json!({
            "contextTemplate": template,
            "launchMode": self.launch_mode(),
            "moveOn": activity.move_on.name(),
            "returnURL": format!("{}activity/closed", self.base_url(at)),
        });
        if let Some(score) = activity.mastery_score {
            data["masteryScore"] = json!(score);
        }
        if let Some(parameters) = &activity.launch_parameters {
            data["launchParameters"] = json!(parameters);
        }
        if let Some(key) = &activity.entitlement_key {
            data["entitlementKey"] = json!({ "courseStructure": key });
        }
        let owner = self.state_owner(at);
        self.store.save(&owner, LAUNCH_DATA, json_document(&data));

        let learner = Owner {
            shelf: Shelf::AgentProfile,
            activity: None,
            agent: agent_key(&self.actor()),
            registration: None,
        };
        if self.store.document(&learner, PREFERENCES).is_none() {
            let preferences = json!({ "languagePreference": "en-US", "audioPreference": "on" });
            self.store
                .save(&learner, PREFERENCES, json_document(&preferences));
        }
    }

    fn state_owner(&self, at: usize) -> Owner {
        let launch = &self.launches[at];
        Owner {
            shelf: Shelf::State,
            activity: Some(self.activity_id(launch.activity)),
            agent: agent_key(&self.actor()),
            registration: Some(self.registrations[launch.registration].id.clone()),
        }
    }

    // Statements that the LMS writes

    fn record(&mut self, at: usize, verb: &str, object: Value, result: Value, context: Value) {
        let name = verb.rsplit('/').next().unwrap_or(verb);
        let mut statement = json!({
            "id": uuid(),
            "actor": self.actor(),
            "verb": { "id": verb, "display": { "en": name } },
            "object": object,
            "context": context,
            "timestamp": now(),
        });
        if !result.is_null() {
            statement["result"] = result;
        }
        self.stamp(&mut statement);
        self.store.add(
            self.launches[at].number,
            Source::Track,
            true,
            Vec::new(),
            statement,
        );
    }

    fn record_launched(&mut self, at: usize, activity: &Activity, page: &str) {
        let session_id = self.launches[at].session_id.clone();
        let mut context = self.context(at, &session_id, &activity.id);
        let extension =
            |name: &str| format!("https://w3id.org/xapi/cmi5/context/extensions/{name}");
        let extensions = &mut context["extensions"];
        extensions[extension("launchmode")] = json!(self.launch_mode());
        extensions[extension("launchurl")] = json!(page);
        extensions[extension("moveon")] = json!(activity.move_on.name());
        if let Some(score) = activity.mastery_score {
            extensions[cmi5::MASTERY_SCORE] = json!(score);
        }
        if let Some(parameters) = &activity.launch_parameters {
            extensions[extension("launchparameters")] = json!(parameters);
        }
        let object = self.activity_object(at);
        let verb = "http://adlnet.gov/expapi/verbs/launched";
        self.record(at, verb, object, Value::Null, context);
    }

    fn activity_object(&self, at: usize) -> Value {
        let launch = &self.launches[at];
        let title = self
            .activity(launch)
            .map_or("", |activity| activity.title.as_str());
        json!({
            "objectType": "Activity",
            "id": self.activity_id(launch.activity),
            "definition": { "name": { "und": title } },
        })
    }

    /// Records the blocks, and then the course, that have become satisfied.
    /// Returns a note about each.
    fn record_satisfied(&mut self, at: usize, session_id: &str) -> Vec<String> {
        let Some(course) = self
            .selection
            .as_ref()
            .map(|selection| Arc::clone(&selection.course))
        else {
            return Vec::new();
        };
        let index = self.launches[at].registration;
        let registration = &self.registrations[index];
        let is_done = |(activity, progress): (&Activity, &Progress)| {
            activity.move_on.is_met(progress.completed, progress.passed)
        };
        let activities = || course.activities.iter().zip(&registration.progress);
        let blocks: Vec<usize> = (0..course.blocks.len())
            .filter(|block| !registration.satisfied_blocks.contains(block))
            .filter(|block| {
                let mut inside = activities()
                    .filter(|(activity, _)| activity.blocks.contains(block))
                    .peekable();
                inside.peek().is_some() && inside.all(is_done)
            })
            .collect();
        let whole = !registration.satisfied && activities().all(is_done);

        let mut done = Vec::new();
        // Inner blocks come after the ones around them, so go backwards.
        for block in blocks.into_iter().rev() {
            self.registrations[index].satisfied_blocks.insert(block);
            let details = &course.blocks[block];
            let id = format!("{HOME}block/{}", block + 1);
            done.push(("block", id, details.id.as_str(), details.title.as_str()));
        }
        if whole {
            self.registrations[index].satisfied = true;
            let id = format!("{HOME}course");
            done.push(("course", id, course.id.as_str(), course.title.as_str()));
        }
        let mut notes = Vec::new();
        for (kind, id, publisher_id, title) in done {
            let object = json!({
                "objectType": "Activity",
                "id": id,
                "definition": {
                    "name": { "und": title },
                    "type": format!("https://w3id.org/xapi/cmi5/activitytype/{kind}"),
                },
            });
            let context = self.context(at, session_id, publisher_id);
            let verb = "https://w3id.org/xapi/adl/verbs/satisfied";
            self.record(at, verb, object, Value::Null, context);
            notes.push(format!("The {kind} \"{title}\" is satisfied."));
        }
        notes
    }

    fn record_abandoned(&mut self, at: usize) {
        let launch = &self.launches[at];
        let publisher_id = self
            .activity(launch)
            .map(|activity| activity.id.clone())
            .unwrap_or_default();
        let end = launch.last_statement.unwrap_or(launch.started);
        let result = json!({ "duration": time::duration(end - launch.started) });
        let context = self.context(at, &launch.session_id, &publisher_id);
        let object = self.activity_object(at);
        let verb = "https://w3id.org/xapi/adl/verbs/abandoned";
        self.record(at, verb, object, result, context);
    }

    /// Adds what a store must add to every statement.
    fn stamp(&self, statement: &mut Value) {
        let now = now();
        if statement["timestamp"].is_null() {
            statement["timestamp"] = json!(now);
        }
        if statement["version"].is_null() {
            statement["version"] = json!("1.0.0");
        }
        statement["stored"] = json!(now);
        statement["authority"] = json!({
            "objectType": "Agent",
            "name": "OpenStage Track",
            "account": { "homePage": HOME, "name": "openstage-track" },
        });
    }

    /// Stores a statement from the course that has passed every check.
    fn keep(
        &mut self,
        at: usize,
        mut statement: Value,
        advice: Vec<Warning>,
        remarks: &mut Remarks,
    ) {
        store::tidy(&mut statement);
        self.stamp(&mut statement);
        let kind = self.kind();
        let activity_id = self.activity_id(self.launches[at].activity);
        let launch = &mut self.launches[at];
        launch.statements += 1;
        launch.last_statement = Some(now_millis());
        if kind == Kind::Cmi5 {
            launch.session.note(&statement);
        }
        let is_about_launched = statement["object"]["id"] == activity_id.as_str();
        let defined = cmi5::is_defined(&statement);
        let progress = &mut self.registrations[launch.registration].progress[launch.activity];
        if is_about_launched && (kind == Kind::Xapi || defined) {
            note_results(&mut progress.results, &statement["result"], kind);
        }
        if kind == Kind::Cmi5 && defined {
            match Verb::of(&statement) {
                Some(Verb::Completed) => progress.completed = true,
                Some(Verb::Passed) => progress.passed = true,
                Some(Verb::Failed) => progress.failed = true,
                _ => {}
            }
        }
        let session_id = launch.session_id.clone();
        self.store.add(
            self.launches[at].number,
            Source::Course,
            true,
            advice,
            statement,
        );
        if kind == Kind::Cmi5 {
            remarks.notes.extend(self.record_satisfied(at, &session_id));
        }
    }

    /// Checks a statement against cmi5's rules at this point in the session.
    fn check_cmi5_rules(
        &self,
        at: usize,
        session: &SessionState,
        statement: &Value,
    ) -> cmi5::Verdict {
        let launch = &self.launches[at];
        let registration = &self.registrations[launch.registration];
        let progress = &registration.progress[launch.activity];
        let activity = self.activity(launch);
        let situation = cmi5::Situation {
            actor: &self.actor(),
            activity: &self.activity_id(launch.activity),
            publisher_id: activity.map_or("", |activity| &activity.id),
            registration: &registration.id,
            session: &launch.session_id,
            mastery_score: activity.and_then(|activity| activity.mastery_score),
            is_normal: self.settings.lesson_mode == LessonMode::Normal,
            used: &session.used,
            tried_to_initialize: session.tried_to_initialize,
            was_passed: progress.passed,
            was_completed: progress.completed,
            initialized_at: session.initialized_at,
            terminated_at: session.terminated_at,
            latest: session.latest,
        };
        cmi5::check(statement, &situation)
    }

    // Requests

    fn fetch(&mut self, key: &str, method: &str, origin: Option<&str>) -> Response {
        let found = self
            .launches
            .iter()
            .position(|launch| launch.fetch_key == key);
        let error = |code: &str, text: &str| {
            Response::json(&json!({ "error-code": code, "error-text": text }))
        };
        let Some(at) = found.filter(|_| self.kind() == Kind::Cmi5) else {
            return error("2", "This is not a fetch address from Track.");
        };
        let launch = &mut self.launches[at];
        if launch.killed {
            return error("1", "The session of this token has ended.");
        }
        launch.last_heard = Instant::now();
        launch.heard = true;
        let mut warnings = Vec::new();
        let response = if method != "POST" {
            let message = "The fetch address must be called with POST.";
            warnings.push(Warning::new("fetch-not-post", message));
            Response {
                status: 405,
                headers: vec![("allow", "POST".into())],
                ..Response::default()
            }
        } else if launch.closed {
            let message = "The session of this token has ended.";
            warnings.push(Warning::new("request-after-close", message));
            error("1", message)
        } else if launch.fetched {
            let message = "The authorization token can be fetched only once.";
            warnings.push(Warning::new("token-fetched-twice", message));
            error("1", message)
        } else {
            launch.fetched = true;
            launch.know(origin);
            Response::json(&json!({ "auth-token": launch.token }))
        };
        let failure = warnings.first().map(|warning| warning.message.clone());
        self.push(
            at,
            Record::Call(CallRecord {
                time: now(),
                function: format!("{method} fetch"),
                arguments: Vec::new(),
                returned: response.status.to_string(),
                error_code: match (&failure, response.status) {
                    (None, _) => "0".into(),
                    // The error is in the body, as cmi5 wants it.
                    (Some(_), 200) => "1".into(),
                    (Some(_), status) => status.to_string(),
                },
                diagnostic: failure.unwrap_or_default(),
                warnings,
                notes: Vec::new(),
                changes: BTreeMap::new(),
            }),
        );
        response
    }

    fn handle(&mut self, request: Request) -> Response {
        let time = now();
        let sent = format!("{} {}", request.method, request.resource);
        let plain = request.plain();
        let function = match &plain {
            Ok(request) => format!("{} {}", request.method, request.resource),
            Err(_) => sent,
        };

        let token = plain.as_ref().ok().and_then(|request| {
            let (scheme, token) = request.header("authorization").split_once(' ')?;
            let is_basic = scheme.eq_ignore_ascii_case("basic");
            is_basic.then(|| token.trim().to_string())
        });
        let own = self
            .launches
            .iter()
            .position(|launch| Some(&launch.token) == token.as_ref() && self.has_token(launch));
        // A request without the right token still goes in the log, under the
        // launch that most likely sent it.
        let at = own.or_else(|| self.launches.len().checked_sub(1));
        // After a crash, nothing that the course sends would arrive.
        if at.is_some_and(|at| self.launches[at].killed) {
            let refusal = Refusal::new(403, "request-after-close", "The session has ended.");
            return finish(refused(&refusal));
        }
        if let Some(at) = own {
            let origin = plain.as_ref().ok().map(|request| request.header("origin"));
            self.launches[at].know(origin.filter(|origin| !origin.is_empty()));
        }
        let before = self.values(at);
        let mut remarks = Remarks::default();
        let answer = plain.and_then(|request| self.admit(own, &request, &mut remarks));

        let Some(at) = at else {
            return finish(answer.unwrap_or_else(|refusal| refused(&refusal)));
        };
        self.launches[at].last_heard = Instant::now();
        self.launches[at].heard = true;
        let changes = self
            .values(Some(at))
            .into_iter()
            .filter(|(name, value)| before.get(name) != Some(value))
            .collect();
        let (response, error_code, diagnostic) = match answer {
            Ok(response) => (response, "0".to_string(), String::new()),
            Err(refusal) => {
                let response = refused(&refusal);
                let status = refusal.status.to_string();
                remarks.warnings.extend(refusal.warnings);
                (response, status, refusal.message)
            }
        };
        self.push(
            at,
            Record::Call(CallRecord {
                time,
                function,
                arguments: remarks.arguments,
                returned: response.status.to_string(),
                error_code,
                diagnostic,
                warnings: remarks.warnings,
                notes: remarks.notes,
                changes,
            }),
        );
        finish(response)
    }

    /// Whether the course can know the token of this launch already.
    fn has_token(&self, launch: &Launch) -> bool {
        launch.fetched || self.kind() == Kind::Xapi
    }

    /// Checks who sent a request and in which version, then answers it.
    fn admit(
        &mut self,
        own: Option<usize>,
        request: &Request,
        remarks: &mut Remarks,
    ) -> Result<Response, Refusal> {
        if request.resource == "about" && matches!(request.method.as_str(), "GET" | "HEAD") {
            return Ok(Response::json(
                &json!({ "version": [XAPI_VERSION, "1.0.0"] }),
            ));
        }
        let Some(at) = own else {
            let message = match request.header("authorization") {
                "" => "The request has no Authorization header.",
                header if !header.to_ascii_lowercase().starts_with("basic ") => {
                    "The Authorization header must be \"Basic\", a space, and the token."
                }
                _ => "The token in the Authorization header is not the one for this launch.",
            };
            return Err(Refusal::new(401, "authorization-wrong", message));
        };
        let version = request.header("x-experience-api-version");
        if version.is_empty() {
            return Err(Refusal::new(
                400,
                "version-header-missing",
                "Every xAPI request needs the header X-Experience-API-Version.",
            ));
        }
        if version != "1.0" && !version.starts_with("1.0.") {
            return Err(Refusal::new(
                400,
                "version-unsupported",
                format!("The request is for xAPI version {version}. Track answers version 1.0."),
            ));
        }
        if self.launches[at].closed {
            return Err(Refusal::new(
                403,
                "request-after-close",
                "This request arrived after its session had ended.",
            ));
        }
        self.answer(at, request, remarks)
    }

    // Ending

    fn end(&mut self, at: usize) {
        let mut warnings = Vec::new();
        let mut warn = |code: &str, message: &str| warnings.push(Warning::new(code, message));
        let launch = &self.launches[at];
        let session = &launch.session;
        let mut finished = true;
        match self.kind() {
            Kind::Xapi => {
                if launch.statements == 0 {
                    warn(
                        "statements-missing",
                        &format!(
                            "The course closed without sending a statement that could be stored.{}",
                            launch.unheard()
                        ),
                    );
                }
            }
            Kind::Cmi5 => {
                finished = session.used.contains(&Verb::Terminated);
                if !launch.fetched {
                    warn(
                        "token-not-fetched",
                        &format!(
                            "The course never fetched its authorization token.{}",
                            launch.unheard()
                        ),
                    );
                } else if !session.tried_to_initialize {
                    warn(
                        "initialized-missing",
                        "The course never sent an \"initialized\" statement.",
                    );
                } else {
                    if !session.read_launch_data {
                        warn(
                            "launch-data-not-read",
                            "The course never read LMS.LaunchData, which cmi5 requires.",
                        );
                    }
                    if !session.read_preferences {
                        warn(
                            "preferences-not-read",
                            "The course never read cmi5LearnerPreferences, which cmi5 requires.",
                        );
                    }
                    if !session.tried_to_terminate {
                        warn(
                            "terminated-missing",
                            "The course closed without a \"terminated\" statement. If it has an Exit \
                             button, leave with it and check again. If it has none, add one.",
                        );
                    }
                }
            }
        }
        if !finished {
            self.record_abandoned(at);
        }
        self.launches[at].closed = true;
        self.push(
            at,
            Record::Closed {
                time: now(),
                finished,
                warnings,
            },
        );
    }

    fn push(&mut self, at: usize, record: Record) {
        let launch = &self.launches[at];
        let entry = LogEntry {
            index: self.log.len(),
            launch: launch.number,
            sco: self
                .activity(launch)
                .map(|activity| activity.id.clone())
                .unwrap_or_default(),
            attempt: u32::try_from(launch.registration + 1).unwrap_or(u32::MAX),
            record,
        };
        self.log.push(entry);
    }

    /// What the learner data pane shows for a launch.
    /// Whether the lesson has been silent in the latest launch, but not in an
    /// earlier one that belongs to the same attempt.
    fn is_from_earlier_visit(&self) -> bool {
        let Some((latest, earlier)) = self.launches.split_last() else {
            return false;
        };
        let place = |launch: &Launch| (launch.registration, launch.activity);
        !latest.heard
            && (earlier.iter()).any(|launch| launch.heard && place(launch) == place(latest))
    }

    fn values(&self, at: Option<usize>) -> BTreeMap<String, String> {
        let mut values = BTreeMap::new();
        let Some(launch) = at.and_then(|at| self.launches.get(at)) else {
            return values;
        };
        let registration = &self.registrations[launch.registration];
        let progress = &registration.progress[launch.activity];
        let prefix = match self.kind() {
            Kind::Cmi5 => "cmi5",
            Kind::Xapi => "xapi",
        };
        let mut set = |name: &str, value: String| {
            values.insert(format!("{prefix}.{name}"), value);
        };
        set("registration", registration.id.clone());
        for (name, value) in &progress.results {
            set(name, value.clone());
        }
        if let Some(activity) = self.activity(launch).filter(|_| self.kind() == Kind::Cmi5) {
            let session = &launch.session;
            let is_met = activity.move_on.is_met(progress.completed, progress.passed);
            for (name, value) in [
                ("initialized", session.used.contains(&Verb::Initialized)),
                ("completed", progress.completed),
                ("passed", progress.passed),
                ("failed", progress.failed),
                ("terminated", session.used.contains(&Verb::Terminated)),
                ("satisfied", is_met),
                ("course.satisfied", registration.satisfied),
            ] {
                set(name, value.to_string());
            }
            set("launchMode", self.launch_mode().into());
            set("moveOn", activity.move_on.name().into());
            if let Some(score) = activity.mastery_score {
                set("masteryScore", score.to_string());
            }
            if let Some(parameters) = &activity.launch_parameters {
                set("launchParameters", parameters.clone());
            }
        }
        let owner = self.state_owner(launch.number - 1);
        for (name, document) in self.store.documents(&owner) {
            if name != LAUNCH_DATA {
                let text = String::from_utf8_lossy(&document.body).into_owned();
                values.insert(format!("state.{name}"), text);
            }
        }
        values
    }
}

fn note_results(results: &mut BTreeMap<String, String>, result: &Value, kind: Kind) {
    let mut set = |name: String, value: &Value| {
        let text = match value {
            Value::Null => return,
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        results.insert(name, text);
    };
    for name in ["scaled", "raw", "min", "max"] {
        set(format!("score.{name}"), &result["score"][name]);
    }
    if kind == Kind::Xapi {
        set("completion".into(), &result["completion"]);
        set("success".into(), &result["success"]);
    }
    set("progress".into(), &result["extensions"][cmi5::PROGRESS]);
}

fn refused(refusal: &Refusal) -> Response {
    let mut response = Response::with_body(
        "text/plain; charset=utf-8",
        refusal.message.clone().into_bytes(),
    );
    response.status = refusal.status;
    if refusal.status == 401 {
        response
            .headers
            .push(("www-authenticate", "Basic realm=\"OpenStage Track\"".into()));
    }
    response
}

fn finish(mut response: Response) -> Response {
    response
        .headers
        .push(("x-experience-api-version", XAPI_VERSION.into()));
    response
}

fn json_document(value: &Value) -> Document {
    Document {
        content_type: "application/json".into(),
        body: value.to_string().into_bytes(),
        updated: now_millis(),
    }
}

fn encode(text: &str) -> String {
    utf8_percent_encode(text, NON_ALPHANUMERIC).to_string()
}

fn now() -> String {
    humantime::format_rfc3339_millis(SystemTime::now()).to_string()
}

fn now_millis() -> i64 {
    let since = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// A random UUID, version 4.
fn uuid() -> String {
    let mut bytes = [0u8; 16];
    // The system's random numbers can fail only on systems too broken to run
    // the window. An identifier that repeats would hide itself in the results.
    getrandom::fill(&mut bytes).expect("the system gives random numbers");
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}
