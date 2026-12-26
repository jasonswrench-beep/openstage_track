//! Opens a course package the way the Track window needs it: checks it, unpacks
//! it to a temporary folder, and plays its items from a local server.

mod library;
mod scenarios;
mod unpacked;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::{fs, io};

use jiff::Zoned;
pub use library::{Added, Library, ProfileEntry, ScenarioEntry};
use openstage_inspect::{Limits, Report, Standard};
use openstage_report::{Format, Results};
use openstage_scenario::Lesson;
pub use scenarios::{Learner, RunStatus, StepStatus};
use serde::Serialize;
pub use track_server::StatementEntry;
use track_server::{
    Activity, Block, Course, DataSnapshot, Kind, LogEntry, MoveOn, Record, Sco, Scorm2004,
    Settings, TrackServer,
};
use unpacked::Unpacked;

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
#[serde(rename_all = "camelCase")]
pub struct Update {
    /// Which log this is. A lesson played by hand and each scenario run have their
    /// own, and `log` starts from its beginning when this number changes.
    pub source: u64,
    /// Whether it is the log of the lessons played by hand.
    pub by_hand: bool,
    /// The lesson that opened last in `log` since the latest [`play`](Track::play),
    /// as its place in `report.items`. SCORM 2004 rules can open another one than
    /// was asked for.
    pub item: Option<usize>,
    pub log: Vec<LogEntry>,
    pub data: DataSnapshot,
}

/// New statements in the record store.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Statements {
    /// As in [`Update`].
    pub source: u64,
    pub entries: Vec<StatementEntry>,
}

struct OpenPackage {
    name: String,
    report: Report,
    cannot_play: Option<String>,
    player: Option<Player>,
    on_update: Listener,
    runs: scenarios::Runs,
}

type Listener = Arc<dyn Fn() + Send + Sync>;

struct Player {
    // Fields drop in this order, so the server stops before its folder goes.
    server: TrackServer,
    source: u64,
    /// The item that was asked for last, and where the log was then.
    asked: Option<(usize, usize)>,
    /// Present for cmi5 and xAPI, which the server launches in another way.
    course: Option<Arc<Course>>,
    // Shared, because a scenario that is stopping still uses it for a moment.
    folder: Arc<Unpacked>,
}

/// The package a person chose, and the one that is open.
#[derive(Default)]
pub struct Track {
    chosen: Mutex<Option<PathBuf>>,
    open: Mutex<Option<OpenPackage>>,
    library: Mutex<library::Files>,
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

