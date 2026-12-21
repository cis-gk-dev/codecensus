//! The `tests`, `text` and `secrets` sections at the CLI seam.
//!
//! The fixtures give the expected facts. The canary plants a fake secret of
//! every kind, test names, comment text and identifiers in a tree, and checks
//! the report bytes: no secret value, no 6-character piece of one, no test
//! name, no comment text. The secret values are assembled from pieces at run
//! time, so no file of this repository holds a token-shaped value in one
//! piece.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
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
        .args(["--fixed-salt", "verification-salt", "--privacy", privacy]);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    command.assert().success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_slice(&bytes).unwrap();
    (bytes, json)
}

fn report(name: &str) -> Value {
    scan(&fixture(name), "hashed").1
}

#[test]
fn junit5_fixture_has_tests_assertions_and_a_mock() {
    let tests = &report("java-junit5")["tests"];
    assert_eq!(tests["test_files"], 1);
    assert_eq!(tests["test_functions"], 5);
    assert_eq!(tests["functions"]["junit5"], 5);
    assert_eq!(tests["assertions"]["equal"], 2);
    assert_eq!(tests["assertions"]["throws"], 1);
    assert_eq!(tests["assertions_total"], 5);
    assert_eq!(tests["frameworks"]["junit5"]["files"], 1);
    assert_eq!(tests["mocking"]["mockito"]["files"], 1);
    assert_eq!(tests["languages"]["java"]["production_files"], 1);
    assert!(tests["test_to_production_permille"].as_u64().unwrap() > 0);
}

#[test]
fn xunit_and_nunit_are_told_apart_in_a_dotnet_tree() {
    let tests = &report("csharp-xunit-nunit")["tests"];
    assert_eq!(tests["test_files"], 2);
    assert_eq!(tests["functions"]["xunit"], 4);
    assert_eq!(tests["functions"]["nunit"], 2);
    assert_eq!(tests["mocking"]["moq"]["files"], 1);
    assert_eq!(tests["assertions"]["fluent"], 1);
}

#[test]
fn jest_with_testing_library_and_cypress() {
    let tests = &report("js-jest-rtl")["tests"];
    assert_eq!(tests["test_files"], 2);
    assert_eq!(tests["functions"]["jest"], 4);
    assert_eq!(tests["assertions"]["fluent"], 4);
    assert_eq!(tests["mocking"]["jest_mock"]["files"], 1);
    assert_eq!(tests["frameworks"]["jest"]["files"], 2);
    // `package.json`, `cypress.config.js` and a `.cy.js` file.
    assert_eq!(tests["e2e"]["cypress"]["files"], 3);
}

#[test]
fn phpunit_fixture() {
    let tests = &report("php-phpunit")["tests"];
    assert_eq!(tests["test_files"], 1);
    assert_eq!(tests["functions"]["phpunit"], 4);
    assert_eq!(tests["assertions_total"], 5);
    assert_eq!(tests["mocking"]["phpunit_mock"]["files"], 1);
}

#[test]
fn japanese_comments_in_shift_jis_and_utf8_files_give_locale_shares() {
    let report = report("locale-japanese");
    let bytes = fs::read(fixture("locale-japanese").join("src/KokyakuService.java")).unwrap();
    assert!(
        std::str::from_utf8(&bytes).is_err(),
        "the fixture is not UTF-8"
    );
    let text = &report["text"];
    // The Shift-JIS Java file is read as text: its comments are Japanese.
    assert_eq!(text["languages"]["java"]["comments_japanese"], 5);
    assert_eq!(text["languages"]["java"]["comments"], 6);
    assert_eq!(text["languages"]["javascript"]["comments_japanese"], 2);
    assert_eq!(text["languages"]["php"]["comments_japanese"], 0);
    // A Japanese string is not a comment, and café is non-ASCII only.
    assert_eq!(text["languages"]["csharp"]["comments"], 3);
    assert_eq!(text["languages"]["csharp"]["comments_japanese"], 1);
    assert_eq!(text["languages"]["csharp"]["comments_non_ascii"], 2);
    assert_eq!(text["totals"]["identifiers_japanese"], 2);
    assert_eq!(text["totals"]["files_with_japanese_comments"], 3);
    assert_eq!(text["shares"]["comments_japanese_permille"], 666);
    assert_eq!(text["shares"]["comments_non_ascii_permille"], 750);
}

