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

const WEBFORMS: &str = "dotnet-webforms";
const DOTNET8: &str = "dotnet8-solution";
const CRA: &str = "react-cra";
const VITE: &str = "react-vite-workspaces";
const LARAVEL: &str = "laravel";
const PHP5: &str = "php5-legacy-composer";
const NEW_FIXTURES: &[&str] = &[WEBFORMS, DOTNET8, CRA, VITE, LARAVEL, PHP5];

/// Every dependency of a build system, as `(name, status, value, min, max)`;
/// a hidden coordinate has the name `#`.
type Versioned = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn versions(report: &Value, build_system: &str) -> Vec<Versioned> {
    let text = |v: &Value| v.as_str().map(str::to_string);
    report["dependencies"]["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["build_system"] == build_system)
        .map(|d| {
            (
                d["coordinate"]["name"].as_str().unwrap_or("#").to_string(),
                d["version"]["status"].as_str().unwrap().to_string(),
                text(&d["version"]["value"]),
                text(&d["version"]["min"]),
                text(&d["version"]["max"]),
            )
        })
        .collect()
}

fn runtime_versions(report: &Value, platform: &str, kind: &str) -> Vec<String> {
    report["runtimes"]["summary"][platform][kind]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

#[test]
fn dotnet_framework_webforms_reads_legacy_projects_packages_config_and_dlls() {
    let report = plain(WEBFORMS);
    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["manifests"]["dotnet_legacy"], 2);
    assert_eq!(summary["manifests"]["dotnet_solution"], 1);
    assert_eq!(summary["manifests"]["packages_config"], 1);
    let modules = &summary["modules"];
    // The solution lists both projects; the web project references the data one.
    assert_eq!(modules["dotnet_solution"]["references"], 2);
    assert_eq!(modules["dotnet_solution"]["references_in_scan"], 2);
    assert_eq!(modules["dotnet_legacy"]["references"], 1);
    assert_eq!(modules["dotnet_legacy"]["references_in_scan"], 1);
    assert_eq!(modules["packages_config"]["with_parent"], 1);

    assert_eq!(
        runtime_versions(&report, "dotnet", "net_framework"),
        ["4.5.2"]
    );
    assert_eq!(
        report["runtimes"]["summary"]["dotnet"]["net_framework"]["4.5.2"],
        2
    );

    let deps = versions(&report, "packages_config");
    let json = deps.iter().find(|d| d.0 == "Newtonsoft.Json").unwrap();
    assert_eq!(
        (json.1.as_str(), json.2.as_deref()),
        ("literal", Some("9.0.1"))
    );
    assert_eq!(report["dependencies"]["summary"]["by_scope"]["dev"], 1);

    let indicators = &summary["private_dependency_indicators"];
    assert_eq!(indicators["committed_dlls"], 2);
    assert_eq!(
        indicators["local_file_dependencies"], 1,
        "a HintPath outside packages"
    );
    assert_eq!(
        indicators["not_public_dependencies"], 1,
        "Contoso.Shared.Billing"
    );
    let dlls: Vec<&Value> = report["dependencies"]["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["kind"] == "dll")
        .collect();
    assert_eq!(dlls.len(), 2);
    assert!(dlls.iter().all(|a| a["version"].is_null()));
}

#[test]
fn dotnet8_solution_resolves_central_packages_properties_and_ranges() {
    let report = plain(DOTNET8);
    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["manifests"]["dotnet_sdk"], 3);
    assert_eq!(summary["manifests"]["dotnet_props"], 2);
    assert_eq!(summary["modules"]["dotnet_sdk"]["references"], 3);
    assert_eq!(
        summary["modules"]["dotnet_sdk"]["references_in_scan"], 2,
        "one reference points at a project that is not in the scan"
    );

    let api = versions(&report, "dotnet_sdk");
    let find = |name: &str, status: &str| {
        api.iter()
            .find(|d| d.0 == name && d.1 == status)
            .unwrap_or_else(|| panic!("no {name} {status} in {api:?}"))
            .clone()
    };
    assert_eq!(
        find("Microsoft.EntityFrameworkCore", "managed")
            .2
            .as_deref(),
        Some("8.0.4")
    );
    assert_eq!(find("Serilog", "managed").2.as_deref(), Some("3.1.1"));
    assert_eq!(
        find("Swashbuckle.AspNetCore", "literal").2.as_deref(),
        Some("6.5.0")
    );
    let polly = find("Polly", "range");
    assert_eq!(
        (polly.3.as_deref(), polly.4.as_deref()),
        (Some("8.2.0"), Some("9.0.0"))
    );
    let xunit = find("xunit", "range");
    assert_eq!(
        (xunit.3.as_deref(), xunit.4.as_deref()),
        (Some("2.7"), Some("2.8"))
    );
    let props = versions(&report, "dotnet_props");
    assert!(props
        .iter()
        .any(|d| d.0 == "Serilog" && d.1 == "from_property"));

    assert_eq!(summary["by_scope"]["test"], 2);
    assert_eq!(summary["registries"]["nuget"], 1);
    assert_eq!(summary["registries"]["custom"], 1);
    assert_eq!(
        summary["private_dependency_indicators"]["custom_registries"],
        1
    );

    let targets = &report["runtimes"]["summary"]["dotnet"];
    assert_eq!(targets["net"]["8.0"], 3, "from Directory.Build.props");
    assert_eq!(
        targets["net_standard"]["2.0"], 1,
        "one of two TargetFrameworks"
    );
}

#[test]
fn npm_projects_read_dependency_kinds_ranges_engines_and_lockfiles() {
    let report = plain(CRA);
    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["manifests"]["npm"], 1);
    assert_eq!(summary["lockfiles"]["npm"], 1);
    let manifest = &report["dependencies"]["manifests"][0];
    assert_eq!(manifest["lockfiles"][0]["kind"], "npm");
    assert_eq!(manifest["lockfiles"][0]["packages"], 3);
    let deps = versions(&report, "npm");
    let react = deps.iter().find(|d| d.0 == "react").unwrap();
    assert_eq!(
        (react.1.as_str(), react.3.as_deref(), react.4.as_deref()),
        ("range", Some("18.2.0"), Some("19")),
        "^18.2.0"
    );
    let scripts = deps.iter().find(|d| d.0 == "react-scripts").unwrap();
    assert_eq!(
        (scripts.1.as_str(), scripts.2.as_deref()),
        ("literal", Some("5.0.1"))
    );
    assert!(
        deps.iter().any(|d| d.0 == "@testing-library/react"),
        "a scoped public row"
    );
    assert_eq!(
        runtime_versions(&report, "node", "constraint_min"),
        ["16.0.0"]
    );
    assert!(runtime_versions(&report, "node", "constraint_max").is_empty());
}

