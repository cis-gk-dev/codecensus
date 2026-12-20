//! Kotlin at the CLI seam, on the `kotlin-app` fixture. The expected metrics
//! were computed by hand from the SonarSource rules and the policy in
//! `src/extractors/metrics/kotlin.rs`, not copied from the output.

use std::fs;
use std::path::PathBuf;

use assert_cmd::Command;
use serde_json::Value;

fn plain() -> Value {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("kotlin-app");
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z", "--fixed-salt", "s"])
        .args(["--no-git", "--privacy", "plain", "--confirm-plain"])
        .assert()
        .success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn function<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["metrics"]["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no function {id}"))
}

#[test]
fn every_kotlin_file_parses_and_is_counted() {
    let report = plain();
    assert_eq!(report["coverage"]["files_with_syntax_errors"], 0);
    assert_eq!(report["metrics"]["languages"]["Kotlin"]["files"], 5);
}

#[test]
fn kotlin_metrics_match_hand_computed_values() {
    let report = plain();
    // 1 + for + if + && + else if + two when entries; cognitive: for 1,
    // if 2 (nested once), && 1, else if 1, when 1.
    let total = function(
        &report,
        "app/src/main/kotlin/shop/data/Cart.kt#function:Cart.total(Offer)",
    );
    assert_eq!(total["cyclomatic"], 7);
    assert_eq!(total["cognitive"], 6);
    assert_eq!(total["max_nesting"], 2);
}

#[test]
fn kotlin_ecosystems_are_read_from_imports_and_modifiers() {
    let report = plain();
    let kotlin = &report["ecosystems"]["kotlin"];
    assert_eq!(kotlin["source_files"], 4);
    for indicator in ["android", "jetpack_compose", "ktor", "coroutines"] {
        assert!(kotlin["indicators"][indicator].is_object(), "{indicator}");
    }
    assert_eq!(kotlin["counts"]["data_classes"], 1);
    assert_eq!(kotlin["counts"]["sealed_types"], 1);
    assert_eq!(kotlin["counts"]["suspend_functions"], 2);
    assert_eq!(kotlin["counts"]["composables"], 1);
    assert_eq!(kotlin["counts"]["extension_functions"], 1);
}
