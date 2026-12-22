//! Likely secrets that only git history holds, at the CLI seam. The values
//! are fake, assembled at run time and never printed.

mod support;

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::{json, Value};
use support::{Repo, Who};

const WHO: Who = Who {
    name: "History Test",
    email: "history@example.test",
};
const BASE: i64 = 1_735_689_600;
const DAY: i64 = 86_400;

fn scan_text(root: &Path, privacy: &str, extra: &[&str]) -> String {
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "secrets-history", "--privacy", privacy])
        .args(extra);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    command.assert().success();
    fs::read_to_string(out.path().join("codecensus-report.json")).unwrap()
}

fn history(root: &Path, extra: &[&str]) -> Value {
    let report: Value = serde_json::from_str(&scan_text(root, "hashed", extra)).unwrap();
    report["secrets"]["history"].clone()
}

fn password(value: &str) -> String {
    format!("DB_PASSWORD={value}\n")
}

/// Values no rule takes for a placeholder.
fn values() -> [String; 3] {
    [
        ["Hunt3r", "Tw0Qz"].concat(),
        ["Wq5Rn8", "Tz3Mk6"].concat(),
        ["Kd7Bv2", "Xs9Lp4"].concat(),
    ]
}

/// Commits the working tree on top of `parent` and moves `main` there.
fn commit(repo: &Repo, day: i64, parent: Option<gix_hash::ObjectId>) -> gix_hash::ObjectId {
    let parents: Vec<_> = parent.into_iter().collect();
    let id = repo.commit(&WHO, BASE + day * DAY, "synthetic", &parents);
    repo.set_branch("main", id);
    id
}

/// `.env` with the first value for two commits, then deleted and ignored.
/// `config/app.env` changes from the second value to the third, which stays.
/// A key in a deleted test file, and a placeholder.
fn leaky(root: &Path) -> [String; 3] {
    let [gone, replaced, kept] = values();
    let mut repo = Repo::init(root);
    repo.put(".env", &password(&gone));
    repo.put("config/app.env", &password(&replaced));
    repo.put("src/main.py", "print(1)\n");
    let first = commit(&repo, 0, None);
    repo.put(".env", &format!("PORT=1\n{}", password(&gone)));
    repo.put("copy.env", &password(&gone));
    repo.put(
        "tests/keys.py",
        &["KEY = \"AKI", "AQ7ZLEAKCANARY2XY\"\n"].concat(),
    );
    let hook = [
        "HOOK=https://discord",
        ".com/api/webhooks/1234567890123456789/YOUR",
        &"aB3dE6gH9k".repeat(6),
        "\n",
    ];
    repo.put("docs/setup.env", &hook.concat());
    let second = commit(&repo, 1, Some(first));
    for path in [".env", "copy.env", "tests/keys.py", "docs/setup.env"] {
        repo.remove(path);
    }
    repo.put(".gitignore", ".env\n");
    repo.put("config/app.env", &password(&kept));
    commit(&repo, 2, Some(second));
    [gone, replaced, kept]
}

#[test]
fn values_that_left_the_tree_count_once_by_kind_and_reach_no_report() {
    let tmp = tempfile::tempdir().unwrap();
    let secrets = leaky(tmp.path());
    let found = history(tmp.path(), &[]);
    assert_eq!(found["scanned"], true);
    assert_eq!(found["commits"], 3);
    assert_eq!(found["blobs_skipped"], 0);
    assert!(found.get("stopped").is_none());
    assert_eq!(found["total"], 3);
    assert_eq!(
        found["kinds"],
        json!({"aws_access_key": 1, "password_assignment": 2})
    );
    assert_eq!(found["path_classes"], json!({"config": 2, "test": 1}));
    assert_eq!(found["placeholders"], 1);

    for privacy in ["plain", "hashed", "aggregate"] {
        let text = scan_text(tmp.path(), privacy, &[]);
        let report: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(report["secrets"]["history"], found, "{privacy}");
        assert_eq!(report["secrets"]["total"], 1, "{privacy}");
        for value in &secrets {
            assert!(!text.contains(value.as_str()), "{privacy}: a value leaked");
        }
        for path in ["copy.env", "setup.env", "keys.py"] {
            assert!(!text.contains(path), "{privacy}: {path} leaked");
        }
    }
}

