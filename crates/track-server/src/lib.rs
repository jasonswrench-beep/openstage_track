//! Plays an unpacked SCORM 1.2 package from a server that only this computer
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
mod log;
mod session;
mod timespan;

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::runtime::Runtime;

pub use log::{CallRecord, LogEntry, Record, Warning};
pub use session::DataSnapshot;
use session::Session;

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
    pub over_limit: OverLimit,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            student_id: "test-learner".into(),
            student_name: "Learner, Test".into(),
            credit: true,
            lesson_mode: LessonMode::Normal,
            over_limit: OverLimit::Warn,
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

/// What happens to text longer than SCORM 1.2 allows, such as suspend data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverLimit {
    /// Keep the text and add a warning to the log.
    Warn,
    /// Refuse the call with error 405, as a strict LMS does.
    Reject,
}

/// A running server for one package. Dropping it stops the server.
pub struct TrackServer {
    address: SocketAddr,
    base_url: String,
    session: Arc<Session>,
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
        let session = Arc::new(Session::new(settings));
        let app = http::router(root, address, &token, Arc::clone(&session));

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("track-server")
            .enable_all()
            .build()?;
        let listener = {
            let _guard = runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        runtime.spawn(async move { axum::serve(listener, app).await });

        Ok(Self {
            address,
            base_url: format!("http://{address}/{token}/"),
            session,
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

    /// Call after closing the course view. A page that closes normally reports
    /// it by itself, so this matters only when the view was killed.
    pub fn end_launch(&self) {
        if let Some(runtime) = &self.runtime {
            if let Some(launch) = self.session.close_current() {
                let session = Arc::clone(&self.session);
                runtime.spawn(async move { session.settle(launch).await });
            }
        }
    }

    /// Everything logged so far, across all launches.
    pub fn log(&self) -> Vec<LogEntry> {
        self.log_from(0)
    }

    /// Entries whose `index` is `first` or later.
    pub fn log_from(&self, first: usize) -> Vec<LogEntry> {
        self.session.log_from(first)
    }

    /// Current data-model values of the latest launch.
    pub fn data(&self) -> DataSnapshot {
        self.session.data()
    }

    /// Runs `listener` after the log or the data changes. It is called from a
    /// server thread, so it should return quickly. Replaces any earlier one.
    pub fn on_update(&self, listener: impl Fn() + Send + Sync + 'static) {
        self.session.set_listener(Arc::new(listener));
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
