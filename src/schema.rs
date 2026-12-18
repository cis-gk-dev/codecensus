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
