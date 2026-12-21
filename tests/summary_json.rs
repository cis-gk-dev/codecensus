//! `scan --summary-json`: one JSON object on stdout, after the reports are written.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{json, Value};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn scan(roots: &[&Path], out: &Path, extra: &[&str]) -> Command {
    let mut cmd = Command::cargo_bin("codecensus").expect("binary builds");
    cmd.arg("scan");
    cmd.args(roots);
    cmd.arg("--out").arg(out);
    cmd.args(["--fixed-salt", "s", "--fixed-clock", "2026-01-01T00:00:00Z"]);
    cmd.args(extra);
    cmd
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("report written")).unwrap()
}

/// Runs the scan and returns the exit code, stdout parsed as exactly one
/// JSON object on one line, and stderr.
fn summary_of(cmd: &mut Command, code: i32) -> (Value, String) {
    let output = cmd.arg("--summary-json").output().unwrap();
    assert_eq!(output.status.code(), Some(code));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.matches('\n').count(), 1, "one line: {stdout:?}");
    assert!(stdout.ends_with('\n'));
    let summary: Value = serde_json::from_str(&stdout).expect("stdout is one JSON object");
    assert!(summary.is_object());
    (summary, String::from_utf8(output.stderr).unwrap())
}

fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

fn counts_of(report: &Value) -> Value {
    let coverage = &report["coverage"];
    let sum = |field: &str| -> u64 {
        coverage[field]
            .as_object()
            .unwrap()
            .values()
            .map(|n| n.as_u64().unwrap())
            .sum()
    };
    json!({
        "files_total": coverage["files_total"],
        "parsed": coverage["parsed"],
        "counted_only": coverage["counted_only"],
        "skipped": sum("skipped"),
        "failed": sum("failed"),
        "unreadable_directories": coverage["unreadable_directories"],
        "incomplete_first_party": coverage["incomplete_first_party"],
    })
}

