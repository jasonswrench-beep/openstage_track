//! Checks `cmi5.xml`, the course structure of a cmi5 package.
//!
//! The rules restate the published schema, `v1/CourseStructure.xsd`, and
//! sections 8.1, 13 and 14 of the cmi5 specification.

use roxmltree::{Document, Node};

use crate::{
    ActivityDetails, BlockDetails, Code, CourseDetails, LaunchItem, Limits, Report, Severity,
    Standard, manifest,
    package::Package,
    structure::{Checker, Part},
};

pub const NAME: &str = "cmi5.xml";
const ROOT: &str = "courseStructure";
const NAMESPACE: &str = "https://w3id.org/xapi/profiles/cmi5/v1/CourseStructure.xsd";
const LAUNCH_PARAMETERS: [&str; 5] = ["endpoint", "fetch", "actor", "registration", "activityId"];
const MOVE_ON: [&str; 5] = [
    "NotApplicable",
    "Passed",
    "Completed",
    "CompletedAndPassed",
    "CompletedOrPassed",
];

const fn one(names: &'static [&'static str]) -> Part {
    Part {
        names,
        required: true,
        repeats: false,
    }
}

const fn optional(names: &'static [&'static str]) -> Part {
    Part {
        names,
        required: false,
        repeats: false,
    }
}

const fn some(names: &'static [&'static str]) -> Part {
    Part {
        names,
        required: true,
        repeats: true,
    }
}

const TITLE: Part = one(&["title"]);
const DESCRIPTION: Part = one(&["description"]);
const OBJECTIVES: Part = optional(&["objectives"]);
const CONTENT: Part = some(&["au", "block"]);

pub fn check(package: &mut Package, limits: &Limits, report: &mut Report) {
    report.standard = Some(Standard::Cmi5);
    let Some(path) = manifest::find(package, NAME, report) else {
        return;
    };
    report.manifest = Some(path.clone());
    let Some(text) = manifest::read(package, &path, limits, report) else {
        return;
    };
    let Some(document) = manifest::parse(&text, &path, report) else {
        return;
    };
    check_structure(Some(package), &path, &text, &document, report);
}

/// Checks a course structure that comes as a file by itself, without a zip.
pub fn check_alone(name: &str, bytes: &[u8], report: &mut Report) {
    report.manifest = Some(name.into());
    let Some(text) = manifest::to_text(bytes, name, report) else {
        return;
    };
    let Some(document) = manifest::parse(&text, name, report) else {
        return;
    };
    let root = document.root_element().tag_name().name();
    if root != ROOT {
        let message = format!(
            "This file is not a cmi5 course structure, because its outer element is <{root}> and not \
             <{ROOT}>. Only that kind of XML file can be a course by itself. For any other course, \
             open the whole zip."
        );
        report.add(
            Code::ManifestMissing,
            Severity::Error,
            Some(name),
            None,
            Some(root),
            message,
        );
        return;
    }
    report.standard = Some(Standard::Cmi5);
    check_structure(None, name, &text, &document, report);
}

fn check_structure(
    package: Option<&Package>,
    path: &str,
    text: &str,
    document: &Document,
    report: &mut Report,
) {
    let mut checker = Checker::new(package, path, text, report);
    if checker.check_root(document, ROOT, NAMESPACE) {
        Structure {
            checker,
            course: CourseDetails::default(),
        }
        .run(document);
    }
    // Zip findings have no line and stay first.
    report.findings.sort_by_key(|finding| finding.line);
}

struct Structure<'a> {
    checker: Checker<'a>,
    course: CourseDetails,
}

