//! The repository hook: reads git history with the pure-Rust `gix-*` crates
//! and fills the `git` section.
//!
//! Git is repository-level, not per file, so this is not an extractor. It
//! lives in the engine, which is the only code that may touch the file system
//! or mint an identifier. It never runs the `git` binary, never opens a
//! network connection (no `gix` crate that could: `gix-transport` is banned in
//! `deny.toml`, so the `gix` facade is not used) and reads no commit message,
//! branch or tag name, or remote URL: it decodes a commit only for its tree,
//! parents, author email and author time.
//!
//! Only a repository at the top of a scan root is read (`.git` directly under
//! it). A scan of a subdirectory of a repository finds no repository: history
//! of a parent directory would describe files outside the scan, and fixtures
//! inside another repository must not pick up that repository's history.
//! A linked worktree uses its own HEAD and the objects, shared refs and
//! shallow boundaries in the directory named by `commondir`.
//!
//! The walk follows `HEAD` only, breadth first through parents. Merge commits
//! are counted and otherwise ignored: their diff against one parent says
//! nothing about who changed what. At a shallow boundary the commit counts for
//! the timeline and its author, but its file changes are skipped, since a
//! boundary commit "adds" every file the clone kept.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gix_diff::blob::{Algorithm, Diff, InternedInput};
use gix_diff::tree::recorder::Change;
use gix_hash::ObjectId;
use gix_object::FindExt;
use gix_ref::file::ReferenceExt;
use time::OffsetDateTime;

use super::privacy::{Ident, Identifiers};
use super::walk::Root;
use crate::report::{
    AuthorCommits, Authors, CoChange, CoChangePair, FileAuthor, FileHistory, Git, GitCoverage,
    GitLimit, GitStatus, MonthCommits, MAX_PAIRS,
};

/// Commits touching more files than this are left out of co-change: a bulk
/// rename or reformat says nothing about files that belong together.
const MAX_FILES_PER_COMMIT: usize = 100;
/// Blobs over this size are not line-diffed.
const MAX_DIFF_BLOB: usize = 1024 * 1024;
const SECONDS_PER_DAY: i64 = 86_400;

/// Limits and settings of the history walk.
#[derive(Debug, Clone, Copy)]
pub struct GitOptions {
    /// False with `--no-git`.
    pub enabled: bool,
    /// Wall-clock budget for all repositories together.
    pub timeout: Duration,
    /// Most non-merge commits read, across all repositories.
    pub max_commits: u64,
    /// Least commits two files must share to be listed as a co-change pair.
    pub min_support: u64,
}

impl Default for GitOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            timeout: Duration::from_secs(60),
            max_commits: 100_000,
            min_support: 3,
        }
    }
}

/// A file the scan listed and did not leave out by `--include` / `--exclude`.
pub(super) struct ScannedFile {
    pub root_index: usize,
    pub rel: String,
}

#[derive(Default)]
struct FileAcc {
    commits: u64,
    added: u64,
    removed: u64,
    first: i64,
    last: i64,
    authors: HashMap<usize, u64>,
}

struct AuthorAcc {
    id: Option<Ident>,
    commits: u64,
}

/// Everything accumulated across repositories.
struct Acc<'a> {
    ids: &'a Identifiers,
    /// (root index, relative path) to index in `file_ids` and `files`.
    index: HashMap<(usize, String), usize>,
    file_ids: Vec<Option<Ident>>,
    files: Vec<FileAcc>,
    author_index: HashMap<Vec<u8>, usize>,
    authors: Vec<AuthorAcc>,
    timeline: BTreeMap<(i32, u8), u64>,
    pairs: HashMap<(u32, u32), u32>,
    commits: u64,
    merges: u64,
    first: Option<i64>,
    last: Option<i64>,
    unscanned: u64,
    bulk: u64,
}

