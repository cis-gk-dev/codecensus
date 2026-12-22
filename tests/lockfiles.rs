//! What a report says of the packages a lockfile pins: which are direct, which
//! only development needs, where they come from, why one is not named, and what
//! became of a lockfile that gave none.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::{json, Value};

fn scan(root: &Path, privacy: &str) -> (String, Value) {
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "lockfiles", "--no-git"])
        .args(["--privacy", privacy]);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    // A lockfile over the size limit makes the scan partial (exit code 3).
    let code = command.output().unwrap().status.code();
    assert!(matches!(code, Some(0 | 3)), "{code:?}");
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_str(&text).unwrap();
    (text, json)
}

fn tree(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    dir
}

/// `name@version` of every locked package, with `direct`, `dev` and `source`.
fn locked(files: &[(&str, &str)]) -> Vec<(String, bool, Option<bool>, String)> {
    let report = scan(tree(files).path(), "plain").1;
    let mut rows: Vec<_> = report["dependencies"]["locked_packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let purl = p["purl"].as_str().unwrap();
            let (_, name) = purl.split_once('/').unwrap();
            (
                format!("{name}@{}", p["version"].as_str().unwrap()),
                p["direct"].as_bool().unwrap(),
                p["dev"].as_bool(),
                p["source"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    rows.sort();
    rows
}

type Row<'a> = (&'a str, bool, Option<bool>, &'a str);

fn assert_locked(files: &[(&str, &str)], expected: &[Row]) {
    let found = locked(files);
    let found: Vec<Row> = found
        .iter()
        .map(|(name, direct, dev, source)| (name.as_str(), *direct, *dev, source.as_str()))
        .collect();
    assert_eq!(found, expected);
}

const SHIPPED: Option<bool> = Some(false);
const DEV: Option<bool> = Some(true);

#[test]
fn npm_marks_the_version_a_project_resolves_to_and_reads_the_real_name_of_an_alias() {
    let lock = json!({
        "lockfileVersion": 3,
        "packages": {
            "": {
                "workspaces": ["packages/*"],
                "dependencies": { "zod": "^4", "old-zod": "npm:zod@^3" },
                "devDependencies": { "tool": "^1" },
            },
            "packages/web": { "version": "1.0.0", "dependencies": { "zod": "^2" } },
            "node_modules/web": { "resolved": "packages/web", "link": true },
            "node_modules/zod": registry("4.0.1"),
            "node_modules/old-zod": merged(registry("3.1.0"), json!({ "name": "zod" })),
            "packages/web/node_modules/zod": registry("2.0.0"),
            "node_modules/tool": merged(registry("1.0.0"), json!({ "dev": true })),
            "node_modules/tool/node_modules/zod": merged(registry("1.0.0"), json!({ "dev": true })),
            "node_modules/bundled": { "version": "1.0.0", "inBundle": true },
            "node_modules/forked": {
                "version": "1.0.0",
                "resolved": "git+ssh://git@github.com/acme/forked.git#abc",
            },
            "node_modules/mirrored": {
                "version": "1.0.0",
                "resolved": "https://npm.acme.test/mirrored/-/mirrored-1.0.0.tgz",
            },
        },
    });
    assert_locked(
        &[
            (
                "package.json",
                r#"{"name":"app","workspaces":["packages/*"],"dependencies":{"zod":"^4"}}"#,
            ),
            ("package-lock.json", &lock.to_string()),
        ],
        &[
            ("bundled@1.0.0", false, SHIPPED, ""),
            ("forked@1.0.0", false, SHIPPED, "git"),
            ("mirrored@1.0.0", false, SHIPPED, "other_registry"),
            ("packages/web@1.0.0", false, None, "local"),
            ("tool@1.0.0", true, DEV, ""),
            ("zod@1.0.0", false, DEV, ""),
            ("zod@2.0.0", true, SHIPPED, ""),
            ("zod@3.1.0", true, SHIPPED, ""),
            ("zod@4.0.1", true, SHIPPED, ""),
        ],
    );
}

#[test]
fn an_npm_lockfile_without_the_project_dependencies_leaves_direct_to_the_manifest() {
    let lock = json!({
        "lockfileVersion": 3,
        "packages": {
            "": { "name": "app" },
            "node_modules/react": registry("18.0.0"),
            "node_modules/react/node_modules/react": registry("17.0.0"),
            "node_modules/scheduler": registry("0.23.0"),
        },
    });
    assert_locked(
        &[
            (
                "package.json",
                r#"{"name":"app","dependencies":{"react":"^18"}}"#,
            ),
            ("package-lock.json", &lock.to_string()),
        ],
        &[
            ("react@17.0.0", false, SHIPPED, ""),
            ("react@18.0.0", true, SHIPPED, ""),
            ("scheduler@0.23.0", false, SHIPPED, ""),
        ],
    );
}

fn registry(version: &str) -> Value {
    json!({ "version": version, "resolved": "https://registry.npmjs.org/x/-/x-1.tgz" })
}

fn merged(mut base: Value, extra: Value) -> Value {
    for (key, value) in extra.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

#[test]
fn pnpm_9_takes_direct_from_the_importers_and_follows_snapshots_for_dev() {
    let lock = "lockfileVersion: '9.0'

importers:

  .:
    dependencies:
      react-dom:
        specifier: ^19.0.0
        version: 19.0.0(react@19.0.0)
      shared:
        specifier: workspace:*
        version: link:packages/shared
      wide:
        specifier: npm:string-width@^4
        version: string-width@4.2.3
    devDependencies:
      '@types/node':
        specifier: ^20
        version: 20.19.43

  packages/shared:
    dependencies:
      forked:
        specifier: github:acme/forked
        version: https://codeload.github.com/acme/forked/tar.gz/abc

packages:

  '@types/node@18.19.130':
    resolution: {integrity: sha512-a}

  '@types/node@20.19.43':
    resolution: {integrity: sha512-b}

  forked@https://codeload.github.com/acme/forked/tar.gz/abc:
    resolution: {tarball: https://codeload.github.com/acme/forked/tar.gz/abc}
    version: 1.2.3

  react-dom@19.0.0:
    resolution: {integrity: sha512-c}
    peerDependencies:
      react: ^19.0.0

  react@19.0.0:
    resolution: {integrity: sha512-d}

  string-width@4.2.3:
    resolution: {integrity: sha512-e}

  undici@5.0.0:
    resolution: {integrity: sha512-f}

snapshots:

  '@types/node@18.19.130':
    dependencies:
      undici: 5.0.0

  '@types/node@20.19.43': {}

  forked@https://codeload.github.com/acme/forked/tar.gz/abc:
    dependencies:
      '@types/node': 18.19.130

  react-dom@19.0.0(react@19.0.0):
    dependencies:
      react: 19.0.0

  react@19.0.0: {}

  string-width@4.2.3: {}

  undici@5.0.0: {}
";
    let manifest = r#"{"name":"app","devDependencies":{"@types/node":"^20"}}"#;
    assert_locked(
        &[("package.json", manifest), ("pnpm-lock.yaml", lock)],
        &[
            ("@types/node@18.19.130", false, SHIPPED, ""),
            ("@types/node@20.19.43", true, DEV, ""),
            ("forked@1.2.3", true, SHIPPED, "git"),
            ("react-dom@19.0.0", true, SHIPPED, ""),
            ("react@19.0.0", false, SHIPPED, ""),
            ("string-width@4.2.3", true, SHIPPED, ""),
            ("undici@5.0.0", false, SHIPPED, ""),
        ],
    );
}

#[test]
fn pnpm_before_6_writes_keys_with_slashes_and_states_dev() {
    let lock = "lockfileVersion: 5.4

specifiers:
  '@babel/core': ^7.0.0
  react: ^18.0.0

dependencies:
  react: 18.0.0

devDependencies:
  '@babel/core': 7.1.0_react@18.0.0

packages:

  /@babel/core/7.1.0_react@18.0.0:
    resolution: {integrity: sha512-a}
    dev: true

  /@babel/core/6.0.0:
    resolution: {integrity: sha512-b}
    dev: false

  /react/18.0.0:
    resolution: {integrity: sha512-c}
    dev: false
";
    assert_locked(
        &[("package.json", "{}"), ("pnpm-lock.yaml", lock)],
        &[
            ("@babel/core@6.0.0", false, SHIPPED, ""),
            ("@babel/core@7.1.0", true, DEV, ""),
            ("react@18.0.0", true, SHIPPED, ""),
        ],
    );
}

#[test]
fn yarn_entries_are_matched_to_the_manifests_by_range() {
    let manifest = r#"{"name":"app","dependencies":{"debug":"^4.0.0","wide":"npm:string-width@^4.0.0"},"devDependencies":{"mocha":"^10.0.0"}}"#;
    let classic = "# yarn lockfile v1


debug@^2.0.0:
  version \"2.6.9\"
  resolved \"https://registry.yarnpkg.com/debug/-/debug-2.6.9.tgz#a\"

debug@^4.0.0, debug@^4.1.0:
  version \"4.3.4\"
  resolved \"https://registry.yarnpkg.com/debug/-/debug-4.3.4.tgz#b\"
  dependencies:
    ms \"2.1.2\"

mocha@^10.0.0:
  version \"10.0.0\"
  resolved \"https://registry.yarnpkg.com/mocha/-/mocha-10.0.0.tgz#c\"
  dependencies:
    debug \"^2.0.0\"
    ms \"2.1.2\"

ms@2.1.2:
  version \"2.1.2\"
  resolved \"https://registry.yarnpkg.com/ms/-/ms-2.1.2.tgz#d\"

\"wide@npm:string-width@^4.0.0\":
  version \"4.2.3\"
  resolved \"https://registry.yarnpkg.com/string-width/-/string-width-4.2.3.tgz#e\"
";
    let expected: &[Row] = &[
        ("debug@2.6.9", false, DEV, ""),
        ("debug@4.3.4", true, SHIPPED, ""),
        ("mocha@10.0.0", true, DEV, ""),
        ("ms@2.1.2", false, SHIPPED, ""),
        ("string-width@4.2.3", true, SHIPPED, ""),
    ];
    assert_locked(
        &[("package.json", manifest), ("yarn.lock", classic)],
        expected,
    );

    let berry = "__metadata:
  version: 8

\"debug@npm:^2.0.0\":
  version: 2.6.9
  resolution: \"debug@npm:2.6.9\"
  languageName: node

\"debug@npm:^4.0.0, debug@npm:^4.1.0\":
  version: 4.3.4
  resolution: \"debug@npm:4.3.4\"
  dependencies:
    ms: \"npm:2.1.2\"

\"mocha@npm:^10.0.0\":
  version: 10.0.0
  resolution: \"mocha@npm:10.0.0\"
  dependencies:
    debug: \"npm:^2.0.0\"

\"ms@npm:2.1.2\":
  version: 2.1.2
  resolution: \"ms@npm:2.1.2\"

\"wide@npm:string-width@^4.0.0\":
  version: 4.2.3
  resolution: \"string-width@npm:4.2.3\"
";
    assert_locked(
        &[("package.json", manifest), ("yarn.lock", berry)],
        expected,
    );
}

#[test]
fn bun_resolves_a_nested_package_before_the_one_at_the_top() {
    let lock = r#"{
      "lockfileVersion": 1,
      "workspaces": {
        "": { "name": "app", "dependencies": { "ms": "^2" }, "devDependencies": { "@acme-x/tool": "^1" } },
      },
      "packages": {
        "ms": ["ms@2.1.3", "", {}, "sha512-a"],
        "@acme-x/tool": ["@acme-x/tool@1.0.0", "", { "dependencies": { "ms": "^1" } }, "sha512-b"],
        "@acme-x/tool/ms": ["ms@1.0.0", "", {}, "sha512-c"],
      }
    }"#;
    assert_locked(
        &[("package.json", "{}"), ("bun.lock", lock)],
        &[
            ("@acme-x/tool@1.0.0", true, DEV, ""),
            ("ms@1.0.0", false, DEV, ""),
            ("ms@2.1.3", true, SHIPPED, ""),
        ],
    );
}

#[test]
fn cargo_and_uv_take_direct_from_the_projects_in_the_lockfile() {
    let cargo = r#"version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = ["bitflags 2.0.0", "serde"]

[[package]]
name = "bitflags"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "bitflags"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["serde"]

[[package]]
name = "forked"
version = "0.3.0"
source = "git+https://github.com/acme/forked#abc"

[[package]]
name = "serde"
version = "1.0.0"
source = "sparse+https://crates.acme.test/index/"
"#;
    let manifest = "[package]\nname = \"app\"\nversion = \"0.1.0\"\n[dependencies]\nbitflags = \"2\"\nserde = \"1\"\n";
    assert_locked(
        &[("Cargo.toml", manifest), ("Cargo.lock", cargo)],
        &[
            ("app@0.1.0", false, None, "local"),
            ("bitflags@1.0.0", false, None, ""),
            ("bitflags@2.0.0", true, None, ""),
            ("forked@0.3.0", false, None, "git"),
            ("serde@1.0.0", true, None, "other_registry"),
        ],
    );

    let pypi = "source = { registry = \"https://pypi.org/simple\" }";
    let uv = format!(
        r#"version = 1

[[package]]
name = "app"
version = "0.1.0"
source = {{ virtual = "." }}
dependencies = [{{ name = "flask" }}]

[package.optional-dependencies]
dev = [{{ name = "ruff" }}]
fast = [{{ name = "orjson" }}]

[package.dev-dependencies]
dev = [{{ name = "pytest" }}]

[[package]]
name = "click"
version = "8.0.0"
{pypi}

[[package]]
name = "flask"
version = "3.0.0"
{pypi}
dependencies = [{{ name = "click" }}]

[[package]]
name = "orjson"
version = "3.0.0"
{pypi}

[[package]]
name = "pluggy"
version = "1.0.0"
{pypi}

[[package]]
name = "ruff"
version = "0.8.0"
{pypi}

[[package]]
name = "pytest"
version = "8.0.0"
{pypi}
dependencies = [{{ name = "click" }}, {{ name = "pluggy" }}]
"#
    );
    assert_locked(
        &[
            ("pyproject.toml", "[project]\nname = \"app\"\n"),
            ("uv.lock", &uv),
        ],
        &[
            ("app@0.1.0", false, None, "local"),
            ("click@8.0.0", false, SHIPPED, ""),
            ("flask@3.0.0", true, SHIPPED, ""),
            ("orjson@3.0.0", true, SHIPPED, ""),
            ("pluggy@1.0.0", false, DEV, ""),
            ("pytest@8.0.0", true, DEV, ""),
            ("ruff@0.8.0", true, DEV, ""),
        ],
    );
}

#[test]
fn an_entry_without_a_version_means_every_package_of_the_name() {
    let source = "source = \"registry+https://github.com/rust-lang/crates.io-index\"";
    let lock = format!(
        "[[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\"b\", \"b\", \"c 1.0.0\"]\n\
         [[package]]\nname = \"b\"\nversion = \"1.0.0\"\n{source}\n\
         [[package]]\nname = \"b\"\nversion = \"2.0.0\"\n{source}\n\
         [[package]]\nname = \"c\"\nversion = \"1.0.0\"\n{source}\n\
         [[package]]\nname = \"c\"\nversion = \"2.0.0\"\n{source}\n"
    );
    assert_locked(
        &[("Cargo.lock", &lock)],
        &[
            ("app@0.1.0", false, None, "local"),
            ("b@1.0.0", true, None, ""),
            ("b@2.0.0", true, None, ""),
            ("c@1.0.0", true, None, ""),
            ("c@2.0.0", false, None, ""),
        ],
    );
    let uv = "[[package]]\nname = \"app\"\nversion = \"0.1.0\"\nsource = { editable = \".\" }\ndependencies = [{ name = \"b\" }]\n\
         [[package]]\nname = \"b\"\nversion = \"1.0.0\"\n\
         [[package]]\nname = \"b\"\nversion = \"2.0.0\"\ndependencies = [{ name = \"c\" }]\n\
         [[package]]\nname = \"c\"\nversion = \"1.0.0\"\n";
    assert_locked(
        &[("uv.lock", uv)],
        &[
            ("app@0.1.0", false, None, "local"),
            ("b@1.0.0", true, SHIPPED, ""),
            ("b@2.0.0", true, SHIPPED, ""),
            ("c@1.0.0", false, SHIPPED, ""),
        ],
    );
}

#[test]
fn poetry_pipenv_composer_and_pub_state_dev_themselves() {
    let poetry = "[[package]]\nname = \"a\"\nversion = \"1.0\"\ngroups = [\"main\", \"dev\"]\n\n[[package]]\nname = \"b\"\nversion = \"1.0\"\ngroups = [\"dev\"]\n\n[[package]]\nname = \"c\"\nversion = \"1.0\"\n";
    let pipenv = r#"{"_meta":{"sources":[{"name":"own","url":"https://pypi.acme.test/simple"}]},"default":{"a":{"version":"==1.0","index":"own"}},"develop":{"a":{"version":"==1.0"},"b":{"version":"==2.0"}}}"#;
    let composer = r#"{"packages":[
      {"name":"v/a","version":"v1.0.0","notification-url":"https://packagist.org/downloads/","source":{"type":"git"},"dist":{"type":"zip"}},
      {"name":"v/own","version":"1.0.0","notification-url":"https://repo.acme.test/downloads/"},
      {"name":"v/vcs","version":"1.0.0","source":{"type":"git"},"dist":{"type":"zip"}},
      {"name":"v/path","version":"1.0.0","dist":{"type":"path"}}],
      "packages-dev":[{"name":"v/t","version":"2.0.0","notification-url":"https://packagist.org/downloads/"}]}"#;
    let pubspec = "packages:\n  a:\n    dependency: \"direct main\"\n    description:\n      name: a\n      url: \"https://pub.dev\"\n    source: hosted\n    version: \"1.0.0\"\n  b:\n    dependency: \"direct dev\"\n    description:\n      name: b\n      url: \"https://pub.acme.test\"\n    source: hosted\n    version: \"1.0.0\"\n  c:\n    dependency: transitive\n    description:\n      url: \"git@github.com:acme/c.git\"\n    source: git\n    version: \"1.0.0\"\n";
    let check = |file: &str, text: &str, expected: &[Row]| {
        assert_locked(&[(file, text)], expected);
    };
    check(
        "poetry.lock",
        poetry,
        &[
            ("a@1.0", false, SHIPPED, ""),
            ("b@1.0", false, DEV, ""),
            ("c@1.0", false, None, ""),
        ],
    );
    check(
        "Pipfile.lock",
        pipenv,
        &[
            ("a@1.0", false, SHIPPED, ""),
            ("a@1.0", false, SHIPPED, "other_registry"),
            ("b@2.0", false, DEV, ""),
        ],
    );
    check(
        "composer.lock",
        composer,
        &[
            ("v/a@1.0.0", false, SHIPPED, ""),
            ("v/own@1.0.0", false, SHIPPED, "other_registry"),
            ("v/path@1.0.0", false, SHIPPED, "local"),
            ("v/t@2.0.0", false, DEV, ""),
            ("v/vcs@1.0.0", false, SHIPPED, "git"),
        ],
    );
    check(
        "pubspec.lock",
        pubspec,
        &[
            ("a@1.0.0", true, SHIPPED, ""),
            ("b@1.0.0", true, DEV, "other_registry"),
            ("c@1.0.0", false, None, "git"),
        ],
    );
}

#[test]
fn direct_by_name_looks_at_the_manifests_the_lockfile_is_for() {
    let lock = "[[package]]\nname = \"requests\"\nversion = \"2.0.0\"\n";
    let project = |name: &str, dep: &str| {
        format!("[project]\nname = \"{name}\"\ndependencies = [\"{dep}\"]\n")
    };
    assert_locked(
        &[
            ("api/pyproject.toml", &project("api", "flask")),
            ("api/poetry.lock", lock),
            ("jobs/pyproject.toml", &project("jobs", "requests")),
        ],
        &[("requests@2.0.0", false, None, "")],
    );
}

#[test]
fn a_requirements_lock_is_a_lockfile() {
    let text = "# autogenerated\n-e file:.\nrequests==2.31.0 \\\n    --hash=sha256:aa\nurllib3==2.0.0  # via requests\nloose>=1.0\n";
    for name in ["scripts/requirements.lock", "requirements-dev.lock"] {
        let report = scan(tree(&[(name, text)]).path(), "plain").1;
        let dependencies = &report["dependencies"];
        assert_eq!(
            dependencies["summary"]["lockfiles"],
            json!({ "requirements_lock": 1 })
        );
        let locked: Vec<&str> = dependencies["locked_packages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["purl"].as_str().unwrap())
            .collect();
        assert_eq!(locked, ["pkg:pypi/requests", "pkg:pypi/urllib3"]);
        assert_eq!(
            report["inventory"]["version_sources"]["requirements_lock"],
            json!({ "detected": 1, "contributing": 1 })
        );
    }
    // Another tool's `.lock` is not one.
    let other = scan(tree(&[("flake.lock", text)]).path(), "plain").1;
    assert_eq!(other["dependencies"]["summary"]["lockfiles"], json!({}));
}

#[test]
fn a_lockfile_that_gives_no_package_says_why() {
    let big = format!(
        "{{\"packages\":[]}}{}",
        "\n".repeat(300_000) + &"x y\n".repeat(700_000)
    );
    let dir = tree(&[
        (".gitignore", "out/\n"),
        (
            "ok/composer.lock",
            r#"{"packages":[{"name":"v/a","version":"1.0.0"}]}"#,
        ),
        ("empty/composer.lock", r#"{"packages":[]}"#),
        (
            "odd/composer.lock",
            r#"{"packages":[{"name":"v/a","version":"dev-main"}]}"#,
        ),
        ("bad/composer.lock", "<<<<<<< HEAD\n{}"),
        ("big/composer.lock", &big),
        (
            "out/composer.lock",
            r#"{"packages":[{"name":"v/b","version":"1.0.0"}]}"#,
        ),
    ]);
    for privacy in ["plain", "hashed", "aggregate"] {
        let report = scan(dir.path(), privacy).1;
        let summary = &report["dependencies"]["summary"];
        assert_eq!(summary["lockfiles"]["composer"], 6, "{privacy}");
        assert_eq!(
            summary["lockfile_results"]["composer"],
            json!({
                "with_versions": 1,
                "without_versions": 2,
                "malformed": 1,
                "not_read": 1,
                "ignored": 1,
            }),
            "{privacy}"
        );
        assert_eq!(
            summary["locked_naming"]["packagist"]["version_unreadable"], 1,
            "{privacy}"
        );
    }
}

#[test]
fn a_hashed_report_names_what_an_advisory_names_and_says_why_the_rest_is_not() {
    let entry = |name: &str| {
        (
            format!("node_modules/{name}"),
            json!({ "version": "1.0.0", "resolved": format!("https://registry.npmjs.org/{name}/-/x-1.0.0.tgz") }),
        )
    };
    let mut packages: serde_json::Map<String, Value> = [
        // Named by a public advisory, and in no list of common packages.
        "node-forge",
        // Private-looking names beside public ones.
        "node-forge-zebracorp",
        "@babel/zebracorp",
        "zebracorp-own",
    ]
    .map(entry)
    .into_iter()
    .collect();
    packages.insert(
        "node_modules/lodash".into(),
        json!({ "version": "1.0.0", "resolved": "git+https://git.zebracorp.test/lodash.git#a" }),
    );
    let lock = json!({ "lockfileVersion": 3, "packages": packages }).to_string();
    let dir = tree(&[
        ("own/package.json", r#"{"name":"zebracorp-own"}"#),
        ("package-lock.json", &lock),
    ]);
    let (text, report) = scan(dir.path(), "hashed");
    assert!(!text.contains("zebracorp"), "a private name leaked");
    let named: Vec<&str> = report["dependencies"]["locked_packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["purl"].as_str())
        .filter(|purl| {
            !purl
                .rsplit('/')
                .next()
                .unwrap()
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        })
        .collect();
    assert_eq!(named, ["pkg:npm/node-forge"]);
    let naming = json!({
        "public": 1,
        "declared_in_scan": 1,
        "other_source": 1,
        "not_listed": 2,
        "version_unreadable": 0,
    });
    for privacy in ["plain", "hashed", "aggregate"] {
        let report = scan(dir.path(), privacy).1;
        let summary = &report["dependencies"]["summary"];
        assert_eq!(summary["locked_naming"]["npm"], naming, "{privacy}");
    }
}

#[test]
fn packages_from_elsewhere_are_counted_by_source_at_every_privacy_level() {
    let dir = tree(&[
        (
            "package.json",
            r#"{"name":"app","dependencies":{"a":"git+ssh://git@github.com/acme/a.git","b":"acme/b","c":"https://files.acme.test/c.tgz","d":"file:../d","e":"^1.0.0","@acme/f":"^1.0.0","@other/g":"^1.0.0","h":"npm:e@^1.0.0"}}"#,
        ),
        (".npmrc", "@acme:registry=https://npm.pkg.github.com\n@other:registry=https://registry.npmjs.org\n"),
        (
            "py/pyproject.toml",
            "[project]\nname = \"py\"\ndependencies = [\"x @ git+https://github.com/acme/x\", \"y @ https://files.acme.test/y.whl\", \"z\"]\n",
        ),
        (
            "app/pubspec.yaml",
            "name: app\nenvironment:\n  sdk: ^3.0.0\n  flutter: '>=3.20.0'\ndependencies:\n  sdk_acme:\n    git:\n      url: git@github.com:acme/sdk.git\n  hosted_acme:\n    hosted: https://pub.acme.test\n    version: ^1.0.0\n  http: ^1.0.0\n",
        ),
        ("rust/Cargo.toml", "[package]\nname = \"r\"\n[dependencies]\nserde = \"1\"\n"),
    ]);
    let counts = |git, url, other_registry, local| json!({ "git": git, "url": url, "other_registry": other_registry, "local": local });
    for privacy in ["plain", "hashed", "aggregate"] {
        let (text, report) = scan(dir.path(), privacy);
        let sources = &report["dependencies"]["summary"]["other_sources"];
        assert_eq!(sources["npm"]["declared"], counts(2, 1, 1, 1), "{privacy}");
        assert_eq!(sources["pypi"]["declared"], counts(1, 1, 0, 0), "{privacy}");
        assert_eq!(sources["pub"]["declared"], counts(1, 0, 1, 0), "{privacy}");
        assert_eq!(
            sources["cargo"]["declared"],
            counts(0, 0, 0, 0),
            "{privacy}"
        );
        assert_eq!(sources["npm"]["locked"], counts(0, 0, 0, 0), "{privacy}");
        if privacy != "plain" {
            assert!(!text.contains("acme"), "{privacy}: a private name leaked");
        }
        let flutter = &report["runtimes"]["summary"]["flutter"];
        assert_eq!(flutter["constraint_min"], json!({ "3.20.0": 1 }));
    }
}

#[test]
fn runtimes_come_from_version_files_ci_and_the_package_manager_field() {
    let dir = tree(&[
        (
            "package.json",
            r#"{"name":"app","packageManager":"pnpm@10.6.3+sha512.aa","engines":{"node":">=22","pnpm":">=10"},"volta":{"node":"22.1.0"}}"#,
        ),
        (".nvmrc", "v22.2.0\n"),
        (
            ".github/workflows/ci.yml",
            "jobs:\n  a:\n    steps:\n      - uses: actions/setup-node@v4\n        with:\n          node-version: 24\n",
        ),
        (
            "android/settings.gradle.kts",
            "pluginManagement { repositories { google() } }\nplugins {\n    id(\"com.android.application\") version \"8.11.1\" apply false\n    id(\"org.jetbrains.kotlin.android\") version \"2.2.20\" apply false\n}\ninclude(\":app\")\n",
        ),
        (
            "legacy/build.gradle",
            "buildscript { dependencies { classpath 'com.android.tools.build:gradle:7.4.2' } }\n",
        ),
    ]);
    let summary = scan(dir.path(), "hashed").1["runtimes"]["summary"].take();
    assert_eq!(
        summary["node"],
        json!({
            "constraint_min": { "22": 1 },
            "version_file": { "22.1.0": 1, "22.2.0": 1 },
            "ci_setup": { "24": 1 },
        })
    );
    assert_eq!(
        summary["pnpm"],
        json!({ "constraint_min": { "10": 1 }, "package_manager": { "10.6.3": 1 } })
    );
    assert_eq!(
        summary["android"],
        json!({ "android_gradle_plugin": { "7.4.2": 1, "8.11.1": 1 } })
    );
    assert_eq!(
        summary["kotlin"],
        json!({ "kotlin_version": { "2.2.20": 1 } })
    );
}

/// A lockfile of each kind that pins `pkg-0@1.0.0` to `pkg-59@1.59.0`, with
/// `note` in every entry.
fn every_lockfile_kind(note: &str) -> Vec<(&'static str, &'static str, String)> {
    let lines = |head: &str, entry: &dyn Fn(usize) -> String| {
        let entries: Vec<String> = (0..60).map(entry).collect();
        format!("{head}{}", entries.join("\n"))
    };
    let object = |key: &dyn Fn(usize) -> String, entry: &dyn Fn(usize) -> Value| {
        Value::Object((0..60).map(|n| (key(n), entry(n))).collect())
    };
    let list = |entry: &dyn Fn(usize) -> Value| Value::Array((0..60).map(entry).collect());
    let pretty = |value: Value| serde_json::to_string_pretty(&value).unwrap();
    let name = |n: usize| format!("pkg-{n}");
    vec![
        (
            "npm",
            "package-lock.json",
            pretty(json!({
                "lockfileVersion": 3,
                "packages": object(&|n| format!("node_modules/pkg-{n}"), &|n| {
                    merged(registry(&format!("1.{n}.0")), json!({ "description": note }))
                }),
            })),
        ),
        (
            "yarn_classic",
            "yarn.lock",
            lines("# yarn lockfile v1\n\n\n", &|n| {
                format!("# {note}\npkg-{n}@^1.0.0, pkg-{n}@^1.{n}.0:\n  version \"1.{n}.0\"\n  resolved \"https://registry.yarnpkg.com/pkg-{n}/-/pkg-{n}-1.{n}.0.tgz\"\n  dependencies:\n    pkg-{} \"^1.0.0\"\n", (n + 1) % 60)
            }),
        ),
        (
            "yarn_berry",
            "yarn.lock",
            lines("__metadata:\n  version: 8\n\n", &|n| {
                format!("# {note}\n\"pkg-{n}@npm:^1.0.0\":\n  version: 1.{n}.0\n  resolution: \"pkg-{n}@npm:1.{n}.0\"\n  languageName: node\n")
            }),
        ),
        (
            "pnpm",
            "pnpm-lock.yaml",
            lines("lockfileVersion: '9.0'\n\npackages:\n\n", &|n| {
                format!("  # {note}\n  pkg-{n}@1.{n}.0:\n    resolution: {{integrity: sha512-a}}\n")
            }),
        ),
        (
            "bun",
            "bun.lock",
            lines("{\n  \"lockfileVersion\": 1,\n  \"packages\": {\n", &|n| {
                format!("    // {note}\n    \"pkg-{n}\": [\"pkg-{n}@1.{n}.0\", \"\", {{}}, \"sha512-a\"],")
            }) + "\n  }\n}\n",
        ),
        (
            "composer",
            "composer.lock",
            pretty(json!({ "packages": list(&|n| json!({
                "name": format!("acme/pkg-{n}"),
                "version": format!("1.{n}.0"),
                "description": note,
            })) })),
        ),
        (
            "pub",
            "pubspec.lock",
            lines("packages:\n", &|n| {
                format!("  # {note}\n  pkg-{n}:\n    dependency: transitive\n    source: hosted\n    version: \"1.{n}.0\"")
            }),
        ),
        (
            "cargo",
            "Cargo.lock",
            lines("version = 4\n\n", &|n| {
                format!("# {note}\n[[package]]\nname = \"pkg-{n}\"\nversion = \"1.{n}.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n")
            }),
        ),
        (
            "poetry",
            "poetry.lock",
            lines("", &|n| {
                format!("[[package]]\nname = \"pkg-{n}\"\nversion = \"1.{n}.0\"\ndescription = \"{note}\"\n")
            }),
        ),
        (
            "uv",
            "uv.lock",
            lines("version = 1\n\n", &|n| {
                format!("# {note}\n[[package]]\nname = \"pkg-{n}\"\nversion = \"1.{n}.0\"\nsource = {{ registry = \"https://pypi.org/simple\" }}\n")
            }),
        ),
        (
            "pipenv",
            "Pipfile.lock",
            pretty(json!({ "default": object(&name, &|n| json!({
                "version": format!("==1.{n}.0"),
                "markers": note,
            })) })),
        ),
        (
            "swift_pm",
            "Package.resolved",
            pretty(json!({ "version": 2, "pins": list(&|n| json!({
                "identity": note,
                "location": format!("https://github.com/acme/pkg-{n}.git"),
                "state": { "version": format!("1.{n}.0") },
            })) })),
        ),
        (
            "gradle_lock",
            "gradle.lockfile",
            lines("", &|n| {
                format!("# {note}\nacme:pkg-{n}:1.{n}.0=runtimeClasspath")
            }),
        ),
        (
            "nuget_lock",
            "packages.lock.json",
            pretty(
                json!({ "dependencies": { "net8.0": object(&name, &|n| json!({
                "type": "Transitive",
                "resolved": format!("1.{n}.0"),
                "note": note,
            })) } }),
            ),
        ),
        (
            "requirements_lock",
            "requirements.lock",
            lines("", &|n| {
                format!("# {note}\npkg-{n}==1.{n}.0 \\\n    --hash=sha256:aa")
            }),
        ),
        (
            "packages_config",
            "packages.config",
            lines("<?xml version=\"1.0\"?>\n<packages>\n", &|n| {
                format!("  <!-- {note} -->\n  <package id=\"pkg-{n}\" version=\"1.{n}.0\" />")
            }) + "\n</packages>\n",
        ),
    ]
}

#[test]
fn a_lockfile_reads_the_same_with_any_line_end_and_any_character() {
    let schema: Value =
        serde_json::from_str(include_str!("../schema/codecensus-report.schema.json")).unwrap();
    let mut known: Vec<&str> = schema["$defs"]["LockfileKind"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|kind| kind["const"].as_str().unwrap())
        .collect();
    known.sort_unstable();
    let kinds = every_lockfile_kind("");
    let mut covered: Vec<&str> = kinds.iter().map(|(kind, ..)| *kind).collect();
    covered.sort_unstable();
    assert_eq!(covered, known, "a lockfile kind has no sample");

    for note in ["ascii", "日本語のメモ"] {
        for line_end in ["\n", "\r\n"] {
            let files: Vec<(String, String)> = every_lockfile_kind(note)
                .into_iter()
                .map(|(kind, name, text)| (format!("{kind}/{name}"), text.replace('\n', line_end)))
                .collect();
            let files: Vec<(&str, &str)> = files
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            let report = scan(tree(&files).path(), "plain").1;
            let at = format!("{note} {line_end:?}");
            assert_eq!(report["coverage"]["failed"], json!({}), "{at}");
            for kind in &known {
                let mut found: Vec<(usize, &str)> = report["dependencies"]["locked_packages"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|package| package["kind"] == *kind)
                    .map(|package| {
                        let (_, n) = package["purl"].as_str().unwrap().rsplit_once('-').unwrap();
                        (n.parse().unwrap(), package["version"].as_str().unwrap())
                    })
                    .collect();
                found.sort_unstable();
                let expected: Vec<String> = (0..60).map(|n| format!("1.{n}.0")).collect();
                let expected: Vec<(usize, &str)> =
                    expected.iter().map(String::as_str).enumerate().collect();
                assert_eq!(found, expected, "{kind} {at}");
            }
        }
    }
}

/// A public name that comes from somewhere else. The rule for each lockfile
/// kind is in the docs of `LockedNaming` and in `docs/automation.md`.
#[test]
fn a_public_name_from_another_source_is_named_or_hashed_by_lockfile_kind() {
    let toml = |name: &str, source: &str| {
        format!("[[package]]\nname = \"{name}\"\nversion = \"1.0.0\"\n{source}\n")
    };
    let npm = |resolved: &str| {
        json!({ "lockfileVersion": 3, "packages": {
            "node_modules/lodash": { "version": "1.0.0", "resolved": resolved },
        } })
        .to_string()
    };
    let yarn = |resolved: &str| {
        format!("# yarn lockfile v1\n\nlodash@^1.0.0:\n  version \"1.0.0\"\n  resolved \"{resolved}\"\n")
    };
    let berry = |resolution: &str| {
        format!("__metadata:\n  version: 8\n\n\"lodash@npm:^1.0.0\":\n  version: 1.0.0\n  resolution: \"{resolution}\"\n")
    };
    let composer = |rest: Value| {
        json!({ "packages": [merged(json!({ "name": "monolog/monolog", "version": "1.0.0" }), rest)] })
            .to_string()
    };
    let pipenv = |entry: Value| {
        json!({
            "_meta": { "sources": [{ "name": "own", "url": "https://pypi.acme.test/simple" }] },
            "default": { "requests": merged(json!({ "version": "==1.0.0" }), entry) },
        })
        .to_string()
    };
    let hosted = |source: &str, url: &str| {
        format!("packages:\n  http:\n    dependency: transitive\n    description:\n      url: \"{url}\"\n    source: {source}\n    version: \"1.0.0\"\n")
    };
    let registry = "https://npm.acme.test/lodash/-/lodash-1.0.0.tgz";
    let git = "git+https://git.acme.test/lodash.git#a";
    let cases: Vec<(&str, String, &str, bool)> = vec![
        ("package-lock.json", npm(registry), "other_registry", true),
        ("package-lock.json", npm(git), "git", false),
        ("yarn.lock", yarn(registry), "other_registry", true),
        ("yarn.lock", yarn(git), "git", false),
        (
            "yarn.lock",
            berry(&format!("lodash@npm:1.0.0::__archiveUrl={registry}")),
            "other_registry",
            true,
        ),
        (
            "bun.lock",
            format!("{{\"packages\": {{\"lodash\": [\"lodash@1.0.0\", \"{registry}\", {{}}]}}}}"),
            "other_registry",
            true,
        ),
        (
            "Cargo.lock",
            toml(
                "serde",
                "source = \"sparse+https://crates.acme.test/index/\"",
            ),
            "other_registry",
            true,
        ),
        (
            "Cargo.lock",
            toml("serde", "source = \"git+https://git.acme.test/serde#a\""),
            "git",
            false,
        ),
        (
            "pubspec.lock",
            hosted("hosted", "https://pub.acme.test"),
            "other_registry",
            true,
        ),
        ("pubspec.lock", hosted("git", git), "git", false),
        (
            "Pipfile.lock",
            pipenv(json!({ "index": "own" })),
            "other_registry",
            true,
        ),
        ("Pipfile.lock", pipenv(json!({ "git": git })), "git", false),
        (
            "composer.lock",
            composer(json!({ "notification-url": "https://repo.acme.test/downloads/" })),
            "other_registry",
            true,
        ),
        (
            "composer.lock",
            composer(json!({ "source": { "type": "git" } })),
            "git",
            false,
        ),
        (
            "composer.lock",
            composer(json!({ "dist": { "type": "path" } })),
            "local",
            false,
        ),
        (
            "composer.lock",
            composer(json!({ "dist": { "type": "zip", "url": "https://files.acme.test/a.zip" } })),
            "url",
            false,
        ),
        (
            "poetry.lock",
            toml(
                "requests",
                "[package.source]\ntype = \"legacy\"\nurl = \"https://pypi.acme.test/simple\"",
            ),
            "other_registry",
            false,
        ),
        (
            "uv.lock",
            toml(
                "requests",
                "source = { registry = \"https://pypi.acme.test/simple\" }",
            ),
            "other_registry",
            false,
        ),
    ];
    let others = [
        (
            "pnpm-lock.yaml",
            format!("lockfileVersion: '9.0'\n\npackages:\n\n  lodash@{git}:\n    resolution: {{commit: a, repo: x, type: git}}\n    version: 1.0.0\n"),
            "git",
            false,
        ),
        (
            "Package.resolved",
            json!({ "version": 2, "pins": [{
                "identity": "alamofire",
                "location": "https://git.acme.test/alamofire/alamofire.git",
                "state": { "version": "1.0.0" },
            }] })
            .to_string(),
            "git",
            false,
        ),
    ];
    for (file, text, source, named) in cases.into_iter().chain(others) {
        let report = scan(tree(&[(file, &text)]).path(), "hashed").1;
        let package = &report["dependencies"]["locked_packages"][0];
        assert_eq!(package["source"], source, "{file}");
        let purl = package["purl"].as_str().unwrap();
        let clear = [
            "lodash",
            "serde",
            "http",
            "requests",
            "monolog",
            "alamofire",
        ]
        .iter()
        .any(|name| purl.ends_with(&format!("/{name}")));
        assert_eq!(clear, named, "{file} {source}: {purl}");
    }
}
