//! Finds `imsmanifest.xml`, checks it, and lists what it launches.
//!
//! The structural rules restate the published schemas: `imscp_rootv1p1p2.xsd`
//! and `adlcp_rootv1p2.xsd` for SCORM 1.2, `imscp_v1p1.xsd` and
//! `adlcp_v1p3.xsd` for SCORM 2004. The sequencing rules of SCORM 2004 are in
//! `scorm2004.rs`. Elements from other namespaces, such as the learning object
//! metadata, are not checked.

use std::collections::{HashMap, HashSet};

use encoding_rs::Encoding;
use roxmltree::{Document, Node, NodeId, ParsingOptions};

use crate::{
    Code, Group, LaunchItem, Limits, Report, Severity, Standard,
    package::{CopyError, Lookup, Package},
    paths::{self, Target},
    scorm2004::{self, Kind, is_4th},
};

pub(crate) const NAME: &str = "imsmanifest.xml";
const IMSCP: &str = "http://www.imsproject.org/xsd/imscp_rootv1p1p2";
const ADLCP: &str = "http://www.adlnet.org/xsd/adlcp_rootv1p2";
const ADLCP_2004: &str = "http://www.adlnet.org/xsd/adlcp_v1p3";
const IMSCP_2004: &str = "http://www.imsglobal.org/xsd/imscp_v1p1";
const XML: &str = "http://www.w3.org/XML/1998/namespace";
/// Far above any real course. These keep memory and time in check.
const MAX_NODES: u32 = 1_000_000;
pub(crate) const MAX_DEPTH: u32 = 200;

pub fn check(package: &mut Package, limits: &Limits, report: &mut Report) {
    let Some(path) = find(package, NAME, report) else {
        return;
    };
    report.manifest = Some(path.clone());
    let Some(text) = read(package, &path, limits, report) else {
        return;
    };
    if let Some(document) = parse(&text, &path, report) {
        Checker::new(package, &path, &text, report).run(&document);
    }
}

/// Reads a manifest of any standard as text, or reports why it can't be read.
pub(crate) fn read(
    package: &mut Package,
    path: &str,
    limits: &Limits,
    report: &mut Report,
) -> Option<String> {
    let bytes = match package.read(path, limits.max_manifest_size) {
        Ok(bytes) => bytes,
        Err(CopyError::TooLarge) => {
            report.entry_error(Code::ZipLimitExceeded, path, too_large(limits));
            return None;
        }
        // Reading every entry has already reported this.
        Err(CopyError::Failed(_)) => return None,
    };
    to_text(&bytes, path, report)
}

pub(crate) fn too_large(limits: &Limits) -> String {
    format!(
        "The manifest is larger than the limit of {} bytes.",
        limits.max_manifest_size
    )
}

/// Decodes a manifest of any standard, or reports why it can't be decoded.
pub(crate) fn to_text(bytes: &[u8], path: &str, report: &mut Report) -> Option<String> {
    decode(bytes)
        .map_err(|message| {
            report.add(
                Code::ManifestMalformed,
                Severity::Error,
                Some(path),
                None,
                None,
                message,
            );
        })
        .ok()
}

/// Parses a manifest of any standard, or reports why it can't be parsed.
pub(crate) fn parse<'t>(text: &'t str, path: &str, report: &mut Report) -> Option<Document<'t>> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    match Document::parse_with_options(text, options) {
        Ok(document) => return Some(document),
        Err(roxmltree::Error::DtdDetected) => report.add(
            Code::ManifestInvalid,
            Severity::Error,
            Some(path),
            text.find("<!DOCTYPE").map(|at| Lines::new(text).number(at)),
            Some("DOCTYPE"),
            "The manifest has a DOCTYPE. Course manifests use XML schemas instead, and Track \
             doesn't read a DOCTYPE because it can be used to attack the reader."
                .into(),
        ),
        Err(roxmltree::Error::NodesLimitReached) => {
            let message = format!("The manifest has more than {MAX_NODES} elements.");
            report.entry_error(Code::ManifestInvalid, path, message);
        }
        Err(error) => report.add(
            Code::ManifestMalformed,
            Severity::Error,
            Some(path),
            Some(error.pos().row),
            None,
            format!("The manifest is not well-formed XML: {error}."),
        ),
    }
    None
}

/// Finds the manifest called `name`, and reports it if it's in the wrong place.
pub(crate) fn find(package: &Package, name: &str, report: &mut Report) -> Option<String> {
    match package.lookup(name) {
        Lookup::Exact { .. } => return Some(name.into()),
        Lookup::OtherCase(actual) => {
            let actual = actual.to_string();
            let message = format!("The manifest is named \"{actual}\" but must be \"{name}\".");
            report.entry_error(Code::FileCaseMismatch, &actual, message);
            return Some(actual);
        }
        Lookup::Missing => {}
    }
    let nested = package
        .paths()
        .filter(|path| path.rsplit('/').next() == Some(name))
        .min_by_key(|path| (path.matches('/').count(), *path))
        .map(str::to_string);
    match &nested {
        Some(path) => {
            let message = format!(
                "The manifest is at \"{path}\" but must be at the top of the zip. Zip the \
                 contents of the course folder, not the folder itself."
            );
            report.entry_error(Code::ManifestNotAtRoot, path, message);
        }
        None => report.add(
            Code::ManifestMissing,
            Severity::Error,
            None,
            None,
            Some(name),
            without_manifest(package),
        ),
    }
    nested
}

