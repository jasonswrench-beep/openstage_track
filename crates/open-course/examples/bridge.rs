//! Answers the window's commands over standard input and output, so that the
//! browser tests can run the real page without the Tauri program.
//!
//! Each input line is `{"id": 1, "command": "play", "args": {...}}`. Each output
//! line is `{"id": 1, "ok": ...}`, `{"id": 1, "error": "..."}` or
//! `{"event": "course-changed"}`.

use std::io::{self, BufRead};
use std::path::Path;

use openstage_open_course::Track;
use serde::Serialize;
use serde_json::{Value, json};

fn answer(result: Result<impl Serialize, String>) -> io::Result<Value> {
    result.map(|value| json!(value)).map_err(io::Error::other)
}

fn main() -> io::Result<()> {
    let track = Track::default();
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line?)?;
        let args = &request["args"];
        let number = |name: &str| args[name].as_u64().unwrap_or_default() as usize;
        let text = |name: &str| args[name].as_str().unwrap_or_default();
        let reply = match request["command"].as_str().unwrap_or_default() {
            // Stands in for the file dialog.
            "choose_package" => Ok(json!(
                track.choose(args["path"].as_str().unwrap_or_default().into())
            )),
            "chosen_package" => Ok(json!(track.chosen())),
            "open_package" => track
                .open(|| println!("{}", json!({ "event": "course-changed" })))
                .map(|opened| json!(opened)),
            "play" => track
                .play(number("item"), args["newAttempt"] == true)
                .map(|url| json!(url)),
            "course_update" => Ok(json!(
                track.update(number("source") as u64, number("first"))
            )),
            "save_report" => {
                let file = Path::new(args["path"].as_str().unwrap_or_default());
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                track.save_report(file, "test").map(|()| json!(name))
            }
            "course_statements" => Ok(json!(
                track.statements(number("source") as u64, number("first"))
            )),
            // The path stands in for the file dialog here too.
            "export_statements" => {
                let indexes: Vec<usize> = serde_json::from_value(args["indexes"].clone())?;
                match args["path"].as_str() {
                    Some(path) => track
                        .export_statements(number("source") as u64, &indexes, path.as_ref())
                        .map(|count| json!(count)),
                    None => Ok(Value::Null),
                }
            }
            "end_course" => {
                track.end();
                Ok(Value::Null)
            }
            "scenario_library" => Ok(json!(track.library())),
            // The path stands in for the file dialog.
            "add_scenario_file" => answer(track.add_file(text("path").into())),
            "run_scenario" => {
                let profiles: Vec<String> = serde_json::from_value(args["profiles"].clone())?;
                let replay = args["replay"] == true;
                answer(track.run_scenario(number("item"), text("scenario"), &profiles, replay))
            }
            "scenario_status" => Ok(json!(track.scenario_status())),
            "scenario_results" => Ok(json!(track.latest_results())),
            "learner_done" => {
                track.learner_done();
                Ok(Value::Null)
            }
            "stop_scenario" => {
                track.stop_scenario();
                Ok(Value::Null)
            }
            "save_scenario" => {
                let path = text("path").as_ref();
                let saved = track.save_recording(number("item"), text("scenario"), path);
                answer(saved.map(|()| true))
            }
            other => Err(io::Error::other(format!("unknown command: {other}"))),
        };
        println!(
            "{}",
            match reply {
                Ok(value) => json!({ "id": request["id"], "ok": value }),
                Err(error) => json!({ "id": request["id"], "error": error.to_string() }),
            }
        );
    }
    Ok(())
}