pub(super) fn collect(
    roots: &[Root],
    scanned: &[ScannedFile],
    ids: &Identifiers,
    options: &GitOptions,
    now: i64,
) -> (Git, GitCoverage) {
    let mut coverage = GitCoverage::default();
    if !options.enabled {
        coverage.status = GitStatus::Disabled;
        return (Git::default(), coverage);
    }
    let mut acc = Acc {
        ids,
        index: HashMap::new(),
        file_ids: Vec::new(),
        files: Vec::new(),
        author_index: HashMap::new(),
        authors: Vec::new(),
        timeline: BTreeMap::new(),
        pairs: HashMap::new(),
        commits: 0,
        merges: 0,
        first: None,
        last: None,
        unscanned: 0,
        bulk: 0,
    };
    for file in scanned {
        acc.index
            .insert((file.root_index, file.rel.clone()), acc.files.len());
        acc.file_ids.push(ids.file(file.root_index, &file.rel));
        acc.files.push(FileAcc::default());
    }

    let deadline = Instant::now() + options.timeout;
    for root in roots {
        let Some(git_dir) = git_dir_of(&root.path) else {
            continue;
        };
        coverage.repositories_found += 1;
        if coverage.stopped_early() {
            continue;
        }
        match read_repository(&git_dir, root.index, &mut acc, options, deadline) {
            Err(Unreadable) => {}
            Ok(report) => {
                coverage.repositories_analyzed += 1;
                coverage.shallow_repositories += u64::from(report.shallow);
                coverage.commits_unreadable += report.unreadable;
                coverage.stopped = coverage.stopped.or(report.stopped);
            }
        }
    }
    coverage.commits_analyzed = acc.commits;
    coverage.status = if coverage.repositories_analyzed > 0 {
        GitStatus::Analyzed
    } else if coverage.repositories_found > 0 {
        GitStatus::Unreadable
    } else {
        GitStatus::NoRepository
    };
    (build(acc, options, now), coverage)
}

impl GitCoverage {
    fn stopped_early(&self) -> bool {
        self.stopped.is_some()
    }
}

/// The git directory of a repository whose `.git` is directly under `root`: a
/// directory, or a `gitdir:` file (a submodule or a linked worktree).
fn git_dir_of(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    let meta = fs::symlink_metadata(&dot_git).ok()?;
    if meta.is_dir() {
        return Some(dot_git);
    }
    if !meta.is_file() {
        return None;
    }
    let text = fs::read_to_string(&dot_git).ok()?;
    let target = text.trim().strip_prefix("gitdir:")?.trim();
    let target = Path::new(target);
    Some(if target.is_absolute() {
        target.to_path_buf()
    } else {
        root.join(target)
    })
}

struct Unreadable;

struct RepoReport {
    shallow: bool,
    unreadable: u64,
    stopped: Option<GitLimit>,
}

