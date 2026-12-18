//! The client-facing CLI: globs, threads, several roots, and the HTML report.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn scan_cmd(roots: &[&Path], out: &Path, extra: &[&str]) -> Command {
    let mut cmd = Command::cargo_bin("codecensus").expect("binary builds");
    cmd.arg("scan");
    cmd.args(roots);
    cmd.arg("--out").arg(out);
    cmd.args(["--fixed-salt", "s", "--fixed-clock", FIXED_CLOCK]);
    cmd.args(extra);
    cmd
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("report written")).unwrap()
}

fn scan_json(root: &Path, extra: &[&str]) -> Value {
    let out = tempfile::tempdir().unwrap();
    scan_cmd(&[root], out.path(), extra).assert().success();
    read_json(&out.path().join("codecensus-report.json"))
}

fn skipped(report: &Value, reason: &str) -> u64 {
    report["coverage"]["skipped"][reason].as_u64().unwrap_or(0)
}

/// The HTML with the embedded data block cut out: what is left is the page's
/// own code, which is the part that must not touch the network.
fn split_html(html: &str) -> (String, String) {
    let open = "<script id=\"codecensus-data\" type=\"application/json\">";
    let start = html.find(open).expect("data block") + open.len();
    let end = start + html[start..].find("</script>").expect("data block end");
    (
        format!("{}{}", &html[..start], &html[end..]),
        html[start..end].to_string(),
    )
}

#[test]
fn the_html_report_is_written_next_to_the_json_and_embeds_the_same_data() {
    let out = tempfile::tempdir().unwrap();
    scan_cmd(&[&fixture("mixed-small")], out.path(), &[])
        .assert()
        .success();
    let html = fs::read_to_string(out.path().join("codecensus-report.html")).unwrap();
    let (_, data) = split_html(&html);
    let embedded: Value = serde_json::from_str(&data).expect("embedded data is JSON");
    assert_eq!(
        embedded,
        read_json(&out.path().join("codecensus-report.json"))
    );
    let mut names: Vec<_> = fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["codecensus-report.html", "codecensus-report.json"]);
}

#[test]
fn the_html_loads_nothing_from_the_network() {
    let out = tempfile::tempdir().unwrap();
    // A fixture with URLs in its content must not leak them into the page code.
    scan_cmd(&[&fixture("maven-springboot")], out.path(), &[])
        .assert()
        .success();
    let html = fs::read_to_string(out.path().join("codecensus-report.html")).unwrap();
    let (page, _) = split_html(&html);
    for forbidden in [
        "http:",
        "https:",
        "//",
        "<link",
        "<img",
        "<iframe",
        "<embed",
        "<object",
        "@import",
        "url(",
        "src=",
        "href=",
        "fetch(",
        "XMLHttpRequest",
        "WebSocket",
        "import(",
    ] {
        assert!(
            !page.contains(forbidden),
            "page code contains {forbidden:?}"
        );
    }
    assert!(page.contains("<script>"));
    assert_eq!(page.matches("<script").count(), 2);
}

#[test]
fn data_with_script_end_tags_cannot_break_out_of_the_page() {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("evil.js"),
        "var s = '</script><script>alert(1)</script>';\n",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    scan_cmd(
        &[root.path()],
        out.path(),
        &["--privacy", "plain", "--confirm-plain"],
    )
    .assert()
    .success();
    let html = fs::read_to_string(out.path().join("codecensus-report.html")).unwrap();
    assert_eq!(html.matches("</script>").count(), 2);
    let (_, data) = split_html(&html);
    let embedded: Value = serde_json::from_str(&data).unwrap();
    assert_eq!(embedded["meta"]["privacy"], "plain");
}

#[test]
fn the_privacy_level_is_in_the_embedded_data_the_banner_reads() {
    for (level, extra) in [
        ("hashed", &[][..]),
        ("aggregate", &["--privacy", "aggregate"][..]),
        ("plain", &["--privacy", "plain", "--confirm-plain"][..]),
    ] {
        let out = tempfile::tempdir().unwrap();
        scan_cmd(&[&fixture("mixed-small")], out.path(), extra)
            .assert()
            .success();
        let html = fs::read_to_string(out.path().join("codecensus-report.html")).unwrap();
        let (page, data) = split_html(&html);
        let embedded: Value = serde_json::from_str(&data).unwrap();
        assert_eq!(embedded["meta"]["privacy"], level);
        for key in ["hashed_note", "aggregate_note", "plain_note"] {
            assert!(page.contains(key), "label {key} missing");
        }
    }
}

