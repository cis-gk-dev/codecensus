//! Framework script metrics at the CLI seam: Vue SFCs, Svelte components and
//! inline HTML scripts keep their file and line identity.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";

fn fixture() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("src")).unwrap();
    fs::create_dir_all(root.path().join("public")).unwrap();
    fs::create_dir_all(root.path().join("docs")).unwrap();

    fs::write(
        root.path().join("src/App.vue"),
        r#"<template>
  <script>function templateFake() {}</script>
  <div>{{ "<script>function expressionFake() {}</script>" }}</div>
</template>

<script setup lang="ts">
function decide(value: number): number {
  if (value > 10) {
    return value;
  }
  return 0;
}
const fail = (text: string) => {
  if (text) return 1;
  return 0;
};
</script>

<script type="application/json">{"code":"function dataFake() {}"}</script>
<script lang="coffee">square = (x) -> x * x</script>
<style scoped>
  div::before { content: "<script>function styleFake() {}</script>"; }
</style>
"#,
    )
    .unwrap();

    fs::write(
        root.path().join("src/Counter.svelte"),
        r#"<script context="module" lang="ts">
export function load() {
  return {};
}
</script>

<p>{count}</p>
<script>
function bump() {
  count += 1;
}
</script>
"#,
    )
    .unwrap();

    fs::write(
        root.path().join("public/index.html"),
        r#"<!doctype html>
<html><body>
<script>
function boot() {
  if (ready) start();
}
</script>
<script type="application/json">{"code":"function hidden() {}"}</script>
<script src="app.js"></script>
<template><script>function inert() {}</script></template>
</body></html>
"#,
    )
    .unwrap();

    fs::write(
        root.path().join("docs/example.html"),
        r#"<!doctype html>
<script>
describe("example docs", () => {
  it("is not a repository test", () => {});
});
</script>
"#,
    )
    .unwrap();

    fs::write(
        root.path().join("src/TemplateOnly.vue"),
        "<template><div>Hello</div></template>\n<style>div { color: red; }</style>\n",
    )
    .unwrap();

    fs::write(
        root.path().join("src/External.svelte"),
        "<p>Hello</p>\n<script src=\"./app.js\"></script>\n",
    )
    .unwrap();

    fs::write(
        root.path().join("src/Unsupported.vue"),
        "<template><div>Hello</div></template>\n<script lang=\"coffee\">square = (x) -> x * x</script>\n",
    )
    .unwrap();

    root
}

fn scan(root: &Path, privacy: &str) -> (String, Value) {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args([
            "--fixed-clock",
            FIXED_CLOCK,
            "--fixed-salt",
            "test-salt",
            "--no-git",
            "--privacy",
            privacy,
        ])
        .args(
            (privacy == "plain")
                .then_some(["--confirm-plain"])
                .into_iter()
                .flatten(),
        )
        .assert()
        .success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    let value = serde_json::from_str(&text).unwrap();
    (text, value)
}

fn function<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["metrics"]["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|function| function["id"] == id)
        .unwrap_or_else(|| panic!("no function {id}"))
}

fn coverage_status<'a>(report: &'a Value, id: &str) -> &'a str {
    report["coverage"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["id"] == id)
        .unwrap_or_else(|| panic!("no coverage record for {id}"))["status"]
        .as_str()
        .unwrap()
}

