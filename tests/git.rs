//! Git history facts at the CLI seam. Every repository is built at test time
//! from scripted commits (see `support`), so no test needs the `git` binary.

mod support;

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;
use support::{Repo, Who};

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";
/// 2025-01-01T00:00:00Z and 2026-01-01T00:00:00Z, in Unix seconds.
const BASE: i64 = 1_735_689_600;
const NOW: i64 = 1_767_225_600;
const DAY: i64 = 86_400;

const ALICE: Who = Who {
    name: "Alice Anderson",
    email: "Alice.Anderson@corp-example.test",
};
const BOB: Who = Who {
    name: "Bob Brown",
    email: "bob.brown@corp-example.test",
};
const CAROL: Who = Who {
    name: "Carol Clark",
    email: "carol.clark@corp-example.test",
};

/// Strings that must never reach the report.
const SECRETS: &[&str] = &[
    "Alice Anderson",
    "Anderson",
    "alice.anderson",
    "Bob Brown",
    "bob.brown",
    "Carol Clark",
    "carol.clark",
    "corp-example",
    "SECRETMSG",
    "secret-branch-name",
    "secret-tag-name",
    "git.corp-example.test",
];

fn day(n: i64) -> i64 {
    BASE + n * DAY + 12 * 3600
}

/// Five commits and a merge:
///
/// ```text
/// c1 alice Jan 10   add README.md, src/app.txt, old.txt
/// c2 bob   Feb  5   edit src/app.txt, add src/util.txt, delete old.txt
/// c3 alice Feb 20   edit src/app.txt, src/util.txt
/// c4 alice Mar  1   edit src/app.txt, src/util.txt
/// c5 bob   Feb  6   edit README.md (on a side branch from c2)
/// m  carol Mar  2   merge of c4 and c5
/// ```
fn history() -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("ZzRootCanary")
        .tempdir()
        .unwrap();
    let mut repo = Repo::init(dir.path());
    repo.put("README.md", "r\n");
    repo.put("src/app.txt", "a\nb\n");
    repo.put("old.txt", "x\n");
    let c1 = repo.commit(&ALICE, day(9), "SECRETMSG one", &[]);

    repo.put("src/app.txt", "a\nb\nc\n");
    repo.put("src/util.txt", "u1\n");
    repo.remove("old.txt");
    let c2 = repo.commit(&BOB, day(35), "SECRETMSG two", &[c1]);

    repo.put("src/app.txt", "a\nB\nc\n");
    repo.put("src/util.txt", "u1\nu2\n");
    let c3 = repo.commit(&ALICE, day(50), "SECRETMSG three", &[c2]);

    repo.put("src/app.txt", "a\nB\nc\nd\n");
    repo.put("src/util.txt", "u1\nu2\nu3\n");
    let c4 = repo.commit(&ALICE, day(59), "SECRETMSG four", &[c3]);

    // The side commit is c2's tree with README edited.
    repo.put("README.md", "r\nr2\n");
    let merged_files = repo.files.clone();
    repo.files = [
        ("README.md", "r\nr2\n"),
        ("src/app.txt", "a\nb\nc\n"),
        ("src/util.txt", "u1\n"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let c5 = repo.commit(&BOB, day(36), "SECRETMSG five", &[c2]);

    repo.files = merged_files;
    let merge = repo.commit(&CAROL, day(60), "SECRETMSG merge", &[c4, c5]);

    repo.set_branch("main", merge);
    repo.set_branch("secret-branch-name", c5);
    repo.set_tag("secret-tag-name", c1);
    repo.set_remote("https://git.corp-example.test/secret/repo.git");
    dir
}

fn scan_text(root: &Path, args: &[&str]) -> String {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-salt", "test-salt", "--fixed-clock", FIXED_CLOCK])
        .args(args)
        .assert()
        .success();
    fs::read_to_string(out.path().join("codecensus-report.json")).unwrap()
}

fn scan(root: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&scan_text(root, args)).unwrap()
}

fn file<'a>(git: &'a Value, id: &str) -> &'a Value {
    git["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == id)
        .unwrap_or_else(|| panic!("no history for {id}"))
}

