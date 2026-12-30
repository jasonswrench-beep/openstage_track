use jiff::Zoned;
use openstage_inspect::{Code, Finding, Severity};
use openstage_report::{Format, Outcome, Report, Results};

mod sample;

fn inspect(package: &str) -> openstage_inspect::Report {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-packages/scorm12/");
    openstage_inspect::inspect_file(format!("{folder}{package}")).unwrap()
}

fn created() -> Zoned {
    "2026-12-26T10:04:05-05:00[America/New_York]"
        .parse()
        .unwrap()
}

fn report(change: impl FnOnce(&mut openstage_inspect::Report)) -> Report {
    let mut inspection = inspect("broken/file-missing.zip");
    change(&mut inspection);
    Report::new(&Results {
        package: "course.zip",
        inspection: &inspection,
        cannot_play: None,
        log: &sample::log(),
        scenarios: &sample::scenarios(),
        created: &created(),
        track_version: "1.0",
    })
}

fn checks_only(package: &str) -> Report {
    Report::new(&Results {
        package,
        inspection: &inspect(package),
        cannot_play: None,
        log: &[],
        scenarios: &[],
        created: &created(),
        track_version: "1.0",
    })
}

fn outcomes(report: &Report) -> Vec<Outcome> {
    report.checks.iter().map(|check| check.outcome).collect()
}

#[test]
fn a_good_package_passes_every_check() {
    let report = checks_only("good/single-sco.zip");
    assert_eq!(report.outcome, Outcome::Pass);
    assert_eq!(outcomes(&report), [Outcome::Pass; 6]);
    assert!(report.to_html().contains("Track found no problems."));
}

#[test]
fn checks_that_were_not_reached_do_not_pass() {
    use Outcome::{Fail, NotRun, Pass};
    let unreadable = checks_only("broken/zip-not-a-zip.zip");
    assert_eq!(
        outcomes(&unreadable),
        [Fail, NotRun, NotRun, NotRun, NotRun, NotRun]
    );
    for package in [
        "broken/manifest-missing.zip",
        "broken/manifest-malformed.zip",
    ] {
        let report = checks_only(package);
        assert_eq!(
            outcomes(&report),
            [Pass, Pass, Fail, NotRun, NotRun, NotRun],
            "{package}"
        );
    }
    let no_launch = checks_only("broken/launch-no-item.zip");
    assert!(!outcomes(&no_launch).contains(&NotRun));
}

#[test]
fn a_package_that_is_not_unpacked_does_not_pass_as_one_that_unpacks() {
    use Outcome::{Fail, Pass};
    const REASON: &str = "Track refuses to unpack it, because of a name in the next check.";
    let named = |name: &str, line| {
        let mut inspection = inspect("good/single-sco.zip");
        inspection.findings.push(Finding {
            code: Code::PathIllegalCharacter,
            severity: Severity::Error,
            message: "A name is wrong.".into(),
            file: Some(name.into()),
            line,
            subject: Some(name.into()),
        });
        Report::new(&Results {
            package: "course.zip",
            inspection: &inspection,
            cannot_play: None,
            log: &[],
            scenarios: &[],
            created: &created(),
            track_version: "1.0",
        })
    };
    let refused = named("notes?", None);
    assert_eq!(outcomes(&refused)[..3], [Fail, Fail, Pass]);
    assert!(refused.to_html().contains(REASON));
    assert!(refused.to_html().contains("Track found 1 error."));

    // Track unpacks these.
    for (name, line) in [("notes\\a.html", None), ("notes\\a.html?b=c", Some(3))] {
        let report = named(name, line);
        assert_eq!(outcomes(&report)[..3], [Pass, Fail, Pass], "{name}");
        assert!(!report.to_html().contains(REASON));
    }
}

#[test]
fn attempts_come_from_the_log() {
    let report = report(|_| {});
    assert_eq!(report.outcome, Outcome::Fail);
    let [attempt] = report.attempts.as_slice() else {
        panic!("{:?}", report.attempts);
    };
    assert_eq!((attempt.visits, attempt.calls), (2, 5));
    assert!(attempt.open);
    assert_eq!(attempt.results["cmi.core.lesson_status"], "passed");
    let problems = attempt.problems.iter();
    let problems: Vec<_> = problems
        .map(|problem| (problem.code.as_str(), problem.line, problem.count))
        .collect();
    assert_eq!(problems, [("call-failed", 3, 2), ("finish-missing", 6, 1)]);
}

