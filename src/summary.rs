//! The machine-readable summary `codecensus scan --summary-json` prints on stdout.
//!
//! A script or agent reads this object instead of opening a Report that can be
//! tens of megabytes. It holds counts and the caller's own output paths. It
//! never holds an identifier that the Report at the same privacy level does
//! not already hold, and `docs/automation.md` documents the shape.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::privacy::PrivacyLevel;
use crate::report::{LanguageKind, LineCounts, Report, COLLECTOR_VERSION, SCHEMA_VERSION};
use crate::scan::Outcome;

/// The one JSON object printed on stdout after the reports are written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScanSummary {
    /// Version of the collector binary (`codecensus version`).
    pub collector_version: String,
    /// Version of the Report format written (`meta.schema_version` in each report).
    pub schema_version: String,
    /// Privacy level of every report written.
    pub privacy: PrivacyLevel,
    /// Process exit status: 0 for `complete`, 3 for `partial`.
    pub exit_code: u8,
    /// `complete` when every report has full coverage, `partial` when any does not.
    pub outcome: SummaryOutcome,
    /// One entry per report file pair written, in command-line order.
    pub reports: Vec<ReportFiles>,
    /// First-party line counts (`inventory.totals`), summed over `reports`.
    /// They include data, markup and prose files; read `kinds.programming`
    /// for lines of code.
    pub totals: LineCounts,
    /// First-party line counts by language kind (`inventory.kinds`), summed
    /// over `reports`. A kind with no files has no entry.
    pub kinds: BTreeMap<LanguageKind, LineCounts>,
    /// Coverage counts, summed over `reports`.
    pub coverage: CoverageCounts,
}

/// Whether the scan covered every first-party file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryOutcome {
    /// Exit code 0.
    Complete,
    /// Exit code 3: a report was written, but some first-party facts are missing.
    Partial,
}

/// Where one report was written and which roots it covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReportFiles {
    /// Positions of the scan roots this report covers, counting from 1 in
    /// command-line order. One entry per root with `--per-root` and several
    /// roots, otherwise every root.
    pub root_indexes: Vec<u32>,
    /// Path of the JSON report, as `--out` and the report directory name give it.
    pub json_path: String,
    /// Path of the HTML report, next to the JSON. Absent with `--summary-only`,
    /// which writes no HTML.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html_path: Option<String>,
}

/// File counts from `coverage`. Counts for `skipped` and `failed` are sums over
/// every reason and error kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct CoverageCounts {
    /// Files listed under the roots (`coverage.files_total`).
    pub files_total: u64,
    /// Files read and parsed (`coverage.parsed`).
    pub parsed: u64,
    /// Files read and counted but not parsed (`coverage.counted_only`).
    pub counted_only: u64,
    /// Files recorded but not counted or parsed, for any reason (`coverage.skipped`).
    pub skipped: u64,
    /// Files that failed, of any error kind (`coverage.failed`).
    pub failed: u64,
    /// Directories that could not be listed (`coverage.unreadable_directories`).
    pub unreadable_directories: u64,
    /// First-party files, not matched by a `.gitignore`, that failed or were
    /// over `--max-file-size` (`coverage.incomplete_first_party`). Non-zero
    /// makes the scan partial.
    pub incomplete_first_party: u64,
}

impl CoverageCounts {
    fn add(&mut self, other: &Self) {
        self.files_total += other.files_total;
        self.parsed += other.parsed;
        self.counted_only += other.counted_only;
        self.skipped += other.skipped;
        self.failed += other.failed;
        self.unreadable_directories += other.unreadable_directories;
        self.incomplete_first_party += other.incomplete_first_party;
    }
}

/// What the summary needs from one finished report, read before the report is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishedReport {
    files: ReportFiles,
    outcome: Outcome,
    totals: LineCounts,
    kinds: BTreeMap<LanguageKind, LineCounts>,
    coverage: CoverageCounts,
}