#[test]
fn single_root_summary_matches_the_report_it_points_to() {
    let out = tempfile::tempdir().unwrap();
    let (summary, stderr) = summary_of(&mut scan(&[&fixture("mixed-small")], out.path(), &[]), 0);

    assert_eq!(
        keys(&summary),
        [
            "collector_version",
            "coverage",
            "exit_code",
            "kinds",
            "outcome",
            "privacy",
            "reports",
            "schema_version",
            "totals"
        ]
    );
    assert!(stderr.contains("scanned "), "progress stays on stderr");
    let json_path = out.path().join("codecensus-report.json");
    let report = read_json(&json_path);
    assert_eq!(summary["collector_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(summary["schema_version"], report["meta"]["schema_version"]);
    assert_eq!(summary["privacy"], "hashed");
    assert_eq!(summary["exit_code"], 0);
    assert_eq!(summary["outcome"], "complete");
    assert_eq!(
        summary["reports"],
        json!([{
            "root_indexes": [1],
            "json_path": json_path.to_string_lossy(),
            "html_path": out.path().join("codecensus-report.html").to_string_lossy(),
        }])
    );
    assert_eq!(summary["totals"], report["inventory"]["totals"]);
    assert_eq!(summary["kinds"], report["inventory"]["kinds"]);
    assert_eq!(
        keys(&summary["totals"]),
        ["blanks", "code", "comments", "files"]
    );
    assert_eq!(summary["coverage"], counts_of(&report));
    assert!(summary["totals"]["code"].as_u64().unwrap() > 0);
}

#[test]
fn several_roots_in_one_report_list_every_root_index() {
    let out = tempfile::tempdir().unwrap();
    let (a, b) = (fixture("java-service"), fixture("mixed-small"));
    let (summary, _) = summary_of(&mut scan(&[&a, &b], out.path(), &[]), 0);
    let reports = summary["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0]["root_indexes"], json!([1, 2]));
}

#[test]
fn per_root_summary_lists_each_report_and_sums_the_counts() {
    let out = tempfile::tempdir().unwrap();
    let (a, b) = (fixture("java-service"), fixture("mixed-small"));
    let (summary, _) = summary_of(&mut scan(&[&a, &b], out.path(), &["--per-root"]), 0);

    let reports = summary["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 2);
    let mut files = 0;
    let mut code = 0;
    for (index, dir) in ["root-1", "root-2"].iter().enumerate() {
        let json_path = out.path().join(dir).join("codecensus-report.json");
        assert_eq!(reports[index]["root_indexes"], json!([index + 1]));
        assert_eq!(
            reports[index]["json_path"],
            json_path.to_string_lossy().as_ref()
        );
        assert!(Path::new(reports[index]["html_path"].as_str().unwrap()).is_file());
        let report = read_json(&json_path);
        files += report["inventory"]["totals"]["files"].as_u64().unwrap();
        code += report["inventory"]["totals"]["code"].as_u64().unwrap();
    }
    assert_eq!(summary["totals"]["files"], files);
    assert_eq!(summary["totals"]["code"], code);
    assert_eq!(summary["outcome"], "complete");
}

#[test]
fn a_partial_scan_prints_the_summary_and_exits_3() {
    let small = tempfile::tempdir().unwrap();
    fs::write(small.path().join("ok.java"), "class A {}\n").unwrap();
    let big = tempfile::tempdir().unwrap();
    fs::write(big.path().join("big.java"), "x".repeat(4096)).unwrap();
    let out = tempfile::tempdir().unwrap();
    let (summary, stderr) = summary_of(
        &mut scan(
            &[small.path(), big.path()],
            out.path(),
            &["--per-root", "--max-file-size", "100"],
        ),
        3,
    );
    assert!(stderr.contains("partial coverage"));
    assert_eq!(summary["exit_code"], 3);
    assert_eq!(summary["outcome"], "partial");
    assert_eq!(summary["coverage"]["incomplete_first_party"], 1);
    assert_eq!(summary["coverage"]["skipped"], 1);
    assert_eq!(summary["coverage"]["files_total"], 2);
    assert_eq!(summary["reports"].as_array().unwrap().len(), 2);
}

#[test]
fn a_failure_with_no_report_prints_nothing_on_stdout() {
    let out = tempfile::tempdir().unwrap();
    let missing = out.path().join("no-such-root");
    let present = fixture("mixed-small");
    let cases: [(&Path, &[&str]); 2] = [(&missing, &[]), (&present, &["--exclude", "{a"])];
    for (root, extra) in cases {
        let roots = [root];
        let reports = tempfile::tempdir().unwrap();
        let output = scan(&roots, reports.path(), extra)
            .arg("--summary-json")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty(), "{:?}", output.stdout);
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn a_usage_error_prints_nothing_on_stdout() {
    let output = Command::cargo_bin("codecensus")
        .unwrap()
        .args(["scan", "--summary-json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn without_the_flag_stdout_stays_empty() {
    let out = tempfile::tempdir().unwrap();
    let output = scan(&[&fixture("mixed-small")], out.path(), &[])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
}

#[test]
fn summary_only_writes_the_report_without_per_file_arrays_and_no_html() {
    let out = tempfile::tempdir().unwrap();
    let (summary, stderr) = summary_of(
        &mut scan(&[&fixture("mixed-small")], out.path(), &["--summary-only"]),
        0,
    );
    let json_path = out.path().join("codecensus-summary.json");
    assert_eq!(
        summary["reports"][0]["json_path"],
        json_path.to_string_lossy().as_ref()
    );
    assert!(
        summary["reports"][0].get("html_path").is_none(),
        "no HTML is written with --summary-only"
    );
    assert!(stderr.contains("codecensus-summary.json"));
    assert!(!out.path().join("codecensus-report.json").exists());
    assert!(!out.path().join("codecensus-report.html").exists());

    // The full report for the same input, written without the flag.
    let full_out = tempfile::tempdir().unwrap();
    scan(&[&fixture("mixed-small")], full_out.path(), &[])
        .assert()
        .success();
    let full = read_json(&full_out.path().join("codecensus-report.json"));
    let summary_report = read_json(&json_path);

    // Every section stays; the per-file and per-entity arrays are absent.
    for key in full.as_object().unwrap().keys() {
        assert!(
            summary_report.get(key).is_some(),
            "section {key} is missing"
        );
    }
    for (section, field) in codecensus::summary::OMITTED_FIELDS {
        let mut node = &summary_report[*section];
        let segments: Vec<&str> = field.split('.').collect();
        for segment in &segments[..segments.len() - 1] {
            node = &node[*segment];
        }
        assert!(
            node.get(segments[segments.len() - 1]).is_none(),
            "{section}.{field} should be left out"
        );
    }
    // Aggregate fields match the full report.
    assert_eq!(summary_report["meta"], full["meta"]);
    assert_eq!(
        summary_report["inventory"]["languages"],
        full["inventory"]["languages"]
    );
    assert_eq!(
        summary_report["inventory"]["totals"],
        full["inventory"]["totals"]
    );
    assert_eq!(
        summary_report["metrics"]["languages"],
        full["metrics"]["languages"]
    );
    assert_eq!(
        summary_report["graph"]["languages"],
        full["graph"]["languages"]
    );
    assert_eq!(
        summary_report["dependencies"]["summary"],
        full["dependencies"]["summary"]
    );
    assert_eq!(
        summary_report["runtimes"]["summary"],
        full["runtimes"]["summary"]
    );
    assert_eq!(
        summary_report["git"]["co_change"]["pairs_total"],
        full["git"]["co_change"]["pairs_total"]
    );

    // It validates against its own schema, which the full report fails.
    let schema: Value = serde_json::from_str(
        &fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("schema/codecensus-summary.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).expect("summary schema compiles");
    assert!(
        validator.is_valid(&summary_report),
        "{}",
        validator
            .iter_errors(&summary_report)
            .next()
            .map(|e| e.to_string())
            .unwrap_or_default()
    );
    assert!(!validator.is_valid(&full));
}

#[test]
fn the_summary_holds_no_name_the_report_does_not_hold() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("AcmeBillingSystem");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("SalaryCalculator.java"), "class S {}\n").unwrap();
    for privacy in ["hashed", "aggregate"] {
        let out = tempfile::tempdir().unwrap();
        let (summary, _) = summary_of(
            &mut scan(
                &[&root, &root],
                out.path(),
                &["--per-root", "--privacy", privacy],
            ),
            0,
        );
        let text = summary.to_string();
        assert!(!text.contains("AcmeBilling"), "{privacy}: {text}");
        assert!(!text.contains("SalaryCalculator"), "{privacy}: {text}");
        assert_eq!(summary["privacy"], privacy);
    }
}

#[test]
fn the_automation_guide_documents_every_summary_field() {
    let out = tempfile::tempdir().unwrap();
    let (summary, _) = summary_of(&mut scan(&[&fixture("mixed-small")], out.path(), &[]), 0);
    let guide =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/automation.md"))
            .expect("docs/automation.md");
    let mut names: Vec<String> = keys(&summary).iter().map(|k| k.to_string()).collect();
    for section in ["totals", "coverage"] {
        names.extend(keys(&summary[section]).iter().map(|k| k.to_string()));
    }
    names.extend(keys(&summary["reports"][0]).iter().map(|k| k.to_string()));
    for name in names {
        assert!(
            guide.contains(&format!("`{name}`")),
            "docs/automation.md lacks `{name}`"
        );
    }
}
