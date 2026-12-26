//! What is saved between launches, and what the log says about each one.
//! These tests play the part of the player page.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tempfile::TempDir;
use track_server::{Record, Sco, Settings, TrackServer};

struct Bench {
    server: TrackServer,
    _files: TempDir,
}

struct Page {
    base: String,
    launch: u64,
    data: Value,
}

impl Bench {
    fn new() -> Self {
        let files = tempfile::tempdir().unwrap();
        let server = TrackServer::start(files.path(), Settings::default()).unwrap();
        Self {
            server,
            _files: files,
        }
    }

    fn open(&self, sco: &str) -> Page {
        Page::load(&self.server.launch(Sco::new(sco, "index.html")).unwrap())
    }

    /// The findings and `finished` flag of the launch's closing entry.
    fn closing(&self, page: &Page) -> (bool, Vec<String>) {
        let start = Instant::now();
        loop {
            for entry in self.server.log() {
                if let (
                    true,
                    Record::Closed {
                        finished, warnings, ..
                    },
                ) = (entry.launch as u64 == page.launch, entry.record)
                {
                    return (finished, warnings.into_iter().map(|w| w.code).collect());
                }
            }
            assert!(start.elapsed() < Duration::from_secs(5), "never closed");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn calls(&self) -> Vec<String> {
        let calls = self.server.log().into_iter();
        calls
            .filter_map(|entry| match entry.record {
                Record::Call(call) => Some(call.function),
                _ => None,
            })
            .collect()
    }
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
            data: info["data"].clone(),
        }
    }

    fn send(&self, messages: Value) {
        ureq::post(format!("{}launches/{}/calls", self.base, self.launch))
            .send_json(messages)
            .unwrap();
    }

    fn value(&self, name: &str) -> &str {
        self.data[name].as_str().unwrap_or("(absent)")
    }
}

fn call(seq: u64, function: &str, changes: Value) -> Value {
    json!({
        "seq": seq, "kind": "call", "time": "2026-01-01T00:00:00.000Z",
        "function": function, "arguments": [], "returned": "true", "errorCode": "0",
        "diagnostic": "", "warnings": [], "notes": [], "changes": changes,
    })
}

fn closing(seq: u64) -> Value {
    json!({ "seq": seq, "kind": "closing" })
}

#[test]
fn suspending_resumes_with_saved_data_and_total_time() {
    let bench = Bench::new();
    let first = bench.open("a");
    assert_eq!(first.value("cmi.core.entry"), "ab-initio");
    assert_eq!(first.value("cmi.core.lesson_status"), "not attempted");
    first.send(json!([
        call(1, "LMSInitialize", json!({})),
        call(
            2,
            "LMSSetValue",
            json!({
                "cmi.suspend_data": "page=3",
                "cmi.core.exit": "suspend",
                "cmi.core.session_time": "00:01:30",
            })
        ),
        call(3, "LMSFinish", json!({})),
        closing(4),
    ]));
    assert_eq!(bench.closing(&first), (true, vec![]));

    let second = bench.open("a");
    assert_eq!(second.value("cmi.core.entry"), "resume");
    assert_eq!(second.value("cmi.suspend_data"), "page=3");
    assert_eq!(second.value("cmi.core.total_time"), "0000:01:30.00");
    assert_eq!(second.value("cmi.core.exit"), "");
    assert_eq!(second.value("cmi.core.session_time"), "");

    // Another SCO has its own data.
    assert_eq!(bench.open("b").value("cmi.core.entry"), "ab-initio");
}

#[test]
fn closing_without_finish_keeps_only_committed_data() {
    let bench = Bench::new();
    let first = bench.open("a");
    first.send(json!([
        call(1, "LMSInitialize", json!({})),
        call(2, "LMSSetValue", json!({ "cmi.core.lesson_location": "2" })),
        call(3, "LMSCommit", json!({})),
        call(4, "LMSSetValue", json!({ "cmi.core.lesson_location": "3" })),
    ]));
    let data = bench.server.data();
    assert_eq!(data.values["cmi.core.lesson_location"], "3");
    assert!(data.uncommitted.contains("cmi.core.lesson_location"));

    // The view is killed, so the page never reports closing.
    bench.server.end_launch();
    let expected = vec![
        "finish-missing".to_string(),
        "data-not-committed".to_string(),
    ];
    assert_eq!(bench.closing(&first), (false, expected));

    let second = bench.open("a");
    assert_eq!(second.value("cmi.core.lesson_location"), "2");
    assert_eq!(second.value("cmi.core.entry"), "");
}

