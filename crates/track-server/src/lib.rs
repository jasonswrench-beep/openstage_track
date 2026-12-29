//! Plays an unpacked SCORM, cmi5 or xAPI package from a server that only this computer
//! can reach, and records every call the course makes.
//!
//! ```no_run
//! use track_server::{Sco, Settings, TrackServer};
//!
//! let server = TrackServer::start("path/to/unpacked/package", Settings::default())?;
//! let url = server.launch(Sco::new("item_1", "index.html"))?;
//! // Load `url` in the course view, then read what the course did:
//! for entry in server.log() {
//!     println!("{entry:?}");
//! }
//! # Ok::<(), std::io::Error>(())
//! ```

mod http;
#[cfg(feature = "https")]
mod https;
mod log;
mod lrs;
mod outside;
mod profile;
mod scorm2004;
mod session;
mod stage;
mod timespan;

use std::collections::BTreeMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::runtime::Runtime;

#[cfg(feature = "https")]
pub use https::own_certificate;
pub use log::{CallRecord, LogEntry, Record, Warning};
use lrs::Lrs;
pub use lrs::{Activity, Block, Course, Kind, MoveOn, Source, StatementEntry};
pub use profile::{Behavior, CallOrder, IgnoredChange, LengthIn, OverLimit, Profile, Save};
pub use scorm2004::Scorm2004;
pub use session::DataSnapshot;
use session::Session;
use stage::Stage;
pub use stage::{Action, StageCommand, StageReply};

/// One launchable item, with values exactly as the manifest gives them.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sco {
    pub id: String,
    pub title: String,
    /// Relative to the package root, with any `parameters` already added.
    pub launch: String,
    pub mastery_score: Option<String>,
    pub max_time_allowed: Option<String>,
    pub time_limit_action: Option<String>,
    pub data_from_lms: Option<String>,
    /// The manifest calls it an asset: a plain file that makes no API calls.
    pub asset: bool,
    /// The course that the lesson is part of, if this is SCORM 2004. The lesson's
    /// `id` is then an activity in it, and the values above replace the course's.
    pub scorm2004: Option<Scorm2004>,
}

impl Sco {
    pub fn new(id: impl Into<String>, launch: impl Into<String>) -> Self {
        let id = id.into();
        Self {
            title: id.clone(),
            id,
            launch: launch.into(),
            ..Self::default()
        }
    }
}

/// How the emulated LMS presents itself to the course.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub student_id: String,
    pub student_name: String,
    pub credit: bool,
    pub lesson_mode: LessonMode,
    pub profile: Profile,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            student_id: "test-learner".into(),
            student_name: "Learner, Test".into(),
            credit: true,
            lesson_mode: LessonMode::Normal,
            profile: Profile::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LessonMode {
    Browse,
    Normal,
    Review,
}

/// A running server for one package. Dropping it stops the server.
pub struct TrackServer {
    address: SocketAddr,
    base_url: String,
    session: Arc<Session>,
    stage: Arc<Stage>,
    lrs: Arc<Lrs>,
    /// `None` only while dropping.
    runtime: Option<Runtime>,
}

