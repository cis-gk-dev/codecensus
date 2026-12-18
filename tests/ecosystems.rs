//! Ecosystem facts at the CLI seam: the Java and C# fixtures give the
//! expected indicators, and the section holds facts, never verdicts or names.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn ecosystems(name: &str, privacy: &str) -> Value {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(fixture(name))
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "test-salt", "--privacy", privacy])
        .assert()
        .success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    let mut report: Value = serde_json::from_str(&text).unwrap();
    report["ecosystems"].take()
}

fn files(section: &Value, indicator: &str) -> u64 {
    section["indicators"][indicator]["files"]
        .as_u64()
        .unwrap_or(0)
}

#[test]
fn legacy_java_fixture_shows_struts_jsp_ejb_hibernate_and_server_descriptors() {
    let java = &ecosystems("java-legacy-struts", "hashed")["java"];
    for indicator in [
        "struts1",
        "ejb",
        "servlet",
        "hibernate",
        "spring_xml",
        "web_xml",
        "application_xml",
        "weblogic",
        "jboss",
    ] {
        assert!(files(java, indicator) > 0, "no {indicator}: {java}");
    }
    for indicator in ["spring_boot", "jpa", "lombok", "struts2"] {
        assert_eq!(files(java, indicator), 0, "unexpected {indicator}");
    }
    assert_eq!(java["counts"]["jsp_files"], 2);
    assert_eq!(java["counts"]["jsp_scriptlets"], 4);
    assert_eq!(java["counts"]["jsp_expressions"], 2);
    assert_eq!(java["counts"]["jsp_declarations"], 1);
    assert_eq!(java["namespaces"]["javax"], 5);
    assert!(java["namespaces"].get("jakarta").is_none());
    // `@LedgerAudit` is the client's own annotation: counted, never named.
    assert_eq!(java["annotations"]["other"], 1);
    assert_eq!(java["annotations"]["stateless"], 1);
}

#[test]
fn spring_boot_fixture_shows_annotations_lombok_and_jakarta() {
    let java = &ecosystems("java-springboot", "hashed")["java"];
    for indicator in ["spring_boot", "spring_framework", "jpa", "lombok"] {
        assert!(files(java, indicator) > 0, "no {indicator}");
    }
    for indicator in ["spring_xml", "struts1", "web_xml", "ejb"] {
        assert_eq!(files(java, indicator), 0, "unexpected {indicator}");
    }
    assert_eq!(java["namespaces"]["jakarta"], 4);
    assert!(java["namespaces"].get("javax").is_none());
    assert_eq!(java["annotations"]["rest_controller"], 1);
    assert_eq!(java["annotations"]["method_mapping"], 2);
    assert_eq!(java["annotations"]["other"], 1);
}

#[test]
fn legacy_dotnet_fixture_shows_webforms_wcf_pinvoke_and_iis() {
    let csharp = &ecosystems("dotnet-legacy-wcf", "hashed")["csharp"];
    for indicator in [
        "web_forms",
        "wcf",
        "pinvoke",
        "com_interop",
        "iis_config",
        "global_asax",
        "winforms",
        "entity_framework6",
    ] {
        assert!(files(csharp, indicator) > 0, "no {indicator}: {csharp}");
    }
    for indicator in ["aspnet_core", "ef_core"] {
        assert_eq!(files(csharp, indicator), 0, "unexpected {indicator}");
    }
    let counts = &csharp["counts"];
    assert_eq!(counts["aspx_files"], 1);
    assert_eq!(counts["ascx_files"], 1);
    assert_eq!(counts["master_files"], 1);
    assert_eq!(counts["svc_files"], 1);
    assert_eq!(counts["code_behind_files"], 2);
    assert_eq!(csharp["attributes"]["dll_import"], 2);
    assert_eq!(csharp["attributes"]["com_import"], 1);
}

#[test]
fn aspnet_core_fixture_shows_core_startup_ef_core_and_async() {
    let csharp = &ecosystems("aspnetcore-modern", "hashed")["csharp"];
    for indicator in ["aspnet_core", "aspnet_core_startup", "ef_core"] {
        assert!(files(csharp, indicator) > 0, "no {indicator}");
    }
    for indicator in ["web_forms", "wcf", "pinvoke", "iis_config", "aspnet_mvc"] {
        assert_eq!(files(csharp, indicator), 0, "unexpected {indicator}");
    }
    assert_eq!(csharp["counts"]["razor_files"], 1);
    assert_eq!(csharp["counts"]["async_functions"], 2);
    assert_eq!(csharp["counts"]["await_expressions"], 3);
    assert_eq!(csharp["attributes"]["api_controller"], 1);
}

#[test]
fn the_section_is_the_same_at_every_privacy_level() {
    for name in ["java-legacy-struts", "dotnet-legacy-wcf"] {
        let hashed = ecosystems(name, "hashed");
        assert_eq!(hashed, ecosystems(name, "aggregate"), "{name}");
    }
}

fn collect_keys(value: &Value, keys: &mut Vec<String>) {
    if let Value::Object(map) = value {
        for (key, child) in map {
            keys.push(key.clone());
            collect_keys(child, keys);
        }
    }
}

#[test]
fn ecosystems_hold_facts_not_verdicts() {
    let mut keys = Vec::new();
    for name in [
        "java-legacy-struts",
        "java-springboot",
        "dotnet-legacy-wcf",
        "aspnetcore-modern",
    ] {
        collect_keys(&ecosystems(name, "hashed"), &mut keys);
    }
    assert!(keys.len() > 40);
    for key in &keys {
        for word in [
            "threshold",
            "score",
            "grade",
            "label",
            "rating",
            "severity",
            "risk",
            "smell",
            "good",
            "bad",
            "warning",
            "verdict",
            "rank",
            "legacy",
            "modern",
            "outdated",
        ] {
            assert!(!key.contains(word), "verdict-like key `{key}`");
        }
    }
}
