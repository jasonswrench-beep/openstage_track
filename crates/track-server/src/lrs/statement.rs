//! Checks that a statement has the structure that xAPI 1.0.3 asks for
//! (xAPI-Data.md in the published specification).

use serde_json::{Map, Value};

use super::time;

/// What is wrong, and where in the statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Such as `result.score.scaled`. Empty for the statement itself.
    pub path: String,
    pub message: String,
}

/// More would only repeat what the first ones say.
const MAX_PROBLEMS: usize = 10;

type Object = Map<String, Value>;

pub fn check(statement: &Value) -> Vec<Problem> {
    let mut checker = Checker::default();
    checker.statement("", statement, false);
    checker.problems.truncate(MAX_PROBLEMS);
    checker.problems
}

/// Checks an agent that was sent as a query parameter.
pub fn check_agent(agent: &Value) -> Vec<Problem> {
    let mut checker = Checker::default();
    checker.actor("agent", agent, Who::Agent);
    checker.problems
}

#[derive(Clone, Copy, PartialEq)]
enum Who {
    Agent,
    Group,
    Either,
}

#[derive(Default)]
struct Checker {
    problems: Vec<Problem>,
}

impl Checker {
    fn wrong(&mut self, path: &str, message: impl Into<String>) {
        self.problems.push(Problem {
            path: path.into(),
            message: message.into(),
        });
    }