impl FinishedReport {
    pub fn new(
        report: &Report,
        root_indexes: Vec<u32>,
        json_path: &Path,
        html_path: Option<&Path>,
    ) -> Self {
        let coverage = &report.coverage;
        Self {
            files: ReportFiles {
                root_indexes,
                json_path: json_path.to_string_lossy().into_owned(),
                html_path: html_path.map(|path| path.to_string_lossy().into_owned()),
            },
            outcome: Outcome::of(report),
            totals: report.inventory.totals,
            kinds: report.inventory.kinds.clone(),
            coverage: CoverageCounts {
                files_total: coverage.files_total,
                parsed: coverage.parsed,
                counted_only: coverage.counted_only,
                skipped: coverage.skipped.values().sum(),
                failed: coverage.failed.values().sum(),
                unreadable_directories: coverage.unreadable_directories,
                incomplete_first_party: coverage.incomplete_first_party,
            },
        }
    }

    pub fn outcome(&self) -> Outcome {
        self.outcome
    }
}

impl ScanSummary {
    /// Combines the finished reports of one scan command.
    pub fn new(privacy: PrivacyLevel, finished: Vec<FinishedReport>) -> Self {
        let mut totals = LineCounts::default();
        let mut kinds: BTreeMap<LanguageKind, LineCounts> = BTreeMap::new();
        let mut coverage = CoverageCounts::default();
        let mut partial = false;
        let mut reports = Vec::with_capacity(finished.len());
        for one in finished {
            totals.add(&one.totals);
            for (kind, counts) in &one.kinds {
                kinds.entry(*kind).or_default().add(counts);
            }
            coverage.add(&one.coverage);
            partial |= one.outcome == Outcome::PartialCoverage;
            reports.push(one.files);
        }
        let (outcome, exit_code) = if partial {
            (SummaryOutcome::Partial, Outcome::EXIT_PARTIAL_COVERAGE)
        } else {
            (SummaryOutcome::Complete, Outcome::EXIT_COMPLETE)
        };
        Self {
            collector_version: COLLECTOR_VERSION.to_string(),
            schema_version: SCHEMA_VERSION.to_string(),
            privacy,
            exit_code,
            outcome,
            reports,
            totals,
            kinds,
            coverage,
        }
    }

    /// One line of JSON, ending in a newline.
    pub fn to_json_line(&self) -> Result<String, serde_json::Error> {
        let mut text = serde_json::to_string(self)?;
        text.push('\n');
        Ok(text)
    }
}

/// Report fields a summary report leaves out: the unbounded arrays of
/// records, one per file, per entity inside a file, per dependency
/// declaration or per file pair. Every other field of every section stays.
/// The second item is the field path within the section (dots descend into a
/// nested object). The same table drives the summary JSON and its schema.
pub const OMITTED_FIELDS: &[(&str, &str)] = &[
    ("coverage", "files"),
    ("inventory", "files"),
    ("inventory", "unmatched_compile_files"),
    ("tokens", "files"),
    ("metrics", "functions"),
    ("metrics", "types"),
    ("graph", "nodes"),
    ("graph", "edges"),
    ("clones", "buckets"),
    ("clones", "files"),
    ("git", "files"),
    ("git", "co_change.pairs"),
    ("dependencies", "manifests"),
    ("dependencies", "dependencies"),
    ("dependencies", "registries"),
    ("dependencies", "artifacts"),
    ("dependencies", "locked_packages"),
    ("runtimes", "targets"),
    ("secrets", "findings"),
    ("touchpoints", "findings"),
];

/// Removes the field at the dotted path `segments` from a JSON object.
fn remove_at(node: &mut serde_json::Value, segments: &[&str]) {
    match segments.split_first() {
        Some((first, [])) => {
            if let Some(object) = node.as_object_mut() {
                object.remove(*first);
            }
        }
        Some((first, rest)) => {
            if let Some(child) = node.get_mut(*first) {
                remove_at(child, rest);
            }
        }
        None => {}
    }
}

/// The summary report JSON (`codecensus-summary.json`): the full Report with
/// the record arrays `OMITTED_FIELDS` lists left out. Every section stays,
/// with its aggregate counts, distributions and maps.
pub fn to_json(report: &Report) -> Result<String, serde_json::Error> {
    let mut value = serde_json::to_value(report)?;
    for (section, field) in OMITTED_FIELDS {
        let segments: Vec<&str> = field.split('.').collect();
        if let Some(node) = value.get_mut(*section) {
            remove_at(node, &segments);
        }
    }
    let mut text = serde_json::to_string_pretty(&value)?;
    text.push('\n');
    Ok(text)
}