#[test]
fn a_value_that_moved_to_another_scanned_file_is_not_history_only() {
    let tmp = tempfile::tempdir().unwrap();
    let [value, ..] = values();
    let mut repo = Repo::init(tmp.path());
    repo.put("old.env", &password(&value));
    let first = commit(&repo, 0, None);
    repo.remove("old.env");
    repo.put("new.env", &format!("PORT=1\n{}", password(&value)));
    commit(&repo, 1, Some(first));
    let found = history(tmp.path(), &[]);
    assert_eq!(found["blobs"], 1);
    assert_eq!(found["total"], 0);
}

#[test]
fn a_value_edited_out_of_the_working_tree_only_is_searched_at_head() {
    let tmp = tempfile::tempdir().unwrap();
    let [value, ..] = values();
    let mut repo = Repo::init(tmp.path());
    repo.put("prod.env", &password(&value));
    commit(&repo, 0, None);
    fs::write(tmp.path().join("prod.env"), "PORT=1\n").unwrap();
    assert_eq!(history(tmp.path(), &[])["total"], 1);
}

#[test]
fn a_value_replaced_by_one_of_the_same_length_is_searched_at_head() {
    let tmp = tempfile::tempdir().unwrap();
    let [committed, edited, _] = values();
    let edited = &edited[..committed.len()];
    let mut repo = Repo::init(tmp.path());
    repo.put("prod.env", &password(&committed));
    commit(&repo, 0, None);
    let unchanged = history(tmp.path(), &[]);
    assert_eq!(unchanged["blobs"], 0, "the scan itself reads this version");
    assert_eq!(unchanged["total"], 0);
    fs::write(tmp.path().join("prod.env"), password(edited)).unwrap();
    assert_eq!(history(tmp.path(), &[])["total"], 1);
}

#[test]
fn a_file_that_git_was_just_told_to_ignore_is_searched_at_head() {
    let tmp = tempfile::tempdir().unwrap();
    let [value, ..] = values();
    let mut repo = Repo::init(tmp.path());
    repo.put(".env", &password(&value));
    commit(&repo, 0, None);
    // `git rm --cached .env`, not committed: on disk, unread, still at `HEAD`.
    repo.files.remove(".env");
    repo.put(".gitignore", ".env\n");
    repo.write_index();
    assert_eq!(history(tmp.path(), &[])["total"], 1);
}

#[test]
fn commits_whose_changes_cannot_be_read_are_counted() {
    let build = |root: &Path| {
        let mut repo = Repo::init(root);
        let mut ids = Vec::new();
        for day in 0..3 {
            repo.put("main.py", &format!("print({day})\n"));
            let parent = ids.last().copied();
            ids.push(commit(&repo, day, parent));
        }
        (repo, ids)
    };
    let whole = tempfile::tempdir().unwrap();
    build(whole.path());
    let found = history(whole.path(), &[]);
    assert_eq!(found["commits"], 3);
    assert_eq!(found["commits_unreadable"], 0);

    // The middle commit is gone: neither it nor the change after it is known.
    let damaged = tempfile::tempdir().unwrap();
    let (repo, ids) = build(damaged.path());
    repo.forget(ids[1]);
    let found = history(damaged.path(), &[]);
    assert_eq!(found["scanned"], true);
    assert_eq!(found["commits"], 0);
    assert_eq!(found["commits_unreadable"], 2);

    // A treeless clone holds every commit and the trees of `HEAD` only.
    let treeless = tempfile::tempdir().unwrap();
    let (repo, ids) = build(treeless.path());
    repo.forget(repo.tree_of(ids[0]));
    repo.forget(repo.tree_of(ids[1]));
    let found = history(treeless.path(), &[]);
    assert_eq!(found["commits"], 0);
    assert_eq!(found["commits_unreadable"], 3);
}

#[test]
fn a_file_deleted_from_the_working_tree_only_is_searched_at_head() {
    let tmp = tempfile::tempdir().unwrap();
    let [value, ..] = values();
    let mut repo = Repo::init(tmp.path());
    repo.put("prod.env", &password(&value));
    commit(&repo, 0, None);
    fs::remove_file(tmp.path().join("prod.env")).unwrap();
    assert_eq!(history(tmp.path(), &[])["total"], 1);
}

