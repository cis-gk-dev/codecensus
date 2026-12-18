//! The `git` section: facts from the repository history.
//!
//! Git is repository-level, so the engine reads it (extractors never see a
//! path, an author or a message) and mints every identifier. Nothing here
//! holds free text: commit messages, author names and emails, branch and tag
//! names and remote URLs are never read into a Report type.
//!
//! Privacy:
//!
//! - A file is keyed by its existing file [`Ident`]. In `aggregate` there are
//!   no identifiers, so `files` and `co_change.pairs` are empty and only the
//!   distributions and totals remain.
//! - An author is a salted HMAC of the lowercased email (name when the email
//!   is empty), in `hashed` and also in `plain`: an author name or email is
//!   never written at any level. In `aggregate` there is no author identifier,
//!   only counts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use crate::privacy::Ident;

/// Why git facts are absent, or that they were read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GitStatus {
    /// No scan root has a `.git` at its top. The history of a parent
    /// directory's repository is not read.
    #[default]
    NoRepository,
    /// `--no-git`.
    Disabled,
    /// A repository was found but none could be read.
    Unreadable,
    /// At least one repository was read. See `stopped` for a partial read.
    Analyzed,
}

/// The limit that ended the history walk early.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GitLimit {
    /// `--git-timeout` ran out.
    Timeout,
    /// `--git-max-commits` was reached.
    MaxCommits,
}

/// What the history walk saw, recorded under `coverage.git`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GitCoverage {
    pub status: GitStatus,
    /// Scan roots that hold a repository.
    pub repositories_found: u64,
    /// Repositories that were read.
    pub repositories_analyzed: u64,
    /// Repositories with a `shallow` file: history stops at the boundary.
    pub shallow_repositories: u64,
    /// Non-merge commits read.
    pub commits_analyzed: u64,
    /// Present when a limit ended the walk, so facts cover the newest
    /// commits reached and the older history is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub stopped: Option<GitLimit>,
    /// Commits that could not be read (missing or corrupt objects).
    pub commits_unreadable: u64,
}

/// History facts. Counts cover non-merge commits reachable from `HEAD` that
/// the walk reached; `coverage.git` says whether a limit cut it short.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Git {
    /// Non-merge commits read, across all repositories.
    pub commits: u64,
    /// Merge commits seen. They count in no other field.
    pub merge_commits: u64,
    /// Days since the oldest commit read, at scan time. `None` without commits.
    pub first_commit_age_days: Option<u64>,
    /// Days since the newest commit read.
    pub last_commit_age_days: Option<u64>,
    /// Commits per calendar month (UTC, author date), oldest first. Months
    /// with no commits are left out.
    pub timeline: Vec<MonthCommits>,
    pub authors: Authors,
    /// Files with at least one commit in the history read.
    pub files_with_history: u64,
    /// Files by number of distinct authors: key is the author count, value
    /// the number of files. A bus-factor input that holds in `aggregate`.
    pub authors_per_file: BTreeMap<u64, u64>,
    /// Changes to paths that are not in the scan (deleted, renamed away or
    /// outside the scanned files). Rename tracking is not done.
    pub changes_to_unscanned_paths: u64,
    /// One record per file with history, sorted by identifier. Empty in
    /// `aggregate`.
    pub files: Vec<FileHistory>,
    pub co_change: CoChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MonthCommits {
    pub year: i32,
    /// 1 to 12.
    pub month: u8,
    pub commits: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Authors {
    /// Distinct authors (by email, case-insensitive). The only author figure
    /// that survives in `aggregate`.
    pub count: u64,
    /// Commits per author, most first. Each entry is one author; `id` is
    /// absent in `aggregate`.
    pub commits: Vec<AuthorCommits>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AuthorCommits {
    /// A salted hash, never a name or email. Absent in `aggregate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub id: Option<Ident>,
    pub commits: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FileHistory {
    pub id: Ident,
    /// Non-merge commits that touched the file.
    pub commits: u64,
    /// Lines added and removed over those commits. Binary files and blobs over
    /// 1 MiB count zero lines.
    pub lines_added: u64,
    pub lines_removed: u64,
    /// Days since the file's first and latest change read.
    pub first_change_age_days: u64,
    pub last_change_age_days: u64,
    pub distinct_authors: u64,
    /// Commits per author for this file, most first. Ties by identifier.
    pub authors: Vec<FileAuthor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FileAuthor {
    pub author: Ident,
    pub commits: u64,
}

/// Files changed together. A commit that touches more than
/// `max_files_per_commit` files (a bulk rename, a reformat) is left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CoChange {
    /// Pairs are listed when they changed together in at least this many commits.
    pub min_support: u64,
    pub max_files_per_commit: u64,
    pub bulk_commits_skipped: u64,
    /// Pairs at or above `min_support`. In `aggregate` this is all that remains.
    pub pairs_total: u64,
    /// The pairs listed. At most `MAX_PAIRS`, highest support first.
    pub pairs: Vec<CoChangePair>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CoChangePair {
    pub a: Ident,
    pub b: Ident,
    /// Commits in which both files changed.
    pub commits: u64,
}

/// Most pairs written to the Report.
pub const MAX_PAIRS: usize = 5000;