fn read_repository(
    git_dir: &Path,
    root_index: usize,
    acc: &mut Acc<'_>,
    options: &GitOptions,
    deadline: Instant,
) -> Result<RepoReport, Unreadable> {
    let hash = gix_hash::Kind::Sha1;
    if !git_dir.join("HEAD").is_file() {
        return Err(Unreadable);
    }
    let common_path = git_dir.join("commondir");
    let store = match fs::symlink_metadata(&common_path) {
        Ok(meta) if meta.is_file() => {
            let common = fs::read_to_string(common_path).map_err(|_| Unreadable)?;
            let common = common.trim_end_matches(['\r', '\n']);
            if common.is_empty() {
                return Err(Unreadable);
            }
            gix_ref::file::Store::for_linked_worktree(
                git_dir.to_path_buf(),
                git_dir.join(common),
                hash,
            )
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            gix_ref::file::Store::at(git_dir.to_path_buf(), hash)
        }
        _ => return Err(Unreadable),
    };
    let common = store.common_dir_resolved();
    let odb = gix_odb::at(common.join("objects"), hash).map_err(|_| Unreadable)?;
    let shallow_path = common.join("shallow");
    let shallow_text = fs::read_to_string(&shallow_path).ok();
    let shallow: HashSet<ObjectId> = shallow_text
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(|line| ObjectId::from_hex(line.trim().as_bytes()).ok())
        .collect();
    let mut report = RepoReport {
        shallow: shallow_text.is_some(),
        unreadable: 0,
        stopped: None,
    };

    let Some(tip) = head_commit(&store, &odb, git_dir)? else {
        return Ok(report);
    };

    let mut seen: HashSet<ObjectId> = HashSet::from([tip]);
    let mut queue: VecDeque<ObjectId> = VecDeque::from([tip]);
    let mut state = gix_diff::tree::State::default();
    let (mut commit_buf, mut tree_a, mut tree_b, mut blob_a, mut blob_b) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());

    while let Some(id) = queue.pop_front() {
        if acc.commits >= options.max_commits {
            report.stopped = Some(GitLimit::MaxCommits);
            break;
        }
        if Instant::now() >= deadline {
            report.stopped = Some(GitLimit::Timeout);
            break;
        }
        let Some(info) = read_commit(&odb, &id, &mut commit_buf) else {
            report.unreadable += 1;
            continue;
        };
        let boundary = shallow.contains(&id);
        if !boundary {
            for parent in &info.parents {
                if seen.insert(*parent) {
                    queue.push_back(*parent);
                }
            }
        }
        if info.parents.len() > 1 {
            acc.merges += 1;
            continue;
        }
        let author = acc.author(&info.author_key);
        acc.record_commit(info.time);

        if boundary {
            continue;
        }
        let parent_tree = match info.parents.first() {
            None => Some(None),
            Some(parent) => read_commit(&odb, parent, &mut commit_buf).map(|p| Some(p.tree)),
        };
        let Some(parent_tree) = parent_tree else {
            continue;
        };
        let Some(changes) = tree_changes(
            &odb,
            parent_tree,
            info.tree,
            &mut state,
            (&mut tree_a, &mut tree_b),
        ) else {
            report.unreadable += 1;
            continue;
        };
        let mut touched: Vec<u32> = Vec::new();
        for change in changes {
            let Some((path, prev, new)) = file_change(&change) else {
                continue;
            };
            let key = (root_index, String::from_utf8_lossy(path).into_owned());
            let Some(&file) = acc.index.get(&key) else {
                acc.unscanned += 1;
                continue;
            };
            let (added, removed) = count_lines(&odb, prev, new, &mut blob_a, &mut blob_b);
            acc.record_file(file, author, info.time, added, removed);
            touched.push(file as u32);
        }
        acc.record_cochange(touched);
    }
    Ok(report)
}

/// The commit `HEAD` points at. `Ok(None)` for an unborn branch (no commits).
fn head_commit(
    store: &gix_ref::file::Store,
    odb: &gix_odb::Handle,
    git_dir: &Path,
) -> Result<Option<ObjectId>, Unreadable> {
    match store.try_find_resolved("HEAD") {
        Ok(Some(mut reference)) => reference
            .peel_to_id(store, odb)
            .map(Some)
            .map_err(|_| Unreadable),
        Ok(None) => Ok(None),
        Err(_) => {
            // A symbolic HEAD whose branch does not exist yet: an empty repository.
            let head = fs::read_to_string(git_dir.join("HEAD")).unwrap_or_default();
            if head.starts_with("ref:") {
                Ok(None)
            } else {
                Err(Unreadable)
            }
        }
    }
}

struct CommitInfo {
    tree: ObjectId,
    parents: Vec<ObjectId>,
    /// Author email, lowercased; the name when the email is empty.
    author_key: Vec<u8>,
    time: Option<i64>,
}

fn read_commit(odb: &gix_odb::Handle, id: &ObjectId, buf: &mut Vec<u8>) -> Option<CommitInfo> {
    let commit = odb.find_commit(id, buf).ok()?;
    let author = commit.author().ok()?;
    let email = author.email.to_vec();
    let key = if email.iter().all(u8::is_ascii_whitespace) {
        author.name.to_vec()
    } else {
        email
    };
    Some(CommitInfo {
        tree: commit.tree(),
        parents: commit.parents().collect(),
        author_key: key.to_ascii_lowercase(),
        time: author.time().ok().map(|time| time.seconds),
    })
}

