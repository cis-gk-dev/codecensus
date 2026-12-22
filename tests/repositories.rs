//! Which files count as the scanned repository's own, at the CLI seam:
//! tracked files that a `.gitignore` matches, clones inside the tree,
//! submodules and worktrees. Repositories are built without the `git` binary.

mod support;

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::{json, Value};
use support::{Repo, Who};

const WHO: Who = Who {
    name: "Repo Test",
    email: "repo@example.test",
};
const TIME: i64 = 1_735_689_600;

fn write(root: &Path, path: &str, content: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn scan_code(root: &Path, extra: &[&str]) -> (i32, Value) {
    let out = tempfile::tempdir().unwrap();
    let output = Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "repositories"])
        .args(["--privacy", "plain", "--confirm-plain"])
        .args(extra)
        .output()
        .unwrap();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    (
        output.status.code().unwrap(),
        serde_json::from_slice(&bytes).unwrap(),
    )
}

fn scan(root: &Path, extra: &[&str]) -> Value {
    let (code, report) = scan_code(root, extra);
    assert_eq!(code, 0);
    report
}

/// The skip reason of a file, or its status when it was not skipped.
fn state<'a>(report: &'a Value, id: &str) -> &'a str {
    let file = report["coverage"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["id"] == id)
        .unwrap_or_else(|| panic!("{id} is not listed"));
    file["reason"]
        .as_str()
        .unwrap_or_else(|| file["status"].as_str().unwrap())
}

fn commit(repo: &Repo) {
    let id = repo.commit(&WHO, TIME, "synthetic", &[]);
    repo.set_branch("main", id);
}

/// A repository that tracks `app.lock` although `*.lock` is ignored, with an
/// ignored file that is not tracked next to it.
fn tracked_but_ignored(root: &Path) -> Repo {
    let mut repo = Repo::init(root);
    repo.put(".gitignore", "*.lock\nbuild/\n");
    repo.put("src/main.py", "print(1)\n");
    repo.put("app/app.lock", "name: demo\n");
    repo.put("app/build/kept.py", "x = 1\n");
    commit(&repo);
    write(root, "app/other.lock", "name: local\n");
    write(root, "app/build/out.py", "y = 1\n");
    repo
}

#[test]
fn a_tracked_file_is_read_although_a_gitignore_matches_it() {
    let tmp = tempfile::tempdir().unwrap();
    tracked_but_ignored(tmp.path());
    for extra in [&[][..], &["--no-git"][..]] {
        let report = scan(tmp.path(), extra);
        assert_eq!(state(&report, "app/app.lock"), "counted_only");
        assert_eq!(state(&report, "app/build/kept.py"), "parsed");
        assert_eq!(state(&report, "app/other.lock"), "gitignored");
        assert_eq!(state(&report, "app/build/out.py"), "gitignored");
        assert_eq!(report["coverage"]["tracked_ignored_files"], 2);
        assert_eq!(report["coverage"]["skipped"], json!({"gitignored": 2}));
        assert_eq!(report["inventory"]["gitignored_files"], 2);
    }
}

#[test]
fn a_root_below_the_repository_uses_the_index_above_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(tmp.path());
    repo.put("app/.gitignore", "*.lock\n");
    repo.put("app/app.lock", "name: demo\n");
    commit(&repo);
    let report = scan(&tmp.path().join("app"), &[]);
    assert_eq!(state(&report, "app.lock"), "counted_only");
    assert_eq!(report["coverage"]["tracked_ignored_files"], 1);
    assert_eq!(report["coverage"]["git"]["status"], "no_repository");
}

#[test]
fn a_worktree_whose_git_is_a_file_uses_its_own_index() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("checkout");
    tracked_but_ignored(&root);
    let git_dir = tmp.path().join("elsewhere");
    fs::rename(root.join(".git"), &git_dir).unwrap();
    fs::write(root.join(".git"), "gitdir: ../elsewhere\n").unwrap();
    let report = scan(&root, &[]);
    assert_eq!(state(&report, "app/app.lock"), "counted_only");
}

