//! JSON Schema for the Report, generated from the Rust types.

use schemars::schema_for;
use serde_json::Value;

use crate::report::{Report, SCHEMA_VERSION};

/// Schema `$id`, versioned by the Report schema version.
pub fn schema_id() -> String {
    format!("https://github.com/rafazafar/codecensus/schemas/{SCHEMA_VERSION}/codecensus-report.schema.json")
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
