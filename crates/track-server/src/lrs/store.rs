//! What the record store keeps: statements, their attachments, and documents.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};

use super::time;
use crate::log::Warning;

/// Fewer than a real store would send, so that courses get to follow `more`.
const PAGE: usize = 100;

/// A statement that reached the record store, accepted or not.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatementEntry {
    /// Position in the list, from 0.
    pub index: usize,
    /// The launch it belongs to, as in the call log.
    pub launch: usize,
    /// When it arrived, in UTC.
    pub received: String,
    pub source: Source,
    /// Whether the store kept it.
    pub accepted: bool,
    /// What is wrong with it. An accepted statement can have warnings too.
    pub problems: Vec<Warning>,
    /// As stored, or as sent if it was refused. All text in it may come from
    /// the course, so show it as text and never as HTML.
    pub statement: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Course,
    /// Written by Track as the LMS, such as "launched" and "satisfied".
    Track,
}

#[derive(Default)]
pub struct Store {
    pub entries: Vec<StatementEntry>,
    /// Places of the accepted statements in `entries`.
    by_id: HashMap<String, usize>,
    voided: HashSet<String>,
    /// Content type and data, by SHA-2 sum.
    pub attachments: HashMap<String, (String, Vec<u8>)>,
    documents: BTreeMap<Key, Document>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shelf {
    State,
    AgentProfile,
    ActivityProfile,
}

/// Whose documents they are: the activity, the agent and the registration, as
/// far as the resource has them.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Owner {
    pub shelf: Shelf,
    pub activity: Option<String>,
    pub agent: Option<String>,
    pub registration: Option<String>,
}

type Key = (Owner, String);

#[derive(Clone, Debug)]
pub struct Document {
    pub content_type: String,
    pub body: Vec<u8>,
    pub updated: i64,
}

impl Document {
    pub fn etag(&self) -> String {
        let digest = Sha1::digest(&self.body);
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("\"{hex}\"")
    }
}

impl Store {
    pub fn document(&self, owner: &Owner, id: &str) -> Option<&Document> {
        self.documents.get(&(owner.clone(), id.to_string()))
    }

    pub fn save(&mut self, owner: &Owner, id: &str, document: Document) {
        self.documents
            .insert((owner.clone(), id.to_string()), document);
    }

    pub fn remove(&mut self, owner: &Owner, id: Option<&str>) {
        self.documents
            .retain(|(of, name), _| of != owner || id.is_some_and(|id| id != name));
    }

    /// Documents of one owner, by name.
    pub fn documents(&self, owner: &Owner) -> impl Iterator<Item = (&str, &Document)> {
        let owner = owner.clone();
        self.documents
            .iter()
            .filter(move |((of, _), _)| *of == owner)
            .map(|((_, name), document)| (name.as_str(), document))
    }

    pub fn add(
        &mut self,
        launch: usize,
        source: Source,
        accepted: bool,
        problems: Vec<Warning>,
        statement: Value,
    ) {
        let index = self.entries.len();
        if accepted {
            if let Some(id) = id_of(&statement) {
                self.by_id.insert(id, index);
            }
            if statement["verb"]["id"] == super::VOIDED {
                let target = statement["object"]["id"].as_str().unwrap_or_default();
                let is_voiding = self
                    .get(target)
                    .is_some_and(|target| target["verb"]["id"] == super::VOIDED);
                if !is_voiding {
                    self.voided.insert(target.to_lowercase());
                }
            }
        }
        self.entries.push(StatementEntry {
            index,
            launch,
            received: super::now(),
            source,
            accepted,
            problems,
            statement,
        });
    }

    /// An accepted statement, voided or not.
    pub fn get(&self, id: &str) -> Option<&Value> {
        let index = self.by_id.get(&id.to_lowercase())?;
        Some(&self.entries[*index].statement)
    }

    pub fn is_voided(&self, id: &str) -> bool {
        self.voided.contains(&id.to_lowercase())
    }

