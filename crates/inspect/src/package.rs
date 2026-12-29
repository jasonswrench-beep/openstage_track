//! Reads the zip. Everything here assumes the file may be hostile.

use std::{
    collections::{BTreeSet, HashMap},
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, BufReader, Read, Seek},
    path::Path,
};

use zip::ZipArchive;

use crate::{Code, Limits, Report, Severity, paths};

type Archive = ZipArchive<BufReader<File>>;

struct Entry {
    index: usize,
    /// Always with `/` between folders.
    path: String,
    size: u64,
    is_dir: bool,
}

pub struct Package {
    archive: Archive,
    entries: Vec<Entry>,
    by_path: HashMap<String, usize>,
    by_folded_path: HashMap<String, usize>,
}

pub enum Lookup<'a> {
    Exact { size: u64 },
    OtherCase(&'a str),
    Missing,
}

pub fn open_file(path: &Path) -> io::Result<File> {
    let file = File::open(path)?;
    if file.metadata()?.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::IsADirectory,
            "a package must be a zip file, not a folder",
        ));
    }
    Ok(file)
}

/// Whether this is an XML file and not a zip, going by its name and its beginning.
pub fn is_xml(path: &Path, file: &mut File) -> bool {
    path.extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("xml"))
        && !starts_as_zip(file)
}

/// Whether the file begins as zip files do. Leaves it at its beginning.
fn starts_as_zip(file: &mut File) -> bool {
    let mut start = [0; 2];
    let read = file.read_exact(&mut start);
    file.rewind().is_ok() && read.is_ok() && start == *b"PK"
}

impl Package {
    /// Opens the zip and checks its structure. Returns `None` when there is
    /// nothing further to look at.
    pub fn open(mut file: File, limits: &Limits, report: &mut Report) -> Option<Self> {
        let zip_error = |report: &mut Report, code, message| {
            report.add(code, Severity::Error, None, None, None, message);
        };
        let zipped = starts_as_zip(&mut file);
        let mut archive = match ZipArchive::new(BufReader::new(file)) {
            Ok(archive) => archive,
            Err(_) => {
                let message = if zipped {
                    "This zip file is damaged or incomplete, so it can't be opened. Export the \
                     course again, or download the file again."
                } else {
                    "This is not a zip file, whatever its name says. A course package is the zip \
                     file that the authoring tool exports."
                };
                zip_error(report, Code::ZipInvalid, message.into());
                return None;
            }
        };
        if archive.len() > limits.max_entries {
            let message = format!(
                "The zip has {} entries, and the limit is {}.",
                archive.len(),
                limits.max_entries
            );
            zip_error(report, Code::ZipLimitExceeded, message);
            return None;
        }
        if archive.has_duplicate_names() {
            let message = "The zip lists the same file name more than once.".into();
            zip_error(report, Code::ZipInvalid, message);
        }
        // Overlapping entries let a small zip unpack to a huge size.
        let overlap = match archive.has_overlapping_entries() {
            Ok(false) => None,
            Ok(true) => Some("entries in the zip overlap".to_string()),
            Err(error) => Some(error.to_string()),
        };

        if let Some(reason) = overlap {
            let message = format!("The zip is damaged: {reason}.");
            zip_error(report, Code::ZipInvalid, message);
            return None;
        }
        let mut package = Self::list(archive, limits, report);
        package.verify_contents(limits, report);
        Some(package)
    }

