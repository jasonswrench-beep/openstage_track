//! Opens a course package the way the Track window needs it: checks it, unpacks
//! it to a temporary folder, and plays its items from a local server.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use openstage_inspect::{Limits, Report, Standard};
use serde::Serialize;
use tempfile::TempDir;
pub use track_server::StatementEntry;
use track_server::{
    Activity, Block, Course, DataSnapshot, Kind, LogEntry, MoveOn, Sco, Settings, TrackServer,
};

/// What the window shows after opening a package. All text comes from the
/// package, so show it as text and never as HTML.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// The package's file name.
    pub name: String,
    pub report: Report,
    /// Why nothing in the package can be played, if that is so.
    pub cannot_play: Option<String>,
}

/// New log lines and the current data-model values.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Update {
    pub log: Vec<LogEntry>,
    pub data: DataSnapshot,
}

struct OpenPackage {
    report: Report,
    player: Option<Player>,
}

struct Player {
    // Fields drop in this order, so the server stops before its folder goes.
    server: TrackServer,
    /// Present for cmi5 and xAPI, which the server launches in another way.
    course: Option<Arc<Course>>,
    _folder: TempDir,
}

/// The package a person chose, and the one that is open.
#[derive(Default)]
pub struct Track {
    chosen: Mutex<Option<PathBuf>>,
    open: Mutex<Option<OpenPackage>>,
}

impl Track {
    /// Remembers a package for [`open`](Self::open) and returns its file name.
    pub fn choose(&self, package: PathBuf) -> String {
        let name = file_name(&package);
        *lock(&self.chosen) = Some(package);
        name
    }

    /// File name of the package that is chosen and not opened yet.
    pub fn chosen(&self) -> Option<String> {
        lock(&self.chosen).as_deref().map(file_name)
    }

    /// Opens the chosen package in place of the one that is open. `on_update`
    /// runs on a server thread whenever [`update`](Self::update) has news.
    ///
    /// Problems with the package are in the report. An `Err` means the file
    /// could not be read, and then the earlier package stays open.
    pub fn open(&self, on_update: impl Fn() + Send + Sync + 'static) -> io::Result<Opened> {
        let package = lock(&self.chosen).take();
        let package = package.ok_or_else(|| io::Error::other("no package was chosen"))?;
        let report = openstage_inspect::inspect_file(&package)?;

        let (player, cannot_play) = if report.items.is_empty() {
            let reason = "Track found no lesson to open in this package.";
            (None, Some(reason.to_string()))
        } else {
            match Player::start(&package, &report) {
                Ok(player) => {
                    player.server.on_update(on_update);
                    (Some(player), None)
                }
                Err(reason) => (None, Some(reason)),
            }
        };
        let opened = Opened {
            name: file_name(&package),
            report: report.clone(),
            cannot_play,
        };
        let previous = lock(&self.open).replace(OpenPackage { report, player });
        // Deleting a large package takes time, so not while others wait for the lock.
        drop(previous);
        Ok(opened)
    }

    /// Returns the address that plays an item, given its place in
    /// `report.items`. It continues the item's attempt unless `new_attempt`.
    /// In a cmi5 or xAPI course, a new attempt starts the whole course over.
    pub fn play(&self, item: usize, new_attempt: bool) -> io::Result<String> {
        let open = lock(&self.open);
        let package = open.as_ref().ok_or_else(nothing_open)?;
        let player = package.player.as_ref().ok_or_else(nothing_open)?;
        if let Some(course) = &player.course {
            return player.server.launch_activity(course, item, new_attempt);
        }
        let item = package.report.items.get(item).ok_or_else(nothing_open)?;
        let sco = Sco {
            id: item.identifier.clone(),
            title: item
                .title
                .clone()
                .unwrap_or_else(|| item.identifier.clone()),
            launch: item.href.clone(),
            asset: item.scorm_type.as_deref() == Some("asset"),
            mastery_score: item.mastery_score.clone(),
            max_time_allowed: item.max_time_allowed.clone(),
            time_limit_action: item.time_limit_action.clone(),
            data_from_lms: item.data_from_lms.clone(),
        };
        if new_attempt {
            player.server.launch_new_attempt(sco)
        } else {
            player.server.launch(sco)
        }
    }

