//! Tests at the CLI seam: run the real binary against committed fixtures.
//!
//! Every later ticket adds fixtures under `fixtures/` and gets snapshot,
//! schema-validation and determinism checks for free. Regenerate the committed
//! schema with `cargo run -q -- schema > schema/codecensus-report.schema.json`.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";

fn codecensus() -> Command {
    Command::cargo_bin("codecensus").expect("binary builds")
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(fixtures_dir())
        .expect("fixtures dir")
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no fixtures found");
    names
}

/// Scan `root` with the default privacy level and a fixed salt.
fn scan_text(root: &Path) -> String {
    scan_with(root, &["--fixed-salt", "test-salt"])
}

/// Scan `root` with extra CLI args and return the raw report text.
fn scan_with(root: &Path, args: &[&str]) -> String {
    let out = tempfile::tempdir().unwrap();
    let mut cmd = codecensus();
    cmd.arg("scan");
    cmd.arg(root);
    cmd.arg("--out").arg(out.path());
    cmd.args(["--fixed-clock", FIXED_CLOCK]);
    cmd.args(args);
    cmd.assert().success();
    fs::read_to_string(out.path().join("codecensus-report.json")).expect("report written")
}

/// A scan root whose directory and file names are distinctive, so any leak
/// of a path segment is unambiguous.
fn leak_fixture() -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("AcmeBillingSystem")
        .tempdir()
        .unwrap();
    let nested = dir.path().join("PayrollModule").join("HrInternals");
    fs::create_dir_all(&nested).unwrap();
    fs::write(
        nested.join("SalaryCalculator.java"),
        "class SalaryCalculator {}\n",
    )
    .unwrap();
    fs::write(dir.path().join("QuarterlyBonusJob.php"), "<?php echo 1;\n").unwrap();
    dir
}

fn leak_segments(dir: &tempfile::TempDir) -> Vec<String> {
    let root_name = dir
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut segments = vec![root_name];
    segments.extend(
        [
            "PayrollModule",
            "HrInternals",
            "SalaryCalculator",
            "QuarterlyBonusJob",
        ]
        .map(String::from),
    );
    segments
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn published_schema() -> Value {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("schema/codecensus-report.schema.json"),
    )
    .expect("committed schema");
    serde_json::from_str(&text).unwrap()
}

#[test]
fn rust_scoped_paths_count_only_use_roots_and_declared_crates() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("src")).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n[dependencies]\nreqwest = \"0.12\"\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("src/main.rs"),
        "struct Agenda;\nimpl Agenda { fn new() -> Self { Agenda } }\n\
         fn main() {\n    let _ = Agenda::new();\n    let _ = reqwest::get(\"https://example.test\");\n}\n",
    )
    .unwrap();
    let report: Value = serde_json::from_str(&scan_text(dir.path())).unwrap();
    let touchpoints = &report["touchpoints"];
    // reqwest is a crate the scan's Cargo.toml declares, so its path counts
    // without a `use`, in main.rs as well as in the manifest.
    assert_eq!(touchpoints["http_clients"]["rust_http"]["files"], 2);
    // Agenda is a first-party type whose name is a short catalog prefix.
    assert_eq!(touchpoints["schedules"], serde_json::json!({}));
    assert_eq!(touchpoints["web_services"], serde_json::json!({}));
    assert_eq!(touchpoints["databases"], serde_json::json!({}));
}

#[test]
fn committed_schema_matches_generated_schema() {
    let output = codecensus().arg("schema").output().unwrap();
    assert!(output.status.success());
    let printed = String::from_utf8(output.stdout).unwrap();
    let committed = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("schema/codecensus-report.schema.json"),
    )
    .unwrap();
    assert_eq!(
        printed, committed,
        "schema/codecensus-report.schema.json is stale; regenerate it with: cargo run -q -- schema > schema/codecensus-report.schema.json"
    );
}

#[test]
fn ops_and_build_facts_are_counted_for_the_ops_fixture() {
    let report: Value =
        serde_json::from_str(&scan_text(&fixtures_dir().join("ops-facts"))).unwrap();
    let ops = &report["infra"]["ops"];
    assert_eq!(ops["observability"]["logging"], 2);
    assert_eq!(ops["observability"]["metrics"], 2);
    assert_eq!(ops["observability"]["tracing"], 2);
    assert_eq!(ops["observability"]["error_reporting"], 2);
    assert_eq!(ops["observability"]["alerting"], 1);
    assert_eq!(ops["observability"]["config_files"], 2);
    assert_eq!(ops["migrations"]["tools"], 3, "two words and a Flyway file");
    assert_eq!(report["infra"]["migration_tools"]["flyway"], 1);
    assert_eq!(ops["migrations"]["files"], 1);
    assert_eq!(ops["signing"]["android_signing_configs"], 1);
    assert_eq!(ops["signing"]["ios_export_options"], 1);
    assert_eq!(ops["signing"]["fastlane_configs"], 1);
    assert_eq!(ops["signing"]["code_signing_steps"], 1);
    assert_eq!(ops["signing"]["store_upload_settings"], 1);
    assert_eq!(ops["lint_format_configs"], 2);
    assert_eq!(ops["toolchain_pins"], 3);
    assert_eq!(ops["image_pinning"]["latest"], 2);
    assert_eq!(ops["image_pinning"]["tag"], 1);
    assert_eq!(ops["image_pinning"]["digest"], 1);
    assert_eq!(ops["ci_test_commands"], 2);
    // A repository without any ops files reports zeros, not absent fields.
    let empty: Value =
        serde_json::from_str(&scan_text(&fixtures_dir().join("mixed-small"))).unwrap();
    assert_eq!(empty["infra"]["ops"]["toolchain_pins"], 0);
}

#[test]
fn version_source_coverage_includes_unparsed_inputs_without_disclosing_paths() {
    let root = tempfile::tempdir().unwrap();
    let sub = root.path().join("sensitive-project-name");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("bun.lockb"), b"\0\0\0").unwrap();
    fs::write(sub.join("Cargo.lock"), "version = 3\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n").unwrap();
    for mode in ["plain", "hashed", "aggregate"] {
        let mut args = vec!["--privacy", mode];
        if mode == "plain" {
            args.push("--confirm-plain");
        }
        let raw = scan_with(root.path(), &args);
        let report = json(&raw);
        let sources = &report["inventory"]["version_sources"];
        assert_eq!(sources["bun_lockb"]["detected"], 1);
        assert_eq!(sources["cargo_lock"]["detected"], 1);
        if mode != "plain" {
            assert!(!raw.contains("sensitive-project-name"));
        }
        if mode == "aggregate" {
            assert!(sources["bun_lockb"]["contributing"].is_null());
            assert!(sources["cargo_lock"].get("files").is_none());
        } else {
            assert_eq!(sources["bun_lockb"]["contributing"], 0);
            assert_eq!(sources["cargo_lock"]["contributing"], 1);
        }
    }
}