#[test]
fn the_label_table_has_the_same_ui_keys_in_both_languages() {
    let page = include_str!("../src/html/report.html");
    let ui_keys = |lang: &str| -> Vec<String> {
        let start = page
            .find(&format!("    {lang}: {{"))
            .expect("language table");
        let ui = start + page[start..].find("ui: {").unwrap();
        let end = ui + page[ui..].find("\n      },").unwrap();
        page[ui..end]
            .lines()
            .skip(1)
            .filter_map(|l| l.trim().split(':').next().map(str::to_string))
            .collect()
    };
    let (en, ja) = (ui_keys("en"), ui_keys("ja"));
    assert!(en.len() > 10);
    assert_eq!(en, ja);
}

#[test]
fn exclude_records_files_as_skipped_excluded_without_reading_them() {
    let all = scan_json(&fixture("mixed-small"), &[]);
    let some = scan_json(&fixture("mixed-small"), &["--exclude", "*.php"]);
    assert_eq!(skipped(&all, "excluded"), 0);
    assert_eq!(skipped(&some, "excluded"), 1);
    assert_eq!(
        all["coverage"]["files_total"],
        some["coverage"]["files_total"]
    );
    assert!(
        some["inventory"]["totals"]["code"].as_u64().unwrap()
            < all["inventory"]["totals"]["code"].as_u64().unwrap()
    );
    let by_dir = scan_json(&fixture("mixed-small"), &["--exclude", "web/"]);
    assert_eq!(skipped(&by_dir, "excluded"), 1);
}

#[test]
fn include_keeps_only_matching_files_and_excludes_the_rest() {
    let report = scan_json(&fixture("mixed-small"), &["--include", "*.java"]);
    assert_eq!(skipped(&report, "excluded"), 2);
    assert_eq!(report["coverage"]["parsed"], 1);
    let both = scan_json(
        &fixture("mixed-small"),
        &[
            "--include",
            "*.java",
            "--include",
            "*.js",
            "--exclude",
            "web/",
        ],
    );
    assert_eq!(skipped(&both, "excluded"), 2);
}

#[test]
fn excluded_files_do_not_make_the_scan_partial() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("big.java"), "x".repeat(4096)).unwrap();
    let out = tempfile::tempdir().unwrap();
    scan_cmd(
        &[root.path()],
        out.path(),
        &["--max-file-size", "10", "--exclude", "big.java"],
    )
    .assert()
    .code(0);
}

#[test]
fn threads_do_not_change_the_report() {
    let default = scan_json(&fixture("java-service"), &[]);
    for threads in ["1", "3"] {
        assert_eq!(
            default,
            scan_json(&fixture("java-service"), &["--threads", threads])
        );
    }
    let out = tempfile::tempdir().unwrap();
    scan_cmd(&[&fixture("java-service")], out.path(), &["--threads", "0"])
        .assert()
        .code(2);
}

#[test]
fn several_roots_combine_into_one_report_by_default() {
    let out = tempfile::tempdir().unwrap();
    scan_cmd(
        &[&fixture("java-service"), &fixture("mixed-small")],
        out.path(),
        &[],
    )
    .assert()
    .success();
    let report = read_json(&out.path().join("codecensus-report.json"));
    assert_eq!(report["meta"]["options"]["root_count"], 2);
    assert!(out.path().join("codecensus-report.html").is_file());
}

#[test]
fn per_root_writes_one_report_per_root_under_non_identifying_names() {
    let out = tempfile::tempdir().unwrap();
    let (a, b) = (fixture("java-service"), fixture("mixed-small"));
    scan_cmd(&[&a, &b], out.path(), &["--per-root"])
        .assert()
        .success();
    let mut names: Vec<_> = fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["root-1", "root-2"]);
    for (dir, root) in [("root-1", &a), ("root-2", &b)] {
        let dir = out.path().join(dir);
        assert!(dir.join("codecensus-report.html").is_file());
        let report = read_json(&dir.join("codecensus-report.json"));
        assert_eq!(report["meta"]["options"]["root_count"], 1);
        assert_eq!(
            report["coverage"]["files_total"],
            scan_json(root, &[])["coverage"]["files_total"]
        );
    }
}