/// Says what a zip with no manifest anywhere seems to be, and what to do with it.
fn without_manifest(package: &Package) -> String {
    let depth = |path: &str| path.matches('/').count();
    let is = |path: &str, endings: &[&str]| {
        path.rsplit_once('.')
            .is_some_and(|(_, ending)| endings.contains(&ending.to_ascii_lowercase().as_str()))
    };
    // Macs add a folder of hidden copies, which look like zips and pages by name.
    let files = || {
        package
            .paths()
            .filter(|path| !path.starts_with("__MACOSX/"))
    };
    // The two files that every course in this older standard has.
    if ["au", "crs"]
        .iter()
        .all(|ending| files().any(|path| is(path, &[ending])))
    {
        return "This is an AICC course. Track tests SCORM, cmi5 and xAPI. In your authoring tool, \
                publish the course again as one of those, for example as SCORM 1.2, and open the \
                zip that it makes."
            .into();
    }
    let page = files()
        .filter(|path| is(path, &["html", "htm"]))
        .map(depth)
        .min();
    // A zip further down than the pages is something for learners to download.
    let inner: Vec<_> = files()
        .filter(|path| is(path, &["zip"]) && page.is_none_or(|page| depth(path) < page))
        .collect();
    let needs = format!("An LMS needs {NAME}, cmi5.xml or tincan.xml, and this zip has none.");
    match (inner.as_slice(), page) {
        ([one], _) => format!(
            "This zip has another zip inside, \"{one}\", which is probably the course. {needs} \
             Unpack this zip once, then open the inner zip in Track."
        ),
        ([first, ..], _) => format!(
            "This zip has {} other zips inside, such as \"{first}\". {needs} If they are courses, \
             unpack this zip once, then open each inner zip in Track.",
            inner.len()
        ),
        ([], Some(_)) => format!(
            "This looks like a course published for the web, not for an LMS. {needs} In your \
             authoring tool, publish the course again for an LMS, for example as SCORM 1.2, and \
             open the zip that it makes."
        ),
        ([], None) => format!(
            "This doesn't look like a course, because it has no web pages. {needs} Open the zip \
             that your authoring tool makes when it publishes a course for an LMS."
        ),
    }
}

/// Decodes the manifest from its byte order mark or XML declaration.
fn decode(bytes: &[u8]) -> Result<String, String> {
    let encoding = if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        encoding
    } else if bytes.starts_with(b"<\0") {
        encoding_rs::UTF_16LE
    } else if bytes.starts_with(b"\0<") {
        encoding_rs::UTF_16BE
    } else {
        match declared_encoding(bytes) {
            None => encoding_rs::UTF_8,
            Some(label) => Encoding::for_label(label.as_bytes()).ok_or_else(|| {
                format!("The manifest declares an unknown text encoding, \"{label}\".")
            })?,
        }
    };
    let (text, _, had_errors) = encoding.decode(bytes);
    if had_errors {
        return Err(format!(
            "The manifest has bytes that are not valid {} text.",
            encoding.name()
        ));
    }
    Ok(text.into_owned())
}

fn declared_encoding(bytes: &[u8]) -> Option<String> {
    let start = &bytes[..bytes.len().min(256)];
    let declaration = String::from_utf8_lossy(start);
    let declaration = declaration.strip_prefix("<?xml")?.split("?>").next()?;
    let value = declaration
        .split_once("encoding")?
        .1
        .trim_start()
        .strip_prefix('=')?
        .trim_start();
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    value[1..].split_once(quote).map(|(label, _)| label.into())
}

/// Turns byte offsets into line numbers.
pub(crate) struct Lines(Vec<usize>);

impl Lines {
    pub(crate) fn new(text: &str) -> Self {
        Self(text.match_indices('\n').map(|(at, _)| at).collect())
    }

    pub(crate) fn number(&self, offset: usize) -> u32 {
        let before = self.0.partition_point(|&newline| newline < offset);
        u32::try_from(before + 1).unwrap_or(u32::MAX)
    }
}

/// What the schema allows for one element.
struct ElementRule {
    /// Child elements in their required order.
    children: &'static [Child],
    attributes: &'static [Attribute],
}

pub struct Child {
    pub name: &'static str,
    pub required: bool,
    pub repeats: bool,
}

struct Attribute {
    name: &'static str,
    required: bool,
    max_length: usize,
}

pub const fn one(name: &'static str) -> Child {
    Child {
        name,
        required: true,
        repeats: false,
    }
}

pub const fn optional(name: &'static str) -> Child {
    Child {
        name,
        required: false,
        repeats: false,
    }
}

pub const fn many(name: &'static str) -> Child {
    Child {
        name,
        required: false,
        repeats: true,
    }
}

/// At least one.
pub const fn some(name: &'static str) -> Child {
    Child {
        name,
        required: true,
        repeats: true,
    }
}

const fn attribute(name: &'static str, required: bool, max_length: usize) -> Attribute {
    Attribute {
        name,
        required,
        max_length,
    }
}

const IDENTIFIER: Attribute = attribute("identifier", true, usize::MAX);

fn element_rule(name: &str) -> Option<ElementRule> {
    let (children, attributes): (&[Child], &[Attribute]) = match name {
        "manifest" => (
            const {
                &[
                    optional("metadata"),
                    one("organizations"),
                    one("resources"),
                    many("manifest"),
                ]
            },
            const { &[IDENTIFIER, attribute("version", false, 20)] },
        ),
        "metadata" => (
            const { &[optional("schema"), optional("schemaversion")] },
            &[],
        ),
        "organizations" => (
            const { &[many("organization")] },
            const { &[attribute("default", false, usize::MAX)] },
        ),
        "organization" => (
            const { &[optional("title"), many("item"), optional("metadata")] },
            const { &[IDENTIFIER, attribute("structure", false, 200)] },
        ),
        "item" => (
            const { &[optional("title"), many("item"), optional("metadata")] },
            const {
                &[
                    IDENTIFIER,
                    attribute("identifierref", false, 2000),
                    attribute("isvisible", false, usize::MAX),
                    attribute("parameters", false, 1000),
                ]
            },
        ),
        "resources" => (const { &[many("resource")] }, &[]),
        "resource" => (
            const { &[optional("metadata"), many("file"), many("dependency")] },
            const {
                &[
                    IDENTIFIER,
                    attribute("type", true, 1000),
                    attribute("href", false, 2000),
                ]
            },
        ),
        "file" => (
            const { &[optional("metadata")] },
            const { &[attribute("href", true, 2000)] },
        ),
        "dependency" => (&[], const { &[attribute("identifierref", true, 2000)] }),
        _ => return None,
    };
    Some(ElementRule {
        children,
        attributes,
    })
}

