//! JSON Schema for the Report, generated from the Rust types.

use schemars::schema_for;
use serde_json::Value;

use crate::report::{Report, SCHEMA_VERSION};

/// Schema `$id`, versioned by the Report schema version.
pub fn schema_id() -> String {
    format!("https://github.com/cis-gk-dev/codecensus/schemas/{SCHEMA_VERSION}/codecensus-report.schema.json")
}

pub fn report_schema() -> Value {
    let mut schema = serde_json::to_value(schema_for!(Report)).expect("schema serializes");
    let object = schema.as_object_mut().expect("schema is an object");
    object.insert("$id".to_string(), Value::String(schema_id()));
    schema
}

/// The schema as printed by `codecensus schema` and committed to the repo.
pub fn report_schema_pretty() -> String {
    let mut text = serde_json::to_string_pretty(&report_schema()).expect("schema serializes");
    text.push('\n');
    text
}

/// Schema `$id` of the summary report, versioned by the Report schema version.
pub fn summary_schema_id() -> String {
    format!(
        "https://github.com/cis-gk-dev/codecensus/schemas/{SCHEMA_VERSION}/codecensus-summary.schema.json"
    )
}

/// Follows `$ref` links from a JSON pointer until it names a definition.
fn deref_pointer(schema: &Value, mut pointer: String) -> String {
    for _ in 0..16 {
        let Some(node) = schema.pointer(&pointer) else {
            break;
        };
        match node
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(|reference| reference.strip_prefix("#/$defs/"))
        {
            Some(name) => pointer = format!("/$defs/{name}"),
            None => break,
        }
    }
    pointer
}

/// JSON Schema of the summary report written by `--summary-only`: the Report
/// schema without the record arrays `crate::summary::OMITTED_FIELDS` lists.
/// The definitions those fields belong to no longer allow other properties,
/// so a full Report does not validate against it.
pub fn summary_schema() -> Value {
    let mut schema = report_schema();
    if let Some(object) = schema.as_object_mut() {
        object.insert("$id".to_string(), Value::String(summary_schema_id()));
    }
    for (section, field) in crate::summary::OMITTED_FIELDS {
        let segments: Vec<&str> = field.split('.').collect();
        let mut pointer = deref_pointer(&schema, format!("/properties/{section}"));
        for segment in &segments[..segments.len() - 1] {
            pointer = deref_pointer(&schema, format!("{pointer}/properties/{segment}"));
        }
        let last = segments[segments.len() - 1];
        if let Some(parent) = schema.pointer_mut(&pointer).and_then(Value::as_object_mut) {
            if let Some(properties) = parent.get_mut("properties").and_then(Value::as_object_mut) {
                properties.remove(last);
            }
            if let Some(required) = parent.get_mut("required").and_then(Value::as_array_mut) {
                required.retain(|item| item.as_str() != Some(last));
            }
            parent.insert("additionalProperties".to_string(), Value::Bool(false));
        }
    }
    schema
}