#[test]
fn locked_packages_cover_every_lockfile_kind_with_direct_transitive_and_privacy() {
    let root = fixtures_dir().join("locked-packages");
    let plain: Value = serde_json::from_str(&scan_with(
        &root,
        &["--privacy", "plain", "--confirm-plain"][..],
    ))
    .unwrap();
    let locked = plain["dependencies"]["locked_packages"].as_array().unwrap();
    assert_eq!(locked.len(), 39);
    let kinds = [
        ("npm", "pkg:npm/lodash", "pkg:npm/@acme/secret-lib"),
        ("yarn_classic", "pkg:npm/lodash", "pkg:npm/@acme/widget"),
        ("yarn_berry", "pkg:npm/lodash", "pkg:npm/@acme/widget"),
        ("pnpm", "pkg:npm/lodash", "pkg:npm/@acme/private"),
        (
            "composer",
            "pkg:composer/monolog/monolog",
            "pkg:composer/acme/private-lib",
        ),
        ("pub", "pkg:pub/http", "pkg:pub/acme_private"),
        ("cargo", "pkg:cargo/serde", "pkg:cargo/acme-internal"),
        ("poetry", "pkg:pypi/django", "pkg:pypi/acme-private"),
        ("uv", "pkg:pypi/flask", "pkg:pypi/acme-private"),
        ("pipenv", "pkg:pypi/requests", "pkg:pypi/acme-private"),
        (
            "swift_pm",
            "pkg:swift/apple/swift-nio",
            "pkg:swift/acme-private",
        ),
        (
            "gradle_lock",
            "pkg:maven/com.google.guava/guava",
            "pkg:maven/com.acme/internal-lib",
        ),
        (
            "nuget_lock",
            "pkg:nuget/Newtonsoft.Json",
            "pkg:nuget/Acme.Internal",
        ),
    ];
    for (kind, public, private) in kinds {
        let direct = locked
            .iter()
            .find(|p| p["kind"] == kind && p["purl"] == public)
            .unwrap_or_else(|| panic!("no public direct package for {kind}"));
        assert_eq!(direct["direct"], true, "{kind} direct");
        assert!(
            direct.get("lockfile").is_some(),
            "{kind} lockfile id in plain"
        );
        let private = locked
            .iter()
            .find(|p| p["kind"] == kind && p["purl"] == private)
            .unwrap_or_else(|| panic!("no private package for {kind}"));
        assert_eq!(private["direct"], false, "{kind} transitive");
        let transitive = locked
            .iter()
            .filter(|p| p["kind"] == kind && p["direct"] == false)
            .count();
        assert!(transitive >= 1, "{kind} has a transitive package");
    }

    // Hashed: public packages keep clear names; private, workspace and path
    // packages are salted identifiers and no private name appears.
    let hashed_text = scan_with(&root, &[]);
    let hashed: Value = serde_json::from_str(&hashed_text).unwrap();
    assert!(
        !hashed_text.to_ascii_lowercase().contains("acme"),
        "private name leaked"
    );
    let records = hashed["dependencies"]["locked_packages"]
        .as_array()
        .unwrap();
    let lodash = records
        .iter()
        .find(|p| p["kind"] == "npm" && p["purl"] == "pkg:npm/lodash")
        .unwrap();
    assert_eq!(lodash["direct"], true);
    let hashed_purls = records
        .iter()
        .filter(|p| {
            let purl = p["purl"].as_str().unwrap();
            let last = purl.rsplit('/').next().unwrap();
            last.len() == 16 && last.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .count();
    assert_eq!(
        hashed_purls, 15,
        "private, workspace and path packages are hashed"
    );

    // Aggregate lists only the public packages: 24 of the 39.
    let aggregate: Value =
        serde_json::from_str(&scan_with(&root, &["--privacy", "aggregate"][..])).unwrap();
    let listed = aggregate["dependencies"]["locked_packages"]
        .as_array()
        .unwrap();
    assert_eq!(listed.len(), 24);
    for package in listed {
        assert!(
            package.get("lockfile").is_none(),
            "no lockfile id in aggregate"
        );
        let purl = package["purl"].as_str().unwrap();
        let last = purl.rsplit('/').next().unwrap();
        assert!(!(last.len() == 16 && last.bytes().all(|b| b.is_ascii_hexdigit())));
    }
}

#[test]
fn committed_summary_schema_matches_generated_schema() {
    let output = codecensus().args(["schema", "--summary"]).output().unwrap();
    assert!(output.status.success());
    let printed = String::from_utf8(output.stdout).unwrap();
    let committed = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("schema/codecensus-summary.schema.json"),
    )
    .unwrap();
    assert_eq!(
        printed, committed,
        "schema/codecensus-summary.schema.json is stale; regenerate it with: cargo run -q -- schema --summary > schema/codecensus-summary.schema.json"
    );
}

#[test]
fn version_prints_collector_and_schema_versions() {
    let output = codecensus().arg("version").output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        text,
        format!(
            "codecensus {}\nschema {}\n",
            env!("CARGO_PKG_VERSION"),
            codecensus::report::SCHEMA_VERSION
        )
    );
}

#[test]
fn version_flags_print_what_the_version_command_prints() {
    let command = codecensus().arg("version").output().unwrap();
    assert!(command.status.success());
    for flag in ["--version", "-V"] {
        let output = codecensus().arg(flag).output().unwrap();
        assert!(output.status.success(), "{flag}");
        assert_eq!(output.stdout, command.stdout, "{flag}");
        assert!(output.stderr.is_empty(), "{flag}");
    }
}

