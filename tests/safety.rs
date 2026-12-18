//! Safety guarantees at the CLI seam (spec #1, "Hard safety guarantees").
//!
//! A client security reviewer can read these tests as the proof that a scan
//! never modifies the scanned tree, never runs repository content, never
//! follows symlinks out of the scan root, and writes only to `--out`.
//! Every fixture is built at test time, so nothing depends on git file modes.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use assert_cmd::Command;
use serde_json::Value;

fn scan(root: &Path, out: &Path) -> Value {
    scan_from(None, root, out)
}

/// Runs the scan with `cwd` as the working directory when given.
fn scan_from(cwd: Option<&Path>, root: &Path, out: &Path) -> Value {
    let mut command = Command::cargo_bin("codecensus").expect("binary builds");
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    command
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out)
        .args(["--fixed-salt", "s", "--fixed-clock", "2026-01-01T00:00:00Z"])
        .assert()
        .success();
    let text = fs::read_to_string(out.join("codecensus-report.json")).expect("report written");
    serde_json::from_str(&text).unwrap()
}

/// What a scan must not change: every entry's kind, content and mtime, and
/// the mtime of the directory itself (the empty path).
#[derive(Debug, PartialEq)]
enum Entry {
    Dir(SystemTime),
    File(Vec<u8>, SystemTime),
    Link(PathBuf),
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Entry> {
    fn walk(dir: &Path, root: &Path, into: &mut BTreeMap<PathBuf, Entry>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(root).unwrap().to_path_buf();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                into.insert(rel, Entry::Link(fs::read_link(&path).unwrap()));
            } else if meta.is_dir() {
                into.insert(rel, Entry::Dir(meta.modified().unwrap()));
                walk(&path, root, into);
            } else {
                let bytes = fs::read(&path).unwrap();
                into.insert(rel, Entry::File(bytes, meta.modified().unwrap()));
            }
        }
    }
    let mut map = BTreeMap::new();
    let own = fs::symlink_metadata(root).unwrap().modified().unwrap();
    map.insert(PathBuf::new(), Entry::Dir(own));
    walk(root, root, &mut map);
    map
}

/// The same listing without the directory's own entry, for a directory that
/// is expected to gain a child (the parent of `--out`, or a root holding it).
fn children_only(mut map: BTreeMap<PathBuf, Entry>) -> BTreeMap<PathBuf, Entry> {
    map.remove(Path::new(""));
    map
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn scan_leaves_the_fixture_tree_untouched() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("tree");
    copy_dir(&fixtures_dir(), &root);
    // Hidden files and a file with no extension are scanned too.
    write(&root.join(".hidden/x.js"), "var a = 1;\n");
    write(&root.join("README"), "plain\n");

    let before = snapshot(&root);
    assert!(before.len() > 5, "fixture should not be trivial");
    scan(&root, &work.path().join("out"));
    assert_eq!(before, snapshot(&root));
}

/// Files that would create `marker` if anything executed them. Scripts get
/// the executable bit here, not from git.
fn plant_executables(root: &Path, marker: &Path) {
    let m = marker.display().to_string();
    let sh = format!("#!/bin/sh\ntouch '{m}'\n");
    let bat = format!("@echo off\r\ntype nul > \"{m}\"\r\n");
    // Inside a JSON string the path must be escaped: a Windows path has `\`.
    let quoted = serde_json::to_string(&m).unwrap();
    let j = &quoted[1..quoted.len() - 1];
    for name in ["gradlew", "mvnw", "configure", "build.sh", "run"] {
        write(&root.join(name), &sh);
        make_executable(&root.join(name));
    }
    for name in ["gradlew.bat", "mvnw.cmd", "build.bat", "build.cmd"] {
        write(&root.join(name), &bat);
        make_executable(&root.join(name));
    }
    write(
        &root.join("package.json"),
        &format!(
            r#"{{"name":"x","scripts":{{"preinstall":"touch '{j}'","postinstall":"touch '{j}'","test":"touch '{j}'"}}}}"#
        ),
    );
    write(
        &root.join("composer.json"),
        &format!(
            r#"{{"name":"a/b","scripts":{{"post-install-cmd":"touch '{j}'","post-autoload-dump":["touch '{j}'"]}}}}"#
        ),
    );
    write(
        &root.join("Makefile"),
        &format!(".PHONY: all\nall:\n\ttouch '{m}'\n"),
    );
    write(
        &root.join("pom.xml"),
        &format!(
            "<project><build><plugins><plugin><artifactId>exec-maven-plugin</artifactId><configuration><executable>touch</executable><arguments><argument>{m}</argument></arguments></configuration></plugin></plugins></build></project>\n"
        ),
    );
    write(
        &root.join("build.gradle"),
        &format!("task x {{ doLast {{ new File('{m}').text = 'x' }} }}\nx.execute()\n"),
    );
    write(
        &root.join("evil.php"),
        &format!("<?php file_put_contents('{m}', 'x');\n"),
    );
    write(
        &root.join("evil.js"),
        &format!("require('fs').writeFileSync('{m}', 'x');\n"),
    );
    write(
        &root.join("evil.py"),
        &format!("open('{m}', 'w').write('x')\n"),
    );
}