#[test]
fn plain_report_states_every_fact_of_the_scripted_history() {
    let dir = history();
    let report = scan(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    let git = &report["git"];
    let age = |t: i64| (NOW - t) / DAY;

    assert_eq!(git["commits"], 5);
    assert_eq!(git["merge_commits"], 1);
    assert_eq!(git["first_commit_age_days"], age(day(9)));
    assert_eq!(git["last_commit_age_days"], age(day(59)));
    assert_eq!(
        git["timeline"],
        serde_json::json!([
            {"year": 2025, "month": 1, "commits": 1},
            {"year": 2025, "month": 2, "commits": 3},
            {"year": 2025, "month": 3, "commits": 1},
        ])
    );
    // The merge by Carol counts for no author. Alice has 3 commits, Bob 2.
    assert_eq!(git["authors"]["count"], 2);
    let counts: Vec<u64> = git["authors"]["commits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["commits"].as_u64().unwrap())
        .collect();
    assert_eq!(counts, [3, 2]);

    let app = file(git, "src/app.txt");
    assert_eq!(app["commits"], 4);
    assert_eq!(app["lines_added"], 5);
    assert_eq!(app["lines_removed"], 1);
    assert_eq!(app["distinct_authors"], 2);
    assert_eq!(app["first_change_age_days"], age(day(9)));
    assert_eq!(app["last_change_age_days"], age(day(59)));
    let util = file(git, "src/util.txt");
    assert_eq!(util["commits"], 3);
    assert_eq!(util["lines_added"], 3);
    assert_eq!(util["lines_removed"], 0);
    assert_eq!(util["distinct_authors"], 2);
    let readme = file(git, "README.md");
    assert_eq!(readme["commits"], 2);
    assert_eq!(readme["last_change_age_days"], age(day(36)));

    // old.txt was added then deleted: two changes to a path not in the scan.
    assert_eq!(git["changes_to_unscanned_paths"], 2);
    assert_eq!(git["files_with_history"], 3);
    assert_eq!(git["authors_per_file"], serde_json::json!({"2": 3}));

    // app and util changed together in c2, c3 and c4; nothing else reaches 3.
    let co = &git["co_change"];
    assert_eq!(co["min_support"], 3);
    assert_eq!(co["pairs_total"], 1);
    assert_eq!(
        co["pairs"],
        serde_json::json!([{"a": "src/app.txt", "b": "src/util.txt", "commits": 3}])
    );

    let coverage = &report["coverage"]["git"];
    assert_eq!(coverage["status"], "analyzed");
    assert_eq!(coverage["repositories_found"], 1);
    assert_eq!(coverage["commits_analyzed"], 5);
    assert!(coverage.get("stopped").is_none());
}

#[test]
fn hashed_report_snapshot() {
    let dir = history();
    let report = scan(dir.path(), &[]);
    insta::assert_json_snapshot!(
        "git-hashed",
        serde_json::json!({"git": report["git"], "coverage": report["coverage"]["git"]})
    );
}

#[test]
fn aggregate_keeps_totals_and_drops_every_identifier() {
    let dir = history();
    let report = scan(dir.path(), &["--privacy", "aggregate"]);
    let git = &report["git"];
    assert_eq!(git["commits"], 5);
    assert_eq!(git["authors"]["count"], 2);
    assert_eq!(git["files"], serde_json::json!([]));
    assert_eq!(git["authors_per_file"], serde_json::json!({"2": 3}));
    assert_eq!(git["co_change"]["pairs_total"], 1);
    assert_eq!(git["co_change"]["pairs"], serde_json::json!([]));
    for author in git["authors"]["commits"].as_array().unwrap() {
        assert!(author.get("id").is_none());
    }
}

#[test]
fn no_author_name_email_message_branch_tag_or_remote_in_any_privacy_level() {
    let dir = history();
    for args in [
        &["--privacy", "aggregate"][..],
        &[][..],
        &["--privacy", "plain", "--confirm-plain"][..],
    ] {
        let text = scan_text(dir.path(), args);
        for secret in SECRETS {
            assert!(
                !text.contains(secret),
                "{secret:?} leaked with args {args:?}"
            );
        }
    }
}

#[test]
fn hashed_ids_do_not_reveal_paths_and_authors_are_hashed_even_in_plain() {
    let dir = history();
    let hashed = scan_text(dir.path(), &[]);
    assert!(!hashed.contains("src/app.txt"));
    let plain: Value = serde_json::from_str(&scan_text(
        dir.path(),
        &["--privacy", "plain", "--confirm-plain"],
    ))
    .unwrap();
    for author in plain["git"]["authors"]["commits"].as_array().unwrap() {
        let id = author["id"].as_str().unwrap();
        assert_eq!(id.len(), 16);
        assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
    }
}

#[test]
fn same_salt_gives_the_same_report() {
    let dir = history();
    assert_eq!(scan_text(dir.path(), &[]), scan_text(dir.path(), &[]));
}

#[test]
fn no_git_skips_the_history() {
    let dir = history();
    let report = scan(dir.path(), &["--no-git"]);
    assert_eq!(report["coverage"]["git"]["status"], "disabled");
    assert_eq!(report["git"]["commits"], 0);
    assert_eq!(report["git"]["files"], serde_json::json!([]));
    assert!(report["meta"].get("source").is_none());
}

/// A one-commit repository whose index matches its working tree.
fn source_repo() -> (tempfile::TempDir, Repo, gix_hash::ObjectId) {
    let dir = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(dir.path());
    repo.put("a.txt", "a\n");
    let head = repo.commit(&ALICE, day(0), "SECRETMSG one", &[]);
    repo.set_branch("main", head);
    (dir, repo, head)
}

#[test]
fn meta_source_records_the_clean_head_at_every_privacy_level() {
    let (dir, repo, head) = source_repo();
    repo.set_remote("https://git.corp-example.test/secret/repo.git");
    let report = scan(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    let source = &report["meta"]["source"];
    assert_eq!(source["head"], head.to_string());
    assert_eq!(source["head_time"], "2025-01-01T12:00:00Z");
    assert_eq!(source["dirty"], false);
    // A remote URL alone is no upstream ref.
    assert!(source.get("commits_behind_upstream").is_none());

    let hashed = scan(dir.path(), &[]);
    let id = hashed["meta"]["source"]["head"].as_str().unwrap();
    assert_eq!(id.len(), 16);
    assert_ne!(id, head.to_string());
    assert!(!id.contains(&head.to_string()[..8]));

    let aggregate = scan(dir.path(), &["--privacy", "aggregate"]);
    let source = &aggregate["meta"]["source"];
    assert!(source.get("head").is_none());
    assert_eq!(source["head_time"], "2025-01-01T12:00:00Z");
    assert_eq!(source["dirty"], false);
}

#[test]
fn meta_source_marks_an_edited_untracked_or_staged_tree_dirty() {
    let (dir, _, _) = source_repo();
    fs::write(dir.path().join("a.txt"), "edited content\n").unwrap();
    assert_eq!(scan(dir.path(), &[])["meta"]["source"]["dirty"], true);

    let (dir, _, _) = source_repo();
    fs::write(dir.path().join("new.txt"), "new\n").unwrap();
    assert_eq!(scan(dir.path(), &[])["meta"]["source"]["dirty"], true);

    // A staged change only: the index holds new content while HEAD and the
    // working tree still hold the old one.
    let (dir, mut repo, _) = source_repo();
    repo.put("a.txt", "staged content\n");
    repo.write_index();
    fs::write(dir.path().join("a.txt"), "a\n").unwrap();
    assert_eq!(scan(dir.path(), &[])["meta"]["source"]["dirty"], true);
}

#[test]
fn meta_source_is_clean_for_a_repository_with_a_submodule() {
    let (dir, mut repo, first) = source_repo();
    let submodule =
        gix_hash::ObjectId::from_hex(b"1111111111111111111111111111111111111111").unwrap();
    repo.put_submodule("libs/sub", submodule);
    let head = repo.commit(&ALICE, day(1), "SECRETMSG two", &[first]);
    repo.set_branch("main", head);
    let report = scan(dir.path(), &[]);
    assert_eq!(report["meta"]["source"]["dirty"], false);
}

#[test]
fn meta_source_reads_a_detached_head() {
    let (dir, _, head) = source_repo();
    fs::write(dir.path().join(".git/HEAD"), format!("{head}\n")).unwrap();
    let report = scan(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    assert_eq!(report["meta"]["source"]["head"], head.to_string());
    assert!(report["meta"]["source"]
        .get("commits_behind_upstream")
        .is_none());
}

#[test]
fn meta_source_counts_the_commits_the_upstream_has_ahead() {
    let dir = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(dir.path());
    repo.put("a.txt", "a\n");
    let c1 = repo.commit(&ALICE, day(0), "SECRETMSG one", &[]);
    repo.set_branch("main", c1);
    repo.put("b.txt", "b\n");
    let c2 = repo.commit(&BOB, day(1), "SECRETMSG two", &[c1]);
    repo.set_remote_branch("origin", "main", c2);
    repo.set_upstream("main", "origin");
    let report = scan(dir.path(), &[]);
    assert_eq!(report["meta"]["source"]["commits_behind_upstream"], 1);
}

/// `HEAD` on a branch with one commit of its own (`c4`), while `mainline` has
/// two that `HEAD` lacks. Returns the repository and the mainline commit.
fn diverged_repo(dir: &Path) -> (Repo, gix_hash::ObjectId) {
    let mut repo = Repo::init(dir);
    repo.put("a.txt", "a\n");
    let c1 = repo.commit(&ALICE, day(0), "SECRETMSG one", &[]);
    repo.put("b.txt", "b\n");
    let c2 = repo.commit(&BOB, day(1), "SECRETMSG two", &[c1]);
    repo.put("b.txt", "b\nb\n");
    let c3 = repo.commit(&BOB, day(2), "SECRETMSG three", &[c2]);
    repo.put("c.txt", "c\n");
    let c4 = repo.commit(&ALICE, day(3), "SECRETMSG four", &[c1]);
    repo.set_branch("main", c4);
    (repo, c3)
}

fn mainline(dir: &Path, args: &[&str]) -> Value {
    scan(dir, args)["meta"]["source"]["mainline"].clone()
}

#[test]
fn mainline_compares_head_with_the_default_branch_of_the_remote() {
    let counts = |found: &str| {
        serde_json::json!({
            "status": "compared", "default_branch": found, "ahead": 1, "behind": 2,
        })
    };
    let compared = counts("remote_head");
    let dir = tempfile::tempdir().unwrap();
    let (repo, tip) = diverged_repo(dir.path());
    let remotes = dir.path().join(".git/refs/remotes/origin");
    repo.set_remote_branch("origin", "secret-branch-name", tip);
    fs::write(
        remotes.join("HEAD"),
        "ref: refs/remotes/origin/secret-branch-name\n",
    )
    .unwrap();
    for privacy in ["hashed", "aggregate"] {
        let text = scan_text(dir.path(), &["--privacy", privacy]);
        let report: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(report["meta"]["source"]["mainline"], compared, "{privacy}");
        assert!(!text.contains("secret-branch-name"), "{privacy}");
    }

    // The default branch was deleted: `HEAD` dangles, `master` is asked.
    fs::remove_file(remotes.join("secret-branch-name")).unwrap();
    assert_eq!(
        mainline(dir.path(), &[]),
        serde_json::json!({"status": "no_remote_default"})
    );
    repo.set_remote_branch("origin", "master", tip);
    assert_eq!(mainline(dir.path(), &[]), counts("guessed_from_name"));

    assert_eq!(
        mainline(dir.path(), &["--git-max-commits", "1"]),
        serde_json::json!({"status": "limit_hit", "default_branch": "guessed_from_name"})
    );
}

#[test]
fn mainline_is_unknown_without_a_remote_and_zero_on_it() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, _) = diverged_repo(dir.path());
    assert_eq!(
        mainline(dir.path(), &[]),
        serde_json::json!({"status": "no_remote_default"})
    );
    // A remote with another name counts when the config names it.
    repo.set_upstream("main", "upstream");
    let head = fs::read_to_string(dir.path().join(".git/refs/heads/main")).unwrap();
    let head = gix_hash::ObjectId::from_hex(head.trim().as_bytes()).unwrap();
    repo.set_remote_branch("upstream", "main", head);
    assert_eq!(
        mainline(dir.path(), &[]),
        serde_json::json!({
            "status": "compared", "default_branch": "guessed_from_name", "ahead": 0, "behind": 0,
        })
    );
}

#[test]
fn a_history_that_ends_early_gives_no_ahead_or_behind() {
    // `HEAD` is four commits ahead of the mainline and none behind.
    let build = |root: &Path| {
        let mut repo = Repo::init(root);
        let mut ids = Vec::new();
        for n in 0..6 {
            repo.put("a.txt", &format!("{n}\n"));
            let parents: Vec<_> = ids.last().copied().into_iter().collect();
            ids.push(repo.commit(&ALICE, day(n), "SECRETMSG", &parents));
        }
        repo.set_branch("main", ids[5]);
        repo.set_remote_branch("origin", "main", ids[1]);
        (repo, ids)
    };
    let source = |root: &Path| scan(root, &[])["meta"]["source"].clone();
    let whole = tempfile::tempdir().unwrap();
    build(whole.path());
    assert_eq!(source(whole.path())["mainline"]["ahead"], 4);
    assert_eq!(source(whole.path())["mainline"]["behind"], 0);
    assert_eq!(source(whole.path())["commits_behind_upstream"], 0);

    // `git clone --depth 1 --no-single-branch`: each branch is cut at its tip.
    let shallow = tempfile::tempdir().unwrap();
    let (repo, ids) = build(shallow.path());
    fs::write(
        shallow.path().join(".git/shallow"),
        format!("{}\n{}\n", ids[5], ids[1]),
    )
    .unwrap();
    let ends_early = serde_json::json!({
        "status": "history_incomplete", "default_branch": "guessed_from_name",
    });
    let found = source(shallow.path());
    assert_eq!(found["mainline"], ends_early);
    assert!(found.get("commits_behind_upstream").is_none());
    // The same commit is neither ahead nor behind, however little is there.
    repo.set_remote_branch("origin", "main", ids[5]);
    let found = source(shallow.path());
    assert_eq!(found["mainline"]["status"], "compared");
    assert_eq!(found["mainline"]["ahead"], 0);
    assert_eq!(found["mainline"]["behind"], 0);
    assert_eq!(found["commits_behind_upstream"], 0);

    // A commit in the middle is missing.
    let damaged = tempfile::tempdir().unwrap();
    let (repo, ids) = build(damaged.path());
    repo.forget(ids[3]);
    let found = source(damaged.path());
    assert_eq!(found["mainline"], ends_early);
    assert!(found.get("commits_behind_upstream").is_none());
}

#[test]
fn areas_count_each_commit_once_and_say_who_is_recent() {
    let dir = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(dir.path());
    repo.put("src/a.txt", "a\n");
    repo.put("src/deep/b.txt", "b\n");
    repo.put("README.md", "r\n");
    let c1 = repo.commit(&ALICE, day(0), "SECRETMSG one", &[]);
    repo.put("src/a.txt", "a\nb\nc\n");
    repo.put("src/deep/b.txt", "b\nc\n");
    let c2 = repo.commit(&BOB, NOW - 10 * DAY, "SECRETMSG two", &[c1]);
    repo.set_branch("main", c2);

    let report = scan(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    let git = &report["git"];
    let areas = git["areas"].as_array().unwrap();
    assert_eq!(areas.len(), 2);
    assert_eq!(areas[0]["id"], ".");
    assert_eq!(areas[0]["commits"], 1);
    assert_eq!(areas[0]["recent_commits"], 0);
    assert_eq!(areas[0]["recent_authors"], 0);
    let src = &areas[1];
    assert_eq!(src["id"], "src");
    assert_eq!(src["commits"], 2);
    assert_eq!(src["recent_commits"], 1);
    assert_eq!(src["distinct_authors"], 2);
    assert_eq!(src["recent_authors"], 1);
    let recent: Vec<&Value> = src["authors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|author| author["recent_commits"] == 1)
        .collect();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0]["commits"], 1);
    assert_eq!(recent[0]["lines_added"], 3);

    assert_eq!(git["authors"]["recent_count"], 1);
    let ages: Vec<u64> = git["authors"]["commits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|author| author["last_commit_age_days"].as_u64().unwrap())
        .collect();
    assert!(ages.contains(&10) && ages.contains(&364), "{ages:?}");

    let hashed = scan_text(dir.path(), &[]);
    let report: Value = serde_json::from_str(&hashed).unwrap();
    let ids: Vec<&str> = report["git"]["areas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|area| area["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.iter().all(|id| id.len() == 16), "{ids:?}");

    let aggregate = scan(dir.path(), &["--privacy", "aggregate"]);
    assert_eq!(aggregate["git"]["areas"], serde_json::json!([]));
    assert_eq!(aggregate["git"]["authors"]["recent_count"], 1);
}

#[test]
fn meta_source_is_absent_without_a_repository() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "x\n").unwrap();
    let report = scan(dir.path(), &[]);
    assert!(report["meta"].get("source").is_none());
}

const ALICE_OLD: Who = Who {
    name: "Alice Anderson",
    email: "alice.old@corp-example.test",
};

/// Two commits by Alice's old and new email variants and one by Bob, all
/// touching `a.txt`. No `.mailmap` yet.
fn split_author_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(dir.path());
    repo.put("a.txt", "one\n");
    let c1 = repo.commit(&ALICE, day(0), "SECRETMSG one", &[]);
    repo.put("a.txt", "one\ntwo\n");
    let c2 = repo.commit(&ALICE_OLD, day(1), "SECRETMSG two", &[c1]);
    repo.put("a.txt", "one\ntwo\nthree\n");
    let c3 = repo.commit(&BOB, day(2), "SECRETMSG three", &[c2]);
    repo.set_branch("main", c3);
    dir
}

