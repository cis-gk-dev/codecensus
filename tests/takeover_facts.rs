//! Facts that change what taking over a system costs, end to end: whole trees
//! in, the report out. Each part has a tree that shows the fact and one that
//! only looks like it, and nothing of a tree's own names leaves in `hashed`.

use std::fs;

use assert_cmd::prelude::*;
use serde_json::{json, Value};
use std::process::Command;

fn scan(files: &[(&str, &str)], privacy: &str) -> Value {
    let tree = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = tree.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command
        .arg("scan")
        .arg(tree.path())
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "takeover-test", "--privacy", privacy]);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    command.assert().success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn plain(files: &[(&str, &str)]) -> Value {
    scan(files, "plain")
}

fn product_code(report: &Value) -> &Value {
    &report["inventory"]["roles"]["product"]["kinds"]["programming"]["code"]
}

#[test]
fn a_pro_file_is_prolog_only_when_it_has_a_clause() {
    let report = plain(&[
        (
            "android/app/proguard-rules.pro",
            "# keep\n-keep class com.acme.** { *; }\n-dontwarn com.acme.x\n",
        ),
        ("viewer/viewer.pro", "TEMPLATE = app\nSOURCES += main.cpp\n"),
        (
            "logic/family.pro",
            "parent(a, b).\nchild(X, Y) :- parent(Y, X).\n",
        ),
    ]);
    let prolog = &report["inventory"]["languages"]["Prolog"];
    assert_eq!(prolog["files"], 1);
    assert_eq!(prolog["code"], 2);
    assert_eq!(report["coverage"]["unknown_extensions"]["pro"], 2);
}

#[test]
fn unknown_extensions_and_domain_files_are_the_repositorys_own() {
    let report = plain(&[
        (".gitignore", "/exports/\n*.log\n"),
        ("drawings/a.dxf", "0\nSECTION\n"),
        ("drawings/b.sfc", "x\n"),
        ("models/part.obj", "v 0 0 0\n"),
        ("models/part.stl", "solid\n"),
        ("maps/area.geojson", "{}\n"),
        ("exports/c.dxf", "0\n"),
        ("exports/d.dcm", "x\n"),
        ("run.log", "x\n"),
    ]);
    let unknown = &report["coverage"]["unknown_extensions"];
    assert_eq!(unknown["dxf"], 1);
    assert_eq!(unknown["log"], Value::Null);
    assert_eq!(
        report["inventory"]["domain_files"],
        json!({"cad": 2, "gis": 1, "medical_imaging": 0, "audio": 0, "three_d": 2})
    );
}

#[test]
fn scripts_are_the_product_when_nothing_else_is() {
    let script = "import sys\n\n\ndef main():\n    print(sys.argv)\n\n\nmain()\n";
    let alone = plain(&[
        ("README.md", "# Render\n"),
        ("skills/render/scripts/render.py", script),
        ("skills/render/spec.json", "{\"a\": 1}\n"),
        ("schema.sql", "SELECT 1;\n"),
        ("install.sh", "echo a\n"),
        ("tests/test_render.py", "def test_a():\n    assert True\n"),
    ]);
    assert_eq!(product_code(&alone), 5, "render.py and the SQL");
    let beside = plain(&[("src/app.py", "x = 1\n"), ("scripts/render.py", script)]);
    assert_eq!(product_code(&beside), 1);
}