/// The summary schema as printed by `codecensus schema --summary` and
/// committed to the repo.
pub fn summary_schema_pretty() -> String {
    let mut text = serde_json::to_string_pretty(&summary_schema()).expect("schema serializes");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn described(node: &Value) -> bool {
        node.get("description")
            .and_then(Value::as_str)
            .is_some_and(|text| !text.trim().is_empty())
    }

    /// A map keyed by a closed vocabulary (languages, extensions, kinds) is
    /// written with one generated property per key and `additionalProperties:
    /// false`. The map's own property carries the description; the generated
    /// keys do not need one.
    fn is_generated_key_map(object: &serde_json::Map<String, Value>) -> bool {
        object.get("additionalProperties") == Some(&Value::Bool(false))
    }

    /// The tag property of an internally tagged enum is a `const`.
    fn is_tag(property: &Value) -> bool {
        property.get("const").is_some()
    }

    fn collect_missing(node: &Value, path: &str, out: &mut Vec<String>) {
        match node {
            Value::Object(object) => {
                if let Some(Value::Object(properties)) = object.get("properties") {
                    if !is_generated_key_map(object) {
                        for (name, property) in properties {
                            if !described(property) && !is_tag(property) {
                                out.push(format!("{path}.{name}"));
                            }
                        }
                    }
                }
                for (key, child) in object {
                    match (key.as_str(), child) {
                        // The values are schemas; the map itself is not, and a
                        // property can be named `properties` (the extension).
                        ("properties", Value::Object(properties)) => {
                            for (name, property) in properties {
                                collect_missing(property, &format!("{path}.{name}"), out);
                            }
                        }
                        _ => collect_missing(child, &format!("{path}/{key}"), out),
                    }
                }
            }
            Value::Array(items) => {
                for (index, child) in items.iter().enumerate() {
                    collect_missing(child, &format!("{path}[{index}]"), out);
                }
            }
            _ => {}
        }
    }

    /// Maps keyed by a closed vocabulary list their keys and set
    /// `additionalProperties: false`. A doc comment on one variant of the key
    /// enum makes schemars write the enum as `oneOf` and silently opens the
    /// map, which a minor version may not do. This list only grows.
    const CLOSED_MAPS: &[&str] = &[
        "ApplicationTarget/properties/evidence",
        "ApplicationTarget/properties/versions",
        "Clones/properties/languages",
        "ContentLocales/properties/lines",
        "Coverage/properties/incomplete_by_extension",
        "Coverage/properties/unknown_extensions",
        "Graph/properties/languages",
        "Infra/properties/application_platforms",
        "Infra/properties/base_images",
        "Infra/properties/ci",
        "Infra/properties/compose_images",
        "Infra/properties/iac",
        "Infra/properties/kubernetes_kinds",
        "Infra/properties/migration_tools",
        "Inventory/properties/application_targets",
        "Inventory/properties/components",
        "Inventory/properties/domain_files",
        "Inventory/properties/kinds",
        "Inventory/properties/languages",
        "Inventory/properties/roles",
        "Inventory/properties/worker_handlers",
        "InvisibleLogic/properties/dynamic_code",
        "InvisibleLogic/properties/embedded_sql",
        "MachineLearningFacts/properties/formats",
        "MachineLearningFacts/properties/frameworks",
        "LanguageMetrics/properties/roles",
        "Metrics/properties/languages",
        "RoleLines/properties/kinds",
        "RoleLines/properties/languages",
        "SqlFacts/properties/ddl",
        "SqlFacts/properties/routines",
        "Tests/properties/e2e",
        "Tests/properties/languages",
        "Text/properties/languages",
        "Tokens/properties/languages",
        "Touchpoints/properties/cloud",
        "Touchpoints/properties/config_keys",
        "Touchpoints/properties/protocols",
    ];

    #[test]
    fn maps_keyed_by_a_closed_vocabulary_stay_closed() {
        let schema = report_schema();
        let open: Vec<&str> = CLOSED_MAPS
            .iter()
            .copied()
            .filter(|path| {
                let node = path
                    .split('/')
                    .fold(&schema["$defs"], |node, key| &node[key]);
                node.get("additionalProperties") != Some(&Value::Bool(false))
            })
            .collect();
        assert!(
            open.is_empty(),
            "these maps lost their closed key list; remove doc comments from the key enum's variants: {open:?}"
        );
    }

    #[test]
    fn every_schema_definition_and_property_has_a_description() {
        let schema = report_schema();
        let mut missing = Vec::new();
        if !described(&schema) {
            missing.push("the Report itself".to_string());
        }
        for (name, definition) in schema["$defs"].as_object().expect("$defs") {
            if !described(definition) {
                missing.push(format!("type {name}"));
            }
        }
        collect_missing(&schema, "#", &mut missing);
        assert!(
            missing.is_empty(),
            "add a `///` doc comment to each of these ({}):\n{}",
            missing.len(),
            missing.join("\n")
        );
    }
}
