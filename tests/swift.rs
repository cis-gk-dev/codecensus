//! Swift at the CLI seam, on the `swift-app` fixture. The expected metrics
//! were computed by hand from the SonarSource rules and the policy in
//! `src/extractors/metrics/swift.rs`, not copied from the output.

use std::fs;
use std::path::PathBuf;

use assert_cmd::Command;
use serde_json::Value;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("swift-app")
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
fn every_swift_file_parses_and_is_counted() {
    let report = plain();
    assert_eq!(report["coverage"]["files_with_syntax_errors"], 0);
    assert_eq!(report["metrics"]["languages"]["Swift"]["files"], 7);
    assert_eq!(report["inventory"]["languages"]["Swift"]["files"], 7);
}

#[test]
fn swift_metrics_match_hand_computed_values() {
    let report = plain();
    let case = |id: &str, cyclomatic: u64, cognitive: u64, nesting: u64| {
        let f = function(&report, id);
        let got = (f["cyclomatic"].as_u64(), f["cognitive"].as_u64());
        assert_eq!(got, (Some(cyclomatic), Some(cognitive)), "{id}");
        assert_eq!(f["max_nesting"], nesting, "{id}");
    };
    // One `guard`.
    case("Sources/Shop/Cart.swift#function:Cart.add(_:)", 2, 1, 1);
    // Cyclomatic: 1 + for + if + `&&` + inner for + inner if = 6.
    // Cognitive: for 1, if 2, `&&` run 1, else 1, inner for 3, inner if 4.
    case("Sources/Shop/Cart.swift#function:Cart.load(_:)", 6, 12, 4);
    assert_eq!(
        function(&report, "Sources/Shop/Cart.swift#function:Cart.total")["kind"],
        "accessor"
    );
    assert_eq!(
        function(&report, "Sources/Shop/Cart.swift#function:Cart.init()")["kind"],
        "constructor"
    );
    assert_eq!(report["metrics"]["languages"]["Swift"]["types"]["count"], 7);
}

#[test]
fn swift_graph_resolves_modules_and_heritage() {
    let graph = &plain()["graph"]["languages"]["Swift"];
    assert_eq!(graph["nodes"]["file"], 7);
    // `Shop` is a target of the scan: `main`, `CartTests` and `LoaderTests`
    // import it. Foundation, Alamofire, SwiftUI, XCTest, Testing and
    // PackageDescription are external.
    let imports = &graph["edges"]["by_kind"]["import"];
    assert_eq!(imports["internal"], 3);
    assert_eq!(imports["external"], 7);
    assert_eq!(imports["unresolved"], 0);
    // `Cart: Priced` is internal; `CartTests: XCTestCase` is not.
    let extends = &graph["edges"]["by_kind"]["extends"];
    assert_eq!(
        (extends["internal"].as_u64(), extends["external"].as_u64()),
        (Some(1), Some(1))
    );
}

#[test]
fn swift_tests_are_found_by_convention() {
    let tests = &plain()["tests"];
    assert_eq!(tests["test_files"], 2);
    assert_eq!(tests["test_functions"], 3);
    assert_eq!(tests["functions"]["xctest"], 2);
    assert_eq!(tests["functions"]["swift_testing"], 1);
    assert_eq!(tests["assertions"]["throws"], 1);
    assert_eq!(tests["languages"]["swift"]["test_files"], 2);
}

#[test]
fn package_swift_is_read_without_naming_private_packages() {
    let report = plain();
    let deps = report["dependencies"]["dependencies"].as_array().unwrap();
    let names: Vec<_> = deps
        .iter()
        .map(|d| d["coordinate"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "alamofire/alamofire",
            "pointfreeco/swift-composable-architecture",
            "billing"
        ]
    );
    assert_eq!(deps[2]["coordinate"]["visibility"], "not_public");
    let runtimes = &report["runtimes"]["summary"];
    assert_eq!(runtimes["swift"]["constraint_min"]["5.9"], 1);
    assert_eq!(runtimes["ios"]["constraint_min"]["15"], 1);
}

#[test]
fn swift_ecosystems_and_touchpoints_are_read() {
    let report = plain();
    let swift = &report["ecosystems"]["swift"];
    assert_eq!(swift["source_files"], 6);
    assert_eq!(swift["indicators"]["swift_ui"]["files"], 1);
    // The `Loader` import and `Package.swift`.
    assert_eq!(swift["indicators"]["alamofire"]["files"], 2);
    assert_eq!(swift["counts"]["types"], 7);
    assert_eq!(swift["counts"]["async_functions"], 1);
    assert_eq!(swift["counts"]["awaits"], 1);
    assert_eq!(swift["counts"]["force_unwraps"], 1);
    assert_eq!(swift["counts"]["force_tries"], 1);
    assert_eq!(
        report["touchpoints"]["http_clients"]["swift_http"]["files"],
        1
    );
    assert_eq!(report["touchpoints"]["file_io"]["files"], 1);
}
