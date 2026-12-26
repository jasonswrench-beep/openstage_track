//! Answers the window's commands over standard input and output, so that the
//! browser tests can run the real page without the Tauri program.
//!
//! Each input line is `{"id": 1, "command": "play", "args": {...}}`. Each output
//! line is `{"id": 1, "ok": ...}`, `{"id": 1, "error": "..."}` or
//! `{"event": "course-changed"}`.

use std::io::{self, BufRead};

use openstage_open_course::Track;
use serde_json::{Value, json};

fn main() -> io::Result<()> {
    let track = Track::default();
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line?)?;
        let args = &request["args"];
        let number = |name: &str| args[name].as_u64().unwrap_or_default() as usize;
        let answer = match request["command"].as_str().unwrap_or_default() {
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
            "course_update" => Ok(json!(track.update(number("first")))),
            "course_statements" => Ok(json!(track.statements(number("first")))),
            // The path stands in for the file dialog here too.
            "export_statements" => {
                let indexes: Vec<usize> = serde_json::from_value(args["indexes"].clone())?;
                match args["path"].as_str() {
                    Some(path) => track
                        .export_statements(&indexes, path.as_ref())
                        .map(|count| json!(count)),
                    None => Ok(Value::Null),
                }
            }
            "end_course" => {
                track.end();
                Ok(Value::Null)
            }
            other => Err(io::Error::other(format!("unknown command: {other}"))),
        };
        println!(
            "{}",
            match answer {
                Ok(value) => json!({ "id": request["id"], "ok": value }),
                Err(error) => json!({ "id": request["id"], "error": error.to_string() }),
            }
        );
    }
    Ok(())
}