#[test]
fn per_root_uses_real_directory_names_only_at_the_plain_level() {
    let parent = tempfile::tempdir().unwrap();
    let (a, b) = (parent.path().join("AcmeBilling"), parent.path().join("Hr"));
    for dir in [&a, &b] {
        fs::create_dir(dir).unwrap();
        fs::write(dir.join("A.java"), "class A {}\n").unwrap();
    }
    let out = tempfile::tempdir().unwrap();
    scan_cmd(
        &[&a, &b],
        out.path(),
        &["--per-root", "--privacy", "plain", "--confirm-plain"],
    )
    .assert()
    .success();
    assert!(out
        .path()
        .join("AcmeBilling/codecensus-report.json")
        .is_file());
    assert!(out.path().join("Hr/codecensus-report.html").is_file());
}

#[test]
fn per_root_with_one_root_writes_directly_into_out() {
    let out = tempfile::tempdir().unwrap();
    scan_cmd(&[&fixture("mixed-small")], out.path(), &["--per-root"])
        .assert()
        .success();
    assert!(out.path().join("codecensus-report.json").is_file());
}

#[test]
fn per_root_exit_code_is_partial_when_any_root_is_partial() {
    let small = tempfile::tempdir().unwrap();
    fs::write(small.path().join("ok.java"), "class A {}\n").unwrap();
    let big = tempfile::tempdir().unwrap();
    fs::write(big.path().join("big.java"), "x".repeat(4096)).unwrap();
    let out = tempfile::tempdir().unwrap();
    scan_cmd(
        &[small.path(), big.path()],
        out.path(),
        &["--per-root", "--max-file-size", "100"],
    )
    .assert()
    .code(3);
    assert!(out.path().join("root-2/codecensus-report.json").is_file());
}

#[test]
fn stderr_names_no_files_or_roots() {
    let root = tempfile::Builder::new()
        .prefix("AcmeBillingSystem")
        .tempdir()
        .unwrap();
    fs::write(root.path().join("SalaryCalculator.java"), "class S {}\n").unwrap();
    let out = tempfile::tempdir().unwrap();
    let assert = scan_cmd(&[root.path()], out.path(), &[]).assert().success();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    assert!(stderr.contains("scanned 1 files"), "{stderr}");
    assert!(!stderr.contains("SalaryCalculator"), "{stderr}");
    assert!(!stderr.contains("AcmeBillingSystem"), "{stderr}");
}

#[test]
fn an_invalid_glob_fails_without_writing_a_report() {
    let out = tempfile::tempdir().unwrap();
    scan_cmd(&[&fixture("mixed-small")], out.path(), &["--exclude", "{a"])
        .assert()
        .code(1);
    assert!(!out.path().join("codecensus-report.json").exists());
}

fn parent_with_two_roots() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let parent = tempfile::tempdir().unwrap();
    let (a, b) = (parent.path().join("a"), parent.path().join("b"));
    for dir in [&a, &b] {
        fs::create_dir(dir).unwrap();
        fs::write(dir.join("A.java"), "class A {}\n").unwrap();
    }
    (parent, a, b)
}

#[test]
fn per_root_rerun_with_out_inside_a_root_succeeds_with_identical_reports() {
    let (_parent, a, b) = parent_with_two_roots();
    let out = b.join("out");
    scan_cmd(&[&a, &b], &out, &["--per-root"])
        .assert()
        .success();
    let first: Vec<String> = ["root-1", "root-2"]
        .iter()
        .map(|d| fs::read_to_string(out.join(d).join("codecensus-report.json")).unwrap())
        .collect();
    scan_cmd(&[&a, &b], &out, &["--per-root"])
        .assert()
        .success();
    for (dir, before) in ["root-1", "root-2"].iter().zip(first) {
        let after = fs::read_to_string(out.join(dir).join("codecensus-report.json")).unwrap();
        assert_eq!(before, after);
    }
}