    fn object<'v>(&mut self, path: &str, value: &'v Value) -> Option<&'v Object> {
        let object = value.as_object();
        if object.is_none() {
            self.wrong(path, format!("must be an object, not {}", kind(value)));
        }
        object
    }

    /// Reports properties that xAPI doesn't have, with a hint for a wrong case.
    fn only(&mut self, path: &str, object: &Object, allowed: &[&str]) {
        for name in object.keys().filter(|name| !allowed.contains(&&***name)) {
            let hint = allowed
                .iter()
                .find(|allowed| allowed.eq_ignore_ascii_case(name))
                .map(|allowed| format!(". Use {allowed}"))
                .unwrap_or_default();
            self.wrong(
                &join(path, name),
                format!("is not a property of xAPI{hint}"),
            );
        }
    }

    fn required<'v>(&mut self, path: &str, object: &'v Object, name: &str) -> Option<&'v Value> {
        let value = object.get(name);
        if value.is_none() {
            self.wrong(&join(path, name), "is missing");
        }
        value
    }

    /// Checks one property, if it is there, with a rule for text.
    fn text(
        &mut self,
        path: &str,
        object: &Object,
        name: &str,
        rule: impl Fn(&str) -> bool,
        wanted: &str,
    ) {
        if let Some(value) = object.get(name) {
            self.is_text(&join(path, name), value, rule, wanted);
        }
    }

    fn is_text(
        &mut self,
        path: &str,
        value: &Value,
        rule: impl Fn(&str) -> bool,
        wanted: &str,
    ) -> bool {
        let right = value.as_str().is_some_and(rule);
        if !right {
            self.wrong(path, format!("must be {wanted}, not {}", kind(value)));
        }
        right
    }

    fn boolean(&mut self, path: &str, object: &Object, name: &str) {
        if let Some(value) = object.get(name) {
            if !value.is_boolean() {
                let message = format!("must be true or false, not {}", kind(value));
                self.wrong(&join(path, name), message);
            }
        }
    }

    fn statement(&mut self, path: &str, value: &Value, is_sub: bool) {
        let Some(statement) = self.object(path, value) else {
            return;
        };
        let mut allowed = vec![
            "actor",
            "verb",
            "object",
            "result",
            "context",
            "timestamp",
            "attachments",
        ];
        if is_sub {
            allowed.push("objectType");
        } else {
            allowed.extend(["id", "stored", "authority", "version"]);
        }
        self.only(path, statement, &allowed);

        self.text(path, statement, "id", is_uuid, "a UUID");
        if let Some(actor) = self.required(path, statement, "actor") {
            self.actor(&join(path, "actor"), actor, Who::Either);
        }
        if let Some(verb) = self.required(path, statement, "verb") {
            self.verb(&join(path, "verb"), verb);
        }
        let mut about_activity = true;
        if let Some(object) = self.required(path, statement, "object") {
            let object_type = object.get("objectType").and_then(Value::as_str);
            about_activity = !matches!(
                object_type,
                Some("Agent" | "Group" | "StatementRef" | "SubStatement")
            );
            self.statement_object(&join(path, "object"), object, is_sub);
        }
        if let Some(result) = statement.get("result") {
            self.result(&join(path, "result"), result);
        }
        if let Some(context) = statement.get("context") {
            self.context(&join(path, "context"), context, about_activity);
        }
        for name in ["timestamp", "stored"] {
            let is_time = |text: &str| time::timestamp(text).is_some();
            let wanted = "a date and time like 2026-01-31T09:30:00.250Z";
            self.text(path, statement, name, is_time, wanted);
        }
        if let Some(authority) = statement.get("authority") {
            self.actor(&join(path, "authority"), authority, Who::Either);
        }
        let is_version = |text: &str| text == "1.0" || text.starts_with("1.0.");
        self.text(
            path,
            statement,
            "version",
            is_version,
            "1.0.0 or another 1.0 version",
        );
        if let Some(attachments) = statement.get("attachments") {
            self.attachments(&join(path, "attachments"), attachments);
        }
        if statement.get("verb").and_then(|verb| verb.get("id")) == Some(&super::VOIDED.into())
            && statement
                .get("object")
                .and_then(|object| object.get("objectType"))
                != Some(&"StatementRef".into())
        {
            self.wrong(
                &join(path, "object"),
                "must be a StatementRef when the verb is voided",
            );
        }
    }

    fn actor(&mut self, path: &str, value: &Value, who: Who) {
        let Some(actor) = self.object(path, value) else {
            return;
        };
        let is_group = match actor.get("objectType") {
            None => false,
            Some(Value::String(name)) if name == "Agent" => false,
            Some(Value::String(name)) if name == "Group" => true,
            Some(_) => {
                self.wrong(&join(path, "objectType"), "must be Agent or Group");
                return;
            }
        };
        match who {
            Who::Agent if is_group => return self.wrong(path, "must be an Agent, not a Group"),
            Who::Group if !is_group => {
                return self.wrong(path, "must be a Group, with objectType set to Group")
            }
            _ => {}
        }
        let identifiers = ["mbox", "mbox_sha1sum", "openid", "account"];
        let mut allowed = vec!["objectType", "name"];
        allowed.extend(identifiers);
        if is_group {
            allowed.push("member");
        }
        self.only(path, actor, &allowed);
        self.text(path, actor, "name", |_| true, "text");
        let is_mailbox = |text: &str| {
            text.strip_prefix("mailto:")
                .and_then(|address| address.split_once('@'))
                .is_some_and(|(name, host)| !name.is_empty() && !host.is_empty())
        };
        self.text(
            path,
            actor,
            "mbox",
            is_mailbox,
            "an address like mailto:name@example.com",
        );
        let is_sha1 = |text: &str| is_hex(text, 40);
        self.text(
            path,
            actor,
            "mbox_sha1sum",
            is_sha1,
            "a SHA-1 sum of 40 hexadecimal digits",
        );
        self.text(path, actor, "openid", is_iri, "a full web address");
        if let Some(account) = actor.get("account") {
            let path = join(path, "account");
            if let Some(account) = self.object(&path, account) {
                self.only(&path, account, &["homePage", "name"]);
                self.required(&path, account, "homePage");
                self.required(&path, account, "name");
                self.text(&path, account, "homePage", is_iri, "a full web address");
                self.text(&path, account, "name", |_| true, "text");
            }
        }
        let given = identifiers
            .iter()
            .filter(|name| actor.contains_key(**name))
            .count();
        if given > 1 {
            self.wrong(
                path,
                "must have only one of mbox, mbox_sha1sum, openid and account",
            );
        } else if given == 0 && !is_group {
            self.wrong(
                path,
                "must have one of mbox, mbox_sha1sum, openid and account",
            );
        }
        if is_group {
            match actor.get("member") {
                None if given == 0 => self.wrong(path, "must have members or an identifier"),
                None => {}
                Some(Value::Array(members)) => {
                    if members.is_empty() && given == 0 {
                        self.wrong(&join(path, "member"), "must not be empty");
                    }
                    for (at, member) in members.iter().enumerate() {
                        self.actor(&format!("{path}.member[{at}]"), member, Who::Agent);
                    }
                }
                Some(other) => {
                    let message = format!("must be a list, not {}", kind(other));
                    self.wrong(&join(path, "member"), message);
                }
            }
        }
    }

    fn verb(&mut self, path: &str, value: &Value) {
        let Some(verb) = self.object(path, value) else {
            return;
        };
        self.only(path, verb, &["id", "display"]);
        self.required(path, verb, "id");
        self.text(path, verb, "id", is_iri, "a full address (IRI)");
        self.language_map(path, verb, "display");
    }

    fn statement_object(&mut self, path: &str, value: &Value, is_sub: bool) {
        let Some(object) = self.object(path, value) else {
            return;
        };
        match object
            .get("objectType")
            .map(|name| name.as_str().unwrap_or_default())
        {
            None | Some("Activity") => self.activity(path, value),
            Some("Agent" | "Group") => self.actor(path, value, Who::Either),
            Some("StatementRef") => self.statement_ref(path, value),
            Some("SubStatement") if is_sub => {
                self.wrong(path, "can't be a SubStatement inside another SubStatement");
            }
            Some("SubStatement") => self.statement(path, value, true),
            Some(_) => self.wrong(
                &join(path, "objectType"),
                "must be Activity, Agent, Group, StatementRef or SubStatement",
            ),
        }
    }

    fn statement_ref(&mut self, path: &str, value: &Value) {
        let Some(reference) = self.object(path, value) else {
            return;
        };
        self.only(path, reference, &["objectType", "id"]);
        if reference.get("objectType") != Some(&"StatementRef".into()) {
            self.wrong(&join(path, "objectType"), "must be StatementRef");
        }
        self.required(path, reference, "id");
        self.text(path, reference, "id", is_uuid, "a UUID");
    }

    fn activity(&mut self, path: &str, value: &Value) {
        let Some(activity) = self.object(path, value) else {
            return;
        };
        self.only(path, activity, &["objectType", "id", "definition"]);
        if activity
            .get("objectType")
            .is_some_and(|name| name != "Activity")
        {
            self.wrong(&join(path, "objectType"), "must be Activity");
        }
        self.required(path, activity, "id");
        self.text(path, activity, "id", is_iri, "a full address (IRI)");
        if let Some(definition) = activity.get("definition") {
            self.definition(&join(path, "definition"), definition);
        }
    }

    fn definition(&mut self, path: &str, value: &Value) {
        const LISTS: [&str; 5] = ["choices", "scale", "source", "target", "steps"];
        let Some(definition) = self.object(path, value) else {
            return;
        };
        let mut allowed = vec![
            "name",
            "description",
            "type",
            "moreInfo",
            "extensions",
            "interactionType",
            "correctResponsesPattern",
        ];
        allowed.extend(LISTS);
        self.only(path, definition, &allowed);
        self.language_map(path, definition, "name");
        self.language_map(path, definition, "description");
        self.text(path, definition, "type", is_iri, "a full address (IRI)");
        self.text(path, definition, "moreInfo", is_iri, "a full address (IRL)");
        self.extensions(path, definition);

        let interaction = definition.get("interactionType");
        let lists: &[&str] = match interaction.and_then(Value::as_str) {
            Some("choice" | "sequencing") => &["choices"],
            Some("likert") => &["scale"],
            Some("matching") => &["source", "target"],
            Some("performance") => &["steps"],
            Some("true-false" | "fill-in" | "long-fill-in" | "numeric" | "other") => &[],
            _ => {
                if interaction.is_some() {
                    let message = "must be true-false, choice, fill-in, long-fill-in, matching, \
                                   performance, sequencing, likert, numeric or other";
                    self.wrong(&join(path, "interactionType"), message);
                } else if let Some(name) = LISTS
                    .iter()
                    .chain(&["correctResponsesPattern"])
                    .find(|name| definition.contains_key(**name))
                {
                    let message = format!("is missing, though there is {name}");
                    self.wrong(&join(path, "interactionType"), message);
                }
                return;
            }
        };
        if let Some(pattern) = definition.get("correctResponsesPattern") {
            let is_list = pattern
                .as_array()
                .is_some_and(|list| list.iter().all(Value::is_string));
            if !is_list {
                self.wrong(
                    &join(path, "correctResponsesPattern"),
                    "must be a list of texts",
                );
            }
        }
        for name in LISTS {
            let Some(list) = definition.get(name) else {
                continue;
            };
            let path = join(path, name);
            if lists.contains(&name) {
                self.components(&path, list);
            } else {
                self.wrong(&path, "doesn't belong to this interactionType");
            }
        }
    }

    fn components(&mut self, path: &str, value: &Value) {
        let Some(list) = value.as_array() else {
            return self.wrong(path, format!("must be a list, not {}", kind(value)));
        };
        let mut ids = Vec::new();
        for (at, component) in list.iter().enumerate() {
            let path = format!("{path}[{at}]");
            let Some(component) = self.object(&path, component) else {
                continue;
            };
            self.only(&path, component, &["id", "description"]);
            self.required(&path, component, "id");
            self.text(&path, component, "id", |id| !id.is_empty(), "text");
            self.language_map(&path, component, "description");
            if let Some(id) = component.get("id") {
                if ids.contains(&id) {
                    self.wrong(&join(&path, "id"), "is used twice in this list");
                }
                ids.push(id);
            }
        }
    }

    fn result(&mut self, path: &str, value: &Value) {
        let Some(result) = self.object(path, value) else {
            return;
        };
        let allowed = [
            "score",
            "success",
            "completion",
            "response",
            "duration",
            "extensions",
        ];
        self.only(path, result, &allowed);
        self.boolean(path, result, "success");
        self.boolean(path, result, "completion");
        self.text(path, result, "response", |_| true, "text");
        let wanted = "an ISO 8601 duration like PT1M30S";
        self.text(path, result, "duration", time::is_duration, wanted);
        self.extensions(path, result);
        let Some(score) = result.get("score") else {
            return;
        };
        let path = join(path, "score");
        let Some(score) = self.object(&path, score) else {
            return;
        };
        self.only(&path, score, &["scaled", "raw", "min", "max"]);
        for (name, value) in score {
            if !value.is_number() {
                let message = format!("must be a number, not {}", kind(value));
                self.wrong(&join(&path, name), message);
            }
        }
        let number = |name: &str| score.get(name).and_then(Value::as_f64);
        if number("scaled").is_some_and(|scaled| !(-1.0..=1.0).contains(&scaled)) {
            self.wrong(&join(&path, "scaled"), "must be from -1 to 1");
        }
        let (raw, min, max) = (number("raw"), number("min"), number("max"));
        if matches!((min, max), (Some(min), Some(max)) if min >= max) {
            self.wrong(&join(&path, "min"), "must be below max");
        } else if matches!((raw, min), (Some(raw), Some(min)) if raw < min)
            || matches!((raw, max), (Some(raw), Some(max)) if raw > max)
        {
            self.wrong(&join(&path, "raw"), "must be from min to max");
        }
    }

    fn context(&mut self, path: &str, value: &Value, about_activity: bool) {
        let Some(context) = self.object(path, value) else {
            return;
        };
        let allowed = [
            "registration",
            "instructor",
            "team",
            "contextActivities",
            "revision",
            "platform",
            "language",
            "statement",
            "extensions",
        ];
        self.only(path, context, &allowed);
        self.text(path, context, "registration", is_uuid, "a UUID");
        if let Some(instructor) = context.get("instructor") {
            self.actor(&join(path, "instructor"), instructor, Who::Either);
        }
        if let Some(team) = context.get("team") {
            self.actor(&join(path, "team"), team, Who::Group);
        }
        for name in ["revision", "platform"] {
            self.text(path, context, name, |_| true, "text");
            if context.contains_key(name) && !about_activity {
                let message = "is only for statements about an Activity";
                self.wrong(&join(path, name), message);
            }
        }
        self.text(
            path,
            context,
            "language",
            is_language,
            "a language tag like en-US",
        );
        if let Some(reference) = context.get("statement") {
            self.statement_ref(&join(path, "statement"), reference);
        }
        self.extensions(path, context);
        let Some(activities) = context.get("contextActivities") else {
            return;
        };
        let path = join(path, "contextActivities");
        let Some(activities) = self.object(&path, activities) else {
            return;
        };
        self.only(
            &path,
            activities,
            &["parent", "grouping", "category", "other"],
        );
        for (name, value) in activities {
            let path = join(&path, name);
            match value {
                Value::Array(list) => {
                    for (at, activity) in list.iter().enumerate() {
                        self.activity(&format!("{path}[{at}]"), activity);
                    }
                }
                single => self.activity(&path, single),
            }
        }
    }

    fn attachments(&mut self, path: &str, value: &Value) {
        let Some(list) = value.as_array() else {
            return self.wrong(path, format!("must be a list, not {}", kind(value)));
        };
        for (at, attachment) in list.iter().enumerate() {
            let path = format!("{path}[{at}]");
            let Some(attachment) = self.object(&path, attachment) else {
                continue;
            };
            let allowed = [
                "usageType",
                "display",
                "description",
                "contentType",
                "length",
                "sha2",
                "fileUrl",
            ];
            self.only(&path, attachment, &allowed);
            for name in ["usageType", "display", "contentType", "length", "sha2"] {
                self.required(&path, attachment, name);
            }
            self.text(
                &path,
                attachment,
                "usageType",
                is_iri,
                "a full address (IRI)",
            );
            self.language_map(&path, attachment, "display");
            self.language_map(&path, attachment, "description");
            let is_type = |text: &str| text.contains('/');
            self.text(
                &path,
                attachment,
                "contentType",
                is_type,
                "a type like image/png",
            );
            if attachment
                .get("length")
                .is_some_and(|length| !length.is_u64())
            {
                self.wrong(&join(&path, "length"), "must be a whole number of bytes");
            }
            let is_sha2 = |text: &str| [56, 64, 96, 128].iter().any(|size| is_hex(text, *size));
            self.text(
                &path,
                attachment,
                "sha2",
                is_sha2,
                "a SHA-2 sum in hexadecimal digits",
            );
            self.text(&path, attachment, "fileUrl", is_iri, "a full address (IRL)");
        }
    }

    fn extensions(&mut self, path: &str, object: &Object) {
        let Some(extensions) = object.get("extensions") else {
            return;
        };
        let path = join(path, "extensions");
        if let Some(extensions) = self.object(&path, extensions) {
            for name in extensions.keys().filter(|name| !is_iri(name)) {
                let message = format!("has the name \"{name}\", which must be a full address");
                self.wrong(&path, message);
            }
        }
    }

    fn language_map(&mut self, path: &str, object: &Object, name: &str) {
        let Some(map) = object.get(name) else {
            return;
        };
        let path = join(path, name);
        if !map.is_object() {
            let message = format!(
                "must list texts by language, like {{\"en-US\": \"text\"}}, not {}",
                kind(map)
            );
            return self.wrong(&path, message);
        }
        for (language, text) in map.as_object().into_iter().flatten() {
            if !is_language(language) {
                self.wrong(
                    &path,
                    format!("has \"{language}\", which is not a language tag"),
                );
            }
            self.is_text(&join(&path, language), text, |_| true, "text");
        }
    }
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.into()
    } else {
        format!("{path}.{name}")
    }
}

