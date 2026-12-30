//! Plays cmi5 and xAPI courses over HTTP: the launch, the token, the rules for
//! statements, and what the log and the statement list say about them.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tempfile::TempDir;
use track_server::{
    Activity, Block, Course, Kind, LessonMode, MoveOn, Record, Settings, Source, StatementEntry,
    TrackServer,
};

const CMI5: &str = "https://w3id.org/xapi/cmi5/context/categories/cmi5";
const MOVE_ON: &str = "https://w3id.org/xapi/cmi5/context/categories/moveon";
const MASTERY: &str = "https://w3id.org/xapi/cmi5/context/extensions/masteryscore";
const ADL: &str = "http://adlnet.gov/expapi/verbs/";

struct Bench {
    server: TrackServer,
    course: Arc<Course>,
    agent: ureq::Agent,
    _files: TempDir,
}

/// An open course, with what it learned from its launch address.
struct Play<'b> {
    bench: &'b Bench,
    launch: u64,
    url: String,
    parameters: BTreeMap<String, String>,
    token: String,
    template: Value,
    clock: std::cell::Cell<u32>,
}

struct Answer {
    status: u16,
    headers: BTreeMap<String, String>,
    text: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("not JSON: {}", self.text))
    }
}

fn course(kind: Kind) -> Course {
    let activity = |id: &str, move_on, blocks: &[usize]| Activity {
        id: format!("https://example.com/{id}"),
        title: id.to_string(),
        launch: "index.html?lang=en#top".into(),
        move_on,
        blocks: blocks.to_vec(),
        ..Activity::default()
    };
    Course {
        kind,
        id: "https://example.com/course".into(),
        title: "Course".into(),
        activities: vec![
            Activity {
                mastery_score: Some(0.8),
                launch_parameters: Some("level=2".into()),
                ..activity("one", MoveOn::CompletedAndPassed, &[0, 1])
            },
            activity("two", MoveOn::NotApplicable, &[0]),
        ],
        blocks: ["outer", "inner"]
            .map(|title| Block {
                id: format!("https://example.com/{title}"),
                title: title.into(),
            })
            .to_vec(),
    }
}

impl Bench {
    fn new(kind: Kind) -> Self {
        Self::with(kind, Settings::default())
    }

    fn with(kind: Kind, settings: Settings) -> Self {
        let files = tempfile::tempdir().unwrap();
        std::fs::write(files.path().join("index.html"), "<p>course</p>").unwrap();
        let server = TrackServer::start(files.path(), settings).unwrap();
        let config = ureq::Agent::config_builder().http_status_as_error(false);
        #[cfg(feature = "https")]
        let config = {
            use ureq::tls::{Certificate, RootCerts, TlsConfig};
            let own = Certificate::from_der(track_server::own_certificate().unwrap());
            let roots = RootCerts::from(vec![own]);
            config.tls_config(TlsConfig::builder().root_certs(roots).build())
        };
        Self {
            server,
            course: Arc::new(course(kind)),
            agent: config.build().into(),
            _files: files,
        }
    }