#[test]
fn the_planted_fixture_counts_secrets_by_kind_and_holds_no_value() {
    let (bytes, report) = scan(&fixture("secrets-planted"), "plain");
    let secrets = &report["secrets"];
    assert_eq!(secrets["total"], 12);
    assert_eq!(secrets["files_with_secrets"], 5);
    assert_eq!(secrets["kinds"]["aws_access_key"]["occurrences"], 1);
    assert_eq!(secrets["kinds"]["jwt"]["occurrences"], 1);
    assert_eq!(
        secrets["kinds"]["connection_string_password"]["occurrences"],
        3
    );
    assert_eq!(secrets["kinds"]["password_assignment"]["occurrences"], 5);
    assert_eq!(secrets["kinds"]["high_entropy_value"]["occurrences"], 2);
    for value in [
        "Tr0ub4dor",
        "Pr0dPassw0rd",
        "MailPassw0rd",
        "s3cr3tEnvValue",
        "Redis5ecret",
        "S3cretPgPass",
        "Zk4v9QpLw2",
        "AKIAQ7ZLEAKCANARY2XY",
        "c2lnbmF0dXJl",
    ] {
        assert!(!contains(&bytes, value.as_bytes()), "{value}");
    }
}

#[test]
fn aws_documentation_keys_do_not_count_in_config_files() {
    let access_key = ["AKI", "AIOSFODNN7EXAMPLE"].concat();
    let secret_key = ["wJalrXUtnFEMI/K7MDENG/bPxRfiCY", "EXAMPLEKEY"].concat();
    let files = [
        (
            ".env",
            format!("AWS_ACCESS_KEY_ID={access_key}\nAWS_SECRET_ACCESS_KEY={secret_key}\n"),
        ),
        (
            "config.yml",
            format!("aws:\n  access_key_id: {access_key}\n  secret_access_key: {secret_key}\n"),
        ),
        (
            "credentials.ini",
            format!("[default]\naws_access_key_id = {access_key}\naws_secret_access_key = {secret_key}\n"),
        ),
        (
            "config.json",
            format!("{{\n  \"access_key_id\": \"{access_key}\",\n  \"secret_access_key\": \"{secret_key}\"\n}}\n"),
        ),
    ];

    for (name, contents) in files {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join(name), contents).unwrap();
        let (_, report) = scan(root.path(), "aggregate");
        let secrets = &report["secrets"];
        assert_eq!(secrets["files_scanned"], 1, "{name}");
        assert_eq!(secrets["total"], 0, "{name}");
    }
}

// ---- The canary -----------------------------------------------------------

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn token(n: usize) -> String {
    format!("vfy{n:02}zqx")
}

/// The fake secret values, by the name a tree template uses.
fn secrets() -> Vec<(&'static str, String)> {
    let join = |parts: &[&str]| parts.concat();
    vec![
        ("aws", join(&["AKI", "AQ7ZLEAKCANARY2XY"])),
        (
            "jwt",
            join(&[
                "eyJ",
                "hbGciOiJIUzI1NiJ9.eyJ",
                "zdWIiOiJ2ZnlsZWFrcXhxIn0.WmFrZVNpZ25hdHVyZVZhbHVlWFg",
            ]),
        ),
        (
            "github",
            join(&["gh", "p_", "Qw3Er5Ty7Ui9Op1As2Df4Gh6Jk8Lz0Xc5Vb7Nm"]),
        ),
        (
            "slack",
            join(&["xo", "xb-", "7391846205-Pq8LmN3vXr2TyUw5ZkJh"]),
        ),
        (
            "stripe",
            join(&["sk_", "live_", "9Lw3Qe7Rt1Yu5Io2Pa8Sd4Fg"]),
        ),
        (
            "google",
            join(&["AI", "zaSyQ8w3E-r5T_y7U9i1O2p4A6s8D0f3G5h7J"]),
        ),
        (
            "pem",
            join(&[
                "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7Vq3Zk9",
                "\nQm4Lx8TnRw2YpJf6HsKc1DdUe5BgNa0XoIiZtWvPyOlMhCrEjFuGbSqAk3",
            ]),
        ),
        ("conn", "Vfy7Kq2Lm9Xz4Pw".to_string()),
        ("pw", "Wq5Rn8Tz3Mk6Jd1".to_string()),
        ("entropy", "Xc4Vb7Nm2Lk9Jh6Gf3Ds1Ap8Oi5Uy0TrEw".to_string()),
    ]
}

