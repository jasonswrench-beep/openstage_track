// A release build on Windows opens no console window beside the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod dialogs;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod mac_guard;
mod navigation;

use std::path::Path;
#[cfg(target_os = "macos")]
use std::time::Duration;

use navigation::may_navigate;
use openstage_open_course::{Added, Library, Opened, RunStatus, Statements, Track, Update};
use openstage_scenario::RunResult;
use tauri::webview::NewWindowResponse;
#[cfg(target_os = "macos")]
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

// Each command is explained at the method of `Track` that it calls. They are `async` so that the window stays responsive.

/// Asks for a package file. Returns its name, or nothing if the person cancels.
#[tauri::command(async)]
fn choose_package(window: WebviewWindow, track: State<Track>) -> Result<Option<String>, String> {
    let file = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Open a course package")
        .add_filter("Course package", &["zip", "xml"])
        .blocking_pick_file();
    match file {
        Some(file) => {
            let path = file.into_path().map_err(|error| error.to_string())?;
            Ok(Some(track.choose(path)))
        }
        None => Ok(None),
    }
}

#[tauri::command(async)]
fn chosen_package(track: State<Track>) -> Option<String> {
    track.chosen()
}

#[tauri::command(async)]
fn open_package(app: AppHandle, track: State<Track>) -> Result<Opened, String> {
    let on_update = move || {
        // Fails only while the window is closing.
        let _ = app.emit_to("main", "course-changed", ());
    };
    track.open(on_update).map_err(|error| error.to_string())
}

#[tauri::command(async)]
fn play(track: State<Track>, item: usize, new_attempt: bool) -> Result<String, String> {
    track
        .play(item, new_attempt)
        .map_err(|error| error.to_string())
}

#[tauri::command(async)]
fn course_update(track: State<Track>, source: u64, first: usize) -> Update {
    track.update(source, first)
}

#[tauri::command(async)]
fn end_course(track: State<Track>) {
    track.end();
}

#[tauri::command(async)]
fn course_statements(track: State<Track>, source: u64, first: usize) -> Statements {
    track.statements(source, first)
}

/// Asks where to save statements. Returns how many were saved, or nothing if the person cancels.
#[tauri::command(async)]
fn export_statements(
    window: WebviewWindow,
    track: State<Track>,
    source: u64,
    indexes: Vec<usize>,
) -> Result<Option<usize>, String> {
    let file = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Export statements")
        .set_file_name("statements.json")
        .add_filter("JSON", &["json"])
        .blocking_save_file();
    let Some(file) = file else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|error| error.to_string())?;
    track
        .export_statements(source, &indexes, &path)
        .map(Some)
        .map_err(|error| error.to_string())
}

// Scenarios and LMS profiles.

#[tauri::command(async)]
fn scenario_library(track: State<Track>) -> Library {
    track.library()
}

/// Asks for a scenario or profile file. Returns nothing if the person cancels.
#[tauri::command(async)]
fn add_scenario_file(window: WebviewWindow, track: State<Track>) -> Result<Option<Added>, String> {
    let file = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Add a scenario or LMS profile")
        .add_filter("Scenario or LMS profile", &["json"])
        .blocking_pick_file();
    let Some(file) = file else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|error| error.to_string())?;
    track.add_file(path).map(Some)
}

#[tauri::command(async)]
fn run_scenario(
    track: State<Track>,
    item: usize,
    scenario: String,
    profiles: Vec<String>,
    replay: bool,
) -> Result<(), String> {
    track.run_scenario(item, &scenario, &profiles, replay)
}

#[tauri::command(async)]
fn scenario_status(track: State<Track>) -> RunStatus {
    track.scenario_status()
}

#[tauri::command(async)]
fn scenario_results(track: State<Track>) -> Vec<RunResult> {
    track.latest_results()
}

#[tauri::command(async)]
fn learner_done(track: State<Track>) {
    track.learner_done();
}

#[tauri::command(async)]
fn stop_scenario(track: State<Track>) {
    track.stop_scenario();
}

