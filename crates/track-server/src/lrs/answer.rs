//! Answers requests to the record store as xAPI 1.0.3 describes
//! (xAPI-Communication.md in the published specification).

use serde_json::{json, Value};

use super::request::{is_sha2_of, parse_multipart, Part, Refusal, Request, Response};
use super::statement::{self, is_iri, is_uuid};
use super::store::{
    agent_key, id_of, is_same, one_language, only_ids, tidy, Document, Owner, Query, Shelf, Source,
};
use super::{time, uuid, Kind, State};
use crate::log::Warning;

type Answer = Result<Response, Refusal>;

/// What the call log says about a request, besides its answer.
#[derive(Default)]
pub struct Remarks {
    pub arguments: Vec<String>,
    pub warnings: Vec<Warning>,
    pub notes: Vec<String>,
}

pub const LAUNCH_DATA: &str = "LMS.LaunchData";
pub const PREFERENCES: &str = "cmi5LearnerPreferences";

impl State {
    /// Answers a request that comes from the launch at `at`.
    pub fn answer(&mut self, at: usize, request: &Request, remarks: &mut Remarks) -> Answer {
        let reading = matches!(request.method.as_str(), "GET" | "HEAD");
        match (request.resource.as_str(), request.method.as_str()) {
            ("statements", "PUT" | "POST") => self.receive_statements(at, request, remarks),
            ("statements", _) if reading => self.send_statements(request, remarks),
            ("activities/state", "PUT" | "POST" | "DELETE" | "GET" | "HEAD") => {
                self.documents(at, Shelf::State, request, remarks)
            }
            ("activities/profile", "PUT" | "POST" | "DELETE" | "GET" | "HEAD") => {
                self.documents(at, Shelf::ActivityProfile, request, remarks)
            }
            ("agents/profile", "PUT" | "POST" | "DELETE" | "GET" | "HEAD") => {
                self.documents(at, Shelf::AgentProfile, request, remarks)
            }
            ("activities", _) if reading => {
                only_parameters(request, &["activityId"])?;
                let id = required(request, "activityId")?;
                remarks.arguments.push(format!("activityId={id}"));
                Ok(Response::json(&self.store.activity(id)))
            }
            ("agents", _) if reading => {
                only_parameters(request, &["agent"])?;
                let agent = agent(required(request, "agent")?)?;
                remarks.arguments.push(format!("agent={agent}"));
                Ok(Response::json(&person(&agent)))
            }
            (
                "statements" | "activities" | "activities/state" | "activities/profile" | "agents"
                | "agents/profile" | "about",
                method,
            ) => Err(Refusal::new(
                405,
                "request-invalid",
                format!("{method} is not possible here."),
            )),
            (other, _) => Err(Refusal::new(
                404,
                "request-invalid",
                format!("xAPI has no resource called \"{other}\"."),
            )),
        }
    }

    // Statements

    fn receive_statements(
        &mut self,
        at: usize,
        request: &Request,
        remarks: &mut Remarks,
    ) -> Answer {
        let is_put = request.method == "PUT";
        only_parameters(request, if is_put { &["statementId"] } else { &[] })?;
        let (body, parts) = statement_body(request)?;
        let sent: Value = serde_json::from_slice(&body)
            .map_err(|error| Refusal::invalid(format!("The body is not valid JSON: {error}.")))?;
        let mut statements = match sent {
            Value::Array(list) if !is_put => list,
            single => vec![single],
        };
        remarks.arguments.extend(statements.iter().map(summary));
        if is_put {
            let id = required(request, "statementId")?;
            if !is_uuid(id) {
                return Err(Refusal::invalid("statementId must be a UUID."));
            }
            let inside = id_of(&statements[0]);
            if inside.is_some_and(|inside| inside != id.to_lowercase()) {
                return Err(Refusal::invalid(
                    "The statement's id differs from statementId in the address.",
                ));
            }
            if let Some(properties) = statements[0].as_object_mut() {
                properties.insert("id".into(), id.into());
            }
        }

        let checked = self.check_statements(at, &statements, &parts);
        let new = match checked {
            Ok(new) => new,
            Err((problems, refusal)) => {
                let launch = self.launches[at].number;
                for (statement, problems) in statements.into_iter().zip(problems) {
                    self.store
                        .add(launch, Source::Course, false, problems, statement);
                }
                return Err(refusal);
            }
        };
        for part in parts {
            let hash = part.headers.get("x-experience-api-hash");
            let kind = part.headers.get("content-type");
            if let Some(hash) = hash {
                let kind = kind.map_or("application/octet-stream", String::as_str);
                self.store
                    .attachments
                    .insert(hash.to_lowercase(), (kind.into(), part.body));
            }
        }
        let mut ids = Vec::new();
        for (mut statement, advice) in statements.into_iter().zip(new) {
            let id = id_of(&statement).unwrap_or_else(uuid);
            if let Some(properties) = statement.as_object_mut() {
                properties.entry("id").or_insert_with(|| id.clone().into());
            }
            ids.push(statement["id"].clone());
            let Some(advice) = advice else {
                remarks
                    .notes
                    .push("This statement was already stored, so nothing changed.".into());
                continue;
            };
            remarks.warnings.extend(advice.clone());
            self.keep(at, statement, advice, remarks);
        }
        Ok(if is_put {
            Response::empty()
        } else {
            Response::json(&ids.into())
        })
    }