    /// The accepted statements that a query asks for, and where the next page
    /// starts if there is one.
    pub fn find(&self, query: &Query) -> (Vec<&Value>, Option<usize>) {
        let mut found: Vec<&Value> = self
            .entries
            .iter()
            .filter(|entry| entry.accepted)
            .map(|entry| &entry.statement)
            .filter(|statement| !id_of(statement).is_some_and(|id| self.is_voided(&id)))
            .filter(|statement| {
                let stored = statement["stored"].as_str().and_then(time::timestamp);
                let stored = stored.map_or(0, |stored| stored.millis);
                query.since.is_none_or(|since| stored > since)
                    && query.until.is_none_or(|until| stored <= until)
                    && self.matches(query, statement, 0)
            })
            .collect();
        if !query.ascending {
            found.reverse();
        }
        let size = match query.limit {
            0 => PAGE,
            limit => limit.min(PAGE),
        };
        let end = query.from + size;
        let next = (found.len() > end).then_some(end);
        let page = found.into_iter().skip(query.from).take(size).collect();
        (page, next)
    }

    /// A statement about another statement also matches if the other one does.
    fn matches(&self, query: &Query, statement: &Value, depth: usize) -> bool {
        const FURTHEST: usize = 20;
        if query.matches(statement) {
            return true;
        }
        let object = &statement["object"];
        depth < FURTHEST
            && object["objectType"] == "StatementRef"
            && object["id"]
                .as_str()
                .and_then(|id| self.get(id))
                .is_some_and(|target| self.matches(query, target, depth + 1))
    }

    /// An activity with everything that statements have said about it.
    pub fn activity(&self, id: &str) -> Value {
        let mut definition = Map::new();
        for entry in self.entries.iter().filter(|entry| entry.accepted) {
            for activity in activities(&entry.statement, true) {
                if activity["id"] == id {
                    if let Some(newer) = activity["definition"].as_object() {
                        definition.extend(newer.clone());
                    }
                }
            }
        }
        let mut activity = json!({ "objectType": "Activity", "id": id });
        if !definition.is_empty() {
            activity["definition"] = definition.into();
        }
        activity
    }
}

/// Filters for a list of statements, as in a GET request.
#[derive(Clone, Debug, Default)]
pub struct Query {
    pub agent: Option<String>,
    pub verb: Option<String>,
    pub activity: Option<String>,
    pub registration: Option<String>,
    pub related_activities: bool,
    pub related_agents: bool,
    pub since: Option<i64>,
    pub until: Option<i64>,
    pub limit: usize,
    pub ascending: bool,
    /// Statements to pass over, for later pages.
    pub from: usize,
}

impl Query {
    fn matches(&self, statement: &Value) -> bool {
        let has = |wanted: &Option<String>, found: &Value| {
            wanted
                .as_ref()
                .is_none_or(|wanted| found.as_str() == Some(wanted.as_str()))
        };
        let registration = statement["context"]["registration"].as_str();
        let same_registration = self.registration.as_ref().is_none_or(|wanted| {
            registration.is_some_and(|found| found.eq_ignore_ascii_case(wanted))
        });
        has(&self.verb, &statement["verb"]["id"])
            && same_registration
            && self.activity.as_ref().is_none_or(|wanted| {
                activities(statement, self.related_activities)
                    .iter()
                    .any(|activity| activity["id"] == wanted.as_str())
            })
            && self.agent.as_ref().is_none_or(|wanted| {
                agents(statement, self.related_agents)
                    .iter()
                    .any(|agent| is_agent(agent, wanted))
            })
    }
}

fn is_agent(actor: &Value, wanted: &str) -> bool {
    let members = actor["member"].as_array().into_iter().flatten();
    agent_key(actor).as_deref() == Some(wanted)
        || members
            .into_iter()
            .any(|member| agent_key(member).as_deref() == Some(wanted))
}

fn agents(statement: &Value, related: bool) -> Vec<&Value> {
    let object = &statement["object"];
    let mut agents = vec![&statement["actor"]];
    if object["objectType"] == "Agent" || object["objectType"] == "Group" {
        agents.push(object);
    }
    if related {
        agents.extend([
            &statement["authority"],
            &statement["context"]["instructor"],
            &statement["context"]["team"],
        ]);
        if object["objectType"] == "SubStatement" {
            agents.extend(self::agents(object, true));
        }
    }
    agents
}

fn activities(statement: &Value, related: bool) -> Vec<&Value> {
    let object = &statement["object"];
    let mut activities = Vec::new();
    if matches!(object["objectType"].as_str(), None | Some("Activity")) {
        activities.push(object);
    }
    if related {
        let lists = statement["context"]["contextActivities"].as_object();
        for list in lists.into_iter().flat_map(Map::values) {
            activities.extend(list.as_array().into_iter().flatten());
        }
        if object["objectType"] == "SubStatement" {
            activities.extend(self::activities(object, true));
        }
    }
    activities
}