    fn send(&self, method: &str, url: &str, headers: &[(&str, &str)], body: &str) -> Answer {
        let mut request = ureq::http::Request::builder().method(method).uri(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut response = self
            .agent
            .run(request.body(body.to_string()).unwrap())
            .unwrap();
        Answer {
            status: response.status().as_u16(),
            headers: response
                .headers()
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_str().unwrap().to_string()))
                .collect(),
            text: response.body_mut().read_to_string().unwrap(),
        }
    }

    /// Launches an activity as the player page does.
    fn launch(&self, activity: usize, start_over: bool) -> Play<'_> {
        let page = self
            .server
            .launch_activity(&self.course, activity, start_over)
            .unwrap();
        let info = self
            .send("POST", &format!("{page}/start"), &[], "{}")
            .json();
        let url = info["courseUrl"].as_str().unwrap().to_string();
        let query = url.split_once('?').unwrap().1.split_once('#').unwrap().0;
        let parameters = query
            .split('&')
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap();
                let value = percent_encoding::percent_decode_str(value);
                (name.to_string(), value.decode_utf8().unwrap().to_string())
            })
            .collect();
        Play {
            bench: self,
            launch: info["launch"].as_u64().unwrap(),
            url,
            parameters,
            token: String::new(),
            template: Value::Null,
            clock: 0.into(),
        }
    }

    /// Launches a cmi5 activity and does what every cmi5 course must do first.
    fn open(&self, activity: usize, start_over: bool) -> Play<'_> {
        let mut play = self.launch(activity, start_over);
        let token = self.send("POST", &play.parameters["fetch"], &[], "");
        play.token = format!("Basic {}", token.json()["auth-token"].as_str().unwrap());
        let data = play.request("GET", &play.state("LMS.LaunchData"), "");
        assert_eq!(data.status, 200);
        play.template = data.json()["contextTemplate"].clone();
        let agent = percent(&play.parameters["actor"]);
        let preferences = format!("agents/profile?profileId=cmi5LearnerPreferences&agent={agent}");
        assert_eq!(play.request("GET", &preferences, "").status, 200);
        play
    }

    /// Codes of every warning in the log, in order.
    fn warnings(&self) -> Vec<String> {
        let mut codes = Vec::new();
        for entry in self.server.log() {
            match entry.record {
                Record::Navigation { .. } => unreachable!("only SCORM 2004 has it"),
                Record::Call(call) => codes.extend(call.warnings),
                Record::Closed { warnings, .. } => codes.extend(warnings),
                Record::Launched { .. } => {}
            }
        }
        codes.into_iter().map(|warning| warning.code).collect()
    }

    /// Verbs of the statements that Track itself wrote, with their objects.
    fn written_by_track(&self) -> Vec<String> {
        let own = |entry: &StatementEntry| entry.source == Source::Track;
        let entries = self.server.statements_from(0);
        entries
            .iter()
            .filter(|entry| own(entry))
            .map(|entry| {
                let last = |value: &Value| {
                    value
                        .as_str()
                        .unwrap()
                        .rsplit('/')
                        .next()
                        .unwrap()
                        .to_string()
                };
                let statement = &entry.statement;
                let object = &statement["object"]["id"];
                format!("{} {}", last(&statement["verb"]["id"]), last(object))
            })
            .collect()
    }

    fn value(&self, name: &str) -> String {
        let values = self.server.data().values;
        values.get(name).cloned().unwrap_or_default()
    }
}

fn percent(text: &str) -> String {
    percent_encoding::utf8_percent_encode(text, percent_encoding::NON_ALPHANUMERIC).to_string()
}