#[test]
fn without_a_repository_or_a_readable_index_the_patterns_decide() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), ".gitignore", "*.lock\n");
    write(tmp.path(), "app.lock", "name: demo\n");
    let report = scan(tmp.path(), &[]);
    assert_eq!(state(&report, "app.lock"), "gitignored");
    assert_eq!(report["coverage"]["unreadable_indexes"], 0);

    let tmp = tempfile::tempdir().unwrap();
    tracked_but_ignored(tmp.path());
    write(tmp.path(), ".git/index", "not an index");
    write(tmp.path(), "clone/.git/HEAD", "ref: refs/heads/main\n");
    write(tmp.path(), "clone/a.py", "x = 1\n");
    let report = scan(tmp.path(), &[]);
    assert_eq!(state(&report, "app/app.lock"), "gitignored");
    // The clone may be a submodule: unknown, so it is read, not dropped.
    assert_eq!(state(&report, "clone/a.py"), "parsed");
    assert_eq!(report["coverage"]["unreadable_indexes"], 1);
    assert_eq!(report["coverage"]["nested_repositories"], 0);
}

#[test]
fn tracked_generated_and_vendored_files_keep_their_origin() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(tmp.path());
    repo.put(".gitignore", "vendor/\ngenerated/\n");
    repo.put("vendor/lib.py", "x = 1\n");
    repo.put("generated/api.py", "y = 1\n");
    commit(&repo);
    let report = scan(tmp.path(), &[]);
    assert_eq!(report["inventory"]["vendored"]["files"], 1);
    assert_eq!(report["inventory"]["generated"]["files"], 1);
    assert_eq!(report["inventory"]["kinds"], json!({}));
}

#[test]
fn an_untracked_clone_inside_the_repository_is_listed_and_not_read() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(tmp.path());
    repo.put("src/main.py", "print(1)\n");
    commit(&repo);
    let mut clone = Repo::init(&tmp.path().join("tools/clone"));
    clone.put("lib.py", "x = 1\n");
    clone.put("deep/Cargo.lock", "version = 3\n");
    clone.put("big.py", &"x = 1\n".repeat(4000));
    commit(&clone);
    // A clone inside the clone is not counted again.
    Repo::init(&tmp.path().join("tools/clone/inner")).put("a.py", "x = 1\n");
    // A `.git` file whose target is gone is still someone's checkout.
    write(tmp.path(), "moved/.git", "gitdir: /nonexistent/acme\n");
    write(tmp.path(), "moved/run", "#!/usr/bin/env python3\n");
    // A name that only starts like the clone's.
    write(tmp.path(), "tools/clone-notes.py", "x = 1\n");

    let (code, report) = scan_code(tmp.path(), &["--max-file-size", "10000"]);
    assert_eq!(code, 0, "a clone is not a gap");
    for id in [
        "tools/clone/lib.py",
        "tools/clone/deep/Cargo.lock",
        "tools/clone/big.py",
        "tools/clone/inner/a.py",
        "moved/run",
    ] {
        assert_eq!(state(&report, id), "nested_repository", "{id}");
    }
    assert_eq!(state(&report, "src/main.py"), "parsed");
    assert_eq!(state(&report, "tools/clone-notes.py"), "parsed");
    let coverage = &report["coverage"];
    assert_eq!(coverage["skipped"], json!({"nested_repository": 5}));
    assert_eq!(coverage["nested_repositories"], 2);
    assert_eq!(coverage["incomplete_first_party"], 0);
    assert_eq!(coverage["incomplete_by_extension"], json!({}));
    // The clone's lockfile is not a source the scan failed to use.
    assert_eq!(report["inventory"]["version_sources"], json!({}));
}