#[test]
fn per_root_first_run_with_out_inside_the_second_root_succeeds() {
    let (_parent, a, b) = parent_with_two_roots();
    let out = b.join("out");
    scan_cmd(&[&a, &b], &out, &["--per-root"])
        .assert()
        .success();
    assert!(out.join("root-1/codecensus-report.json").is_file());
    assert!(out.join("root-2/codecensus-report.html").is_file());
}

#[test]
fn per_root_foreign_file_in_a_subdirectory_is_refused_before_any_write() {
    let (_parent, a, b) = parent_with_two_roots();
    let out = b.join("out");
    fs::create_dir_all(out.join("root-2")).unwrap();
    fs::write(out.join("root-2/Keep.java"), "class Keep {}\n").unwrap();
    scan_cmd(&[&a, &b], &out, &["--per-root"]).assert().code(1);
    assert!(!out.join("root-1").exists());
    assert!(!out.join("root-2/codecensus-report.json").exists());
}

#[test]
fn a_directory_named_like_a_report_hiding_source_is_refused() {
    let (_parent, a, b) = parent_with_two_roots();
    let out = b.join("out");
    let hidden = out.join("pkg/codecensus-report.json");
    fs::create_dir_all(&hidden).unwrap();
    fs::write(hidden.join("Hidden.java"), "class Hidden {}\n").unwrap();
    scan_cmd(&[&a, &b], &out, &[]).assert().code(1);
    assert!(hidden.join("Hidden.java").is_file());
    assert!(!out.join("codecensus-report.json").exists());
}

#[cfg(unix)]
#[test]
fn a_symlink_at_a_report_path_is_never_followed() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("src");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("A.java"), "class A {}\n").unwrap();
    let victim = parent.path().join("victim.txt");
    fs::write(&victim, "keep me").unwrap();
    let out = parent.path().join("out");
    fs::create_dir_all(&out).unwrap();
    for name in ["codecensus-report.json", "codecensus-report.html"] {
        let link = out.join(name);
        std::os::unix::fs::symlink(&victim, &link).unwrap();
        scan_cmd(&[&root], &out, &[]).assert().code(1);
        assert_eq!(fs::read_to_string(&victim).unwrap(), "keep me");
        fs::remove_file(&link).unwrap();
    }
    scan_cmd(&[&root], &out, &[]).assert().success();
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep me");
}

#[cfg(unix)]
#[test]
fn a_symlink_at_a_report_path_inside_a_root_is_refused() {
    let (_parent, a, b) = parent_with_two_roots();
    let out = b.join("out");
    fs::create_dir_all(&out).unwrap();
    let victim = a.join("victim.txt");
    fs::write(&victim, "keep me").unwrap();
    std::os::unix::fs::symlink(&victim, out.join("codecensus-report.json")).unwrap();
    scan_cmd(&[&a, &b], &out, &[]).assert().code(1);
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep me");
}

#[cfg(windows)]
#[test]
fn a_symlink_at_a_report_path_is_never_followed_windows() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("src");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("A.java"), "class A {}\n").unwrap();
    let victim = parent.path().join("victim.txt");
    fs::write(&victim, "keep me").unwrap();
    let out = parent.path().join("out");
    fs::create_dir_all(&out).unwrap();
    if std::os::windows::fs::symlink_file(&victim, out.join("codecensus-report.json")).is_err() {
        return; // creating symlinks needs a privilege this runner lacks
    }
    scan_cmd(&[&root], &out, &[]).assert().code(1);
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep me");
}

#[cfg(unix)]
#[test]
fn a_per_root_output_symlink_is_refused_before_any_write() {
    let work = tempfile::tempdir().unwrap();
    let out = work.path().join("out");
    let victim = work.path().join("other");
    fs::create_dir(&out).unwrap();
    fs::create_dir(&victim).unwrap();
    let sentinel = victim.join("codecensus-report.json");
    fs::write(&sentinel, "keep this").unwrap();
    std::os::unix::fs::symlink(&victim, out.join("root-2")).unwrap();

    scan_cmd(
        &[&fixture("mixed-small"), &fixture("js-app")],
        &out,
        &["--per-root"],
    )
    .assert()
    .code(1);
    assert!(!out.join("root-1").exists());
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "keep this");
    assert!(!victim.join("codecensus-report.html").exists());
}

