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
fn cra_class_component_fixture_shows_classes_jquery_commonjs_and_cra() {
    let js = &ecosystems("react-cra-classes", "hashed")["js"];
    for indicator in ["react", "jquery", "cra"] {
        assert!(files(js, indicator) > 0, "no {indicator}: {js}");
    }
    for indicator in ["vite", "redux", "webpack"] {
        assert_eq!(files(js, indicator), 0, "unexpected {indicator}");
    }
    assert_eq!(js["react_majors"]["16"], 1);
    assert_eq!(js["counts"]["class_components"], 3);
    assert_eq!(js["counts"]["function_components"], 1);
    assert_eq!(js["counts"]["js_files"], 3);
    assert!(js["counts"].get("ts_files").is_none());
    assert_eq!(js["modules"]["commonjs"], 2);
    assert_eq!(js["modules"]["esm"], 1);
    // `$` and `jQuery` calls and an import in the sources, and the script tag.
    assert_eq!(js["indicators"]["jquery"]["evidence"], 7);
    assert!(js["hooks"].as_object().unwrap().is_empty());
}

#[test]
fn vite_ts_fixture_shows_hooks_redux_toolkit_and_any() {
    let js = &ecosystems("react-vite-ts", "hashed")["js"];
    for indicator in ["react", "redux", "redux_toolkit", "vite"] {
        assert!(files(js, indicator) > 0, "no {indicator}: {js}");
    }
    for indicator in ["cra", "jquery", "webpack"] {
        assert_eq!(files(js, indicator), 0, "unexpected {indicator}");
    }
    assert_eq!(js["react_majors"]["18"], 1);
    for (hook, n) in [
        ("use_state", 1),
        ("use_effect", 1),
        ("use_memo", 1),
        ("use_callback", 1),
        ("use_ref", 1),
        ("custom", 2),
    ] {
        assert_eq!(js["hooks"][hook], n, "{hook}");
    }
    assert_eq!(js["counts"]["ts_files"], 5);
    assert_eq!(js["counts"]["any_types"], 4);
    assert_eq!(js["counts"]["function_components"], 1);
    assert!(js["counts"].get("class_components").is_none());
    assert_eq!(js["modules"]["esm"], 5);
    assert!(js["modules"].get("commonjs").is_none());
}

#[test]
fn php5_procedural_fixture_shows_removed_apis_superglobals_and_no_framework() {
    let php = &ecosystems("php5-procedural", "hashed")["php"];
    assert!(php["indicators"].as_object().unwrap().is_empty());
    for (api, n) in [
        ("mysql", 5),
        ("ereg", 1),
        ("split", 1),
        ("each", 1),
        ("create_function", 1),
        ("mcrypt", 1),
        ("magic_quotes", 1),
    ] {
        assert_eq!(php["removed_apis"][api], n, "{api}");
    }
    for sg in ["get", "request", "cookie", "session", "server", "globals"] {
        assert_eq!(php["superglobals"][sg], 1, "{sg}");
    }
    let counts = &php["counts"];
    assert_eq!(counts["procedural_functions"], 8);
    assert!(counts.get("methods").is_none());
    assert_eq!(counts["eval"], 1);
    assert_eq!(counts["dynamic_includes"], 1);
    assert_eq!(counts["short_open_tags"], 1);
    assert_eq!(counts["global_statements"], 1);
}

#[test]
fn laravel_and_wordpress_fixtures_show_their_framework() {
    let laravel = &ecosystems("laravel", "hashed")["php"];
    assert_eq!(files(laravel, "laravel"), 2);
    assert_eq!(laravel["counts"]["methods"], 2);
    assert_eq!(laravel["counts"]["types"], 2);
    assert!(laravel["removed_apis"].as_object().unwrap().is_empty());
    for other in ["symfony", "wordpress", "codeigniter"] {
        assert_eq!(files(laravel, other), 0, "unexpected {other}");
    }
    let wp = &ecosystems("php-wordpress", "hashed")["php"];
    assert_eq!(files(wp, "wordpress"), 2);
    assert_eq!(wp["indicators"]["wordpress"]["evidence"], 4);
    assert_eq!(wp["superglobals"]["post"], 1);
    assert_eq!(files(wp, "laravel"), 0);
}

#[test]
fn the_section_is_the_same_at_every_privacy_level() {
    for name in [
        "java-legacy-struts",
        "dotnet-legacy-wcf",
        "react-cra-classes",
        "react-vite-ts",
        "php5-procedural",
        "php-wordpress",
    ] {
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
        "react-cra-classes",
        "react-vite-ts",
        "php5-procedural",
        "php-wordpress",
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