const TREE: &[(&str, &str)] = &[
    (
        "{t0}/src/{t1}.java",
        "package {t2};\n// {t3} comment text that must not leak\n\
         // 日本語のコメント{t4}\n\
         public class {t1} {\n  String id = \"{aws}\";\n  String t = \"{github}\";\n  \
         String password = \"{pw}\";\n  String c = \"Server=db;Database={t5};Password={conn};\";\n  \
         int {t6}() { return 1; }\n}\n",
    ),
    (
        "{t0}/src/test/java/{t1}Test.java",
        "package {t2};\nimport org.junit.jupiter.api.Test;\nimport org.mockito.Mockito;\n\
         class {t1}Test {\n  @Test void {t7}_does_{t8}() { assertEquals(1, 1); }\n}\n",
    ),
    (
        "{t0}/web/{t9}.test.js",
        "import { jest } from '@jest/globals';\n\
         it('{t10} renders the {t11}', () => { expect({t12}).toBe(1); });\n\
         const token = '{jwt}'; const k = '{google}';\n",
    ),
    (
        "{t0}/Orders/{t13}Tests.cs",
        "using Xunit;\n// {t14} 顧客のコメント\n\
         public class {t13}Tests {\n  [Fact] public void {t15}() { Assert.True(true); }\n  \
         string 顧客{t16} = \"{stripe}\";\n}\n",
    ),
    (
        "{t0}/tests/{t17}Test.php",
        "<?php\nuse PHPUnit\\Framework\\TestCase;\nclass {t17}Test extends TestCase {\n  \
         public function test{t18}() { $this->assertTrue(true); }\n}\n$password = '{pw}';\n",
    ),
    ("{t0}/keys/{t19}.pem", "-----BEGIN PRIVATE KEY-----\n{pem}\n-----END PRIVATE KEY-----\n"),
    (
        "{t0}/.env",
        "SLACK_WEBHOOK_TOKEN={slack}\nSESSION_SECRET={entropy}\nDB_PASSWORD={pw}\n",
    ),
];

fn fill(template: &str) -> String {
    let mut out = template.to_string();
    for n in (0..20).rev() {
        out = out.replace(&format!("{{t{n}}}"), &token(n));
    }
    for (name, value) in secrets() {
        out = out.replace(&format!("{{{name}}}"), &value);
    }
    out
}

fn build(parent: &Path) -> PathBuf {
    let root = parent.join(token(99));
    for (path, source) in TREE {
        let path = root.join(fill(path));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, fill(source)).unwrap();
    }
    root
}

/// Every 6-character piece of every secret value that has a character a hash
/// cannot have (a hash is lowercase hex, and a piece of only those could
/// match one by chance).
fn pieces() -> BTreeSet<String> {
    let mut pieces = BTreeSet::new();
    for (_, value) in secrets() {
        for line in value.lines() {
            let chars: Vec<char> = line.chars().collect();
            for window in chars.windows(6) {
                if window.iter().any(|c| !matches!(c, '0'..='9' | 'a'..='f')) {
                    pieces.insert(window.iter().collect());
                }
            }
        }
    }
    pieces
}

