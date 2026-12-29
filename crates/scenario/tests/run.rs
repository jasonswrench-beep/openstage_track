//! Runs scenarios with a stand-in for the browser view, and reads scenario files.
//! `tests/ui/scenarios.spec.ts` does it with a real course in a real browser.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use openstage_scenario::{
    Host, Lesson, Outcome, Plan, RunResult, Scenario, StepOutcome, profiles, read_scenario, run,
    scenarios,
};
use serde_json::{Value, json};
use track_server::{Activity, Course, Profile, Sco, TrackServer};

/// Plays the part of the stage and of a course that sets a status when it opens,
/// and finishes when it is closed properly.
struct Actor {
    /// Values the course sets and commits, then ones it only sets.
    committed: Value,
    uncommitted: Value,
    stop_at_learner: bool,
    stopped: AtomicBool,
}

fn actor(committed: Value, uncommitted: Value) -> Actor {
    Actor {
        committed,
        uncommitted,
        stop_at_learner: false,
        stopped: AtomicBool::new(false),
    }
}

fn post(url: &str, body: &Value) -> Option<Value> {
    let mut response = ureq::post(url).send_json(body).ok()?;
    response.body_mut().read_json().ok()
}

impl Host for Actor {
    fn show(&self, server: &Arc<TrackServer>) -> Result<(), String> {
        let stage = server.stage_url();
        let (committed, uncommitted) = (self.committed.clone(), self.uncommitted.clone());
        std::thread::spawn(move || {
            let mut answer = Value::Null;
            let mut calls = String::new();
            let call = |seq: u64, function: &str, changes: &Value| {
                json!({ "seq": seq, "kind": "call", "time": "", "function": function,
                    "arguments": [], "returned": "true", "errorCode": "0", "diagnostic": "",
                    "warnings": [], "notes": [], "changes": changes })
            };
            let nothing = json!({});
            while let Some(order) = post(&format!("{stage}/next"), &answer) {
                let command = &order["command"];
                let mut reply = json!({ "kind": "done" });
                match command["kind"].as_str().unwrap() {
                    "open" => {
                        let base = command["url"].as_str().unwrap().replace("player", "");
                        let info = post(&format!("{base}start"), &nothing).unwrap();
                        calls = format!("{base}launches/{}/calls", info["launch"]);
                        let made = json!([
                            call(1, "LMSInitialize", &nothing),
                            call(2, "LMSSetValue", &committed),
                            call(3, "LMSCommit", &nothing),
                            call(4, "LMSSetValue", &uncommitted),
                        ]);
                        ureq::post(&calls).send_json(made).unwrap();
                    }
                    "close" => {
                        let made = json!([call(5, "LMSFinish", &nothing), { "seq": 6, "kind": "closing" }]);
                        ureq::post(&calls).send_json(made).unwrap();
                    }
                    "read" => reply = json!({ "kind": "text", "text": "Page one" }),
                    _ => {}
                }
                answer = json!({ "id": order["id"], "reply": reply });
            }
        });
        Ok(())
    }