fn kind(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(_) | Value::Number(_) => value.to_string(),
        Value::String(text) if text.chars().count() > 60 => "a longer text".into(),
        Value::String(text) => format!("\"{text}\""),
        Value::Array(_) => "a list".into(),
        Value::Object(_) => "an object".into(),
    }
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn is_uuid(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(part, length)| is_hex(part, length))
        // The variant that RFC 4122 describes.
        && parts[3].starts_with(['8', '9', 'a', 'b', 'A', 'B'])
}

pub fn is_iri(text: &str) -> bool {
    let has_scheme = text.split_once(':').is_some_and(|(scheme, rest)| {
        !rest.is_empty()
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    });
    has_scheme
        && !text
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>\"{}|\\^`".contains(c))
}

fn is_language(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let first = parts.next().unwrap_or_default();
    let is_private = matches!(first, "x" | "X" | "i" | "I") && tag.len() > 2;
    let is_code = (2..=8).contains(&first.len()) && first.bytes().all(|b| b.is_ascii_alphabetic());
    (is_private || is_code)
        && parts.all(|part| {
            (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn valid() -> Value {
        json!({
            "id": "12345678-1234-4234-8234-123456789012",
            "actor": { "account": { "homePage": "https://example.com", "name": "7" } },
            "verb": { "id": "http://adlnet.gov/expapi/verbs/answered", "display": { "en-US": "answered" } },
            "object": {
                "id": "https://example.com/q1",
                "definition": {
                    "type": "http://adlnet.gov/expapi/activities/cmi.interaction",
                    "interactionType": "choice",
                    "correctResponsesPattern": ["a"],
                    "choices": [{ "id": "a", "description": { "en": "A" } }, { "id": "b" }]
                }
            },
            "result": {
                "score": { "scaled": 0.5, "raw": 5, "min": 0, "max": 10 },
                "success": true, "duration": "PT5S", "extensions": { "https://example.com/x": null }
            },
            "context": {
                "registration": "12345678-1234-4234-8234-123456789012",
                "language": "en-US", "platform": "Track",
                "contextActivities": { "parent": { "id": "https://example.com/quiz" } }
            },
            "timestamp": "2026-01-31T09:30:00.250Z",
            "version": "1.0.3",
            "attachments": [{
                "usageType": "https://example.com/certificate", "display": { "en": "Certificate" },
                "contentType": "image/png", "length": 3, "sha2": "0".repeat(64)
            }]
        })
    }

    #[test]
    fn accepts_a_full_statement() {
        assert_eq!(check(&valid()), []);
    }

    #[test]
    fn finds_exactly_one_problem_for_each_defect() {
        let agent = json!({ "mbox": "mailto:a@example.com" });
        let cases = [
            ("/id", json!("7"), "id"),
            ("/actor", json!({ "name": "Ann" }), "actor"),
            ("/actor", json!({ "mbox": "a@example.com" }), "actor.mbox"),
            ("/actor", json!({ "objectType": "Group" }), "actor"),
            (
                "/actor/account",
                json!({ "name": "7" }),
                "actor.account.homePage",
            ),
            ("/verb/id", json!("answered"), "verb.id"),
            ("/verb/display", json!("answered"), "verb.display"),
            (
                "/verb/display",
                json!({ "english language": "answered" }),
                "verb.display",
            ),
            ("/object", json!({ "id": "q1" }), "object.id"),
            (
                "/object",
                json!({ "objectType": "activity", "id": "https://a.b" }),
                "object.objectType",
            ),
            (
                "/object/definition/interactionType",
                json!("quiz"),
                "object.definition.interactionType",
            ),
            (
                "/object/definition/interactionType",
                json!("likert"),
                "object.definition.choices",
            ),
            (
                "/object/definition/choices/1/id",
                json!("a"),
                "object.definition.choices[1].id",
            ),
            ("/result/score/scaled", json!(50), "result.score.scaled"),
            ("/result/score/raw", json!(11), "result.score.raw"),
            ("/result/score/raw", json!("5"), "result.score.raw"),
            ("/result/success", json!("true"), "result.success"),
            ("/result/duration", json!("5 seconds"), "result.duration"),
            ("/result/extensions", json!({ "x": 1 }), "result.extensions"),
            ("/context/registration", json!("7"), "context.registration"),
            ("/context", json!({ "team": agent }), "context.team"),
            ("/context/language", json!("english_us"), "context.language"),
            (
                "/context/contextActivities",
                json!({ "group": [] }),
                "context.contextActivities.group",
            ),
            ("/timestamp", json!("yesterday"), "timestamp"),
            ("/version", json!("2.0.0"), "version"),
            ("/attachments/0/sha2", json!("x"), "attachments[0].sha2"),
        ];
        for (pointer, value, path) in cases {
            let mut statement = valid();
            *statement.pointer_mut(pointer).unwrap() = value.clone();
            let paths: Vec<_> = check(&statement).into_iter().map(|p| p.path).collect();
            assert_eq!(paths, [path], "{pointer} = {value}");
        }
        assert_eq!(check(&json!([])).len(), 1);
        assert_eq!(check(&json!({})).len(), 3);
        let mut extra = valid();
        extra["Result"] = json!({});
        assert_eq!(
            check(&extra)[0].message,
            "is not a property of xAPI. Use result"
        );
    }

    #[test]
    fn checks_the_other_kinds_of_object() {
        let mut statement = valid();
        statement["context"] = json!({});
        for object in [
            json!({ "objectType": "Agent", "openid": "https://example.com/ann" }),
            json!({ "objectType": "Group", "member": [{ "mbox": "mailto:a@example.com" }] }),
            json!({ "objectType": "StatementRef", "id": "12345678-1234-4234-8234-123456789012" }),
        ] {
            statement["object"] = object.clone();
            assert_eq!(check(&statement), [], "{object}");
        }
        let mut sub = json!({
            "objectType": "SubStatement", "actor": statement["actor"], "verb": statement["verb"],
            "object": { "id": "https://example.com/q1" }
        });
        statement["object"] = sub.clone();
        assert_eq!(check(&statement), []);
        sub["id"] = json!("12345678-1234-4234-8234-123456789012");
        statement["object"] = sub;
        assert_eq!(check(&statement)[0].path, "object.id");
        statement["object"] = json!({ "id": "https://example.com/q1" });
        statement["verb"]["id"] = super::super::VOIDED.into();
        assert_eq!(check(&statement)[0].path, "object");
    }
}
