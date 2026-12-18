//! Tests at the CLI seam: run the real binary against committed fixtures.
//!
//! Every later ticket adds fixtures under `fixtures/` and gets snapshot,
//! schema-validation and determinism checks for free. Regenerate the committed
//! schema with `cargo run -q -- schema > schema/codecensus-report.schema.json`.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";

fn codecensus() -> Command {
    Command::cargo_bin("codecensus").expect("binary builds")
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(fixtures_dir())
        .expect("fixtures dir")
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no fixtures found");
    names
}

/// Scan `root` with the default privacy level and a fixed salt.
fn scan_text(root: &Path) -> String {
    scan_with(root, &["--fixed-salt", "test-salt"])
}

/// Scan `root` with extra CLI args and return the raw report text.
fn scan_with(root: &Path, args: &[&str]) -> String {
    let out = tempfile::tempdir().unwrap();
    let mut cmd = codecensus();
    cmd.arg("scan");
    cmd.arg(root);
    cmd.arg("--out").arg(out.path());
    cmd.args(["--fixed-clock", FIXED_CLOCK]);
    cmd.args(args);
    cmd.assert().success();
    fs::read_to_string(out.path().join("codecensus-report.json")).expect("report written")
}

/// A scan root whose directory and file names are distinctive, so any leak
/// of a path segment is unambiguous.
fn leak_fixture() -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("AcmeBillingSystem")
        .tempdir()
        .unwrap();
    let nested = dir.path().join("PayrollModule").join("HrInternals");
    fs::create_dir_all(&nested).unwrap();
    fs::write(
        nested.join("SalaryCalculator.java"),
        "class SalaryCalculator {}\n",
    )
    .unwrap();
    fs::write(dir.path().join("QuarterlyBonusJob.php"), "<?php echo 1;\n").unwrap();
    dir
}

fn leak_segments(dir: &tempfile::TempDir) -> Vec<String> {
    let root_name = dir
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut segments = vec![root_name];
    segments.extend(
        [
            "PayrollModule",
            "HrInternals",
            "SalaryCalculator",
            "QuarterlyBonusJob",
        ]
        .map(String::from),
    );
    segments
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn published_schema() -> Value {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("schema/codecensus-report.schema.json"),
    )
    .expect("committed schema");
    serde_json::from_str(&text).unwrap()
}

#[test]
fn committed_schema_matches_generated_schema() {
    let output = codecensus().arg("schema").output().unwrap();
    assert!(output.status.success());
    let printed = String::from_utf8(output.stdout).unwrap();
    let committed = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("schema/codecensus-report.schema.json"),
    )
    .unwrap();
    assert_eq!(
        printed, committed,
        "schema/codecensus-report.schema.json is stale; regenerate it with: cargo run -q -- schema > schema/codecensus-report.schema.json"
    );
}

#[test]
fn version_prints_collector_and_schema_versions() {
    let output = codecensus().arg("version").output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        text,
        format!("codecensus {}\nschema 0.4.0\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn fixture_reports_match_snapshots_and_validate_against_schema() {
    let validator = jsonschema::validator_for(&published_schema()).expect("schema compiles");
    for name in fixture_names() {
        let text = scan_text(&fixtures_dir().join(&name));
        let mut report: Value = serde_json::from_str(&text).unwrap();

        let errors: Vec<String> = validator
            .iter_errors(&report)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{name} violates the schema: {errors:?}");

        // The host differs between CI machines; everything else is fixed.
        report["meta"]["host_os_family"] = Value::String("<host>".into());
        insta::assert_json_snapshot!(name, report);
    }
}

#[test]
fn schema_validation_rejects_a_malformed_report() {
    let validator = jsonschema::validator_for(&published_schema()).unwrap();
    let text = scan_text(&fixtures_dir().join(fixture_names()[0].as_str()));
    let mut report: Value = serde_json::from_str(&text).unwrap();
    report["inventory"]["totals"]["files"] = Value::String("many".into());
    assert!(!validator.is_valid(&report));
}

#[test]
fn two_runs_produce_byte_identical_reports() {
    let root = fixtures_dir().join(fixture_names()[0].as_str());
    assert_eq!(scan_text(&root), scan_text(&root));
}

#[test]
fn report_contains_no_source_text_or_paths() {
    for name in fixture_names() {
        let root = fixtures_dir().join(&name);
        let text = scan_text(&root);
        assert!(
            !text.contains(root.to_string_lossy().as_ref()),
            "{name}: report leaks the scan root"
        );
        for (path, content) in walk_files(&root) {
            let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
            assert!(
                !text.contains(&file_name),
                "{name}: report leaks file name {file_name}"
            );
            for line in content.lines().map(str::trim).filter(|l| l.len() > 6) {
                assert!(
                    !text.contains(line),
                    "{name}: report leaks source line {line:?}"
                );
            }
        }
    }
}

#[test]
fn scan_of_missing_path_fails_without_writing_a_report() {
    let out = tempfile::tempdir().unwrap();
    let missing = out.path().join("does-not-exist");
    codecensus()
        .args(["scan"])
        .arg(&missing)
        .arg("--out")
        .arg(out.path().join("report"))
        .assert()
        .failure();
    assert!(!out.path().join("report").exists());
}

fn walk_files(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk_files(&path));
        } else {
            let content = fs::read_to_string(&path).unwrap();
            files.push((path, content));
        }
    }
    files
}