    /// Lists the entries and checks their names.
    fn list(mut archive: Archive, limits: &Limits, report: &mut Report) -> Self {
        let mut entries: Vec<Entry> = Vec::with_capacity(archive.len());
        let mut by_path = HashMap::new();
        let mut by_folded_path: HashMap<String, usize> = HashMap::new();
        let mut illegal_folders = Vec::new();

        for index in 0..archive.len() {
            let (raw, size, is_link) = match archive.by_index_raw(index) {
                Ok(entry) => (
                    entry_name(entry.name_raw()),
                    entry.size(),
                    entry
                        .unix_mode()
                        .is_some_and(|mode| mode & 0o170_000 == 0o120_000),
                ),
                Err(error) => {
                    let message = format!("Entry {} in the zip is damaged: {error}.", index + 1);
                    report.add(Code::ZipInvalid, Severity::Error, None, None, None, message);
                    continue;
                }
            };
            let slashed = raw.replace('\\', "/");
            let is_dir = slashed.ends_with('/');
            // Some tools store "./index.html".
            let path = slashed
                .split('/')
                .filter(|part| !part.is_empty() && *part != ".")
                .collect::<Vec<_>>()
                .join("/");

            if let Some(reason) = paths::unsafe_reason(&slashed) {
                report.entry_error(
                    Code::ZipUnsafePath,
                    &raw,
                    format!("The path \"{raw}\" {reason}, so it can't be unpacked safely."),
                );
            } else if is_link {
                report.entry_error(
                    Code::ZipUnsafePath,
                    &raw,
                    format!("\"{raw}\" is a link to another file, not a file."),
                );
            } else if is_dir {
                if let Some(reason) = paths::illegal_reason(&path) {
                    illegal_folders.push((path.clone(), reason));
                }
            } else {
                if let Some(reason) = paths::illegal_reason(&raw) {
                    let message =
                        format!("The path \"{raw}\" {reason}. Some systems can't store it.");
                    report.entry_error(Code::PathIllegalCharacter, &raw, message);
                }
                let length = path.chars().count();
                if length > limits.max_path_length {
                    report.add(
                        Code::PathTooLong,
                        Severity::Warning,
                        Some(&raw),
                        None,
                        Some(&raw),
                        format!(
                            "This path is {length} characters long. Paths over {} can fail once \
                             a server adds its own folder.",
                            limits.max_path_length
                        ),
                    );
                }
            }

            let position = entries.len();
            if !is_dir {
                if let Some(&first) = by_folded_path.get(&fold(&path)) {
                    let other = &entries[first].path;
                    if *other != path {
                        let message = format!(
                            "\"{raw}\" and \"{other}\" differ only in case, so one overwrites \
                             the other on Windows."
                        );
                        report.entry_error(Code::PathCaseCollision, &raw, message);
                    }
                }
                by_path.entry(path.clone()).or_insert(position);
                by_folded_path.entry(fold(&path)).or_insert(position);
            }
            entries.push(Entry {
                index,
                path,
                size,
                is_dir,
            });
        }
        report_empty_folders(illegal_folders, &entries, report);
        Self {
            archive,
            entries,
            by_path,
            by_folded_path,
        }
    }

    /// Reads every file once, without keeping it, to check its size and checksum.
    fn verify_contents(&mut self, limits: &Limits, report: &mut Report) {
        let mut remaining = limits.max_total_size;
        for entry in self.entries.iter().filter(|entry| !entry.is_dir) {
            let allowed = remaining.min(limits.max_file_size);
            let result = if entry.size > allowed {
                Err(CopyError::TooLarge)
            } else {
                copy_entry(&mut self.archive, entry.index, &mut io::sink(), allowed)
            };
            match result {
                Ok(size) => remaining -= size,
                Err(CopyError::TooLarge) => {
                    let message = format!(
                        "Unpacking \"{}\" would pass the limit of {} bytes for one file or {} \
                         for the package.",
                        entry.path, limits.max_file_size, limits.max_total_size
                    );
                    report.entry_error(Code::ZipLimitExceeded, &entry.path, message);
                    return;
                }
                Err(CopyError::Failed(error)) => {
                    let message =
                        format!("\"{}\" can't be read from the zip: {error}.", entry.path);
                    report.entry_error(Code::ZipInvalid, &entry.path, message);
                }
            }
        }
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter(|entry| !entry.is_dir)
            .map(|entry| entry.path.as_str())
    }

    pub fn lookup(&self, path: &str) -> Lookup<'_> {
        if let Some(&position) = self.by_path.get(path) {
            Lookup::Exact {
                size: self.entries[position].size,
            }
        } else if let Some(&position) = self.by_folded_path.get(&fold(path)) {
            Lookup::OtherCase(&self.entries[position].path)
        } else {
            Lookup::Missing
        }
    }

    /// Reads a small file into memory.
    pub fn read(&mut self, path: &str, max_size: u64) -> Result<Vec<u8>, CopyError> {
        let position = self.by_path[path];
        let mut bytes = Vec::new();
        let index = self.entries[position].index;
        copy_entry(&mut self.archive, index, &mut bytes, max_size)?;
        Ok(bytes)
    }
}

/// Reports folders whose names Windows refuses. One with something in it is left
/// out, because the same name is reported there.
fn report_empty_folders(
    mut illegal: Vec<(String, String)>,
    entries: &[Entry],
    report: &mut Report,
) {
    if illegal.is_empty() {
        return;
    }
    illegal.sort();
    illegal.dedup();
    let paths: BTreeSet<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
    for (path, reason) in illegal {
        let inside = format!("{path}/");
        let next = paths.range(inside.as_str()..).next();
        if next.is_some_and(|next| next.starts_with(&inside)) {
            continue;
        }
        let message = format!("The folder \"{path}\" {reason}. Some systems can't store it.");
        report.entry_error(Code::PathIllegalCharacter, &path, message);
    }
}

