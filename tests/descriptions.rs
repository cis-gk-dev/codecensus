//! Claims that the schema descriptions and `docs/automation.md` make, pinned
//! against scans of small trees. Each test names the description it backs, so
//! a change in behaviour fails here before the wording goes stale.

mod support;

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::{json, Value};

use support::{Repo, Who};

fn put(root: &Path, path: &str, content: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn scan_roots(roots: &[&Path]) -> Value {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .args(roots)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "descriptions"])
        .args(["--privacy", "plain", "--confirm-plain"])
        .assert()
        .success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// Scans a tree built from `(path, content)` pairs.
fn scan_tree(files: &[(&str, &str)]) -> Value {
    let tree = tempfile::tempdir().unwrap();
    for (path, content) in files {
        put(tree.path(), path, content);
    }
    scan_roots(&[tree.path()])
}

fn minified() -> String {
    "var a=1;".repeat(400)
}

/// docs/automation.md, `skipped`: generated and vendored files are skipped
/// when minified, like any other file.
#[test]
fn minified_vendored_and_generated_files_are_skipped() {
    let min = minified();
    let report = scan_tree(&[
        ("main.py", "print(1)\n"),
        ("node_modules/lib/lib.min.js", &min),
        ("gen/app.generated.js", &min),
    ]);
    assert_eq!(report["coverage"]["skipped"], json!({"minified": 2}));
    assert_eq!(
        report["inventory"]["origins"],
        json!({"first_party": 1, "generated": 1, "vendored": 1})
    );
}

/// `SkipReason::Gitignored`: a file that a `.gitignore` matches is listed but
/// not read, whatever its origin. A committed vendored file is still read.
#[test]
fn gitignored_files_are_listed_but_not_read() {
    let report = scan_tree(&[
        (".gitignore", "node_modules/\nlocal.py\n"),
        ("main.py", "print(1)\n"),
        ("local.py", "print(2)\n"),
        ("node_modules/lib/index.js", "module.exports = 1;\n"),
        ("vendor/lib.js", "var a = 1;\n"),
    ]);
    assert_eq!(report["coverage"]["skipped"], json!({"gitignored": 2}));
    assert_eq!(report["inventory"]["origins"]["vendored"], 2);
    assert_eq!(report["inventory"]["gitignored_files"], 2);
    assert_eq!(report["tokens"]["vendored"]["files"], 1);
    assert_eq!(report["inventory"]["totals"]["files"], 1);
    assert_eq!(report["tokens"]["totals"]["files"], 2);
}

/// `SkipReason::Gitignored` also covers the root repository's
/// `.git/info/exclude`, where Claude Code lists its worktree copies.
#[test]
fn files_excluded_in_git_info_exclude_are_not_read() {
    let report = scan_tree(&[
        (".git/info/exclude", ".claude/worktrees/\n"),
        ("main.py", "print(1)\n"),
        (".claude/worktrees/copy/main.py", "print(1)\n"),
    ]);
    assert_eq!(report["coverage"]["skipped"], json!({"gitignored": 1}));
    assert_eq!(report["inventory"]["totals"]["files"], 1);
}

/// `Inventory.totals`: a minified first-party file is skipped and not in the
/// totals.
#[test]
fn a_minified_first_party_file_is_not_in_the_totals() {
    let report = scan_tree(&[("a.py", "print(1)\n"), ("app.js", &minified())]);
    assert_eq!(report["inventory"]["totals"]["files"], 1);
    assert_eq!(report["coverage"]["skipped"]["minified"], 1);
}

/// `Coverage.files_total`: a root passed twice counts its files twice.
#[test]
fn a_root_passed_twice_counts_its_files_twice() {
    let tree = tempfile::tempdir().unwrap();
    put(tree.path(), "c.py", "print(1)\n");
    let report = scan_roots(&[tree.path(), tree.path()]);
    assert_eq!(report["coverage"]["files_total"], 2);
}

/// `PhpSuperglobal`: writes count as uses.
#[test]
fn superglobal_writes_count() {
    let report = scan_tree(&[("a.php", "<?php\n$_SESSION['x'] = 1;\n$_SESSION['y'] = 2;\n")]);
    assert_eq!(
        report["ecosystems"]["php"]["superglobals"],
        json!({"session": 2})
    );
}

/// `Tests`: only first-party `package.json` files are read.
#[test]
fn a_package_json_under_node_modules_is_not_read() {
    let report = scan_tree(&[
        ("package.json", "{}"),
        (
            "node_modules/foo/package.json",
            r#"{"dependencies":{"vitest":"1","sinon":"1","playwright":"1","cypress":"1"}}"#,
        ),
    ]);
    let tests = &report["tests"];
    assert_eq!(tests["frameworks"], json!({}));
    assert_eq!(tests["mocking"], json!({}));
    assert_eq!(tests["e2e"], json!({}));
}

