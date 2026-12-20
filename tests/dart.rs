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

fn scan_dir(root: &std::path::Path, privacy: &[&str]) -> (String, Value) {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z", "--fixed-salt", "s"])
        .args(["--no-git"])
        .args(privacy)
        .assert()
        .success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_str(&text).unwrap();
    (text, json)
}

/// `(scope, name, version status, min)` of every dependency the report names.
fn named(report: &Value) -> Vec<(String, String, String, Option<String>)> {
    report["dependencies"]["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| {
            Some((
                d["scope"].as_str()?.to_string(),
                d["coordinate"]["name"].as_str()?.to_string(),
                d["version"]["status"].as_str()?.to_string(),
                d["version"]["min"].as_str().map(str::to_string),
            ))
        })
        .collect()
}

#[test]
fn pubspec_dependencies_are_named_in_clear_with_scopes_and_versions() {
    // The default `hashed` level: the catalog's names are in clear.
    let (_, report) = scan_dir(&fixture(), &[]);
    let deps = named(&report);
    let has = |scope: &str, name: &str, status: &str, min: Option<&str>| {
        let row = (
            scope.to_string(),
            name.to_string(),
            status.to_string(),
            min.map(str::to_string),
        );
        assert!(deps.contains(&row), "{row:?} in {deps:?}");
    };
    has("compile", "flutter", "absent", None);
    has("compile", "http", "range", Some("1.1.0"));
    has("compile", "flutter_riverpod", "range", Some("2.4.0"));
    has("dev", "build_runner", "range", Some("2.4.0"));
    has("dev", "flutter_test", "absent", None);

    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["by_scope"]["compile"], 7);
    assert_eq!(summary["by_scope"]["dev"], 3);
    assert_eq!(summary["by_visibility"]["public"], 9);
    assert_eq!(
        summary["by_visibility"]["declared_in_scan"], 1,
        "`core` is a package of the scan, reached by path"
    );
    assert_eq!(summary["by_version_status"]["local"], 1);
    assert_eq!(summary["registries"]["local"], 1);
}

#[test]
fn a_pub_name_the_catalog_does_not_know_is_hashed_and_a_foreign_source_is_never_its_key() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("pubspec.yaml"),
        "name: zebracorp_app\n\
         dependencies:\n\
         \x20 http: ^1.0.0\n\
         \x20 zebracorp_billing: ^1.2.3\n\
         \x20 provider:\n\
         \x20   git: https://git.zebracorp.example/provider.git\n\
         \x20 dio:\n\
         \x20   hosted: https://pub.zebracorp.example\n\
         \x20   version: ^5.0.0\n\
         dependency_overrides:\n\
         \x20 zebracorp_billing:\n\
         \x20   path: ../billing\n",
    )
    .unwrap();

    let (text, report) = scan_dir(dir.path(), &[]);
    assert!(!text.contains("zebracorp"), "no client text in hashed mode");
    let summary = &report["dependencies"]["summary"];
    assert_eq!(
        named(&report)
            .iter()
            .map(|d| d.1.as_str())
            .collect::<Vec<_>>(),
        ["http"],
        "only the public hosted package is named"
    );
    assert_eq!(summary["by_visibility"]["public"], 1);
    assert_eq!(summary["by_visibility"]["not_public"], 4);
    assert_eq!(summary["by_version_status"]["external"], 2);
    assert_eq!(summary["by_version_status"]["local"], 1);
    assert_eq!(summary["registries"]["vcs"], 1);
    assert_eq!(summary["registries"]["custom"], 1);
    assert_eq!(summary["registries"]["local"], 1);

    let (text, aggregate) = scan_dir(dir.path(), &["--privacy", "aggregate"]);
    assert!(!text.contains("zebracorp"));
    assert_eq!(
        named(&aggregate).len(),
        1,
        "unnamed ones are counted, not listed"
    );
    assert_eq!(
        aggregate["dependencies"]["dependencies"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let (_, plain) = scan_dir(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    let names: Vec<_> = named(&plain).into_iter().map(|d| d.1).collect();
    assert!(names.contains(&"zebracorp_billing".to_string()));
}

/// A long `+` chain nests one tree level per term. Recursive tree walks used
/// to overflow the scan thread's stack and abort the process, and the Dart
/// metrics walk was quadratic in the depth.
#[test]
fn a_deeply_nested_expression_scans_without_crashing() {
    let tree = tempfile::tempdir().unwrap();
    let chain = "\n    + 1".repeat(50_000);
    fs::write(
        tree.path().join("a.dart"),
        format!("int f() {{\n  return 0{chain};\n}}\n"),
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let started = std::time::Instant::now();
    Command::cargo_bin("codecensus")
        .unwrap()
        .args(["scan", "--no-git", "--out"])
        .arg(out.path())
        .arg(tree.path())
        .assert()
        .code(0);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    let report: Value =
        serde_json::from_slice(&fs::read(out.path().join("codecensus-report.json")).unwrap())
            .unwrap();
    assert_eq!(report["coverage"]["parsed"], 1);
    assert_eq!(report["metrics"]["functions"].as_array().unwrap().len(), 1);
}

/// Native and React Native apps have `ios` and `android` folders too: without
/// Dart in the scan they are not Flutter platforms.
#[test]
fn platform_folders_without_dart_are_not_flutter() {
    let tree = tempfile::tempdir().unwrap();
    for (path, text) in [
        ("ios/Runner/Info.plist", "<plist></plist>\n"),
        ("android/app/src/main/AndroidManifest.xml", "<manifest/>\n"),
        ("index.php", "<?php echo 1;\n"),
    ] {
        let path = tree.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .args(["scan", "--no-git", "--out"])
        .arg(out.path())
        .arg(tree.path())
        .assert()
        .code(0);
    let report: Value =
        serde_json::from_slice(&fs::read(out.path().join("codecensus-report.json")).unwrap())
            .unwrap();
    assert_eq!(
        report["ecosystems"]["dart"]["indicators"],
        serde_json::json!({})
    );
}