#[test]
fn npm_workspaces_scopes_local_packages_and_registries() {
    let report = plain(VITE);
    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["manifests"]["npm"], 3);
    assert_eq!(
        summary["modules"]["npm"]["with_parent"], 2,
        "apps/web and packages/ui"
    );
    assert_eq!(summary["lockfiles"]["yarn_classic"], 1);
    for (scope, count) in [("compile", 6), ("dev", 5), ("peer", 1), ("optional", 1)] {
        assert_eq!(summary["by_scope"][scope], count, "{scope}");
    }
    assert_eq!(
        summary["by_version_status"]["local"], 2,
        "workspace:* and file:"
    );
    // A scoped internal package is named only in plain; the workspace member is
    // declared in the scan.
    assert_eq!(summary["by_visibility"]["declared_in_scan"], 1);
    let indicators = &summary["private_dependency_indicators"];
    assert_eq!(
        indicators["custom_registries"], 2,
        "the scoped .npmrc line and publishConfig"
    );
    assert_eq!(summary["registries"]["npmjs"], 1);
    let ceiling = runtime_versions(&report, "node", "constraint_max");
    assert!(
        ceiling.is_empty(),
        "`^18.17.0 || >=20` has no ceiling: {ceiling:?}"
    );
    assert_eq!(
        runtime_versions(&report, "node", "constraint_min"),
        ["18.17.0"]
    );
}