/// Asks where to save a recorded scenario. Returns whether it was saved.
#[tauri::command(async)]
fn save_scenario(
    window: WebviewWindow,
    track: State<Track>,
    item: usize,
    scenario: String,
) -> Result<bool, String> {
    let file = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Save the scenario with what you did")
        .set_file_name(format!("{scenario}-recorded.json"))
        .add_filter("Scenario", &["json"])
        .blocking_save_file();
    let Some(file) = file else {
        return Ok(false);
    };
    let path = file.into_path().map_err(|error| error.to_string())?;
    track.save_recording(item, &scenario, &path)?;
    Ok(true)
}

/// Asks where to save the report on the open package, and saves it. Returns the file's name, or nothing if the person
/// cancels.
#[tauri::command(async)]
fn save_report(window: WebviewWindow, track: State<Track>) -> Result<Option<String>, String> {
    let version = env!("CARGO_PKG_VERSION");
    let report = track.report(version).map_err(|error| error.to_string())?;
    let package = Path::new(&report.package.name);
    let name = package.file_stem().unwrap_or_default().to_string_lossy();
    let file = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Save the test report")
        .set_file_name(format!("{name} report.html"))
        .add_filter("Web page", &["html"])
        .add_filter("PDF", &["pdf"])
        .add_filter("JSON", &["json"])
        .blocking_save_file();
    let Some(file) = file else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|error| error.to_string())?;
    track
        .save_report(&path, version)
        .map_err(|error| error.to_string())?;
    let name = path.file_name().unwrap_or(path.as_os_str());
    Ok(Some(name.to_string_lossy().into_owned()))
}

fn main() {
    let track = Track::default();
    // `openstage-track.exe course.zip` opens the package at the start.
    if let Some(package) = std::env::args_os().nth(1) {
        track.choose(package.into());
    }

    tauri::Builder::default()
        .plugin(dialogs::init())
        .manage(track)
        .invoke_handler(tauri::generate_handler![
            choose_package,
            chosen_package,
            open_package,
            play,
            course_update,
            end_course,
            scenario_library,
            add_scenario_file,
            run_scenario,
            scenario_status,
            scenario_results,
            learner_done,
            stop_scenario,
            save_scenario,
            save_report,
            course_statements,
            export_statements
        ])
        .setup(|app| {
            if let Ok(folder) = app.path().app_config_dir() {
                app.state::<Track>()
                    .remember_files_in(folder.join("scenario-files.json"));
            }
            let config = &app.config().app.windows[0];
            let window = WebviewWindowBuilder::from_config(app, config)?
                // On a Mac, this also hears about frames without being told so. mac.rs decides there.
                .on_navigation(|url| cfg!(target_os = "macos") || may_navigate(url))
                // Many courses open their lesson in a window of its own, which WebView2 refuses unless told otherwise.
                .on_new_window(|_, _| NewWindowResponse::Allow);
            // Windows saves a course's downloads by itself. A Mac does it only when told to, in the Downloads folder.
            #[cfg(target_os = "macos")]
            let window = window.on_download(|_, _| true);
            // VoiceOver reads a window as soon as it shows. If it reads a page that is still loading, WebKit sometimes
            // keeps an incomplete picture of it, and then every dialog is an empty page to VoiceOver until Track is
            // started again. So the window shows once its page has loaded.
            #[cfg(target_os = "macos")]
            let window = window.visible(false).on_page_load(|window, page| {
                if page.event() == PageLoadEvent::Finished {
                    let _ = window.show();
                }
            });
            let window = window.build()?;
            #[cfg(target_os = "macos")]
            {
                window.with_webview(mac::set_up)?;
                // A page that never loads must not leave Track without a window.
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(5));
                    if !window.is_visible().unwrap_or(false) {
                        let _ = window.show();
                    }
                });
            }
            #[cfg(not(target_os = "macos"))]
            let _ = window;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("OpenStage Track could not open its window")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Track>().close();
            }
        });
}
