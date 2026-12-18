//! Clone fingerprints at the CLI seam: known exact and near duplicates in Java,
//! C#, JS, TS and PHP share buckets, no code reaches the Report in any privacy
//! level, and the section is the same on every run.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use assert_cmd::Command;
use serde_json::Value;

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("clones")
}

fn scan_bytes(root: &Path, salt: &str, privacy: &[&str]) -> Vec<u8> {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", FIXED_CLOCK, "--fixed-salt", salt])
        .args(privacy)
        .assert()
        .success();
    fs::read(out.path().join("codecensus-report.json")).unwrap()
}

fn report(root: &Path, salt: &str, privacy: &[&str]) -> Value {
    serde_json::from_slice(&scan_bytes(root, salt, privacy)).unwrap()
}

fn plain(root: &Path) -> Value {
    report(root, "s", &["--privacy", "plain", "--confirm-plain"])
}

fn files_of(bucket: &Value) -> BTreeSet<String> {
    bucket["locations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["file"].as_str().unwrap().to_string())
        .collect()
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn exact_and_renamed_copies_share_a_bucket_in_every_language() {
    let report = plain(&fixture());
    let clones = &report["clones"];
    let buckets = clones["buckets"].as_array().unwrap();
    for (language, files) in [
        (
            "java",
            ["java/Alpha.java", "java/Beta.java", "java/Gamma.java"].as_slice(),
        ),
        (
            "csharp",
            ["csharp/Alpha.cs", "csharp/Beta.cs", "csharp/Gamma.cs"].as_slice(),
        ),
        (
            "js",
            ["js/alpha.js", "js/beta.js", "js/gamma.js"].as_slice(),
        ),
        ("ts", ["ts/alpha.ts", "ts/gamma.ts"].as_slice()),
        (
            "php",
            ["php/alpha.php", "php/beta.php", "php/gamma.php"].as_slice(),
        ),
    ] {
        let wanted = set(files);
        let bucket = buckets
            .iter()
            .filter(|b| files_of(b) == wanted)
            .max_by_key(|b| b["fingerprints"].as_u64().unwrap())
            .unwrap_or_else(|| panic!("{language}: no bucket across {files:?}"));
        assert!(
            bucket["fingerprints"].as_u64().unwrap() >= 10,
            "{language}: a ~110-token block should give many fingerprints"
        );
        assert_eq!(bucket["occurrences"], files.len(), "{language}");
        assert!(bucket["locations"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["function"].as_str().unwrap().contains("#function:")));
    }
    for bucket in buckets {
        let languages: BTreeSet<String> = files_of(bucket)
            .iter()
            .map(|f| f.split('/').next().unwrap().to_string())
            .collect();
        assert_eq!(languages.len(), 1, "a bucket crosses languages: {bucket}");
    }
}

#[test]
fn shares_and_per_file_ratios_match_the_planted_duplicates() {
    let report = plain(&fixture());
    let clones = &report["clones"];
    let file = |id: &str| {
        clones["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == id)
            .unwrap_or_else(|| panic!("no record for {id}"))
            .clone()
    };
    let unique = file("java/Unique.java");
    assert_eq!(unique["duplicated_tokens"], 0);
    assert!(unique["tokens"].as_u64().unwrap() > 0);
    let alpha = file("java/Alpha.java");
    let share = alpha["duplicated_tokens"].as_f64().unwrap() / alpha["tokens"].as_f64().unwrap();
    assert!(share > 0.7, "Alpha.java duplicated share {share}");
    assert_eq!(alpha["cross_file_tokens"], alpha["duplicated_tokens"]);

    let totals = &clones["totals"];
    assert_eq!(totals["files"], 15);
    let sum: u64 = clones["languages"]
        .as_object()
        .unwrap()
        .values()
        .map(|l| l["duplicated_tokens"].as_u64().unwrap())
        .sum();
    assert_eq!(sum, totals["duplicated_tokens"].as_u64().unwrap());
    for language in ["Java", "C#", "JavaScript", "TypeScript", "PHP"] {
        let l = &clones["languages"][language];
        assert!(
            l["duplicated_tokens"].as_u64().unwrap() * 100 / l["tokens"].as_u64().unwrap() >= 80,
            "{language}"
        );
    }
    assert_eq!(clones["parameters"]["window_tokens"], 50);
    assert_eq!(clones["parameters"]["winnow_window"], 8);
    assert!(clones["buckets_total"].as_u64().unwrap() >= 5);
    assert_eq!(
        clones["bucket_sizes"]["count"], clones["buckets_total"],
        "the size distribution covers every bucket"
    );
}

#[test]
fn a_repeat_inside_one_file_is_intra_file() {
    let dir = tempfile::tempdir().unwrap();
    let block = |name: &str| {
        format!(
            "function {name}(items) {{\n  let total = 0;\n  for (let i = 0; i < items.length; i++) {{\n    \
             const item = items[i];\n    if (item.price > 100 && item.active) {{\n      \
             total += item.price * item.quantity;\n    }} else if (item.price > 10) {{\n      \
             total += item.price;\n    }}\n  }}\n  return total;\n}}\n"
        )
    };
    fs::write(
        dir.path().join("one.js"),
        format!("{}\n{}", block("a"), block("b")),
    )
    .unwrap();
    let report = plain(dir.path());
    let totals = &report["clones"]["totals"];
    assert!(totals["duplicated_tokens"].as_u64().unwrap() > 80);
    assert_eq!(totals["cross_file_tokens"], 0);
    let bucket = &report["clones"]["buckets"][0];
    assert_eq!(bucket["locations_total"], 2);
    assert_eq!(files_of(bucket), set(&["one.js"]));
}

#[test]
fn hashed_keys_are_salted_deterministic_and_not_the_fingerprint() {
    let root = fixture();
    let a = scan_bytes(&root, "one", &[]);
    assert_eq!(a, scan_bytes(&root, "one", &[]), "same salt, same bytes");
    let b = scan_bytes(&root, "two", &[]);
    let (ja, jb): (Value, Value) = (
        serde_json::from_slice(&a).unwrap(),
        serde_json::from_slice(&b).unwrap(),
    );
    assert_eq!(ja["clones"]["totals"], jb["clones"]["totals"]);
    let ids = |r: &Value| -> Vec<String> {
        r["clones"]["buckets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["id"].as_str().unwrap().to_string())
            .collect()
    };
    let (ia, ib) = (ids(&ja), ids(&jb));
    assert_eq!(ia.len(), ib.len());
    assert!(ia.iter().all(|i| i.len() == 16 && !i.contains(':')));
    assert!(ia.iter().zip(&ib).all(|(x, y)| x != y), "salt changes keys");
    let plain_ids = ids(&plain(&root));
    assert!(plain_ids.iter().all(|i| i.starts_with("clone:")));
    for id in &ia {
        assert!(plain_ids.iter().all(|p| !p.contains(id.as_str())));
    }
}

#[test]
fn aggregate_keeps_the_counts_and_drops_every_identifier() {
    let report = report(&fixture(), "s", &["--privacy", "aggregate"]);
    let clones = &report["clones"];
    assert!(clones["totals"]["duplicated_tokens"].as_u64().unwrap() > 1000);
    assert!(clones["buckets_total"].as_u64().unwrap() >= 5);
    assert_eq!(clones["buckets"].as_array().unwrap().len(), 0);
    assert_eq!(clones["files"].as_array().unwrap().len(), 0);
}

/// Identifiers and literals planted in duplicated code. None may appear in the
/// Report, in any privacy level: they are inside bodies, so they are not
/// names the other sections print (the function and file names are ordinary).
mod canary {
    use super::*;

    const COUNT: usize = 40;

    fn token(n: usize) -> String {
        format!("LEAK{n:03}QZX")
    }

    fn java(c: &str, d: &str) -> String {
        format!(
            "class Box {{\n int run(int {c}One, int {c}Two) {{\n  int {c}Three = 0;\n  \
             for (int {c}Four = 0; {c}Four < {c}One; {c}Four++) {{\n   \
             if ({c}Four > 3 && {c}Two > 5) {{ {c}Three += {c}Four * {c}Two; }}\n   \
             else if ({c}Four > 1) {{ {c}Three += {c}Four; }}\n   \
             else {{ System.out.println(\"{d}\" + {c}Four); }}\n  }}\n  \
             if ({c}Three > 1000) {{ {c}Three = {c}Three - 50; }}\n  return {c}Three;\n }}\n}}\n"
        )
    }

    fn csharp(c: &str, d: &str) -> String {
        format!(
            "class Box {{\n int Run(int {c}One, int {c}Two) {{\n  int {c}Three = 0;\n  \
             for (int {c}Four = 0; {c}Four < {c}One; {c}Four++) {{\n   \
             if ({c}Four > 3 && {c}Two > 5) {{ {c}Three += {c}Four * {c}Two; }}\n   \
             else if ({c}Four > 1) {{ {c}Three += {c}Four; }}\n   \
             else {{ Log.Warn(\"{d}\" + {c}Four); }}\n  }}\n  \
             if ({c}Three > 1000) {{ {c}Three = {c}Three - 50; }}\n  return {c}Three;\n }}\n}}\n"
        )
    }

    fn js(c: &str, d: &str) -> String {
        format!(
            "function run({c}One, {c}Two) {{\n let {c}Three = 0;\n \
             for (let {c}Four = 0; {c}Four < {c}One; {c}Four++) {{\n  \
             if ({c}Four > 3 && {c}Two > 5) {{ {c}Three += {c}Four * {c}Two; }}\n  \
             else if ({c}Four > 1) {{ {c}Three += {c}Four; }}\n  \
             else {{ console.warn('{d}' + {c}Four); }}\n }}\n \
             if ({c}Three > 1000) {{ {c}Three = {c}Three - 50; }}\n return {c}Three;\n}}\n"
        )
    }

    fn php(c: &str, d: &str) -> String {
        format!(
            "<?php\nfunction run(${c}One, ${c}Two) {{\n ${c}Three = 0;\n \
             for (${c}Four = 0; ${c}Four < ${c}One; ${c}Four++) {{\n  \
             if (${c}Four > 3 && ${c}Two > 5) {{ ${c}Three += ${c}Four * ${c}Two; }}\n  \
             elseif (${c}Four > 1) {{ ${c}Three += ${c}Four; }}\n  \
             else {{ error_log('{d}' . ${c}Four); }}\n }}\n \
             if (${c}Three > 1000) {{ ${c}Three = ${c}Three - 50; }}\n return ${c}Three;\n}}\n"
        )
    }

    type Make = fn(&str, &str) -> String;

    fn build(parent: &Path) -> (PathBuf, Vec<String>) {
        let tokens: Vec<String> = (0..COUNT).map(token).collect();
        let root = parent.join("tree");
        let kinds: [(&str, Make); 4] = [("java", java), ("cs", csharp), ("js", js), ("php", php)];
        for (k, (ext, make)) in kinds.iter().enumerate() {
            for copy in 0..3 {
                let n = k * 9 + copy * 2;
                let source = make(&tokens[n], &tokens[n + 1]);
                let dir = root.join(format!("d{k}"));
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join(format!("f{copy}.{ext}")), source).unwrap();
            }
        }
        (root, tokens)
    }

    #[test]
    fn no_identifier_or_literal_reaches_any_privacy_level() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, tokens) = build(tmp.path());
        let mut shared = 0;
        for privacy in [
            vec!["--privacy", "hashed"],
            vec!["--privacy", "aggregate"],
            vec!["--privacy", "plain", "--confirm-plain"],
        ] {
            let bytes = scan_bytes(&root, "canary", &privacy);
            let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
            for t in &tokens {
                assert!(
                    !text.contains(&t.to_ascii_lowercase()),
                    "{privacy:?}: the report leaks {t}"
                );
            }
            let json: Value = serde_json::from_slice(&bytes).unwrap();
            shared = json["clones"]["totals"]["duplicated_tokens"]
                .as_u64()
                .unwrap();
            assert!(
                shared > 0,
                "{privacy:?}: the canary tree must contain clones"
            );
        }
        assert!(shared > 0);
    }

    #[test]
    fn the_planted_code_is_found_as_clones_so_the_check_can_fail() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, _) = build(tmp.path());
        let report = plain(&root);
        let buckets = report["clones"]["buckets"].as_array().unwrap();
        assert!(buckets.iter().any(|b| b["locations_total"] == 3));
        assert!(
            report["clones"]["totals"]["cross_file_tokens"]
                .as_u64()
                .unwrap()
                > 0
        );
    }
}

