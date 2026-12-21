//! Python at the CLI seam, on the `python-app` fixture. The expected metrics
//! were computed by hand from the SonarSource rules and the policy in
//! `src/extractors/metrics/python.rs`, not copied from the output.

use std::fs;
use std::path::PathBuf;

use assert_cmd::Command;
use serde_json::Value;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("python-app")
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
fn every_python_file_parses_and_is_counted() {
    let report = plain();
    assert_eq!(report["coverage"]["files_with_syntax_errors"], 0);
    assert_eq!(report["metrics"]["languages"]["Python"]["files"], 6);
    assert_eq!(report["inventory"]["languages"]["Python"]["files"], 6);
}

#[test]
fn python_metrics_match_hand_computed_values() {
    let report = plain();
    let case = |id: &str, cyclomatic: u64, cognitive: u64, nesting: u64| {
        let f = function(&report, id);
        let got = (f["cyclomatic"].as_u64(), f["cognitive"].as_u64());
        assert_eq!(got, (Some(cyclomatic), Some(cognitive)), "{id}");
        assert_eq!(f["max_nesting"], nesting, "{id}");
    };
    // One `if`.
    case("shop/cart.py#function:Cart.add", 2, 1, 1);
    // A conditional expression is one decision.
    case("shop/tasks.py#function:notify", 2, 1, 0);
    // Cyclomatic: 1 + for + if + two `and` + inner for + inner if = 7.
    // Cognitive: for 1, if 2, `and` run 1, else 1, inner for 3, inner if 4.
    case("shop/cart.py#function:Cart.load", 7, 12, 4);
    // A generator's `for` and `if` are two decisions: 1 + 2.
    assert_eq!(
        function(&report, "shop/cart.py#function:Cart.total")["cyclomatic"],
        3
    );
    assert_eq!(
        function(&report, "shop/cart.py#function:Cart.total")["kind"],
        "accessor"
    );
    assert_eq!(
        function(&report, "shop/cart.py#function:Cart.__init__")["kind"],
        "constructor"
    );
}

#[test]
fn python_graph_resolves_packages_and_relative_imports() {
    let graph = &plain()["graph"]["languages"]["Python"];
    assert_eq!(graph["nodes"]["file"], 6);
    // `.cart`, `. import tasks`, `shop.cart` (twice, from a test and a task)
    // and `tests` importing `shop.cart` resolve to files of the scan.
    let imports = &graph["edges"]["by_kind"]["import"];
    assert_eq!(imports["internal"], 6);
    assert_eq!(imports["unresolved"], 0);
    assert!(imports["external"].as_u64().unwrap() >= 8, "{imports}");
}

#[test]
fn python_tests_are_found_by_convention() {
    let tests = &plain()["tests"];
    assert_eq!(tests["test_files"], 2);
    assert_eq!(tests["test_functions"], 4);
    assert_eq!(tests["functions"]["pytest"], 2);
    assert_eq!(tests["functions"]["unittest"], 2);
    assert_eq!(tests["assertions"]["throws"], 1);
    assert_eq!(tests["mocking"]["unittest_mock"]["files"], 1);
    assert_eq!(tests["languages"]["python"]["test_files"], 2);
    assert_eq!(tests["languages"]["python"]["production_files"], 4);
}

#[test]
fn manifests_and_the_python_constraint_are_read() {
    let report = plain();
    assert_eq!(
        report["runtimes"]["summary"]["python"]["constraint_min"]["3.10"],
        1
    );
    let manifests = report["dependencies"]["manifests"].as_array().unwrap();
    let systems: Vec<_> = manifests
        .iter()
        .filter_map(|m| m["build_system"].as_str())
        .collect();
    assert!(systems.contains(&"pyproject"), "{systems:?}");
    assert!(systems.contains(&"requirements"), "{systems:?}");
    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["by_scope"]["dev"], 2);
}

#[test]
fn python_ecosystems_touchpoints_and_clones_are_read() {
    let report = plain();
    let python = &report["ecosystems"]["python"];
    assert_eq!(python["source_files"], 6);
    for key in ["django", "celery", "pandas", "requests", "sqlalchemy"] {
        // Source import, `pyproject.toml` and `requirements.txt`.
        assert_eq!(python["indicators"][key]["files"], 3, "{key}");
    }
    assert_eq!(python["counts"]["types"], 2);
    assert_eq!(python["counts"]["async_functions"], 1);
    assert_eq!(python["counts"]["awaits"], 1);
    assert_eq!(python["counts"]["decorators"], 3);
    assert_eq!(python["counts"]["future_imports"], 1);
    assert_eq!(report["touchpoints"]["databases"]["postgresql"]["files"], 1);
    assert_eq!(report["touchpoints"]["file_io"]["files"], 1);
    assert_eq!(
        report["touchpoints"]["http_clients"]["python_http"]["files"],
        3
    );
    assert_eq!(report["clones"]["languages"]["Python"]["files"], 6);
}

/// A long `+` chain nests one tree level per term. Recursive tree walks used
/// to overflow the scan thread's stack and abort the process.
#[test]
fn a_catalog_package_pinned_to_a_private_index_is_not_named() {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("pyproject.toml"),
        "[project]\nname = \"app\"\ndependencies = [\"django>=4.2\", \"flask\"]\n\n\
[tool.uv.sources]\ndjango = { index = \"company\" }\n\n\
[[tool.uv.index]]\nname = \"company\"\nurl = \"https://pkgs.acme.internal/simple\"\n",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root.path())
        .arg("--out")
        .arg(out.path())
        .args([
            "--fixed-clock",
            "2026-01-01T00:00:00Z",
            "--fixed-salt",
            "s",
            "--no-git",
        ])
        .assert()
        .success();
    let report: Value = serde_json::from_str(
        &fs::read_to_string(out.path().join("codecensus-report.json")).unwrap(),
    )
    .unwrap();
    let deps = report["dependencies"]["dependencies"].as_array().unwrap();
    // flask comes from the public registry and keeps its name.
    let flask = deps
        .iter()
        .find(|d| d["coordinate"]["name"] == "flask")
        .unwrap();
    assert_eq!(flask["coordinate"]["visibility"], "public");
    // django is a catalog package, but pinned to a company index: hashed.
    let private = deps
        .iter()
        .find(|d| d["version"]["status"] == "external")
        .expect("django moved off the public registry");
    assert_eq!(private["coordinate"]["visibility"], "not_public");
    assert!(private["coordinate"].get("name").is_none());
    assert!(private["coordinate"].get("id").is_some());
    assert_eq!(
        report["dependencies"]["summary"]["private_dependency_indicators"]
            ["not_public_dependencies"],
        1
    );
}

#[test]
fn a_deeply_nested_expression_scans_without_crashing() {
    let tree = tempfile::tempdir().unwrap();
    let chain = "\n    + 1".repeat(50_000);
    fs::write(
        tree.path().join("a.py"),
        format!("def f():\n    return (0{chain})\n"),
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