/// Longest text allowed in the elements that hold only text.
fn max_text(name: &str) -> Option<usize> {
    match name {
        "schema" => Some(100),
        "schemaversion" => Some(20),
        "title" => Some(200),
        _ => None,
    }
}

pub struct Checker<'a> {
    package: &'a Package,
    /// Path of the manifest in the package.
    path: &'a str,
    /// Folder of the manifest, URL-encoded: empty, or ending in `/`.
    folder: String,
    lines: Lines,
    pub report: &'a mut Report,
    pub standard: Standard,
    /// Namespace that stands for IMS content packaging in this manifest.
    imscp: Option<String>,
    /// File references already reported, so that one bad file is one finding.
    reported_paths: HashSet<String>,
    /// Place in the report's `items` of each item that launches something.
    pub launches: HashMap<NodeId, usize>,
}

impl<'a> Checker<'a> {
    fn new(package: &'a Package, path: &'a str, text: &str, report: &'a mut Report) -> Self {
        let folder = path.rfind('/').map_or("", |slash| &path[..=slash]);
        Self {
            package,
            path,
            folder: paths::encode_folder(folder),
            lines: Lines::new(text),
            report,
            standard: Standard::Scorm12,
            imscp: None,
            reported_paths: HashSet::new(),
            launches: HashMap::new(),
        }
    }

    fn run(mut self, document: &Document) {
        let root = document.root_element();
        if let Some(node) = too_deep(document) {
            self.invalid(
                node,
                node.tag_name().name(),
                format!("The manifest nests elements more than {MAX_DEPTH} deep."),
            );
            return;
        }
        self.imscp = root.tag_name().namespace().map(Into::into);
        if root.tag_name().name() != "manifest" {
            let name = root.tag_name().name();
            self.invalid(
                root,
                name,
                format!("The manifest's outer element is <{name}> but must be <manifest>."),
            );
            return;
        }
        self.standard = self.find_standard(root);
        self.report.standard = Some(self.standard);
        // With a wrong namespace, report that alone and check the rest as if
        // it were right.
        let expected = if self.is_2004() { IMSCP_2004 } else { IMSCP };
        if self.imscp.as_deref() != Some(expected) {
            let found = self.imscp.clone().unwrap_or_default();
            let standard = self.standard_name();
            self.invalid(
                root,
                "xmlns",
                format!(
                    "The manifest's namespace is \"{found}\" but {standard} uses \"{expected}\"."
                ),
            );
        }

        for node in document.descendants().filter(Node::is_element) {
            self.check_node(node);
        }
        self.check_package_metadata(root);
        let ids = self.check_identifiers(document);
        self.check_files(document);
        self.check_launch(document, &ids);
        if self.is_2004() {
            self.check_sequencing(document);
            self.report.courses = self.courses(document);
        }
        // Zip findings have no line and stay first.
        self.report.findings.sort_by_key(|finding| finding.line);
    }

    // Reporting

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

    /// Reports a broken rule. The subject is the element's own identifier when
    /// it has one, since that is what an author can search for.
    pub fn invalid(&mut self, node: Node, part: &str, message: String) {
        let subject = node
            .attribute("identifier")
            .filter(|id| !id.trim().is_empty())
            .unwrap_or(part);
        self.add(
            Code::ManifestInvalid,
            Severity::Error,
            node,
            subject,
            message,
        );
    }

    pub fn advise(&mut self, code: Code, node: Node, subject: &str, message: String) {
        self.add(code, Severity::Warning, node, subject, message);
    }

    // Reading

    pub fn is(&self, node: Node, name: &str) -> bool {
        self.imscp_name(node) == Some(name)
    }

    /// The element's name, if it belongs to IMS content packaging.
    fn imscp_name<'n>(&self, node: Node<'n, '_>) -> Option<&'n str> {
        name_in(node, self.imscp.as_deref())
    }

    pub fn child<'n, 'i>(&self, node: Node<'n, 'i>, name: &str) -> Option<Node<'n, 'i>> {
        node.children().find(|child| self.is(*child, name))
    }

    pub fn all<'n, 'i>(&self, document: &'n Document<'i>, name: &str) -> Vec<Node<'n, 'i>> {
        document
            .descendants()
            .filter(|node| self.is(*node, name))
            .collect()
    }

    /// The version decides, then the namespace. A SCORM 2004 manifest that
    /// doesn't name its edition is checked as the 4th, which allows the most.
    fn find_standard(&self, root: Node) -> Standard {
        let version = self
            .child(root, "metadata")
            .and_then(|metadata| self.child(metadata, "schemaversion"))
            .map(|node| text(node).trim().to_string())
            .unwrap_or_default();
        match version.as_str() {
            "CAM 1.3" => Standard::Scorm2004Second,
            "2004 3rd Edition" => Standard::Scorm2004Third,
            _ if version.starts_with("2004") || self.imscp.as_deref() == Some(IMSCP_2004) => {
                Standard::Scorm2004Fourth
            }
            _ => Standard::Scorm12,
        }
    }

    pub fn is_2004(&self) -> bool {
        self.standard != Standard::Scorm12
    }

