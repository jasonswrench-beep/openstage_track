//! What the server remembers of a SCORM 2004 course between page loads. These
//! tests play the part of the player page, which does the sequencing.

use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tempfile::TempDir;
use track_server::{Record, Sco, Scorm2004, Settings, TrackServer};

struct Page {
    base: String,
    launch: u64,
    visit: Value,
}

impl Page {
    fn load(url: &str) -> Self {
        let base = url.strip_suffix("player").unwrap().to_string();
        let info: Value = ureq::post(format!("{base}start"))
            .send_json(json!({}))
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        Self {
            base,
            launch: info["launch"].as_u64().unwrap(),
            visit: info["scorm2004"].clone(),
        }
    }

    fn send(&self, messages: Value) {
        ureq::post(format!("{}launches/{}/calls", self.base, self.launch))
            .send_json(messages)
            .unwrap();
    }
}

fn start() -> (TrackServer, TempDir) {
    let files = tempfile::tempdir().unwrap();
    (
        TrackServer::start(files.path(), Settings::default()).unwrap(),
        files,
    )
}

fn lesson(id: &str) -> Sco {
    Sco {
        scorm2004: Some(Scorm2004 {
            edition: "4th".into(),
            course: json!({ "id": "ORG-1", "root": {} }),
        }),
        ..Sco::new(id, "index.html")
    }
}

fn opened(seq: u64, state: &str, activity: &str) -> Value {
    json!({
        "seq": seq, "kind": "opened", "state": state, "navigation": null,
        "delivery": {
            "activity": activity, "attempt": 1, "asset": false, "entry": "ab-initio",
            "values": { "cmi.entry": "ab-initio" }, "unset": ["cmi.location", "cmi.score.scaled"],
        },
    })
}

fn call(seq: u64, function: &str, changes: Value) -> Value {
    json!({
        "seq": seq, "kind": "call", "time": "2026-01-01T00:00:00.000Z",
        "function": function, "arguments": [], "returned": "true", "errorCode": "0",
        "diagnostic": "", "warnings": [], "notes": [], "changes": changes,
    })
}

/// The log, once `count` launches have ended.
fn closed(server: &TrackServer, count: usize) -> Vec<Record> {
    let start = Instant::now();
    loop {
        let log: Vec<_> = server.log().into_iter().map(|entry| entry.record).collect();
        let done = log.iter().filter(|r| matches!(r, Record::Closed { .. }));
        if done.count() == count {
            return log;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "never closed");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_next_page_gets_the_state_the_saved_values_and_the_request() {
    let (server, _files) = start();
    let url = server.launch(lesson("ITEM-1")).unwrap();
    let first = Page::load(&url);
    assert_eq!(
        first.visit["request"],
        json!({ "type": "open", "target": "ITEM-1" })
    );
    assert_eq!(first.visit["edition"], "4th");
    assert!(first.visit["state"].is_null() && first.visit["previous"].is_null());

    first.send(json!([
        opened(1, "known so far", "ITEM-1"),
        call(2, "Initialize", json!({})),
        call(3, "SetValue", json!({ "cmi.location": "page 2" })),
    ]));
    // The window lists what the lesson has not set, but the lesson must not find it.
    assert_eq!(server.data().values["cmi.score.scaled"], "");
    first.send(json!([
        call(4, "Terminate", json!({})),
        { "seq": 5, "kind": "navigate", "request": { "type": "continue" } },
        { "seq": 6, "kind": "closing" },
    ]));
    closed(&server, 1);

    // The page loads again by itself, so the request is the lesson's.
    let second = Page::load(&url);
    assert_eq!(second.visit["state"], "known so far");
    assert_eq!(second.visit["request"], json!({ "type": "continue" }));
    assert_eq!(
        second.visit["previous"],
        json!({
            "activity": "ITEM-1", "initialized": true, "terminated": true,
            "values": { "cmi.entry": "ab-initio", "cmi.location": "page 2" },
        })
    );
    assert_eq!(second.visit["startOver"], false);
}

#[test]
fn a_page_that_opens_nothing_leaves_only_the_navigation_in_the_log() {
    let (server, _files) = start();
    let page = Page::load(&server.launch(lesson("ITEM-2")).unwrap());
    page.send(json!([
        {
            "seq": 1, "kind": "opened", "state": {}, "delivery": null,
            "navigation": { "request": "open ITEM-2", "opened": null, "notes": ["Not yet."] },
        },
        { "seq": 2, "kind": "closing" },
    ]));
    // The next launch waits for this one to end.
    Page::load(&server.launch(lesson("ITEM-1")).unwrap());
    let log = server.log();
    assert_eq!(log.len(), 1);
    assert!(
        matches!(&log[0].record, Record::Navigation { opened: None, notes, .. } if notes == &["Not yet."])
    );
}

#[test]
fn a_crash_loses_what_was_not_committed_and_starting_over_is_passed_on() {
    let (server, _files) = start();
    let page = Page::load(&server.launch(lesson("ITEM-1")).unwrap());
    page.send(json!([
        opened(1, "state", "ITEM-1"),
        call(2, "Initialize", json!({})),
        call(3, "SetValue", json!({ "cmi.location": "saved" })),
        call(4, "Commit", json!({})),
        call(5, "SetValue", json!({ "cmi.location": "lost" })),
    ]));
    server.kill_launch();
    let log = closed(&server, 1);
    let Some(Record::Closed { warnings, .. }) = log.last() else {
        panic!("the last line is not the end of the launch");
    };
    let codes: Vec<_> = warnings.iter().map(|w| w.code.as_str()).collect();
    assert_eq!(codes, ["finish-missing", "data-not-committed"]);
    assert!(warnings[0].message.contains("Terminate"));

    let again = Page::load(&server.launch_new_attempt(lesson("ITEM-1")).unwrap());
    assert_eq!(again.visit["startOver"], true);
    let previous = &again.visit["previous"];
    assert_eq!(previous["values"]["cmi.location"], "saved");
    assert_eq!(previous["terminated"], false);
}