    fn learner(&self, _: &str) -> bool {
        self.stopped.store(self.stop_at_learner, Ordering::SeqCst);
        false
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}

fn play(scenario: &Scenario, profile: &Profile, host: &Actor) -> RunResult {
    let folder = tempfile::tempdir().unwrap();
    let plan = Plan {
        root: folder.path(),
        lesson: &Lesson::Sco(Box::new(Sco::new("a", "index.html"))),
        scenario,
        profile,
    };
    run(&plan, host).result
}

fn scenario(steps: Value) -> Result<Scenario, String> {
    read_scenario(&json!({ "id": "a", "name": "A", "steps": steps }).to_string())
}

fn value(element: &str, test: &str, wanted: Value) -> Value {
    let mut fields = json!({ "element": element });
    fields[test] = wanted;
    json!({ "do": "check", "name": element, "that": { "value": fields } })
}

fn outcomes(result: &RunResult) -> Vec<StepOutcome> {
    result.checks().map(|step| step.outcome).collect()
}

#[test]
fn a_crash_loses_what_was_not_committed() {
    let host = actor(
        json!({ "cmi.core.lesson_location": "2" }),
        json!({ "cmi.core.lesson_location": "3" }),
    );
    let steps = |abrupt| {
        json!([
            { "do": "open" },
            value("location", "is", json!("3")),
            { "do": "close", "abrupt": abrupt },
            value("location", "is", json!("3")),
        ])
    };
    let profile = Profile::default();
    let crash = play(&scenario(steps(true)).unwrap(), &profile, &host);
    assert_eq!(outcomes(&crash), [StepOutcome::Pass, StepOutcome::Fail]);
    assert_eq!(crash.data["cmi.core.lesson_location"], "2");
    let codes: Vec<_> = crash.warnings.iter().map(|w| w.code.as_str()).collect();
    // Not "finish-missing", because the scenario itself prevented the finish.
    assert_eq!(codes, ["data-not-committed"]);

    let proper = play(&scenario(steps(false)).unwrap(), &profile, &host);
    assert_eq!(outcomes(&proper), [StepOutcome::Pass, StepOutcome::Pass]);
    assert_eq!(proper.outcome, Outcome::Pass);
}

#[test]
fn numbers_are_compared_as_numbers_and_missing_things_are_skipped() {
    let host = actor(json!({ "cmi.core.score.raw": "100" }), json!({}));
    let steps = json!([
        { "do": "open" },
        value("score", "atLeast", json!(80)),
        value("score", "below", json!(9)),
        value("score", "atLeast", json!("masteryScore")),
        value("progress", "atLeast", json!(1)),
    ]);
    let result = play(&scenario(steps).unwrap(), &Profile::default(), &host);
    use StepOutcome::{Fail, Pass, Skipped};
    assert_eq!(outcomes(&result), [Pass, Fail, Skipped, Skipped]);
    assert_eq!(result.outcome, Outcome::Fail);
}

#[test]
fn a_check_can_depend_on_a_time_limit_in_the_package() {
    let steps = json!([
        { "do": "open" },
        { "do": "check", "name": "x", "otherwise": "warning", "onlyIf": { "packageSets": "timeLimit" },
          "that": { "called": { "function": "getValue", "element": "timeLimit" } } },
    ]);
    let mut scenario = scenario(steps).unwrap();
    scenario.course.time_limit_seconds = Some(10);
    let run_with = |limit: Option<&str>| {
        let folder = tempfile::tempdir().unwrap();
        let mut sco = Sco::new("a", "index.html");
        sco.max_time_allowed = limit.map(Into::into);
        let plan = Plan {
            root: folder.path(),
            lesson: &Lesson::Sco(Box::new(sco)),
            scenario: &scenario,
            profile: &Profile::default(),
        };
        outcomes(&run(&plan, &actor(json!({}), json!({}))).result)
    };
    // The scenario's own limit doesn't count.
    assert_eq!(run_with(None), [StepOutcome::Skipped]);
    assert_eq!(run_with(Some("0000:30:00")), [StepOutcome::Warning]);
}

#[test]
fn a_step_for_a_person_ends_the_run_when_there_is_none() {
    let steps = json!([
        { "do": "open" },
        { "do": "learner", "instructions": "Play" },
        { "do": "check", "name": "x", "that": { "noErrors": true } },
    ]);
    let scenario = scenario(steps).unwrap();
    let mut host = actor(json!({}), json!({}));
    let result = play(&scenario, &Profile::default(), &host);
    assert_eq!(result.outcome, Outcome::Fail);
    assert!(result.problem.unwrap().contains("A person has to play"));
    assert_eq!(result.steps[2].outcome, StepOutcome::Skipped);

    host.stop_at_learner = true;
    let result = play(&scenario, &Profile::default(), &host);
    assert_eq!((result.outcome, result.problem), (Outcome::Stopped, None));
}

#[test]
fn the_built_in_files_are_valid_and_have_their_own_ids() {
    let scenarios = scenarios();
    for scenario in &scenarios {
        let written = serde_json::to_string(scenario).unwrap();
        assert_eq!(read_scenario(&written).unwrap(), *scenario);
    }
    let profiles = profiles();
    assert_eq!(profiles[0], Profile::default());
    for ids in [
        scenarios.iter().map(|s| &s.id).collect::<Vec<_>>(),
        profiles.iter().map(|p| &p.id).collect(),
    ] {
        let unique: std::collections::BTreeSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len());
    }
}

#[test]
fn a_mistake_in_a_file_is_named_with_its_step() {
    let problem = |steps| scenario(steps).unwrap_err();
    let open = || json!({ "do": "open" });
    for (steps, expected) in [
        (json!([]), "at least one step"),
        (
            json!([{ "do": "click", "target": "a" }]),
            "step 1: the course is not open",
        ),
        (
            json!([open(), open()]),
            "step 2: the course is already open",
        ),
        (
            json!([open(), { "do": "clik", "target": "a" }]),
            "step 2: unknown variant `clik`",
        ),
        (
            json!([open(), { "do": "wait", "seconds": -1 }]),
            "step 2: seconds must be",
        ),
        (
            json!([open(), { "do": "wait", "secs": 1 }]),
            "step 2: unknown field `secs`",
        ),
        (
            json!([value("score", "iz", json!(1))]),
            "step 1: unknown field `iz`",
        ),
    ] {
        let problem = problem(steps);
        assert!(problem.contains(expected), "{problem}");
    }
}

#[test]
fn a_lesson_on_another_website_takes_no_clicks() {
    let lesson = |launch: &str| Lesson::Activity {
        course: Arc::new(Course {
            activities: vec![Activity {
                launch: launch.into(),
                ..Activity::default()
            }],
            ..Course::default()
        }),
        at: 0,
    };
    let scenario = |step: Value| {
        let steps = json!([{ "do": "open" }, step, { "do": "close" }]);
        let file = json!({ "id": "test", "name": "Test", "steps": steps });
        read_scenario(&file.to_string()).unwrap()
    };
    let click = json!({ "do": "click", "target": "#next" });
    let played = json!({ "do": "learner", "instructions": "Play", "actions": [click] });
    let outside = lesson("https://example.com/");
    for step in [&click, &played] {
        assert!(outside.refuses(&scenario(step.clone())).is_some());
        let inside = lesson("index.html");
        assert_eq!(inside.refuses(&scenario(step.clone())), None);
    }
    let wait = json!({ "do": "wait", "seconds": 1 });
    let person = json!({ "do": "learner", "instructions": "Play" });
    for step in [wait, person] {
        assert_eq!(outside.refuses(&scenario(step)), None);
    }
}