#[test]
fn nothing_in_a_clone_is_credited_to_the_repository() {
    // Everything an extractor counts by name or size, without reading it.
    const FILES: [&str; 14] = [
        "package-lock.json",
        "yarn.lock",
        "Cargo.lock",
        "lib/acme-core-1.2.3.jar",
        "bin/Acme.dll",
        "models/a.onnx",
        "models/b.safetensors",
        "models/c.pt",
        "models/D.mlpackage/manifest.json",
        "api/orders.wsdl",
        "api/Orders.asmx",
        "installer/setup.msi",
        "installer/app.war",
        "installer/app.ear",
    ];
    let binary = "\0".repeat(64);
    let sections = |report: &Value| {
        let mut report = report.clone();
        // The two sections that list every file, with its status.
        for listing in ["coverage", "inventory", "meta"] {
            report.as_object_mut().unwrap().remove(listing);
        }
        report
    };
    let build = |ignore: &str| {
        let tmp = tempfile::tempdir().unwrap();
        let mut repo = Repo::init(tmp.path());
        repo.put(".gitignore", ignore);
        repo.put("src/main.py", "print(1)\n");
        commit(&repo);
        tmp
    };
    for ignore in ["", "/tools/\n"] {
        let tmp = build(ignore);
        let before = sections(&scan(tmp.path(), &["--no-git"]));
        let mut clone = Repo::init(&tmp.path().join("tools/clone"));
        for path in FILES {
            clone.put(path, &binary);
        }
        commit(&clone);
        let report = scan(tmp.path(), &["--no-git"]);
        assert_eq!(report["coverage"]["files_total"], 2 + FILES.len());
        assert_eq!(sections(&report), before, "ignore: {ignore:?}");
    }

    // The same files in the repository itself are counted.
    let tmp = build("");
    for path in FILES {
        write(tmp.path(), path, &binary);
    }
    let report = scan(tmp.path(), &["--no-git"]);
    let summary = &report["dependencies"]["summary"];
    assert_eq!(
        summary["private_dependency_indicators"]["committed_jars"],
        1
    );
    assert_eq!(summary["lockfiles"]["cargo"], 1);
    assert_eq!(report["ecosystems"]["machine_learning"]["model_files"], 4);
    assert_eq!(
        report["touchpoints"]["web_services"]["wsdl_file"]["files"],
        1
    );
    assert_eq!(report["infra"]["deployment"]["war"], 1);
}

#[test]
fn an_ignored_clone_stays_gitignored_and_is_counted_apart() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(tmp.path());
    repo.put(".gitignore", "/cache/\n");
    repo.put("src/main.py", "print(1)\n");
    commit(&repo);
    Repo::init(&tmp.path().join("cache/pkg")).put("a.py", "x = 1\n");
    let report = scan(tmp.path(), &[]);
    assert_eq!(state(&report, "cache/pkg/a.py"), "gitignored");
    assert_eq!(report["coverage"]["nested_repositories"], 0);
    assert_eq!(report["coverage"]["ignored_nested_repositories"], 1);
}

#[test]
fn a_directory_the_repository_tracks_is_its_own_even_with_a_git_inside() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(tmp.path());
    repo.put("lib/a.py", "x = 1\n");
    commit(&repo);
    Repo::init(&tmp.path().join("lib"));
    write(tmp.path(), "lib/new.py", "y = 1\n");
    let report = scan(tmp.path(), &[]);
    assert_eq!(state(&report, "lib/a.py"), "parsed");
    assert_eq!(state(&report, "lib/new.py"), "parsed");
    assert_eq!(report["coverage"]["nested_repositories"], 0);
}

#[test]
fn a_plain_folder_of_repositories_scans_each_as_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    for name in ["one", "two"] {
        tracked_but_ignored(&tmp.path().join(name));
    }
    let clone = tmp.path().join("one/clone");
    Repo::init(&clone).put("a.py", "x = 1\n");
    let report = scan(tmp.path(), &[]);
    for name in ["one", "two"] {
        assert_eq!(state(&report, &format!("{name}/src/main.py")), "parsed");
        assert_eq!(
            state(&report, &format!("{name}/app/app.lock")),
            "counted_only"
        );
    }
    assert_eq!(state(&report, "one/clone/a.py"), "nested_repository");
    assert_eq!(report["coverage"]["nested_repositories"], 1);
}

#[test]
fn a_repository_that_tracks_nothing_makes_no_clone_foreign() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = Repo::init(tmp.path());
    repo.write_index();
    let mut inner = Repo::init(&tmp.path().join("service"));
    inner.put("a.py", "x = 1\n");
    commit(&inner);
    let report = scan(tmp.path(), &[]);
    assert_eq!(state(&report, "service/a.py"), "parsed");
    assert_eq!(report["coverage"]["nested_repositories"], 0);
}

