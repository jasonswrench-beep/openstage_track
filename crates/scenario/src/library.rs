//! Checks the profile library in the repository's `profiles` folder, whose files come from many people.
//! `profiles/README.md` tells them the same rules.

use std::path::Path;
use std::{fs, io};

use track_server::Profile;

use crate::builtin::{built_in_profiles, without_mark};
use crate::elements::{is_element, is_group, words_of};

const MAX_BYTES: usize = 20_000;
const MAX_NAME: usize = 40;
const MAX_DESCRIPTION: usize = 300;

/// Something to correct in one file of the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub file: String,
    /// Where it is, if it is a place that JSON itself can't be read past.
    pub line: Option<usize>,
    pub message: String,
}

/// Checks every file in the folder. Returns how many profiles there are and all that is wrong.
pub fn check_library(folder: &Path) -> io::Result<(usize, Vec<Problem>)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // A folder has no text to read, and is refused by its name.
        let bytes = if entry.file_type()?.is_file() {
            fs::read(entry.path())?
        } else {
            Vec::new()
        };
        files.push((name, bytes));
    }
    files.retain(|(name, _)| name != "README.md");
    files.sort();
    Ok((files.len(), check_files(&files)))
}

/// Checks files, given as name and content.
pub fn check_files(files: &[(String, Vec<u8>)]) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut others = built_in_profiles();
    for (file, bytes) in files {
        let mut say = |line: Option<usize>, message: String| {
            problems.push(Problem {
                file: file.clone(),
                line,
                message,
            });
        };
        if !file.ends_with(".json") {
            say(None, "This folder holds only .json profile files.".into());
            continue;
        }
        if bytes.len() > MAX_BYTES {
            say(
                None,
                format!(
                    "A profile may take {MAX_BYTES} bytes, and this is {}.",
                    bytes.len()
                ),
            );
            continue;
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            say(None, "The file is not saved as UTF-8 text.".into());
            continue;
        };
        match serde_json::from_str::<Profile>(without_mark(text)) {
            Ok(profile) => {
                for message in check_profile(file, &profile, &others) {
                    say(None, message);
                }
                others.push(profile);
            }
            Err(error) => say(
                Some(error.line()),
                format!("The file can't be read: {error}."),
            ),
        }
    }
    problems
}

fn check_profile(file: &str, profile: &Profile, others: &[Profile]) -> Vec<String> {
    let mut problems = Vec::new();
    let Profile {
        id,
        name,
        description,
        behavior,
    } = profile;

    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if id.is_empty() || !id.chars().all(plain) || id.starts_with('-') || id.ends_with('-') {
        problems.push(format!(
            "The id \"{id}\" may have only small letters, digits and hyphens between them."
        ));
    } else if file != format!("{id}.json") {
        problems.push(format!(
            "The id is \"{id}\", so the file must be named {id}.json."
        ));
    }
    for (field, text, max) in [
        ("name", name, MAX_NAME),
        ("description", description, MAX_DESCRIPTION),
    ] {
        let length = text.chars().count();
        if text.trim().is_empty() {
            problems.push(format!("The {field} is missing."));
        } else if length > max {
            problems.push(format!(
                "The {field} has {length} characters, and {max} is the most."
            ));
        }
        if text.trim() != text || text.chars().any(char::is_control) {
            problems.push(format!(
                "The {field} must be on one line, with no spaces at its ends."
            ));
        }
    }

    for other in others {
        if other.id == *id {
            problems.push(format!(
                "The id \"{id}\" is already taken by \"{}\".",
                other.name
            ));
        }
        if other.name.to_lowercase() == name.to_lowercase() {
            problems.push(format!(
                "The name \"{name}\" is already taken by {}.",
                other.id
            ));
        }
        if other.behavior == *behavior {
            problems.push(format!(
                "It behaves exactly like \"{}\" ({}), so it adds nothing.",
                other.name, other.id
            ));
        }
    }

    let unknown = |element: &str, field: &str| {
        format!(
            "\"{element}\" in {field} is not an element of SCORM 1.2 or 2004. Write an index as n."
        )
    };
    for (element, limit) in &behavior.limits {
        if !is_element(element) {
            problems.push(unknown(element, "limits"));
        }
        if *limit == 0 {
            problems.push(format!(
                "A limit of 0 for {element} keeps nothing. If the system lacks it, use unsupported."
            ));
        }
    }
    for element in &behavior.unsupported {
        if !is_element(element) && !is_group(element) {
            problems.push(unknown(element, "unsupported"));
        }
    }
    for change in &behavior.ignored_changes {
        if !is_element(&change.element) {
            problems.push(unknown(&change.element, "ignoredChanges"));
            continue;
        }
        let Some(words) = words_of(&change.element) else {
            continue;
        };
        for value in change.from.iter().chain(&change.to) {
            if !words.contains(&value.as_str()) {
                problems.push(format!(
                    "{} is never \"{value}\". It can be: {}.",
                    change.element,
                    words.join(", ")
                ));
            }
        }
    }
    problems
}