    /// Checks a batch before anything in it is stored. Returns the advice for
    /// each statement, or `None` for one that the store already has. If one is
    /// refused, all are: then it returns the problems of each, and the refusal.
    #[allow(clippy::type_complexity)]
    fn check_statements(
        &mut self,
        at: usize,
        statements: &[Value],
        parts: &[Part],
    ) -> Result<Vec<Option<Vec<Warning>>>, (Vec<Vec<Warning>>, Refusal)> {
        let mut status = 400;
        let mut problems: Vec<Vec<Warning>> = statements
            .iter()
            .map(|statement| structure_problems(statement, parts))
            .collect();
        let well_formed = problems.iter().all(Vec::is_empty);

        let mut results = vec![Some(Vec::new()); statements.len()];
        if well_formed {
            let mut seen = Vec::new();
            for (index, statement) in statements.iter().enumerate() {
                let Some(id) = id_of(statement) else {
                    continue;
                };
                if seen.contains(&id) {
                    problems[index].push(Warning::new(
                        "statement-invalid",
                        "Two statements in this request have the same id.",
                    ));
                }
                match self.store.get(&id) {
                    Some(stored) if is_same(stored, &tidied(statement)) => results[index] = None,
                    Some(_) => {
                        status = 409;
                        problems[index].push(Warning::new(
                            "statement-conflict",
                            "Another statement with this id is already stored. Each needs its own.",
                        ));
                    }
                    None => {}
                }
                seen.push(id);
            }
        }
        if well_formed && self.kind() == Kind::Cmi5 && problems.iter().all(Vec::is_empty) {
            status = 403;
            self.check_cmi5(at, statements, &mut results, &mut problems);
        }
        if problems.iter().all(Vec::is_empty) {
            return Ok(results);
        }
        let warnings: Vec<Warning> = problems.iter().flatten().cloned().collect();
        let refusal = Refusal {
            status,
            message: warnings
                .iter()
                .map(|warning| warning.message.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            warnings,
        };
        for problems in problems.iter_mut().filter(|problems| problems.is_empty()) {
            problems.push(Warning::new(
                "refused-with-batch",
                "This statement was sent together with one that was refused.",
            ));
        }
        Err((problems, refusal))
    }

    fn check_cmi5(
        &mut self,
        at: usize,
        statements: &[Value],
        results: &mut [Option<Vec<Warning>>],
        problems: &mut [Vec<Warning>],
    ) {
        // cmi5 goes by the time of each statement, not by its place in a batch.
        let mut order: Vec<usize> = (0..statements.len()).collect();
        let moment = |index: &usize| {
            let text = statements[*index]["timestamp"].as_str();
            text.and_then(time::timestamp).map(|time| time.millis)
        };
        order.sort_by_key(moment);

        let mut session = self.launches[at].session.clone();
        for index in order {
            if results[index].is_none() {
                continue;
            }
            let statement = &statements[index];
            let verdict = self.check_cmi5_rules(at, &session, statement);
            if verdict.refusals.is_empty() {
                session.note(statement);
            }
            problems[index] = verdict.refusals;
            results[index] = Some(verdict.advice);
            session.tried(statement);
        }
        let launch = &mut self.launches[at].session;
        launch.tried_to_initialize = session.tried_to_initialize;
        launch.tried_to_terminate = session.tried_to_terminate;
    }

    fn send_statements(&mut self, request: &Request, remarks: &mut Remarks) -> Answer {
        only_parameters(
            request,
            &[
                "statementId",
                "voidedStatementId",
                "agent",
                "verb",
                "activity",
                "registration",
                "related_activities",
                "related_agents",
                "since",
                "until",
                "limit",
                "format",
                "attachments",
                "ascending",
                FROM,
            ],
        )?;
        remarks.arguments.extend(
            request
                .query
                .iter()
                .map(|(name, value)| format!("{name}={value}")),
        );
        let get = |name: &str| request.query.get(name);
        let with_attachments = boolean(request, "attachments")?;
        let format = get("format").map_or("exact", String::as_str);
        if !matches!(format, "exact" | "ids" | "canonical") {
            return Err(Refusal::invalid("format must be ids, exact or canonical."));
        }
        let languages: Vec<String> = request
            .header("accept-language")
            .split(',')
            .filter_map(|tag| tag.split(';').next())
            .map(|tag| tag.trim().to_string())
            .filter(|tag| !tag.is_empty())
            .collect();
        let formatted = |statement: &Value| match format {
            "ids" => only_ids(statement),
            "canonical" => {
                let mut statement = statement.clone();
                one_language(&mut statement, &languages);
                statement
            }
            _ => statement.clone(),
        };

        let single = [("statementId", false), ("voidedStatementId", true)]
            .into_iter()
            .find_map(|(name, voided)| Some((get(name)?, voided)));
        let (result, statements) = if let Some((id, voided)) = single {
            let others = request
                .query
                .keys()
                .filter(|name| !matches!(name.as_str(), "attachments" | "format"));
            if others.count() > 1 {
                return Err(Refusal::invalid(
                    "A request for one statement can't have filters.",
                ));
            }
            if !is_uuid(id) {
                return Err(Refusal::invalid("The statement's id must be a UUID."));
            }
            let found = self
                .store
                .get(id)
                .filter(|_| self.store.is_voided(id) == voided);
            let Some(found) = found else {
                remarks.notes.push("There is no such statement.".into());
                return Ok(self.consistent(not_found()));
            };
            (formatted(found), vec![found.clone()])
        } else {
            let query = query(request)?;
            let (found, next) = self.store.find(&query);
            remarks.notes.push(match found.len() {
                1 => "1 statement was sent.".into(),
                count => format!("{count} statements were sent."),
            });
            let mut result = json!({
                "statements": found.iter().map(|found| formatted(found)).collect::<Vec<_>>(),
                "more": "",
            });
            if let Some(next) = next {
                let mut address = format!("{}statements?{FROM}={next}", self.endpoint_path());
                for (name, value) in request.query.iter().filter(|(name, _)| *name != FROM) {
                    address += &format!("&{name}={}", super::encode(value));
                }
                result["more"] = address.into();
            }
            (result, found.into_iter().cloned().collect())
        };
        let response = if with_attachments {
            self.with_attachments(&result, &statements)
        } else {
            Response::json(&result)
        };
        Ok(self.consistent(response))
    }

    fn consistent(&self, mut response: Response) -> Response {
        response
            .headers
            .push(("x-experience-api-consistent-through", super::now()));
        response
    }

    fn with_attachments(&self, result: &Value, statements: &[Value]) -> Response {
        let boundary = format!("track-{}", uuid());
        let mut body =
            format!("--{boundary}\r\nContent-Type: application/json\r\n\r\n{result}\r\n")
                .into_bytes();
        let mut sent = Vec::new();
        for attachment in statements
            .iter()
            .flat_map(|statement| statement["attachments"].as_array().into_iter().flatten())
        {
            let sum = attachment["sha2"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase();
            if sent.contains(&sum) {
                continue;
            }
            if let Some((kind, data)) = self.store.attachments.get(&sum) {
                body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Type: {kind}\r\nContent-Transfer-Encoding: \
                         binary\r\nX-Experience-API-Hash: {sum}\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(data);
                body.extend_from_slice(b"\r\n");
                sent.push(sum);
            }
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        Response::with_body(&format!("multipart/mixed; boundary={boundary}"), body)
    }

    // Documents

    fn documents(
        &mut self,
        at: usize,
        shelf: Shelf,
        request: &Request,
        remarks: &mut Remarks,
    ) -> Answer {
        let (id_name, allowed): (&str, &[&str]) = match shelf {
            Shelf::State => (
                "stateId",
                &["activityId", "agent", "registration", "stateId", "since"],
            ),
            Shelf::AgentProfile => ("profileId", &["agent", "profileId", "since"]),
            Shelf::ActivityProfile => ("profileId", &["activityId", "profileId", "since"]),
        };
        only_parameters(request, allowed)?;
        let id = request.query.get(id_name);
        if let Some(id) = id {
            remarks.arguments.push(format!("{id_name}={id}"));
        }
        let owner = owner(shelf, request)?;
        let reading = matches!(request.method.as_str(), "GET" | "HEAD");

        let Some(id) = id else {
            return match request.method.as_str() {
                "GET" | "HEAD" => {
                    let since = moment(request, "since")?;
                    let names: Vec<&str> = self
                        .store
                        .documents(&owner)
                        .filter(|(_, document)| since.is_none_or(|since| document.updated > since))
                        .map(|(name, _)| name)
                        .collect();
                    Ok(Response::json(&names.into()))
                }
                "DELETE" if shelf == Shelf::State => {
                    // The LMS's own document is not the course's to delete.
                    let launch_data = self.store.document(&owner, LAUNCH_DATA).cloned();
                    self.store.remove(&owner, None);
                    if let Some(document) = launch_data {
                        self.store.save(&owner, LAUNCH_DATA, document);
                    }
                    Ok(Response::empty())
                }
                _ => Err(Refusal::invalid(format!("The request needs {id_name}."))),
            };
        };
        if request.query.contains_key("since") {
            return Err(Refusal::invalid(format!(
                "since can't be used together with {id_name}."
            )));
        }
        let is_launch_data =
            self.kind() == Kind::Cmi5 && shelf == Shelf::State && id == LAUNCH_DATA;
        if is_launch_data && !reading {
            return Err(Refusal::new(
                403,
                "launch-data-changed",
                "A course must not change or delete LMS.LaunchData.",
            ));
        }
        let current = self.store.document(&owner, id).cloned();
        if reading {
            let Some(document) = current else {
                if is_launch_data {
                    remarks.warnings.push(Warning::new(
                        "launch-data-mismatch",
                        "LMS.LaunchData was asked for with another activityId, agent or \
                         registration than the launch address gives.",
                    ));
                } else {
                    remarks
                        .notes
                        .push("Nothing is saved under this name yet.".into());
                }
                return Ok(not_found());
            };
            let session = &mut self.launches[at].session;
            session.read_launch_data |= is_launch_data;
            session.read_preferences |= shelf == Shelf::AgentProfile && id == PREFERENCES;
            let mut response = Response::with_body(&document.content_type, document.body.clone());
            response.headers.push(("etag", document.etag()));
            return Ok(response);
        }

        check_preconditions(shelf, request, current.as_ref(), remarks)?;
        if request.method == "DELETE" {
            self.store.remove(&owner, Some(id));
            return Ok(Response::empty());
        }
        if let Ok(text) = std::str::from_utf8(&request.body) {
            remarks.arguments.push(text.into());
        }
        let document = saved(request, current)?;
        self.store.save(&owner, id, document);
        Ok(Response::empty())
    }
}

/// Name of the parameter that Track adds to the address of a next page.
const FROM: &str = "track-from";

fn not_found() -> Response {
    Response {
        status: 404,
        ..Response::default()
    }
}

/// Splits a request with statements into its JSON and its attachments.
fn statement_body(request: &Request) -> Result<(Vec<u8>, Vec<Part>), Refusal> {
    match request.content_type().as_str() {
        "application/json" => Ok((request.body.clone(), Vec::new())),
        "multipart/mixed" => {
            let parts = parse_multipart(request.header("content-type"), &request.body);
            let mut parts = parts
                .filter(|parts| !parts.is_empty())
                .ok_or_else(|| Refusal::invalid("The multipart body can't be read."))?;
            let first = parts.remove(0);
            for part in &parts {
                let sum = part.headers.get("x-experience-api-hash");
                if !sum.is_some_and(|sum| is_sha2_of(sum, &part.body)) {
                    return Err(Refusal::invalid(
                        "Each attachment needs an X-Experience-API-Hash header with its SHA-2 sum.",
                    ));
                }
            }
            Ok((first.body, parts))
        }
        other => Err(Refusal::invalid(format!(
            "Statements must be sent as application/json, not \"{other}\"."
        ))),
    }
}

fn structure_problems(statement: &Value, parts: &[Part]) -> Vec<Warning> {
    let mut problems: Vec<Warning> = statement::check(statement)
        .into_iter()
        .map(|problem| {
            let path = match problem.path.as_str() {
                "" => "The statement",
                path => path,
            };
            Warning::new("statement-invalid", format!("{path} {}.", problem.message))
        })
        .collect();
    if problems.is_empty() {
        let attachments = statement["attachments"].as_array().into_iter().flatten();
        for attachment in attachments.filter(|attachment| attachment["fileUrl"].is_null()) {
            let sum = attachment["sha2"].as_str().unwrap_or_default();
            let is_here = parts.iter().any(|part| {
                part.headers
                    .get("x-experience-api-hash")
                    .is_some_and(|hash| hash.eq_ignore_ascii_case(sum))
            });
            if !is_here {
                problems.push(Warning::new(
                    "statement-invalid",
                    "An attachment has no fileUrl and its data was not sent.",
                ));
            }
        }
    }
    problems
}

fn tidied(statement: &Value) -> Value {
    let mut statement = statement.clone();
    tidy(&mut statement);
    statement
}

/// A statement in a few words, for the call log.
fn summary(statement: &Value) -> String {
    let verb = &statement["verb"];
    let shown = verb["display"]
        .as_object()
        .and_then(|texts| texts.values().next())
        .and_then(Value::as_str)
        .or_else(|| verb["id"].as_str()?.rsplit('/').next())
        .unwrap_or("no verb");
    let object = &statement["object"];
    let object = object["id"]
        .as_str()
        .or_else(|| object["objectType"].as_str())
        .unwrap_or("no object");
    format!("{shown} {object}")
}

/// Refuses parameters that xAPI doesn't have. Names are case-sensitive.
fn only_parameters(request: &Request, allowed: &[&str]) -> Result<(), Refusal> {
    match request
        .query
        .keys()
        .find(|name| !allowed.contains(&name.as_str()))
    {
        None => Ok(()),
        Some(name) => Err(Refusal::invalid(format!(
            "\"{name}\" is not a parameter for {} {}.",
            request.method, request.resource
        ))),
    }
}

fn required<'r>(request: &'r Request, name: &str) -> Result<&'r str, Refusal> {
    match request.query.get(name) {
        Some(value) if !value.is_empty() => Ok(value),
        _ => Err(Refusal::invalid(format!("The request needs {name}."))),
    }
}

fn boolean(request: &Request, name: &str) -> Result<bool, Refusal> {
    match request.query.get(name).map(String::as_str) {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err(Refusal::invalid(format!("{name} must be true or false."))),
    }
}

fn moment(request: &Request, name: &str) -> Result<Option<i64>, Refusal> {
    match request.query.get(name) {
        None => Ok(None),
        Some(text) => match time::timestamp(text) {
            Some(time) => Ok(Some(time.millis)),
            None => Err(Refusal::invalid(format!(
                "{name} must be a date and time like 2026-01-31T09:30:00Z."
            ))),
        },
    }
}

fn agent(text: &str) -> Result<Value, Refusal> {
    let agent: Value = serde_json::from_str(text)
        .map_err(|_| Refusal::invalid("agent must be an agent written as JSON."))?;
    match statement::check_agent(&agent).first() {
        None => Ok(agent),
        Some(problem) => Err(Refusal::invalid(format!(
            "{} {}.",
            problem.path, problem.message
        ))),
    }
}

fn address(request: &Request, name: &str) -> Result<Option<String>, Refusal> {
    match request.query.get(name) {
        Some(value) if !is_iri(value) => Err(Refusal::invalid(format!(
            "{name} must be a full address (IRI)."
        ))),
        value => Ok(value.cloned()),
    }
}

fn registration(request: &Request) -> Result<Option<String>, Refusal> {
    match request.query.get("registration") {
        Some(value) if !is_uuid(value) => Err(Refusal::invalid("registration must be a UUID.")),
        value => Ok(value.map(|value| value.to_lowercase())),
    }
}

fn query(request: &Request) -> Result<Query, Refusal> {
    let number = |name: &str| match request.query.get(name).map(|value| value.parse()) {
        None => Ok(0),
        Some(Ok(number)) => Ok(number),
        Some(Err(_)) => Err(Refusal::invalid(format!("{name} must be a whole number."))),
    };
    let agent = match request.query.get("agent") {
        None => None,
        Some(text) => {
            let value: Value = serde_json::from_str(text)
                .map_err(|_| Refusal::invalid("agent must be an agent written as JSON."))?;
            let key = agent_key(&value).ok_or_else(|| {
                Refusal::invalid("agent must have mbox, mbox_sha1sum, openid or account.")
            })?;
            Some(key)
        }
    };
    Ok(Query {
        agent,
        verb: address(request, "verb")?,
        activity: address(request, "activity")?,
        registration: registration(request)?,
        related_activities: boolean(request, "related_activities")?,
        related_agents: boolean(request, "related_agents")?,
        since: moment(request, "since")?,
        until: moment(request, "until")?,
        limit: number("limit")?,
        ascending: boolean(request, "ascending")?,
        from: number(FROM)?,
    })
}

fn owner(shelf: Shelf, request: &Request) -> Result<Owner, Refusal> {
    let activity = if shelf == Shelf::AgentProfile {
        None
    } else {
        required(request, "activityId")?;
        address(request, "activityId")?
    };
    let agent = if shelf == Shelf::ActivityProfile {
        None
    } else {
        agent_key(&agent(required(request, "agent")?)?)
    };
    let registration = match shelf {
        Shelf::State => registration(request)?,
        _ => None,
    };
    Ok(Owner {
        shelf,
        activity,
        agent,
        registration,
    })
}

/// Keeps a course from overwriting a change that it hasn't seen.
fn check_preconditions(
    shelf: Shelf,
    request: &Request,
    current: Option<&Document>,
    remarks: &mut Remarks,
) -> Result<(), Refusal> {
    let (matching, none_matching) = (request.header("if-match"), request.header("if-none-match"));
    let etag = current.map(Document::etag);
    let has = |list: &str| {
        list.split(',').map(str::trim).any(|tag| {
            etag.as_ref()
                .is_some_and(|etag| tag == "*" || tag.trim_matches('"') == etag.trim_matches('"'))
        })
    };
    if (!matching.is_empty() && !has(matching)) || (!none_matching.is_empty() && has(none_matching))
    {
        return Err(Refusal::new(
            412,
            "document-conflict",
            "The document is not in the state that If-Match or If-None-Match asks for.",
        ));
    }
    let is_blind = matching.is_empty() && none_matching.is_empty();
    if shelf != Shelf::State && request.method == "PUT" && is_blind {
        if current.is_some() {
            return Err(Refusal::new(
                409,
                "document-conflict",
                "This document already exists. Read it first, then send its ETag in If-Match.",
            ));
        }
        remarks.warnings.push(Warning::new(
            "precondition-missing",
            "A PUT to a profile needs an If-Match or If-None-Match header. Some stores refuse it \
             without one.",
        ));
    }
    Ok(())
}

/// The document that a PUT or POST leaves behind.
fn saved(request: &Request, current: Option<Document>) -> Result<Document, Refusal> {
    let content_type = match request.header("content-type") {
        "" => "application/octet-stream",
        given => given,
    };
    let is_json = request.content_type() == "application/json";
    let parsed: Option<Value> = serde_json::from_slice(&request.body).ok();
    if is_json && parsed.is_none() {
        return Err(Refusal::invalid(
            "The document is sent as application/json but is not valid JSON.",
        ));
    }
    let mut body = request.body.clone();
    if let ("POST", Some(current)) = (request.method.as_str(), current) {
        let was_json = current
            .content_type
            .to_ascii_lowercase()
            .starts_with("application/json");
        let old = serde_json::from_slice(&current.body).ok();
        match (parsed, old) {
            (Some(Value::Object(new)), Some(Value::Object(mut merged))) if is_json && was_json => {
                merged.extend(new);
                body = Value::Object(merged).to_string().into_bytes();
            }
            _ => {
                return Err(Refusal::invalid(
                    "A POST adds to the saved document, so both must be JSON objects. Use PUT to \
                     replace it.",
                ))
            }
        }
    }
    Ok(Document {
        content_type: content_type.into(),
        body,
        updated: super::now_millis(),
    })
}

/// An agent in the form that the Agents resource returns.
fn person(agent: &Value) -> Value {
    let mut person = json!({ "objectType": "Person" });
    for name in ["name", "mbox", "mbox_sha1sum", "openid", "account"] {
        if !agent[name].is_null() {
            person[name] = json!([agent[name]]);
        }
    }
    person
}
