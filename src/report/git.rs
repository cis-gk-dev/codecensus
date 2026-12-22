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
    /// A repository was found but none could be read: it is damaged, or it uses
    /// SHA-256 object ids or the reftable ref storage, which are not supported.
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
    /// Whether git facts were read, and if not why.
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
    /// Who made the commits: the author count and commits per author.
    pub authors: Authors,
    /// Scanned files with at least one commit in the history read. Files left
    /// out by `--include` / `--exclude` are not counted.
    pub files_with_history: u64,
    /// Files counted in `files_with_history` by number of distinct authors:
    /// key is the author count, value the number of files. A bus-factor input
    /// that holds in `aggregate`.
    pub authors_per_file: BTreeMap<u64, u64>,
    /// Changes to paths that are not in the scan: deleted, renamed away, left
    /// out by `--include` / `--exclude`, or otherwise outside the scanned
    /// files. Rename tracking is not done.
    pub changes_to_unscanned_paths: u64,
    /// One record per file with history, sorted by identifier. Empty in
    /// `aggregate`.
    pub files: Vec<FileHistory>,
    /// Pairs of files that changed in the same commits.
    pub co_change: CoChange,
    /// Who changed each top-level directory of the scan roots, sorted by
    /// identifier. Empty in `aggregate`.
    pub areas: Vec<AreaHistory>,
}

/// The commit history of one area: the scanned files under one top-level
/// directory of a scan root, or those directly at the root. A commit counts
/// once however many of the area's files it changed, unlike a sum over
/// `files`. Changes to paths that are no longer in the scan do not count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AreaHistory {
    /// Identifier of the directory: a salted hash in `hashed`, its name in
    /// `plain` (`.` for the files directly at the root).
    pub id: Ident,
    /// Non-merge commits that changed at least one scanned file of the area.
    pub commits: u64,
    /// Those commits whose author date is at most 90 days before the scan.
    pub recent_commits: u64,
    /// Distinct authors of `commits`, after merging identity variants.
    pub distinct_authors: u64,
    /// Distinct authors of `recent_commits`.
    pub recent_authors: u64,
    /// What each author changed in the area, most commits first, ties by
    /// identifier.
    pub authors: Vec<AreaAuthor>,
}

/// One author's work in one area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AreaAuthor {
    /// Salted hash of the author, never a name or email. Matches an
    /// `authors.commits[].id`.
    pub author: Ident,
    /// Non-merge commits by this author that changed the area.
    pub commits: u64,
    /// Those commits whose author date is at most 90 days before the scan.
    pub recent_commits: u64,
    /// Lines those commits added to the area's scanned files, with the limits
    /// of `files[].lines_added`. A branch squashed into one commit weighs
    /// little in `commits` and its full size here.
    pub lines_added: u64,
}

/// Non-merge commits in one calendar month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MonthCommits {
    /// Calendar year (UTC, author date).
    pub year: i32,
    /// Calendar month, 1 to 12 (UTC, author date).
    pub month: u8,
    /// Non-merge commits with an author date in that month.
    pub commits: u64,
}

/// The commit authors of the history read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Authors {
    /// Distinct authors of non-merge commits after merging identity variants
    /// with the repository's `.mailmap` or an `--author-alias` file: the
    /// author email with ASCII letters lowercased, or the author name when
    /// the email is empty or only whitespace.
    pub count: u64,
    /// Distinct authors before identity variants are merged: the commit email
    /// with ASCII letters lowercased, or the commit name when the email is
    /// empty. Equals `count` when no mapping applies.
    pub raw_count: u64,
    /// The authors in `count` with a commit whose author date is at most 90
    /// days before the scan.
    pub recent_count: u64,
    /// Commits per merged author, most first. Each entry is one author; `id`
    /// is absent in `aggregate`.
    pub commits: Vec<AuthorCommits>,
}

/// Commits made by one author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AuthorCommits {
    /// A salted hash, never a name or email. Absent in `aggregate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub id: Option<Ident>,
    /// Non-merge commits by this author.
    pub commits: u64,
    /// Days since this author's latest commit, at scan time. Absent when no
    /// commit of theirs has a readable date.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub last_commit_age_days: Option<u64>,
}

/// The commit history of one file under a scan root. A file left out by
/// `--include` / `--exclude` has no record. A file that `coverage` lists as
/// skipped for another reason (binary, for example) can have one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FileHistory {
    /// Identifier of the file: a salted hash in `hashed`, the relative path in
    /// `plain`.
    pub id: Ident,
    /// Non-merge commits that touched the file.
    pub commits: u64,
    /// Lines added over those commits. Binary files and blobs over 1 MiB count
    /// zero lines.
    pub lines_added: u64,
    /// Lines removed over the same commits, with the same limits as
    /// `lines_added`.
    pub lines_removed: u64,
    /// Days since the file's first change read, at scan time.
    pub first_change_age_days: u64,
    /// Days since the file's latest change read, at scan time.
    pub last_change_age_days: u64,
    /// Distinct authors of the commits that touched the file, after merging
    /// identity variants with `.mailmap` or an `--author-alias` file.
    pub distinct_authors: u64,
    /// Distinct authors of the commits that touched the file before identity
    /// variants are merged. Equals `distinct_authors` when no mapping applies.
    pub raw_distinct_authors: u64,
    /// Commits per merged author for this file, most first. Ties by identifier.
    pub authors: Vec<FileAuthor>,
}

/// One author's commits to one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FileAuthor {
    /// Salted hash of the author, never a name or email. Matches an
    /// `authors.commits[].id` in `hashed` and `plain`.
    pub author: Ident,
    /// Non-merge commits by this author that touched the file.
    pub commits: u64,
}

/// Files changed together. A commit that changes more than
/// `max_files_per_commit` scanned files (a bulk rename, a reformat) is left
/// out of co-change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CoChange {
    /// Pairs are listed when they changed together in at least this many commits.
    pub min_support: u64,
    /// Most scanned files a commit may change and still count toward
    /// co-change. Files no longer in the tree and files left out by
    /// `--include` / `--exclude` do not count toward this limit.
    /// Commits that change more are left out of co-change, and still count in
    /// `commits` and `files`.
    pub max_files_per_commit: u64,
    /// Commits left out of co-change because they changed more than
    /// `max_files_per_commit` scanned files.
    pub bulk_commits_skipped: u64,
    /// Pairs at or above `min_support`. In `aggregate` this is all that remains.
    pub pairs_total: u64,
    /// The pairs listed. At most `MAX_PAIRS`, highest support first.
    pub pairs: Vec<CoChangePair>,
}

/// Two files that changed together in at least `min_support` commits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CoChangePair {
    /// Identifier of one file of the pair: the smaller of the two identifiers.
    pub a: Ident,
    /// Identifier of the other file of the pair.
    pub b: Ident,
    /// Commits in which both files changed.
    pub commits: u64,
}

/// Most pairs written to the Report.
pub const MAX_PAIRS: usize = 5000;