#[test]
fn composer_projects_read_require_dev_php_constraint_repositories_and_lock() {
    let report = plain(LARAVEL);
    let summary = &report["dependencies"]["summary"];
    assert_eq!(summary["manifests"]["composer"], 1);
    assert_eq!(
        summary["by_scope"]["compile"], 3,
        "php and ext-json are not packages"
    );
    assert_eq!(summary["by_scope"]["dev"], 4);
    assert_eq!(summary["lockfiles"]["composer"], 1);
    assert_eq!(
        report["dependencies"]["manifests"][0]["lockfiles"][0]["packages"],
        5
    );
    assert_eq!(runtime_versions(&report, "php", "constraint_min"), ["8.2"]);
    assert_eq!(runtime_versions(&report, "php", "constraint_max"), ["9"]);
    let deps = versions(&report, "composer");
    let framework = deps.iter().find(|d| d.0 == "laravel/framework").unwrap();
    assert_eq!(
        (
            framework.1.as_str(),
            framework.3.as_deref(),
            framework.4.as_deref()
        ),
        ("range", Some("11.0"), Some("12"))
    );

    let legacy = plain(PHP5);
    let summary = &legacy["dependencies"]["summary"];
    assert_eq!(summary["registries"]["vcs"], 1);
    assert_eq!(summary["registries"]["local"], 1, "a path repository");
    assert_eq!(summary["registries"]["custom"], 1);
    assert!(
        summary["registries"]["packagist"].is_null(),
        "`packagist.org: false` declares nothing"
    );
    assert_eq!(
        runtime_versions(&legacy, "php", "constraint_min"),
        ["5.3.3"]
    );
    assert_eq!(runtime_versions(&legacy, "php", "constraint_max"), ["5.7"]);
    let deps = versions(&legacy, "composer");
    let master = deps
        .iter()
        .find(|d| d.1 == "range" && d.3.is_none() && d.4.is_none());
    assert!(
        master.is_some(),
        "`dev-master` follows a branch: a range with no bounds"
    );
    let monolog = deps.iter().find(|d| d.0 == "monolog/monolog").unwrap();
    assert_eq!(
        (monolog.3.as_deref(), monolog.4.as_deref()),
        (Some("1"), Some("2"))
    );
    let either = deps.iter().find(|d| d.3.as_deref() == Some("2.1")).unwrap();
    assert_eq!(either.4.as_deref(), Some("4"), "`^2.1 || ^3.0` is the hull");
}

/// A version is a number or nothing: no free text can reach the Report through
/// a constraint, in any privacy level.
#[test]
fn constraint_text_never_reaches_the_report_only_numbers_do() {
    let number = |s: &str| {
        !s.is_empty()
            && s.starts_with(|c: char| c.is_ascii_digit())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
    };
    for fixture in NEW_FIXTURES {
        for level in [
            &["--privacy", "plain", "--confirm-plain"][..],
            &["--privacy", "hashed"][..],
        ] {
            let (_, report) = scan(fixture, level);
            for dep in report["dependencies"]["dependencies"].as_array().unwrap() {
                let version = &dep["version"];
                for key in ["value", "min", "max"] {
                    if let Some(text) = version[key].as_str() {
                        assert!(number(text), "{fixture}: {key} {text:?}");
                    }
                }
                let status = version["status"].as_str().unwrap();
                if matches!(status, "local" | "external" | "unresolved" | "absent") {
                    assert!(
                        version["value"].is_null() && version["min"].is_null(),
                        "{fixture}: {status} carries no version"
                    );
                }
            }
        }
    }
}

#[test]
fn internal_ids_scopes_vendors_and_hosts_stay_out_of_hashed_and_aggregate() {
    let internal = [
        "contoso",
        "fabrikam",
        "zenith",
        "initech",
        "inventory-dashboard",
        "ledger-client",
        "pkgs.",
        "corp.",
        "s3cret",
        "npm_secret",
        "hunter2",
        "left-pad",
    ];
    for fixture in NEW_FIXTURES {
        for level in ["hashed", "aggregate"] {
            let (text, _) = scan(fixture, &["--privacy", level]);
            let lower = text.to_ascii_lowercase();
            for word in internal {
                assert!(!lower.contains(word), "{fixture} {level}: leaks {word}");
            }
        }
        // A registry host and a token are dropped even in plain.
        let (text, _) = scan(fixture, &["--privacy", "plain", "--confirm-plain"]);
        let lower = text.to_ascii_lowercase();
        for secret in [
            "pkgs.",
            "corp.",
            "s3cret",
            "npm_secret",
            "hunter2",
            "git.initech.example",
        ] {
            assert!(!lower.contains(secret), "{fixture} plain: keeps {secret}");
        }
    }
}

