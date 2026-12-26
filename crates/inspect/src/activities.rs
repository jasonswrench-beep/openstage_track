//! Checks the sequencing and navigation part of a SCORM 2004 manifest, and
//! turns it into the activity tree that the player runs.

use std::collections::{HashMap, HashSet};

use roxmltree::{Document, Node};

use crate::{
    Code, Severity, Standard,
    manifest::{Checker, has_similar_attribute, is_xml_id, text},
    scorm2004::{
        ADLNAV, ADLSEQ, Activity, Attribute, Completion, Condition, Course, DataMap, IMSSS, Kind,
        Objective, ObjectiveMap, RollupRule, Rule, Sequencing, element_rule, is_4th, parse_bool,
        parse_number,
    },
};

impl Checker<'_> {
    // Schema rules

    pub fn check_sequencing_element(&mut self, node: Node, namespace: &str) {
        let prefix = match namespace {
            IMSSS => "imsss",
            ADLSEQ => "adlseq",
            _ => "adlnav",
        };
        let name = node.tag_name().name();
        let shown = format!("{prefix}:{name}");
        let parent = node.parent().map_or("", |parent| parent.tag_name().name());
        let Some(rule) = element_rule(namespace, name, parent, self.standard) else {
            // Inside an element of the same namespace, the parent's check of its
            // children reports it.
            if node
                .parent()
                .is_none_or(|parent| parent.tag_name().namespace() != Some(namespace))
            {
                self.invalid(
                    node,
                    name,
                    format!("This edition of SCORM has no element named <{shown}>."),
                );
            }
            return;
        };
        self.check_kinds(node, &shown, rule.attributes);
        match rule.text {
            Some(kind) => {
                let value = text(node);
                if let Some(wanted) = kind.problem(&value) {
                    let value = value.trim();
                    self.invalid(
                        node,
                        name,
                        format!("<{shown}> is \"{value}\" but must be {wanted}."),
                    );
                }
            }
            None => self.check_children(node, &shown, rule.children, Some(namespace)),
        }
    }

    /// Checks attributes that have no namespace against what the schema allows.
    pub fn check_kinds(&mut self, node: Node, name: &str, allowed: &[Attribute]) {
        for attribute in node.attributes().filter(|a| a.namespace().is_none()) {
            let (key, value) = (attribute.name(), attribute.value());
            let Some(rule) = allowed.iter().find(|rule| rule.name == key) else {
                let hint = allowed
                    .iter()
                    .find(|rule| rule.name.eq_ignore_ascii_case(key))
                    .map(|rule| format!(" Use {}.", rule.name))
                    .unwrap_or_default();
                self.invalid(
                    node,
                    key,
                    format!("<{name}> can't have an attribute named {key}.{hint}"),
                );
                continue;
            };
            if let Some(wanted) = rule.kind.problem(value) {
                self.invalid(
                    node,
                    key,
                    format!("The {key} on this <{name}> is \"{value}\" but must be {wanted}."),
                );
            }
        }
        for rule in allowed.iter().filter(|rule| rule.required) {
            if !has_similar_attribute(node, rule.name) {
                self.invalid(
                    node,
                    rule.name,
                    format!("This <{name}> is missing its {} attribute.", rule.name),
                );
            }
        }
    }

    pub fn check_adlseq_attribute(&mut self, node: Node, key: &str, value: &str) {
        let problem = if key != "objectivesGlobalToSystem" {
            Some(format!("SCORM 2004 has no attribute named adlseq:{key}."))
        } else {
            Kind::Bool
                .problem(value)
                .map(|wanted| format!("adlseq:{key} is \"{value}\" but must be {wanted}."))
        };
        if let Some(problem) = problem {
            self.invalid(node, key, problem);
        }
    }

    // Rules beyond the schema

    pub fn check_sequencing(&mut self, document: &Document) {
        let shared = shared_sequencing(document);
        for node in document.descendants() {
            if !node.has_tag_name((IMSSS, "sequencing")) {
                continue;
            }
            if let Some(id) = node.attribute("ID")
                && !id.trim().is_empty()
                && !is_xml_id(id)
            {
                self.add(
                    Code::IdentifierInvalid,
                    Severity::Error,
                    node,
                    id,
                    format!("\"{id}\" is not a legal identifier for <imsss:sequencing>."),
                );
            }
            if let Some(reference) = node.attribute("IDRef")
                && !reference.trim().is_empty()
                && !shared.contains_key(reference.trim())
            {
                self.add(
                    Code::ReferenceUnresolved,
                    Severity::Error,
                    node,
                    reference,
                    format!(
                        "This points to the sequencing \"{reference}\", but \
                         <imsss:sequencingCollection> has nothing with that ID."
                    ),
                );
            }
            // Objectives and the rules about them can be split between this
            // element and the shared one, so look at both together.
            self.check_objectives(Source::new(node, &shared));
        }

        for name in ["organization", "item"] {
            for node in self.all(document, name) {
                if self.child(node, "item").is_none() {
                    continue;
                }
                let sequencing = Source::of(node, &shared);
                let mode = |key, default| sequencing.flag("controlMode", key, default);
                if !mode("choice", true) && !mode("flow", false) {
                    let id = node.attribute("identifier").unwrap_or(name);
                    self.add(
                        Code::SequencingUnreachable,
                        Severity::Warning,
                        node,
                        id,
                        format!(
                            "Both choice and flow are off for this <{name}>, so learners can't \
                             open anything in it. Turn on at least one of them in \
                             <imsss:controlMode>."
                        ),
                    );
                }
            }
        }
    }

    fn check_objectives(&mut self, source: Source) {
        let mut ids = HashSet::new();
        if let Some(objectives) = source.child(IMSSS, "objectives") {
            for objective in objectives.children().filter(Node::is_element) {
                let Some(id) = objective.attribute("objectiveID").map(str::trim) else {
                    continue;
                };
                if !id.is_empty() && !ids.insert(id) && source.owns(objective) {
                    self.add(
                        Code::IdentifierDuplicate,
                        Severity::Error,
                        objective,
                        id,
                        format!("This activity already has an objective with the ID \"{id}\"."),
                    );
                }
            }
        }
        let mut unresolved = |node: Node, id: Option<&str>| {
            let Some(id) = id.map(str::trim).filter(|id| !id.is_empty()) else {
                return;
            };
            if !ids.contains(id) && source.owns(node) {
                self.add(
                    Code::ReferenceUnresolved,
                    Severity::Error,
                    node,
                    id,
                    format!("This refers to the objective \"{id}\", which this activity lacks."),
                );
            }
        };
        if let Some(rules) = source.child(IMSSS, "sequencingRules") {
            for node in rules
                .descendants()
                .filter(|node| node.has_tag_name((IMSSS, "ruleCondition")))
            {
                unresolved(node, node.attribute("referencedObjective"));
            }
        }
        if let Some(objectives) = source.child(ADLSEQ, "objectives") {
            for node in elements(objectives, ADLSEQ, "objective") {
                unresolved(node, node.attribute("objectiveID"));
            }
        }
    }

    // The activity tree

    pub fn courses(&self, document: &Document) -> Vec<Course> {
        let shared = shared_sequencing(document);
        let Some(organizations) = self.child(document.root_element(), "organizations") else {
            return Vec::new();
        };
        organizations
            .children()
            .filter(|child| self.is(*child, "organization"))
            .map(|organization| Course {
                id: organization
                    .attribute("identifier")
                    .unwrap_or_default()
                    .into(),
                root: self.activity(organization, &shared, &mut HashMap::new()),
            })
            .collect()
    }

    fn activity(&self, node: Node, shared: &Shared, used: &mut HashMap<String, usize>) -> Activity {
        let own_id = node.attribute("identifier").unwrap_or_default().trim();
        let uses = used.entry(own_id.into()).or_default();
        *uses += 1;
        let id = match *uses {
            1 => own_id.into(),
            uses => format!("{own_id} ({uses})"),
        };
        let item = self.launches.get(&node.id()).copied();
        let launch = item.map(|item| &self.report.items[item]);
        let adlcp = |name: &str| child(node, self.adlcp(), name);
        let title = self
            .child(node, "title")
            .map(|title| text(title).trim().to_string())
            .filter(|title| !title.is_empty());

        Activity {
            title: title.unwrap_or_else(|| id.clone()),
            id,
            visible: flag(node, "isvisible", true),
            item,
            launch: launch.map(|launch| launch.href.clone()),
            sco: launch.is_some_and(|launch| launch.scorm_type.as_deref() != Some("asset")),
            data_from_lms: launch.and_then(|launch| launch.data_from_lms.clone()),
            time_limit_action: launch
                .and_then(|launch| launch.time_limit_action.as_deref())
                .map(|action| action.trim().into()),
            completion: self.completion(adlcp("completionThreshold")),
            hide_lms_ui: child(node, ADLNAV, "presentation")
                .and_then(|node| child(node, ADLNAV, "navigationInterface"))
                .into_iter()
                .flat_map(|node| elements(node, ADLNAV, "hideLMSUI"))
                .map(|node| text(node).trim().to_string())
                .collect(),
            shared_data: adlcp("data")
                .filter(|_| is_4th(self.standard))
                .into_iter()
                .flat_map(|node| elements(node, self.adlcp(), "map"))
                .filter_map(|node| {
                    Some(DataMap {
                        target: node.attribute("targetID")?.trim().into(),
                        read: flag(node, "readSharedData", true),
                        write: flag(node, "writeSharedData", false),
                    })
                })
                .collect(),
            sequencing: sequencing(Source::of(node, shared)),
            children: node
                .children()
                .filter(|child| self.is(*child, "item"))
                .map(|child| self.activity(child, shared, used))
                .collect(),
        }
    }

    /// Before the 4th edition the threshold was the element's text.
    fn completion(&self, node: Option<Node>) -> Completion {
        let older = self.standard != Standard::Scorm2004Fourth;
        let threshold = node.and_then(|node| parse_number(&text(node)));
        let number = |key, default| node.map_or(default, |node| number(node, key, default));
        if older {
            Completion {
                by_measure: threshold.is_some(),
                min_measure: threshold.unwrap_or(1.0),
                weight: 1.0,
            }
        } else {
            Completion {
                by_measure: node.is_some_and(|node| flag(node, "completedByMeasure", false)),
                min_measure: number("minProgressMeasure", 1.0),
                weight: number("progressWeight", 1.0),
            }
        }
    }
}

