//! Small packages built in memory, each with at most one thing wrong.

use std::{
    fs,
    io::{Cursor, Write},
    path::PathBuf,
};

use openstage_inspect::{
    Code, ExtractError, Limits, Report, Severity, extract_file, inspect_file, inspect_file_with,
};
use tempfile::TempDir;
use zip::{ZipWriter, write::SimpleFileOptions};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest identifier="COURSE" version="1.0"
    xmlns="http://www.imsproject.org/xsd/imscp_rootv1p1p2"
    xmlns:adlcp="http://www.adlnet.org/xsd/adlcp_rootv1p2">
  <metadata><schema>ADL SCORM</schema><schemaversion>1.2</schemaversion></metadata>
  <organizations default="ORG">
    <organization identifier="ORG">
      <title>Course</title>
      <item identifier="ITEM1" identifierref="RES1" parameters="?page=1">
        <title>Lesson</title>
        <adlcp:maxtimeallowed>0000:30:00</adlcp:maxtimeallowed>
        <adlcp:timelimitaction>exit,no message</adlcp:timelimitaction>
        <adlcp:masteryscore>80</adlcp:masteryscore>
      </item>
    </organization>
  </organizations>
  <resources>
    <resource identifier="RES1" type="webcontent" adlcp:scormtype="sco" href="index.html">
      <file href="index.html"/>
      <file href="media/logo.png"/>
      <dependency identifierref="SHARED"/>
    </resource>
    <resource identifier="SHARED" type="webcontent" adlcp:scormtype="asset">
      <file href="shared/style%20sheet.css"/>
    </resource>
  </resources>
</manifest>"#;

const FILES: [&str; 3] = ["index.html", "media/logo.png", "shared/style sheet.css"];

struct Fixture {
    folder: TempDir,
    package: PathBuf,
}

impl Fixture {
    fn from_bytes(bytes: &[u8]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let package = folder.path().join("course.zip");
        fs::write(&package, bytes).unwrap();
        Self { folder, package }
    }

    fn new(entries: &[(&str, &[u8])]) -> Self {
        Self::from_bytes(&zip(entries))
    }

    /// The good course with another manifest.
    fn with_manifest(manifest: impl AsRef<[u8]>) -> Self {
        let mut entries = vec![("imsmanifest.xml", manifest.as_ref())];
        entries.extend(FILES.map(|name| (name, b"content".as_slice())));
        Self::new(&entries)
    }

    /// The good course with one more file.
    fn with_entry(name: &str, content: &[u8]) -> Self {
        let mut entries = vec![("imsmanifest.xml", MANIFEST.as_bytes())];
        entries.extend(FILES.map(|name| (name, b"content".as_slice())));
        entries.push((name, content));
        Self::new(&entries)
    }

    fn inspect(&self) -> Report {
        inspect_file(&self.package).unwrap()
    }

