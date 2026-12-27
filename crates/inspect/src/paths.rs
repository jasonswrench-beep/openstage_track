//! Rules for file paths in the zip and file references in the manifest.

use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};

/// Why an entry name must not be unpacked, if it must not.
pub fn unsafe_reason(path: &str) -> Option<&'static str> {
    if path.starts_with('/') {
        Some("starts at the root of the disk")
    } else if has_drive(path) {
        Some("names a drive")
    } else if path.split('/').any(|part| part == "..") {
        Some("climbs out of its folder")
    } else if path.contains('\0') {
        Some("contains a null character")
    } else {
        None
    }
}

fn has_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Why Windows would refuse this path, if it would.
pub fn illegal_reason(path: &str) -> Option<String> {
    for part in path.split('/').filter(|part| !part.is_empty()) {
        if let Some(c) = part
            .chars()
            .find(|c| c.is_control() || r#"<>:"|?*\"#.contains(*c))
        {
            return Some(if c.is_control() {
                "contains a control character".into()
            } else {
                format!("contains the character {c}")
            });
        }
        if part != "." && part.ends_with(['.', ' ']) {
            return Some(format!("has a name ending in a dot or space (\"{part}\")"));
        }
        let stem = part.split('.').next().unwrap_or(part).trim_end();
        let upper = stem.to_ascii_uppercase();
        let numbered = upper
            .strip_prefix("COM")
            .or_else(|| upper.strip_prefix("LPT"));
        if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || numbered.is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'))
        {
            return Some(format!("uses the name {stem}, which Windows reserves"));
        }
    }
    None
}

/// Where a manifest reference leads.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// Outside the package on purpose, such as `https://example.com/`.
    External(String),
    /// Would leave the package folder.
    Outside,
    /// Inside the package.
    Inside {
        /// Path as written, still percent-encoded.
        path: String,
        /// The query and fragment, with their `?` or `#`.
        suffix: String,
    },
}

const PATH_ENCODE: &AsciiSet = &CONTROLS.add(b' ').add(b'%').add(b'?').add(b'#').add(b'"');

/// Turns a folder name from the zip into the start of a URL path.
pub fn encode_folder(folder: &str) -> String {
    utf8_percent_encode(folder, PATH_ENCODE).to_string()
}

pub fn decode(path: &str) -> Option<String> {
    percent_decode_str(path)
        .decode_utf8()
        .ok()
        .map(|p| p.into_owned())
}

/// Resolves `href` against `xml:base` values, outermost first. `folder` is the
/// manifest's own folder, empty or ending in `/`.
pub fn resolve(folder: &str, bases: &[&str], href: &str) -> Target {
    let mut current = folder.to_string();
    let mut external: Option<String> = None;
    for (index, reference) in bases.iter().chain([&href]).enumerate() {
        let reference = reference.trim().replace('\\', "/");
        let is_href = index == bases.len();
        if has_scheme(&reference) || reference.starts_with("//") {
            external = Some(reference);
        } else if let Some(base) = &mut external {
            // Good enough to show the author; nothing is fetched.
            let keep = base.rfind('/').map_or(base.len(), |i| i + 1);
            base.truncate(keep);
            base.push_str(&reference);
        } else {
            if reference.starts_with('/') || has_drive(&reference) {
                return Target::Outside;
            }
            let split = reference.find(['?', '#']).unwrap_or(reference.len());
            let (path, suffix) = reference.split_at(split);
            let keep = current.rfind('/').map_or(0, |i| i + 1);
            current.truncate(keep);
            current.push_str(path);
            if is_href {
                return match normalize(&current) {
                    Some(path) => Target::Inside {
                        path,
                        suffix: suffix.into(),
                    },
                    None => Target::Outside,
                };
            }
        }
    }
    external.map_or(Target::Outside, Target::External)
}

fn has_scheme(reference: &str) -> bool {
    reference.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

/// Removes `.` and `..`, also when percent-encoded. `None` if the path climbs
/// above the package root.
fn normalize(path: &str) -> Option<String> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part.to_ascii_lowercase().replace("%2e", ".").as_str() {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// Adds an item's `parameters` to a launch URL, following the steps in the IMS
/// Content Packaging information model.
pub fn add_parameters(href: &str, parameters: &str) -> String {
    let parameters = parameters.trim_start_matches(['?', '&']);
    if parameters.is_empty() {
        href.into()
    } else if parameters.starts_with('#') {
        if href.contains('#') {
            href.into()
        } else {
            format!("{href}{parameters}")
        }
    } else {
        let joiner = if href.contains('?') { '&' } else { '?' };
        format!("{href}{joiner}{parameters}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(path: &str, suffix: &str) -> Target {
        Target::Inside {
            path: path.into(),
            suffix: suffix.into(),
        }
    }

    #[test]
    fn resolves_references() {
        assert_eq!(
            resolve("", &[], "a/./b/../c.html?x=1#y"),
            inside("a/c.html", "?x=1#y")
        );
        assert_eq!(
            resolve("pkg/", &["content/", "m1/"], "../a.html"),
            inside("pkg/content/a.html", "")
        );
        // A base without a trailing slash names a file, as in any URL.
        assert_eq!(resolve("", &["content"], "a.html"), inside("a.html", ""));
        assert_eq!(
            resolve("", &["https://example.com/x/"], "a.html"),
            Target::External("https://example.com/x/a.html".into())
        );
        for href in ["../a", "%2e%2E/a", "/a", "C:\\a", "a/../../b", "..\\a"] {
            assert_eq!(resolve("", &[], href), Target::Outside, "{href}");
        }
    }

    #[test]
    fn spots_paths_windows_refuses() {
        for path in [
            "a?.html",
            "a/b:c",
            "a./b",
            "x/con.txt",
            "LPT1",
            "a\\b",
            "a\tb",
        ] {
            assert!(illegal_reason(path).is_some(), "{path}");
        }
        for path in ["a b/c-d_é.html", "console.js", "com10", "a/b/"] {
            assert_eq!(illegal_reason(path), None, "{path}");
        }
    }

    #[test]
    fn adds_parameters() {
        assert_eq!(add_parameters("a.html", "?x=1"), "a.html?x=1");
        assert_eq!(add_parameters("a.html?y=2", "&x=1"), "a.html?y=2&x=1");
        assert_eq!(add_parameters("a.html", "#p2"), "a.html#p2");
        assert_eq!(add_parameters("a.html#p1", "#p2"), "a.html#p1");
        assert_eq!(add_parameters("a.html", ""), "a.html");
    }
}