#[test]
fn default_privacy_is_hashed_and_recorded_in_meta() {
    let root = fixtures_dir().join(fixture_names()[0].as_str());
    let report = json(&scan_text(&root));
    assert_eq!(report["meta"]["privacy"], "hashed");
    let roots = report["inventory"]["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 1);
    let id = roots[0].as_str().unwrap();
    assert_eq!(id.len(), 16);
    assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn meta_records_each_privacy_level() {
    let root = fixtures_dir().join(fixture_names()[0].as_str());
    for (level, extra) in [
        ("aggregate", vec![]),
        ("hashed", vec![]),
        ("plain", vec!["--confirm-plain"]),
    ] {
        let mut args = vec!["--privacy", level];
        args.extend(extra);
        let report = json(&scan_with(&root, &args));
        assert_eq!(report["meta"]["privacy"], level);
    }
}

#[test]
fn hashed_ids_are_consistent_within_a_report_and_differ_across_salts() {
    let dir = leak_fixture();
    let a = scan_with(dir.path(), &["--fixed-salt", "salt-a"]);
    let b = scan_with(dir.path(), &["--fixed-salt", "salt-b"]);
    assert_ne!(a, b, "different salts must give different ids");

    // Two roots with the same directory name still get distinct ids in one report.
    let twin = tempfile::tempdir().unwrap();
    let twin_root = twin.path().join(dir.path().file_name().unwrap());
    fs::create_dir(&twin_root).unwrap();
    let out = tempfile::tempdir().unwrap();
    codecensus()
        .arg("scan")
        .arg(dir.path())
        .arg(&twin_root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", FIXED_CLOCK, "--fixed-salt", "salt-a"])
        .assert()
        .success();
    let report = json(&fs::read_to_string(out.path().join("codecensus-report.json")).unwrap());
    let roots = report["inventory"]["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 2);
    assert_ne!(roots[0], roots[1]);
    assert_eq!(roots[0], json(&a)["inventory"]["roots"][0]);
}

#[test]
fn random_salt_differs_between_scans() {
    let dir = leak_fixture();
    let scan = || scan_with(dir.path(), &[]);
    assert_ne!(scan(), scan());
}

#[test]
fn fixed_salt_gives_byte_identical_reports() {
    let dir = leak_fixture();
    let args = ["--fixed-salt", "same"];
    assert_eq!(scan_with(dir.path(), &args), scan_with(dir.path(), &args));
}

#[test]
fn salt_never_appears_in_output_or_logs() {
    let dir = leak_fixture();
    let out = tempfile::tempdir().unwrap();
    let output = codecensus()
        .arg("scan")
        .arg(dir.path())
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-salt", "SuperSecretSalt42"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let report = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    let logs = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    assert!(!report.contains("SuperSecretSalt42"));
    assert!(!logs.contains("SuperSecretSalt42"));
}

#[test]
fn hashed_and_aggregate_reports_leak_no_path_segment() {
    let dir = leak_fixture();
    for level in ["hashed", "aggregate"] {
        let text = scan_with(dir.path(), &["--privacy", level]);
        for segment in leak_segments(&dir) {
            assert!(!text.contains(&segment), "{level}: leaked {segment}");
        }
        for extension in ["Greeter.java", ".java", ".php"] {
            assert!(!text.contains(extension), "{level}: leaked {extension}");
        }
    }
}

#[test]
fn aggregate_drops_identifiers_but_keeps_totals() {
    let root = fixtures_dir().join(fixture_names()[0].as_str());
    let aggregate = json(&scan_with(&root, &["--privacy", "aggregate"]));
    let hashed = json(&scan_text(&root));
    assert_eq!(aggregate["inventory"]["roots"], serde_json::json!([]));
    assert_eq!(
        aggregate["inventory"]["totals"],
        hashed["inventory"]["totals"]
    );
}

#[test]
fn plain_emits_the_root_name_and_needs_confirmation() {
    let dir = leak_fixture();
    let text = scan_with(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    let root_name = dir
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(json(&text)["inventory"]["roots"][0], root_name.as_str());
}

#[test]
fn plain_without_confirmation_is_refused() {
    let dir = leak_fixture();
    let out = tempfile::tempdir().unwrap();
    let report_dir = out.path().join("report");
    let assert = codecensus()
        .arg("scan")
        .arg(dir.path())
        .arg("--out")
        .arg(&report_dir)
        .args(["--privacy", "plain"])
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    assert!(
        stderr.contains("--confirm-plain"),
        "unclear message: {stderr}"
    );
    assert!(!report_dir.exists());
}
