//! Tests a package without opening a window: runs scenarios in a hidden one,
//! through the same `Track` as the window, and writes a report.
//! `docs/command-line.md` explains how to call it.
//!
//! This is a program of its own because the window's program has no console on
//! Windows, so a caller could neither read its text nor wait for it.

mod args;
#[cfg(target_os = "macos")]
mod mac_guard;
#[cfg(target_os = "macos")]
mod mac_hidden;
mod navigation;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use args::{Choice, Command, Test};
use navigation::may_navigate;
use openstage_inspect::LaunchItem;
use openstage_open_course::{Added, Track};
use openstage_report::Outcome;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{App, AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const FAILED: u8 = 1;
const NOT_TESTED: u8 = 2;

/// The size of the course view when the window opens, because a course can look
/// different in another.
const COURSE_SIZE: (f64, f64) = (663.0, 450.0);

/// How long the hidden window may take to appear. The first start on a computer
/// is the slowest.
const APPEARING: Duration = Duration::from_secs(60);

/// Nobody can answer a message box here, and one holds up everything.
const ANSWER_MESSAGES: &str = "
    window.alert = () => {};
    window.confirm = () => true;
    window.prompt = (_, text = '') => String(text);
    window.print = () => {};
";

// What Tauri starts WebView2 with when nothing else is asked for, and then:
// - Count the hidden window as one on screen, so that timers and animations run at full speed.
// - Keep the course in the same process as the page around it, because `give_focus` reaches only that process. That page
//   has no rights that a course could misuse.
// - Play no sound.
#[cfg(windows)]
const BROWSER: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion,\
    IsolateOrigins,site-per-process --autoplay-policy=no-user-gesture-required \
    --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling \
    --disable-site-isolation-trials --mute-audio";

fn main() -> ExitCode {
    let test = match args::parse(std::env::args_os().skip(1)) {
        Ok(Command::Test(test)) => test,
        Ok(Command::Help) => {
            print!("{}", args::HELP);
            return ExitCode::SUCCESS;
        }
        Ok(Command::Version) => {
            println!("{VERSION}");
            return ExitCode::SUCCESS;
        }
        Ok(Command::List) => {
            list();
            return ExitCode::SUCCESS;
        }
        Err(error) => return not_tested(&format!("{error}. Try --help.")),
    };

    let track = Arc::new(Track::default());
    let (tell, news) = channel();
    let runs = match prepare(&track, &test, tell) {
        Ok(runs) => runs,
        Err(error) => return not_tested(&error),
    };
    if !runs.is_empty() {
        if let Err(error) = play_hidden(&track, runs, news) {
            track.close();
            return not_tested(&error);
        }
    }
    let written = write_reports(&track, &test);
    track.close();
    match written {
        Ok(Outcome::Fail) => ExitCode::from(FAILED),
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => not_tested(&error),
    }
}

fn not_tested(reason: &str) -> ExitCode {
    eprintln!("openstage-track-cli: {reason}");
    ExitCode::from(NOT_TESTED)
}

fn list() {
    let library = Track::default().library();
    println!("Scenarios");
    for scenario in library.scenarios {
        let person = if scenario.needs_person {
            " (needs a person)"
        } else {
            ""
        };
        println!("  {:<18} {}{person}", scenario.id, scenario.name);
    }
    println!("\nLMS profiles");
    for profile in library.profiles {
        println!("  {:<18} {}", profile.id, profile.name);
    }
}

/// One scenario on one lesson, against every profile.
struct Run {
    /// Position of the lesson in the package's report.
    lesson: usize,
    scenario: String,
    profiles: Vec<String>,
}

/// Opens the package and works out what to run, so that a mistake in the command
/// is found before anything is played.
fn prepare(track: &Track, test: &Test, tell: Sender<()>) -> Result<Vec<Run>, String> {
    for (file, _) in &test.reports {
        let folder = file.parent().filter(|folder| *folder != Path::new(""));
        if folder.is_some_and(|folder| !folder.is_dir()) {
            return Err(format!(
                "there is no folder for the report {}",
                file.display()
            ));
        }
    }
    let mut scenarios = pick(track, &test.scenarios, |added| match added {
        Added::Scenario { id, .. } => Ok(id),
        Added::Profile { name, .. } => Err(format!("\"{name}\" is an LMS profile, not a scenario")),
    })?;
    let mut profiles = pick(track, &test.profiles, |added| match added {
        Added::Profile { id, .. } => Ok(id),
        Added::Scenario { name, .. } => {
            Err(format!("\"{name}\" is a scenario, not an LMS profile"))
        }
    })?;

    let library = track.library();
    for id in &scenarios {
        let known = library.scenarios.iter().find(|entry| entry.id == *id);
        let known = known.ok_or_else(|| format!("there is no scenario \"{id}\". Try --list."))?;
        if known.needs_person {
            return Err(format!(
                "the scenario \"{}\" needs a person to play the course. Run it once in Track, choose \
                 \"Save scenario with my clicks\", and use that file here.",
                known.name
            ));
        }
    }
    for id in &profiles {
        if !library.profiles.iter().any(|entry| entry.id == *id) {
            return Err(format!("there is no LMS profile \"{id}\". Try --list."));
        }
    }
    let chosen = !scenarios.is_empty();
    if !chosen {
        let by_itself = library.scenarios.iter().filter(|entry| !entry.needs_person);
        scenarios = by_itself.map(|entry| entry.id.clone()).collect();
    }
    if profiles.is_empty() {
        profiles.push("standard".into());
    }

    track.choose(test.package.clone());
    let opened = track
        // Fails only once nobody listens any more.
        .open(move || {
            let _ = tell.send(());
        })
        .map_err(|error| format!("{}: {error}", test.package.display()))?;
    if test.checks_only || opened.cannot_play.is_some() {
        return Ok(Vec::new());
    }
    let lessons = pick_lessons(&opened.report.items, &test.lessons)?;
    if lessons.is_empty() {
        eprintln!("No lesson in this package talks to an LMS, so there is nothing to play.");
    }
    let mut runs = Vec::new();
    for lesson in lessons {
        for scenario in &scenarios {
            match track.can_run(lesson, scenario, &profiles) {
                Ok(()) => runs.push(Run {
                    lesson,
                    scenario: scenario.clone(),
                    profiles: profiles.clone(),
                }),
                Err(error) if chosen => {
                    return Err(format!("the scenario \"{scenario}\" can't run: {error}"))
                }
                // Nobody asked for this one.
                Err(error) => eprintln!("Left out the scenario \"{scenario}\": {error}."),
            }
        }
    }
    Ok(runs)
}

/// The ids of what was asked for, each once.
fn pick(
    track: &Track,
    choices: &[Choice],
    id_of: impl Fn(Added) -> Result<String, String>,
) -> Result<Vec<String>, String> {
    let mut ids = Vec::new();
    for choice in choices {
        let id = match choice {
            Choice::Id(id) => id.clone(),
            Choice::File(file) => id_of(track.add_file(file.clone())?)?,
        };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

fn pick_lessons(items: &[LaunchItem], wanted: &[String]) -> Result<Vec<usize>, String> {
    let talks = |at: &usize| items[*at].scorm_type.as_deref() != Some("asset");
    if wanted.is_empty() {
        return Ok((0..items.len()).filter(talks).collect());
    }
    let mut lessons = Vec::new();
    for name in wanted {
        let by_number = || {
            let number: usize = name.parse().ok()?;
            (1..=items.len()).contains(&number).then(|| number - 1)
        };
        let at = items
            .iter()
            .position(|item| item.identifier == *name)
            .or_else(by_number);
        let Some(at) = at else {
            let known: Vec<_> = items.iter().map(|item| item.identifier.as_str()).collect();
            return Err(format!(
                "there is no lesson \"{name}\". The package has: {}",
                known.join(", ")
            ));
        };
        if !talks(&at) {
            return Err(format!(
                "the lesson \"{name}\" never talks to an LMS, so a scenario has nothing to check"
            ));
        }
        if !lessons.contains(&at) {
            lessons.push(at);
        }
    }
    Ok(lessons)
}

/// Runs everything in a hidden window, and returns when it is done.
fn play_hidden(track: &Arc<Track>, runs: Vec<Run>, news: Receiver<()>) -> Result<(), String> {
    let (tell_result, result) = channel();
    let track = Arc::clone(track);
    let setup = move |app: &mut App| {
        #[cfg(target_os = "macos")]
        {
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            mac_hidden::stay_awake();
        }
        let (tell_ready, ready) = channel();
        let window = hidden_window(app, tell_ready)?;
        let app = app.handle().clone();
        std::thread::spawn(move || {
            let play = || {
                ready
                    .recv_timeout(APPEARING)
                    .map_err(|_| "the hidden window for the course did not load".to_string())?;
                play_all(&track, &runs, &window, &news)
            };
            // A panic here must still end the program.
            let played = catch_unwind(AssertUnwindSafe(play))
                .unwrap_or_else(|_| Err("Track stopped unexpectedly".into()));
            let _ = tell_result.send(played);
            app.exit(0);
        });
        Ok(())
    };
    #[cfg(target_os = "macos")]
    mac_hidden::windows_say_they_have_the_keyboard();
    let builder = tauri::Builder::default();
    // The person may be typing in another program.
    #[cfg(target_os = "macos")]
    let builder = builder.activate_ignoring_other_apps(false);
    builder
        .setup(setup)
        .build(tauri::generate_context!())
        .map_err(|error| format!("the hidden window for the course could not open: {error}"))?
        .run_return(|_, _| {});
    result
        .try_recv()
        .unwrap_or_else(|_| Err("the hidden window for the course closed too early".into()))
}

fn hidden_window(app: &App, ready: Sender<()>) -> tauri::Result<WebviewWindow> {
    let (width, height) = COURSE_SIZE;
    let handle = app.handle().clone();
    let opened = AtomicUsize::new(0);
    let builder = WebviewWindowBuilder::new(app, "runner", WebviewUrl::App("runner.html".into()))
        .inner_size(width, height)
        .visible(false)
        .focused(false)
        // On a Mac, showing the window must not take the keyboard from the person.
        .focusable(!cfg!(target_os = "macos"))
        .skip_taskbar(true)
        // Every test starts with an empty browser, apart from the one that Track's window uses.
        .incognito(true)
        .data_directory(app.path().app_local_data_dir()?.join("runner"))
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .initialization_script_for_all_frames(ANSWER_MESSAGES)
        // On a Mac, this also hears about frames without being told so, and would refuse the course.
        .on_navigation(|url| cfg!(target_os = "macos") || may_navigate(url))
        .on_download(|_, _| false)
        .on_new_window(move |_, features| {
            // Track's window lets a course open windows, so this one does too, but keeps them out of sight.
            let label = format!("course-{}", opened.fetch_add(1, Ordering::Relaxed));
            open_hidden(&handle, &label, features)
        })
        .on_page_load(move |_, page| {
            if page.event() == PageLoadEvent::Finished {
                let _ = ready.send(());
            }
        });
    #[cfg(windows)]
    let builder = builder.additional_browser_args(BROWSER);
    let window = builder.build()?;
    #[cfg(windows)]
    give_focus(&window)?;
    #[cfg(target_os = "macos")]
    window.with_webview(|view| mac_guard::keep_page(&mac_hidden::run_unseen(&view)))?;
    Ok(window)
}

/// Lets the course take the keyboard focus, as it does in a window that somebody
/// uses. Without this a course gets no focus events.
#[cfg(windows)]
fn give_focus(window: &WebviewWindow) -> tauri::Result<()> {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler as Completed;
    use windows_core::w;

    window.with_webview(|webview| {
        let done = Completed::create(Box::new(|answer, _| {
            if let Err(error) = answer {
                eprintln!("The course gets no keyboard focus: {error}");
            }
            Ok(())
        }));
        // SAFETY: Tauri runs this on the thread that the web view belongs to.
        let asked = unsafe {
            webview.controller().CoreWebView2().and_then(|view| {
                view.CallDevToolsProtocolMethod(
                    w!("Emulation.setFocusEmulationEnabled"),
                    w!(r#"{"enabled":true}"#),
                    &done,
                )
            })
        };
        if let Err(error) = asked {
            eprintln!("The course gets no keyboard focus: {error}");
        }
    })
}

fn open_hidden(
    app: &AppHandle,
    label: &str,
    features: tauri::webview::NewWindowFeatures,
) -> NewWindowResponse<tauri::Wry> {
    let blank = "about:blank".parse().expect("this address is valid");
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::External(blank))
        .window_features(features)
        // WebView2 connects it to the course only if both have the same kind of profile, and says nothing otherwise.
        .incognito(cfg!(windows))
        .visible(false)
        .focused(false)
        // On a Mac, showing the window must not take the keyboard from the person.
        .focusable(!cfg!(target_os = "macos"))
        .skip_taskbar(true)
        .initialization_script_for_all_frames(ANSWER_MESSAGES)
        .on_download(|_, _| false)
        .build();
    match window {
        Ok(window) => {
            #[cfg(target_os = "macos")]
            if let Err(error) = window.with_webview(|view| {
                mac_guard::let_reach_track(&mac_hidden::run_unseen(&view));
            }) {
                eprintln!("The course's own window may stand still: {error}");
            }
            NewWindowResponse::Create { window }
        }
        Err(error) => {
            eprintln!("The course could not open a window of its own: {error}");
            NewWindowResponse::Deny
        }
    }
}

fn play_all(
    track: &Track,
    runs: &[Run],
    window: &WebviewWindow,
    news: &Receiver<()>,
) -> Result<(), String> {
    let mut told = 0;
    for run in runs {
        track.run_scenario(run.lesson, &run.scenario, &run.profiles, false)?;
        let mut shown = None;
        loop {
            let status = track.scenario_status();
            if status.stage_url != shown {
                show(window, status.stage_url.as_deref())?;
                shown = status.stage_url;
            }
            // Only if the file was changed after `prepare` read it.
            if status.learner.is_some() {
                return Err(format!("the scenario \"{}\" needs a person", run.scenario));
            }
            // Runs that differ from all the earlier ones only add results.
            let results = track.results();
            for result in &results[told..] {
                println!(
                    "{:<8} {} | {} | {}",
                    word(result.outcome.into()),
                    result.item.title,
                    result.scenario.name,
                    result.profile.name
                );
                if let Some(problem) = &result.problem {
                    println!("         {problem}");
                }
            }
            told = results.len();
            if !status.running {
                break;
            }
            // News can also be missed, which costs only this long.
            let _ = news.recv_timeout(Duration::from_millis(100));
        }
    }
    Ok(())
}

/// Puts a page in the course view, or empties it.
fn show(window: &WebviewWindow, url: Option<&str>) -> Result<(), String> {
    let script = match url {
        // The same frame that src/course.ts makes.
        Some(url) => format!(
            "document.body.replaceChildren(Object.assign(document.createElement('iframe'), \
             {{ title: 'Course', allow: 'autoplay; fullscreen; loopback-network', src: {url:?} }}))"
        ),
        None => "document.body.replaceChildren()".into(),
    };
    window.eval(script).map_err(|error| error.to_string())
}

/// Writes every report, and returns the outcome that they give.
fn write_reports(track: &Track, test: &Test) -> Result<Outcome, String> {
    let report = track.report(VERSION).map_err(|error| error.to_string())?;
    for (file, format) in &test.reports {
        let problem = |error: String| format!("{} could not be written: {error}", file.display());
        let content = report
            .write(*format)
            .map_err(|error| problem(error.to_string()))?;
        std::fs::write(file, content).map_err(|error| problem(error.to_string()))?;
    }
    println!("Overall: {}", word(report.outcome));
    Ok(report.outcome)
}

fn word(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::NotRun => "Not run",
        Outcome::Pass => "Pass",
        Outcome::Warning => "Warning",
        Outcome::Fail => "Fail",
    }
}