#[test]
fn a_linked_worktree_inside_the_root_is_skipped_and_not_counted() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(tmp.path());
    repo.put("src/main.py", "print(1)\n");
    commit(&repo);
    let git_dir = tmp.path().join(".git/worktrees/copy");
    fs::create_dir_all(&git_dir).unwrap();
    fs::write(git_dir.join("commondir"), "../..\n").unwrap();
    write(
        tmp.path(),
        "copies/copy/.git",
        &format!("gitdir: {}\n", git_dir.display()),
    );
    write(tmp.path(), "copies/copy/src/main.py", "print(1)\n");
    let report = scan(tmp.path(), &[]);
    assert_eq!(
        state(&report, "copies/copy/src/main.py"),
        "nested_repository"
    );
    assert_eq!(report["coverage"]["nested_repositories"], 0);
}

#[test]
fn submodules_are_counted_and_their_checked_out_files_are_read() {
    let tmp = tempfile::tempdir().unwrap();
    let mut library = Repo::init(&tmp.path().join("libs/present"));
    library.put(".gitignore", "*.lock\n");
    library.put("lib.py", "x = 1\n");
    library.put("own.lock", "name: demo\n");
    let id = library.commit(&WHO, TIME, "synthetic", &[]);
    library.set_branch("main", id);

    let mut repo = Repo::init(tmp.path());
    repo.put("src/main.py", "print(1)\n");
    repo.put_submodule("libs/present", id);
    repo.put_submodule("libs/absent", id);
    commit(&repo);

    let report = scan(tmp.path(), &[]);
    assert_eq!(state(&report, "libs/present/lib.py"), "parsed");
    assert_eq!(state(&report, "libs/present/own.lock"), "counted_only");
    let coverage = &report["coverage"];
    assert_eq!(coverage["submodules"], 2);
    assert_eq!(coverage["submodules_missing"], 1);
    assert_eq!(coverage["nested_repositories"], 0);
}

#[test]
fn an_index_in_a_format_the_scan_does_not_know_is_unreadable() {
    let tmp = tempfile::tempdir().unwrap();
    support::sha256_repository(tmp.path());
    let report = scan(tmp.path(), &[]);
    assert_eq!(report["coverage"]["unreadable_indexes"], 1);
    assert_eq!(state(&report, "ignored.py"), "gitignored");
}

/// Submodules that lead back to their own repository. Without a memory of what
/// was read, six of them at sixteen levels are 6^16 indexes.
#[test]
#[cfg(unix)]
fn submodules_that_lead_in_a_circle_are_read_once() {
    let tmp = tempfile::tempdir().unwrap();
    let id = gix_hash::ObjectId::null(gix_hash::Kind::Sha1);
    let names = ["a", "b", "c", "d", "e", "f"];
    let mut repo = Repo::init(tmp.path());
    repo.put("src/main.py", "print(1)\n");
    for name in names {
        repo.put_submodule(name, id);
    }
    commit(&repo);

    // Links back to the repository itself.
    for name in names {
        fs::remove_dir(tmp.path().join(name)).unwrap();
        std::os::unix::fs::symlink(".", tmp.path().join(name)).unwrap();
    }
    for extra in [&[][..], &["--no-git"][..]] {
        let report = scan(tmp.path(), extra);
        assert_eq!(report["coverage"]["submodules"], 6);
        // A link is never followed: nothing under it is in the scan.
        assert_eq!(report["coverage"]["submodules_missing"], 6);
        assert_eq!(report["coverage"]["unreadable_indexes"], 0);
    }

    // The same with directories, each of which names the outer repository.
    for name in names {
        fs::remove_file(tmp.path().join(name)).unwrap();
        for inner in names {
            let git = format!("{name}/{inner}/.git");
            write(tmp.path(), &git, "gitdir: ../../.git\n");
        }
        write(tmp.path(), &format!("{name}/.git"), "gitdir: ../.git\n");
        write(tmp.path(), &format!("{name}/kept.py"), "x = 1\n");
    }
    let report = scan(tmp.path(), &[]);
    assert_eq!(report["coverage"]["submodules"], 6);
    assert_eq!(report["coverage"]["submodules_missing"], 0);
    assert_eq!(report["coverage"]["unreadable_indexes"], 6);
    assert_eq!(state(&report, "a/kept.py"), "parsed");
}