#[test]
fn a_mailmap_merges_two_email_variants_of_one_author() {
    let dir = split_author_repo();
    let report = scan(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    // Without a .mailmap the two variants count as two authors.
    assert_eq!(report["git"]["authors"]["count"], 3);
    assert_eq!(report["git"]["authors"]["raw_count"], 3);
    assert_eq!(report["git"]["files"][0]["distinct_authors"], 3);
    assert_eq!(report["git"]["files"][0]["raw_distinct_authors"], 3);

    // The .mailmap maps the old email to the new one before hashing.
    fs::write(
        dir.path().join(".mailmap"),
        "# comment line\n\nAlice Anderson <alice.anderson@corp-example.test> Alice Anderson <alice.old@corp-example.test>\n",
    )
    .unwrap();
    let report = scan(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    let authors = &report["git"]["authors"];
    assert_eq!(authors["raw_count"], 3);
    assert_eq!(authors["count"], 2, "the two Alice variants merge");
    let commits: Vec<u64> = authors["commits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["commits"].as_u64().unwrap())
        .collect();
    assert_eq!(commits, [2, 1]);
    let file = &report["git"]["files"][0];
    assert_eq!(file["raw_distinct_authors"], 3);
    assert_eq!(file["distinct_authors"], 2);
    assert_eq!(file["authors"].as_array().unwrap().len(), 2);

    // Neither the mailmap's names nor any email appear in the Report.
    let text = scan_text(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    for needle in [
        "alice.anderson@corp-example.test",
        "alice.old@corp-example.test",
        "Alice Anderson",
    ] {
        assert!(!text.contains(needle), "{needle} leaked");
    }
}

#[test]
fn an_author_alias_file_merges_authors_only_when_the_repository_has_no_mailmap() {
    let dir = split_author_repo();
    let alias = tempfile::NamedTempFile::new().unwrap();
    fs::write(
        alias.path(),
        "<alice.anderson@corp-example.test> <alice.old@corp-example.test>\n",
    )
    .unwrap();
    let alias_arg = alias.path().to_str().unwrap().to_string();
    let report = scan(dir.path(), &["--author-alias", &alias_arg]);
    assert_eq!(report["git"]["authors"]["raw_count"], 3);
    assert_eq!(report["git"]["authors"]["count"], 2);
    assert_eq!(report["git"]["files"][0]["distinct_authors"], 2);
    assert_eq!(report["git"]["files"][0]["raw_distinct_authors"], 3);

    // A repository with its own .mailmap uses that file instead.
    fs::write(
        dir.path().join(".mailmap"),
        "# this repository keeps its variants apart\n",
    )
    .unwrap();
    let report = scan(dir.path(), &["--author-alias", &alias_arg]);
    assert_eq!(report["git"]["authors"]["raw_count"], 3);
    assert_eq!(report["git"]["authors"]["count"], 3);
}

#[test]
fn a_directory_without_a_repository_is_skipped_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "x\n").unwrap();
    let report = scan(dir.path(), &[]);
    assert_eq!(report["coverage"]["git"]["status"], "no_repository");
    assert_eq!(report["git"]["commits"], 0);
}

#[test]
fn a_subdirectory_of_a_repository_does_not_read_the_parent_history() {
    let dir = history();
    let report = scan(&dir.path().join("src"), &[]);
    assert_eq!(report["coverage"]["git"]["status"], "no_repository");
}

#[test]
fn an_empty_repository_is_analyzed_with_no_commits() {
    let dir = tempfile::tempdir().unwrap();
    Repo::init(dir.path());
    let report = scan(dir.path(), &[]);
    assert_eq!(report["coverage"]["git"]["status"], "analyzed");
    assert_eq!(report["coverage"]["git"]["commits_analyzed"], 0);
    assert_eq!(report["git"]["first_commit_age_days"], Value::Null);
}

#[test]
fn a_corrupt_repository_is_recorded_as_unreadable() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join(".git")).unwrap();
    fs::write(dir.path().join("a.txt"), "x\n").unwrap();
    let report = scan(dir.path(), &[]);
    assert_eq!(report["coverage"]["git"]["status"], "unreadable");
}

