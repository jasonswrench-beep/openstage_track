//! Checks SCORM 1.2, SCORM 2004, cmi5 and xAPI course packages before OpenStage Track plays them.
//!
//! [`inspect_file`] reads a zip without writing anything to disk and returns a
//! [`Report`]: what is wrong with the package, and what it can launch.
//! [`extract_file`] unpacks a package for the local player. Both treat the
//! package as hostile input and work within [`Limits`].

mod activities;
mod cmi5;
mod manifest;
mod package;
mod paths;
pub mod scorm2004;
mod structure;
mod tincan;

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use serde::{Deserialize, Serialize};

pub use package::{ExtractError, extract_file};

/// The kind of problem found. Serialized in kebab case, such as
/// `file-case-mismatch`; these names are stable and safe to match on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Code {
    /// Not a readable zip, or an entry in it is damaged, encrypted or repeated.
    ZipInvalid,
    /// An entry would unpack outside the package folder, or is a link.
    ZipUnsafePath,
    /// The package is larger than [`Limits`] allows.
    ZipLimitExceeded,
    /// A path is too long for common systems.
    PathTooLong,
    /// A path has a character or name that some systems refuse.
    PathIllegalCharacter,
    /// Two files have names that differ only in case.
    PathCaseCollision,
    /// There is no `imsmanifest.xml`.
    ManifestMissing,
    /// `imsmanifest.xml` is in a subfolder.
    ManifestNotAtRoot,
    /// The manifest is not well-formed XML.
    ManifestMalformed,
    /// The manifest breaks its standard's schema or one of its rules.
    ManifestInvalid,
    /// The schema name or version is absent.
    MetadataMissing,
    /// An identifier is used more than once.
    IdentifierDuplicate,
    /// An identifier is not a legal XML ID.
    IdentifierInvalid,
    /// A reference points at an identifier that does not exist.
    ReferenceUnresolved,
    /// A file reference leads out of the package.
    ReferenceOutsidePackage,
    /// A referenced file is not in the package.
    FileMissing,
    /// A referenced file is present, but its name differs in case.
    FileCaseMismatch,
    /// An item, or the whole package, has nothing to launch.
    LaunchMissing,
    /// The launch file is present but empty.
    LaunchNotLoadable,
    /// The sequencing rules leave learners no way into a group of items.
    SequencingUnreachable,
    /// The launch address already uses a name that the launch itself adds.
    LaunchParameterConflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// Breaks the schema, or will stop the course working on some systems.
    Error,
    /// Worth fixing, but many systems will accept it.
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub code: Code,
    pub severity: Severity,
    /// One plain sentence for the course author.
    pub message: String,
    /// The package file to look in: the manifest for anything it declares,
    /// otherwise the zip entry. `None` when the problem is the zip itself.
    pub file: Option<String>,
    /// Line in `file`, from 1.
    pub line: Option<u32>,
    /// The path, identifier, element or attribute that is wrong.
    pub subject: Option<String>,
}

impl Finding {
    /// Whether [`extract_file`] refuses the package because of this.
    pub fn stops_unpacking(&self) -> bool {
        match self.code {
            Code::ZipInvalid
            | Code::ZipUnsafePath
            | Code::ZipLimitExceeded
            | Code::PathCaseCollision => true,
            // Backslashes are turned into folders, so they are harmless here. Other
            // illegal names are not: on Windows "a:b" writes to a hidden stream. With
            // a line, it is about an address in the manifest and not a name in the zip.
            Code::PathIllegalCharacter => {
                self.line.is_none()
                    && (self.subject.as_ref()).is_some_and(|path| {
                        paths::illegal_reason(&path.replace('\\', "/")).is_some()
                    })
            }
            _ => false,
        }
    }
}

/// The standard a package follows. The serialized names are stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Standard {
    #[serde(rename = "scorm-1.2")]
    Scorm12,
    #[serde(rename = "scorm-2004-2nd")]
    Scorm2004Second,
    #[serde(rename = "scorm-2004-3rd")]
    Scorm2004Third,
    #[serde(rename = "scorm-2004-4th")]
    Scorm2004Fourth,
    #[serde(rename = "cmi5")]
    Cmi5,
    #[serde(rename = "xapi")]
    Xapi,
}

/// An item that a learner can open. Optional strings are exactly as written in
/// the manifest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchItem {
    pub identifier: String,
    /// Identifier of the organization that holds the item.
    pub organization: String,
    pub title: Option<String>,
    /// URL relative to the package root, with `xml:base` and the item's
    /// `parameters` applied. Absolute if the manifest names an outside URL,
    /// which can have any scheme.
    pub href: String,
    /// `sco` or `asset`.
    pub scorm_type: Option<String>,
    pub prerequisites: Option<String>,
    pub mastery_score: Option<String>,
    pub max_time_allowed: Option<String>,
    pub time_limit_action: Option<String>,
    pub data_from_lms: Option<String>,
    /// SCORM only: places in [`Report::modules`] of the items around this one,
    /// outermost first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<usize>,
    /// Present for cmi5 and xAPI. There, `identifier` is the activity's ID and
    /// `organization` the course's.
    pub activity: Option<ActivityDetails>,
}