fn uuid(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

impl Play<'_> {
    fn request(&self, method: &str, resource: &str, body: &str) -> Answer {
        self.request_with(method, resource, body, &[])
    }

    fn request_with(
        &self,
        method: &str,
        resource: &str,
        body: &str,
        more: &[(&str, &str)],
    ) -> Answer {
        let url = format!("{}{resource}", self.parameters["endpoint"]);
        let mut headers = vec![
            ("Authorization", self.token.as_str()),
            ("X-Experience-API-Version", "1.0.3"),
        ];
        headers.extend(more);
        if !more.iter().any(|(name, _)| *name == "Content-Type") {
            headers.push(("Content-Type", "application/json"));
        }
        self.bench.send(method, &url, &headers, body)
    }

    fn state(&self, id: &str) -> String {
        let activity = self.parameters.get("activityId");
        let activity = activity.unwrap_or_else(|| &self.parameters["activity_id"]);
        format!(
            "activities/state?stateId={id}&activityId={}&agent={}&registration={}",
            percent(activity),
            percent(&self.parameters["actor"]),
            self.parameters["registration"],
        )
    }

    /// A correct statement with one of cmi5's verbs.
    fn statement(&self, verb: &str) -> Value {
        let second = self.clock.get();
        self.clock.set(second + 1);
        let mut context = self.template.clone();
        context["registration"] = json!(self.parameters["registration"]);
        let mut result = json!({ "duration": "PT1M" });
        let mut categories = vec![json!({ "id": CMI5 })];
        match verb {
            "initialized" => result = Value::Null,
            "completed" => result["completion"] = json!(true),
            "passed" | "failed" => {
                result["success"] = json!(verb == "passed");
                let scaled = if verb == "passed" { 0.9 } else { 0.5 };
                result["score"] = json!({ "scaled": scaled });
                context["extensions"][MASTERY] = json!(0.8);
            }
            _ => {}
        }
        if matches!(verb, "completed" | "passed" | "failed") {
            categories.push(json!({ "id": MOVE_ON }));
        }
        context["contextActivities"]["category"] = categories.into();
        let actor: Value = serde_json::from_str(&self.parameters["actor"]).unwrap();
        let mut statement = json!({
            "id": uuid(self.launch as usize * 1000 + second as usize),
            "actor": actor,
            "verb": { "id": format!("{ADL}{verb}") },
            "object": { "objectType": "Activity", "id": self.parameters["activityId"] },
            "context": context,
            "timestamp": format!("2026-01-01T00:00:{second:02}.000Z"),
        });
        if !result.is_null() {
            statement["result"] = result;
        }
        statement
    }

    fn post(&self, statement: &Value) -> Answer {
        self.request("POST", "statements", &statement.to_string())
    }

    fn say(&self, verb: &str) {
        let answer = self.post(&self.statement(verb));
        assert_eq!(answer.status, 200, "{verb}: {}", answer.text);
    }

    /// Closes the course and waits until the launch has ended.
    fn close(&self) -> bool {
        let page = self.parameters["endpoint"].replace("xapi/", "activity/");
        let url = format!("{page}launches/{}/closing", self.launch);
        assert_eq!(self.bench.send("POST", &url, &[], "{}").status, 204);
        let start = Instant::now();
        loop {
            for entry in self.bench.server.log() {
                if let Record::Closed { finished, .. } = entry.record {
                    if entry.launch as u64 == self.launch {
                        return finished;
                    }
                }
            }
            assert!(start.elapsed() < Duration::from_secs(5), "never closed");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn a_cmi5_course_plays_without_warnings_until_it_is_satisfied() {
    let bench = Bench::new(Kind::Cmi5);
    let play = bench.open(0, false);
    assert!(play.url.contains("/course/index.html?lang=en&endpoint="));
    assert!(play.url.ends_with("#top"));
    let names: Vec<&str> = play.parameters.keys().map(String::as_str).collect();
    let wanted = [
        "activityId",
        "actor",
        "endpoint",
        "fetch",
        "lang",
        "registration",
    ];
    assert_eq!(names, wanted);

    for verb in ["initialized", "completed", "passed", "terminated"] {
        play.say(verb);
    }
    assert!(play.close());
    assert_eq!(bench.warnings(), [""; 0]);
    let wanted = [
        "launched 1",
        "satisfied 2",
        "satisfied 1",
        "satisfied course",
    ];
    assert_eq!(bench.written_by_track(), wanted);
    assert_eq!(bench.value("cmi5.score.scaled"), "0.9");
    assert_eq!(bench.value("cmi5.satisfied"), "true");
    assert_eq!(bench.value("cmi5.course.satisfied"), "true");

    let calls = bench
        .server
        .log()
        .into_iter()
        .filter_map(|entry| match entry.record {
            Record::Call(call) => Some(call),
            _ => None,
        });
    let passed = calls
        .into_iter()
        .find(|call| call.changes.contains_key("cmi5.passed"))
        .unwrap();
    assert_eq!(passed.function, "POST statements");
    assert_eq!(passed.error_code, "0");
    assert_eq!(passed.changes["cmi5.satisfied"], "true");
}

#[test]
fn launch_data_describes_the_launch() {
    let settings = Settings {
        lesson_mode: LessonMode::Review,
        ..Settings::default()
    };
    let bench = Bench::with(Kind::Cmi5, settings);
    let play = bench.open(0, false);
    let data = play
        .request("GET", &play.state("LMS.LaunchData"), "")
        .json();
    assert_eq!(data["launchMode"], "Review");
    assert_eq!(data["moveOn"], "CompletedAndPassed");
    assert_eq!(data["masteryScore"], 0.8);
    assert_eq!(data["launchParameters"], "level=2");
    let back = bench.send("GET", data["returnURL"].as_str().unwrap(), &[], "");
    assert_eq!(back.status, 200);

    play.say("initialized");
    assert_eq!(play.post(&play.statement("completed")).status, 403);
    assert_eq!(bench.warnings(), ["launch-mode-ignored"]);
    let change = play.request("PUT", &play.state("LMS.LaunchData"), "{}");
    assert_eq!(change.status, 403);
}

#[test]
fn the_token_works_once_and_only_for_its_launch() {
    let bench = Bench::new(Kind::Cmi5);
    let mut play = bench.launch(0, false);
    let fetch = play.parameters["fetch"].clone();
    assert_eq!(bench.send("GET", &fetch, &[], "").status, 405);
    let first = bench.send("POST", &fetch, &[], "").json();
    let second = bench.send("POST", &fetch, &[], "");
    assert_eq!(
        (second.status, &second.json()["error-code"]),
        (200, &json!("1"))
    );

    play.token = first["auth-token"].as_str().unwrap().into();
    assert_eq!(
        play.request("GET", "statements", "").status,
        401,
        "no Basic"
    );
    play.token = "Basic d3Jvbmc6d3Jvbmc=".into();
    assert_eq!(play.request("GET", "statements", "").status, 401);
    play.token = String::new();
    assert_eq!(play.request("GET", "statements", "").status, 401);
    play.token = format!("Basic {}", first["auth-token"].as_str().unwrap());
    let answer = play.request("GET", "statements", "");
    assert_eq!(answer.status, 200);
    assert_eq!(answer.headers["x-experience-api-version"], "1.0.3");
    play.close();
    assert_eq!(play.request("GET", "statements", "").status, 403);

    let again = bench.open(0, false);
    assert_ne!(again.token, play.token);
    assert_eq!(
        bench.warnings()[..5],
        [
            "fetch-not-post",
            "token-fetched-twice",
            "authorization-wrong",
            "authorization-wrong",
            "authorization-wrong"
        ]
    );
}

#[test]
fn each_broken_rule_is_refused_with_its_own_code() {
    type Change = fn(&mut Value);
    let cases: [(&str, &str, Change); 17] = [
        ("completed", "statement-id-missing", |s| {
            s.as_object_mut().unwrap().remove("id");
        }),
        ("completed", "timestamp-missing", |s| {
            s.as_object_mut().unwrap().remove("timestamp");
        }),
        ("completed", "timestamp-not-utc", |s| {
            s["timestamp"] = json!("2026-01-01T09:00:00+01:00")
        }),
        ("completed", "actor-wrong", |s| {
            s["actor"] = json!({ "mbox": "mailto:someone@example.com" })
        }),
        ("completed", "registration-wrong", |s| {
            s["context"]["registration"] = json!(uuid(7))
        }),
        ("completed", "session-id-wrong", |s| {
            s["context"]["extensions"] =
                json!({ "https://w3id.org/xapi/cmi5/context/extensions/sessionid": "x" })
        }),
        ("completed", "context-template-missing", |s| {
            let context = s["context"].as_object_mut().unwrap();
            context.remove("extensions");
            let lists = context["contextActivities"].as_object_mut().unwrap();
            lists.remove("grouping");
        }),
        ("completed", "object-wrong", |s| {
            s["object"]["id"] = json!("https://example.com/one")
        }),
        ("completed", "completion-wrong", |s| {
            s["result"].as_object_mut().unwrap().remove("completion");
        }),
        ("completed", "score-not-allowed", |s| {
            s["result"]["score"] = json!({ "scaled": 1 })
        }),
        ("completed", "duration-missing", |s| {
            s["result"].as_object_mut().unwrap().remove("duration");
        }),
        ("completed", "moveon-category-wrong", |s| {
            s["context"]["contextActivities"]["category"] = json!([{ "id": CMI5 }])
        }),
        ("passed", "success-wrong", |s| {
            s["result"]["success"] = json!(false)
        }),
        ("passed", "score-against-mastery", |s| {
            s["result"]["score"] = json!({ "scaled": 0.7 })
        }),
        ("passed", "mastery-score-missing", |s| {
            let extensions = s["context"]["extensions"].as_object_mut().unwrap();
            extensions.remove(MASTERY);
        }),
        ("completed", "verb-not-allowed", |s| {
            s["verb"]["id"] = json!("https://w3id.org/xapi/adl/verbs/satisfied")
        }),
        ("completed", "statement-invalid", |s| {
            s["result"]["completion"] = json!("yes")
        }),
    ];
    let bench = Bench::new(Kind::Cmi5);
    let play = bench.open(0, false);
    play.say("initialized");
    for (verb, code, change) in cases {
        let mut statement = play.statement(verb);
        change(&mut statement);
        let answer = play.post(&statement);
        assert!(matches!(answer.status, 400 | 403), "{code}");
        let last = bench.server.statements_from(0).pop().unwrap();
        let codes: Vec<&str> = last.problems.iter().map(|p| p.code.as_str()).collect();
        assert_eq!((last.accepted, codes), (false, vec![code]));
    }
    // Nothing that was refused counts, so the session can go on.
    for verb in ["completed", "passed", "terminated"] {
        play.say(verb);
    }
}

#[test]
fn the_order_of_statements_is_checked() {
    let bench = Bench::new(Kind::Cmi5);
    let play = bench.open(0, false);
    let refuse = |verb: &str, code: &str| {
        assert_eq!(play.post(&play.statement(verb)).status, 403);
        assert_eq!(bench.warnings().pop().unwrap(), code);
    };
    refuse("completed", "initialized-not-first");
    play.say("initialized");
    refuse("initialized", "verb-repeated");
    play.say("failed");
    refuse("passed", "passed-and-failed");
    play.say("terminated");
    refuse("completed", "statement-after-terminated");
    assert!(play.close());

    // The next session may pass, and then the registration stays passed.
    let play = bench.open(0, false);
    play.say("initialized");
    play.say("passed");
    play.say("terminated");
    let play = bench.open(0, false);
    play.say("initialized");
    assert_eq!(play.post(&play.statement("failed")).status, 403);
    assert_eq!(bench.warnings().pop().unwrap(), "failed-after-passed");

    // A new registration knows nothing about it.
    let play = bench.open(0, true);
    assert_eq!(bench.value("cmi5.passed"), "false");
    play.say("initialized");
    play.say("failed");
}

#[test]
fn a_course_that_only_closes_is_abandoned() {
    let bench = Bench::new(Kind::Cmi5);
    let play = bench.open(1, false);
    play.say("initialized");
    assert!(!play.close());
    assert_eq!(bench.warnings(), ["terminated-missing"]);
    assert_eq!(bench.written_by_track(), ["launched 2", "abandoned 2"]);

    let silent = bench.launch(1, false);
    assert!(!silent.close());
    assert_eq!(bench.warnings().pop().unwrap(), "token-not-fetched");
}

#[test]
fn results_of_an_earlier_visit_are_marked_until_the_lesson_reports_again() {
    let bench = Bench::new(Kind::Cmi5);
    let marked = || bench.server.data().from_earlier_visit;
    let heard = |play: &Play| {
        let page = play.parameters["endpoint"].replace("xapi/", "activity/");
        let answer = bench.send(
            "GET",
            &format!("{page}launches/{}/heard", play.launch),
            &[],
            "",
        );
        (answer.status == 200).then(|| answer.json() == json!(true))
    };
    let silent = bench.launch(0, false);
    assert!(!marked());
    assert_eq!(heard(&silent), Some(false));
    silent.close();
    assert_eq!(heard(&silent), None);

    let first = bench.open(0, false);
    assert_eq!(heard(&first), Some(true));
    for verb in ["initialized", "completed", "terminated"] {
        first.say(verb);
    }
    first.close();
    assert!(!marked());

    // The website can't be reached this time. The LMS still holds the result.
    let failed = bench.launch(0, false);
    assert!(marked());
    failed.close();
    assert!(marked());
    assert_eq!(bench.value("cmi5.completed"), "true");

    // Neither another lesson nor a new attempt has anything from earlier.
    bench.launch(1, false).close();
    assert!(!marked());
    bench.open(0, false).close();
    assert!(!marked());
    bench.launch(0, true);
    assert!(!marked());
}

#[test]
fn a_batch_is_kept_whole_or_not_at_all() {
    let bench = Bench::new(Kind::Cmi5);
    let play = bench.open(0, false);
    let (first, second) = (play.statement("initialized"), play.statement("completed"));
    let mut wrong = second.clone();
    wrong["result"] = json!({ "completion": true });
    assert_eq!(play.post(&json!([first, wrong])).status, 403);
    let entries = bench.server.statements_from(1);
    assert!(entries.iter().all(|entry| !entry.accepted));
    assert_eq!(entries[0].problems[0].code, "refused-with-batch");

    // The order in the batch doesn't matter, only the timestamps.
    let answer = play.post(&json!([second, first]));
    assert_eq!(answer.json(), json!([second["id"], first["id"]]));
    // The same statement again changes nothing, and another one can't take its id.
    assert_eq!(play.post(&first).status, 200);
    let mut other = first.clone();
    other["verb"]["id"] = json!("https://example.com/other");
    assert_eq!(play.post(&other).status, 409);
}

fn open_xapi(bench: &Bench) -> Play<'_> {
    let mut play = bench.launch(0, false);
    play.token = play.parameters["auth"].clone();
    play
}

fn simple(id: usize, verb: &str) -> Value {
    json!({
        "id": uuid(id),
        "actor": { "mbox": "mailto:ann@example.com" },
        "verb": { "id": format!("https://example.com/{verb}") },
        "object": { "id": "https://example.com/one" },
    })
}

#[test]
fn an_xapi_course_plays_and_its_statements_can_be_queried() {
    let bench = Bench::new(Kind::Xapi);
    let play = open_xapi(&bench);
    assert_eq!(play.parameters["activity_id"], "https://example.com/one");
    let list: Vec<Value> = (0..130)
        .map(|n| simple(n, if n % 2 == 0 { "even" } else { "odd" }))
        .collect();
    assert_eq!(play.post(&list.into()).status, 200);

    let page = play.request("GET", "statements?ascending=true", "").json();
    assert_eq!(page["statements"].as_array().unwrap().len(), 100);
    assert_eq!(page["statements"][0]["id"], json!(uuid(0)));
    let endpoint = &play.parameters["endpoint"];
    let more = page["more"].as_str().unwrap();
    let (_, resource) = more.split_once("/xapi/").unwrap();
    assert!(endpoint.ends_with(more.split_once("statements").unwrap().0));
    let rest = play.request("GET", resource, "").json();
    assert_eq!(rest["statements"].as_array().unwrap().len(), 30);
    assert_eq!(rest["more"], "");

    let verb = percent("https://example.com/odd");
    let odd = play.request("GET", &format!("statements?verb={verb}&limit=2"), "");
    let odd = odd.json();
    assert_eq!(odd["statements"][0]["id"], json!(uuid(129)));
    assert_eq!(odd["statements"].as_array().unwrap().len(), 2);
    assert_eq!(play.request("GET", "statements?Verb=x", "").status, 400);

    // Another address syntax for clients that can't send every request.
    let form = format!(
        "statementId={}&Authorization={}&X-Experience-API-Version=1.0.3",
        uuid(3),
        percent(&play.token)
    );
    let url = format!("{endpoint}statements?method=GET");
    let headers = [("Content-Type", "application/x-www-form-urlencoded")];
    let one = bench.send("POST", &url, &headers, &form);
    assert_eq!(one.json()["id"], json!(uuid(3)));

    // A voided statement is gone, except under its own parameter.
    let mut void = simple(500, "x");
    void["verb"]["id"] = json!("http://adlnet.gov/expapi/verbs/voided");
    void["object"] = json!({ "objectType": "StatementRef", "id": uuid(3) });
    assert_eq!(play.post(&void).status, 200);
    let id = uuid(3);
    let gone = play.request("GET", &format!("statements?statementId={id}"), "");
    assert_eq!(gone.status, 404);
    let voided = play.request("GET", &format!("statements?voidedStatementId={id}"), "");
    assert_eq!(voided.status, 200);

    assert!(play.close());
    assert_eq!(bench.warnings(), ["request-invalid"]);
}

#[test]
fn documents_are_saved_merged_and_guarded() {
    let bench = Bench::new(Kind::Xapi);
    let play = open_xapi(&bench);
    let bookmark = play.state("bookmark");
    assert_eq!(play.request("GET", &bookmark, "").status, 404);
    assert_eq!(play.request("PUT", &bookmark, r#"{"page":1}"#).status, 204);
    assert_eq!(play.request("POST", &bookmark, r#"{"seen":2}"#).status, 204);
    let saved = play.request("GET", &bookmark, "");
    assert_eq!(saved.json(), json!({ "page": 1, "seen": 2 }));
    assert_eq!(bench.value("state.bookmark"), saved.text);
    let names = play.request("GET", &bookmark.replace("stateId=bookmark&", ""), "");
    assert_eq!(names.json(), json!(["bookmark"]));
    assert_eq!(play.request("DELETE", &bookmark, "").status, 204);
    assert_eq!(play.request("GET", &bookmark, "").status, 404);

    let activity = percent("https://example.com/one");
    let profile = format!("activities/profile?profileId=p&activityId={activity}");
    let put = |body: &str, headers: &[(&str, &str)]| {
        play.request_with("PUT", &profile, body, headers).status
    };
    assert_eq!(put("{}", &[("If-None-Match", "*")]), 204);
    assert_eq!(put("{}", &[("If-None-Match", "*")]), 412);
    assert_eq!(put("{}", &[]), 409);
    let etag = play.request("GET", &profile, "").headers["etag"].clone();
    assert_eq!(put(r#"{"a":1}"#, &[("If-Match", &etag)]), 204);
    assert_eq!(put("{}", &[("If-Match", &etag)]), 412);
    assert!(play.close());
    assert_eq!(bench.warnings().pop().unwrap(), "statements-missing");
}

#[test]
fn attachments_travel_with_their_statement() {
    let bench = Bench::new(Kind::Xapi);
    let play = open_xapi(&bench);
    let sum = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    let mut statement = simple(1, "attached");
    statement["attachments"] = json!([{
        "usageType": "https://example.com/note", "display": { "en": "Note" },
        "contentType": "text/plain", "length": 5, "sha2": sum,
    }]);
    assert_eq!(play.post(&statement).status, 400, "the data is missing");
    let body = format!(
        "--b\r\nContent-Type: application/json\r\n\r\n{statement}\r\n--b\r\nContent-Type: \
         text/plain\r\nContent-Transfer-Encoding: binary\r\nX-Experience-API-Hash: \
         {sum}\r\n\r\nhello\r\n--b--\r\n"
    );
    let kind = [("Content-Type", "multipart/mixed; boundary=b")];
    assert_eq!(
        play.request_with("POST", "statements", &body, &kind).status,
        200
    );
    let answer = play.request("GET", "statements?attachments=true", "");
    assert!(answer.headers["content-type"].starts_with("multipart/mixed"));
    assert!(answer.text.contains("\r\n\r\nhello\r\n"));
}

#[test]
fn only_the_course_s_own_origin_reaches_the_store() {
    let bench = Bench::new(Kind::Xapi);
    let play = open_xapi(&bench);
    let about = play.request("GET", "about", "").json();
    assert_eq!(about["version"][0], "1.0.3");
    let foreign = [("Origin", "https://example.com")];
    let answer = play.request_with("GET", "about", "", &foreign);
    assert_eq!(answer.status, 403);
    assert!(!answer.headers.contains_key("access-control-allow-origin"));

    let url = format!("{}statements", play.parameters["endpoint"]);
    let old = [
        ("Authorization", &*play.token),
        ("X-Experience-API-Version", "0.95"),
    ];
    assert_eq!(bench.send("GET", &url, &old, "").status, 400);
    assert_eq!(bench.send("GET", &url, &old[..1], "").status, 400);
    assert_eq!(
        bench.warnings(),
        ["version-unsupported", "version-header-missing"]
    );
}

/// Asks for permission, as a browser does before a page from another website
/// may send a request.
fn preflight(bench: &Bench, url: &str, origin: &str) -> Answer {
    let headers = [
        ("Origin", origin),
        ("Access-Control-Request-Method", "PUT"),
        ("Access-Control-Request-Headers", "authorization"),
    ];
    bench.send("OPTIONS", url, &headers, "")
}

#[test]
fn a_lesson_on_another_website_reaches_only_what_it_needs() {
    const SITE: &str = "https://example.com";
    let mut bench = Bench::new(Kind::Cmi5);
    let course = Arc::get_mut(&mut bench.course).unwrap();
    course.activities[0].launch = format!("{SITE}/lesson?lang=en#top");
    let secret = |play: &Play| {
        play.parameters["endpoint"]
            .split('/')
            .nth(3)
            .map(String::from)
    };

    let inside = bench.launch(1, false);
    let store = format!("{}about", inside.parameters["endpoint"]);
    let page = inside.parameters["endpoint"].replace("xapi/", "");
    assert_eq!(preflight(&bench, &store, SITE).status, 403);

    let mut play = bench.launch(0, false);
    assert!(play
        .url
        .starts_with("https://example.com/lesson?lang=en&endpoint="));
    assert!(play.url.ends_with("#top"));
    assert_ne!(secret(&play), secret(&inside));
    let store = format!("{}statements", play.parameters["endpoint"]);
    if cfg!(feature = "https") {
        // A door of its own, and none beside Track's own pages.
        assert!(store.starts_with("https://127.0.0.1:"), "{store}");
        assert!(inside.parameters["endpoint"].starts_with("http://127.0.0.1:"));
        let port = |url: &str| url.split('/').nth(2).unwrap().to_string();
        let beside = store
            .replace("https:", "http:")
            .replace(&port(&store), &port(&page));
        assert_eq!(preflight(&bench, &beside, SITE).status, 403);
        assert_eq!(bench.send("GET", &beside, &[], "").status, 404);
    }
    let asked = preflight(&bench, &store, SITE);
    assert_eq!(asked.status, 204);
    assert_eq!(asked.headers["access-control-allow-origin"], SITE);
    assert_eq!(
        asked.headers["access-control-allow-headers"],
        "authorization"
    );

    // Track's own pages, the package and the address for other lessons stay shut.
    let own = [("Origin", SITE)];
    for path in ["activity", "stage", "course/index.html", "xapi/about"] {
        let answer = bench.send("GET", &format!("{page}{path}"), &own, "");
        assert_eq!(answer.status, 403, "{path}");
        let outside = play.parameters["endpoint"].replace("xapi/", path);
        if path != "xapi/about" {
            assert_eq!(bench.send("GET", &outside, &own, "").status, 404, "{path}");
        }
    }

    // Once the course has fetched its token, no other website gets in.
    let token = bench.send("POST", &play.parameters["fetch"], &own, "");
    assert_eq!(token.headers["access-control-allow-origin"], SITE);
    play.token = format!("Basic {}", token.json()["auth-token"].as_str().unwrap());
    assert_eq!(
        preflight(&bench, &store, "https://evil.example").status,
        403
    );
    let state = play.state("LMS.LaunchData");
    let data = play.request_with("GET", &state, "", &own);
    assert_eq!(data.status, 200);
    assert!(data.headers["access-control-expose-headers"].contains("ETag"));
    let back = data.json()["returnURL"].as_str().unwrap().to_string();
    assert_eq!(bench.send("GET", &back, &[], "").status, 200);
    let foreign = [("Origin", "https://evil.example")];
    assert_eq!(play.request_with("GET", &state, "", &foreign).status, 403);

    // A lesson in the package closes that door again.
    bench.launch(1, false);
    assert_eq!(preflight(&bench, &store, SITE).status, 403);
}