#[test]
fn a_shallow_clone_searches_the_boundary_versions_that_changed() {
    let tmp = tempfile::tempdir().unwrap();
    let [value, ..] = values();
    let mut repo = Repo::init(tmp.path());
    repo.put("prod.env", &password(&value));
    let first = commit(&repo, 0, None);
    repo.put("prod.env", "PORT=1\n");
    commit(&repo, 1, Some(first));
    fs::write(tmp.path().join(".git/shallow"), format!("{first}\n")).unwrap();
    let found = history(tmp.path(), &[]);
    assert_eq!(found["commits"], 1);
    assert_eq!(found["total"], 1);
}

#[test]
fn vendored_generated_excluded_and_binary_versions_are_not_searched() {
    let tmp = tempfile::tempdir().unwrap();
    let [value, ..] = values();
    let mut repo = Repo::init(tmp.path());
    let paths = [
        "vendor/a.env",
        "generated/b.env",
        "skipped/c.env",
        "binary.env",
    ];
    for path in &paths[..3] {
        repo.put(path, &password(&value));
    }
    repo.put("binary.env", &format!("\0\0{}", password(&value)));
    repo.put("main.py", "print(1)\n");
    let first = commit(&repo, 0, None);
    for path in paths {
        repo.remove(path);
    }
    commit(&repo, 1, Some(first));
    let found = history(tmp.path(), &["--exclude", "skipped/"]);
    assert_eq!(found["blobs"], 0);
    assert_eq!(found["blobs_skipped"], 0);
    assert_eq!(found["total"], 0);
}

#[test]
fn what_the_bounds_leave_out_is_said() {
    let tmp = tempfile::tempdir().unwrap();
    let [value, ..] = values();
    let mut repo = Repo::init(tmp.path());
    repo.put(
        "big.env",
        &format!("{}{}", password(&value), "A=1\n".repeat(300_000)),
    );
    repo.put("main.py", "print(1)\n");
    let first = commit(&repo, 0, None);
    repo.remove("big.env");
    commit(&repo, 1, Some(first));
    let found = history(tmp.path(), &[]);
    assert_eq!(found["blobs_skipped"], 1);
    assert_eq!(found["total"], 0);

    assert_eq!(
        history(tmp.path(), &["--git-max-commits", "1"])["stopped"],
        "max_commits"
    );
    assert_eq!(
        history(tmp.path(), &["--git-timeout", "0"])["stopped"],
        "timeout"
    );
}

#[test]
fn an_unsearched_history_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    leaky(tmp.path());
    let unsearched = json!({
        "scanned": false, "commits": 0, "commits_unreadable": 0, "blobs": 0, "bytes": 0, "blobs_skipped": 0,
        "total": 0, "kinds": {}, "path_classes": {}, "placeholders": 0,
    });
    assert_eq!(history(tmp.path(), &["--no-git"]), unsearched);

    let plain = tempfile::tempdir().unwrap();
    fs::write(plain.path().join("a.py"), "print(1)\n").unwrap();
    assert_eq!(history(plain.path(), &[]), unsearched);

    let broken = tempfile::tempdir().unwrap();
    fs::create_dir(broken.path().join(".git")).unwrap();
    assert_eq!(history(broken.path(), &[]), unsearched);

    let sha256 = tempfile::tempdir().unwrap();
    support::sha256_repository(sha256.path());
    assert_eq!(history(sha256.path(), &[]), unsearched);
}

#[test]
fn a_minified_first_party_file_is_searched_and_still_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let key = ["AKI", "AQ7ZLEAKCANARY2XY"].concat();
    let bundle = format!("{}k=\"{key}\";", "a=1;".repeat(2000));
    fs::write(tmp.path().join("bundle.js"), bundle).unwrap();
    let report: Value = serde_json::from_str(&scan_text(tmp.path(), "hashed", &[])).unwrap();
    assert_eq!(report["coverage"]["skipped"], json!({"minified": 1}));
    assert_eq!(report["secrets"]["total"], 1);
    assert_eq!(report["inventory"]["totals"]["files"], 0);
}