/// The parts of `<imsss:sequencingCollection>`, by ID.
type Shared<'n, 'i> = HashMap<&'n str, Node<'n, 'i>>;

fn shared_sequencing<'n, 'i>(document: &'n Document<'i>) -> Shared<'n, 'i> {
    let mut shared = HashMap::new();
    for collection in document
        .descendants()
        .filter(|node| node.has_tag_name((IMSSS, "sequencingCollection")))
    {
        for node in elements(collection, IMSSS, "sequencing") {
            if let Some(id) = node.attribute("ID") {
                shared.entry(id.trim()).or_insert(node);
            }
        }
    }
    shared
}

/// An activity's `<imsss:sequencing>` and the shared one it names. Each element
/// comes from its own if it is there, and otherwise from the shared one.
#[derive(Clone, Copy)]
struct Source<'n, 'i> {
    own: Option<Node<'n, 'i>>,
    shared: Option<Node<'n, 'i>>,
}

impl<'n, 'i> Source<'n, 'i> {
    fn new(own: Node<'n, 'i>, shared: &Shared<'n, 'i>) -> Self {
        let reference = own.attribute("IDRef").map(str::trim);
        Self {
            own: Some(own),
            shared: reference.and_then(|id| shared.get(id).copied()),
        }
    }

    /// The sequencing of an organization or item.
    fn of(node: Node<'n, 'i>, shared: &Shared<'n, 'i>) -> Self {
        child(node, IMSSS, "sequencing").map_or(
            Self {
                own: None,
                shared: None,
            },
            |own| Self::new(own, shared),
        )
    }