    fn standard_name(&self) -> &'static str {
        if self.is_2004() {
            "SCORM 2004"
        } else {
            "SCORM 1.2"
        }
    }

    pub fn adlcp(&self) -> &'static str {
        if self.is_2004() { ADLCP_2004 } else { ADLCP }
    }

    /// The attribute that says sco or asset. Its spelling changed.
    fn scorm_type(&self) -> &'static str {
        if self.is_2004() {
            "scormType"
        } else {
            "scormtype"
        }
    }

    // Schema rules

    fn check_node(&mut self, node: Node) {
        match node.tag_name().namespace() {
            Some(namespace) if namespace == self.adlcp() => {
                if self.is_2004() {
                    self.check_adlcp_2004_element(node);
                } else {
                    self.check_adlcp_element(node);
                }
                return;
            }
            Some(namespace @ (scorm2004::IMSSS | scorm2004::ADLSEQ | scorm2004::ADLNAV))
                if self.is_2004() =>
            {
                self.check_sequencing_element(node, namespace);
                return;
            }
            _ => {}
        }
        let Some(name) = self.imscp_name(node) else {
            return;
        };
        if let Some(max) = max_text(name) {
            let length = text(node).chars().count();
            // The SCORM 2004 schema sets no lengths.
            if length > max && !self.is_2004() {
                self.invalid(
                    node,
                    name,
                    format!("This <{name}> is {length} characters long. The limit is {max}."),
                );
            }
            if let Some(child) = node.children().find(Node::is_element) {
                self.invalid(child, name, format!("<{name}> can hold only text."));
            }
            return;
        }
        // An unknown element is reported by its parent's child check.
        if let Some(rule) = element_rule(name) {
            self.check_attributes(node, name, &rule);
            let imscp = self.imscp.clone();
            self.check_children(node, name, rule.children, imscp.as_deref());
            // With no items anywhere, there is no course at all, which is its own finding.
            if self.is_2004()
                && name == "organization"
                && self.child(node, "item").is_none()
                && node
                    .document()
                    .descendants()
                    .any(|other| self.is(other, "item"))
            {
                self.invalid(
                    node,
                    "item",
                    "This <organization> has no <item>. SCORM 2004 needs at least one.".into(),
                );
            }
        }
    }

    fn check_attributes(&mut self, node: Node, name: &str, rule: &ElementRule) {
        for attribute in node.attributes() {
            let (key, value) = (attribute.name(), attribute.value());
            match attribute.namespace() {
                Some(namespace) if namespace == self.adlcp() => {
                    self.check_adlcp_attribute(node, key, value);
                }
                Some(scorm2004::ADLSEQ) if self.is_2004() => {
                    self.check_adlseq_attribute(node, key, value);
                }
                Some(_) => {}
                None => match rule.attributes.iter().find(|allowed| allowed.name == key) {
                    Some(allowed) => {
                        let length = value.chars().count();
                        if length > allowed.max_length && !self.is_2004() {
                            self.invalid(
                                node,
                                key,
                                format!(
                                    "The {key} on this <{name}> is {length} characters long. The \
                                     limit is {}.",
                                    allowed.max_length
                                ),
                            );
                        }
                    }
                    None => {
                        let hint = rule
                            .attributes
                            .iter()
                            .map(|allowed| allowed.name.to_string())
                            .chain([format!("adlcp:{}", self.scorm_type())])
                            .find(|allowed| {
                                allowed
                                    .trim_start_matches("adlcp:")
                                    .eq_ignore_ascii_case(key)
                            })
                            .map(|allowed| format!(" Use {allowed}."))
                            .unwrap_or_default();
                        self.invalid(
                            node,
                            key,
                            format!("<{name}> can't have an attribute named {key}.{hint}"),
                        );
                    }
                },
            }
        }
        for required in rule.attributes.iter().filter(|allowed| allowed.required) {
            if !has_similar_attribute(node, required.name) {
                self.invalid(
                    node,
                    required.name,
                    format!("This <{name}> is missing its {} attribute.", required.name),
                );
            }
        }
        if let Some(visible) = node.attribute("isvisible")
            && name == "item"
            && !matches!(visible.trim(), "true" | "false" | "1" | "0")
        {
            self.invalid(
                node,
                "isvisible",
                format!("isvisible is \"{visible}\" but must be true or false."),
            );
        }
    }

    /// Checks which elements are inside `node`, and their order. `namespace` is
    /// the one that `allowed` is about.
    pub fn check_children(
        &mut self,
        node: Node,
        name: &str,
        allowed: &[Child],
        namespace: Option<&str>,
    ) {
        let mut position = 0;
        let mut furthest = None;
        let mut order_reported = false;
        let mut seen = HashSet::new();
        for child in node.children() {
            if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
                self.invalid(
                    node,
                    name,
                    format!(
                        "<{name}> has loose text in it. Text belongs in elements like <title>."
                    ),
                );
                continue;
            }
            if !child.is_element() {
                continue;
            }
            let Some(child_name) = name_in(child, namespace) else {
                // Extensions come after everything the schema names.
                if position < allowed.len() {
                    position = allowed.len();
                    furthest = Some((child, child.tag_name().name()));
                }
                continue;
            };
            let Some(index) = allowed.iter().position(|c| c.name == child_name) else {
                self.invalid(
                    child,
                    child_name,
                    format!("<{child_name}> is not allowed inside <{name}>."),
                );
                continue;
            };
            let first = seen.insert(child_name);
            if !first && !allowed[index].repeats {
                self.invalid(
                    child,
                    child_name,
                    format!("<{name}> can have only one <{child_name}>."),
                );
            } else if index < position && !order_reported {
                order_reported = true;
                // Blame the element that came too early, not the ones after it.
                let (early, early_name) = furthest.unwrap_or((child, child_name));
                self.invalid(
                    early,
                    early_name,
                    format!(
                        "<{early_name}> comes before <{child_name}> inside <{name}>. The order is \
                         {}, then any extensions.",
                        allowed
                            .iter()
                            .map(|c| c.name)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                );
            }
            if index > position || furthest.is_none() {
                furthest = Some((child, child_name));
            }
            position = position.max(index);
        }
        for required in allowed.iter().filter(|child| child.required) {
            if !seen.contains(required.name) {
                self.invalid(
                    node,
                    required.name,
                    format!("<{name}> is missing its <{}> element.", required.name),
                );
            }
        }
    }

    fn check_adlcp_attribute(&mut self, node: Node, key: &str, value: &str) {
        let standard = self.standard_name();
        let scorm_type = self.scorm_type();
        // The 2nd edition had persistState. The 4th added sharedDataGlobalToSystem.
        let flag = match self.standard {
            Standard::Scorm2004Second => Some("persistState"),
            Standard::Scorm2004Fourth => Some("sharedDataGlobalToSystem"),
            _ => None,
        };
        if key == scorm_type {
            if !matches!(value, "sco" | "asset") {
                self.invalid(
                    node,
                    key,
                    format!("adlcp:{key} is \"{value}\" but must be sco or asset."),
                );
            }
        } else if flag == Some(key) {
            if let Some(wanted) = Kind::Bool.problem(value) {
                self.invalid(
                    node,
                    key,
                    format!("adlcp:{key} is \"{value}\" but must be {wanted}."),
                );
            }
        } else {
            let hint = if key.eq_ignore_ascii_case(scorm_type) {
                format!(" It is spelled {scorm_type}, with those capitals.")
            } else {
                String::new()
            };
            self.invalid(
                node,
                key,
                format!("{standard} has no attribute named adlcp:{key}.{hint}"),
            );
        }
    }

    fn check_adlcp_element(&mut self, node: Node) {
        let name = node.tag_name().name();
        let value = text(node);
        let trimmed = value.trim();
        let max_length = match name {
            "location" => 2000,
            "prerequisites" | "masteryscore" => 200,
            "maxtimeallowed" => 13,
            "datafromlms" => 255,
            "timelimitaction" | "schema" | "schemaversion" => usize::MAX,
            _ => {
                self.invalid(
                    node,
                    name,
                    format!("SCORM 1.2 has no element named <adlcp:{name}>."),
                );
                return;
            }
        };
        let length = value.chars().count();
        let problem = if length > max_length {
            Some(format!(
                "is {length} characters long. The limit is {max_length}"
            ))
        } else {
            match name {
                "prerequisites" if node.attribute("type") != Some("aicc_script") => {
                    Some("must have type=\"aicc_script\"".into())
                }
                "timelimitaction"
                    if !matches!(
                        value.as_str(),
                        "exit,message"
                            | "exit,no message"
                            | "continue,message"
                            | "continue,no message"
                    ) =>
                {
                    Some(format!(
                        "is \"{value}\" but must be \"exit,message\", \"exit,no message\", \
                         \"continue,message\" or \"continue,no message\""
                    ))
                }
                // Authoring tools write these two empty to mean "not set".
                "masteryscore" if !trimmed.is_empty() && !is_score(trimmed) => Some(format!(
                    "is \"{trimmed}\" but must be a number from 0 to 100"
                )),
                "maxtimeallowed" if !trimmed.is_empty() && !is_timespan(trimmed) => Some(format!(
                    "is \"{trimmed}\" but must be a time like 0001:30:00"
                )),
                "schema" if trimmed != "ADL SCORM" => {
                    Some(format!("is \"{trimmed}\" but must be \"ADL SCORM\""))
                }
                "schemaversion" if trimmed != "1.2" => {
                    Some(format!("is \"{trimmed}\" but must be \"1.2\""))
                }
                _ => None,
            }
        };
        if let Some(problem) = problem {
            self.invalid(node, name, format!("<adlcp:{name}> {problem}."));
        }
    }

    fn check_adlcp_2004_element(&mut self, node: Node) {
        let name = node.tag_name().name();
        let known = [
            "location",
            "dataFromLMS",
            "timeLimitAction",
            "completionThreshold",
        ];
        let shared_data = matches!(name, "data" | "map");
        if !known.contains(&name) && !(shared_data && is_4th(self.standard)) {
            // The <adlcp:data> around it is reported already.
            if name == "map"
                && node
                    .parent()
                    .is_some_and(|parent| parent.has_tag_name((self.adlcp(), "data")))
            {
                return;
            }
            let hint = if shared_data {
                " The 4th edition added it.".into()
            } else {
                known
                    .iter()
                    .find(|known| known.eq_ignore_ascii_case(name))
                    .map(|known| format!(" It is spelled {known}, with those capitals."))
                    .unwrap_or_default()
            };
            self.invalid(
                node,
                name,
                format!("This edition of SCORM has no element named <adlcp:{name}>.{hint}"),
            );
            return;
        }
        let value = text(node);
        if name == "completionThreshold"
            && !is_4th(self.standard)
            && node.attribute("completedByMeasure").is_some()
        {
            self.invalid(
                node,
                name,
                "This is how the 4th edition writes a completion threshold. Before that, the \
                 number goes inside the element, as in \
                 <adlcp:completionThreshold>0.8</adlcp:completionThreshold>."
                    .into(),
            );
            return;
        }
        let kind = match name {
            "timeLimitAction" => Kind::Words(&[
                "exit,message",
                "exit,no message",
                "continue,message",
                "continue,no message",
            ]),
            "completionThreshold" if !is_4th(self.standard) => Kind::Number(0.0, 1.0),
            _ => Kind::Text,
        };
        if let Some(wanted) = kind.problem(&value) {
            let value = value.trim();
            self.invalid(
                node,
                name,
                format!("<adlcp:{name}> is \"{value}\" but must be {wanted}."),
            );
        }
        let length = value.chars().count();
        if name == "dataFromLMS" && length > 4000 {
            self.advise(
                Code::ManifestInvalid,
                node,
                name,
                format!(
                    "<adlcp:{name}> is {length} characters long. An LMS has to keep only 4000."
                ),
            );
        }
        let attributes: &[scorm2004::Attribute] = match name {
            "completionThreshold" if is_4th(self.standard) => scorm2004::COMPLETION_THRESHOLD,
            "map" => scorm2004::DATA_MAP,
            _ => &[],
        };
        self.check_kinds(node, &format!("adlcp:{name}"), attributes);
        if name == "completionThreshold" && is_4th(self.standard) && !value.trim().is_empty() {
            let value = value.trim();
            self.advise(
                Code::ManifestInvalid,
                node,
                name,
                format!(
                    "The 4th edition ignores the \"{value}\" inside <adlcp:{name}>. Use \
                     completedByMeasure=\"true\" minProgressMeasure=\"{value}\"."
                ),
            );
        }
        if name == "data" {
            let adlcp = self.adlcp();
            self.check_children(node, "adlcp:data", &[some("map")], Some(adlcp));
        }
    }

    // SCORM rules beyond the schema

    fn check_package_metadata(&mut self, root: Node) {
        let metadata = self.child(root, "metadata");
        let versions: &[&str] = match self.standard {
            Standard::Scorm2004Second => &["CAM 1.3"],
            Standard::Scorm2004Third => &["2004 3rd Edition"],
            Standard::Scorm2004Fourth => &["2004 4th Edition", "2004 3rd Edition", "CAM 1.3"],
            _ => &["1.2"],
        };
        let mut missing = Vec::new();
        for (name, expected) in [("schema", &["ADL SCORM"][..]), ("schemaversion", versions)] {
            let node = metadata.and_then(|metadata| {
                self.child(metadata, name).or_else(|| {
                    metadata
                        .children()
                        .find(|child| child.has_tag_name((self.adlcp(), name)))
                })
            });
            match node {
                None => missing.push(format!("<{name}>{}</{name}>", expected[0])),
                Some(node) if self.is(node, name) && !expected.contains(&text(node).trim()) => {
                    let found = text(node).trim().to_string();
                    self.invalid(
                        node,
                        name,
                        format!(
                            "<{name}> is \"{found}\" but must be \"{}\".",
                            expected.join("\" or \"")
                        ),
                    );
                }
                Some(_) => {}
            }
        }
        if !missing.is_empty() {
            // SCORM 2004 requires both (Content Aggregation Model, 3.4.1).
            let severity = if self.is_2004() {
                Severity::Error
            } else {
                Severity::Warning
            };
            self.add(
                Code::MetadataMissing,
                severity,
                metadata.unwrap_or(root),
                "metadata",
                format!(
                    "The manifest's <metadata> should say which standard it follows. Add {}.",
                    missing.join(" and ")
                ),
            );
        }
    }

    fn check_identifiers<'n>(&mut self, document: &'n Document) -> Identifiers<'n> {
        let mut first_lines = HashMap::new();
        let mut ids = Identifiers::default();
        for node in document.descendants() {
            let Some(name) = self.imscp_name(node) else {
                continue;
            };
            if !matches!(name, "manifest" | "organization" | "item" | "resource") {
                continue;
            }
            let Some(raw) = node.attribute("identifier") else {
                ids.incomplete |= name == "resource";
                continue;
            };
            let id = raw.trim();
            if !is_xml_id(raw) {
                self.add(
                    Code::IdentifierInvalid,
                    Severity::Error,
                    node,
                    raw,
                    format!(
                        "\"{raw}\" is not a legal identifier. It must start with a letter or \
                         underscore, then use only letters, digits, dots, hyphens and underscores."
                    ),
                );
            }
            let line = self.lines.number(node.range().start);
            if let Some(first) = first_lines.get(id) {
                self.add(
                    Code::IdentifierDuplicate,
                    Severity::Error,
                    node,
                    raw,
                    format!("The identifier \"{raw}\" is already used on line {first}."),
                );
            } else {
                first_lines.insert(id, line);
            }
            match name {
                "resource" => {
                    ids.resources.entry(id).or_insert(node);
                }
                "manifest" => {
                    ids.manifests.insert(id);
                }
                _ => {}
            }
        }
        ids.incomplete |= self.child(document.root_element(), "resources").is_none();
        ids
    }

    /// Follows a file reference made on `node`. Returns where it leads, and
    /// whether the file is there in some form.
    fn follow(&mut self, node: Node, href: &str) -> (Target, bool) {
        let mut bases: Vec<&str> = node
            .ancestors()
            .filter_map(|ancestor| ancestor.attribute((XML, "base")))
            .collect();
        bases.reverse();
        let target = paths::resolve(&self.folder, &bases, href);
        let (path, suffix) = match &target {
            Target::External(_) => return (target, true),
            Target::Outside => {
                if self.reported_paths.insert(href.into()) {
                    self.add(
                        Code::ReferenceOutsidePackage,
                        Severity::Error,
                        node,
                        href,
                        format!("\"{href}\" leads outside the package."),
                    );
                }
                return (target, false);
            }
            Target::Inside { path, suffix } => (path.clone(), suffix.clone()),
        };
        if href.contains('\\') && self.reported_paths.insert(format!("\\{path}")) {
            self.add(
                Code::PathIllegalCharacter,
                Severity::Error,
                node,
                href,
                format!("\"{href}\" uses backslashes. Web addresses need forward slashes."),
            );
        }

        // The usual reading first. After it, names that hold a literal "%", "?"
        // or "#", which should have been encoded but do match a file.
        let decoded = paths::decode(&path).unwrap_or_else(|| path.clone());
        let literal = format!("{path}{suffix}");
        let mut other_case = None;
        for candidate in [&decoded, &path, &literal] {
            match self.package.lookup(candidate) {
                Lookup::Exact { .. } => return (target, true),
                Lookup::OtherCase(actual) => {
                    other_case.get_or_insert_with(|| actual.to_string());
                }
                Lookup::Missing => {}
            }
        }
        let exists = other_case.is_some();
        if self.reported_paths.insert(decoded.clone()) {
            let (code, message) = match other_case {
                Some(actual) => (
                    Code::FileCaseMismatch,
                    format!(
                        "The manifest says \"{decoded}\" but the file is \"{actual}\". This works \
                         on Windows and fails on many servers."
                    ),
                ),
                None => (
                    Code::FileMissing,
                    format!(
                        "\"{decoded}\" is listed in the manifest but is not in the package. Export \
                         the course again, or add the file to the package."
                    ),
                ),
            };
            self.add(code, Severity::Error, node, &decoded, message);
        }
        (target, exists)
    }

    /// Checks every file the manifest names, whether or not an item uses it.
    fn check_files(&mut self, document: &Document) {
        for node in document.descendants().filter(Node::is_element) {
            if node.has_tag_name((self.adlcp(), "location")) {
                let location = text(node);
                if !location.trim().is_empty() {
                    self.follow(node, &location);
                }
            } else if self.is(node, "file")
                && let Some(href) = node.attribute("href")
            {
                if href.trim().is_empty() {
                    self.invalid(node, "href", "This <file> has an empty href.".into());
                } else {
                    self.follow(node, href);
                }
            }
        }
        // Resources come second so that a file named in both places is
        // reported on its <file> line. An empty href on a resource matters
        // only if an item uses it.
        for resource in self.all(document, "resource") {
            if let Some(href) = resource.attribute("href")
                && !href.trim().is_empty()
            {
                self.follow(resource, href);
            }
        }
    }

    fn check_launch(&mut self, document: &Document, ids: &Identifiers) {
        let organizations = self.all(document, "organization");
        self.check_organizations(document);
        for organization in &organizations {
            self.check_title(*organization, "organization");
            let group = self.group(*organization);
            self.report.organizations.push(group);
        }

        let mut checked_resources = HashSet::new();
        let mut dead_leaves = Vec::new();
        let mut any_reference = false;
        let mut modules = HashMap::new();
        for item in self.all(document, "item") {
            self.check_title(item, "item");
            if self.child(item, "item").is_some() {
                modules.insert(item.id(), self.report.modules.len());
                let group = self.group(item);
                self.report.modules.push(group);
            }
            let Some(reference) = item.attribute("identifierref") else {
                let is_leaf = self.child(item, "item").is_none();
                if is_leaf && !has_similar_attribute(item, "identifierref") {
                    dead_leaves.push(item);
                } else if is_leaf {
                    any_reference = true;
                }
                continue;
            };
            any_reference = true;
            if self.is_2004()
                && let Some(inner) = self.child(item, "item")
            {
                let id = inner.attribute("identifier").unwrap_or("item");
                self.invalid(
                    item,
                    "identifierref",
                    format!(
                        "This item opens a resource and also holds the item \"{id}\". In SCORM \
                         2004 only an item with no items inside it may open something."
                    ),
                );
                continue;
            }
            let Some(&resource) = ids.resources.get(reference.trim()) else {
                self.unresolved(item, reference, ids);
                continue;
            };
            let first_use = checked_resources.insert(resource.id());
            if let Some(mut launch) = self.launch_item(item, resource, first_use) {
                launch.modules = item
                    .ancestors()
                    .skip(1)
                    .filter_map(|around| modules.get(&around.id()).copied())
                    .collect();
                launch.modules.reverse();
                self.launches.insert(item.id(), self.report.items.len());
                self.report.items.push(launch);
            }
        }
        for dependency in self.all(document, "dependency") {
            if let Some(reference) = dependency.attribute("identifierref")
                && !ids.resources.contains_key(reference.trim())
            {
                self.unresolved(dependency, reference, ids);
            }
        }

        let root = document.root_element();
        if any_reference {
            for item in dead_leaves {
                let id = item.attribute("identifier").unwrap_or("item");
                self.advise(
                    Code::LaunchMissing,
                    item,
                    id,
                    "This item has nothing to open and no items inside it.".into(),
                );
            }
        } else if let Some(node) = self.child(root, "organizations") {
            let node = organizations.first().copied().unwrap_or(node);
            self.add(
                Code::LaunchMissing,
                Severity::Error,
                node,
                node.attribute("identifier").unwrap_or("organizations"),
                "No item in this package opens anything, so there is no course to play.".into(),
            );
        }
    }

    fn check_organizations(&mut self, document: &Document) {
        for organizations in self.all(document, "organizations") {
            let children: Vec<_> = organizations
                .children()
                .filter(|child| self.is(*child, "organization"))
                .collect();
            let is_top = organizations.parent() == Some(document.root_element());
            let default = organizations.attribute("default");
            let chosen = match default {
                Some(default) => {
                    let found = children.iter().find(|child| {
                        child.attribute("identifier").map(str::trim) == Some(default.trim())
                    });
                    let any_unnamed = children
                        .iter()
                        .any(|child| child.attribute("identifier").is_none());
                    // With no organizations at all, that is the finding.
                    if found.is_none() && !children.is_empty() && !any_unnamed {
                        self.add(
                            Code::ReferenceUnresolved,
                            Severity::Error,
                            organizations,
                            default,
                            format!(
                                "The default organization is \"{default}\", but no organization \
                                 has that identifier."
                            ),
                        );
                    }
                    found.copied()
                }
                None => {
                    if children.len() > 1 && !has_similar_attribute(organizations, "default") {
                        self.advise(
                            Code::ManifestInvalid,
                            organizations,
                            "default",
                            "There is more than one organization and no default, so systems may \
                             play different ones."
                                .into(),
                        );
                    }
                    None
                }
            };
            if is_top && self.report.default_organization.is_none() {
                self.report.default_organization = chosen
                    .or_else(|| children.first().copied())
                    .and_then(|node| node.attribute("identifier"))
                    .map(Into::into);
            }
        }
    }

    fn check_title(&mut self, node: Node, name: &str) {
        let title = self.child(node, "title");
        if title.is_none_or(|title| text(title).trim().is_empty()) {
            self.advise(
                Code::ManifestInvalid,
                node,
                "title",
                format!("This <{name}> has no title, so learners may see a blank entry."),
            );
        }
    }

    fn unresolved(&mut self, node: Node, reference: &str, ids: &Identifiers) {
        // An item can also stand for a whole manifest inside this one. And if
        // a resource has lost its identifier, that is the finding.
        if ids.manifests.contains(reference.trim()) || ids.incomplete {
            return;
        }
        self.add(
            Code::ReferenceUnresolved,
            Severity::Error,
            node,
            reference,
            format!("This points to \"{reference}\", but no resource has that identifier."),
        );
    }

    /// Checks the resource behind an item and describes how to launch it.
    fn launch_item(&mut self, item: Node, resource: Node, first_use: bool) -> Option<LaunchItem> {
        let id = resource.attribute("identifier").unwrap_or_default();
        let href = resource.attribute("href").unwrap_or_default();
        if href.trim().is_empty() {
            if first_use && !(href.is_empty() && has_misspelled_href(resource)) {
                self.add(
                    Code::LaunchMissing,
                    Severity::Error,
                    resource,
                    id,
                    format!("An item opens the resource \"{id}\", but it has no launch file."),
                );
            }
            return None;
        }
        let scorm_type = resource.attribute((self.adlcp(), self.scorm_type()));
        if first_use {
            if scorm_type.is_none() && !has_similar_attribute(resource, self.scorm_type()) {
                self.advise(
                    Code::ManifestInvalid,
                    resource,
                    self.scorm_type(),
                    format!("The resource \"{id}\" doesn't say if it is a sco or an asset."),
                );
            }
            if let Some(kind) = resource.attribute("type")
                && kind != "webcontent"
            {
                self.advise(
                    Code::ManifestInvalid,
                    resource,
                    "type",
                    format!("The type of the resource \"{id}\" is \"{kind}\", not \"webcontent\"."),
                );
            }
        }
        // Any problem with the reference itself is already reported.
        let (target, exists) = self.follow(resource, href);
        let url = match target {
            Target::External(url) => url,
            Target::Outside => return None,
            Target::Inside { path, suffix } => {
                let decoded = paths::decode(&path).unwrap_or_else(|| path.clone());
                if first_use && let Lookup::Exact { size: 0 } = self.package.lookup(&decoded) {
                    self.add(
                        Code::LaunchNotLoadable,
                        Severity::Error,
                        resource,
                        &decoded,
                        format!("The launch file \"{decoded}\" is empty."),
                    );
                }
                format!("{path}{suffix}")
            }
        };
        if !exists {
            return None;
        }
        let adlcp = |name: &str| {
            item.children()
                .find(|child| child.has_tag_name((self.adlcp(), name)))
                .map(text)
        };
        // SCORM 2004 says these with sequencing.
        let only_12 = |name: &str| adlcp(name).filter(|_| !self.is_2004());
        let organization = item
            .ancestors()
            .find(|ancestor| self.is(*ancestor, "organization"))
            .and_then(|node| node.attribute("identifier"));
        Some(LaunchItem {
            identifier: item.attribute("identifier").unwrap_or_default().into(),
            organization: organization.unwrap_or_default().into(),
            title: self.child(item, "title").map(text),
            href: paths::add_parameters(&url, item.attribute("parameters").unwrap_or_default()),
            scorm_type: scorm_type.map(Into::into),
            prerequisites: only_12("prerequisites"),
            mastery_score: only_12("masteryscore"),
            max_time_allowed: only_12("maxtimeallowed"),
            time_limit_action: adlcp("timelimitaction").or_else(|| adlcp("timeLimitAction")),
            data_from_lms: adlcp("datafromlms").or_else(|| adlcp("dataFromLMS")),
            modules: Vec::new(),
            activity: None,
        })
    }

    fn group(&self, node: Node) -> Group {
        Group {
            identifier: node.attribute("identifier").unwrap_or_default().into(),
            title: self.child(node, "title").map(text),
        }
    }
}