    fn extract(&self) -> Result<PathBuf, ExtractError> {
        let to = self.folder.path().join("unpacked");
        extract_file(&self.package, &to, &Limits::default()).map(|()| to)
    }
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// Replaces bytes everywhere, for zips that a well-behaved writer won't make.
fn patch(bytes: &mut [u8], from: &[u8], to: &[u8]) {
    assert_eq!(from.len(), to.len());
    let mut count = 0;
    for at in 0..=bytes.len() - from.len() {
        if &bytes[at..at + from.len()] == from {
            bytes[at..at + from.len()].copy_from_slice(to);
            count += 1;
        }
    }
    assert!(count > 0);
}

fn codes(report: &Report) -> Vec<Code> {
    report.findings.iter().map(|f| f.code).collect()
}

/// Makes one edit to the good manifest and expects one finding.
#[track_caller]
fn edited(from: &str, to: &str, code: Code) -> openstage_inspect::Finding {
    assert_eq!(MANIFEST.matches(from).count(), 1, "{from}");
    let mut report = Fixture::with_manifest(MANIFEST.replace(from, to)).inspect();
    assert_eq!(codes(&report), [code], "{:#?}", report.findings);
    report.findings.remove(0)
}

#[test]
fn good_package_is_clean_and_describes_its_items() {
    let report = Fixture::with_manifest(MANIFEST).inspect();
    assert!(report.is_clean(), "{:#?}", report.findings);
    assert_eq!(report.default_organization.as_deref(), Some("ORG"));
    let [item] = &report.items[..] else {
        panic!("{:?}", report.items)
    };
    assert_eq!(item.href, "index.html?page=1");
    assert_eq!(item.title.as_deref(), Some("Lesson"));
    assert_eq!(item.scorm_type.as_deref(), Some("sco"));
    assert_eq!(item.mastery_score.as_deref(), Some("80"));
    assert_eq!(item.max_time_allowed.as_deref(), Some("0000:30:00"));
    assert_eq!(item.time_limit_action.as_deref(), Some("exit,no message"));
    assert_eq!(item.data_from_lms, None);
}

#[test]
fn lists_the_modules_around_each_item() {
    let item = MANIFEST.find("<item ").unwrap()..MANIFEST.find("</item>").unwrap() + 7;
    let lesson = &MANIFEST[item.clone()];
    let mut manifest = MANIFEST.to_string();
    manifest.replace_range(
        item,
        &format!(
            r#"<item identifier="OUTER"><title>Outer</title>
                 <item identifier="INNER"><title>Inner</title>{lesson}</item>
                 {}
               </item>
               {}"#,
            lesson.replace("ITEM1", "ITEM2"),
            lesson.replace("ITEM1", "ITEM3"),
        ),
    );
    let report = Fixture::with_manifest(manifest).inspect();
    assert!(report.is_clean(), "{:#?}", report.findings);
    let titles = |groups: &[openstage_inspect::Group]| -> Vec<_> {
        groups.iter().filter_map(|g| g.title.clone()).collect()
    };
    assert_eq!(titles(&report.organizations), ["Course"]);
    assert_eq!(titles(&report.modules), ["Outer", "Inner"]);
    let around: Vec<_> = report.items.iter().map(|item| &item.modules[..]).collect();
    assert_eq!(around, [&[0, 1][..], &[0], &[]]);
}

#[test]
fn a_scorm_2004_lesson_in_an_inner_manifest_has_an_activity_tree_too() {
    let outer = MANIFEST
        .replace("xsd/imscp_rootv1p1p2", "xsd/imscp_v1p1")
        .replace("imsproject.org", "imsglobal.org")
        .replace("adlcp_rootv1p2", "adlcp_v1p3")
        .replace("scormtype", "scormType")
        .replace(">1.2<", ">2004 3rd Edition<");
    let cut = |from: &str, to: &str| {
        &outer[outer.find(from).unwrap()..outer.find(to).unwrap() + to.len()]
    };
    let inner = cut("<metadata>", "</resources>").replace("ORG", "INNER");
    let inner = ["ITEM1", "RES1", "SHARED"].iter().fold(inner, |text, id| {
        text.replace(&format!("\"{id}\""), &format!("\"INNER-{id}\""))
    });
    let manifest = outer.replace(
        "</manifest>",
        &format!(r#"<manifest identifier="M2" version="1">{inner}</manifest></manifest>"#),
    );
    let report = Fixture::with_manifest(manifest).inspect();
    let found = report.items.iter().enumerate().map(|(at, item)| {
        let holds = |course: &&openstage_inspect::scorm2004::Course| course.root.find(at).is_some();
        let course = report.courses.iter().find(holds).unwrap();
        (item.identifier.as_str(), course.id.as_str())
    });
    let found: Vec<_> = found.collect();
    assert_eq!(found, [("ITEM1", "ORG"), ("INNER-ITEM1", "INNER")]);
}

#[test]
fn finds_one_missing_file() {
    let entries: Vec<(&str, &[u8])> = vec![
        ("imsmanifest.xml", MANIFEST.as_bytes()),
        ("index.html", b"x"),
        ("shared/style sheet.css", b"x"),
    ];
    let report = Fixture::new(&entries).inspect();
    assert_eq!(codes(&report), [Code::FileMissing]);
    let finding = &report.findings[0];
    assert_eq!(finding.severity, Severity::Error);
    assert_eq!(finding.subject.as_deref(), Some("media/logo.png"));
    assert_eq!(finding.file.as_deref(), Some("imsmanifest.xml"));
    assert_eq!(finding.line, Some(20));
}

#[test]
fn a_zip_without_a_manifest_says_what_it_seems_to_be() {
    let message = |names: &[&str]| {
        let entries: Vec<_> = names.iter().map(|name| (*name, b"x".as_slice())).collect();
        let report = Fixture::new(&entries).inspect();
        assert_eq!(codes(&report), [Code::ManifestMissing]);
        report.findings[0].message.clone()
    };
    let web = "published for the web";
    assert!(message(&["Course/start.html", "Course/files/a.js"]).contains(web));
    // A zip that learners download from the course is not the course.
    assert!(message(&["start.HTM", "files/handout.zip"]).contains(web));
    assert!(message(&["Out/course.zip", "read me.txt"]).contains("\"Out/course.zip\""));
    assert!(message(&["a.zip", "b.zip", "__MACOSX/._a.zip"]).contains("2 other zips"));
    assert!(message(&["notes.txt"]).contains("doesn't look like a course"));
    let aicc = [
        "index.html",
        "Course.AU",
        "Course.CRS",
        "Course.DES",
        "Course.CST",
    ];
    assert!(message(&aicc).contains("an AICC course"));
}

#[test]
fn a_zip_of_several_courses_says_how_many() {
    let inspect = |names: &[&str]| {
        let entries: Vec<_> = names.iter().map(|name| (*name, b"x".as_slice())).collect();
        Fixture::new(&entries).inspect()
    };
    let several = inspect(&[
        "All/one/imsmanifest.xml",
        // Part of the first course.
        "All/one/part/imsmanifest.xml",
        "All/one-b/cmi5.xml",
        "All/two/tincan.xml",
    ]);
    assert_eq!(codes(&several), [Code::ManifestNotAtRoot]);
    assert!(several.findings[0].message.contains("holds 3 courses"));
    assert_eq!(several.standard, None);

    let one = inspect(&["one/imsmanifest.xml", "one/part/imsmanifest.xml"]);
    assert!(
        one.findings[0]
            .message
            .contains("at \"one/imsmanifest.xml\"")
    );
}

#[test]
fn a_launch_file_named_twice_is_one_finding() {
    let missing = MANIFEST.replace("index.html", "start.html");
    let report = Fixture::with_manifest(missing).inspect();
    assert_eq!(codes(&report), [Code::FileMissing]);
    let wrong_case = MANIFEST.replace("index.html", "Index.html");
    let report = Fixture::with_manifest(wrong_case).inspect();
    assert_eq!(codes(&report), [Code::FileCaseMismatch]);
}

#[test]
fn finds_wrong_case() {
    let finding = edited("media/logo.png", "Media/logo.png", Code::FileCaseMismatch);
    assert_eq!(finding.subject.as_deref(), Some("Media/logo.png"));
    assert!(finding.message.contains("\"media/logo.png\""));
}

#[test]
fn finds_bad_identifiers() {
    edited(
        "<item identifier=\"ITEM1\"",
        "<item identifier=\"1ITEM\"",
        Code::IdentifierInvalid,
    );
    edited(
        "<item identifier=\"ITEM1\"",
        "<item identifier=\"ORG\"",
        Code::IdentifierDuplicate,
    );
    edited(
        "item identifier=\"ITEM1\" identifierref=\"RES1\"",
        "item identifier=\"ITEM1\" identifierref=\"RES9\"",
        Code::ReferenceUnresolved,
    );
    edited(
        "default=\"ORG\"",
        "default=\"ORG9\"",
        Code::ReferenceUnresolved,
    );
}

#[test]
fn finds_broken_schema_rules() {
    for (from, to) in [
        ("resource identifier=\"RES1\" ", "resource "),
        ("identifierref=\"RES1\"", "identifierRef=\"RES1\""),
        ("href=\"index.html\">", "HREF=\"index.html\">"),
        ("adlcp:scormtype=\"sco\"", "adlcp:scormType=\"sco\""),
        ("adlcp:scormtype=\"sco\"", "scormtype=\"sco\""),
        ("<title>Lesson</title>", "Lesson<title>Lesson</title>"),
        ("parameters=\"?page=1\"", "isvisible=\"yes\""),
        (">80<", ">120<"),
        ("0000:30:00", "30 minutes"),
        ("exit,no message", "exit"),
        (
            "adlcp:masteryscore>80</adlcp:masteryscore",
            "adlcp:mastery/",
        ),
        ("<schemaversion>1.2<", "<schemaversion>1.1<"),
        ("xsd/imscp_rootv1p1p2", "content"),
    ] {
        edited(from, to, Code::ManifestInvalid);
    }
    let long = format!("<title>{}</title>", "é".repeat(201));
    edited("<title>Lesson</title>", &long, Code::ManifestInvalid);
    let at_limit = MANIFEST.replace("Lesson", &"é".repeat(200));
    assert!(Fixture::with_manifest(at_limit).inspect().is_clean());
}

#[test]
fn finds_metadata_and_launch_problems() {
    let finding = edited("<schema>ADL SCORM</schema>", "", Code::MetadataMissing);
    assert_eq!(finding.severity, Severity::Warning);
    edited(" href=\"index.html\">", ">", Code::LaunchMissing);
    edited(" identifierref=\"RES1\"", "", Code::LaunchMissing);
    edited(
        "</item>",
        "</item><item identifier=\"ITEM2\"><title>Empty</title></item>",
        Code::LaunchMissing,
    );
}

#[test]
fn finds_references_that_leave_the_package() {
    for href in ["../../secret.txt", "/etc/passwd", "C:/Windows/win.ini"] {
        edited("media/logo.png", href, Code::ReferenceOutsidePackage);
    }
}

#[test]
fn applies_xml_base() {
    let manifest = MANIFEST
        .replace("<resources>", "<resources xml:base=\"media/\">")
        .replace("href=\"index.html\"", "href=\"../index.html\"")
        .replace("media/logo.png", "logo.png")
        .replace("shared/", "../shared/");
    let report = Fixture::with_manifest(manifest).inspect();
    assert!(report.is_clean(), "{:#?}", report.findings);
    assert_eq!(report.items[0].href, "index.html?page=1");
}

#[test]
fn the_version_decides_which_standard_the_rest_is_checked_against() {
    let finding = edited(
        "<schemaversion>1.2<",
        "<schemaversion>2004 3rd Edition<",
        Code::ManifestInvalid,
    );
    assert_eq!(finding.subject.as_deref(), Some("COURSE"));
    assert!(finding.message.contains("SCORM 2004"));
}

#[test]
fn reads_other_text_encodings() {
    let latin = MANIFEST
        .replace("UTF-8", "ISO-8859-1")
        .replace("Lesson", "Leçon");
    let bytes: Vec<u8> = latin.chars().map(|c| u8::try_from(c).unwrap()).collect();
    let report = Fixture::with_manifest(bytes).inspect();
    assert!(report.is_clean(), "{:#?}", report.findings);
    assert_eq!(report.items[0].title.as_deref(), Some("Leçon"));

    let mut utf16 = vec![0xff, 0xfe];
    for unit in MANIFEST.replace("UTF-8", "UTF-16").encode_utf16() {
        utf16.extend(unit.to_le_bytes());
    }
    assert!(Fixture::with_manifest(utf16).inspect().is_clean());

    let mut broken = MANIFEST.as_bytes().to_vec();
    patch(&mut broken, b"Lesson", b"Less\xffn");
    let report = Fixture::with_manifest(broken).inspect();
    assert_eq!(codes(&report), [Code::ManifestMalformed]);
}

#[test]
fn hostile_xml_is_refused_quickly() {
    let bomb = r#"<!DOCTYPE m [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;">]><m>&b;</m>"#;
    let report = Fixture::with_manifest(bomb).inspect();
    assert_eq!(codes(&report), [Code::ManifestInvalid]);

    // Items nested far deeper than any course must not overflow the stack.
    let depth = 20_000;
    let nested = MANIFEST.replace(
        "</item>",
        &format!(
            "{}{}</item>",
            "<item identifier=\"X\"><title>x</title>".repeat(depth),
            "</item>".repeat(depth)
        ),
    );
    let report = Fixture::with_manifest(nested).inspect();
    assert_eq!(codes(&report), [Code::ManifestInvalid]);
}

#[test]
fn unsafe_paths_are_reported_and_never_unpacked() {
    for name in [
        "../evil.txt",
        "/evil.txt",
        "C:/evil.txt",
        "a/../../evil.txt",
    ] {
        // Written under a placeholder, because the writer tidies names.
        let placeholder = "q".repeat(name.len());
        let mut entries = vec![("imsmanifest.xml", MANIFEST.as_bytes())];
        entries.extend(FILES.map(|name| (name, b"content".as_slice())));
        entries.push((&placeholder, b"x"));
        let mut bytes = zip(&entries);
        patch(&mut bytes, placeholder.as_bytes(), name.as_bytes());

        let fixture = Fixture::from_bytes(&bytes);
        assert_eq!(codes(&fixture.inspect()), [Code::ZipUnsafePath], "{name}");
        assert!(matches!(fixture.extract(), Err(ExtractError::Refused(_))));
        assert!(!fixture.folder.path().join("evil.txt").exists());
        assert!(!fixture.folder.path().join("unpacked").exists());
    }
}

#[test]
fn empty_folders_with_unsafe_names_are_reported_and_never_unpacked() {
    for name in ["x/D:/a/", "x/.. /a/", "x/CON/"] {
        let course = Fixture::with_entry(name, b"");
        let report = course.inspect();
        assert_eq!(codes(&report), [Code::PathIllegalCharacter], "{name}");
        assert_eq!(report.findings[0].severity, Severity::Error);
        assert!(report.findings[0].stops_unpacking(), "{name}");
        assert!(
            matches!(course.extract(), Err(ExtractError::Refused(_))),
            "{name}"
        );
    }
    let harmless = Fixture::with_entry("empty/", b"");
    assert_eq!(codes(&harmless.inspect()), []);
    assert!(harmless.extract().is_ok());
}

#[test]
fn a_folder_name_is_reported_once_with_what_is_in_it() {
    let mut entries = vec![("imsmanifest.xml", MANIFEST.as_bytes())];
    entries.extend(FILES.map(|name| (name, b"content".as_slice())));
    entries.extend([("x/CON/", b"".as_slice()), ("x/CON/a.txt", b"x")]);
    let report = Fixture::from_bytes(&zip(&entries)).inspect();
    assert_eq!(codes(&report), [Code::PathIllegalCharacter]);
    assert_eq!(report.findings[0].file.as_deref(), Some("x/CON/a.txt"));
}

#[test]
fn links_are_refused() {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [("imsmanifest.xml", MANIFEST)]
        .into_iter()
        .chain(FILES.map(|name| (name, "content")))
    {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content.as_bytes()).unwrap();
    }
    writer
        .add_symlink("link", "/etc/passwd", SimpleFileOptions::default())
        .unwrap();
    let fixture = Fixture::from_bytes(&writer.finish().unwrap().into_inner());
    assert_eq!(codes(&fixture.inspect()), [Code::ZipUnsafePath]);
    assert!(matches!(fixture.extract(), Err(ExtractError::Refused(_))));
}

#[test]
fn limits_hold_even_when_the_zip_lies_about_sizes() {
    let limits = Limits {
        max_file_size: 100_000,
        max_total_size: 150_000,
        ..Limits::default()
    };
    let big = vec![0; 200_000];
    let honest = Fixture::with_entry("big.bin", &big);
    let report = inspect_file_with(&honest.package, &limits).unwrap();
    assert_eq!(codes(&report), [Code::ZipLimitExceeded]);

    let mut entries = vec![("imsmanifest.xml", MANIFEST.as_bytes())];
    entries.extend(FILES.map(|name| (name, b"content".as_slice())));
    entries.push(("big.bin", &big));
    let mut bytes = zip(&entries);
    patch(
        &mut bytes,
        &200_000_u32.to_le_bytes(),
        &10_u32.to_le_bytes(),
    );
    let lying = Fixture::from_bytes(&bytes);
    let report = inspect_file_with(&lying.package, &limits).unwrap();
    assert_eq!(report.findings.len(), 1, "{:#?}", report.findings);
    assert!(matches!(
        report.findings[0].code,
        Code::ZipLimitExceeded | Code::ZipInvalid
    ));
    let to = lying.folder.path().join("unpacked");
    assert!(extract_file(&lying.package, &to, &limits).is_err());
    assert!(!to.exists());

    let few = Limits {
        max_entries: 2,
        ..Limits::default()
    };
    let report = inspect_file_with(&honest.package, &few).unwrap();
    assert_eq!(codes(&report), [Code::ZipLimitExceeded]);
}

#[test]
fn finds_damaged_and_repeated_entries() {
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let build = |extra: &str| {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in [("imsmanifest.xml", MANIFEST)]
            .into_iter()
            .chain(FILES.map(|name| (name, "content")))
            .chain([(extra, "UNIQUEDATA")])
        {
            writer.start_file(name, stored).unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    };
    let mut damaged = build("notes.txt");
    patch(&mut damaged, b"UNIQUEDATA", b"UNIQUEDATE");
    let report = Fixture::from_bytes(&damaged).inspect();
    assert_eq!(codes(&report), [Code::ZipInvalid]);
    assert_eq!(report.findings[0].subject.as_deref(), Some("notes.txt"));

    let mut repeated = build("indexxhtml");
    patch(&mut repeated, b"indexxhtml", b"index.html");
    let report = Fixture::from_bytes(&repeated).inspect();
    assert_eq!(codes(&report), [Code::ZipInvalid]);

    let cut_off = &repeated[..repeated.len() / 2];
    for (bytes, reason) in [(cut_off, "damaged or incomplete"), (b"text", "not a zip")] {
        let report = Fixture::from_bytes(bytes).inspect();
        assert_eq!(codes(&report), [Code::ZipInvalid]);
        assert!(report.findings[0].message.contains(reason));
    }

    let report = Fixture::with_entry("INDEX.html", b"x").inspect();
    assert_eq!(codes(&report), [Code::PathCaseCollision]);
}

#[test]
fn unpacks_a_good_package_once() {
    let fixture = Fixture::with_manifest(MANIFEST);
    let to = fixture.extract().unwrap();
    assert_eq!(
        fs::read_to_string(to.join("imsmanifest.xml")).unwrap(),
        MANIFEST
    );
    for name in FILES {
        assert_eq!(fs::read(to.join(name)).unwrap(), b"content");
    }
    assert!(matches!(
        fixture.extract(),
        Err(ExtractError::DestinationNotEmpty)
    ));
}

#[test]
fn a_file_that_cannot_be_opened_is_an_error() {
    assert!(inspect_file("no/such/package.zip").is_err());
    assert!(inspect_file(env!("CARGO_MANIFEST_DIR")).is_err());
}

#[test]
fn reports_use_stable_names() {
    let finding = edited("media/logo.png", "Media/logo.png", Code::FileCaseMismatch);
    let json = serde_json::to_value(finding).unwrap();
    assert_eq!(json["code"], "file-case-mismatch");
    assert_eq!(json["severity"], "error");
}

const STRUCTURE: &str = r#"<courseStructure xmlns="https://w3id.org/xapi/profiles/cmi5/v1/CourseStructure.xsd">
  <course id="https://example.com/course">
    <title><langstring>Course</langstring></title>
    <description><langstring>About</langstring></description>
  </course>
  <au id="https://example.com/lesson">
    <title><langstring>Lesson</langstring></title>
    <description><langstring>About</langstring></description>
    <url>https://example.com/lesson/index.html?a=b</url>
  </au>
</courseStructure>"#;

#[test]
fn a_cmi5_course_structure_can_come_without_a_zip() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("My course.XML");
    let inspect = |content: &str| {
        fs::write(&file, content).unwrap();
        inspect_file(&file).unwrap()
    };
    let report = inspect(STRUCTURE);
    assert_eq!(report.findings, []);
    assert_eq!(report.manifest.as_deref(), Some("My course.XML"));
    let addresses: Vec<_> = report.items.iter().map(|item| &*item.href).collect();
    assert_eq!(addresses, ["https://example.com/lesson/index.html?a=b"]);
    let unpacked = folder.path().join("unpacked");
    extract_file(&file, &unpacked, &Limits::default()).unwrap();
    assert_eq!(fs::read_dir(&unpacked).unwrap().count(), 0);

    let relative =
        inspect(&STRUCTURE.replace("https://example.com/lesson/index.html", "index.html"));
    assert_eq!(codes(&relative), [Code::FileMissing]);
    assert_eq!(relative.findings[0].line, Some(9));
    assert!(relative.items.is_empty());

    let other = inspect(MANIFEST);
    assert_eq!(codes(&other), [Code::ManifestMissing]);
    assert_eq!(other.standard, None);
    assert!(other.findings[0].message.contains("open the whole zip"));
    assert_eq!(
        codes(&inspect("<courseStructure>")),
        [Code::ManifestMalformed]
    );

    // A zip is one whatever its name says.
    fs::write(&file, zip(&[("cmi5.xml", STRUCTURE.as_bytes())])).unwrap();
    assert_eq!(
        inspect_file(&file).unwrap().manifest.as_deref(),
        Some("cmi5.xml")
    );

    fs::write(&file, STRUCTURE).unwrap();
    let limits = Limits {
        max_manifest_size: 100,
        ..Limits::default()
    };
    let report = inspect_file_with(&file, &limits).unwrap();
    assert_eq!(codes(&report), [Code::ZipLimitExceeded]);
}