pub fn id_of(statement: &Value) -> Option<String> {
    statement["id"].as_str().map(str::to_lowercase)
}

/// The one property that tells this agent from others, in a form to compare.
pub fn agent_key(agent: &Value) -> Option<String> {
    for name in ["mbox", "mbox_sha1sum", "openid"] {
        if let Some(value) = agent[name].as_str() {
            return Some(format!("{name} {value}"));
        }
    }
    let account = &agent["account"];
    let (home, name) = (account["homePage"].as_str()?, account["name"].as_str()?);
    Some(format!("account {home} {name}"))
}

/// Puts a statement in the form that a store returns: every value in
/// `contextActivities` is a list.
pub fn tidy(statement: &mut Value) {
    if let Some(lists) = statement
        .pointer_mut("/context/contextActivities")
        .and_then(Value::as_object_mut)
    {
        for list in lists.values_mut().filter(|list| !list.is_array()) {
            *list = json!([list.take()]);
        }
    }
    if statement["object"]["objectType"] == "SubStatement" {
        tidy(&mut statement["object"]);
    }
}

/// Whether a statement that is sent again is the one that is stored.
pub fn is_same(stored: &Value, sent: &Value) -> bool {
    let core = |statement: &Value| {
        let mut statement = statement.clone();
        if let Some(properties) = statement.as_object_mut() {
            for name in ["id", "stored", "authority", "version"] {
                properties.remove(name);
            }
            if sent["timestamp"].is_null() {
                properties.remove("timestamp");
            }
        }
        statement
    };
    core(stored) == core(sent)
}

/// Cuts a statement down to the identifiers in it, for `format=ids`.
pub fn only_ids(statement: &Value) -> Value {
    fn cut(value: &mut Value, keep: &[&str]) {
        if let Some(properties) = value.as_object_mut() {
            properties.retain(|name, _| keep.contains(&name.as_str()));
        }
    }
    fn cut_agent(agent: &mut Value) {
        if agent.is_null() {
            return;
        }
        let keep = ["objectType", "mbox", "mbox_sha1sum", "openid", "account"];
        if agent_key(agent).is_some() {
            cut(agent, &keep);
        } else {
            cut(agent, &["objectType", "member"]);
            let members = agent.get_mut("member").and_then(Value::as_array_mut);
            members.into_iter().flatten().for_each(cut_agent);
        }
    }
    let mut statement = statement.clone();
    for name in ["actor", "authority"] {
        if let Some(agent) = statement.get_mut(name) {
            cut_agent(agent);
        }
    }
    cut(&mut statement["verb"], &["id"]);
    match statement["object"]["objectType"].as_str() {
        Some("Agent" | "Group") => cut_agent(&mut statement["object"]),
        Some("SubStatement") => statement["object"] = only_ids(&statement["object"]),
        _ => cut(&mut statement["object"], &["objectType", "id"]),
    }
    if let Some(context) = statement.get_mut("context") {
        for name in ["instructor", "team"] {
            if let Some(agent) = context.get_mut(name) {
                cut_agent(agent);
            }
        }
        let lists = context
            .get_mut("contextActivities")
            .and_then(Value::as_object_mut);
        for list in lists.into_iter().flat_map(Map::values_mut) {
            for activity in list.as_array_mut().into_iter().flatten() {
                cut(activity, &["objectType", "id"]);
            }
        }
    }
    statement
}

/// Leaves one language in the texts of verbs and activities, for
/// `format=canonical`. `wanted` lists language tags, best first.
pub fn one_language(value: &mut Value, wanted: &[String]) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(|item| one_language(item, wanted)),
        Value::Object(properties) => {
            for (name, value) in properties {
                let is_map = matches!(name.as_str(), "display" | "name" | "description");
                match value.as_object_mut() {
                    Some(map) if is_map => {
                        let starts = |tag: &str, wanted: &str| {
                            tag.to_lowercase().starts_with(&wanted.to_lowercase())
                        };
                        let best = wanted
                            .iter()
                            .find_map(|wanted| map.keys().find(|tag| starts(tag, wanted)))
                            .or_else(|| map.keys().next())
                            .cloned();
                        map.retain(|tag, _| Some(tag) == best.as_ref());
                    }
                    _ if name == "extensions" => {}
                    _ => one_language(value, wanted),
                }
            }
        }
        _ => {}
    }
}
