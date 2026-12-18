//! Leakage canary for the JS/React and PHP `ecosystems` facts: client-named
//! hooks, components, functions, constants, classes and imported packages. The
//! section counts them and keeps no name: it is free of every token in all
//! three privacy modes, and the whole report is free of them in `hashed` and
//! `aggregate`.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

const LEAKS: usize = 14;

fn leak(n: usize) -> String {
    format!("webleak{n:02}zqx")
}

const TREE: &[(&str, &str)] = &[
    (
        "{z0}/package.json",
        "{\"name\":\"{z1}\",\"dependencies\":{\"react\":\"^18.0.0\",\"@{z2}/{z3}\":\"1.0.0\",\
         \"vite\":\"5\"},\"scripts\":{\"{z4}\":\"vite\"}}\n",
    ),
    (
        "{z0}/src/{z5}.tsx",
        "import { useState } from 'react';\nimport { {z6} } from '@{z2}/{z3}';\n\
         export const {z7} = 12;\n\
         export function P{z8}(props: any) {\n  const [{z9}, set{z9}] = useState(0);\n  \
         useX{z10}();\n  return <div>{props.{z9}}</div>;\n}\n\
         export class {z11}Card extends React.Component { render() { return <i/>; } }\n",
    ),
    (
        "{z0}/src/{z12}.js",
        "var $ = require('jquery');\n$('#{z13}').hide();\nmodule.exports = function {z12}() {};\n",
    ),
    (
        "{z0}/{z4}/lib.php",
        "<?php\nclass {z5}Model extends {z6}Base {\n  public function {z8}() { return mysql_query('{z9}'); }\n}\n\
         function {z10}() { global ${z11}; return $_GET['{z12}']; }\n\
         define('{z7}', 1);\nadd_action('{z13}', '{z10}');\n",
    ),
];

fn fill(template: &str) -> String {
    let mut out = template.to_string();
    for n in (0..LEAKS).rev() {
        out = out.replace(&format!("{{z{n}}}"), &leak(n));
    }
    out
}

fn build(parent: &Path) -> PathBuf {
    let root = parent.join("web-root");
    for (path, source) in TREE {
        let path = root.join(fill(path));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, fill(source)).unwrap();
    }
    root
}

fn scan(root: &Path, privacy: &str) -> (Vec<u8>, Value) {
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "canary-salt", "--privacy", privacy]);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    command.assert().success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_slice(&bytes).unwrap();
    (bytes, json)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

#[test]
fn no_name_reaches_the_ecosystems_section_in_any_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    for privacy in ["hashed", "aggregate", "plain"] {
        let (bytes, report) = scan(&root, privacy);
        let section = serde_json::to_vec(&report["ecosystems"]).unwrap();
        assert!(!contains(&section, b"webleak"), "{privacy}: {section:?}");
        if privacy != "plain" {
            assert!(!contains(&bytes, b"webleak"), "{privacy}");
        }
        let js = &report["ecosystems"]["js"];
        assert_eq!(js["hooks"]["use_state"], 1, "{privacy}");
        assert_eq!(js["hooks"]["custom"], 1, "{privacy}");
        assert_eq!(js["counts"]["class_components"], 1, "{privacy}");
        assert_eq!(js["counts"]["function_components"], 1, "{privacy}");
        assert_eq!(js["counts"]["any_types"], 1, "{privacy}");
        assert_eq!(js["indicators"]["jquery"]["evidence"], 2, "{privacy}");
        assert_eq!(js["react_majors"]["18"], 1, "{privacy}");
        let php = &report["ecosystems"]["php"];
        assert_eq!(php["removed_apis"]["mysql"], 1, "{privacy}");
        assert_eq!(php["superglobals"]["get"], 1, "{privacy}");
        assert_eq!(php["counts"]["global_statements"], 1, "{privacy}");
        assert_eq!(php["indicators"]["wordpress"]["evidence"], 1, "{privacy}");
    }
}

#[test]
fn the_check_can_fail() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    let (bytes, _) = scan(&root, "plain");
    assert!(
        contains(&bytes, b"webleak"),
        "plain shows the names elsewhere"
    );
}
