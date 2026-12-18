//! The Report: the typed contract with the Analyzer.
//!
//! Facts only. No field may hold a score, grade, threshold or estimate.
//! The JSON Schema is generated from these types (see `schema.rs`).
//! Maps are `BTreeMap` so serialization order is deterministic.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::privacy::{Ident, PrivacyLevel};

/// Semver of the Report format. Minor versions only add fields; removing or
/// renaming a field needs a major bump.
pub const SCHEMA_VERSION: &str = "0.2.0";

/// Version of the collector binary that produced the Report.
pub const COLLECTOR_VERSION: &str = env!("CARGO_PKG_VERSION");

/// File name of the JSON report inside the output directory.
pub const REPORT_FILE_NAME: &str = "codecensus-report.json";

/// A codecensus Report. New sections are added as fields; each section is
/// filled by one or more extractors.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Report {
    pub meta: Meta,
    pub inventory: Inventory,
}

impl Report {
    /// A Report with empty extractor sections. Extractors fill them in.
    pub fn new(meta: Meta) -> Self {
        Self {
            meta,
            inventory: Inventory::default(),
        }
    }
}

/// Provenance of the Report: which tool, when, where and how it ran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Meta {
    /// Version of the collector that produced this Report.
    pub collector_version: String,
    /// Semver of the Report format.
    pub schema_version: String,
    /// Scan start time, RFC 3339 in UTC.
    pub generated_at: String,
    /// Operating system family of the host that ran the scan.
    pub host_os_family: HostOsFamily,
    /// Wall-clock scan duration in milliseconds.
    pub duration_ms: u64,
    /// Options the scan ran with. Never holds paths or other identifiers.
    pub options: Options,
    /// How identifiers appear in this Report.
    pub privacy: PrivacyLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum HostOsFamily {
    Linux,
    Macos,
    Windows,
    Other,
}

impl HostOsFamily {
    pub fn current() -> Self {
        match std::env::consts::OS {
            "linux" => Self::Linux,
            "macos" => Self::Macos,
            "windows" => Self::Windows,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Options {
    /// Number of scan roots. The roots themselves are identifiers and are not recorded.
    pub root_count: u64,
}

/// File and line counts per language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Inventory {
    /// One identifier per scan root, in command-line order. Empty in `aggregate`.
    pub roots: Vec<Ident>,
    pub totals: LineCounts,
    /// Counts keyed by language name, sorted by name.
    pub languages: BTreeMap<String, LineCounts>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LineCounts {
    pub files: u64,
    pub code: u64,
    pub comments: u64,
    pub blanks: u64,
}

impl LineCounts {
    pub fn add(&mut self, other: &LineCounts) {
        self.files += other.files;
        self.code += other.code;
        self.comments += other.comments;
        self.blanks += other.blanks;
    }
}
