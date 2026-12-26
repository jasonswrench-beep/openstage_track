//! Opens a course package the way the Track window needs it: checks it, unpacks
//! it to a temporary folder, and plays its items from a local server.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{fs, io};

use jiff::Zoned;
use openstage_inspect::{Limits, Report};
use openstage_report::{Format, Results};
use serde::Serialize;
use tempfile::TempDir;
use track_server::{DataSnapshot, LogEntry, Sco, Settings, TrackServer};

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
    opened: Opened,
    player: Option<Player>,
}

struct Player {
    // Fields drop in this order, so the server stops before its folder goes.
    server: TrackServer,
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
            match Player::start(&package) {
                Ok(player) => {
                    player.server.on_update(on_update);
                    (Some(player), None)
                }
                Err(reason) => (None, Some(reason)),
            }
        };
        let opened = Opened {
            name: file_name(&package),
            report,
            cannot_play,
        };
        let previous = lock(&self.open).replace(OpenPackage {
            opened: opened.clone(),
            player,
        });
        // Deleting a large package takes time, so not while others wait for the lock.
        drop(previous);
        Ok(opened)
    }

    /// Returns the address that plays an item, given its place in
    /// `report.items`. It continues the item's attempt unless `new_attempt`.
    pub fn play(&self, item: usize, new_attempt: bool) -> io::Result<String> {
        let open = lock(&self.open);
        let package = open.as_ref().ok_or_else(nothing_open)?;
        let player = package.player.as_ref().ok_or_else(nothing_open)?;
        let item = package
            .opened
            .report
            .items
            .get(item)
            .ok_or_else(nothing_open)?;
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

    /// Ends the launch if the course view went away without reporting it.
    pub fn end(&self) {
        let open = lock(&self.open);
        if let Some(player) = open.as_ref().and_then(|package| package.player.as_ref()) {
            player.server.end_launch();
        }
    }

    /// The report on the open package: its checks, and what happened when it was
    /// played. `track_version` is the version of the program that asks.
    pub fn report(&self, track_version: &str) -> io::Result<openstage_report::Report> {
        let open = lock(&self.open);
        let package = open
            .as_ref()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no package is open"))?;
        let log = (package.player.as_ref()).map_or_else(Vec::new, |player| player.server.log());
        Ok(openstage_report::Report::new(&Results {
            package: &package.opened.name,
            inspection: &package.opened.report,
            cannot_play: package.opened.cannot_play.as_deref(),
            log: &log,
            scenarios: &[],
            created: &Zoned::now(),
            track_version,
        }))
    }

    /// Writes the report to a file, replacing it if it exists. The end of the
    /// file's name picks the type.
    pub fn save_report(&self, file: &Path, track_version: &str) -> io::Result<()> {
        let format = Format::of(file).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the file's name must end in .html, .pdf or .json",
            )
        })?;
        let report = self.report(track_version)?;
        fs::write(file, report.write(format).map_err(io::Error::other)?)
    }

    /// Closes the package and deletes its temporary folder.
    pub fn close(&self) {
        lock(&self.open).take();
    }
}

impl Player {
    fn start(package: &Path) -> Result<Self, String> {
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
            _folder: folder,
        })
    }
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