#[test]
fn a_repository_in_a_format_the_scan_does_not_know_is_unreadable() {
    let status = |root: &Path| {
        let report = scan(root, &[]);
        assert_eq!(report["git"]["commits"], 0);
        assert_eq!(report["coverage"]["git"]["repositories_found"], 1);
        report["coverage"]["git"]["status"].clone()
    };
    let sha256 = tempfile::tempdir().unwrap();
    support::sha256_repository(sha256.path());
    assert_eq!(status(sha256.path()), "unreadable");

    // The refs are in `reftable/`; the files stand in to stop older programs.
    let reftable = |config: &str, head: &str| {
        let dir = tempfile::tempdir().unwrap();
        let mut repo = Repo::init(dir.path());
        repo.put("a.txt", "a\n");
        repo.commit(&ALICE, day(0), "SECRETMSG", &[]);
        fs::write(dir.path().join(".git/config"), config).unwrap();
        fs::write(dir.path().join(".git/HEAD"), head).unwrap();
        status(dir.path())
    };
    let stub = "ref: refs/heads/.invalid\n";
    let unborn = "ref: refs/heads/main\n";
    for config in [
        "[extensions]\n\trefStorage = reftable\n",
        "[Extensions] refstorage = \"reftable\" ; note\n",
    ] {
        assert_eq!(reftable(config, stub), "unreadable", "{config}");
        assert_eq!(reftable(config, unborn), "unreadable", "{config}");
    }
    assert_eq!(reftable("", stub), "unreadable");
    // The formats git had from the start, named or not, are read.
    for config in [
        "[extensions]\n\tobjectformat = sha1\n\trefstorage = files\n",
        "[other]\n\trefstorage = reftable\n[extensions]\n# refstorage = reftable\n",
    ] {
        assert_eq!(reftable(config, unborn), "analyzed", "{config}");
    }
}

