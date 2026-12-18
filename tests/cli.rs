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

/// Scan `root` and return the raw report text.
fn scan_text(root: &Path) -> String {
    let out = tempfile::tempdir().unwrap();
    let mut cmd = codecensus();
    cmd.arg("scan");
    cmd.arg(root);
    cmd.arg("--out").arg(out.path());
    cmd.args(["--fixed-clock", FIXED_CLOCK]);
    cmd.assert().success();
    fs::read_to_string(out.path().join("codecensus-report.json")).expect("report written")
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
        format!("codecensus {}\nschema 0.1.0\n", env!("CARGO_PKG_VERSION"))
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