#[test]
fn a_report_directory_is_refused_before_the_other_report_is_written() {
    let (parent, a, _) = parent_with_two_roots();
    for out in [a.join("out"), parent.path().join("out")] {
        fs::create_dir_all(out.join("codecensus-report.html")).unwrap();

        scan_cmd(&[&a], &out, &[]).assert().code(1);

        assert!(!out.join("codecensus-report.json").exists());
        assert!(out.join("codecensus-report.html").is_dir());
    }
}

#[test]
fn a_report_directory_in_a_later_job_is_refused_before_any_write() {
    let (parent, a, b) = parent_with_two_roots();
    let out = parent.path().join("out");
    fs::create_dir_all(out.join("root-2/codecensus-report.html")).unwrap();

    scan_cmd(&[&a, &b], &out, &["--per-root"]).assert().code(1);

    assert!(!out.join("root-1").exists());
    assert!(!out.join("root-2/codecensus-report.json").exists());
}

#[test]
fn stale_report_temps_do_not_block_retries_inside_a_root() {
    let (_parent, a, b) = parent_with_two_roots();
    for (out, args, report_dir) in [
        (a.join("combined"), &[][..], ""),
        (a.join("separate"), &["--per-root"][..], "root-2"),
    ] {
        let dir = out.join(report_dir);
        fs::create_dir_all(&dir).unwrap();
        let old_temp = dir.join(".codecensus-report.html.1234.tmp");
        let random_temp = dir.join(".codecensus-report.tmp-0123456789abcdef0123456789abcdef");
        fs::write(&old_temp, "keep old temp").unwrap();
        fs::write(&random_temp, "keep random temp").unwrap();

        for _ in 0..2 {
            scan_cmd(&[&a, &b], &out, args).assert().success();
            assert!(dir.join("codecensus-report.json").is_file());
            assert!(dir.join("codecensus-report.html").is_file());
            assert_eq!(fs::read_to_string(&old_temp).unwrap(), "keep old temp");
            assert_eq!(
                fs::read_to_string(&random_temp).unwrap(),
                "keep random temp"
            );
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        }
    }
}

#[test]
fn a_temp_lookalike_does_not_bypass_the_in_root_output_guard() {
    let (_parent, a, _) = parent_with_two_roots();
    let out = a.join("out");
    fs::create_dir(&out).unwrap();
    let unrelated = out.join(".codecensus-report.json.planted.tmp");
    fs::write(&unrelated, "keep me").unwrap();

    scan_cmd(&[&a], &out, &[]).assert().code(1);

    assert_eq!(fs::read_to_string(unrelated).unwrap(), "keep me");
    assert!(!out.join("codecensus-report.json").exists());
}

#[cfg(windows)]
#[test]
fn a_read_only_report_leaves_both_previous_reports_intact() {
    let (parent, a, _) = parent_with_two_roots();
    let out = parent.path().join("out");
    fs::create_dir(&out).unwrap();
    let json = out.join("codecensus-report.json");
    let html = out.join("codecensus-report.html");
    fs::write(&json, "old json").unwrap();
    fs::write(&html, "old html").unwrap();
    let writable = fs::metadata(&html).unwrap().permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&html, read_only).unwrap();

    let result = scan_cmd(&[&a], &out, &[]).assert();
    let remained_read_only = fs::metadata(&html).unwrap().permissions().readonly();
    fs::set_permissions(&html, writable).unwrap();

    assert!(remained_read_only);

    let result = result.code(1);
    let stderr = String::from_utf8_lossy(&result.get_output().stderr);
    assert!(stderr.contains("read-only") && stderr.contains("codecensus-report.html"));
    assert_eq!(fs::read_to_string(json).unwrap(), "old json");
    assert_eq!(fs::read_to_string(html).unwrap(), "old html");
    assert_eq!(fs::read_dir(out).unwrap().count(), 2);
}
