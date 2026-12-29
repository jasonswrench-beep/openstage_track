//! Checks `tincan.xml`, which xAPI packages use to say what to launch.
//!
//! xAPI itself defines no packages. These rules follow the published
//! convention for them: <https://github.com/RusticiSoftware/launch>.

use roxmltree::Document;

use crate::{
    ActivityDetails, Code, CourseDetails, LaunchItem, Limits, Report, Severity, Standard, manifest,
    package::{Lookup, Package},
    structure::{Checker, Part},
};

pub const NAME: &str = "tincan.xml";
const NAMESPACE: &str = "http://projecttincan.com/tincan.xsd";
const LAUNCH_PARAMETERS: [&str; 5] = ["endpoint", "auth", "actor", "registration", "activity_id"];

pub fn check(package: &mut Package, limits: &Limits, report: &mut Report) {
    report.standard = Some(Standard::Xapi);
    let path = match only_folder(package) {
        Some(path) => path,
        None => match manifest::find(package, NAME, report) {
            Some(path) => path,
            None => return,
        },
    };
    report.manifest = Some(path.clone());
    let Some(text) = manifest::read(package, &path, limits, report) else {
        return;
    };
    let Some(document) = manifest::parse(&text, &path, report) else {
        return;
    };
    let mut checker = Checker::new(Some(package), &path, &text, report);
    if checker.check_root(&document, "tincan", NAMESPACE) {
        check_activities(&mut checker, &document);
    }
    report.findings.sort_by_key(|finding| finding.line);
}

/// The manifest may sit in a folder if every folder above it holds nothing else.
fn only_folder(package: &Package) -> Option<String> {
    if !matches!(package.lookup(NAME), Lookup::Missing) {
        return None;
    }
    let path = package
        .paths()
        .find(|path| path.rsplit('/').next() == Some(NAME))?;
    let folder = path.strip_suffix(NAME)?;
    package
        .paths()
        .all(|other| other.starts_with(folder))
        .then(|| path.into())
}

fn check_activities(checker: &mut Checker, document: &Document) {
    let part = |names, repeats| Part {
        names,
        required: true,
        repeats,
    };
    let root = document.root_element();
    checker.check_children(root, &[part(&["activities"], true)]);
    let mut launches = 0;
    let mut first = None;
    for activities in root.children() {
        if checker.name(activities) != Some("activities") {
            continue;
        }
        for node in activities.children() {
            if checker.name(node) != Some("activity") {
                continue;
            }
            first = first.or(Some(node));
            let identifier = checker.identifier(node);
            let title = checker
                .child(node, "name")
                .map(|name| manifest::text(name).trim().to_string())
                .filter(|name| !name.is_empty());
            // A launch element can be repeated for other languages.
            let Some(launch) = checker.child(node, "launch") else {
                continue;
            };
            launches += 1;
            if title.is_none() {
                checker.add(
                    Code::ManifestInvalid,
                    Severity::Warning,
                    node,
                    &identifier,
                    "This <activity> has no name, so learners may see a blank entry.".into(),
                );
            }
            if launches == 2 {
                checker.add(
                    Code::ManifestInvalid,
                    Severity::Warning,
                    node,
                    &identifier,
                    "Only one activity in a package may have a <launch>. An LMS may open just one \
                     of them."
                        .into(),
                );
            }
            let course = CourseDetails {
                identifier: identifier.clone(),
                title: title.clone(),
                blocks: Vec::new(),
            };
            let course = checker.report.course.get_or_insert(course);
            let organization = course.identifier.clone();
            if let Some(href) = checker.launch(launch, &identifier, &LAUNCH_PARAMETERS) {
                checker.report.items.push(LaunchItem {
                    identifier,
                    organization,
                    title,
                    href,
                    activity: Some(ActivityDetails::default()),
                    ..LaunchItem::default()
                });
            }
        }
    }
    if launches == 0 {
        let node = first.unwrap_or(root);
        checker.add(
            Code::LaunchMissing,
            Severity::Error,
            node,
            node.attribute("id").unwrap_or("launch"),
            "No activity in this package has a <launch>, so there is no course to play.".into(),
        );
    }
}
