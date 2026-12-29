//! What the cmi5 and xAPI checks share: telling the standards apart, reporting
//! problems in their manifests, and following a launch address.

use std::collections::HashMap;

use roxmltree::{Document, Node};

use crate::{
    Code, Report, Severity, Standard, cmi5,
    manifest::{self, Lines, MAX_DEPTH, text, too_deep},
    package::{Lookup, Package},
    paths::{self, Target},
    tincan,
};

/// Whether the zip is a bundle of courses, each in a folder with a manifest of
/// its own and none at the top. Reports it if so.
pub fn holds_several(package: &Package, report: &mut Report) -> bool {
    let names = [cmi5::NAME, manifest::NAME, tincan::NAME];
    let at_top = |name: &&str| !matches!(package.lookup(name), Lookup::Missing);
    if names.iter().any(at_top) {
        return false;
    }
    let mut folders: Vec<_> = package
        .paths()
        .filter_map(|path| path.rsplit_once('/'))
        .filter(|(_, name)| names.contains(name))
        .map(|(folder, _)| format!("{folder}/"))
        .collect();
    // A folder now comes right before the ones inside it, which are part of it.
    folders.sort();
    folders.dedup_by(|inner, outer| inner.starts_with(outer.as_str()));
    if folders.len() < 2 {
        return false;
    }
    let message = format!(
        "This zip holds {} courses, such as the one in \"{}\". An LMS takes one course in each zip. \
         Make a separate zip of what is inside each course's folder, with its manifest at the top.",
        folders.len(),
        folders[0].trim_end_matches('/')
    );
    report.add(
        Code::ManifestNotAtRoot,
        Severity::Error,
        None,
        None,
        None,
        message,
    );
    true
}

/// Tells from the manifest's name which standard to check. A package may carry
/// more than one manifest. One in its proper place comes before one that is
/// misnamed or misplaced, and then cmi5 comes before SCORM and SCORM before xAPI.
pub fn choose(package: &Package) -> Standard {
    let manifests = [
        (cmi5::NAME, Standard::Cmi5),
        (manifest::NAME, Standard::Scorm12),
        (tincan::NAME, Standard::Xapi),
    ];
    let place = |name: &str| match package.lookup(name) {
        Lookup::Exact { .. } => 0,
        Lookup::OtherCase(_) => 1,
        Lookup::Missing
            if package
                .paths()
                .any(|path| path.rsplit('/').next() == Some(name)) =>
        {
            2
        }
        Lookup::Missing => 3,
    };
    let best = manifests.into_iter().min_by_key(|(name, _)| place(name));
    match best {
        Some((name, standard)) if place(name) < 3 => standard,
        _ => Standard::Scorm12,
    }
}

/// A child element, or a choice of them, in the order that a schema wants.
pub struct Part {
    pub names: &'static [&'static str],
    pub required: bool,
    pub repeats: bool,
}

/// Reports problems in one manifest and remembers its identifiers.
pub struct Checker<'a> {
    /// `None` for a manifest that comes without a zip.
    pub package: Option<&'a Package>,
    pub report: &'a mut Report,
    /// Path of the manifest in the package.
    path: &'a str,
    /// Folder of the manifest, URL-encoded: empty, or ending in `/`.
    folder: String,
    lines: Lines,
    /// The namespace that the manifest's own elements are in.
    pub namespace: Option<String>,
    /// Lines on which identifiers were first used.
    identifiers: HashMap<String, u32>,
}

impl<'a> Checker<'a> {
    pub fn new(
        package: Option<&'a Package>,
        path: &'a str,
        text: &str,
        report: &'a mut Report,
    ) -> Self {
        let folder = path.rfind('/').map_or("", |slash| &path[..=slash]);
        Self {
            package,
            report,
            path,
            folder: paths::encode_folder(folder),
            lines: Lines::new(text),
            namespace: None,
            identifiers: HashMap::new(),
        }
    }

    /// Checks the outer element. `false` means that nothing else can be checked.
    pub fn check_root(&mut self, document: &Document, name: &str, namespace: &str) -> bool {
        let root = document.root_element();
        if let Some(node) = too_deep(document) {
            let name = node.tag_name().name();
            let message = format!("The manifest nests elements more than {MAX_DEPTH} deep.");
            self.invalid(node, name, message);
            return false;
        }
        let found = root.tag_name().name();
        if found != name {
            let message = format!("The outer element is <{found}> but must be <{name}>.");
            self.invalid(root, found, message);
            return false;
        }
        // With a wrong namespace, report that alone and check the rest as if
        // it were right.
        self.namespace = root.tag_name().namespace().map(Into::into);
        if self.namespace.as_deref() != Some(namespace) {
            let found = self.namespace.clone().unwrap_or_default();
            let message = format!("The namespace is \"{found}\" but must be \"{namespace}\".");
            self.invalid(root, "xmlns", message);
        }
        true
    }

