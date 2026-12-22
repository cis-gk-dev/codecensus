//! Feeds file versions from git history to the secret search.
//!
//! The history walk offers each file change of each commit to
//! [`BlobSearch::change`]. Both sides are offered, so a version that only a
//! merge or a shallow boundary introduced is still seen when a later commit
//! replaces it. This collects what is worth reading and bounds it; after the
//! walk, [`BlobSearch::run`] reads the versions in parallel, file by file, and
//! drops each text as soon as it is searched.

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gix_hash::ObjectId;
use gix_object::{FindExt, FindHeader};
use rayon::prelude::*;

use super::classify;
use super::decode::{self, Decoded};
use super::vocab::Origin;
use super::walk::Filters;
use crate::extractors::secrets::{count_history, HistorySearch, HistoryValue};
use crate::report::{GitLimit, SecretHistory, SecretHistoryLimit};

/// A text version over this size is not searched.
const MAX_TEXT_BLOB: u64 = 1024 * 1024;
/// An object over this size is not read, even to see whether it is text.
const MAX_BLOB: u64 = 32 * 1024 * 1024;
/// Most bytes of file versions read in one scan.
const MAX_BYTES: u64 = 512 * 1024 * 1024;
/// The search may add this part of `--git-timeout` to the walk.
const TIME_SHARE: u32 = 4;

/// The versions of one file to read, newest commits first, with their place in
/// the walk.
struct File {
    dirs: Vec<String>,
    name: String,
    versions: Vec<(usize, ObjectId)>,
}

pub(super) struct BlobSearch {
    history: SecretHistory,
    /// Versions already decided on, read or not.
    seen: HashSet<ObjectId>,
    /// Versions that the extractors read from the working tree.
    at_head: HashSet<ObjectId>,
    /// Files of the current repository, by path.
    files: Vec<File>,
    by_path: HashMap<String, usize>,
    /// Bytes of the versions to read.
    planned: u64,
    left: Duration,
    /// Values found, in walk order.
    values: Vec<HistoryValue>,
}

/// What one version gave.
enum Outcome {
    Searched(usize, u64, Vec<HistoryValue>),
    /// Binary or generated: not for this search.
    Passed,
    Missed,
    /// The time ran out first.
    Late,
}

impl BlobSearch {
    pub fn new(timeout: Duration) -> Self {
        Self {
            history: SecretHistory::default(),
            seen: HashSet::new(),
            at_head: HashSet::new(),
            files: Vec::new(),
            by_path: HashMap::new(),
            planned: 0,
            left: timeout / TIME_SHARE,
            values: Vec::new(),
        }
    }

    /// Starts on a repository whose files on disk hold the versions `at_head`.
    pub fn repository(&mut self, at_head: HashSet<ObjectId>) {
        self.history.scanned = true;
        self.at_head = at_head;
    }

    pub fn commit(&mut self) {
        if self.history.stopped.is_none() {
            self.history.commits += 1;
        }
    }

    /// A commit whose changes are unknown.
    pub fn unreadable_commit(&mut self) {
        self.history.commits_unreadable += 1;
    }