#[test]
fn a_branch_that_cannot_be_read_is_not_an_empty_repository() {
    let dir = tempfile::tempdir().unwrap();
    Repo::init(dir.path());
    fs::write(dir.path().join(".git/refs/heads/main"), "not an id\n").unwrap();
    let coverage = &scan(dir.path(), &[])["coverage"]["git"];
    assert_eq!(coverage["status"], "unreadable");
}

#[test]
fn max_commits_stops_the_walk_and_records_it() {
    let dir = history();
    let report = scan(dir.path(), &["--git-max-commits", "2"]);
    let coverage = &report["coverage"]["git"];
    assert_eq!(coverage["status"], "analyzed");
    assert_eq!(coverage["stopped"], "max_commits");
    assert_eq!(coverage["commits_analyzed"], 2);
    assert_eq!(report["git"]["commits"], 2);
}

#[test]
fn a_zero_timeout_stops_before_the_first_commit() {
    let dir = history();
    let report = scan(dir.path(), &["--git-timeout", "0"]);
    assert_eq!(report["coverage"]["git"]["stopped"], "timeout");
    assert_eq!(report["git"]["commits"], 0);
}

#[test]
fn min_support_is_configurable() {
    let dir = history();
    let report = scan(
        dir.path(),
        &[
            "--privacy",
            "plain",
            "--confirm-plain",
            "--git-min-support",
            "1",
        ],
    );
    let co = &report["git"]["co_change"];
    assert_eq!(co["min_support"], 1);
    // c1: README+app (old.txt is unscanned), c2: app+util, c3, c4: app+util.
    assert_eq!(co["pairs_total"], 2);
    assert_eq!(co["pairs"][0]["commits"], 3);
    assert_eq!(co["pairs"][1]["commits"], 1);
}

