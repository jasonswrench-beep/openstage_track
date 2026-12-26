//! The profile library: what is in it, and what its check says to people who add a file.

use std::path::Path;

use openstage_scenario::{check_files, check_library, profiles};

const GOOD: &str = r#"{ "id": "good", "name": "Good", "description": "Is fine.", "behavior": { "lengthIn": "bytes" } }"#;

/// What the check says about files, given as name and content.
fn said(files: &[(&str, &str)]) -> Vec<String> {
    let files: Vec<_> = files
        .iter()
        .map(|(name, text)| (name.to_string(), text.as_bytes().to_vec()))
        .collect();
    let problems = check_files(&files).into_iter();
    problems
        .map(|p| format!("{}: {}", p.file, p.message))
        .collect()
}

/// What it says about `GOOD` with one part replaced.
fn said_with(part: &str, other: &str) -> String {
    assert!(GOOD.contains(part));
    let said = said(&[("good.json", &GOOD.replace(part, other))]);
    assert_eq!(said.len(), 1, "{said:?}");
    said.into_iter().next().unwrap()
}

#[test]
fn the_library_is_fine_and_comes_with_track() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profiles");
    let (count, problems) = check_library(&folder).unwrap();
    assert_eq!(problems, []);
    assert_eq!(profiles().len(), 5 + count);
    assert!(profiles().iter().any(|p| p.id == "keeps-more-text"));
}

#[test]
fn every_built_in_profile_follows_the_same_rules() {
    for profile in &profiles()[..5] {
        // Under another id and name, all that is left to complain of is that it exists.
        let mut copy = profile.clone();
        copy.id = "copy".into();
        copy.name = "Copy".into();
        let text = serde_json::to_string(&copy).unwrap();
        let said = said(&[("copy.json", &text)]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("behaves exactly like"));
    }
}

#[test]
fn accepts_a_good_file() {
    assert_eq!(said(&[("good.json", GOOD)]), [""; 0]);
    assert_eq!(said(&[("good.json", &format!("\u{feff}{GOOD}"))]), [""; 0]);
}

#[test]
fn names_each_mistake() {
    let bytes = r#""lengthIn": "bytes""#;
    for (part, other, expected) in [
        (r#""good""#, r#""Good One""#, "small letters"),
        (r#""good""#, r#""other""#, "must be named other.json"),
        (r#""Good""#, r#""""#, "The name is missing"),
        (r#""Is fine.""#, r#""Is\nfine.""#, "on one line"),
        (r#""Good""#, r#""strict""#, "already taken by strict"),
        (
            bytes,
            r#""overLimit": "truncate""#,
            "behaves exactly like \"Cuts long text\"",
        ),
        (
            bytes,
            r#""lengthIn": "words""#,
            "can't be read: unknown variant `words`",
        ),
        (
            bytes,
            r#""lengthsIn": "bytes""#,
            "can't be read: unknown field `lengthsIn`",
        ),
        (
            bytes,
            r#""limits": { "cmi.suspended_data": 9 }"#,
            "\"cmi.suspended_data\" in limits",
        ),
        (
            bytes,
            r#""limits": { "cmi.interactions": 9 }"#,
            "\"cmi.interactions\" in limits",
        ),
        (
            bytes,
            r#""limits": { "cmi.suspend_data": 0 }"#,
            "keeps nothing",
        ),
        (
            bytes,
            r#""unsupported": ["cmi.objectives.0.id"]"#,
            "Write an index as n",
        ),
        (
            bytes,
            r#""ignoredChanges": [{ "element": "cmi.core.lesson_status", "to": ["complete"] }]"#,
            "never \"complete\"",
        ),
    ] {
        let said = said_with(part, other);
        assert!(said.contains(expected), "{said}");
    }
    let long = "x".repeat(301);
    assert!(said_with("Is fine.", &long).contains("301 characters"));
}

#[test]
fn compares_files_and_reports_all_problems_at_once() {
    let twin = GOOD.replace("good", "twin").replace("Good", "Twin");
    let said = said(&[
        ("good.json", GOOD),
        ("notes.txt", "hello"),
        ("twin.json", &twin),
    ]);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].starts_with("notes.txt: This folder holds only"));
    assert!(said[1].starts_with("twin.json: It behaves exactly like \"Good\""));
}