    /// Log lines from `first` on, and the data as it is now.
    pub fn update(&self, first: usize) -> Update {
        let open = lock(&self.open);
        let player = open.as_ref().and_then(|package| package.player.as_ref());
        player.map_or_else(Update::default, |player| Update {
            log: player.server.log_from(first),
            data: player.server.data(),
        })
    }

    /// Statements that a cmi5 or xAPI course sent and those that Track wrote as
    /// the LMS, from the one whose `index` is `first` on. Refused ones are here
    /// too, with their problems.
    pub fn statements(&self, first: usize) -> Vec<StatementEntry> {
        let open = lock(&self.open);
        let player = open.as_ref().and_then(|package| package.player.as_ref());
        player.map_or_else(Vec::new, |player| player.server.statements_from(first))
    }

    /// Saves the statements with these `index`es to a file, as the JSON list
    /// that other record stores import. Returns how many there were: refused
    /// ones are left out, because no store would hold them.
    pub fn export_statements(&self, indexes: &[usize], file: &Path) -> io::Result<usize> {
        let entries = self.statements(0);
        let statements: Vec<_> = entries
            .iter()
            .filter(|entry| entry.accepted && indexes.contains(&entry.index))
            .map(|entry| &entry.statement)
            .collect();
        let mut json = serde_json::to_vec_pretty(&statements)?;
        json.push(b'\n');
        std::fs::write(file, json)?;
        Ok(statements.len())
    }

    /// Ends the launch if the course view went away without reporting it.
    pub fn end(&self) {
        let open = lock(&self.open);
        if let Some(player) = open.as_ref().and_then(|package| package.player.as_ref()) {
            player.server.end_launch();
        }
    }

    /// Closes the package and deletes its temporary folder.
    pub fn close(&self) {
        lock(&self.open).take();
    }
}

impl Player {
    fn start(package: &Path, report: &Report) -> Result<Self, String> {
        let folder = tempfile::Builder::new()
            .prefix("openstage-track-")
            .tempdir()
            .map_err(|error| format!("Track could not make a temporary folder: {error}."))?;
        openstage_inspect::extract_file(package, folder.path(), &Limits::default())
            .map_err(|error| format!("Track can't unpack this package: {error}"))?;
        let server = TrackServer::start(folder.path(), Settings::default())
            .map_err(|error| format!("Track could not start its local server: {error}."))?;
        Ok(Self {
            server,
            course: course(report).map(Arc::new),
            _folder: folder,
        })
    }
}

/// The course as the server launches it, if the package is cmi5 or xAPI.
fn course(report: &Report) -> Option<Course> {
    let kind = match report.standard? {
        Standard::Cmi5 => Kind::Cmi5,
        Standard::Xapi => Kind::Xapi,
        _ => return None,
    };
    let details = report.course.as_ref()?;
    let titled = |title: &Option<String>, id: &str| title.clone().unwrap_or_else(|| id.to_string());
    let activities = report.items.iter().map(|item| {
        let details = item.activity.clone().unwrap_or_default();
        let score = item.mastery_score.as_deref();
        Activity {
            id: item.identifier.clone(),
            title: titled(&item.title, &item.identifier),
            launch: item.href.clone(),
            move_on: details
                .move_on
                .as_deref()
                .map(MoveOn::parse)
                .unwrap_or_default(),
            mastery_score: score.and_then(|score| score.trim().parse().ok()),
            launch_parameters: details.launch_parameters,
            entitlement_key: details.entitlement_key,
            own_window: details.launch_method.as_deref() == Some("OwnWindow"),
            blocks: details.blocks,
        }
    });
    let blocks = details.blocks.iter().map(|block| Block {
        id: block.identifier.clone(),
        title: titled(&block.title, &block.identifier),
    });
    Some(Course {
        kind,
        id: details.identifier.clone(),
        title: titled(&details.title, &details.identifier),
        activities: activities.collect(),
        blocks: blocks.collect(),
    })
}

fn nothing_open() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "this item is no longer open")
}

fn file_name(package: impl AsRef<Path>) -> String {
    let package = package.as_ref();
    let name = package.file_name().unwrap_or(package.as_os_str());
    name.to_string_lossy().into_owned()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