/// Part of a SCORM manifest that holds lessons.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub identifier: String,
    pub title: Option<String>,
}

/// What cmi5 and xAPI packages say about launching an activity.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityDetails {
    /// `AnyWindow` or `OwnWindow`.
    pub launch_method: Option<String>,
    /// The cmi5 rule for when the activity counts as satisfied.
    pub move_on: Option<String>,
    pub launch_parameters: Option<String>,
    pub entitlement_key: Option<String>,
    /// Places in [`CourseDetails::blocks`] of the blocks around the activity,
    /// outermost first.
    pub blocks: Vec<usize>,
}

/// The course that a cmi5 or xAPI package describes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseDetails {
    pub identifier: String,
    pub title: Option<String>,
    /// Every cmi5 block, in the order of the course structure.
    pub blocks: Vec<BlockDetails>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockDetails {
    pub identifier: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// `None` when there is no readable manifest to tell from.
    pub standard: Option<Standard>,
    /// Path of the manifest inside the package, if one was found.
    pub manifest: Option<String>,
    /// The organization to play when there is more than one.
    pub default_organization: Option<String>,
    /// Launchable items, in manifest order.
    pub items: Vec<LaunchItem>,
    /// Every SCORM organization, in manifest order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub organizations: Vec<Group>,
    /// Every SCORM item that holds other items, in manifest order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<Group>,
    /// The activity tree of each organization. Only for SCORM 2004.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub courses: Vec<scorm2004::Course>,
    /// Present for cmi5 and xAPI.
    pub course: Option<CourseDetails>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    fn add(
        &mut self,
        code: Code,
        severity: Severity,
        file: Option<&str>,
        line: Option<u32>,
        subject: Option<&str>,
        message: String,
    ) {
        self.findings.push(Finding {
            code,
            severity,
            message,
            file: file.map(Into::into),
            line,
            subject: subject.map(Into::into),
        });
    }

    /// Records an error about a zip entry.
    fn entry_error(&mut self, code: Code, entry: &str, message: String) {
        self.add(
            code,
            Severity::Error,
            Some(entry),
            None,
            Some(entry),
            message,
        );
    }
}

/// Caps on what a package may make this library do.
#[derive(Debug, Clone)]
pub struct Limits {
    pub max_entries: usize,
    /// Unpacked size of any one file, in bytes.
    pub max_file_size: u64,
    /// Unpacked size of the whole package, in bytes.
    pub max_total_size: u64,
    pub max_manifest_size: u64,
    /// Characters in a path inside the package. SCORM 1.2 sets no number; the
    /// default leaves room for a server folder within Windows' 260.
    pub max_path_length: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 50_000,
            max_file_size: 2 << 30,
            max_total_size: 4 << 30,
            max_manifest_size: 16 << 20,
            max_path_length: 200,
        }
    }
}

/// Inspects a package with the default [`Limits`]: a zip, or a cmi5 course
/// structure as an XML file by itself.
///
/// Problems with the package are findings. An `Err` means the file could not
/// be opened at all.
pub fn inspect_file(path: impl AsRef<Path>) -> io::Result<Report> {
    inspect_file_with(path, &Limits::default())
}

/// Inspects a package with the given limits.
pub fn inspect_file_with(path: impl AsRef<Path>, limits: &Limits) -> io::Result<Report> {
    let path = path.as_ref();
    let mut file = package::open_file(path)?;
    let mut report = Report::default();
    if package::is_xml(path, &mut file) {
        inspect_alone(path, file, limits, &mut report)?;
        return Ok(report);
    }
    if let Some(mut package) = package::Package::open(file, limits, &mut report) {
        if structure::holds_several(&package, &mut report) {
            return Ok(report);
        }
        match structure::choose(&package) {
            Standard::Cmi5 => cmi5::check(&mut package, limits, &mut report),
            Standard::Xapi => tincan::check(&mut package, limits, &mut report),
            _ => manifest::check(&mut package, limits, &mut report),
        }
    }
    Ok(report)
}

fn inspect_alone(path: &Path, file: File, limits: &Limits, report: &mut Report) -> io::Result<()> {
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy();
    let mut bytes = Vec::new();
    // One more than allowed, to tell a file that is too large.
    file.take(limits.max_manifest_size.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limits.max_manifest_size {
        report.entry_error(Code::ZipLimitExceeded, &name, manifest::too_large(limits));
    } else {
        cmi5::check_alone(&name, &bytes, report);
    }
    Ok(())
}