#[test]
fn fixture_reports_match_snapshots_and_validate_against_schema() {
    let validator = jsonschema::validator_for(&published_schema()).expect("schema compiles");
    for name in fixture_names() {
        let text = scan_text(&fixtures_dir().join(&name));
        let mut report: Value = serde_json::from_str(&text).unwrap();

        let errors: Vec<String> = validator
            .iter_errors(&report)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{name} violates the schema: {errors:?}");

        // The host differs between CI machines; everything else is fixed.
        report["meta"]["host_os_family"] = Value::String("<host>".into());
        // The same in every report, and new with every advisory dump.
        report["dependencies"]["public_catalog"] = Value::String("<public catalog>".into());
        insta::assert_json_snapshot!(name, report);
    }
}

#[test]
fn schema_validation_rejects_a_malformed_report() {
    let validator = jsonschema::validator_for(&published_schema()).unwrap();
    let text = scan_text(&fixtures_dir().join(fixture_names()[0].as_str()));
    let mut report: Value = serde_json::from_str(&text).unwrap();
    report["inventory"]["totals"]["files"] = Value::String("many".into());
    assert!(!validator.is_valid(&report));
}

#[test]
fn two_runs_produce_byte_identical_reports() {
    let root = fixtures_dir().join(fixture_names()[0].as_str());
    assert_eq!(scan_text(&root), scan_text(&root));
}

#[test]
fn report_contains_no_source_text_or_paths() {
    for name in fixture_names() {
        let root = fixtures_dir().join(&name);
        let text = scan_text(&root);
        assert!(
            !text.contains(root.to_string_lossy().as_ref()),
            "{name}: report leaks the scan root"
        );
        for (path, content) in walk_files(&root) {
            let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
            assert!(
                !text.contains(&file_name),
                "{name}: report leaks file name {file_name}"
            );
            for line in content.lines().map(str::trim).filter(|l| l.len() > 6) {
                assert!(
                    !text.contains(line),
                    "{name}: report leaks source line {line:?}"
                );
            }
        }
    }
}

#[test]
fn scan_of_missing_path_fails_without_writing_a_report() {
    let out = tempfile::tempdir().unwrap();
    let missing = out.path().join("does-not-exist");
    codecensus()
        .args(["scan"])
        .arg(&missing)
        .arg("--out")
        .arg(out.path().join("report"))
        .assert()
        .failure();
    assert!(!out.path().join("report").exists());
}

fn walk_files(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk_files(&path));
        } else {
            // Not every fixture is UTF-8: one is Shift-JIS.
            let content = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
            files.push((path, content));
        }
    }
    files
}