    fn child(&self, namespace: &str, name: &str) -> Option<Node<'n, 'i>> {
        [self.own, self.shared]
            .into_iter()
            .flatten()
            .find_map(|node| child(node, namespace, name))
    }

    /// False for a node in the shared part, which is checked by itself.
    fn owns(&self, node: Node) -> bool {
        self.own
            .is_some_and(|own| node.ancestors().any(|ancestor| ancestor == own))
    }

    fn flag(&self, element: &str, key: &str, default: bool) -> bool {
        self.child(IMSSS, element)
            .map_or(default, |node| flag(node, key, default))
    }
}

fn child<'n, 'i>(node: Node<'n, 'i>, namespace: &str, name: &str) -> Option<Node<'n, 'i>> {
    node.children()
        .find(|child| child.has_tag_name((namespace, name)))
}

fn elements<'n, 'i>(
    node: Node<'n, 'i>,
    namespace: &'static str,
    name: &'static str,
) -> impl Iterator<Item = Node<'n, 'i>> {
    node.children()
        .filter(move |child| child.has_tag_name((namespace, name)))
}

// A value that is not legal is reported by the schema check and read as if it
// were not there.

fn flag(node: Node, key: &str, default: bool) -> bool {
    node.attribute(key).and_then(parse_bool).unwrap_or(default)
}

