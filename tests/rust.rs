//! Rust at the CLI seam, on the `rust-app` fixture (a two-crate workspace).
//! The expected metrics were computed by hand from the SonarSource rules and
//! the policy in `src/extractors/metrics/rust.rs`, not copied from the output.

use std::fs;
use std::path::PathBuf;

use assert_cmd::Command;
use serde_json::Value;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("rust-app")
}

fn plain() -> Value {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(fixture())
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
fn every_rust_file_parses_and_is_counted() {
    let report = plain();
    assert_eq!(report["coverage"]["files_with_syntax_errors"], 0);
    assert_eq!(report["metrics"]["languages"]["Rust"]["files"], 6);
    assert_eq!(report["inventory"]["languages"]["Rust"]["files"], 6);
    assert_eq!(
        report["metrics"]["languages"]["Rust"]["functions"]["count"],
        12
    );
}

#[test]
fn rust_metrics_match_hand_computed_values() {
    let report = plain();
    let case = |id: &str, cyclomatic: u64, cognitive: u64, nesting: u64, parameters: u64| {
        let f = function(&report, id);
        let got = (f["cyclomatic"].as_u64(), f["cognitive"].as_u64());
        assert_eq!(got, (Some(cyclomatic), Some(cognitive)), "{id}");
        assert_eq!(f["max_nesting"], nesting, "{id}");
        assert_eq!(f["parameters"], parameters, "{id}");
    };
    // One `if`; `&mut self` is not a parameter.
    case("crates/core/src/cart.rs#function:Cart.add", 2, 1, 1, 2);
    // `for` (1), `if` inside it (1), `&&` (1): cyclomatic 4. Cognitive: for 1,
    // if nested once 2, `&&` 1.
    case("crates/core/src/cart.rs#function:Cart.total", 4, 4, 2, 0);
    // `if` and `&&`; `.await` and `unsafe` add nothing.
    case("crates/app/src/main.rs#function:main", 3, 2, 1, 0);
    // `Type.name` for a method; a function of an inline module is `module.name`.
    assert_eq!(
        function(&report, "crates/core/src/money.rs#function:Money.new")["kind"],
        "method"
    );
    assert_eq!(
        function(&report, "crates/app/src/db.rs#function:save")["kind"],
        "function"
    );
    function(
        &report,
        "crates/core/src/cart.rs#function:tests.totals_the_lines",
    );
}

#[test]
fn rust_graph_resolves_mod_use_crate_super_and_workspace_crates() {
    let graph = &plain()["graph"]["languages"]["Rust"];
    assert_eq!(graph["nodes"]["file"], 6);
    let imports = &graph["edges"]["by_kind"]["import"];
    // `mod` and `use` across the module tree of both crates, `crate::`,
    // `super::`, and `shop_core::` (a crate of the scan), and the
    // `use super::*` of the inline test module (an edge to its own file).
    assert_eq!(imports["internal"], 13);
    // `clap`, `sqlx` and `serde` twice.
    assert_eq!(imports["external"], 4);
    assert_eq!(graph["nodes"]["external"], 3);
    // `mod missing;` has no file, and `super::missing_module` is no module.
    assert_eq!(imports["unresolved"], 2);
}

#[test]
fn rust_tests_inline_modules_tests_dirs_tokio_insta_and_mockall() {
    let tests = &plain()["tests"];
    assert_eq!(tests["test_files"], 1);
    assert_eq!(tests["test_functions"], 4);
    assert_eq!(tests["functions"]["rust_test"], 3);
    assert_eq!(tests["functions"]["tokio_test"], 1);
    assert_eq!(tests["assertions"]["equal"], 4);
    assert_eq!(tests["assertions"]["true"], 1);
    assert_eq!(tests["assertions"]["other"], 1);
    assert_eq!(tests["frameworks"]["insta"]["files"], 2);
    assert_eq!(tests["mocking"]["mockall"]["files"], 1);
    // The inline `#[cfg(test)]` module is test lines of a production file.
    assert_eq!(tests["languages"]["rust"]["test_files"], 1);
    assert_eq!(tests["languages"]["rust"]["production_files"], 5);
    assert_eq!(tests["languages"]["rust"]["test_lines"], 30);
}

#[test]
fn cargo_manifests_give_dependencies_workspace_editions_and_the_lock() {
    let report = plain();
    let manifests = report["dependencies"]["manifests"].as_array().unwrap();
    assert_eq!(manifests.len(), 3);
    let root = manifests.iter().find(|m| m["id"] == "Cargo.toml").unwrap();
    assert_eq!(root["build_system"], "cargo");
    assert_eq!(root["lockfiles"][0]["kind"], "cargo");
    // Four crates with a `source`; the two workspace crates are not packages
    // the build pins.
    assert_eq!(root["lockfiles"][0]["packages"], 4);

    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["manifests"]["cargo"], 3);
    assert_eq!(summary["by_scope"]["dev"], 2);
    assert_eq!(summary["by_scope"]["optional"], 1);
    assert_eq!(summary["by_role"]["managed"], 2);
    assert_eq!(summary["by_version_status"]["local"], 1);
    assert_eq!(summary["registries"]["vcs"], 1);
    assert_eq!(summary["by_visibility"]["declared_in_scan"], 1);

    let runtimes = &report["runtimes"]["summary"]["rust"];
    assert_eq!(runtimes["constraint_min"]["1.74"], 1);
    assert_eq!(runtimes["source"]["2021"], 2);
}

#[test]
fn rust_ecosystems_and_touchpoints() {
    let report = plain();
    let rust = &report["ecosystems"]["rust"];
    assert_eq!(rust["source_files"], 6);
    assert_eq!(rust["indicators"]["tokio"]["files"], 4);
    assert_eq!(rust["indicators"]["clap"]["files"], 2);
    assert_eq!(rust["indicators"]["serde"]["files"], 3);
    assert_eq!(rust["counts"]["unsafe_blocks"], 1);
    assert_eq!(rust["counts"]["unwraps"], 2);
    assert_eq!(rust["counts"]["async_functions"], 2);

    let touchpoints = &report["touchpoints"];
    assert_eq!(touchpoints["http_clients"]["rust_http"]["files"], 2);
    assert_eq!(touchpoints["databases"]["postgresql"]["files"], 1);
    assert_eq!(touchpoints["databases"]["other"]["files"], 2);
}