#[test]
fn default_privacy_is_hashed_and_recorded_in_meta() {
    let root = fixtures_dir().join(fixture_names()[0].as_str());
    let report = json(&scan_text(&root));
    assert_eq!(report["meta"]["privacy"], "hashed");
    let roots = report["inventory"]["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 1);
    let id = roots[0].as_str().unwrap();
    assert_eq!(id.len(), 16);
    assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn meta_records_each_privacy_level() {
    let root = fixtures_dir().join(fixture_names()[0].as_str());
    for (level, extra) in [
        ("aggregate", vec![]),
        ("hashed", vec![]),
        ("plain", vec!["--confirm-plain"]),
    ] {
        let mut args = vec!["--privacy", level];
        args.extend(extra);
        let report = json(&scan_with(&root, &args));
        assert_eq!(report["meta"]["privacy"], level);
    }
}

#[test]
fn hashed_ids_are_consistent_within_a_report_and_differ_across_salts() {
    let dir = leak_fixture();
    let a = scan_with(dir.path(), &["--fixed-salt", "salt-a"]);
    let b = scan_with(dir.path(), &["--fixed-salt", "salt-b"]);
    assert_ne!(a, b, "different salts must give different ids");

    // Two roots with the same directory name still get distinct ids in one report.
    let twin = tempfile::tempdir().unwrap();
    let twin_root = twin.path().join(dir.path().file_name().unwrap());
    fs::create_dir(&twin_root).unwrap();
    let out = tempfile::tempdir().unwrap();
    codecensus()
        .arg("scan")
        .arg(dir.path())
        .arg(&twin_root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", FIXED_CLOCK, "--fixed-salt", "salt-a"])
        .assert()
        .success();
    let report = json(&fs::read_to_string(out.path().join("codecensus-report.json")).unwrap());
    let roots = report["inventory"]["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 2);
    assert_ne!(roots[0], roots[1]);
    assert_eq!(roots[0], json(&a)["inventory"]["roots"][0]);
}

#[test]
fn random_salt_differs_between_scans() {
    let dir = leak_fixture();
    let scan = || scan_with(dir.path(), &[]);
    assert_ne!(scan(), scan());
}

#[test]
fn fixed_salt_gives_byte_identical_reports() {
    let dir = leak_fixture();
    let args = ["--fixed-salt", "same"];
    assert_eq!(scan_with(dir.path(), &args), scan_with(dir.path(), &args));
}

#[test]
fn salt_never_appears_in_output_or_logs() {
    let dir = leak_fixture();
    let out = tempfile::tempdir().unwrap();
    let output = codecensus()
        .arg("scan")
        .arg(dir.path())
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-salt", "SuperSecretSalt42"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let report = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    let logs = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    assert!(!report.contains("SuperSecretSalt42"));
    assert!(!logs.contains("SuperSecretSalt42"));
}

#[test]
fn hashed_and_aggregate_reports_leak_no_path_segment() {
    let dir = leak_fixture();
    for level in ["hashed", "aggregate"] {
        let text = scan_with(dir.path(), &["--privacy", level]);
        for segment in leak_segments(&dir) {
            assert!(!text.contains(&segment), "{level}: leaked {segment}");
        }
        for extension in ["Greeter.java", ".java", ".php"] {
            assert!(!text.contains(extension), "{level}: leaked {extension}");
        }
    }
}

#[test]
fn aggregate_drops_identifiers_but_keeps_totals() {
    let root = fixtures_dir().join(fixture_names()[0].as_str());
    let aggregate = json(&scan_with(&root, &["--privacy", "aggregate"]));
    let hashed = json(&scan_text(&root));
    assert_eq!(aggregate["inventory"]["roots"], serde_json::json!([]));
    assert_eq!(
        aggregate["inventory"]["totals"],
        hashed["inventory"]["totals"]
    );
}

#[test]
fn plain_emits_the_root_name_and_needs_confirmation() {
    let dir = leak_fixture();
    let text = scan_with(dir.path(), &["--privacy", "plain", "--confirm-plain"]);
    let root_name = dir
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(json(&text)["inventory"]["roots"][0], root_name.as_str());
}

#[test]
fn plain_without_confirmation_is_refused() {
    let dir = leak_fixture();
    let out = tempfile::tempdir().unwrap();
    let report_dir = out.path().join("report");
    let assert = codecensus()
        .arg("scan")
        .arg(dir.path())
        .arg("--out")
        .arg(&report_dir)
        .args(["--privacy", "plain"])
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    assert!(
        stderr.contains("--confirm-plain"),
        "unclear message: {stderr}"
    );
    assert!(!report_dir.exists());
}

const JAVA_FIXTURE: &str = "java-service";

fn java_root() -> PathBuf {
    fixtures_dir().join(JAVA_FIXTURE)
}

fn java_plain() -> Value {
    json(&scan_with(
        &java_root(),
        &["--privacy", "plain", "--confirm-plain"],
    ))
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
fn java_files_are_parsed_and_a_syntax_error_is_recorded_in_coverage() {
    let report = json(&scan_text(&java_root()));
    let coverage = &report["coverage"];
    assert_eq!(coverage["files_total"], 6);
    assert_eq!(coverage["parsed"], 6);
    assert_eq!(coverage["counted_only"], 0);
    assert_eq!(coverage["files_with_syntax_errors"], 1);
    let flagged: Vec<&Value> = coverage["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["syntax_errors"] == true)
        .collect();
    assert_eq!(flagged.len(), 1);
    assert_eq!(flagged[0]["status"], "parsed");
}

#[test]
fn java_metrics_report_raw_values_for_each_function_and_type() {
    let report = java_plain();
    let function = |name: &str| {
        let id = format!("src/main/java/com/acme/orders/OrderService.java#function:{name}");
        report["metrics"]["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == id.as_str())
            .unwrap_or_else(|| panic!("no function {name}"))
            .clone()
    };
    let reconcile = function("OrderService.reconcile(List<Order>,List<Order>,boolean)");
    assert_eq!(reconcile["parameters"], 3);
    assert_eq!(reconcile["cyclomatic"], 8);
    assert_eq!(reconcile["cognitive"], 18);
    assert_eq!(reconcile["max_nesting"], 4);
    assert_eq!(reconcile["length_lines"], 23);
    assert!(reconcile["halstead"]["total_operands"].as_u64().unwrap() > 0);
    // The anonymous class method is its own function.
    assert_eq!(
        function("OrderService.reporter().<anonymous1>.run()")["cognitive"],
        2
    );

    let types = report["metrics"]["types"].as_array().unwrap();
    let service = types
        .iter()
        .find(|t| t["id"] == "src/main/java/com/acme/orders/OrderService.java#type:OrderService")
        .unwrap();
    assert_eq!(service["methods"], 7);
    assert_eq!(service["fields"], 3);

    let java = &report["metrics"]["languages"]["Java"];
    assert_eq!(java["files"], 6);
    assert_eq!(java["functions"]["count"], 20);
    assert_eq!(java["functions"]["cognitive"]["max"], 18);
    assert_eq!(java["types"]["count"], 6);
}

#[test]
fn every_text_file_has_token_character_and_byte_counts() {
    let report = java_plain();
    let tokens = &report["tokens"];
    assert_eq!(tokens["tokenizer"], "o200k_base");
    let files = tokens["files"].as_array().unwrap();
    assert_eq!(files.len(), 6);
    let mut total = 0;
    for file in files {
        let t = file["tokens"].as_u64().unwrap();
        let c = file["chars"].as_u64().unwrap();
        let b = file["bytes"].as_u64().unwrap();
        assert!(t > 0 && t <= c && c <= b, "{file}");
        total += t;
    }
    assert_eq!(tokens["totals"]["tokens"], total);
    assert_eq!(tokens["totals"]["files"], 6);
    assert_eq!(tokens["languages"]["Java"]["files"], 6);
}

#[test]
fn hashed_and_aggregate_reports_leak_no_java_name() {
    let names = [
        "OrderService",
        "OrderController",
        "OrderRepository",
        "OrderStatus",
        "UnfinishedDraft",
        "reconcile",
        "summaries",
        "findById",
        "stillParses",
        "reporter",
        "anonymous",
        "acme",
        "orders",
        "withTotal",
    ];
    for level in ["hashed", "aggregate"] {
        let text = scan_with(&java_root(), &["--privacy", level]);
        for name in names {
            assert!(!text.contains(name), "{level}: leaked {name}");
        }
    }
}

#[test]
fn hashed_entity_ids_are_opaque_and_unique_and_aggregate_keeps_only_distributions() {
    let hashed = json(&scan_text(&java_root()));
    let plain = java_plain();
    let aggregate = json(&scan_with(&java_root(), &["--privacy", "aggregate"]));

    let ids = |report: &Value, section: &str| -> Vec<String> {
        report["metrics"][section]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["id"].as_str().unwrap().to_string())
            .collect()
    };
    for section in ["functions", "types"] {
        let hashed_ids = ids(&hashed, section);
        assert_eq!(hashed_ids.len(), ids(&plain, section).len());
        let unique: std::collections::BTreeSet<&String> = hashed_ids.iter().collect();
        assert_eq!(unique.len(), hashed_ids.len(), "{section} ids collide");
        for id in &hashed_ids {
            assert_eq!(id.len(), 16, "{id}");
            assert!(id.chars().all(|c| c.is_ascii_hexdigit()), "{id}");
        }
        assert_eq!(aggregate["metrics"][section], serde_json::json!([]));
    }
    // A function's file id is the file's own hashed id.
    let file_ids: Vec<&str> = hashed["inventory"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    for function in hashed["metrics"]["functions"].as_array().unwrap() {
        assert!(file_ids.contains(&function["file"].as_str().unwrap()));
    }
    // Distributions and token totals are the same at every level.
    assert_eq!(
        aggregate["metrics"]["languages"],
        hashed["metrics"]["languages"]
    );
    assert_eq!(aggregate["tokens"]["totals"], hashed["tokens"]["totals"]);
    assert_eq!(aggregate["tokens"]["files"], serde_json::json!([]));
    assert_eq!(aggregate["coverage"]["parsed"], 6);
}

#[test]
fn metrics_and_tokens_hold_facts_not_verdicts() {
    let report = json(&scan_text(&java_root()));
    let mut keys = Vec::new();
    collect_keys(&report, &mut keys);
    let verdicts = [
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
    ];
    for key in &keys {
        for word in verdicts {
            assert!(!key.contains(word), "verdict-like key `{key}`");
        }
    }
}

const GRAPH_FIXTURE: &str = "java-graph";

fn graph_root() -> PathBuf {
    fixtures_dir().join(GRAPH_FIXTURE)
}

fn graph_at(level: &str) -> Value {
    let args: Vec<&str> = match level {
        "plain" => vec!["--privacy", "plain", "--confirm-plain"],
        "hashed" => vec!["--fixed-salt", "test-salt"],
        _ => vec!["--privacy", level],
    };
    json(&scan_with(&graph_root(), &args))["graph"].clone()
}

fn edges_where(graph: &Value, kind: &str, status: &str) -> Vec<(String, Option<String>)> {
    graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == kind && e["status"] == status)
        .map(|e| {
            (
                e["from"].as_str().unwrap().to_string(),
                e["to"].as_str().map(String::from),
            )
        })
        .collect()
}

#[test]
fn java_graph_resolves_each_edge_kind_and_records_its_status() {
    let graph = graph_at("plain");
    let java = &graph["languages"]["Java"];
    assert_eq!(java["files"], 8);
    assert_eq!(
        java["nodes"],
        serde_json::json!({"file": 8, "type": 8, "package": 3, "external": 3})
    );
    assert_eq!(java["edges"]["total"], 13);
    assert_eq!(
        java["edges"]["by_status"],
        serde_json::json!({"internal": 8, "external": 4, "unresolved": 1})
    );
    assert_eq!(
        java["edges"]["by_kind"]["injects"],
        serde_json::json!({"internal": 2, "external": 0, "unresolved": 0})
    );

    let orders = "src/main/java/com/acme/orders";
    let service = format!("{orders}/OrderService.java#type:OrderService");
    // Same-package extends, on-demand import, annotation-declared injection.
    assert_eq!(
        edges_where(&graph, "extends", "internal"),
        [(
            service.clone(),
            Some(format!("{orders}/BaseService.java#type:BaseService"))
        )]
    );
    assert!(edges_where(&graph, "import", "internal").contains(&(
        format!("{orders}/OrderService.java"),
        Some("package:Java:com.acme.common".to_string())
    )));
    assert!(edges_where(&graph, "injects", "internal").contains(&(
        service.clone(),
        Some(format!(
            "{orders}/OrderRepository.java#type:OrderRepository"
        ))
    )));
    // A name nothing explains has no target.
    assert_eq!(
        edges_where(&graph, "implements", "unresolved"),
        [(service, None)]
    );
    // An external dependency points at a node of its own, in its own package.
    let external: Vec<String> = edges_where(&graph, "import", "external")
        .into_iter()
        .filter_map(|(_, to)| to)
        .collect();
    assert!(external.contains(&"external:Java:java.util".to_string()));
    assert!(external.contains(&"external:Java:javax.inject".to_string()));
}

#[test]
fn java_graph_has_a_known_file_cycle_and_package_cycle() {
    let graph = graph_at("plain");
    let java = &graph["languages"]["Java"];
    for level in ["file_level", "package_level"] {
        let cycles = &java[level]["cycles"];
        assert_eq!(cycles["cyclic_components"], 1, "{level}");
        assert_eq!(cycles["nodes_in_cycles"], 2, "{level}");
        assert_eq!(cycles["cyclic_sizes"]["max"], 2, "{level}");
    }
    assert_eq!(java["file_level"]["cycles"]["components"], 7);
    assert_eq!(java["package_level"]["cycles"]["components"], 2);
    assert_eq!(java["package_level"]["edges"], 4);
    assert_eq!(java["package_level"]["out_degree"]["max"], 2);
    assert_eq!(java["file_level"]["edges"], 7);
}

#[test]
fn graph_nodes_form_a_tree_and_edges_point_at_nodes() {
    let report = json(&scan_text(&graph_root()));
    let graph = &report["graph"];
    let nodes = graph["nodes"].as_array().unwrap();
    let ids: std::collections::BTreeSet<&str> =
        nodes.iter().map(|n| n["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), nodes.len(), "node ids collide");
    for id in &ids {
        assert_eq!(id.len(), 16, "{id}");
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()), "{id}");
    }
    for node in nodes {
        if let Some(parent) = node["parent"].as_str() {
            assert!(ids.contains(parent));
        }
    }
    for edge in graph["edges"].as_array().unwrap() {
        assert!(ids.contains(edge["from"].as_str().unwrap()));
        match edge["to"].as_str() {
            Some(to) => assert!(ids.contains(to)),
            None => assert_eq!(edge["status"], "unresolved"),
        }
    }
    // A type node has the same identifier as its metrics record.
    let type_nodes: Vec<&str> = nodes
        .iter()
        .filter(|n| n["kind"] == "type")
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    let metric_types: Vec<&str> = report["metrics"]["types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(type_nodes.len(), 8);
    for id in type_nodes {
        assert!(metric_types.contains(&id));
    }
    // A file node has the same identifier as its inventory record.
    let file_ids: Vec<&str> = report["inventory"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_str().unwrap())
        .collect();
    for node in nodes.iter().filter(|n| n["kind"] == "file") {
        assert!(file_ids.contains(&node["id"].as_str().unwrap()));
    }
}

#[test]
fn aggregate_graph_is_summary_statistics_only_and_matches_the_other_levels() {
    let aggregate = graph_at("aggregate");
    assert_eq!(aggregate["nodes"], serde_json::json!([]));
    assert_eq!(aggregate["edges"], serde_json::json!([]));
    assert_eq!(aggregate["languages"], graph_at("hashed")["languages"]);
    assert_eq!(aggregate["languages"], graph_at("plain")["languages"]);
    assert_eq!(aggregate["languages"]["Java"]["edges"]["total"], 13);
}

#[test]
fn hashed_and_aggregate_graphs_leak_no_package_or_class_name() {
    let names = [
        "acme",
        "orders",
        "billing",
        "common",
        "Invoice",
        "OrderService",
        "OrderRepository",
        "BaseService",
        "Auditable",
        "Archivable",
        "Strings",
        "springframework",
        "javax",
        "java.util",
        "Autowired",
    ];
    for level in ["hashed", "aggregate"] {
        // `ecosystems` keys are a closed vocabulary (`javax` is one); the
        // section has its own leak checks in `tests/canary.rs`.
        let mut report = json(&scan_with(&graph_root(), &["--privacy", level]));
        report["ecosystems"] = Value::Null;
        let text = report.to_string();
        for name in names {
            assert!(!text.contains(name), "{level}: leaked {name}");
        }
    }
}

#[test]
fn hashed_scan_wide_ids_are_stable_per_salt_and_differ_across_salts() {
    let ids = |salt: &str| -> Vec<String> {
        let report = json(&scan_with(&graph_root(), &["--fixed-salt", salt]));
        report["graph"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["kind"] == "package" || n["kind"] == "external")
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ids("one"), ids("one"));
    assert_eq!(ids("one").len(), 6);
    assert!(ids("one").iter().all(|id| !ids("two").contains(id)));
}

#[test]
fn graph_holds_facts_not_verdicts() {
    let report = json(&scan_text(&graph_root()));
    let mut keys = Vec::new();
    collect_keys(&report["graph"], &mut keys);
    for key in &keys {
        for word in [
            "score", "grade", "rating", "severity", "risk", "smell", "bad",
        ] {
            assert!(!key.contains(word), "verdict-like key `{key}`");
        }
    }
}

/// Writes `files` (relative path, content) under a fresh directory.
fn tree_root(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (rel, content) in files {
        let path = dir.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    dir
}

/// The report of a scan of `roots`, in the given order.
fn scan_roots(roots: &[&Path], args: &[&str]) -> Value {
    let out = tempfile::tempdir().unwrap();
    let mut cmd = codecensus();
    cmd.arg("scan");
    cmd.args(roots);
    cmd.arg("--out").arg(out.path());
    cmd.args(["--fixed-clock", FIXED_CLOCK, "--fixed-salt", "test-salt"]);
    cmd.args(args);
    cmd.assert().success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    json(&text)
}

/// The file that declares the graph node `id`, which may itself be a file.
fn declaring_file(graph: &Value, id: &str) -> String {
    let node = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == id)
        .expect("node exists");
    match node["kind"].as_str().unwrap() {
        "file" => id.to_string(),
        _ => node["parent"].as_str().unwrap().to_string(),
    }
}

const SHARED_INTERFACE: &str = "package p.b;\npublic interface BI {}\n";
const SHARED_WITH_LOCAL: &str =
    "package p.b;\npublic interface BI {}\nclass Local implements BI {}\n";

#[test]
fn java_type_declared_in_the_same_file_resolves_to_that_file_across_roots() {
    let a = tree_root(&[("p/b/BI.java", SHARED_INTERFACE)]);
    let c = tree_root(&[("p/b/BI.java", SHARED_WITH_LOCAL)]);
    for roots in [[a.path(), c.path()], [c.path(), a.path()]] {
        let report = scan_roots(&roots, &["--privacy", "hashed"]);
        let graph = &report["graph"];
        let implements: Vec<&Value> = graph["edges"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "implements")
            .collect();
        assert_eq!(implements.len(), 1);
        let edge = implements[0];
        assert_eq!(edge["status"], "internal");
        assert_eq!(
            declaring_file(graph, edge["from"].as_str().unwrap()),
            declaring_file(graph, edge["to"].as_str().unwrap()),
            "`Local implements BI` must point at the file that declares Local"
        );
        assert_eq!(
            graph["languages"]["Java"]["file_level"]["edges"], 0,
            "no edge crosses the two roots"
        );
    }
}

#[test]
fn java_duplicate_declarations_give_the_same_graph_in_either_root_order() {
    let a = tree_root(&[("p/b/BI.java", SHARED_INTERFACE)]);
    let c = tree_root(&[("p/b/BI.java", SHARED_WITH_LOCAL)]);
    let forward = scan_roots(&[a.path(), c.path()], &["--privacy", "hashed"]);
    let swapped = scan_roots(&[c.path(), a.path()], &["--privacy", "hashed"]);
    assert_eq!(forward["graph"]["languages"], swapped["graph"]["languages"]);
    assert_eq!(
        forward["graph"]["edges"].as_array().unwrap().len(),
        swapped["graph"]["edges"].as_array().unwrap().len()
    );
}

#[test]
fn java_name_declared_in_another_root_resolves_by_path_not_by_root_order() {
    // `Impl` has no `BI` in its own root. Of the two declarations elsewhere,
    // the smaller path (`p/b/BI.java`) wins whatever the root order.
    let near = tree_root(&[("p/b/BI.java", SHARED_INTERFACE)]);
    let far = tree_root(&[("z/BI.java", SHARED_INTERFACE)]);
    let user = tree_root(&[("Impl.java", "package p.b;\nclass Impl implements BI {}\n")]);
    let args = ["--privacy", "plain", "--confirm-plain"];
    let mut targets = Vec::new();
    for roots in [
        [near.path(), far.path(), user.path()],
        [far.path(), user.path(), near.path()],
        [user.path(), far.path(), near.path()],
    ] {
        let report = scan_roots(&roots, &args);
        let edge = report["graph"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["from"] == "Impl.java#type:Impl")
            .expect("Impl has an edge");
        targets.push(edge["to"].as_str().unwrap().to_string());
    }
    assert!(
        targets.iter().all(|t| t == "p/b/BI.java#type:BI"),
        "{targets:?}"
    );
}

#[test]
fn java_name_prefers_a_declaration_in_the_referencing_files_own_root() {
    // `Impl` and a `BI` share a root; the other root holds a `BI` at a path
    // that sorts first.
    let own = tree_root(&[
        ("z/BI.java", SHARED_INTERFACE),
        ("Impl.java", "package p.b;\nclass Impl implements BI {}\n"),
    ]);
    let other = tree_root(&[("a/BI.java", SHARED_INTERFACE)]);
    let args = ["--privacy", "plain", "--confirm-plain"];
    for roots in [[own.path(), other.path()], [other.path(), own.path()]] {
        let report = scan_roots(&roots, &args);
        let edge = report["graph"]["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["from"] == "Impl.java#type:Impl")
            .unwrap();
        assert_eq!(edge["to"], "z/BI.java#type:BI");
    }
}

fn graph_of(fixture: &str, level: &str) -> Value {
    let args: Vec<&str> = match level {
        "plain" => vec!["--privacy", "plain", "--confirm-plain"],
        "hashed" => vec!["--fixed-salt", "test-salt"],
        _ => vec!["--privacy", level],
    };
    json(&scan_with(&fixtures_dir().join(fixture), &args))["graph"].clone()
}

fn has_edge(graph: &Value, kind: &str, status: &str, from: &str, to: Option<&str>) -> bool {
    edges_where(graph, kind, status)
        .iter()
        .any(|(f, t)| f == from && t.as_deref() == to)
}

#[test]
fn csharp_graph_covers_usings_inheritance_partials_and_injection() {
    let graph = graph_of("csharp-graph", "plain");
    let cs = &graph["languages"]["C#"];
    assert_eq!(cs["files"], 13);
    assert_eq!(
        cs["nodes"],
        serde_json::json!({"file": 13, "type": 16, "package": 4, "external": 5})
    );
    assert_eq!(
        cs["edges"]["by_status"],
        serde_json::json!({"internal": 12, "external": 7, "unresolved": 2})
    );
    let billing = "src/Billing";
    let invoice = format!("{billing}/Invoice.cs");
    // Static and alias usings name the type; a global using reaches every file.
    assert!(has_edge(
        &graph,
        "import",
        "internal",
        &invoice,
        Some("src/Common/Strings.cs#type:Strings")
    ));
    assert!(has_edge(
        &graph,
        "import",
        "internal",
        &invoice,
        Some("src/Common/Currency.cs#type:Currency")
    ));
    assert!(has_edge(
        &graph,
        "extends",
        "internal",
        &format!("{invoice}#type:Invoice"),
        Some("src/Common/Auditable.cs#type:Auditable")
    ));
    // The two halves of a partial class are two type nodes; a reference from
    // the second half stays in its own file.
    assert!(has_edge(
        &graph,
        "extends",
        "internal",
        &format!("{billing}/Report.Totals.cs#type:SummaryReport"),
        Some(&format!("{billing}/Report.Totals.cs#type:Report"))
    ));
    // Injection: an interface of the scan only. Not the logger, the class or
    // the primitives.
    let service = format!("{billing}/InvoiceService.cs#type:InvoiceService");
    assert_eq!(
        edges_where(&graph, "injects", "internal")
            .iter()
            .filter(|(f, _)| *f == service)
            .count(),
        1
    );
    assert_eq!(cs["edges"]["by_kind"]["injects"]["internal"], 3);
    assert_eq!(cs["edges"]["by_kind"]["injects"]["external"], 0);
    // A missing type in a declared namespace and an unknown base are unresolved.
    assert_eq!(edges_where(&graph, "extends", "unresolved").len(), 2);
    assert!(has_edge(
        &graph,
        "import",
        "external",
        &invoice,
        Some("external:C#:System")
    ));
    // Cycle: Ping and Pong inject each other's interface.
    assert_eq!(cs["file_level"]["cycles"]["cyclic_components"], 1);
    assert_eq!(cs["file_level"]["cycles"]["nodes_in_cycles"], 2);
    assert_eq!(cs["package_level"]["nodes"], 4);
}

#[test]
fn js_graph_resolves_aliases_workspaces_and_never_evaluates_dynamic_imports() {
    let graph = graph_of("js-graph", "plain");
    let js = &graph["languages"]["JavaScript"];
    assert_eq!(js["files"], 11);
    assert_eq!(
        js["nodes"],
        serde_json::json!({"file": 11, "type": 4, "external": 5})
    );
    assert_eq!(
        js["edges"]["by_status"],
        serde_json::json!({"internal": 17, "external": 5, "unresolved": 3})
    );
    // Modules are files: no package level.
    assert_eq!(js["package_level"]["nodes"], 0);
    let index = "src/index.ts";
    for target in [
        "src/app/orders.ts",         // tsconfig paths, `@app/*`
        "src/lib/index.ts",          // tsconfig paths, exact `@lib`
        "src/lib/helper.ts",         // baseUrl
        "src/util/strings.js",       // package.json imports, `#util/*`
        "packages/ui/src/index.tsx", // workspace package
        "packages/ui/src/icon.tsx",  // workspace package subpath
        "src/legacy.cjs",            // require, and export-from
        "src/lazy.ts",               // dynamic import with a literal
    ] {
        assert!(
            has_edge(&graph, "import", "internal", index, Some(target)),
            "{target}"
        );
    }
    // Bare specifiers are external by package: a subpath does not make a new one.
    let external: Vec<String> = edges_where(&graph, "import", "external")
        .into_iter()
        .filter_map(|(_, to)| to)
        .collect();
    for package in ["react", "lodash", "@acme/internal-kit", "node"] {
        assert!(
            external.contains(&format!("external:JavaScript:{package}")),
            "{package}: {external:?}"
        );
    }
    // A template with a substitution, `require(variable)` and a missing file.
    assert_eq!(edges_where(&graph, "import", "unresolved").len(), 3);
    // A stylesheet is not code: no edge to it.
    assert!(!edges_where(&graph, "import", "internal")
        .iter()
        .any(|(_, to)| to.as_deref().is_some_and(|t| t.ends_with("styles.css"))));
    // Base classes resolve to the type in the imported module.
    assert!(has_edge(
        &graph,
        "extends",
        "internal",
        "src/app/orders.ts#type:Orders",
        Some("src/app/base.ts#type:Base")
    ));
    assert!(has_edge(
        &graph,
        "extends",
        "external",
        "src/app/orders.ts#type:Failure",
        Some("external:JavaScript:global")
    ));
    // `main.ts` and `orders.ts` import each other.
    assert_eq!(js["file_level"]["cycles"]["cyclic_components"], 1);
    assert_eq!(js["file_level"]["cycles"]["nodes_in_cycles"], 2);
}

#[test]
fn php_graph_covers_use_inheritance_traits_and_literal_includes() {
    let graph = graph_of("php-graph", "plain");
    let php = &graph["languages"]["PHP"];
    assert_eq!(php["files"], 9);
    assert_eq!(
        php["edges"]["by_status"],
        serde_json::json!({"internal": 18, "external": 4, "unresolved": 6})
    );
    let index = "public/index.php";
    // Literal includes, relative to the including file, also `__DIR__ .` and
    // `dirname(__FILE__) .`.
    for target in [
        "src/bootstrap.php",
        "src/helpers.php",
        "src/Models/User.php",
    ] {
        assert!(
            has_edge(&graph, "import", "internal", index, Some(target)),
            "{target}"
        );
    }
    // A variable, an interpolation, a missing file and an absolute path.
    let unresolved_includes = edges_where(&graph, "import", "unresolved")
        .iter()
        .filter(|(f, _)| f == index)
        .count();
    assert_eq!(unresolved_includes, 4);
    let user = "src/Models/User.php#type:User";
    assert!(has_edge(
        &graph,
        "implements",
        "internal",
        user,
        Some("src/Contracts/Auditable.php#type:Auditable")
    ));
    assert!(has_edge(
        &graph,
        "extends",
        "internal",
        user,
        Some("src/Traits/HasAudit.php#type:HasAudit")
    ));
    assert!(has_edge(
        &graph,
        "extends",
        "external",
        user,
        Some("external:PHP:Illuminate\\Database\\Eloquent")
    ));
    assert_eq!(php["file_level"]["cycles"]["cyclic_components"], 1);
}

#[test]
fn the_graph_summary_is_the_same_at_every_privacy_level_for_every_language() {
    for fixture in ["csharp-graph", "js-graph", "php-graph"] {
        let plain = graph_of(fixture, "plain");
        for level in ["hashed", "aggregate"] {
            let other = graph_of(fixture, level);
            assert_eq!(plain["languages"], other["languages"], "{fixture} {level}");
        }
        assert!(graph_of(fixture, "aggregate")["edges"]
            .as_array()
            .unwrap()
            .is_empty());
    }
}

/// The same name declared in two roots: a reference stays in its own file,
/// then its own root, and neither the file edges nor the summary depend on the
/// order the roots are given in.
#[test]
fn duplicate_names_across_two_roots_resolve_locally_in_any_root_order() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    // Root `a` declares the types. Root `c` declares them again, uses them in
    // the same file, and in a second file that must reach its own root's copy.
    write("a/p/IBase.cs", "namespace p;\npublic interface IBase {}\n");
    write(
        "c/p/IBase.cs",
        "namespace p;\npublic interface IBase {}\npublic class Local : IBase {}\n",
    );
    write(
        "c/p/User.cs",
        "namespace p;\npublic class User : IBase {}\n",
    );
    write("a/p/Base.php", "<?php\nnamespace p;\ninterface IBase {}\n");
    write(
        "c/p/Base.php",
        "<?php\nnamespace p;\ninterface IBase {}\nclass Local implements IBase {}\n",
    );
    write(
        "c/p/User.php",
        "<?php\nnamespace p;\nclass User implements IBase {}\n",
    );
    write("a/pkg/package.json", r#"{"name":"@x/lib"}"#);
    write("a/pkg/index.ts", "export class L {}\n");
    write("c/pkg/package.json", r#"{"name":"@x/lib"}"#);
    write("c/pkg/index.ts", "export class L {}\n");
    write("c/app/main.ts", "import '@x/lib';\nimport './util';\n");
    write("c/app/util.ts", "export const u = 1;\n");
    write("a/app/util.ts", "export const u = 2;\n");

    let run = |first: &str, second: &str| -> Value {
        let a = dir.path().join(first);
        let c = dir.path().join(second);
        let out = tempfile::tempdir().unwrap();
        codecensus()
            .arg("scan")
            .arg(&a)
            .arg(&c)
            .arg("--out")
            .arg(out.path())
            .args(["--fixed-clock", FIXED_CLOCK, "--fixed-salt", "s"])
            .assert()
            .success();
        json(&fs::read_to_string(out.path().join("codecensus-report.json")).unwrap())["graph"]
            .clone()
    };
    let ac = run("a", "c");
    let ca = run("c", "a");
    assert_eq!(ac["languages"], ca["languages"], "root order");
    // C# and PHP: `User` reaches its own root's interface and nothing else.
    // JavaScript: `main.ts` reaches its own root's package and `util.ts`.
    for (language, files, edges) in [("C#", 3, 1), ("PHP", 3, 1), ("JavaScript", 5, 2)] {
        let summary = &ac["languages"][language];
        assert_eq!(summary["files"], files, "{language}");
        assert_eq!(summary["file_level"]["edges"], edges, "{language}");
    }
}

/// Generated files can nest tens of thousands of levels deep. tree-sitter's
/// `Node::parent` costs the node's depth, so an extractor that asked it for
/// every `require` call or `dynamic` type took time quadratic in the nesting.
/// Both files here are wrapped well under 80 columns so the minified check
/// keeps them.
#[test]
fn deeply_nested_files_scan_in_linear_time() {
    const N: usize = 30_000;
    let dir = tempfile::tempdir().unwrap();
    let js = format!(
        "function f() {{\nreturn 0 ||\n{}0{};\n}}\n",
        "require('a') && (() =>\n".repeat(N),
        ")\n".repeat(N)
    );
    fs::write(dir.path().join("a.js"), js).unwrap();
    let cs = format!(
        "class A {{\nvoid F() {{\n{}{}}}\n}}\n",
        "{\ndynamic x;\n".repeat(N),
        "}\n".repeat(N)
    );
    fs::write(dir.path().join("A.cs"), cs).unwrap();

    let started = std::time::Instant::now();
    let report = json(&scan_with(dir.path(), &["--no-git"]));
    let took = started.elapsed();

    assert_eq!(report["coverage"]["parsed"], 2);
    assert_eq!(
        report["graph"]["languages"]["JavaScript"]["edges"]["total"],
        N
    );
    assert_eq!(
        report["invisible_logic"]["dynamic_code"]["csharp"]["dynamic_typing"],
        N
    );
    // The Windows debug runner took 22.6 s on a loaded machine, while a
    // quadratic extractor takes minutes, so 60 s keeps the check and does
    // not flake.
    assert!(took < std::time::Duration::from_secs(60), "took {took:?}");
}

/// Each `!` nests the syntax tree one level, so 200k of them are far deeper
/// than a default 2 MiB scan thread can walk by recursion. Without the
/// extractors' stack growth this aborted the whole scan with a stack
/// overflow. Lines are 80 columns so the minified check keeps both files.
#[test]
fn a_deep_not_chain_scans_with_default_stacks() {
    let nots = format!("{}\n", "!".repeat(79)).repeat(200_000 / 79);
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("A.java"),
        format!("class A {{\nboolean f(boolean a) {{\nreturn\n{nots}a;\n}}\n}}\n"),
    )
    .unwrap();
    fs::write(
        dir.path().join("a.js"),
        format!("function f(a) {{\nreturn (\n{nots}a);\n}}\n"),
    )
    .unwrap();

    let report = json(&scan_with(dir.path(), &["--no-git"]));

    assert_eq!(report["coverage"]["parsed"], 2);
}