impl Structure<'_> {
    fn run(mut self, document: &Document) {
        let root = document.root_element();
        self.checker
            .check_children(root, &[one(&["course"]), OBJECTIVES, CONTENT]);
        self.checker.check_attributes(root, &[]);
        if let Some(course) = self.checker.child(root, "course") {
            self.checker.check_children(course, &[TITLE, DESCRIPTION]);
            self.checker.check_attributes(course, &["id"]);
            self.course.identifier = self.checker.identifier(course);
            self.course.title = self.texts(course);
        }
        let mut objectives = Vec::new();
        if let Some(list) = self.checker.child(root, "objectives") {
            self.checker.check_children(list, &[some(&["objective"])]);
            for objective in self.elements(list, "objective") {
                let title = self.checker.child(objective, "title");
                // The schema lets these two come in either order.
                let order = match title.and_then(|title| title.prev_sibling_element()) {
                    None => [TITLE, DESCRIPTION],
                    Some(_) => [DESCRIPTION, TITLE],
                };
                self.checker.check_children(objective, &order);
                self.checker.check_attributes(objective, &["id"]);
                objectives.push(self.checker.identifier(objective));
                self.texts(objective);
            }
        }
        self.content(root, &mut Vec::new());
        self.check_objective_references(document, &objectives);

        self.checker.report.course = Some(self.course);
    }

    fn elements<'n, 'i>(&self, node: Node<'n, 'i>, name: &str) -> Vec<Node<'n, 'i>> {
        node.children()
            .filter(|child| self.checker.name(*child) == Some(name))
            .collect()
    }

    /// Goes through the activities and blocks in `parent`. `around` holds the
    /// blocks that it is in.
    fn content(&mut self, parent: Node, around: &mut Vec<usize>) {
        for node in parent.children() {
            match self.checker.name(node) {
                Some("au") => self.activity(node, around),
                Some("block") => {
                    self.checker
                        .check_children(node, &[TITLE, DESCRIPTION, OBJECTIVES, CONTENT]);
                    self.checker.check_attributes(node, &["id"]);
                    let block = BlockDetails {
                        identifier: self.checker.identifier(node),
                        title: self.texts(node),
                    };
                    around.push(self.course.blocks.len());
                    self.course.blocks.push(block);
                    self.content(node, around);
                    around.pop();
                }
                _ => {}
            }
        }
    }

    fn activity(&mut self, node: Node, around: &[usize]) {
        self.checker.check_children(
            node,
            &[
                TITLE,
                DESCRIPTION,
                OBJECTIVES,
                one(&["url"]),
                optional(&["launchParameters"]),
                optional(&["entitlementKey"]),
            ],
        );
        self.checker.check_attributes(
            node,
            &[
                "id",
                "moveOn",
                "masteryScore",
                "launchMethod",
                "activityType",
            ],
        );
        let identifier = self.checker.identifier(node);
        let title = self.texts(node);
        let move_on = self.choice(node, "moveOn", &MOVE_ON);
        let launch_method = self.choice(node, "launchMethod", &["AnyWindow", "OwnWindow"]);
        let mastery_score = self.mastery_score(node);
        let Some(url) = self.checker.child(node, "url") else {
            return;
        };
        let Some(href) = self.checker.launch(url, &identifier, &LAUNCH_PARAMETERS) else {
            return;
        };
        let value = |name: &str| {
            self.checker
                .child(node, name)
                .map(|child| manifest::text(child).trim().to_string())
        };
        let activity = ActivityDetails {
            launch_method,
            move_on,
            launch_parameters: value("launchParameters"),
            entitlement_key: value("entitlementKey"),
            blocks: around.to_vec(),
        };
        self.checker.report.items.push(LaunchItem {
            identifier,
            organization: self.course.identifier.clone(),
            title,
            href,
            mastery_score,
            activity: Some(activity),
            ..LaunchItem::default()
        });
    }

    /// Reads an attribute that must hold one of a few words. A wrong one is
    /// reported and then left out, so that the default applies.
    fn choice(&mut self, node: Node, name: &str, allowed: &[&str]) -> Option<String> {
        let value = node.attribute(name)?;
        if allowed.contains(&value) {
            return Some(value.into());
        }
        let message = format!(
            "{name} is \"{value}\" but must be one of {}.",
            allowed.join(", ")
        );
        self.checker.invalid(node, name, message);
        None
    }

    fn mastery_score(&mut self, node: Node) -> Option<String> {
        let value = node.attribute("masteryScore")?.trim();
        let is_decimal = value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '-'));
        let score = value.parse::<f64>().ok().filter(|_| is_decimal);
        if !score.is_some_and(|score| (0.0..=1.0).contains(&score)) {
            let message =
                format!("masteryScore is \"{value}\" but must be a number from 0 to 1, like 0.8.");
            self.checker.invalid(node, "masteryScore", message);
            return None;
        }
        let places = value.split_once('.').map_or(0, |(_, places)| places.len());
        if places > 4 {
            let id = node.attribute("id").unwrap_or("masteryScore").trim();
            self.checker.add(
                Code::ManifestInvalid,
                Severity::Warning,
                node,
                id,
                format!("masteryScore is \"{value}\". cmi5 allows 4 decimal places at most."),
            );
        }
        Some(value.into())
    }

    /// Checks the title and the description, and returns the first title.
    fn texts(&mut self, node: Node) -> Option<String> {
        let mut title = None;
        for name in ["title", "description"] {
            let Some(element) = self.checker.child(node, name) else {
                continue;
            };
            self.checker
                .check_children(element, &[some(&["langstring"])]);
            let strings = self.elements(element, "langstring");
            for string in &strings {
                self.checker.check_attributes(*string, &["lang"]);
            }
            let first = strings
                .iter()
                .map(|string| manifest::text(*string).trim().to_string())
                .find(|text| !text.is_empty());
            if name == "title" {
                if first.is_none() && !strings.is_empty() {
                    let parent = node.tag_name().name();
                    self.checker.add(
                        Code::ManifestInvalid,
                        Severity::Warning,
                        element,
                        name,
                        format!(
                            "The title of this <{parent}> is empty, so learners may see a blank \
                             entry."
                        ),
                    );
                }
                title = first;
            }
        }
        title
    }

    /// Blocks and activities name the course's objectives by their identifiers.
    fn check_objective_references(&mut self, document: &Document, objectives: &[String]) {
        for list in document.descendants() {
            let in_content = list
                .parent()
                .and_then(|parent| self.checker.name(parent))
                .is_some_and(|parent| matches!(parent, "au" | "block"));
            if self.checker.name(list) != Some("objectives") || !in_content {
                continue;
            }
            self.checker.check_children(list, &[some(&["objective"])]);
            for objective in self.elements(list, "objective") {
                self.checker.check_attributes(objective, &["idref"]);
                let Some(reference) = objective.attribute("idref").map(str::trim) else {
                    continue;
                };
                if !objectives.iter().any(|id| id == reference) {
                    let message = format!(
                        "This points to the objective \"{reference}\", but the course lists no \
                         such objective."
                    );
                    self.checker.add(
                        Code::ReferenceUnresolved,
                        Severity::Error,
                        objective,
                        reference,
                        message,
                    );
                }
            }
        }
    }
}
