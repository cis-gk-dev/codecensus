//! Invisible-logic facts at the CLI seam: the SQL fixture and the mixed
//! language fixture give the expected counts, the section is the same at every
//! privacy level, and it holds facts, not text.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{json, Value};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn section(name: &str, privacy: &str) -> Value {
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command
        .arg("scan")
        .arg(fixture(name))
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "test-salt", "--privacy", privacy]);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    command.assert().success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    let mut report: Value = serde_json::from_str(&text).unwrap();
    report["invisible_logic"].take()
}

#[test]
fn sql_fixture_counts_ddl_and_routines_by_dialect() {
    let sql = &section("invisible-sql", "hashed")["sql"];
    assert_eq!(sql["files"], 5);
    assert_eq!(
        sql["ddl"],
        json!({
            "create_table": 4,
            "create_view": 4,
            "create_index": 2,
            "create_sequence": 2,
            "create_synonym": 2
        })
    );
    assert_eq!(
        sql["routines"],
        json!({
            "tsql": { "procedure": 1, "function": 1, "trigger": 1 },
            "pl_sql": { "procedure": 1, "function": 1, "package": 2, "trigger": 1 },
            "pl_pgsql": { "function": 2, "trigger": 1 },
            "mysql": { "procedure": 1, "function": 1, "trigger": 2 }
        })
    );
}

#[test]
fn language_fixture_counts_embedded_sql_and_dynamic_code() {
    let s = section("invisible-logic", "hashed");
    assert_eq!(s["embedded_sql"]["java"]["literals"], 3);
    assert_eq!(
        s["embedded_sql"]["java"]["query_apis"],
        json!({ "jpa_query_annotation": 1, "mybatis_annotation": 1, "jdbc_statement": 2 })
    );
    assert_eq!(s["embedded_sql"]["csharp"]["literals"], 5);
    assert_eq!(
        s["embedded_sql"]["csharp"]["query_apis"],
        json!({ "dapper": 2, "ef_raw_sql": 2, "ado_net_command": 1 })
    );
    assert_eq!(s["embedded_sql"]["php"]["literals"], 3);
    assert_eq!(s["embedded_sql"]["js"]["literals"], 1);
    assert_eq!(
        s["dynamic_code"]["java"],
        json!({
            "class_lookup": 2, "string_built_class_name": 1, "member_lookup": 1,
            "member_invoke": 1, "instantiate": 1
        })
    );
    assert_eq!(
        s["dynamic_code"]["csharp"],
        json!({
            "class_lookup": 2, "string_built_class_name": 1, "member_lookup": 1,
            "member_invoke": 1, "instantiate": 1, "dynamic_typing": 1
        })
    );
    assert_eq!(
        s["dynamic_code"]["js"],
        json!({ "code_eval": 3, "scope_injection": 1 })
    );
    assert_eq!(
        s["dynamic_code"]["php"],
        json!({
            "instantiate": 1, "variable_call": 3, "variable_variable": 1,
            "callback_by_name": 2, "create_function": 1
        })
    );
}

#[test]
fn language_fixture_counts_wiring_templates_generators_and_mappings() {
    let s = section("invisible-logic", "hashed");
    assert_eq!(
        s["wiring"],
        json!({
            "spring_xml_files": 1, "spring_beans": 2, "struts_config_files": 1,
            "struts_actions": 2, "servlets": 1, "servlet_mappings": 1, "filters": 1,
            "filter_mappings": 1, "listeners": 1, "unity_registrations": 2,
            "castle_components": 1, "autofac_components": 3,
            "csharp_di_registrations": 2, "java_bean_methods": 1
        })
    );
    assert_eq!(
        s["templates"],
        json!({
            "razor_code_blocks": 2, "php_template_files": 1, "laravel_view_files": 1,
            "thymeleaf_files": 1, "freemarker_files": 1, "velocity_files": 1,
            "twig_files": 1, "handlebars_files": 1, "ejs_files": 1
        })
    );
    assert_eq!(
        s["generators"],
        json!({
            "t4_templates": 1, "proto_files": 1, "grpc_services": 1, "wsdl_files": 1,
            "xsd_files": 1, "jaxb_bindings": 1, "openapi_documents": 2,
            "openapi_generator_configs": 1, "mybatis_generator_configs": 1,
            "annotation_processor_registrations": 2, "annotation_processor_classes": 1,
            "wsimport_output": 1
        })
    );
    assert_eq!(
        s["orm_mappings"],
        json!({
            "hibernate_mapping_files": 1, "jpa_orm_files": 1, "mybatis_mapper_files": 1,
            "mybatis_statements": 3, "edmx_files": 1
        })
    );
}

#[test]
fn generated_code_is_not_read_for_dynamic_code() {
    // The `wsimport` output in the fixture has a `Class.forName`; the Java
    // lookups above are the hand-written file's two.
    let s = section("invisible-logic", "hashed");
    assert_eq!(s["dynamic_code"]["java"]["class_lookup"], 2);
}

#[test]
fn the_section_is_the_same_at_every_privacy_level() {
    for name in ["invisible-sql", "invisible-logic"] {
        let hashed = section(name, "hashed");
        assert_eq!(hashed, section(name, "aggregate"), "{name}");
        assert_eq!(hashed, section(name, "plain"), "{name}");
    }
}

#[test]
fn the_section_holds_no_fixture_text() {
    for name in ["invisible-sql", "invisible-logic"] {
        let text = serde_json::to_string(&section(name, "plain"))
            .unwrap()
            .to_lowercase();
        for word in [
            "secret",
            "payroll",
            "acme",
            "select",
            "commented",
            "dbo",
            "usp_",
            "klass",
        ] {
            assert!(!text.contains(word), "{name}: {word} in {text}");
        }
    }
}

fn keys(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                out.push(key.clone());
                keys(inner, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|i| keys(i, out)),
        _ => {}
    }
}

#[test]
fn every_key_is_a_closed_vocabulary_name_and_every_value_a_number() {
    let s = section("invisible-logic", "hashed");
    let mut all = Vec::new();
    keys(&s, &mut all);
    for key in all {
        assert!(
            key.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "odd key {key}"
        );
    }
    fn numbers_only(value: &Value) -> bool {
        match value {
            Value::Object(map) => map.values().all(numbers_only),
            Value::Number(_) => true,
            _ => false,
        }
    }
    assert!(numbers_only(&s));
}