#[derive(Default)]
struct Identifiers<'n> {
    resources: HashMap<&'n str, Node<'n, 'n>>,
    manifests: HashSet<&'n str>,
    /// A resource has no identifier, or there are no resources at all.
    incomplete: bool,
}

fn name_in<'n>(node: Node<'n, '_>, namespace: Option<&str>) -> Option<&'n str> {
    (node.is_element() && node.tag_name().namespace() == namespace).then(|| node.tag_name().name())
}

/// The first element nested deeper than [`MAX_DEPTH`].
pub(crate) fn too_deep<'n, 'i>(document: &'n Document<'i>) -> Option<Node<'n, 'i>> {
    let mut depths = HashMap::from([(document.root().id(), 0)]);
    document.descendants().find(|node| {
        let depth = node.parent().map_or(0, |parent| depths[&parent.id()] + 1);
        depths.insert(node.id(), depth);
        node.is_element() && depth > MAX_DEPTH
    })
}

pub(crate) fn text(node: Node) -> String {
    node.children()
        .filter(Node::is_text)
        .filter_map(|child| child.text())
        .collect()
}

/// True if the attribute is there, or is there with the wrong case or
/// namespace. The wrong spelling is its own finding.
pub fn has_similar_attribute(node: Node, name: &str) -> bool {
    node.attributes()
        .any(|attribute| attribute.name().eq_ignore_ascii_case(name))
}