#[test]
fn a_failed_scenario_fails_a_good_package_and_a_stopped_one_does_not() {
    let inspection = inspect("good/single-sco.zip");
    let outcome = |runs: &[_]| {
        let results = Results {
            package: "course.zip",
            inspection: &inspection,
            cannot_play: None,
            log: &[],
            scenarios: runs,
            created: &created(),
            track_version: "1.0",
        };
        Report::new(&results).outcome
    };
    let runs = sample::scenarios();
    assert_eq!(outcome(&runs[..1]), Outcome::Pass);
    assert_eq!(outcome(&runs[..2]), Outcome::Warning);
    assert_eq!(outcome(&runs), Outcome::Fail);
    assert_eq!(outcome(&runs[3..]), Outcome::Pass);
}

#[test]
fn json_holds_the_whole_report_and_the_same_results_give_the_same_files() {
    let report = report(|_| {});
    let read: Report = serde_json::from_str(&report.to_json()).unwrap();
    assert_eq!(read, report);
    assert!(
        report
            .to_json()
            .contains(r#""created": "2026-12-26T10:04:05-05:00""#)
    );
    for format in Format::ALL {
        assert_eq!(
            report.write(format).unwrap(),
            read.write(format).unwrap(),
            "{format:?}"
        );
    }
}

#[test]
fn text_from_a_package_is_never_run() {
    let evil = "</title><script>alert(1)</script>\" onload='x' &amp; #panic() \u{202e}\u{0}";
    let report = report(|inspection| {
        inspection.items[0].title = Some(evil.into());
        inspection.findings[0].message = evil.into();
        inspection.findings[0].file = Some(evil.into());
    });
    let html = report.to_html();
    assert!(!html.contains("<script"));
    assert!(!html.contains("onload='x'"));
    assert!(!html.contains(['\u{202e}', '\u{0}']));
    assert!(
        html.contains("&lt;script&gt;alert(1)&lt;/script&gt;&quot; onload=&#39;x&#39; &amp;amp;")
    );
    report.to_pdf().unwrap();
}

fn has(pdf: &[u8], text: &str) -> bool {
    pdf.windows(text.len()).any(|part| part == text.as_bytes())
}

#[test]
fn the_pdf_claims_pdf_ua_and_is_tagged() {
    let pdf = report(|_| {}).to_pdf().unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(has(&pdf, "pdfuaid:part"));
    assert!(has(&pdf, "/StructTreeRoot"));
}

#[test]
fn a_character_that_no_font_has_does_not_stop_the_pdf() {
    // An unassigned character, so no computer can have it.
    let report = report(|inspection| inspection.items[0].title = Some("Lesson \u{40000}".into()));
    let pdf = report.to_pdf().unwrap();
    assert!(!has(&pdf, "pdfuaid:part"));
    assert!(has(&pdf, "/StructTreeRoot"));
}

#[test]
fn a_files_ending_picks_the_format() {
    let of = |name: &str| Format::of(name.as_ref());
    assert_eq!(of("a.b.HTML"), Some(Format::Html));
    assert_eq!(of("report.pdf"), Some(Format::Pdf));
    assert_eq!(of("report.json"), Some(Format::Json));
    assert_eq!(of("report.htm"), None);
    assert_eq!(of("report"), None);
}

#[test]
fn a_very_long_list_is_cut_short_except_in_json() {
    let report = report(|inspection| {
        let finding = inspection.findings[0].clone();
        inspection.findings = vec![finding; 203];
    });
    assert_eq!(report.checks[3].findings.len(), 203);
    let html = report.to_html();
    assert_eq!(html.matches("(file-missing)").count(), 200);
    assert!(html.contains("A JSON report also lists the other 3."));
}

#[test]
fn a_check_that_does_not_apply_says_why() {
    let html = report(|_| {}).to_html();
    assert!(html.contains("Does not apply"));
    assert!(html.contains("The manifest sets no mastery score."));
}