    /// Offers the versions `ids` of the file at `path`.
    pub fn change<'a>(
        &mut self,
        odb: &gix_odb::Handle,
        filters: &Filters,
        path: &str,
        ids: impl Iterator<Item = &'a gix_hash::oid>,
    ) {
        for id in ids {
            if self.at_head.contains(id) || self.seen.contains(id) {
                continue;
            }
            if self.history.stopped.is_some() || !self.wants(filters, path) {
                return;
            }
            self.seen.insert(id.to_owned());
            let size = match odb.try_header(id) {
                Ok(Some(header)) if header.size <= MAX_BLOB => header.size,
                _ => {
                    self.history.blobs_skipped += 1;
                    continue;
                }
            };
            self.planned += size;
            if self.planned > MAX_BYTES {
                self.history.stopped = Some(SecretHistoryLimit::MaxBytes);
                return;
            }
            let place = self.seen.len();
            let file = self.by_path[path];
            self.files[file].versions.push((place, id.to_owned()));
        }
    }

    /// Whether the file at `path` is first-party and not left out. Knows it
    /// from then on.
    fn wants(&mut self, filters: &Filters, path: &str) -> bool {
        if self.by_path.contains_key(path) {
            return true;
        }
        let mut dirs: Vec<String> = path.split('/').map(str::to_string).collect();
        let name = dirs.pop().unwrap_or_default();
        if classify::origin_from_path(&dirs, &name) != Origin::FirstParty
            || filters.excludes(Path::new(path))
        {
            return false;
        }
        self.by_path.insert(path.to_string(), self.files.len());
        self.files.push(File {
            dirs,
            name,
            versions: Vec::new(),
        });
        true
    }

    /// Reads and searches what the walk of one repository offered. `stopped`
    /// says that the walk itself ended early.
    pub fn run(&mut self, objects: PathBuf, stopped: Option<GitLimit>) {
        if let Some(limit) = stopped {
            self.history.stopped.get_or_insert(match limit {
                GitLimit::Timeout => SecretHistoryLimit::Timeout,
                GitLimit::MaxCommits => SecretHistoryLimit::MaxCommits,
            });
        }
        self.by_path.clear();
        let files = std::mem::take(&mut self.files);
        let started = Instant::now();
        let deadline = started + self.left;
        let mut found: Vec<Outcome> = files
            .into_par_iter()
            .map_init(
                || (gix_odb::at(&objects, gix_hash::Kind::Sha1).ok(), Vec::new()),
                |(odb, buffer), file| search_file(odb.as_ref(), buffer, &file, deadline),
            )
            .flatten_iter()
            .collect();
        self.left = self.left.saturating_sub(started.elapsed());
        found.sort_by_key(|outcome| match outcome {
            Outcome::Searched(place, ..) => *place,
            _ => 0,
        });
        for outcome in found {
            match outcome {
                Outcome::Searched(_, bytes, values) => {
                    self.history.blobs += 1;
                    self.history.bytes += bytes;
                    self.values.extend(values);
                }
                Outcome::Passed => {}
                Outcome::Missed => self.history.blobs_skipped += 1,
                Outcome::Late => {
                    self.history.blobs_skipped += 1;
                    self.history
                        .stopped
                        .get_or_insert(SecretHistoryLimit::Timeout);
                }
            }
        }
    }

    /// The counts, without the values whose fingerprints are `in_tree`.
    pub fn finish(mut self, in_tree: &HashSet<u64>) -> SecretHistory {
        count_history(self.values, in_tree, &mut self.history);
        self.history
    }
}

fn search_file(
    odb: Option<&gix_odb::Handle>,
    buffer: &mut Vec<u8>,
    file: &File,
    deadline: Instant,
) -> Vec<Outcome> {
    let mut search = HistorySearch::new(&file.dirs, &file.name);
    file.versions
        .iter()
        .map(|(place, id)| {
            if Instant::now() >= deadline {
                return Outcome::Late;
            }
            let Some(blob) = odb.and_then(|odb| odb.find_blob(id, buffer).ok()) else {
                return Outcome::Missed;
            };
            let start = &blob.data[..blob.data.len().min(decode::BINARY_PROBE)];
            if matches!(decode::decode(start), Decoded::Binary) {
                return Outcome::Passed;
            }
            let size = blob.data.len() as u64;
            if size > MAX_TEXT_BLOB {
                return Outcome::Missed;
            }
            let Decoded::Text { text, .. } = decode::decode(blob.data) else {
                return Outcome::Passed;
            };
            if classify::has_generated_header(&file.name, &text) {
                return Outcome::Passed;
            }
            // Like an extractor, a rule that panics loses one version, not the
            // scan.
            match catch_unwind(AssertUnwindSafe(|| search.search(&text))) {
                Ok(values) => Outcome::Searched(*place, size, values),
                Err(_) => Outcome::Missed,
            }
        })
        .collect()
}
