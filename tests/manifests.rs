//! Manifests and runtimes at the CLI seam: facts from the Maven, Gradle and
//! Ant fixtures, and what each privacy level may show of them.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

const MAVEN: &str = "maven-springboot";
const GRADLE: &str = "gradle-multiproject";
const ANT: &str = "struts-ant";

fn root(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn scan(name: &str, privacy: &[&str]) -> (String, Value) {
    scan_with_salt(name, "test-salt", privacy)
}

fn scan_with_salt(name: &str, salt: &str, privacy: &[&str]) -> (String, Value) {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root(name))
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", salt])
        .args(privacy)
        .assert()
        .success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_str(&text).unwrap();
    (text, json)
}

fn plain(name: &str) -> Value {
    scan(name, &["--privacy", "plain", "--confirm-plain"]).1
}

/// `(role, name, version status, version)` of every named dependency of a manifest.
fn declared(report: &Value, manifest: &str) -> Vec<(String, String, String, Option<String>)> {
    report["dependencies"]["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["manifest"] == manifest)
        .map(|d| {
            (
                d["role"].as_str().unwrap().to_string(),
                d["coordinate"]["name"].as_str().unwrap().to_string(),
                d["version"]["status"].as_str().unwrap().to_string(),
                d["version"]["value"].as_str().map(str::to_string),
            )
        })
        .collect()
}

fn find<'a>(
    list: &'a [(String, String, String, Option<String>)],
    name: &str,
) -> &'a (String, String, String, Option<String>) {
    list.iter()
        .find(|d| d.1 == name)
        .unwrap_or_else(|| panic!("no {name} in {list:?}"))
}

#[test]
fn maven_modules_properties_boms_and_runtimes_are_read_statically() {
    let report = plain(MAVEN);
    let modules = &report["dependencies"]["summary"]["modules"]["maven"];
    assert_eq!(modules["projects"], 4);
    assert_eq!(modules["with_parent"], 3);
    assert_eq!(modules["max_depth"], 1);
    assert_eq!(modules["children"]["max"], 3);

    let service = declared(&report, "orders-service/pom.xml");
    let status = |name: &str| {
        let d = find(&service, name);
        (d.2.as_str(), d.3.as_deref())
    };
    // From the in-scan bill of materials, with its own property resolved.
    assert_eq!(status("jackson-databind"), ("managed", Some("2.16.1")));
    // A property in the parent pom.
    assert_eq!(
        status("orders-core"),
        ("from_property", Some("1.4.0-SNAPSHOT"))
    );
    // Supplied by a parent and BOM outside the scan: not knowable here.
    assert_eq!(status("spring-boot-starter-web"), ("absent", None));
    assert_eq!(status("billing-sdk"), ("range", None));
    assert_eq!(status("postgresql"), ("unresolved", None));

    let root_pom = declared(&report, "pom.xml");
    assert_eq!(find(&root_pom, "spring-boot-starter-parent").0, "parent");
    assert_eq!(
        find(&root_pom, "spring-boot-starter-parent").3.as_deref(),
        Some("3.2.1")
    );
    assert_eq!(find(&root_pom, "orders-bom").0, "bom");
    assert_eq!(find(&root_pom, "mapstruct").0, "managed");

    let release = &report["runtimes"]["summary"]["java"];
    assert_eq!(release["release"]["17"], 1);
    assert_eq!(release["java_version_property"]["17"], 1);
}

#[test]
fn maven_private_dependency_indicators_count_what_is_not_public() {
    let report = plain(MAVEN);
    let summary = &report["dependencies"]["summary"];
    let indicators = &summary["private_dependency_indicators"];
    // `nexus` repository in the pom and in settings.xml.
    assert_eq!(indicators["custom_registries"], 2);
    assert_eq!(summary["registries"]["maven_central"], 1);
    // acme-commons (twice) and billing-sdk: not public, not declared in the scan.
    assert_eq!(indicators["not_public_dependencies"], 3);
    assert_eq!(indicators["not_public_namespaces"], 2);
    // orders-parent (x3), orders-bom and orders-core: the project's own.
    assert_eq!(indicators["declared_in_scan_dependencies"], 5);
}