fn number(node: Node, key: &str, default: f64) -> f64 {
    node.attribute(key)
        .and_then(parse_number)
        .unwrap_or(default)
}

fn count(node: Node, key: &str) -> Option<u32> {
    node.attribute(key)?.trim().parse().ok()
}

fn word(node: Option<Node>, key: &str, default: &str) -> String {
    node.and_then(|node| node.attribute(key))
        .map_or(default, str::trim)
        .into()
}

fn sequencing(source: Source) -> Sequencing {
    let mode = |key, default| source.flag("controlMode", key, default);
    let delivery = |key, default| source.flag("deliveryControls", key, default);
    let limits = source.child(IMSSS, "limitConditions");
    let rollup = source.child(IMSSS, "rollupRules");
    let random = source.child(IMSSS, "randomizationControls");
    let constrain = source.child(ADLSEQ, "constrainedChoiceConsiderations");
    let considerations = source.child(ADLSEQ, "rollupConsiderations");
    let rules = |name: &'static str| {
        source
            .child(IMSSS, "sequencingRules")
            .into_iter()
            .flat_map(|node| elements(node, IMSSS, name))
            .filter_map(rule)
            .collect()
    };
    let required = |key| word(considerations, key, "always");

    Sequencing {
        choice: mode("choice", true),
        choice_exit: mode("choiceExit", true),
        flow: mode("flow", false),
        forward_only: mode("forwardOnly", false),
        use_current_attempt_objective_info: mode("useCurrentAttemptObjectiveInfo", true),
        use_current_attempt_progress_info: mode("useCurrentAttemptProgressInfo", true),
        constrain_choice: constrain.is_some_and(|node| flag(node, "constrainChoice", false)),
        prevent_activation: constrain.is_some_and(|node| flag(node, "preventActivation", false)),
        pre_rules: rules("preConditionRule"),
        exit_rules: rules("exitConditionRule"),
        post_rules: rules("postConditionRule"),
        attempt_limit: limits.and_then(|node| count(node, "attemptLimit")),
        time_limit: limits
            .and_then(|node| node.attribute("attemptAbsoluteDurationLimit"))
            .map(|limit| limit.trim().into()),
        rollup_objective_satisfied: source.flag("rollupRules", "rollupObjectiveSatisfied", true),
        rollup_progress_completion: source.flag("rollupRules", "rollupProgressCompletion", true),
        objective_measure_weight: rollup
            .map_or(1.0, |node| number(node, "objectiveMeasureWeight", 1.0)),
        rollup_rules: rollup
            .into_iter()
            .flat_map(|node| elements(node, IMSSS, "rollupRule"))
            .filter_map(rollup_rule)
            .collect(),
        required_for_satisfied: required("requiredForSatisfied"),
        required_for_not_satisfied: required("requiredForNotSatisfied"),
        required_for_completed: required("requiredForCompleted"),
        required_for_incomplete: required("requiredForIncomplete"),
        measure_satisfaction_if_active: considerations
            .is_none_or(|node| flag(node, "measureSatisfactionIfActive", true)),
        objectives: objectives(source),
        selection_timing: word(random, "selectionTiming", "never"),
        select_count: random.and_then(|node| count(node, "selectCount")),
        randomization_timing: word(random, "randomizationTiming", "never"),
        reorder_children: random.is_some_and(|node| flag(node, "reorderChildren", false)),
        tracked: delivery("tracked", true),
        completion_set_by_content: delivery("completionSetByContent", false),
        objective_set_by_content: delivery("objectiveSetByContent", false),
    }
}