#[test]
fn submodules_too_deep_to_follow_are_said() {
    let tmp = tempfile::tempdir().unwrap();
    let id = gix_hash::ObjectId::null(gix_hash::Kind::Sha1);
    // The repository, and 17 submodules inside each other: one too many.
    for depth in 0..=17 {
        let mut repo = Repo::init(&tmp.path().join("s/".repeat(depth)));
        repo.put("a.py", "x = 1\n");
        if depth < 17 {
            repo.put_submodule("s", id);
        }
        repo.write_index();
    }
    let report = scan(tmp.path(), &["--no-git"]);
    assert_eq!(report["coverage"]["submodules"], 17);
    assert_eq!(report["coverage"]["submodules_missing"], 0);
    assert_eq!(report["coverage"]["unreadable_indexes"], 1);
}

#[test]
fn a_submodule_path_that_leaves_the_repository_is_not_followed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut outside = Repo::init(&tmp.path().join("outside"));
    outside.put_submodule("inner", gix_hash::ObjectId::null(gix_hash::Kind::Sha1));
    commit(&outside);
    let root = tmp.path().join("root");
    let mut repo = Repo::init(&root);
    repo.put("src/main.py", "print(1)\n");
    repo.gitlinks.insert(
        "../outside".to_string(),
        gix_hash::ObjectId::null(gix_hash::Kind::Sha1),
    );
    repo.write_index();
    let report = scan(&root, &[]);
    assert_eq!(report["coverage"]["submodules"], 1);
    assert_eq!(report["coverage"]["submodules_missing"], 1);
}

#[test]
fn a_large_binary_is_no_gap_and_large_text_is_named_by_extension() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "main.py", "print(1)\n");
    fs::write(tmp.path().join("model.onnx"), vec![0u8; 5000]).unwrap();
    let (code, report) = scan_code(tmp.path(), &["--max-file-size", "4000"]);
    assert_eq!(code, 0);
    assert_eq!(state(&report, "model.onnx"), "binary");

    write(tmp.path(), "a/huge.sql", &"select 1;\n".repeat(500));
    write(tmp.path(), "b/huge.sql", &"select 2;\n".repeat(500));
    write(tmp.path(), "huge.acmebilling", &"row\n".repeat(2000));
    write(tmp.path(), "vendor/huge.py", &"x = 1\n".repeat(1000));
    let (code, report) = scan_code(tmp.path(), &["--max-file-size", "4000"]);
    assert_eq!(code, 3);
    assert_eq!(state(&report, "a/huge.sql"), "oversized");
    let coverage = &report["coverage"];
    assert_eq!(coverage["incomplete_first_party"], 3);
    assert_eq!(
        coverage["incomplete_by_extension"],
        json!({"<other>": 1, "sql": 2})
    );
}

/// A build output that git ignores is not in the repository. It says nothing
/// about what the project ships or serves. The same file, tracked, does.
#[test]
fn an_ignored_binary_or_service_file_is_not_a_committed_one() {
    const FILES: [&str; 5] = [
        "lib/demo-1.0.0.jar",
        "lib/Demo.dll",
        "dist/demo.msi",
        "api/demo.wsdl",
        "api/demo.asmx",
    ];
    let facts = |ignore: &str| {
        let tmp = tempfile::tempdir().unwrap();
        let mut repo = Repo::init(tmp.path());
        repo.put(".gitignore", ignore);
        repo.put("src/main.py", "print(1)\n");
        if ignore.is_empty() {
            for file in FILES {
                repo.put(file, "\0\0\0");
            }
        }
        commit(&repo);
        for file in FILES {
            write(tmp.path(), file, "\0\0\0");
        }
        let report = scan(tmp.path(), &[]);
        let indicators = &report["dependencies"]["summary"]["private_dependency_indicators"];
        (
            indicators["committed_jars"].as_u64().unwrap(),
            indicators["committed_dlls"].as_u64().unwrap(),
            report["touchpoints"]["web_services"]
                .as_object()
                .unwrap()
                .len(),
            report["infra"]["deployment"]
                .to_string()
                .contains("installer"),
        )
    };
    assert_eq!(facts(""), (1, 1, 2, true));
    assert_eq!(facts("lib/\ndist/\napi/\n"), (0, 0, 0, false));
}