fn has_misspelled_href(node: Node) -> bool {
    node.attribute("href").is_none() && has_similar_attribute(node, "href")
}

/// An XML name without a colon, which is what `xsd:ID` allows.
pub fn is_xml_id(id: &str) -> bool {
    let is_start = |c: char| {
        matches!(c,
            'A'..='Z' | '_' | 'a'..='z' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}'
            | '\u{f8}'..='\u{2ff}' | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}'
            | '\u{200c}'..='\u{200d}' | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}'
            | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}'
            | '\u{10000}'..='\u{effff}')
    };
    let is_rest = |c: char| {
        is_start(c)
            || matches!(c,
                '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}')
    };
    id.starts_with(is_start) && id.chars().all(is_rest)
}

fn is_score(value: &str) -> bool {
    value.chars().all(|c| c.is_ascii_digit() || c == '.')
        && value
            .parse::<f64>()
            .is_ok_and(|score| (0.0..=100.0).contains(&score))
}

/// `HHHH:MM:SS.SS`, with two to four hour digits and an optional fraction.
fn is_timespan(value: &str) -> bool {
    let digits = |part: &str, sizes: std::ops::RangeInclusive<usize>| {
        sizes.contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit())
    };
    let parts: Vec<&str> = value.split(':').collect();
    let [hours, minutes, seconds] = parts[..] else {
        return false;
    };
    let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, "0"));
    digits(hours, 2..=4)
        && digits(minutes, 2..=2)
        && digits(whole, 2..=2)
        && digits(fraction, 1..=2)
}
