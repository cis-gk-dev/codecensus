//! Dart and Flutter at the CLI seam, on the `flutter-app` fixture. The expected
//! metrics were computed by hand from the SonarSource rules and the policy in
//! `src/extractors/metrics/dart.rs`, not copied from the output.

use std::fs;
use std::path::PathBuf;

use assert_cmd::Command;
use serde_json::Value;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("flutter-app")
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
fn every_dart_file_parses_and_is_counted() {
    let report = plain();
    assert_eq!(report["coverage"]["files_with_syntax_errors"], 0);
    assert_eq!(report["metrics"]["languages"]["Dart"]["files"], 6);
    assert_eq!(report["inventory"]["languages"]["Dart"]["files"], 6);
}

#[test]
fn dart_metrics_match_hand_computed_values() {
    let report = plain();
    let case = |id: &str, cyclomatic: u64, cognitive: u64, nesting: u64| {
        let f = function(&report, id);
        let got = (f["cyclomatic"].as_u64(), f["cognitive"].as_u64());
        assert_eq!(got, (Some(cyclomatic), Some(cognitive)), "{id}");
        assert_eq!(f["max_nesting"], nesting, "{id}");
    };
    // A ternary is one decision.
    case("lib/main.dart#function:ShopApp.build", 2, 1, 0);
    // One `if`.
    case("lib/src/cart.dart#function:Cart.add", 2, 1, 1);
    // if (1), && (1), else (1), for inside else (1 + 1), if inside the for
    // (1 + 2): cognitive 8. Cyclomatic is 1 + if + && + for + if.
    case(
        "lib/src/product_page.dart#function:_ProductPageState.load",
        5,
        8,
        3,
    );
    assert_eq!(
        function(&report, "lib/src/cart.dart#function:Cart.total")["kind"],
        "accessor"
    );
    assert_eq!(
        function(&report, "lib/main.dart#function:ShopApp.new")["kind"],
        "constructor"
    );
}

#[test]
fn dart_graph_resolves_package_relative_and_part_imports() {
    let graph = &plain()["graph"]["languages"]["Dart"];
    assert_eq!(graph["nodes"]["file"], 6);
    // `package:shop/src/cart.dart`, `package:core/core.dart` (another package
    // of the scan), `src/product_page.dart` and `cart.dart` resolve to files.
    let imports = &graph["edges"]["by_kind"]["import"];
    assert!(imports["internal"].as_u64().unwrap() >= 5, "{imports}");
    // `part 'main.g.dart'` is generated code that is not checked in.
    assert_eq!(imports["unresolved"], 1);
    // `package:flutter`, `dart:convert`, `package:http` and others.
    assert!(imports["external"].as_u64().unwrap() >= 5, "{imports}");
}

#[test]
fn dart_tests_are_found_by_convention_and_pubspec() {
    let tests = &plain()["tests"];
    assert_eq!(tests["test_files"], 2);
    assert_eq!(tests["test_functions"], 4);
    assert_eq!(tests["functions"]["flutter_test"], 4);
    assert_eq!(tests["assertions"]["fluent"], 4);
    assert_eq!(tests["mocking"]["mockito"]["files"], 2);
    assert_eq!(tests["e2e"]["flutter_integration_test"]["files"], 2);
    assert_eq!(tests["languages"]["dart"]["test_files"], 2);
    assert_eq!(tests["languages"]["dart"]["production_files"], 4);
}

#[test]
fn pubspec_gives_the_sdk_constraint_and_counts_the_lock() {
    let report = plain();
    let targets = &report["runtimes"]["summary"]["dart"];
    assert_eq!(targets["constraint_min"]["3.2.0"], 1);
    assert_eq!(targets["constraint_min"]["3.0.0"], 1);
    let manifests = &report["dependencies"]["manifests"];
    let root = manifests
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "pubspec.yaml")
        .unwrap();
    assert_eq!(root["build_system"], "pub");
    assert_eq!(root["lockfiles"][0]["kind"], "pub");
    assert_eq!(root["lockfiles"][0]["packages"], 2);
}

#[test]
fn flutter_is_recognized_with_its_platforms_widgets_and_packages() {
    let dart = &plain()["ecosystems"]["dart"];
    assert_eq!(dart["source_files"], 6);
    for key in [
        "flutter",
        "flutter_material",
        "riverpod",
        "go_router",
        "build_runner",
        "local_database",
        "platform_android",
        "platform_ios",
        "platform_web",
    ] {
        assert!(
            dart["indicators"][key]["files"].as_u64().unwrap() >= 1,
            "{key}"
        );
    }
    assert_eq!(dart["counts"]["stateless_widgets"], 1);
    assert_eq!(dart["counts"]["stateful_widgets"], 1);
    assert_eq!(dart["counts"]["states"], 1);
    assert_eq!(dart["counts"]["parts"], 1);
}

#[test]
fn dart_touchpoints_and_clones_are_read() {
    let report = plain();
    assert_eq!(report["touchpoints"]["databases"]["sqlite"]["files"], 2);
    assert_eq!(
        report["touchpoints"]["http_clients"]["dart_http"]["files"],
        2
    );
    assert_eq!(report["clones"]["languages"]["Dart"]["files"], 6);
}
