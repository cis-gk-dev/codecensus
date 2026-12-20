//! `inventory.kinds` splits the first-party line counts by language kind, so
//! data and prose do not inflate lines of code. Facts are hand-counted from the
//! files written here.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;

fn scan(root: &Path) -> Value {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z", "--fixed-salt", "s"])
        .arg("--no-git")
        .assert()
        .success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn tree() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    // 3 code lines, 1 comment, 1 blank.
    fs::write(
        root.path().join("main.py"),
        "# entry\nimport sys\n\nprint(sys.argv)\nsys.exit(0)\n",
    )
    .unwrap();
    // 4 code lines.
    fs::write(
        root.path().join("data.json"),
        "{\n  \"a\": 1,\n  \"b\": 2\n}\n",
    )
    .unwrap();
    // Tokei counts Markdown prose as comments: 2 lines of text, 1 blank.
    fs::write(root.path().join("README.md"), "# Title\n\nSome words.\n").unwrap();
    root
}

#[test]
fn kinds_separate_programming_data_and_prose() {
    let root = tree();
    let report = scan(root.path());
    let kinds = &report["inventory"]["kinds"];

    assert_eq!(kinds["programming"]["files"], 1);
    assert_eq!(kinds["programming"]["code"], 3);
    assert_eq!(kinds["programming"]["comments"], 1);
    assert_eq!(kinds["data"]["files"], 1);
    assert_eq!(kinds["data"]["code"], 4);
    assert_eq!(kinds["prose"]["files"], 1);
    assert_eq!(kinds["prose"]["code"], 0);
    assert!(kinds["prose"]["comments"].as_u64().unwrap() >= 2);
    assert!(
        kinds.get("markup").is_none(),
        "a kind with no files is absent"
    );
}

#[test]
fn totals_keep_counting_every_recognized_language() {
    let root = tree();
    let report = scan(root.path());
    let inventory = &report["inventory"];

    assert_eq!(inventory["totals"]["files"], 3);
    assert_eq!(inventory["totals"]["code"], 7, "3 Python + 4 JSON");
    for field in ["files", "code", "comments", "blanks"] {
        let sum: u64 = inventory["kinds"]
            .as_object()
            .unwrap()
            .values()
            .map(|kind| kind[field].as_u64().unwrap())
            .sum();
        assert_eq!(inventory["totals"][field], sum, "{field}");
    }
}

#[test]
fn kinds_count_first_party_files_only() {
    let root = tree();
    fs::create_dir(root.path().join("vendor")).unwrap();
    fs::write(root.path().join("vendor/lib.py"), "x = 1\ny = 2\n").unwrap();
    let report = scan(root.path());

    assert_eq!(report["inventory"]["kinds"]["programming"]["files"], 1);
    assert_eq!(report["inventory"]["vendored"]["code"], 2);
}

#[test]
fn schema_keeps_kinds_a_closed_map() {
    let schema = codecensus::schema::report_schema();
    let kinds = &schema["$defs"]["Inventory"]["properties"]["kinds"];
    assert_eq!(kinds["additionalProperties"], false);
    let mut keys: Vec<&str> = kinds["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["data", "markup", "programming", "prose"]);
}

/// Stored procedures and triggers are maintained logic: SQL counts as
/// programming lines, not data.
#[test]
fn sql_counts_as_programming() {
    let tree = tempfile::tempdir().unwrap();
    std::fs::write(
        tree.path().join("proc.sql"),
        "CREATE PROCEDURE p()\nBEGIN\n  UPDATE t SET a = 1;\nEND;\n",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    assert_cmd::Command::cargo_bin("codecensus")
        .unwrap()
        .args(["scan", "--no-git", "--out"])
        .arg(out.path())
        .arg(tree.path())
        .assert()
        .success();
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out.path().join("codecensus-report.json")).unwrap())
            .unwrap();
    assert_eq!(report["inventory"]["kinds"]["programming"]["code"], 4);
    assert!(report["inventory"]["kinds"].get("data").is_none());
}
