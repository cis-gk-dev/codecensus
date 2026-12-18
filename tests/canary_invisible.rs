//! Leakage canary for the `invisible_logic` section: table, column and
//! procedure names, SQL text, string literals, class names inside reflection
//! strings, bean ids and template variables all carry a unique token. The
//! section keeps none of them in any privacy mode, and the whole report keeps
//! none in `hashed` and `aggregate`.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

const LEAKS: usize = 24;

fn leak(n: usize) -> String {
    format!("invleak{n:02}zqx")
}

const TREE: &[(&str, &str)] = &[
    (
        "{z0}/db/{z1}.sql",
        "-- CREATE TABLE {z2} (x int)\nCREATE TABLE {z3} ({z4} int DEFAULT '{z5}');\n\
         CREATE VIEW {z6} AS SELECT {z4} FROM {z3};\n\
         CREATE PROCEDURE dbo.{z7} @{z8} int AS BEGIN SET NOCOUNT ON; \
         SELECT '{z9}' FROM {z3}; END\nGO\n\
         CREATE OR REPLACE TRIGGER {z10} BEFORE INSERT ON {z3} FOR EACH ROW BEGIN :NEW.{z4} := 1; END;\n/\n",
    ),
    (
        "{z0}/{z11}.java",
        "package {z12};\nimport java.lang.reflect.Method;\n\
         @Query(\"SELECT {z4} FROM {z3} WHERE {z13} = ?\")\nclass {z11} {\n  \
         Object go(Connection c, String s) throws Exception {\n    \
         c.prepareStatement(\"DELETE FROM {z3} WHERE {z4} = '{z5}'\");\n    \
         Class<?> k = Class.forName(\"{z12}.{z14}\");\n    Class.forName(\"{z12}.\" + s);\n    \
         return k.getMethod(\"{z15}\").invoke(k.newInstance());\n  }\n}\n",
    ),
    (
        "{z0}/{z16}.cs",
        "using Dapper;\nnamespace {z12} {\n  class {z16} {\n    dynamic {z17};\n    \
         void M(IDbConnection c) {\n      c.Query(\"SELECT {z4} FROM {z3}\");\n      \
         Activator.CreateInstance(Type.GetType(\"{z12}.{z14}\"));\n    }\n  }\n}\n",
    ),
    (
        "{z0}/{z18}.php",
        "<?php\nclass {z18} {\n  function f($h, $c) {\n    $h(); $o = new $c; \
         $p = new PDO('{z19}');\n    $p->query(\"SELECT {z4} FROM {z3}\");\n    \
         call_user_func('{z15}');\n  }\n}\n",
    ),
    (
        "{z0}/{z20}.js",
        "function {z20}(code) { eval(code); return new Function('{z15}', 'return {z15}'); }\n\
         const q = `SELECT {z4} FROM {z3}`;\n",
    ),
    (
        "{z0}/WEB-INF/applicationContext.xml",
        "<beans xmlns=\"http://www.springframework.org/schema/beans\">\
         <bean id=\"{z21}\" class=\"{z12}.{z14}\"/></beans>\n",
    ),
    (
        "{z0}/{z22}.xml",
        "<mapper namespace=\"{z12}.{z22}\"><select id=\"{z15}\">SELECT {z4} FROM {z3}</select></mapper>\n",
    ),
    ("{z0}/{z23}.ftl", "Dear ${{z15}},\n"),
];

fn fill(template: &str) -> String {
    let mut out = template.to_string();
    for n in (0..LEAKS).rev() {
        out = out.replace(&format!("{{z{n}}}"), &leak(n));
    }
    out
}

fn build(parent: &Path) -> PathBuf {
    let root = parent.join("invisible-root");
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
fn no_name_text_or_literal_reaches_the_section_in_any_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    for privacy in ["plain", "hashed", "aggregate"] {
        let (_, report) = scan(&root, privacy);
        let section = serde_json::to_vec(&report["invisible_logic"]).unwrap();
        for n in 0..LEAKS {
            assert!(
                !contains(&section, leak(n).as_bytes()),
                "{privacy}: invisible_logic leaks {}",
                leak(n)
            );
        }
    }
}

#[test]
fn no_token_reaches_the_report_in_hashed_or_aggregate() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    for privacy in ["hashed", "aggregate"] {
        let (bytes, _) = scan(&root, privacy);
        for n in 0..LEAKS {
            assert!(
                !contains(&bytes, leak(n).as_bytes()),
                "{privacy}: the report leaks {}",
                leak(n)
            );
        }
    }
}

#[test]
fn the_planted_facts_are_counted() {
    // Without this the checks above could pass on an extractor that found
    // nothing.
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    let (_, report) = scan(&root, "aggregate");
    let section = &report["invisible_logic"];
    assert_eq!(section["sql"]["files"], 1);
    assert_eq!(section["sql"]["ddl"]["create_table"], 1);
    assert_eq!(section["sql"]["routines"]["tsql"]["procedure"], 1);
    assert_eq!(section["sql"]["routines"]["pl_sql"]["trigger"], 1);
    assert_eq!(section["embedded_sql"]["java"]["literals"], 2);
    assert_eq!(section["embedded_sql"]["csharp"]["literals"], 1);
    assert_eq!(section["embedded_sql"]["php"]["literals"], 1);
    assert_eq!(section["embedded_sql"]["js"]["literals"], 1);
    assert_eq!(
        section["dynamic_code"]["java"]["string_built_class_name"],
        1
    );
    assert_eq!(section["dynamic_code"]["csharp"]["dynamic_typing"], 1);
    assert_eq!(section["dynamic_code"]["php"]["variable_call"], 1);
    assert_eq!(section["dynamic_code"]["js"]["code_eval"], 2);
    assert_eq!(section["wiring"]["spring_beans"], 1);
    assert_eq!(section["orm_mappings"]["mybatis_statements"], 1);
    assert_eq!(section["templates"]["freemarker_files"], 1);
}

#[test]
fn the_check_can_fail() {
    // In `plain` the file names are in the report, so the whole-report check
    // must find a token there.
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    let (bytes, _) = scan(&root, "plain");
    assert!(contains(&bytes, leak(0).as_bytes()), "plain shows names");
}