fn tree_changes(
    odb: &gix_odb::Handle,
    parent: Option<ObjectId>,
    tree: ObjectId,
    state: &mut gix_diff::tree::State,
    buffers: (&mut Vec<u8>, &mut Vec<u8>),
) -> Option<Vec<Change>> {
    let (left_buf, right_buf) = buffers;
    let left = match parent {
        Some(id) => odb.find_tree_iter(&id, left_buf).ok()?,
        None => gix_object::TreeRefIter::from_bytes(&[], gix_hash::Kind::Sha1),
    };
    let right = odb.find_tree_iter(&tree, right_buf).ok()?;
    let mut recorder = gix_diff::tree::Recorder::default();
    gix_diff::tree(left, right, state, odb, &mut recorder).ok()?;
    Some(recorder.records)
}

type Blob<'a> = Option<&'a gix_hash::oid>;

/// The path and blob ids of a change to a file or symlink. Directories and
/// submodules are not files.
fn file_change(change: &Change) -> Option<(&[u8], Blob<'_>, Blob<'_>)> {
    match change {
        Change::Addition {
            entry_mode,
            oid,
            path,
            ..
        } if entry_mode.is_blob_or_symlink() => Some((path.as_slice(), None, Some(oid))),
        Change::Deletion {
            entry_mode,
            oid,
            path,
            ..
        } if entry_mode.is_blob_or_symlink() => Some((path.as_slice(), Some(oid), None)),
        Change::Modification {
            entry_mode,
            previous_oid,
            oid,
            path,
            ..
        } if entry_mode.is_blob_or_symlink() => {
            Some((path.as_slice(), Some(previous_oid), Some(oid)))
        }
        _ => None,
    }
}

/// Lines added and removed by one file change. Binary or very large blobs
/// count zero.
fn count_lines(
    odb: &gix_odb::Handle,
    prev: Blob<'_>,
    new: Blob<'_>,
    buf_a: &mut Vec<u8>,
    buf_b: &mut Vec<u8>,
) -> (u64, u64) {
    let load = |id: Blob<'_>, buf: &mut Vec<u8>| -> Option<usize> {
        match id {
            None => Some(0),
            Some(id) => odb.find_blob(id, buf).ok().map(|blob| blob.data.len()),
        }
    };
    let (Some(len_a), Some(len_b)) = (load(prev, buf_a), load(new, buf_b)) else {
        return (0, 0);
    };
    if prev.is_none() {
        buf_a.clear();
    }
    if new.is_none() {
        buf_b.clear();
    }
    let (a, b) = (
        &buf_a[..len_a.min(buf_a.len())],
        &buf_b[..len_b.min(buf_b.len())],
    );
    if a.len() > MAX_DIFF_BLOB || b.len() > MAX_DIFF_BLOB || is_binary(a) || is_binary(b) {
        return (0, 0);
    }
    let input = InternedInput::new(a, b);
    let diff = Diff::compute(Algorithm::Histogram, &input);
    (
        u64::from(diff.count_additions()),
        u64::from(diff.count_removals()),
    )
}

fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|&b| b == 0)
}

impl Acc<'_> {
    /// Index of the author, minted on first sight.
    fn author(&mut self, key: &[u8]) -> usize {
        if let Some(&index) = self.author_index.get(key) {
            self.authors[index].commits += 1;
            return index;
        }
        let index = self.authors.len();
        self.authors.push(AuthorAcc {
            id: self.ids.author(key),
            commits: 1,
        });
        self.author_index.insert(key.to_vec(), index);
        index
    }

    fn record_commit(&mut self, time: Option<i64>) {
        self.commits += 1;
        let Some(time) = time else { return };
        self.first = Some(self.first.map_or(time, |first| first.min(time)));
        self.last = Some(self.last.map_or(time, |last| last.max(time)));
        if let Ok(date) = OffsetDateTime::from_unix_timestamp(time) {
            *self
                .timeline
                .entry((date.year(), u8::from(date.month())))
                .or_default() += 1;
        }
    }

    fn record_file(&mut self, file: usize, author: usize, time: Option<i64>, add: u64, del: u64) {
        let acc = &mut self.files[file];
        acc.commits += 1;
        acc.added += add;
        acc.removed += del;
        if let Some(time) = time {
            acc.first = if acc.commits == 1 {
                time
            } else {
                acc.first.min(time)
            };
            acc.last = acc.last.max(time);
        }
        *acc.authors.entry(author).or_default() += 1;
    }

    fn record_cochange(&mut self, mut touched: Vec<u32>) {
        if touched.len() > MAX_FILES_PER_COMMIT {
            self.bulk += 1;
            return;
        }
        touched.sort_unstable();
        touched.dedup();
        for (i, &a) in touched.iter().enumerate() {
            for &b in &touched[i + 1..] {
                *self.pairs.entry((a, b)).or_default() += 1;
            }
        }
    }
}

