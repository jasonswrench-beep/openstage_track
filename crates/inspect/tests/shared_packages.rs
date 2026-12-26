//! Runs the project's shared test packages, `test-packages/scorm*`, and
//! compares every finding with the hand-written `expected.json`.

use std::{fs, path::Path};

use serde_json::Value;

#[test]
fn scorm_12_packages_give_exactly_the_expected_findings() {
    check("scorm12");
}

#[test]
fn scorm_2004_packages_give_exactly_the_expected_findings() {
    check("scorm2004");
}

fn check(standard: &str) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-packages")
        .join(standard);
    let expected: Value =
        serde_json::from_slice(&fs::read(folder.join("expected.json")).unwrap()).unwrap();
    let mut wrong = Vec::new();
    let packages = expected["packages"].as_array().unwrap();
    assert!(!packages.is_empty());

    for package in packages {
        let name = package["package"].as_str().unwrap();
        let report = openstage_inspect::inspect_file(folder.join(name)).unwrap();
        let found = serde_json::to_value(&report).unwrap();
        let findings = found["findings"].as_array().unwrap();
        if let Some(edition) = package.get("standard")
            && found["standard"] != *edition
        {
            wrong.push(format!("{name} was read as {}", found["standard"]));
        }
        let wanted = package["inspection"].as_array().unwrap();

        let matches = |found: &Value, wanted: &Value| {
            found["code"] == wanted["code"]
                && ["subject", "file", "line"]
                    .iter()
                    .all(|key| wanted[key].is_null() || found[key] == wanted[key])
        };
        if findings.len() != wanted.len()
            || !findings.iter().zip(wanted).all(|(f, w)| matches(f, w))
        {
            wrong.push(format!("{name}\n  wanted {wanted:?}\n  found {findings:?}"));
        }

        if let Some(launches) = package["launches"].as_array() {
            let wanted: Vec<_> = launches
                .iter()
                .map(|l| (l["item"].as_str().unwrap(), l["launch"].as_str().unwrap()))
                .collect();
            let found: Vec<_> = report
                .items
                .iter()
                .map(|item| (item.identifier.as_str(), item.href.as_str()))
                .collect();
            if found != wanted {
                wrong.push(format!("{name}\n  wanted {wanted:?}\n  found {found:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
