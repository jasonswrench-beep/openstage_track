use std::{env, fs, path::PathBuf};

use openstage_open_course::{Opened, Track};

fn package(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-packages/scorm12")
        .join(name)
}

fn open(track: &Track, name: &str) -> Opened {
    track.choose(package(name));
    track.open(|| {}).unwrap()
}

#[test]
fn a_good_package_opens_and_every_item_can_be_played() {
    let track = Track::default();
    let opened = open(&track, "good/multiple-scos.zip");
    assert_eq!(opened.name, "multiple-scos.zip");
    assert_eq!(opened.cannot_play, None);
    assert_eq!(opened.report.items.len(), 3);
    for item in 0..3 {
        assert!(
            track
                .play(item, false)
                .unwrap()
                .starts_with("http://127.0.0.1:")
        );
    }
    assert!(track.play(3, false).is_err());
}

#[test]
fn an_unsafe_package_shows_its_problem_and_cannot_be_played() {
    let track = Track::default();
    let opened = open(&track, "broken/zip-unsafe-path.zip");
    assert_eq!(opened.report.findings.len(), 1);
    assert!(opened.cannot_play.is_some());
    assert!(track.play(0, false).is_err());
}

#[test]
fn a_file_that_cannot_be_read_leaves_the_open_package_alone() {
    let track = Track::default();
    open(&track, "good/single-sco.zip");
    track.choose(package("no-such-file.zip"));
    assert!(track.open(|| {}).is_err());
    assert!(track.play(0, false).is_ok());
}

#[test]
fn the_temporary_folder_goes_when_the_package_closes() {
    // Only this test may look for folders, so it has a temporary folder of its own.
    let own = tempfile::tempdir().unwrap();
    let child = std::process::Command::new(env::current_exe().unwrap())
        .args(["--exact", "folder_is_deleted", "--ignored"])
        .env("TMPDIR", own.path())
        .env("TMP", own.path())
        .env("TEMP", own.path())
        .status()
        .unwrap();
    assert!(child.success());
}

#[test]
#[ignore = "run by the_temporary_folder_goes_when_the_package_closes"]
fn folder_is_deleted() {
    let folders = || fs::read_dir(env::temp_dir()).unwrap().count();
    let track = Track::default();
    open(&track, "good/single-sco.zip");
    assert_eq!(folders(), 1);
    open(&track, "good/multiple-scos.zip");
    assert_eq!(folders(), 1);
    track.close();
    assert_eq!(folders(), 0);
}

#[test]
fn the_report_is_on_the_open_package() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("report.html");
    let track = Track::default();
    assert!(track.save_report(&file, "1.0").is_err());

    open(&track, "good/single-sco.zip");
    track.save_report(&file, "1.0").unwrap();
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("single-sco.zip")
    );
    let other = folder.path().join("report.txt");
    assert!(track.save_report(&other, "1.0").is_err());
    assert!(!other.exists());

    open(&track, "broken/zip-unsafe-path.zip");
    assert!(track.report("1.0").unwrap().cannot_play.is_some());
}