#[test]
fn framework_scripts_are_measured_with_original_file_and_line_identity() {
    let root = fixture();
    let (_, report) = scan(root.path(), "plain");
    let languages = &report["metrics"]["languages"];

    assert_eq!(languages["Vue"]["files"], 1);
    assert_eq!(languages["Vue"]["functions"]["count"], 2);
    assert_eq!(languages["Svelte"]["files"], 1);
    assert_eq!(languages["Svelte"]["functions"]["count"], 2);
    assert_eq!(languages["HTML"]["files"], 2);
    assert_eq!(languages["HTML"]["functions"]["count"], 2);

    let decide = function(&report, "src/App.vue#function:decide");
    assert_eq!(decide["file"], "src/App.vue");
    assert_eq!(decide["length_lines"], 6);
    assert_eq!(decide["parameters"], 1);
    assert_eq!(decide["cyclomatic"], 2);
    assert_eq!(decide["cognitive"], 1);
    assert_eq!(decide["max_nesting"], 1);
    assert_eq!(decide["kind"], "function");

    let fail = function(&report, "src/App.vue#function:fail");
    assert_eq!(fail["file"], "src/App.vue");
    assert_eq!(fail["length_lines"], 4);
    assert_eq!(fail["cyclomatic"], 2);

    let load = function(&report, "src/Counter.svelte#function:load");
    assert_eq!(load["file"], "src/Counter.svelte");
    assert_eq!(load["length_lines"], 3);
    let bump = function(&report, "src/Counter.svelte#function:bump");
    assert_eq!(bump["file"], "src/Counter.svelte");
    assert_eq!(bump["length_lines"], 3);

    let boot = function(&report, "public/index.html#function:boot");
    assert_eq!(boot["file"], "public/index.html");
    assert_eq!(boot["length_lines"], 3);
    assert_eq!(boot["cyclomatic"], 2);

    let function_names: BTreeSet<&str> = report["metrics"]["functions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|function| function["id"].as_str().unwrap())
        .collect();
    for fake in [
        "templateFake",
        "expressionFake",
        "dataFake",
        "styleFake",
        "hidden",
        "inert",
    ] {
        assert!(
            !function_names.iter().any(|id| id.contains(fake)),
            "inert or templated code {fake} leaked into metrics"
        );
    }

    // Vue, Svelte and HTML files with supported scripts are parsed; files
    // with only templates, external scripts or unsupported lang stay counted
    // only.
    assert_eq!(coverage_status(&report, "src/App.vue"), "parsed");
    assert_eq!(coverage_status(&report, "src/Counter.svelte"), "parsed");
    assert_eq!(coverage_status(&report, "public/index.html"), "parsed");
    assert_eq!(coverage_status(&report, "docs/example.html"), "parsed");
    assert_eq!(
        coverage_status(&report, "src/TemplateOnly.vue"),
        "counted_only"
    );
    assert_eq!(
        coverage_status(&report, "src/External.svelte"),
        "counted_only"
    );
    assert_eq!(
        coverage_status(&report, "src/Unsupported.vue"),
        "counted_only"
    );

    // A docs HTML inline script is code for metrics, not a test file for the
    // testing extractor.
    assert_eq!(report["tests"]["test_functions"], 0);
    assert_eq!(report["tests"]["test_files"], 0);
}

#[test]
fn component_metrics_preserve_hashed_ids_and_aggregate_distributions() {
    let root = fixture();
    let (hashed_text, hashed) = scan(root.path(), "hashed");
    let (_, aggregate) = scan(root.path(), "aggregate");

    assert_eq!(hashed["metrics"]["functions"].as_array().unwrap().len(), 6);
    assert_eq!(
        hashed["metrics"]["languages"],
        aggregate["metrics"]["languages"]
    );
    assert_eq!(aggregate["metrics"]["functions"], serde_json::json!([]));
    assert_eq!(aggregate["metrics"]["types"], serde_json::json!([]));

    let ids: Vec<&str> = hashed["metrics"]["functions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|function| function["id"].as_str().unwrap())
        .collect();
    let unique: BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len());
    assert!(ids
        .iter()
        .all(|id| id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit())));

    for secret in [
        "src/App.vue",
        "src/Counter.svelte",
        "public/index.html",
        "decide",
        "bump",
    ] {
        assert!(
            !hashed_text.contains(secret),
            "hashed report leaked {secret}"
        );
    }
}

#[test]
fn the_role_of_a_function_survives_hashing_and_aggregation() {
    let root = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write("src/a.ts", "export function a() { return 1; }\n");
    write("tests/support/b.ts", "export function b() { return 1; }\n");
    write(
        "scripts/c.ts",
        "function c() { return 1; }\nfunction d() { return 1; }\n",
    );
    let count = |report: &Value, role: &str| {
        report["metrics"]["languages"]["TypeScript"]["roles"][role]["functions"]["count"].as_u64()
    };
    for privacy in ["plain", "hashed", "aggregate"] {
        let (_, report) = scan(root.path(), privacy);
        assert_eq!(count(&report, "product"), Some(1), "{privacy}");
        assert_eq!(count(&report, "test"), Some(1), "{privacy}");
        assert_eq!(count(&report, "tooling"), Some(2), "{privacy}");
        assert_eq!(count(&report, "content"), None, "{privacy}");
        let all = &report["metrics"]["languages"]["TypeScript"]["functions"];
        assert_eq!(all["count"], 4, "{privacy}");
        if privacy == "aggregate" {
            continue;
        }
        let roles = |records: &Value| {
            let mut roles: Vec<String> = records
                .as_array()
                .unwrap()
                .iter()
                .map(|record| record["role"].as_str().unwrap().to_string())
                .collect();
            roles.sort();
            roles
        };
        assert_eq!(
            roles(&report["inventory"]["files"]),
            ["product", "test", "tooling"]
        );
        assert_eq!(
            roles(&report["metrics"]["functions"]),
            ["product", "test", "tooling", "tooling"]
        );
    }
}