/// `Tests.frameworks`: a `jest.` call in a test file is evidence.
#[test]
fn a_jest_call_is_framework_evidence() {
    let report = scan_tree(&[("a.test.js", "jest.fn();\n")]);
    assert_eq!(report["tests"]["frameworks"]["jest"]["files"], 1);
}

/// `Tests.test_functions`: a title-only JS `it` is not a test function.
#[test]
fn a_title_only_it_is_not_counted() {
    let report = scan_tree(&[("a.test.js", "it('pending');\n")]);
    assert_eq!(report["tests"]["test_files"], 1);
    assert_eq!(report["tests"]["test_functions"], 0);
}

/// `Touchpoints.databases`: `other` when the vendor cannot be told, and
/// `other_jdbc` for a JDBC URL the vendor table does not map.
#[test]
fn database_kinds_for_an_untold_vendor() {
    let report = scan_tree(&[("a.php", "<?php\n$db = new PDO($dsn);\n")]);
    assert_eq!(
        report["touchpoints"]["databases"],
        json!({"other": {"files": 1, "evidence": 1}})
    );
    let report = scan_tree(&[(
        "A.java",
        "class A { String u = \"jdbc:odbc:legacydsn\"; }\n",
    )]);
    assert_eq!(
        report["touchpoints"]["databases"],
        json!({"other_jdbc": {"files": 1, "evidence": 1}})
    );
}

/// `Touchpoints`: a `class` attribute in XML configuration is evidence.
#[test]
fn an_xml_class_attribute_is_touchpoint_evidence() {
    let report = scan_tree(&[(
        "beans.xml",
        "<beans><bean class=\"org.springframework.web.client.RestTemplate\"/></beans>\n",
    )]);
    assert_eq!(
        report["touchpoints"]["http_clients"],
        json!({"spring_rest_template": {"files": 1, "evidence": 1}})
    );
}

/// `Infra.compose_services`: a flow-style service is not counted.
#[test]
fn a_flow_style_compose_service_is_not_counted() {
    let report = scan_tree(&[(
        "docker-compose.yml",
        "services:\n  web: {image: nginx}\n  db:\n    image: postgres\n",
    )]);
    assert_eq!(report["infra"]["compose_services"], 1);
}

/// `CiSystem`: `.github` and `workflows` can be anywhere in the path.
#[test]
fn a_github_workflow_is_told_by_its_directory_names() {
    let report = scan_tree(&[("workflows/.github/d.yml", "on: push\n")]);
    assert_eq!(report["infra"]["ci"], json!({"github_actions": 1}));
}

/// `SqlFacts.ddl`: a MySQL executable comment is read as code.
#[test]
fn a_mysql_executable_comment_is_read_as_code() {
    let report = scan_tree(&[(
        "a.sql",
        "/*! CREATE TABLE hidden(a int) */;\n-- CREATE TABLE c(a int);\n",
    )]);
    assert_eq!(
        report["invisible_logic"]["sql"]["ddl"],
        json!({"create_table": 1})
    );
}

/// `Clones.files`: a file shorter than one window still has a record.
#[test]
fn a_file_shorter_than_a_window_has_a_clone_record() {
    let report = scan_tree(&[("Tiny.java", "class Tiny { int a; }\n")]);
    let ids: Vec<&str> = report["clones"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["Tiny.java"]);
}