#[test]
fn every_kind_is_counted_and_no_value_or_name_leaks_in_any_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    let pieces = pieces();
    assert!(pieces.len() > 300);
    let mut sections = Vec::new();
    for privacy in ["hashed", "aggregate", "plain"] {
        let (bytes, report) = scan(&root, privacy);
        // The three sections never hold a planted value, name or comment, in
        // any mode; the whole report is free of them in `hashed` and
        // `aggregate`.
        // In plain privacy the secret findings carry relative file paths,
        // which are the fixture's own directory and file names. Every other
        // field of the three sections is still free of planted text.
        let mut secrets_section = report["secrets"].clone();
        if privacy == "plain" {
            if let Some(object) = secrets_section.as_object_mut() {
                object.remove("findings");
            }
        }
        let own: Vec<u8> = [
            serde_json::to_vec(&report["tests"]).unwrap(),
            serde_json::to_vec(&report["text"]).unwrap(),
            serde_json::to_vec(&secrets_section).unwrap(),
        ]
        .concat();
        let leaks = |haystack: &[u8]| {
            let mut found: Vec<String> = pieces
                .iter()
                .filter(|p| contains(haystack, p.as_bytes()))
                .cloned()
                .collect();
            found.extend(
                (0..20)
                    .map(token)
                    .filter(|t| contains(haystack, t.as_bytes())),
            );
            for text in ["日本語", "顧客", "comment text"] {
                if contains(haystack, text.as_bytes()) {
                    found.push(text.to_string());
                }
            }
            found
        };
        assert_eq!(leaks(&own), Vec::<String>::new(), "{privacy}: sections");
        if privacy != "plain" {
            assert_eq!(leaks(&bytes), Vec::<String>::new(), "{privacy}: report");
            assert!(!contains(&bytes, token(99).as_bytes()), "{privacy}");
        }

        let secrets = &report["secrets"];
        let kinds = &secrets["kinds"];
        for (kind, occurrences, files) in [
            ("aws_access_key", 1, 1),
            ("private_key_pem", 1, 1),
            ("jwt", 1, 1),
            ("github_token", 1, 1),
            ("slack_token", 1, 1),
            ("stripe_key", 1, 1),
            ("google_api_key", 1, 1),
            ("connection_string_password", 1, 1),
            ("password_assignment", 3, 3),
            ("high_entropy_value", 1, 1),
        ] {
            assert_eq!(kinds[kind]["occurrences"], occurrences, "{privacy} {kind}");
            assert_eq!(kinds[kind]["files"], files, "{privacy} {kind}");
        }
        assert_eq!(secrets["total"], 12, "{privacy}");
        assert_eq!(report["tests"]["test_files"], 4, "{privacy}");
        assert_eq!(report["tests"]["test_functions"], 4, "{privacy}");
        assert_eq!(report["tests"]["functions"]["junit5"], 1, "{privacy}");
        assert_eq!(report["tests"]["functions"]["jest"], 1, "{privacy}");
        assert_eq!(report["tests"]["functions"]["xunit"], 1, "{privacy}");
        assert_eq!(report["tests"]["functions"]["phpunit"], 1, "{privacy}");
        assert_eq!(
            report["text"]["totals"]["comments_japanese"], 2,
            "{privacy}"
        );
        assert_eq!(
            report["text"]["totals"]["identifiers_japanese"], 1,
            "{privacy}"
        );
        sections.push(own);
    }
    // The three sections are the same in every privacy level.
    assert!(sections.windows(2).all(|w| w[0] == w[1]));
}

#[test]
fn the_check_can_fail() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    let (bytes, _) = scan(&root, "plain");
    // In `plain` the names are in the report, so the token check finds them.
    assert!(contains(&bytes, token(1).as_bytes()));
    // And a piece of a value is found where the value is.
    let source = fs::read(root.join(fill("{t0}/.env"))).unwrap();
    assert!(pieces().iter().any(|p| contains(&source, p.as_bytes())));
}