#[test]
fn a_few_thousand_files_scan_quickly() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("big");
    let files = 3000usize;
    for i in 0..files {
        let dir = root.join(format!("pkg{}", i % 50));
        fs::create_dir_all(&dir).unwrap();
        // Every tenth file is a renamed copy of the shared template; the rest
        // are distinct, with a number-dependent shape so they do not match.
        let body = if i % 10 == 0 {
            format!(
                "class C{i} {{\n int run(int a{i}, int b{i}) {{\n  int t{i} = 0;\n  \
                 for (int k = 0; k < a{i}; k++) {{\n   if (k > 3 && b{i} > 5) {{ t{i} += k * b{i}; }}\n   \
                 else if (k > 1) {{ t{i} += k; }}\n   else {{ log(\"n{i}\"); }}\n  }}\n  \
                 if (t{i} > 1000) {{ t{i} = t{i} - 50; }}\n  return t{i};\n }}\n}}\n"
            )
        } else {
            let mut s = format!("class D{i} {{\n");
            for m in 0..12 {
                let ops = ["+", "-", "*", "/", "%"];
                s.push_str(&format!(
                    " int m{m}(int x) {{ return x {} {} {} {m}; }}\n",
                    ops[(i + m) % 5],
                    ops[(i / 5 + m * 3) % 5],
                    ops[(i / 25 + m * 7) % 5]
                ));
            }
            s.push_str("}\n");
            s
        };
        fs::write(dir.join(format!("File{i}.java")), body).unwrap();
    }
    let started = Instant::now();
    let report = report(&root, "perf", &[]);
    let took = started.elapsed();
    assert!(
        took < Duration::from_secs(120),
        "3000 files took {took:?} in a debug build"
    );
    let clones = &report["clones"];
    assert_eq!(clones["totals"]["files"], files);
    assert!(clones["totals"]["duplicated_tokens"].as_u64().unwrap() > 0);
    assert!(clones["buckets"].as_array().unwrap().len() <= 2000);
}