#[test]
fn a_launch_that_never_initializes_does_not_use_up_the_first_entry() {
    let bench = Bench::new();
    let first = bench.open("a");
    first.send(json!([closing(1)]));
    assert_eq!(
        bench.closing(&first),
        (false, vec!["initialize-missing".to_string()])
    );
    assert_eq!(bench.open("a").value("cmi.core.entry"), "ab-initio");
}

#[test]
fn an_asset_need_not_call_the_api() {
    let bench = Bench::new();
    let mut asset = Sco::new("a", "handout.html");
    asset.asset = true;
    let page = Page::load(&bench.server.launch(asset).unwrap());
    page.send(json!([closing(1)]));
    assert_eq!(bench.closing(&page), (false, vec![]));
}

#[test]
fn a_new_attempt_starts_over_once() {
    let bench = Bench::new();
    let sco = || Sco::new("a", "index.html");
    let run = |page: &Page| {
        page.send(json!([
            call(1, "LMSInitialize", json!({})),
            call(
                2,
                "LMSSetValue",
                json!({ "cmi.core.lesson_status": "completed" })
            ),
            call(3, "LMSFinish", json!({})),
        ]));
    };
    run(&bench.open("a"));
    let url = bench.server.launch_new_attempt(sco()).unwrap();
    let second = Page::load(&url);
    assert_eq!(second.value("cmi.core.lesson_status"), "not attempted");
    run(&second);
    // Reloading the page continues attempt 2 instead of starting a third.
    assert_eq!(
        Page::load(&url).value("cmi.core.lesson_status"),
        "completed"
    );
    let attempts: Vec<_> = bench
        .server
        .log()
        .into_iter()
        .filter(|entry| matches!(entry.record, Record::Launched { .. }))
        .map(|entry| entry.attempt)
        .collect();
    assert_eq!(attempts, [1, 2, 2]);
}

#[test]
fn repeated_and_reordered_messages_are_logged_once_in_order() {
    let bench = Bench::new();
    let page = bench.open("a");
    page.send(json!([call(1, "LMSInitialize", json!({}))]));
    page.send(json!([call(3, "LMSFinish", json!({}))]));
    page.send(json!([
        call(1, "LMSInitialize", json!({})),
        call(2, "LMSCommit", json!({})),
    ]));
    assert_eq!(bench.calls(), ["LMSInitialize", "LMSCommit", "LMSFinish"]);
}

#[test]
fn a_finish_sent_while_the_page_unloads_counts() {
    let bench = Bench::new();
    let page = bench.open("a");
    page.send(json!([call(1, "LMSInitialize", json!({})), closing(2)]));
    std::thread::sleep(Duration::from_millis(50));
    page.send(json!([call(3, "LMSFinish", json!({}))]));
    assert_eq!(bench.closing(&page), (true, vec![]));
}

#[test]
fn lost_and_late_calls_are_reported() {
    let bench = Bench::new();
    let page = bench.open("a");
    page.send(json!([call(1, "LMSInitialize", json!({})), closing(2)]));
    page.send(json!([call(4, "LMSFinish", json!({}))]));
    assert_eq!(
        bench.closing(&page),
        (true, vec!["calls-missing".to_string()])
    );

    page.send(json!([call(
        3,
        "LMSSetValue",
        json!({ "cmi.suspend_data": "late" })
    )]));
    page.send(json!([call(
        5,
        "LMSSetValue",
        json!({ "cmi.suspend_data": "late" })
    )]));
    let Some(Record::Call(late)) = bench.server.log().pop().map(|entry| entry.record) else {
        panic!("the late call is not in the log");
    };
    assert_eq!(late.warnings[0].code, "call-after-close");
    assert_eq!(bench.open("a").value("cmi.suspend_data"), "");
}

#[test]
fn tells_the_window_about_changes() {
    let bench = Bench::new();
    let updates = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&updates);
    bench.server.on_update(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    let page = bench.open("a");
    page.send(json!([call(1, "LMSInitialize", json!({}))]));
    assert_eq!(updates.load(Ordering::SeqCst), 2);
    assert_eq!(bench.server.log_from(1).len(), 1);
    assert!(bench.server.log_from(99).is_empty());
}
