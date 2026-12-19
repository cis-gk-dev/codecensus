//! The `clones` section: how much code is duplicated, and where, without any
//! code.
//!
//! Each parsed file is cut into a stream of normalized tokens (identifiers
//! become `ID`, literals `LIT_STR`/`LIT_NUM`/`LIT_BOOL`/`LIT_NULL`, keywords
//! and operators stay, comments and whitespace are dropped). Every window of
//! `window_tokens` tokens is rolling-hashed, and winnowing keeps the smallest
//! hash in each run of `winnow_window` window hashes. Hashes that occur in two
//! or more places are shared. Nothing else leaves the extractor:
//!
//! - a fingerprint is a 64-bit hash of token *classes*, never of source text,
//!   so it carries no identifier, literal or comment;
//! - it never enters the Report as is. A bucket key is minted by the engine,
//!   which salts the fingerprint with the per-scan secret (`hashed`), so a key
//!   cannot be reversed into tokens or matched across scans or clients;
//! - locations are the file and function identifiers the other sections already
//!   use; no line, offset or name is written;
//! - in `aggregate` there are no identifiers, so `buckets` and `files` are
//!   empty and only the counts remain.
//!
//! Counts are tokens of the normalized stream (not `o200k_base` tokens).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::{Distribution, LanguageKey};
use crate::privacy::Ident;

/// The `clones` section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Clones {
    /// The window sizes the detection ran with.
    pub parameters: CloneParameters,
    /// All parsed first-party files together.
    pub totals: CloneStats,
    /// The same counts per language of the parsed files. The key is the
    /// language name; a language with no parsed file has no entry.
    pub languages: BTreeMap<LanguageKey, CloneStats>,
    /// Buckets of fingerprints that occur in two or more locations.
    pub buckets_total: u64,
    /// Copies per bucket (all buckets, not only those listed): how many times
    /// its code occurs, summed over its locations.
    pub bucket_sizes: Distribution,
    /// Buckets as a list, most copies (`occurrences`) first, then most
    /// `fingerprints`. Capped; see `buckets_total`. Empty in `aggregate`.
    pub buckets: Vec<CloneBucket>,
    /// One record per parsed first-party file, files shorter than one window
    /// included. Empty in `aggregate`.
    pub files: Vec<FileClones>,
}

/// The algorithm's settings, so a reader can compare two Reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CloneParameters {
    /// Tokens in one hashed window (`W`).
    pub window_tokens: u64,
    /// Window hashes per winnowing window (`w`). Any duplicated run of at
    /// least `window_tokens + winnow_window - 1` tokens is certain to share a
    /// fingerprint.
    pub winnow_window: u64,
}

/// Token counts of a set of files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CloneStats {
    /// Parsed first-party files counted. 1 in a `files` record.
    pub files: u64,
    /// Normalized tokens.
    pub tokens: u64,
    /// Tokens inside a window whose fingerprint is shared. The share is
    /// `duplicated_tokens / tokens`.
    pub duplicated_tokens: u64,
    /// Of the duplicated tokens, those whose shared fingerprint also occurs in
    /// another file. The rest are repeated only within their own file.
    pub cross_file_tokens: u64,
}

impl CloneStats {
    pub fn add(&mut self, other: &CloneStats) {
        self.files += other.files;
        self.tokens += other.tokens;
        self.duplicated_tokens += other.duplicated_tokens;
        self.cross_file_tokens += other.cross_file_tokens;
    }
}

/// Clone token counts of one file, with the fields of `CloneStats` beside
/// `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FileClones {
    /// Identifier of the file: a salted hash in `hashed`, the relative path in
    /// `plain`.
    pub id: Ident,
    #[serde(flatten)]
    pub stats: CloneStats,
}

/// Fingerprints that occur in exactly the same locations the same number of
/// times, so one block of duplicated code is one bucket however long it is. A
/// location is a file and, when the code sits in one, a function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CloneBucket {
    /// Salted hash of the bucket's smallest fingerprint.
    pub id: Ident,
    /// Fingerprints in the bucket. Longer duplicated blocks have more.
    pub fingerprints: u64,
    /// Copies of the code: the sum of `occurrences` over all locations.
    pub occurrences: u64,
    /// Distinct locations (all of them, not only those listed).
    pub locations_total: u64,
    /// The locations listed, capped per bucket and in a fixed order; see
    /// `locations_total`. Empty in `aggregate`.
    pub locations: Vec<CloneLocation>,
}

/// One place a bucket's code occurs: a file and, when the code sits in one,
/// a function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CloneLocation {
    /// Identifier of the file, as in `files[].id`.
    pub file: Ident,
    /// The function the window starts in, when there is one. Matches an `id`
    /// in `metrics.functions`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub function: Option<Ident>,
    /// Copies of the bucket's code at this location. Above 1 when a function
    /// or file repeats a block.
    pub occurrences: u64,
}
