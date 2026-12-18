//! The Report: the typed contract with the Analyzer.
//!
//! Facts only. No field may hold a score, grade, threshold or estimate.
//! The JSON Schema is generated from these types (see `schema.rs`).
//! Maps are `BTreeMap` so serialization order is deterministic.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::privacy::{Ident, PrivacyLevel};

pub use crate::engine::vocab::{
    Encoding, ExtensionToken, FailureKind, LanguageKey, LineEnding, Origin, SkipReason,
};

/// Semver of the Report format. Minor versions only add fields; removing or
/// renaming a field needs a major bump.
pub const SCHEMA_VERSION: &str = "0.4.0";

/// Version of the collector binary that produced the Report.
pub const COLLECTOR_VERSION: &str = env!("CARGO_PKG_VERSION");

/// File name of the JSON report inside the output directory.
pub const REPORT_FILE_NAME: &str = "codecensus-report.json";

/// A codecensus Report. New sections are added as fields; each section is
/// filled by one or more extractors.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Report {
    pub meta: Meta,
    pub coverage: Coverage,
    pub inventory: Inventory,
}

impl Report {
    /// A Report with empty extractor sections. Extractors fill them in.
    pub fn new(meta: Meta) -> Self {
        Self {
            meta,
            coverage: Coverage::default(),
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
    /// Files larger than this many bytes are skipped as `oversized`.
    pub max_file_size_bytes: u64,
}

/// What the collector saw, parsed, skipped or failed on. Every file the
/// collector could list is counted exactly once, so `files_total` equals
/// `parsed` + `counted_only` + the sum of `skipped` + the sum of `failed`, and
/// (outside `aggregate`) equals `files.len()`. Directories the collector could
/// not read are not files: they are counted apart in `unreadable_directories`
/// and are in neither `files_total` nor `failed`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Coverage {
    pub files_total: u64,
    /// Read, and parsed by at least one extractor beyond counting.
    pub parsed: u64,
    /// Read and counted (lines, encoding), but no extractor parsed it.
    pub counted_only: u64,
    pub skipped: BTreeMap<SkipReason, u64>,
    pub failed: BTreeMap<FailureKind, u64>,
    /// Directories that could not be listed. Their contents are unknown, so
    /// they are counted here and in no per-file field.
    pub unreadable_directories: u64,
    /// First-party files, not matched by a `.gitignore`, that failed or were
    /// skipped as `oversized`. A subset of `failed` and `skipped.oversized`.
    /// Non-zero (or non-zero `unreadable_directories`) means partial coverage.
    pub incomplete_first_party: u64,
    /// Files with no recognized language, by extension. Only well-known
    /// extensions appear by name; see `ExtensionToken`.
    pub unknown_extensions: BTreeMap<ExtensionToken, u64>,
    /// One record per file. Empty in `aggregate`.
    pub files: Vec<FileCoverage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FileCoverage {
    pub id: Ident,
    #[serde(flatten)]
    pub status: FileStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum FileStatus {
    Parsed,
    CountedOnly,
    Skipped { reason: SkipReason },
    Failed { error: FailureKind },
}

/// Files, line counts, encodings and origin. Counts in `totals` and
/// `languages` cover first-party files only; generated and vendored files are
/// counted in their own buckets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Inventory {
    /// One identifier per scan root, in command-line order. Empty in `aggregate`.
    pub roots: Vec<Ident>,
    /// First-party files with a recognized language and readable text.
    pub totals: LineCounts,
    /// First-party counts keyed by language name, sorted by name.
    pub languages: BTreeMap<LanguageKey, LineCounts>,
    /// Generated files with a recognized language and readable text.
    pub generated: LineCounts,
    /// Vendored files with a recognized language and readable text.
    pub vendored: LineCounts,
    /// All files, skipped ones included, by origin.
    pub origins: BTreeMap<Origin, u64>,
    /// Readable text files by detected encoding.
    pub encodings: BTreeMap<Encoding, u64>,
    /// Readable text files by line ending style.
    pub line_endings: BTreeMap<LineEnding, u64>,
    /// First-party readable text files with no recognized language.
    pub unrecognized_files: u64,
    /// Files matched by a `.gitignore`. They are counted like any other file.
    pub gitignored_files: u64,
    /// One record per file. Empty in `aggregate`.
    pub files: Vec<FileFacts>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FileFacts {
    pub id: Ident,
    pub language: Option<LanguageKey>,
    pub origin: Origin,
    pub gitignored: bool,
    pub size_bytes: u64,
    /// `None` when the file was not read.
    pub encoding: Option<Encoding>,
    pub line_endings: Option<LineEnding>,
    pub lines: Option<Lines>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Lines {
    pub code: u64,
    pub comments: u64,
    pub blanks: u64,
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