#[test]
fn a_shallow_clone_stops_at_its_boundary_without_blaming_it_for_every_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(dir.path());
    repo.put("a.txt", "1\n");
    let c1 = repo.commit(&ALICE, day(1), "SECRETMSG", &[]);
    repo.put("a.txt", "1\n2\n");
    repo.put("b.txt", "b\n");
    let c2 = repo.commit(&BOB, day(2), "SECRETMSG", &[c1]);
    repo.put("a.txt", "1\n2\n3\n");
    let c3 = repo.commit(&BOB, day(3), "SECRETMSG", &[c2]);
    repo.set_branch("main", c3);
    fs::write(dir.path().join(".git/shallow"), format!("{c2}\n")).unwrap();

    let report = scan(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    let coverage = &report["coverage"]["git"];
    assert_eq!(coverage["shallow_repositories"], 1);
    assert_eq!(coverage["commits_analyzed"], 2);
    // c2 is the boundary: counted for the timeline, but its changes are skipped.
    assert_eq!(file(&report["git"], "a.txt")["commits"], 1);
    assert!(report["git"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| f["id"] != "b.txt"));
}

#[test]
fn several_roots_each_with_a_repository_are_combined() {
    let one = history();
    let two = history();
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(one.path())
        .arg(two.path())
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-salt", "s", "--fixed-clock", FIXED_CLOCK])
        .assert()
        .success();
    let report: Value = serde_json::from_str(
        &fs::read_to_string(out.path().join("codecensus-report.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(report["coverage"]["git"]["repositories_analyzed"], 2);
    assert_eq!(report["git"]["commits"], 10);
    // The same authors in both repositories are the same two people.
    assert_eq!(report["git"]["authors"]["count"], 2);
}

#[test]
fn a_linked_worktree_uses_its_own_head_and_shared_git_data() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main");
    let linked = dir.path().join("linked");
    let mut repo = Repo::init(&main);
    repo.put("app.txt", "first\n");
    let first = repo.commit(&ALICE, day(0), "first", &[]);
    repo.put("app.txt", "first\nsecond\n");
    let second = repo.commit(&BOB, day(1), "second", &[first]);
    repo.set_branch("main", second);

    let common = main.join(".git");
    let private = common.join("worktrees/linked");
    fs::create_dir_all(&private).unwrap();
    fs::create_dir(&linked).unwrap();
    fs::copy(main.join("app.txt"), linked.join("app.txt")).unwrap();
    fs::write(
        linked.join(".git"),
        "gitdir: ../main/.git/worktrees/linked\n",
    )
    .unwrap();
    fs::write(private.join("commondir"), "../..\n").unwrap();
    fs::write(private.join("HEAD"), "ref: refs/heads/topic\n").unwrap();
    fs::write(
        common.join("packed-refs"),
        format!("{second} refs/heads/topic\n"),
    )
    .unwrap();

    let plain = ["--privacy", "plain", "--confirm-plain"];
    let mut before = Vec::new();
    git_tree_bytes(&common, &mut before);
    let main_report = scan(&main, &plain);
    let linked_report = scan(&linked, &plain);
    assert_eq!(linked_report["coverage"]["git"]["status"], "analyzed");
    assert_eq!(main_report["git"]["commits"], 2);
    assert_eq!(linked_report["git"], main_report["git"]);

    let mut after = Vec::new();
    git_tree_bytes(&common, &mut after);
    assert_eq!(before, after);

    repo.set_branch("main", first);
    assert_eq!(scan(&main, &plain)["git"]["commits"], 1);
    assert_eq!(scan(&linked, &plain)["git"], linked_report["git"]);
}

fn git_tree_bytes(dir: &Path, files: &mut Vec<(std::path::PathBuf, Vec<u8>)>) {
    let mut paths: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            git_tree_bytes(&path, files);
        } else {
            let bytes = fs::read(&path).unwrap();
            files.push((path, bytes));
        }
    }
}