        let on_update: Listener = Arc::new(on_update);
        let (player, cannot_play) = if report.items.is_empty() {
            let reason = "Track found no lesson to open in this package.";
            (None, Some(reason.to_string()))
        } else {
            match Player::start(&package, &report) {
                Ok(player) => {
                    let listener = Arc::clone(&on_update);
                    player.server.on_update(move || listener());
                    (Some(player), None)
                }
                Err(reason) => (None, Some(reason)),
            }
        };
        let opened = Opened {
            name: file_name(&package),
            report: report.clone(),
            cannot_play: cannot_play.clone(),
        };
        let previous = lock(&self.open).replace(OpenPackage {
            name: opened.name.clone(),
            report,
            cannot_play,
            player,
            on_update,
            runs: scenarios::Runs::default(),
        });
        // Deleting a large package takes time, so not while others wait for the lock.
        drop(previous);
        Ok(opened)
    }

    /// Returns the address that plays an item, given its place in
    /// `report.items`. It continues the item's attempt unless `new_attempt`, which
    /// in SCORM 2004, cmi5 and xAPI starts the whole course over.
    pub fn play(&self, item: usize, new_attempt: bool) -> io::Result<String> {
        let mut open = lock(&self.open);
        let package = open.as_mut().ok_or_else(nothing_open)?;
        package.runs.make_way()?;
        let player = package.player.as_mut().ok_or_else(nothing_open)?;
        player.asked = Some((item, player.server.log().len()));
        match player.lesson(&package.report, item) {
            Some(Lesson::Activity { course, at }) => {
                player.server.launch_activity(&course, at, new_attempt)
            }
            Some(Lesson::Sco(sco)) if new_attempt => player.server.launch_new_attempt(*sco),
            Some(Lesson::Sco(sco)) => player.server.launch(*sco),
            None => Err(nothing_open()),
        }
    }

    /// Log lines from `first` on, and the data as it is now. While a scenario
    /// runs, and until a lesson is played by hand again, they are the scenario's.
    /// `source` is the log that the caller has seen up to `first`.
    pub fn update(&self, source: u64, first: usize) -> Update {
        let open = lock(&self.open);
        let shown = open.as_ref().and_then(OpenPackage::shown);
        shown.map_or_else(Update::default, |(now, shown)| {
            let first = if now == source { first } else { 0 };
            let log = shown.server().log_from(first);
            let by_hand = matches!(shown, Shown::ByHand(_));
            Update {
                source: now,
                by_hand,
                item: open
                    .as_ref()
                    .filter(|_| by_hand)
                    .and_then(|package| package.opened_in(&log)),
                log,
                data: shown.server().data(),
            }
        })
    }

    /// The log of the lessons played by hand, without any scenario runs.
    pub fn by_hand_log(&self) -> Vec<LogEntry> {
        let open = lock(&self.open);
        let player = open.as_ref().and_then(|package| package.player.as_ref());
        player.map_or_else(Vec::new, |player| player.server.log())
    }

    /// Statements that a cmi5 or xAPI course sent and those that Track wrote as
    /// the LMS, from the one whose `index` is `first` on. Refused ones are here
    /// too, with their problems. They come from the same place as the log in
    /// [`update`](Self::update), and `source` works in the same way.
    pub fn statements(&self, source: u64, first: usize) -> Statements {
        let open = lock(&self.open);
        let shown = open.as_ref().and_then(OpenPackage::shown);
        shown.map_or_else(Statements::default, |(now, shown)| Statements {
            source: now,
            entries: (shown.server()).statements_from(if now == source { first } else { 0 }),
        })
    }

    /// Saves the statements with these `index`es to a file, as the JSON list
    /// that other record stores import. Returns how many there were: refused
    /// ones are left out, because no store would hold them. `source` is the one
    /// that the indexes belong to.
    pub fn export_statements(
        &self,
        source: u64,
        indexes: &[usize],
        file: &Path,
    ) -> io::Result<usize> {
        let shown = self.statements(source, 0);
        if shown.source != source {
            return Err(io::Error::other("the course has changed since"));
        }
        let statements: Vec<_> = shown
            .entries
            .iter()
            .filter(|entry| entry.accepted && indexes.contains(&entry.index))
            .map(|entry| &entry.statement)
            .collect();
        let mut json = serde_json::to_vec_pretty(&statements)?;
        json.push(b'\n');
        fs::write(file, json)?;
        Ok(statements.len())
    }

    /// Ends the launch if the course view went away without reporting it.
    pub fn end(&self) {
        let open = lock(&self.open);
        if let Some(player) = open.as_ref().and_then(|package| package.player.as_ref()) {
            player.server.end_launch();
        }
    }

    /// The report on the open package: its checks, and what happened when it was
    /// played and its scenarios were run. `track_version` is the version of the program that asks.
    pub fn report(&self, track_version: &str) -> io::Result<openstage_report::Report> {
        // Before the lock, because both take it too.
        let (log, scenarios) = (self.by_hand_log(), self.results());
        let open = lock(&self.open);
        let package = open
            .as_ref()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no package is open"))?;
        Ok(openstage_report::Report::new(&Results {
            package: &package.name,
            inspection: &package.report,
            cannot_play: package.cannot_play.as_deref(),
            log: &log,
            scenarios: &scenarios,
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
        let closed = lock(&self.open).take();
        // Its folder can go only when no scenario uses it any more.
        if let Some(mut package) = closed {
            package.runs.stop_and_wait();
        }
    }
}

impl Player {
    fn start(package: &Path, report: &Report) -> Result<Self, String> {
        let folder = Unpacked::new()
            .map_err(|error| format!("Track could not make a temporary folder: {error}."))?;
        openstage_inspect::extract_file(package, folder.path(), &Limits::default())
            .map_err(|error| format!("Track can't unpack this package: {error}"))?;
        let server = TrackServer::start(folder.path(), Settings::default())
            .map_err(|error| format!("Track could not start its local server: {error}."))?;
        Ok(Self {
            server,
            source: next_source(),
            asked: None,
            course: course(report).map(Arc::new),
            folder: Arc::new(folder),
        })
    }

    /// The lesson at a place in `report.items`, ready to play.
    fn lesson(&self, report: &Report, at: usize) -> Option<Lesson> {
        let Some(course) = &self.course else {
            return sco_for(report, at).map(|sco| Lesson::Sco(Box::new(sco)));
        };
        (at < course.activities.len()).then(|| Lesson::Activity {
            course: Arc::clone(course),
            at,
        })
    }
}

enum Shown<'a> {
    ByHand(&'a TrackServer),
    Run(Arc<TrackServer>),
}

impl Shown<'_> {
    fn server(&self) -> &TrackServer {
        match self {
            Self::ByHand(server) => server,
            Self::Run(server) => server,
        }
    }
}

impl OpenPackage {
    /// The SCORM 2004 lesson that opened last in these lines of the log.
    fn opened_in(&self, log: &[LogEntry]) -> Option<usize> {
        let (asked, start) = self.player.as_ref()?.asked?;
        let launched = |entry: &&LogEntry| {
            entry.index >= start && matches!(entry.record, Record::Launched { .. })
        };
        let entry = log.iter().rev().find(launched)?;
        let mut courses = self.report.courses.iter();
        let course = courses.find(|course| course.root.find(asked).is_some())?;
        course.root.with_id(&entry.sco)?.item
    }

    /// The server whose log and data the window shows, and the number of its log.
    fn shown(&self) -> Option<(u64, Shown<'_>)> {
        if let Some((source, server)) = self.runs.shown() {
            return Some((source, Shown::Run(server)));
        }
        let player = self.player.as_ref()?;
        Some((player.source, Shown::ByHand(&player.server)))
    }
}

/// A number that no other log has. 0 stands for no log.
fn next_source() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The lesson at a place in `report.items`, ready to play.
fn sco_for(report: &Report, at: usize) -> Option<Sco> {
    let item = report.items.get(at)?;
    let mut sco = Sco {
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
        scorm2004: None,
    };
    let edition = match report.standard {
        Some(Standard::Scorm2004Second) => "2nd",
        Some(Standard::Scorm2004Third) => "3rd",
        Some(Standard::Scorm2004Fourth) => "4th",
        _ => return Some(sco),
    };
    let found = report
        .courses
        .iter()
        .find_map(|course| Some((course, course.root.find(at)?)));
    if let Some((course, activity)) = found {
        sco.id.clone_from(&activity.id);
        // Here the manifest gives it with the sequencing rules, not with the item.
        sco.max_time_allowed
            .clone_from(&activity.sequencing.time_limit);
        sco.scorm2004 = Some(Scorm2004 {
            edition: edition.into(),
            course: serde_json::to_value(course).ok()?,
        });
    }
    Some(sco)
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