#[test]
fn gradle_groovy_and_kotlin_dsl_are_read_without_evaluation() {
    let report = plain(GRADLE);
    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["manifests"]["gradle_groovy"], 2);
    assert_eq!(summary["manifests"]["gradle_kotlin"], 1);
    assert_eq!(summary["modules"]["gradle_kotlin"]["with_parent"], 1);
    assert_eq!(summary["modules"]["gradle_groovy"]["children"]["max"], 2);

    let app = declared(&report, "app/build.gradle.kts");
    assert_eq!(
        (
            find(&app, "resilience4j-spring-boot3").2.as_str(),
            find(&app, "resilience4j-spring-boot3").3.as_deref()
        ),
        ("from_property", Some("2.1.0"))
    );
    assert_eq!(find(&app, "spring-boot-dependencies").0, "bom");
    assert_eq!(
        find(&app, "org.springframework.boot").3.as_deref(),
        Some("3.1.5")
    );
    assert!(
        app.iter().all(|d| d.1 != "lib"),
        "project(...) is not a coordinate"
    );

    let build = declared(&report, "build.gradle");
    assert_eq!(find(&build, "spring-boot-gradle-plugin").0, "build_script");
    assert_eq!(
        find(&build, "spring-boot-gradle-plugin").3.as_deref(),
        Some("3.1.5")
    );

    let lib = declared(&report, "lib/build.gradle");
    assert_eq!(find(&lib, "ledger-core").2, "range");
    assert_eq!(find(&lib, "guava").3.as_deref(), Some("32.1.3-jre"));

    let java = &report["runtimes"]["summary"]["java"];
    assert_eq!(java["toolchain"]["17"], 1);
    assert_eq!(java["release"]["17"], 1);
    assert_eq!(java["source"]["1.8"], 1);
    assert_eq!(java["target"]["1.8"], 1);

    let indicators = &summary["private_dependency_indicators"];
    // The private repository in build.gradle, the Kotlin build and settings.
    assert_eq!(indicators["custom_registries"], 3);
    assert_eq!(indicators["local_file_dependencies"], 1);
    assert_eq!(summary["registries"]["local"], 1);
}

#[test]
fn ant_ivy_and_committed_jars_are_listed_by_name_and_version_or_counted() {
    let report = plain(ANT);
    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["manifests"]["ant"], 1);
    assert_eq!(summary["manifests"]["ivy"], 1);
    let indicators = &summary["private_dependency_indicators"];
    assert_eq!(indicators["committed_jars"], 7);
    assert_eq!(indicators["committed_jars_with_version"], 5);
    assert_eq!(indicators["custom_registries"], 1);

    let artifacts = report["dependencies"]["artifacts"].as_array().unwrap();
    let named: Vec<(String, String)> = artifacts
        .iter()
        .filter_map(|a| {
            Some((
                a["coordinate"]["name"].as_str()?.to_string(),
                a["version"].as_str()?.to_string(),
            ))
        })
        .collect();
    assert!(named.contains(&("struts-core".into(), "1.3.10".into())));
    assert!(named.contains(&("log4j".into(), "1.2.17".into())));
    // `legacyvendor.jar` and `ojdbc14.jar` have no version in the name.
    assert_eq!(
        artifacts.iter().filter(|a| a["version"].is_null()).count(),
        2
    );

    let java = &report["runtimes"]["summary"]["java"];
    assert_eq!(java["source"]["1.6"], 1, "a property in build.xml resolves");
    assert_eq!(java["target"]["1.6"], 1);
}

const INTERNAL_WORDS: &[&str] = &[
    "acme",
    "ledgerco",
    "legacyportal",
    "vendorx",
    "nexus",
    "portal-billing",
    "legacyvendor",
    "audit-client",
    "ledger-core",
    "orders-core",
    "orders-service",
];

