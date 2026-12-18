//! A language-independent leakage canary at the CLI seam.
//!
//! Every directory and file name in the tree, the scan root's own name, and
//! every declared package, type and function name carries a unique token. In
//! `hashed` and `aggregate` none of them may appear anywhere in the report
//! bytes. The check reads raw bytes, not parsed fields, so a leak into any
//! field (a free-text `meta` field, a map key, a node id) is caught whichever
//! extractor or language caused it.
//!
//! Add a language by adding a source to `TREE`; `every_language_is_in_the_tree`
//! names the ones that must be there.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";
const TOKEN_COUNT: usize = 48;
const ROOT_TOKEN: usize = 46;

/// The token for the `n`th name. Distinct, and not a prefix of another.
fn canary(n: usize) -> String {
    format!("CNRY{n:03}ZQX")
}

/// `(path, source)` pairs. `{cN}` in either becomes the `N`th canary token, so
/// every path segment and every declared name is unique.
const TREE: &[(&str, &str)] = &[
    (
        "{c0}/{c1}/{c2}.java",
        "package {c3}.{c4};\nimport {c5}.{c6}.Other;\nimport java.util.List;\n\
         public class {c2} extends {c7} implements {c8} {\n  @Inject {c9} dep;\n  \
         public void {c10}(int a) { if (a > 0) { a++; } }\n}\n",
    ),
    (
        "{c0}/{c1}/{c11}.java",
        "package {c3}.{c4};\npublic class {c7} {}\ninterface {c8} {}\nclass {c9} {}\n",
    ),
    (
        "{c12}/{c13}/{c14}.cs",
        "namespace {c15}.{c16}\n{\n  public class {c14} : {c17}\n  {\n    \
         public void {c18}(int a) { if (a > 0) { a++; } }\n  }\n  public class {c17} {}\n}\n",
    ),
    (
        "{c19}/{c20}/{c21}.js",
        "export function {c22}(a) { if (a) { return {c23}(a); } return 1; }\n\
         function {c23}(b) { return b + 1; }\nclass {c24} {}\n",
    ),
    (
        "{c19}/{c25}/{c26}.ts",
        "export class {c27} { {c28}(a: number): number { return a > 1 ? a : 1; } }\n\
         export interface {c29} { x: number }\n",
    ),
    (
        "{c30}/{c31}/{c32}.php",
        "<?php\nnamespace {c33}\\{c34};\nclass {c32} extends {c35} {\n  \
         public function {c36}($a) { if ($a) { return 1; } return 2; }\n}\nclass {c35} {}\n",
    ),
    ("{c37}/{c38}/{c39}.xyzunknown", "plain words {c40}\n"),
    ("{c37}/{c41}.{c42}", "no known extension here\n"),
    ("{c43}/{c44}/Makefile", "all:\n\techo hi\n"),
    ("{c45}.md", "# notes\n"),
];

fn fill(template: &str, tokens: &[String]) -> String {
    let mut out = template.to_string();
    for (n, token) in tokens.iter().enumerate().rev() {
        out = out.replace(&format!("{{c{n}}}"), token);
    }
    out
}

fn build(parent: &Path, tokens: &[String]) -> PathBuf {
    let root = parent.join(format!("{}-root", tokens[ROOT_TOKEN]));
    for (path, source) in TREE {
        let path = root.join(fill(path, tokens));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, fill(source, tokens)).unwrap();
    }
    root
}

fn scan(root: &Path, privacy: &[&str]) -> (Vec<u8>, Value) {
    let out = tempfile::tempdir().unwrap();
    let output = Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", FIXED_CLOCK, "--fixed-salt", "canary-salt"])
        .args(privacy)
        .output()
        .unwrap();
    assert!(output.status.success(), "{privacy:?}: {output:?}");
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_slice(&bytes).unwrap();
    (bytes, json)
}

fn plain(root: &Path) -> (Vec<u8>, Value) {
    scan(root, &["--privacy", "plain", "--confirm-plain"])
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

fn tokens() -> Vec<String> {
    (0..TOKEN_COUNT).map(canary).collect()
}

#[test]
fn no_name_reaches_the_report_in_hashed_or_aggregate() {
    let tmp = tempfile::tempdir().unwrap();
    let tokens = tokens();
    let root = build(tmp.path(), &tokens);
    for privacy in ["hashed", "aggregate"] {
        let (bytes, _) = scan(&root, &["--privacy", privacy]);
        for token in &tokens {
            assert!(
                !contains(&bytes, token.as_bytes()),
                "{privacy}: the report leaks {token}"
            );
        }
    }
}

#[test]
fn the_canary_check_can_fail() {
    // In `plain` names are the ids, so the same check must find them. Without
    // this the test above could pass on a check that finds nothing.
    let tmp = tempfile::tempdir().unwrap();
    let tokens = tokens();
    let root = build(tmp.path(), &tokens);
    let (bytes, _) = plain(&root);
    assert!(contains(&bytes, tokens[2].as_bytes()), "plain shows names");
}

#[test]
fn every_language_is_in_the_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path(), &tokens());
    let (_, report) = plain(&root);
    let languages = report["metrics"]["languages"].as_object().unwrap();
    for wanted in ["Java", "C#", "JavaScript", "TypeScript", "PHP"] {
        assert!(languages.contains_key(wanted), "no {wanted} in metrics");
    }
    assert!(
        report["graph"]["languages"]["Java"].is_object(),
        "no Java graph"
    );
    assert!(
        report["coverage"]["unknown_extensions"]
            .as_object()
            .is_some_and(|m| !m.is_empty()),
        "no unknown file"
    );
}