fn fold(path: &str) -> String {
    path.to_lowercase()
}

/// Some zip tools write UTF-8 names without marking them as UTF-8, so try that
/// before the zip default, code page 437.
fn entry_name(raw: &[u8]) -> String {
    match std::str::from_utf8(raw) {
        Ok(name) => name.into(),
        Err(_) => raw.iter().map(|&byte| cp437(byte)).collect(),
    }
}

fn cp437(byte: u8) -> char {
    const HIGH: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐\
                        └┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";
    if byte < 128 {
        byte.into()
    } else {
        HIGH.chars()
            .nth(usize::from(byte) - 128)
            .unwrap_or('\u{fffd}')
    }
}

pub enum CopyError {
    TooLarge,
    Failed(String),
}

/// Copies one entry, counting real bytes because the size a zip declares can
/// be a lie. The checksum is verified at the end of the entry.
fn copy_entry(
    archive: &mut Archive,
    index: usize,
    to: &mut impl io::Write,
    max_size: u64,
) -> Result<u64, CopyError> {
    let entry = archive
        .by_index(index)
        .map_err(|error| CopyError::Failed(error.to_string()))?;
    let copied = io::copy(&mut entry.take(max_size.saturating_add(1)), to)
        .map_err(|error| CopyError::Failed(error.to_string()))?;
    if copied > max_size {
        return Err(CopyError::TooLarge);
    }
    Ok(copied)
}

#[derive(Debug)]
#[non_exhaustive]
pub enum ExtractError {
    Io(io::Error),
    /// The destination already has something in it.
    DestinationNotEmpty,
    /// The zip is damaged, too large, or has paths that are not safe to write.
    Refused(String),
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "could not unpack the package: {error}"),
            Self::DestinationNotEmpty => f.write_str("the folder to unpack into is not empty"),
            Self::Refused(reason) => write!(f, "the package can't be unpacked safely: {reason}"),
        }
    }
}

impl std::error::Error for ExtractError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for ExtractError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Makes the folder, or makes sure that nothing is in it.
fn make_empty(folder: &Path) -> Result<(), ExtractError> {
    fs::create_dir_all(folder)?;
    if fs::read_dir(folder)?.next().is_some() {
        return Err(ExtractError::DestinationNotEmpty);
    }
    Ok(())
}

/// Unpacks a package into `destination`, which must be empty or not exist yet.
/// It stays empty for a cmi5 course structure without a zip.
///
/// The whole zip is checked before anything is written, and unsafe packages
/// are refused outright rather than unpacked in part. If writing itself fails,
/// for example on a full disk, files already written stay in `destination`.
pub fn extract_file(
    package: impl AsRef<Path>,
    destination: impl AsRef<Path>,
    limits: &Limits,
) -> Result<(), ExtractError> {
    let destination = destination.as_ref();
    let mut file = open_file(package.as_ref())?;
    if is_xml(package.as_ref(), &mut file) {
        return make_empty(destination);
    }
    let mut report = Report::default();
    let opened = Package::open(file, limits, &mut report);

    // Backslashes were already turned into folders, so they are harmless here.
    // Other illegal names are not: on Windows "a:b" writes to a hidden stream.
    let refused = report
        .findings
        .iter()
        .find(|finding| match finding.code {
            Code::PathTooLong => false,
            Code::PathIllegalCharacter => finding
                .subject
                .as_ref()
                .is_some_and(|path| paths::illegal_reason(&path.replace('\\', "/")).is_some()),
            _ => true,
        })
        .map(|finding| finding.message.clone());
    let mut package = match (opened, refused) {
        (Some(package), None) => package,
        (_, reason) => {
            return Err(ExtractError::Refused(
                reason.unwrap_or_else(|| "the zip can't be read".into()),
            ));
        }
    };

    make_empty(destination)?;
    let mut remaining = limits.max_total_size;
    for entry in &package.entries {
        let mut target = destination.to_path_buf();
        target.extend(entry.path.split('/'));
        if entry.is_dir {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        // Never follow or replace something that is already there.
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)?;
        let allowed = remaining.min(limits.max_file_size);
        match copy_entry(&mut package.archive, entry.index, &mut file, allowed) {
            Ok(size) => remaining -= size,
            Err(CopyError::TooLarge) => {
                return Err(ExtractError::Refused(format!(
                    "\"{}\" is too large",
                    entry.path
                )));
            }
            Err(CopyError::Failed(reason)) => {
                return Err(io::Error::other(reason).into());
            }
        }
    }
    Ok(())
}