fn rule(node: Node) -> Option<Rule> {
    let conditions = child(node, IMSSS, "ruleConditions");
    Some(Rule {
        action: child(node, IMSSS, "ruleAction")?
            .attribute("action")?
            .trim()
            .into(),
        all: word(conditions, "conditionCombination", "all") == "all",
        conditions: conditions
            .into_iter()
            .flat_map(|node| elements(node, IMSSS, "ruleCondition"))
            .filter_map(condition)
            .collect(),
    })
}

fn rollup_rule(node: Node) -> Option<RollupRule> {
    let conditions = child(node, IMSSS, "rollupConditions")?;
    Some(RollupRule {
        action: child(node, IMSSS, "rollupAction")?
            .attribute("action")?
            .trim()
            .into(),
        children: word(Some(node), "childActivitySet", "all"),
        minimum_count: count(node, "minimumCount").unwrap_or(0),
        minimum_percent: number(node, "minimumPercent", 0.0),
        all: word(Some(conditions), "conditionCombination", "any") == "all",
        conditions: elements(conditions, IMSSS, "rollupCondition")
            .filter_map(condition)
            .collect(),
    })
}

fn condition(node: Node) -> Option<Condition> {
    Some(Condition {
        condition: node.attribute("condition")?.trim().into(),
        not: word(Some(node), "operator", "noOp") == "not",
        objective: node
            .attribute("referencedObjective")
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(Into::into),
        threshold: number(node, "measureThreshold", 0.0),
    })
}

fn objectives(source: Source) -> Vec<Objective> {
    let node = source.child(IMSSS, "objectives");
    let extras = source.child(ADLSEQ, "objectives");
    let read = |node: Node| {
        let id = node
            .attribute("objectiveID")
            .map(str::trim)
            .filter(|id| !id.is_empty());
        let mut maps: Vec<ObjectiveMap> = elements(node, IMSSS, "mapInfo")
            .filter_map(|node| {
                objective_map(
                    node,
                    &[
                        ("SatisfiedStatus", "satisfied"),
                        ("NormalizedMeasure", "measure"),
                    ],
                )
            })
            .collect();
        maps.extend(
            extras
                .into_iter()
                .flat_map(|node| elements(node, ADLSEQ, "objective"))
                .filter(|node| id.is_some() && node.attribute("objectiveID").map(str::trim) == id)
                .flat_map(|node| elements(node, ADLSEQ, "mapInfo"))
                .filter_map(|node| {
                    objective_map(
                        node,
                        &[
                            ("RawScore", "raw"),
                            ("MinScore", "min"),
                            ("MaxScore", "max"),
                            ("CompletionStatus", "completion"),
                            ("ProgressMeasure", "progress"),
                        ],
                    )
                }),
        );
        Objective {
            id: id.map(Into::into),
            satisfied_by_measure: flag(node, "satisfiedByMeasure", false),
            min_measure: child(node, IMSSS, "minNormalizedMeasure")
                .and_then(|node| parse_number(&text(node)))
                .unwrap_or(1.0),
            maps,
        }
    };
    let primary = node.and_then(|node| child(node, IMSSS, "primaryObjective"));
    let mut objectives = vec![primary.map_or(
        Objective {
            id: None,
            satisfied_by_measure: false,
            min_measure: 1.0,
            maps: Vec::new(),
        },
        read,
    )];
    objectives.extend(
        node.into_iter()
            .flat_map(|node| elements(node, IMSSS, "objective"))
            .map(read),
    );
    objectives
}

fn objective_map(node: Node, parts: &[(&str, &str)]) -> Option<ObjectiveMap> {
    let chosen = |verb: &str, default| {
        parts
            .iter()
            .filter(|(key, _)| flag(node, &format!("{verb}{key}"), default))
            .map(|(_, name)| name.to_string())
            .collect()
    };
    Some(ObjectiveMap {
        target: node.attribute("targetObjectiveID")?.trim().into(),
        read: chosen("read", true),
        write: chosen("write", false),
    })
}
