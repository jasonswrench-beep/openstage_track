//! Invented results that use every part of a report.

use openstage_scenario::RunResult;
use serde_json::{Value, json};
use track_server::LogEntry;

fn call(index: usize, function: &str, arguments: Value, error: &str, changes: Value) -> Value {
    json!({
        "index": index, "launch": 1, "sco": "ITEM-1", "attempt": 1,
        "kind": "call", "time": "2026-12-26T15:00:00.000Z",
        "function": function, "arguments": arguments, "returned": "true", "errorCode": error,
        "diagnostic": if error == "0" { "" } else { "This element does not exist in SCORM 1.2." },
        "warnings": [], "notes": [], "changes": changes,
    })
}

/// One attempt at ITEM-1 in two visits: a repeated failed call, a warning and a
/// passing score, and the second visit still open.
pub fn log() -> Vec<LogEntry> {
    let line = |index: usize, more: Value| {
        let mut line = json!({
            "index": index, "launch": 1, "sco": "ITEM-1", "attempt": 1,
            "time": "2026-12-26T15:00:00.000Z",
        });
        let fields = line.as_object_mut().unwrap();
        fields.extend(more.as_object().unwrap().clone());
        line
    };
    let warning = json!([{
        "code": "finish-missing",
        "message": "The course closed without calling LMSFinish, so a strict LMS may lose its data."
    }]);
    let lines = json!([
        line(0, json!({ "kind": "launched", "entry": "ab-initio" })),
        call(1, "LMSInitialize", json!([""]), "0", json!({})),
        call(2, "LMSGetValue", json!(["cmi.nothing"]), "401", json!({})),
        call(3, "LMSGetValue", json!(["cmi.nothing"]), "401", json!({})),
        call(
            4,
            "LMSSetValue",
            json!(["cmi.core.lesson_status", "incomplete"]),
            "0",
            json!({ "cmi.core.lesson_status": "incomplete" })
        ),
        line(
            5,
            json!({ "kind": "closed", "finished": false, "warnings": warning })
        ),
        line(6, json!({ "kind": "launched", "entry": "resume" })),
        call(
            7,
            "LMSSetValue",
            json!(["cmi.core.score.raw", "90"]),
            "0",
            json!({ "cmi.core.score.raw": "90", "cmi.core.lesson_status": "passed" })
        ),
    ]);
    serde_json::from_value(lines).unwrap()
}

/// Two scenarios, each against two LMS profiles, with every kind of outcome.
pub fn scenarios() -> Vec<RunResult> {
    let run = |scenario: &str, profile: &str, outcome: &str, more: Value| {
        let mut run = json!({
            "scenario": { "id": scenario, "name": scenario },
            "profile": { "id": profile, "name": profile },
            "item": { "identifier": "ITEM-1", "title": "Lesson One" },
            "outcome": outcome, "problem": null, "steps": [], "warnings": [], "data": {}, "log": [],
        });
        let fields = run.as_object_mut().unwrap();
        fields.extend(more.as_object().unwrap().clone());
        run
    };
    let step = |number: usize, check: bool, text: &str, outcome: &str, actual: Value| {
        json!({
            "number": number, "text": text, "outcome": outcome, "check": check,
            "expected": if check { json!("completed") } else { Value::Null },
            "actual": actual, "logIndex": null,
        })
    };
    let open = step(1, false, "Open the course", "pass", Value::Null);
    let completed = "Completion status is completed after the last page";
    let truncated = json!([{
        "code": "value-too-long",
        "message": "Suspend data is 5,120 characters long. SCORM 1.2 allows 4,096.",
        "logIndex": 4,
    }]);
    let runs = json!([
        run(
            "First launch and clean exit",
            "Follows the standard",
            "pass",
            json!({
                "steps": [open, step(2, true, completed, "pass", json!("completed"))],
            })
        ),
        run(
            "First launch and clean exit",
            "Cuts long suspend data",
            "warning",
            json!({
                "steps": [open, step(2, true, completed, "pass", json!("completed"))],
                "warnings": truncated,
            })
        ),
        run(
            "Leave partway and resume",
            "Follows the standard",
            "fail",
            json!({
                "steps": [
                    open,
                    step(2, true, completed, "fail", json!("")),
                    step(3, true, "The mastery score decides the status", "skipped", json!("The manifest sets no mastery score.")),
                ],
            })
        ),
        run(
            "Leave partway and resume",
            "Cuts long suspend data",
            "stopped",
            json!({
                "problem": "The run was stopped before it ended.",
            })
        ),
    ]);
    serde_json::from_value(runs).unwrap()
}