    pub fn add(
        &mut self,
        code: Code,
        severity: Severity,
        node: Node,
        subject: &str,
        message: String,
    ) {
        let line = self.lines.number(node.range().start);
        self.report.add(
            code,
            severity,
            Some(self.path),
            Some(line),
            Some(subject),
            message,
        );
    }

    /// Reports a broken rule of the schema. The subject is the element's own
    /// identifier when it has one, since an author can search for that.
    pub fn invalid(&mut self, node: Node, part: &str, message: String) {
        let subject = node
            .attribute("id")
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .unwrap_or(part);
        self.add(
            Code::ManifestInvalid,
            Severity::Error,
            node,
            subject,
            message,
        );
    }

    /// The element's name, if it belongs to the manifest's own namespace.
    pub fn name<'n>(&self, node: Node<'n, '_>) -> Option<&'n str> {
        (node.is_element() && node.tag_name().namespace() == self.namespace.as_deref())
            .then(|| node.tag_name().name())
    }

    pub fn child<'n, 'i>(&self, node: Node<'n, 'i>, name: &str) -> Option<Node<'n, 'i>> {
        node.children()
            .find(|child| self.name(*child) == Some(name))
    }

    /// Checks which child elements are there, and in what order. Elements from
    /// other namespaces are extensions and are passed over.
    pub fn check_children(&mut self, node: Node, parts: &[Part]) {
        let parent = node.tag_name().name();
        let mut counts = vec![0; parts.len()];
        let mut furthest = 0;
        let mut order_reported = false;
        for child in node.children() {
            if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
                let message = format!("<{parent}> has loose text in it.");
                self.invalid(node, parent, message);
            }
            let Some(name) = self.name(child) else {
                continue;
            };
            let Some(at) = parts.iter().position(|part| part.names.contains(&name)) else {
                let message = format!("<{name}> is not allowed inside <{parent}>.");
                self.invalid(child, name, message);
                continue;
            };
            counts[at] += 1;
            if counts[at] == 2 && !parts[at].repeats {
                let message = format!("<{parent}> can have only one <{name}>.");
                self.invalid(child, name, message);
            } else if at < furthest && !order_reported {
                order_reported = true;
                let order: Vec<_> = parts.iter().map(|part| part.names.join(" or ")).collect();
                let message = format!(
                    "<{name}> comes too late inside <{parent}>. The order is {}.",
                    order.join(", ")
                );
                self.invalid(child, name, message);
            }
            furthest = furthest.max(at);
        }
        for (part, count) in parts.iter().zip(counts) {
            if part.required && count == 0 {
                let names = part.names.join("> or <");
                let message = format!("This <{parent}> is missing its <{names}> element.");
                self.invalid(node, part.names[0], message);
            }
        }
    }

    /// Checks the names of an element's own attributes.
    pub fn check_attributes(&mut self, node: Node, allowed: &[&str]) {
        let element = node.tag_name().name();
        for attribute in node.attributes() {
            let name = attribute.name();
            if attribute.namespace().is_some() || allowed.contains(&name) {
                continue;
            }
            let hint = allowed
                .iter()
                .find(|allowed| allowed.eq_ignore_ascii_case(name))
                .map(|allowed| format!(" Use {allowed}."))
                .unwrap_or_default();
            let message = format!("<{element}> can't have an attribute named {name}.{hint}");
            self.invalid(node, name, message);
        }
    }

    /// Reads the element's `id`, which must be a full address and used once.
    pub fn identifier(&mut self, node: Node) -> String {
        let element = node.tag_name().name();
        let Some(raw) = node.attribute("id") else {
            let misspelled = node
                .attributes()
                .any(|attribute| attribute.name().eq_ignore_ascii_case("id"));
            if !misspelled {
                let message = format!("This <{element}> is missing its id attribute.");
                self.invalid(node, "id", message);
            }
            return String::new();
        };
        let id = raw.trim();
        if !is_iri(id) {
            let message = format!(
                "\"{id}\" is not a full address such as https://example.com/course/lesson-1, so \
                 it can't identify this <{element}>."
            );
            self.add(Code::IdentifierInvalid, Severity::Error, node, id, message);
        }
        let line = self.lines.number(node.range().start);
        if let Some(first) = self.identifiers.get(id) {
            let message = format!("The identifier \"{id}\" is already used on line {first}.");
            self.add(
                Code::IdentifierDuplicate,
                Severity::Error,
                node,
                id,
                message,
            );
        } else {
            self.identifiers.insert(id.into(), line);
        }
        id.into()
    }

    /// Follows a launch address. Returns the address to open, relative to the
    /// package root or absolute if it leads to another website, or `None` when
    /// there is nothing to open. `reserved` names the query parameters that the
    /// launch adds.
    pub fn launch(&mut self, node: Node, activity: &str, reserved: &[&str]) -> Option<String> {
        let href = text(node).trim().to_string();
        if href.is_empty() {
            let message = format!("The activity \"{activity}\" has no address to open.");
            self.add(
                Code::LaunchMissing,
                Severity::Error,
                node,
                activity,
                message,
            );
            return None;
        }
        let query = href.split('#').next().unwrap_or_default().split_once('?');
        let clash = query.and_then(|(_, query)| {
            query
                .split('&')
                .filter_map(|pair| pair.split('=').next())
                .find(|name| reserved.contains(name))
        });
        if let Some(name) = clash {
            let message = format!(
                "The launch address already has a parameter called \"{name}\", which the LMS adds \
                 itself."
            );
            self.add(
                Code::LaunchParameterConflict,
                Severity::Error,
                node,
                name,
                message,
            );
        }
        match paths::resolve(&self.folder, &[], &href) {
            Target::External(url) => Some(url),
            Target::Outside => {
                let message = format!("\"{href}\" leads outside the package.");
                let code = Code::ReferenceOutsidePackage;
                self.add(code, Severity::Error, node, &href, message);
                None
            }
            Target::Inside { path, suffix } => self.launch_file(node, &href, path, &suffix),
        }
    }

    fn launch_file(
        &mut self,
        node: Node,
        href: &str,
        path: String,
        suffix: &str,
    ) -> Option<String> {
        if href.contains('\\') {
            let message = format!("\"{href}\" uses backslashes. Web addresses need forward ones.");
            let code = Code::PathIllegalCharacter;
            self.add(code, Severity::Error, node, href, message);
        }
        let decoded = paths::decode(&path).unwrap_or_else(|| path.clone());
        let Some(package) = self.package else {
            let message = format!(
                "\"{href}\" leads to a file in a zip, but this course structure comes without one. \
                 Give the whole address, such as https://example.com/lesson/index.html, or open the \
                 zip that has the lesson in it."
            );
            self.add(Code::FileMissing, Severity::Error, node, &decoded, message);
            return None;
        };
        let (code, message) = match package.lookup(&decoded) {
            Lookup::Exact { size: 0 } => (
                Code::LaunchNotLoadable,
                format!("The launch file \"{decoded}\" is empty."),
            ),
            Lookup::Exact { .. } => return Some(format!("{path}{suffix}")),
            Lookup::OtherCase(actual) => (
                Code::FileCaseMismatch,
                format!(
                    "The manifest says \"{decoded}\" but the file is \"{actual}\". This works on \
                     Windows and fails on many servers."
                ),
            ),
            Lookup::Missing => (
                Code::FileMissing,
                format!(
                    "\"{decoded}\" is the launch file but is not in the package. Export the course \
                     again, or add the file to the package."
                ),
            ),
        };
        self.add(code, Severity::Error, node, &decoded, message);
        (code != Code::FileMissing).then(|| format!("{path}{suffix}"))
    }
}

/// Whether text can be an IRI: a scheme, a colon, and no character that
/// addresses never have.
pub fn is_iri(value: &str) -> bool {
    value.split_once(':').is_some_and(|(scheme, rest)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && !rest.is_empty()
    }) && !value
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || "<>\"{}|\\^`".contains(c))
}

#[cfg(test)]
mod tests {
    use super::is_iri;

    #[test]
    fn tells_addresses_from_other_text() {
        for iri in [
            "https://example.com/a?b#c",
            "urn:uuid:1",
            "http://例え.jp/é",
        ] {
            assert!(is_iri(iri), "{iri}");
        }
        for other in ["", "lesson-1", "https:", ":x", "http://a b", "1a:b"] {
            assert!(!is_iri(other), "{other}");
        }
    }
}