#[test]
fn a_groupless_jar_is_a_public_artifact_only_when_the_jar_name_is_exact() {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    fs::create_dir_all(&lib).unwrap();
    for name in [
        "core-1.0.jar",
        "util-2.1.jar",
        "commons-lang-2.6.jar",
        "log4j-1.2.17.jar",
    ] {
        fs::write(lib.join(name), b"PK\x03\x04\0\0not text\0\0").unwrap();
    }
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(dir.path())
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z", "--fixed-salt", "s"])
        .args(["--privacy", "hashed"])
        .assert()
        .success();
    let report: Value = serde_json::from_str(
        &fs::read_to_string(out.path().join("codecensus-report.json")).unwrap(),
    )
    .unwrap();
    let named: Vec<&str> = report["dependencies"]["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["coordinate"]["name"].as_str())
        .collect();
    assert!(
        named.contains(&"commons-lang") && named.contains(&"log4j"),
        "{named:?}"
    );
    assert!(
        !named.contains(&"core") && !named.contains(&"util"),
        "`core-1.0.jar` is not the public artifact `core`: {named:?}"
    );
    assert_eq!(
        report["dependencies"]["summary"]["private_dependency_indicators"]["committed_jars"],
        4
    );
}

/// A hand-built npm tree: popular names under catalog keys whose spec points
/// somewhere other than the public registry, plus one real public control and
/// one in-scan workspace package. Every planted client string contains `qzx`.
fn foreign_source_tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| {
        let path = dir.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write(
        "package.json",
        r#"{"name":"qzxroot","private":true,"workspaces":["packages/*"],"dependencies":{
  "react":"npm:qzxfork@^1",
  "lodash":"npm:@qzxcorp/lodash@^4",
  "express":"git+https://git.qzxcorp.example/x/express.git#main",
  "axios":"github:qzxcorp/axios",
  "chalk":"qzxcorp/chalk",
  "dayjs":"https://qzxcorp.example/dayjs-1.0.0.tgz",
  "uuid":"file:../qzx-uuid",
  "debug":"link:../qzx-debug",
  "commander":"workspace:*",
  "@qzxcorp/ws":"workspace:*",
  "typescript":"^5.4.0"
}}"#,
    );
    write(
        "packages/ws/package.json",
        r#"{"name":"@qzxcorp/ws","version":"1.0.0"}"#,
    );
    dir
}

fn scan_tree(dir: &Path, privacy: &[&str]) -> (String, Value) {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(dir)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "test-salt"])
        .args(privacy)
        .assert()
        .success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_str(&text).unwrap();
    (text, json)
}

#[test]
fn npm_alias_git_tarball_and_file_sources_under_catalog_keys_are_not_public() {
    let tree = foreign_source_tree();
    let (_, report) = scan_tree(tree.path(), &["--privacy", "plain", "--confirm-plain"]);
    let deps = report["dependencies"]["dependencies"].as_array().unwrap();
    let get = |name: &str| {
        deps.iter()
            .find(|d| d["coordinate"]["name"] == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let expect = [
        ("react", "external"),
        ("lodash", "external"),
        ("express", "external"),
        ("axios", "external"),
        ("chalk", "external"),
        ("dayjs", "external"),
        ("uuid", "local"),
        ("debug", "local"),
        ("commander", "local"),
    ];
    for (name, status) in expect {
        let d = get(name);
        assert_eq!(d["coordinate"]["visibility"], "not_public", "{name}");
        assert_eq!(d["version"]["status"], status, "{name}");
    }
    let ws = get("ws");
    assert_eq!(ws["coordinate"]["visibility"], "declared_in_scan");
    assert_eq!(get("typescript")["coordinate"]["visibility"], "public");

    let summary = &report["dependencies"]["summary"];
    let indicators = &summary["private_dependency_indicators"];
    assert_eq!(indicators["not_public_dependencies"], expect.len());
    assert_eq!(indicators["declared_in_scan_dependencies"], 1);
    assert_eq!(summary["by_visibility"]["public"], 1);
}

#[test]
fn foreign_source_text_never_reaches_hashed_or_aggregate() {
    let tree = foreign_source_tree();
    for level in ["hashed", "aggregate"] {
        let (text, _) = scan_tree(tree.path(), &["--privacy", level]);
        assert!(
            !text.to_ascii_lowercase().contains("qzx"),
            "{level} leaks planted client text"
        );
    }
}