impl TrackServer {
    /// Serves `package_root` on 127.0.0.1, on a free port the system picks.
    pub fn start(package_root: impl AsRef<Path>, settings: Settings) -> io::Result<Self> {
        let root = package_root.as_ref().canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "the package root must be an unpacked folder",
            ));
        }

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let token = random_token()?;
        let outside_token = random_token()?;
        #[cfg(feature = "https")]
        let (secure, outside_address, outside_origin) = {
            let secure = https::Door::open()?;
            let address = secure.address()?;
            (secure, address, format!("https://{address}"))
        };
        #[cfg(not(feature = "https"))]
        let (outside_address, outside_origin) = (address, format!("http://{address}"));
        let lrs = Arc::new(Lrs::new(
            settings.clone(),
            (&format!("http://{address}"), &token),
            (&outside_origin, &outside_token),
        ));
        let session = Arc::new(Session::new(settings));
        let stage = Arc::new(Stage::default());
        let (app, for_outside) = http::routers(
            root,
            (address, &token),
            (outside_address, &outside_token),
            Arc::clone(&session),
            Arc::clone(&stage),
            Arc::clone(&lrs),
        );

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("track-server")
            .enable_all()
            .build()?;
        let listener = {
            let _guard = runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        #[cfg(feature = "https")]
        runtime.spawn(secure.serve(for_outside));
        #[cfg(not(feature = "https"))]
        let app = app.merge(for_outside);
        runtime.spawn(async move { axum::serve(listener, app).await });

        Ok(Self {
            address,
            base_url: format!("http://{address}/{token}/"),
            session,
            stage,
            lrs,
            runtime: Some(runtime),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Selects a SCO and returns the address to load in the course view.
    ///
    /// The launch begins when the page loads. It continues the SCO's current
    /// attempt, so reloading the page is a relaunch.
    pub fn launch(&self, sco: Sco) -> io::Result<String> {
        self.select(sco, false)
    }

    /// Like [`launch`](Self::launch), but starts over with no saved data.
    pub fn launch_new_attempt(&self, sco: Sco) -> io::Result<String> {
        self.select(sco, true)
    }

    fn select(&self, sco: Sco, new_attempt: bool) -> io::Result<String> {
        http::check_launch_path(&sco.launch)
            .map_err(|problem| io::Error::new(io::ErrorKind::InvalidInput, problem))?;
        self.session.select(sco, new_attempt);
        Ok(format!("{}player", self.base_url))
    }

    /// Chooses an activity of a cmi5 or xAPI course and returns the address to
    /// load in the course view. `activity` is its place in the course.
    ///
    /// The launch begins when the page loads. It belongs to the learner's
    /// current registration, which covers the whole course, unless
    /// `new_registration` asks to start the course over. A server plays one
    /// course, so pass the same one every time.
    pub fn launch_activity(
        &self,
        course: &Arc<Course>,
        activity: usize,
        new_registration: bool,
    ) -> io::Result<String> {
        let problem = match course.activities.get(activity) {
            None => Err("the course has no such activity".into()),
            Some(activity) => outside::site_of(&activity.launch).map(drop),
        };
        problem.map_err(|problem| io::Error::new(io::ErrorKind::InvalidInput, problem))?;
        self.lrs
            .select(Arc::clone(course), activity, new_registration);
        Ok(format!("{}activity", self.base_url))
    }

    /// Call after closing the course view. A page that closes normally reports
    /// it by itself, so this matters only when the view was killed.
    pub fn end_launch(&self) {
        if let Some(runtime) = &self.runtime {
            if let Some(launch) = self.lrs.close_current() {
                let lrs = Arc::clone(&self.lrs);
                runtime.spawn(async move { lrs.settle(launch).await });
            }
            if let Some(launch) = self.session.close_current() {
                let session = Arc::clone(&self.session);
                runtime.spawn(async move { session.settle(launch).await });
            }
        }
    }

    /// Ends the latest launch as a crash would: calls the course makes from now
    /// on are lost. Waits a moment for those that are already on their way.
    pub fn kill_launch(&self) {
        if self.lrs.is_in_use() {
            self.lrs.kill();
        } else {
            self.session.kill();
        }
    }

    /// Whether the latest launch has not ended yet.
    pub fn launch_is_open(&self) -> bool {
        if self.lrs.is_in_use() {
            self.lrs.is_open()
        } else {
            self.session.is_open()
        }
    }

    /// Address of the stage: a page that holds the player and does what
    /// [`ask_stage`](Self::ask_stage) says, so that a scenario can open the
    /// course, act in it and close it.
    pub fn stage_url(&self) -> String {
        format!("{}stage", self.base_url)
    }

    /// Has the stage do something. Blocks until it is done. Returns `None` if
    /// the stage doesn't answer in time or `stop` turns true.
    pub fn ask_stage(
        &self,
        command: StageCommand,
        patience: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Option<StageReply> {
        self.stage.ask(command, patience, stop)
    }

    /// Everything logged so far, across all launches.
    pub fn log(&self) -> Vec<LogEntry> {
        self.log_from(0)
    }

    /// Entries whose `index` is `first` or later.
    pub fn log_from(&self, first: usize) -> Vec<LogEntry> {
        if self.lrs.is_in_use() {
            self.lrs.log_from(first)
        } else {
            self.session.log_from(first)
        }
    }

    /// Current data-model values of the latest launch.
    pub fn data(&self) -> DataSnapshot {
        if self.lrs.is_in_use() {
            self.lrs.data()
        } else {
            self.session.data()
        }
    }

    /// Statements that reached the record store, accepted or refused, from the
    /// one whose `index` is `first` on.
    pub fn statements_from(&self, first: usize) -> Vec<StatementEntry> {
        self.lrs.statements_from(first)
    }

    /// Values of the latest launch that the LMS has saved. The course may have set
    /// others that it never committed. A record store saves everything at once.
    pub fn saved(&self) -> BTreeMap<String, String> {
        if self.lrs.is_in_use() {
            self.lrs.data().values
        } else {
            self.session.saved()
        }
    }

    /// Runs `listener` after the log or the data changes. It is called from a
    /// server thread, so it should return quickly. Replaces any earlier one.
    pub fn on_update(&self, listener: impl Fn() + Send + Sync + 'static) {
        let listener = Arc::new(listener);
        self.lrs.set_listener(listener.clone());
        self.session.set_listener(listener);
    }
}

impl Drop for TrackServer {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            // Does not block, so a server may be dropped from async code.
            runtime.shutdown_background();
        }
    }
}

/// Keeps other programs and web pages on this computer from guessing the address.
fn random_token() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
