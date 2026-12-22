//! Git HEAD membership of credential-pattern findings at the CLI seam.
//!
//! Every repository is built from scripted commits with the `gix` test
//! helper, so these tests never invoke the `git` binary. The synthetic fake
//! values are never printed; tests assert only counts, keys and absence of
//! paths from the counts-only tracking map.

mod support;

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;
use support::{Repo, Who};

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";
const BASE: i64 = 1_735_689_600;
const DAY: i64 = 86_400;

const WHO: Who = Who {
    name: "Tracking Test",
    email: "tracking@example.test",
};

fn day(n: i64) -> i64 {
    BASE + n * DAY + 12 * 3600
}

fn scan(roots: &[&Path], privacy: &str, extra: &[&str]) -> (Vec<u8>, Value) {
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command.arg("scan");
    for root in roots {
        command.arg(root);
    }
    command
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", FIXED_CLOCK])
        .args([
            "--fixed-salt",
            "secrets-tracking-salt",
            "--privacy",
            privacy,
        ])
        .args(extra);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    command.assert().success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_slice(&bytes).unwrap();
    (bytes, json)
}

fn commit_file(root: &Path, path: &str, content: &str) -> Repo {
    let mut repo = Repo::init(root);
    repo.put(path, content);
    let first = repo.commit(&WHO, day(0), "synthetic commit", &[]);
    repo.set_branch("main", first);
    repo
}

const ONE_SECRET: &str = "password = \"Hunt3rTw0Qz\"\n";
const TWO_SECRETS: &str = "password = \"Hunt3rTw0Qz\"\npassword = \"Wq5Rn8Tz3Mk6Jd1\"\n";

#[test]
fn head_membership_separates_tracked_local_and_staged_files_in_every_privacy() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut repo = Repo::init(root);
    repo.put("src/one.py", ONE_SECRET);
    repo.put("src/two.py", TWO_SECRETS);
    let first = repo.commit(&WHO, day(0), "synthetic commit", &[]);
    repo.set_branch("main", first);

    // Staged only: in the index, absent from HEAD.
    repo.put("staged.py", ONE_SECRET);
    repo.write_index();
    // Local only: neither in HEAD nor in the index.
    fs::write(root.join("local.py"), ONE_SECRET).unwrap();

    let expected = serde_json::json!({
        "present_at_head": {"files": 2, "occurrences": 3},
        "absent_at_head": {"files": 2, "occurrences": 2},
    });
    let names = ["src/one.py", "src/two.py", "staged.py", "local.py"];
    for (privacy, extra) in [
        ("hashed", &[][..]),
        ("aggregate", &[][..]),
        ("plain", &[][..]),
    ] {
        let (bytes, report) = scan(&[root], privacy, extra);
        let secrets = &report["secrets"];
        assert_eq!(secrets["total"], 5, "{privacy}");
        assert_eq!(secrets["files_with_secrets"], 4, "{privacy}");
        assert_eq!(secrets["tracking"], expected, "{privacy}");
        assert!(secrets["tracking"].get("unknown").is_none(), "{privacy}");

        let tracking = serde_json::to_string(&secrets["tracking"]).unwrap();
        for name in names {
            assert!(!tracking.contains(name), "{privacy}: {name} in tracking");
        }
        if privacy == "plain" {
            assert!(secrets["findings"].is_array(), "plain findings");
        } else {
            assert!(secrets.get("findings").is_none(), "{privacy} findings");
            let text = String::from_utf8_lossy(&bytes);
            for name in names {
                assert!(!text.contains(name), "{privacy}: {name} leaked");
            }
        }
    }
}

#[test]
fn modified_working_file_is_still_present_at_head_by_path() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut repo = Repo::init(root);
    repo.put("src/one.py", "value = 1\n");
    let first = repo.commit(&WHO, day(0), "synthetic commit", &[]);
    repo.set_branch("main", first);
    fs::write(root.join("src/one.py"), ONE_SECRET).unwrap();

    let (_, report) = scan(&[root], "hashed", &[]);
    assert_eq!(
        report["secrets"]["tracking"],
        serde_json::json!({"present_at_head": {"files": 1, "occurrences": 1}})
    );
}

#[test]
fn no_git_scan_never_claims_membership() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    commit_file(root, "src/one.py", ONE_SECRET);

    for privacy in ["hashed", "aggregate", "plain"] {
        let (_, report) = scan(&[root], privacy, &["--no-git"]);
        assert_eq!(report["coverage"]["git"]["status"], "disabled", "{privacy}");
        assert_eq!(
            report["secrets"]["tracking"],
            serde_json::json!({"unknown": {"files": 1, "occurrences": 1}}),
            "{privacy}"
        );
    }
}

#[test]
fn no_repository_corrupt_and_unborn_repos_are_distinguished() {
    // No repository at the root: unknown.
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("one.py"), ONE_SECRET).unwrap();
    let (_, report) = scan(&[tmp.path()], "hashed", &[]);
    assert_eq!(report["coverage"]["git"]["status"], "no_repository");
    assert_eq!(
        report["secrets"]["tracking"],
        serde_json::json!({"unknown": {"files": 1, "occurrences": 1}})
    );

    // Corrupt repository: unknown, not absent.
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join(".git")).unwrap();
    fs::write(tmp.path().join("one.py"), ONE_SECRET).unwrap();
    let (_, report) = scan(&[tmp.path()], "hashed", &[]);
    assert_eq!(report["coverage"]["git"]["status"], "unreadable");
    assert_eq!(
        report["secrets"]["tracking"],
        serde_json::json!({"unknown": {"files": 1, "occurrences": 1}})
    );

    // Readable repository with no commits: no file can be in HEAD.
    let tmp = tempfile::tempdir().unwrap();
    Repo::init(tmp.path());
    fs::write(tmp.path().join("one.py"), ONE_SECRET).unwrap();
    let (_, report) = scan(&[tmp.path()], "hashed", &[]);
    assert_eq!(report["coverage"]["git"]["status"], "analyzed");
    assert_eq!(
        report["secrets"]["tracking"],
        serde_json::json!({"absent_at_head": {"files": 1, "occurrences": 1}})
    );
}

#[test]
fn unfinished_git_tree_read_is_unknown_not_absent() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    commit_file(root, "src/one.py", ONE_SECRET);

    let (_, report) = scan(&[root], "hashed", &["--git-timeout", "0"]);
    assert_eq!(report["coverage"]["git"]["stopped"], "timeout");
    assert_eq!(
        report["secrets"]["tracking"],
        serde_json::json!({"unknown": {"files": 1, "occurrences": 1}})
    );
}

#[test]
fn membership_is_kept_per_scan_root_for_the_same_relative_path() {
    let tmp = tempfile::tempdir().unwrap();
    let tracked = tmp.path().join("tracked-root");
    let local = tmp.path().join("local-root");
    commit_file(&tracked, "src/one.py", ONE_SECRET);
    Repo::init(&local);
    fs::create_dir_all(local.join("src")).unwrap();
    fs::write(local.join("src").join("one.py"), ONE_SECRET).unwrap();

    let (_, report) = scan(&[&tracked, &local], "hashed", &[]);
    assert_eq!(
        report["secrets"]["tracking"],
        serde_json::json!({
            "present_at_head": {"files": 1, "occurrences": 1},
            "absent_at_head": {"files": 1, "occurrences": 1},
        })
    );
    assert!(report["secrets"]["tracking"].get("unknown").is_none());
}