#[test]
fn hashed_and_aggregate_name_public_coordinates_and_no_internal_one() {
    for fixture in [MAVEN, GRADLE, ANT] {
        for level in ["hashed", "aggregate"] {
            let (text, _) = scan(fixture, &["--privacy", level]);
            for word in INTERNAL_WORDS {
                assert!(
                    !text.to_lowercase().contains(word),
                    "{fixture} {level}: report leaks `{word}`"
                );
            }
        }
    }
    let (maven, _) = scan(MAVEN, &["--privacy", "hashed"]);
    assert!(maven.contains("spring-boot-starter-web"));
    let (gradle, _) = scan(GRADLE, &["--privacy", "aggregate"]);
    assert!(gradle.contains("resilience4j-spring-boot3"));
    let (ant, _) = scan(ANT, &["--privacy", "hashed"]);
    assert!(ant.contains("struts-core") && ant.contains("commons-lang"));
}

#[test]
fn an_internal_coordinate_is_a_stable_salted_identifier_in_hashed() {
    let (_, report) = scan(MAVEN, &["--privacy", "hashed"]);
    let commons: Vec<&Value> = report["dependencies"]["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| &d["coordinate"])
        .filter(|c| c["visibility"] == "not_public" && c["name"].is_null())
        .collect();
    assert!(!commons.is_empty());
    // acme-commons is declared twice and is one identifier.
    let ids: std::collections::BTreeSet<&str> =
        commons.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), 2, "acme-commons and billing-sdk");
    let (_, other_salt) = scan_with_salt(MAVEN, "other", &["--privacy", "hashed"]);
    let other: Vec<&str> = other_salt["dependencies"]["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["coordinate"]["id"].as_str())
        .collect();
    assert!(other.iter().all(|id| !ids.contains(id)));
}

#[test]
fn aggregate_lists_no_manifest_and_only_public_records_but_the_same_summary() {
    for fixture in [MAVEN, GRADLE, ANT] {
        let (_, hashed) = scan(fixture, &["--privacy", "hashed"]);
        let (_, aggregate) = scan(fixture, &["--privacy", "aggregate"]);
        assert_eq!(
            hashed["dependencies"]["summary"], aggregate["dependencies"]["summary"],
            "{fixture}"
        );
        assert_eq!(
            hashed["runtimes"]["summary"],
            aggregate["runtimes"]["summary"]
        );
        assert_eq!(
            aggregate["dependencies"]["manifests"],
            serde_json::json!([])
        );
        let records = aggregate["dependencies"]["dependencies"]
            .as_array()
            .unwrap();
        assert!(records
            .iter()
            .all(|d| d["manifest"].is_null() && !d["coordinate"]["name"].is_null()));
        assert!(aggregate["dependencies"]["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["file"].is_null() && !a["coordinate"]["name"].is_null()));
    }
}

fn collect_keys(value: &Value, keys: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                keys.push(key.clone());
                collect_keys(inner, keys);
            }
        }
        Value::Array(items) => items.iter().for_each(|i| collect_keys(i, keys)),
        _ => {}
    }
}

#[test]
fn dependencies_and_runtimes_hold_facts_not_verdicts_or_vulnerability_data() {
    for fixture in [MAVEN, GRADLE, ANT] {
        let report = plain(fixture);
        let mut keys = Vec::new();
        collect_keys(&report["dependencies"], &mut keys);
        collect_keys(&report["runtimes"], &mut keys);
        for key in &keys {
            for word in [
                "score",
                "grade",
                "rating",
                "severity",
                "risk",
                "smell",
                "bad",
                "cve",
                "vuln",
                "eol",
                "end_of_life",
                "outdated",
                "deprecated",
                "supported",
            ] {
                assert!(!key.contains(word), "{fixture}: verdict-like key `{key}`");
            }
        }
    }
}
