//! Whole trees in, the report out.

use std::fs;

use assert_cmd::prelude::*;
use serde_json::Value;
use std::process::Command;

pub fn scan(files: &[(&str, &str)], privacy: &str) -> Value {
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

pub fn plain(files: &[(&str, &str)]) -> Value {
    scan(files, "plain")
}