fn age_days(now: i64, time: i64) -> u64 {
    ((now - time).max(0) / SECONDS_PER_DAY) as u64
}

fn build(acc: Acc<'_>, options: &GitOptions, now: i64) -> Git {
    let mut authors: Vec<AuthorCommits> = acc
        .authors
        .iter()
        .map(|a| AuthorCommits {
            id: a.id.clone(),
            commits: a.commits,
        })
        .collect();
    authors.sort_by(|a, b| b.commits.cmp(&a.commits).then_with(|| a.id.cmp(&b.id)));

    let mut authors_per_file: BTreeMap<u64, u64> = BTreeMap::new();
    let mut files = Vec::new();
    let mut files_with_history = 0;
    for (index, file) in acc.files.iter().enumerate() {
        if file.commits == 0 {
            continue;
        }
        files_with_history += 1;
        *authors_per_file
            .entry(file.authors.len() as u64)
            .or_default() += 1;
        let Some(id) = acc.file_ids[index].clone() else {
            continue;
        };
        let mut by_author: Vec<FileAuthor> = file
            .authors
            .iter()
            .filter_map(|(&author, &commits)| {
                Some(FileAuthor {
                    author: acc.authors[author].id.clone()?,
                    commits,
                })
            })
            .collect();
        by_author.sort_by(|a, b| {
            b.commits
                .cmp(&a.commits)
                .then_with(|| a.author.cmp(&b.author))
        });
        files.push(FileHistory {
            id,
            commits: file.commits,
            lines_added: file.added,
            lines_removed: file.removed,
            first_change_age_days: age_days(now, file.first),
            last_change_age_days: age_days(now, file.last),
            distinct_authors: file.authors.len() as u64,
            authors: by_author,
        });
    }
    files.sort_by(|a, b| a.id.cmp(&b.id));

    let mut pairs: Vec<CoChangePair> = Vec::new();
    let mut pairs_total = 0;
    for (&(a, b), &commits) in &acc.pairs {
        if u64::from(commits) < options.min_support {
            continue;
        }
        pairs_total += 1;
        if let (Some(a), Some(b)) = (&acc.file_ids[a as usize], &acc.file_ids[b as usize]) {
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            pairs.push(CoChangePair {
                a: a.clone(),
                b: b.clone(),
                commits: u64::from(commits),
            });
        }
    }
    pairs.sort_by(|x, y| {
        y.commits
            .cmp(&x.commits)
            .then_with(|| x.a.cmp(&y.a))
            .then_with(|| x.b.cmp(&y.b))
    });
    pairs.truncate(MAX_PAIRS);

    Git {
        commits: acc.commits,
        merge_commits: acc.merges,
        first_commit_age_days: acc.last.map(|_| age_days(now, acc.first.unwrap_or(now))),
        last_commit_age_days: acc.last.map(|last| age_days(now, last)),
        timeline: acc
            .timeline
            .into_iter()
            .map(|((year, month), commits)| MonthCommits {
                year,
                month,
                commits,
            })
            .collect(),
        authors: Authors {
            count: authors.len() as u64,
            commits: authors,
        },
        files_with_history,
        authors_per_file,
        changes_to_unscanned_paths: acc.unscanned,
        files,
        co_change: CoChange {
            min_support: options.min_support,
            max_files_per_commit: MAX_FILES_PER_COMMIT as u64,
            bulk_commits_skipped: acc.bulk,
            pairs_total,
            pairs,
        },
    }
}