#[test]
fn scan_never_executes_repository_content() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("tree");
    let marker = work.path().join("EXECUTED_MARKER");
    plant_executables(&root, &marker);
    assert!(!marker.exists());

    let report = scan(&root, &work.path().join("out"));

    assert!(!marker.exists(), "repository content was executed");
    // The planted files were really read, so the test is not vacuous.
    assert!(report["inventory"]["totals"]["files"].as_u64().unwrap() >= 10);
}

/// `tree/escape` points at `outside/`, which holds code a scan must not see.
/// Returns `None` when this platform refuses to create symlinks.
fn plant_escaping_links(root: &Path, outside: &Path) -> Option<()> {
    write(&outside.join("secret.py"), "x = 1\ny = 2\nz = 3\n");
    write(&outside.join("nested/more.rb"), "puts 1\n");
    write(&root.join("kept.js"), "var a = 1;\n");

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(outside, root.join("escape-dir")).ok()?;
        symlink(outside.join("secret.py"), root.join("escape-file.py")).ok()?;
        // A relative link that climbs out of the root.
        symlink("../outside", root.join("escape-relative")).ok()?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        symlink_dir(outside, root.join("escape-dir")).ok()?;
        symlink_file(outside.join("secret.py"), root.join("escape-file.py")).ok()?;
        symlink_dir("..\\outside", root.join("escape-relative")).ok()?;
    }
    Some(())
}

#[test]
fn scan_does_not_follow_symlinks_out_of_the_root() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("tree");
    let outside = work.path().join("outside");
    fs::create_dir_all(&root).unwrap();
    if plant_escaping_links(&root, &outside).is_none() {
        eprintln!("skipped: symlinks cannot be created here");
        return;
    }

    let report = scan(&root, &work.path().join("out"));

    let languages = report["inventory"]["languages"].as_object().unwrap();
    assert!(languages.contains_key("JavaScript"), "{languages:?}");
    for leaked in ["Python", "Ruby"] {
        assert!(
            !languages.contains_key(leaked),
            "followed a symlink out of the root: {languages:?}"
        );
    }
    assert_eq!(report["inventory"]["totals"]["files"], 1);
}

#[test]
fn scan_writes_only_inside_the_output_directory() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("tree");
    let sibling = work.path().join("sibling");
    let cwd = work.path().join("cwd");
    copy_dir(&fixtures_dir(), &root);
    write(&sibling.join("other.java"), "class Other {}\n");
    write(&cwd.join("decoy.txt"), "the working directory\n");
    write(&work.path().join("stray.txt"), "next to the tree\n");
    let out = work.path().join("out/nested");

    // Everything under the temp parent: the tree, its sibling, the working
    // directory, and the directory entries themselves (including the mtime of
    // each directory the scan opens).
    let before = children_only(snapshot(work.path()));
    scan_from(Some(&cwd), &root, &out);
    let after = children_only(snapshot(work.path()));

    for (path, entry) in &before {
        assert_eq!(after.get(path), Some(entry), "{} changed", path.display());
    }
    let added: Vec<_> = after.keys().filter(|p| !before.contains_key(*p)).collect();
    assert_eq!(
        added,
        [
            Path::new("out"),
            &Path::new("out").join("nested"),
            &Path::new("out")
                .join("nested")
                .join("codecensus-report.html"),
            &Path::new("out")
                .join("nested")
                .join("codecensus-report.json"),
        ]
    );
}

#[test]
fn output_directory_inside_the_scan_root_changes_only_that_directory() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("tree");
    copy_dir(&fixtures_dir(), &root);
    // The root's own mtime changes when `report-out` appears in it; children must not.
    let before = children_only(snapshot(&root));

    let outside = scan(&root, &work.path().join("elsewhere"));
    let inside = scan(&root, &root.join("report-out"));

    let after = children_only(snapshot(&root));
    for (path, entry) in &before {
        assert_eq!(after.get(path), Some(entry), "{} changed", path.display());
    }
    let added: Vec<_> = after.keys().filter(|p| !before.contains_key(*p)).collect();
    assert!(
        added.iter().all(|p| p.starts_with("report-out")),
        "wrote outside --out: {added:?}"
    );
    // Neither scan saw a report yet, so both agree.
    assert_eq!(inside["inventory"], outside["inventory"]);
}