#[test]
fn secret_findings_carry_path_class_entropy_rule_and_placeholder_flag() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("src")).unwrap();
    fs::create_dir_all(root.path().join("tests")).unwrap();
    // A real-looking password in source and in a test file.
    fs::write(
        root.path().join("src/app.py"),
        "password = \"Hunt3rTw0Qz\"\n",
    )
    .unwrap();
    fs::write(
        root.path().join("tests/test_app.py"),
        "password = \"Hunt3rTw0Qz\"\n",
    )
    .unwrap();
    // A Terraform password that is a placeholder: matched by the imported
    // hashicorp-tf-password gitleaks rule, flagged as a placeholder.
    fs::write(root.path().join("src/app.tf"), "password: \"changeme\"\n").unwrap();
    let (bytes, report) = scan(root.path(), "hashed");
    let secrets = &report["secrets"];
    assert!(
        secrets["path_classes"]["test"]["occurrences"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert!(
        secrets["path_classes"]["source"]["occurrences"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert!(!secrets["entropy"].as_object().unwrap().is_empty());
    assert!(
        secrets["rules"]["builtin_password_assignment"]["occurrences"]
            .as_u64()
            .unwrap()
            >= 2
    );
    assert!(secrets["rules"]["hashicorp-tf-password"].is_object());
    assert_eq!(secrets["placeholders"]["occurrences"], 1);
    assert_eq!(secrets["placeholders"]["files"], 1);
    // No value is written at any privacy level.
    let text = String::from_utf8_lossy(&bytes);
    for value in ["Hunt3rTw0Qz", "changeme"] {
        assert!(!text.contains(value), "{value} leaked");
    }
}

#[test]
fn plain_secret_and_touchpoint_findings_carry_line_ranges() {
    let (_, plain) = scan(&fixture("secrets-planted"), "plain");
    let secrets = plain["secrets"]["findings"].as_array().unwrap();
    let has = |list: &[Value], file: &str, line: u64, key: &str, value: &str| {
        list.iter().any(|finding| {
            finding["file"] == file
                && finding["line_start"] == line
                && finding["line_end"] == line
                && finding[key] == value
        })
    };
    assert!(has(secrets, ".env", 1, "kind", "password_assignment"));
    assert!(has(
        secrets,
        "config/application.properties",
        1,
        "kind",
        "connection_string_password"
    ));
    assert!(has(
        secrets,
        "src/Settings.java",
        5,
        "kind",
        "password_assignment"
    ));
    for finding in secrets {
        assert!(finding["line_start"].as_u64().unwrap() >= 1);
        assert!(finding["line_start"].as_u64().unwrap() <= finding["line_end"].as_u64().unwrap());
    }
    let touchpoints = plain["touchpoints"]["findings"].as_array().unwrap();
    assert!(touchpoints.iter().any(|finding| {
        finding["file"] == "src/Settings.java"
            && finding["line_start"] == 6
            && finding["target"]["type"] == "database"
            && finding["target"]["kind"] == "sql_server"
    }));
    assert!(touchpoints.iter().any(|finding| {
        finding["file"] == "config/app.yml"
            && finding["line_start"] == 3
            && finding["target"]["type"] == "database"
            && finding["target"]["kind"] == "redis"
    }));
    assert!(touchpoints.iter().any(|finding| {
        finding["file"] == "config/application.properties"
            && finding["line_start"] == 1
            && finding["target"]["type"] == "config_key"
            && finding["target"]["key"] == "database_url"
    }));

    // Hashed and aggregate stay unchanged: no findings arrays at all.
    for privacy in ["hashed", "aggregate"] {
        let (_, report) = scan(&fixture("secrets-planted"), privacy);
        assert!(report["secrets"].get("findings").is_none(), "{privacy}");
        assert!(report["touchpoints"].get("findings").is_none(), "{privacy}");
    }

    // A private key block spans from its BEGIN line to its END line.
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("src")).unwrap();
    let body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7";
    fs::write(
        root.path().join("src/key.pem"),
        format!("\n\n-----BEGIN PRIVATE KEY-----\n{body}\n{body}\n{body}\n-----END PRIVATE KEY-----\n\n"),
    )
    .unwrap();
    let (_, report) = scan(root.path(), "plain");
    let finding = report["secrets"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|finding| finding["rule"] == "builtin_private_key_pem")
        .expect("private key finding");
    assert_eq!(finding["file"], "src/key.pem");
    assert_eq!(finding["line_start"], 3);
    assert_eq!(finding["line_end"], 7);
}