/// The id `coverage.files` gives the one file skipped for `reason`.
fn skipped_id(report: &Value, reason: &str) -> String {
    let skipped: Vec<&Value> = report["coverage"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["status"] == "skipped" && f["reason"] == reason)
        .collect();
    assert_eq!(skipped.len(), 1, "one file skipped as {reason}");
    skipped[0]["id"].as_str().unwrap().to_string()
}

#[test]
fn a_file_left_out_by_exclude_or_include_has_no_history_at_any_privacy_level() {
    let dir = history();
    let filters: [&[&str]; 2] = [
        &["--exclude", "src/util.txt"],
        &["--include", "README.md", "--include", "src/app.txt"],
    ];
    let levels: [&[&str]; 3] = [
        &["--privacy", "aggregate"],
        &[],
        &["--privacy", "plain", "--confirm-plain"],
    ];
    for filter in filters {
        for level in levels {
            let args = [filter, level].concat();
            let report = scan(dir.path(), &args);
            let git = &report["git"];
            let git_text = git.to_string();
            assert!(!git_text.contains("src/util.txt"), "{args:?}");
            // `aggregate` lists no file identifiers to look for.
            if level != levels[0] {
                let util = skipped_id(&report, "excluded");
                assert!(
                    !git_text.contains(&format!("\"{util}\"")),
                    "excluded file in git with {args:?}"
                );
                assert_eq!(git["files"].as_array().unwrap().len(), 2, "{args:?}");
            }
            // README and app keep their history; util's three changes are to
            // a path outside the scan, like old.txt's two.
            assert_eq!(git["files_with_history"], 2, "{args:?}");
            assert_eq!(
                git["authors_per_file"],
                serde_json::json!({"2": 2}),
                "{args:?}"
            );
            assert_eq!(git["changes_to_unscanned_paths"], 5, "{args:?}");
            assert_eq!(git["co_change"]["pairs_total"], 0, "{args:?}");
            // Commit-level facts do not depend on which files are scanned.
            assert_eq!(git["commits"], 5, "{args:?}");
            assert_eq!(git["authors"]["count"], 2, "{args:?}");
        }
    }
}

#[test]
fn a_file_skipped_for_its_content_keeps_its_history() {
    let dir = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(dir.path());
    repo.put("logo.bin", "a\0b");
    repo.put("app.txt", "1\n");
    let c1 = repo.commit(&ALICE, day(1), "SECRETMSG", &[]);
    repo.put("logo.bin", "a\0c");
    let c2 = repo.commit(&BOB, day(2), "SECRETMSG", &[c1]);
    repo.set_branch("main", c2);

    let report = scan(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    assert_eq!(skipped_id(&report, "binary"), "logo.bin");
    let logo = file(&report["git"], "logo.bin");
    assert_eq!(logo["commits"], 2);
    assert_eq!(logo["distinct_authors"], 2);
    assert_eq!(logo["lines_added"], 0);
    assert_eq!(report["git"]["files_with_history"], 2);
}