/// `Scope`: a .NET package reference with `PrivateAssets="all"` is `dev`, and
/// a Gradle `platform(...)` is `import`.
#[test]
fn dotnet_private_assets_and_gradle_platform_scopes() {
    let report = scan_tree(&[(
        "Baz.csproj",
        "<Project Sdk=\"Microsoft.NET.Sdk\"><ItemGroup><PackageReference Include=\"StyleCop.Analyzers\" Version=\"1.1.118\" PrivateAssets=\"all\"/></ItemGroup></Project>\n",
    )]);
    assert_eq!(report["dependencies"]["dependencies"][0]["scope"], "dev");
    let report = scan_tree(&[(
        "build.gradle",
        "dependencies { implementation platform('org.springframework.boot:spring-boot-dependencies:3.2.0') }\n",
    )]);
    let scopes: Vec<&Value> = report["dependencies"]["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|dependency| dependency["role"] == "bom")
        .map(|dependency| &dependency["scope"])
        .collect();
    assert_eq!(scopes, [&json!("import")]);
}

/// `Authors.count`: the email with ASCII letters lowercased, or the name
/// when the email is empty.
#[test]
fn authors_are_told_by_lowercased_email_or_by_name() {
    let tmp = tempfile::tempdir().unwrap();
    let mut repo = Repo::init(tmp.path());
    let authors = [
        Who {
            name: "A",
            email: "MiXeD@Example.com",
        },
        Who {
            name: "B",
            email: "mixed@example.com",
        },
        Who {
            name: "Alice",
            email: "",
        },
        Who {
            name: "Bob",
            email: "",
        },
        Who {
            name: "C",
            email: "\u{d6}@example.com",
        },
        Who {
            name: "D",
            email: "\u{f6}@example.com",
        },
    ];
    let mut parents = Vec::new();
    for (index, who) in authors.iter().enumerate() {
        repo.put("a.txt", &format!("{index}\n"));
        let id = repo.commit(who, 1_700_000_000 + index as i64, "change", &parents);
        parents = vec![id];
    }
    repo.set_branch("main", parents[0]);
    let report = scan_roots(&[tmp.path()]);
    // The two mixed-case ASCII emails are one author; the empty emails fall
    // back to two names; the non-ASCII letters differ only in case and stay two.
    assert_eq!(report["git"]["authors"]["count"], 5);
}

/// `DeploymentKind::War` and `Ear`: a Gradle build that applies the `war` or
/// `ear` plugin, in a `plugins` block on one line or many, in Groovy or the
/// Kotlin DSL, or with `apply plugin:`. A plugin declared `apply false` is not
/// applied to that build and does not count.
#[test]
fn gradle_war_and_ear_plugins_are_read_in_every_block_form() {
    let deployment = |path: &str, text: &str| {
        let report = scan_tree(&[(path, text)]);
        report["infra"]["deployment"].clone()
    };
    let war = json!({ "war": 1 });
    let ear = json!({ "ear": 1 });
    for (path, text, expected) in [
        ("app.war", "PK\u{3}\u{4}\0\0\0\0", &war),
        (
            "pom.xml",
            "<project><packaging>ear</packaging></project>\n",
            &ear,
        ),
        ("build.gradle", "plugins { id 'war' }\n", &war),
        ("build.gradle", "plugins { id 'java'; id 'war' }\n", &war),
        ("build.gradle", "plugins {\n    id 'war'\n}\n", &war),
        ("build.gradle", "plugins { id 'ear' }\n", &ear),
        ("build.gradle", "apply plugin: 'war'\n", &war),
        (
            "build.gradle",
            "plugins { id 'war' }\napply plugin: 'war'\n",
            &war,
        ),
        (
            "build.gradle",
            "subprojects { apply plugin: 'ear' }\n",
            &ear,
        ),
        ("build.gradle.kts", "plugins { id(\"war\") }\n", &war),
        ("build.gradle.kts", "plugins { war }\n", &war),
        ("build.gradle.kts", "plugins {\n    `war`\n}\n", &war),
        ("build.gradle.kts", "plugins { id(\"ear\") }\n", &ear),
        ("build.gradle.kts", "apply(plugin = \"war\")\n", &war),
        (
            "build.gradle.kts",
            "plugins { id(\"war\") version \"1.0\" }\n",
            &war,
        ),
    ] {
        assert_eq!(&deployment(path, text), expected, "{path}: {text}");
    }
    for (path, text) in [
        (
            "build.gradle",
            "plugins { id 'war' version '1.0' apply false }\n",
        ),
        ("build.gradle.kts", "plugins { id(\"war\") apply false }\n"),
        ("build.gradle", "// plugins { id 'war' }\n"),
        ("build.gradle", "plugins { id 'java' }\n"),
    ] {
        let found = deployment(path, text);
        assert!(found.get("war").is_none(), "{path}: {text} gave {found}");
    }
}

/// `Artifact.coordinate` for a DLL: a catalog id matched ignoring case is a
/// `public` coordinate in the catalog's spelling; any other name is
/// `not_public` in `plain`, `None` in `hashed`, and not listed in `aggregate`.
#[test]
fn dll_coordinates_by_privacy_level() {
    let tree = tempfile::tempdir().unwrap();
    put(tree.path(), "lib/newtonsoft.json.dll", "MZ\0\0\0\0");
    put(tree.path(), "lib/Acme.Billing.Internal.dll", "MZ\0\0\0\0");
    let coordinates = |privacy: &[&str]| -> Vec<Value> {
        let out = tempfile::tempdir().unwrap();
        Command::cargo_bin("codecensus")
            .unwrap()
            .arg("scan")
            .arg(tree.path())
            .arg("--out")
            .arg(out.path())
            .args(["--fixed-salt", "descriptions"])
            .args(privacy)
            .assert()
            .success();
        let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
        let report: Value = serde_json::from_slice(&bytes).unwrap();
        let mut found: Vec<Value> = report["dependencies"]["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|artifact| artifact["coordinate"].clone())
            .collect();
        found.sort_by_key(Value::to_string);
        found
    };
    let public = json!({ "system": "nuget", "visibility": "public", "name": "Newtonsoft.Json" });
    assert_eq!(
        coordinates(&["--privacy", "plain", "--confirm-plain"]),
        [
            json!({ "system": "nuget", "visibility": "not_public", "name": "Acme.Billing.Internal" }),
            public.clone(),
        ]
    );
    assert_eq!(
        coordinates(&["--privacy", "hashed"]),
        [Value::Null, public.clone()]
    );
    assert_eq!(coordinates(&["--privacy", "aggregate"]), [public]);
}
