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
//!
//! The walk also offers each changed file version to `history_secrets`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gix_diff::blob::{Algorithm, Diff, InternedInput};
use gix_diff::tree::recorder::Change;
use gix_hash::ObjectId;
use gix_object::{FindExt, FindHeader};
use gix_ref::file::ReferenceExt;
use rayon::prelude::*;
use time::OffsetDateTime;

use super::history_secrets::BlobSearch;
#[cfg(test)]
use super::input::FileKey;
use super::privacy::{Ident, Identifiers};
use super::walk::{Entry, Filters, Root};
use crate::report::{
    AreaAuthor, AreaHistory, AuthorCommits, Authors, CoChange, CoChangePair, FileAuthor,
    FileHistory, Git, GitCoverage, GitLimit, GitStatus, Mainline, MainlineBranch, MainlineStatus,
    MonthCommits, Secrets, Source, MAX_PAIRS,
};
use time::format_description::well_known::Rfc3339;

/// Commits touching more files than this are left out of co-change: a bulk
/// rename or reformat says nothing about files that belong together.
const MAX_FILES_PER_COMMIT: usize = 100;
/// Blobs over this size are not line-diffed.
const MAX_DIFF_BLOB: usize = 1024 * 1024;
const SECONDS_PER_DAY: i64 = 86_400;
/// Commits this many days old or younger are recent.
const RECENT_DAYS: u64 = 90;

/// Limits and settings of the history walk.
#[derive(Debug, Clone)]
pub struct GitOptions {
    /// False with `--no-git`.
    pub enabled: bool,
    /// Wall-clock budget for all repositories together.
    pub timeout: Duration,
    /// Most non-merge commits read, across all repositories.
    pub max_commits: u64,
    /// Least commits two files must share to be listed as a co-change pair.
    pub min_support: u64,
    /// File of author identity mappings in `.mailmap` format, used for
    /// repositories that have no `.mailmap` of their own.
    pub author_alias: Option<PathBuf>,
}

impl Default for GitOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            timeout: Duration::from_secs(60),
            max_commits: 100_000,
            min_support: 3,
            author_alias: None,
        }
    }
}

/// Author identity mappings in git `.mailmap` format. Applied to commit
/// authors before their identifier is hashed, so two emails or names of one
/// person count as one author. The mappings hold names and emails and are
/// never written to the Report.
#[derive(Debug, Default, Clone)]
pub(super) struct Mailmap {
    rules: Vec<MailRule>,
}

#[derive(Debug, Clone)]
struct MailRule {
    /// Commit email to match, ASCII lowercased.
    old_email: Vec<u8>,
    /// Commit name to match when a rule names the old identity, ASCII
    /// lowercased. `None` matches any name with `old_email`.
    old_name: Option<Vec<u8>>,
    /// Proper name to report as the author; `None` keeps the commit name.
    new_name: Option<Vec<u8>>,
    /// Proper email to report as the author, ASCII lowercased; `None` keeps
    /// the commit email.
    new_email: Option<Vec<u8>>,
}

/// Trims ASCII whitespace from both ends of a byte slice.
fn trim_bytes(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

/// Splits `name <email>` at the first `<`: the trimmed name (possibly empty)
/// and the trimmed address inside `<...>`. Returns the rest after `>`.
fn parse_identity(line: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let open = line.iter().position(|&b| b == b'<')?;
    let close = line[open + 1..].iter().position(|&b| b == b'>')? + open + 1;
    let name = trim_bytes(&line[..open]);
    let email = trim_bytes(&line[open + 1..close]);
    Some((name, email, &line[close + 1..]))
}

impl Mailmap {
    fn parse(text: &[u8]) -> Self {
        let mut rules = Vec::new();
        for raw_line in text.split(|&b| b == b'\n') {
            let line = trim_bytes(raw_line.strip_suffix(b"\r").unwrap_or(raw_line));
            if line.is_empty() || line[0] == b'#' {
                continue;
            }
            let Some((name1, email1, rest)) = parse_identity(line) else {
                continue;
            };
            // A second `<...>` makes this a two-identity rule: the first
            // identity is the proper one, the second the commit one to match.
            let rule = if rest.contains(&b'<') {
                let Some((name2, email2, _)) = parse_identity(rest) else {
                    continue;
                };
                if email2.is_empty() {
                    continue;
                }
                MailRule {
                    old_email: email2.to_ascii_lowercase(),
                    old_name: (!name2.is_empty()).then(|| name2.to_ascii_lowercase()),
                    new_name: (!name1.is_empty()).then(|| name1.to_vec()),
                    new_email: (!email1.is_empty()).then(|| email1.to_ascii_lowercase()),
                }
            } else {
                // One identity: commits with this email get the proper name,
                // and the email stays as it is.
                if email1.is_empty() {
                    continue;
                }
                MailRule {
                    old_email: email1.to_ascii_lowercase(),
                    old_name: None,
                    new_name: (!name1.is_empty()).then(|| name1.to_vec()),
                    new_email: None,
                }
            };
            rules.push(rule);
        }
        Self { rules }
    }

    /// The mapped `(name, email)` for a commit author, or the author as is
    /// when no rule matches. First matching rule in file order wins.
    fn map(&self, name: &[u8], email: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let lower_email = email.to_ascii_lowercase();
        let lower_name = name.to_ascii_lowercase();
        for rule in &self.rules {
            let name_matches = rule.old_name.as_deref().is_none_or(|old| old == lower_name);
            if rule.old_email == lower_email && name_matches {
                return (
                    rule.new_name.clone().unwrap_or_else(|| name.to_vec()),
                    rule.new_email.clone().unwrap_or(lower_email),
                );
            }
        }
        (name.to_vec(), email.to_vec())
    }
}

/// Reads an `--author-alias` file. The message names only the argument path.
pub(super) fn load_alias(path: &Path) -> Result<Mailmap, String> {
    let text = fs::read(path).map_err(|error| {
        format!(
            "cannot read --author-alias file {}: {error}",
            path.display()
        )
    })?;
    Ok(Mailmap::parse(&text))
}

/// The key an author identity is hashed under: the ASCII lowercased email, or
/// the lowercased name when the email is empty or whitespace only.
fn author_key(name: &[u8], email: &[u8]) -> Vec<u8> {
    let email = email.to_ascii_lowercase();
    if email.iter().all(u8::is_ascii_whitespace) {
        name.to_ascii_lowercase()
    } else {
        email
    }
}

/// A file the scan listed and did not leave out by `--include` / `--exclude`.
pub(super) struct ScannedFile {
    pub root_index: usize,
    pub rel: String,
    pub size: u64,
    /// The scan opens it: a regular file that is the repository's own.
    pub read: bool,
}

/// `HEAD` tree membership by scan root, for the secret-tracking join.
/// `state` returns `Some(true)` when `HEAD`'s tree holds a blob or symlink at
/// the file's relative path, `Some(false)` when `HEAD` was read and has no
/// file there, and `None` when membership is unknown (`--no-git`, no
/// repository at the root, or `HEAD` or its tree could not be read).
#[derive(Debug, Default)]
pub(super) struct SecretMembership {
    head_files: BTreeMap<usize, BTreeSet<Vec<u8>>>,
}

impl SecretMembership {
    pub(super) fn state(&self, root_index: usize, rel: &str) -> Option<bool> {
        self.head_files
            .get(&root_index)
            .map(|paths| paths.contains(rel.as_bytes()))
    }
}

/// Folds per-file secret hit counts in `secrets` into its fixed tracking
/// buckets, using the `HEAD` membership of each walked file. Call after the
/// secrets extractor has finished and before the report is serialized.
pub(super) fn apply_secret_tracking(
    membership: &SecretMembership,
    secrets: &mut Secrets,
    entries: &[Entry],
) {
    secrets.track_file_hits(|file| {
        let entry = entries.get(file.index())?;
        membership.state(entry.root_index, &entry.rel())
    });
}

#[derive(Default)]
struct FileAcc {
    /// Size on disk.
    size: u64,
    /// See `ScannedFile::read`.
    read: bool,
    commits: u64,
    added: u64,
    removed: u64,
    first: i64,
    last: i64,
    /// Merged author index to commits.
    authors: HashMap<usize, u64>,
    /// Distinct raw author indices that touched the file.
    raw_authors: HashSet<usize>,
}

struct AuthorAcc {
    id: Option<Ident>,
    commits: u64,
    last: Option<i64>,
}

/// One top-level directory of a root.
#[derive(Default)]
struct AreaAcc {
    commits: u64,
    recent: u64,
    /// By merged author index.
    authors: BTreeMap<usize, AreaAuthorAcc>,
}

#[derive(Default)]
struct AreaAuthorAcc {
    commits: u64,
    recent: u64,
    added: u64,
}

/// Everything accumulated across repositories.
struct Acc<'a> {
    ids: &'a Identifiers,
    /// (root index, relative path) to index in `file_ids` and `files`.
    index: HashMap<(usize, String), usize>,
    file_ids: Vec<Option<Ident>>,
    files: Vec<FileAcc>,
    /// By root index and top-level directory name (`.` for the root's files).
    areas: BTreeMap<(usize, String), AreaAcc>,
    /// Merged author identity key to index in `authors`.
    author_index: HashMap<Vec<u8>, usize>,
    authors: Vec<AuthorAcc>,
    /// Raw author identity keys, counted only, for `Authors.raw_count` and
    /// per-file `raw_distinct_authors`.
    raw_author_index: HashMap<Vec<u8>, usize>,
    timeline: BTreeMap<(i32, u8), u64>,
    pairs: HashMap<(u32, u32), u32>,
    commits: u64,
    merges: u64,
    first: Option<i64>,
    last: Option<i64>,
    unscanned: u64,
    bulk: u64,
    now: i64,
    secrets: BlobSearch,
}

/// How many commits of another ref are read before a comparison with it is
/// given up as unknown.
const MAX_BEHIND: u64 = 100_000;

/// What the repositories at the scan roots gave.
pub(super) struct Collected {
    pub git: Git,
    pub coverage: GitCoverage,
    pub source: Option<Source>,
    pub membership: SecretMembership,
    pub secrets: BlobSearch,
}

/// Reads the repository at the top of each root. `filters` holds each root's
/// `--include` / `--exclude` globs, in root order.
pub(super) fn collect(
    roots: &[Root],
    filters: &[Filters],
    scanned: &[ScannedFile],
    ids: &Identifiers,
    options: &GitOptions,
    now: i64,
    alias: &Mailmap,
) -> Collected {
    let mut coverage = GitCoverage::default();
    if !options.enabled {
        coverage.status = GitStatus::Disabled;
        return Collected {
            git: Git::default(),
            coverage,
            source: None,
            membership: SecretMembership::default(),
            secrets: BlobSearch::new(options.timeout),
        };
    }
    let mut acc = Acc {
        ids,
        index: HashMap::new(),
        file_ids: Vec::new(),
        files: Vec::new(),
        areas: BTreeMap::new(),
        author_index: HashMap::new(),
        authors: Vec::new(),
        raw_author_index: HashMap::new(),
        timeline: BTreeMap::new(),
        pairs: HashMap::new(),
        commits: 0,
        merges: 0,
        first: None,
        last: None,
        unscanned: 0,
        bulk: 0,
        now,
        secrets: BlobSearch::new(options.timeout),
    };
    for file in scanned {
        acc.index
            .insert((file.root_index, file.rel.clone()), acc.files.len());
        acc.file_ids.push(ids.file(file.root_index, &file.rel));
        acc.files.push(FileAcc {
            size: file.size,
            read: file.read,
            ..FileAcc::default()
        });
    }

    let deadline = Instant::now() + options.timeout;
    let scanned_roots: HashSet<usize> = scanned.iter().map(|file| file.root_index).collect();
    let mut head_files: BTreeMap<usize, BTreeSet<Vec<u8>>> = BTreeMap::new();
    let mut source = None;
    for (root, filters) in roots.iter().zip(filters) {
        let Some(git_dir) = git_dir_of(&root.path) else {
            continue;
        };
        coverage.repositories_found += 1;
        if coverage.stopped_early() {
            continue;
        }
        // Only the first repository, in root order, describes the scanned
        // commit; later ones are read for history only.
        let want_source = source.is_none();
        let want_membership = scanned_roots.contains(&root.index);
        match read_repository(
            &git_dir,
            &root.path,
            root.index,
            filters,
            &mut acc,
            options,
            deadline,
            want_source,
            want_membership,
            alias,
        ) {
            Err(Unreadable) => {}
            Ok(report) => {
                coverage.repositories_analyzed += 1;
                coverage.shallow_repositories += u64::from(report.shallow);
                coverage.commits_unreadable += report.unreadable;
                coverage.stopped = coverage.stopped.or(report.stopped);
                if let Some(paths) = report.head_files {
                    head_files.insert(root.index, paths);
                }
                if source.is_none() {
                    source = report.source.map(|found| Source {
                        head: ids.commit(&found.head.to_string()),
                        head_time: found.head_time.and_then(|time| {
                            OffsetDateTime::from_unix_timestamp(time)
                                .ok()
                                .and_then(|date| date.format(&Rfc3339).ok())
                        }),
                        dirty: found.dirty,
                        commits_behind_upstream: found.behind,
                        mainline: found.mainline,
                    });
                }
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
    let (git, secrets) = build(acc, options);
    Collected {
        git,
        coverage,
        source,
        membership: SecretMembership { head_files },
        secrets,
    }
}

impl GitCoverage {
    fn stopped_early(&self) -> bool {
        self.stopped.is_some()
    }
}

/// The git directory of a repository whose `.git` is directly under `root`: a
/// directory, or a `gitdir:` file (a submodule or a linked worktree).
pub(super) fn git_dir_of(root: &Path) -> Option<PathBuf> {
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

/// The directory that holds a git directory's shared objects, refs and config:
/// the one `commondir` names for a linked worktree, else `git_dir` itself.
/// `None` when `commondir` exists and cannot be read.
pub(super) fn common_dir_of(git_dir: &Path) -> Option<PathBuf> {
    let path = git_dir.join("commondir");
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => {
            let text = fs::read_to_string(path).ok()?;
            let common = text.trim_end_matches(['\r', '\n']);
            (!common.is_empty()).then(|| git_dir.join(common))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(git_dir.to_path_buf()),
        _ => None,
    }
}

struct Unreadable;

struct RepoReport {
    shallow: bool,
    unreadable: u64,
    stopped: Option<GitLimit>,
    /// The HEAD commit and working-tree state, for `meta.source`.
    source: Option<RepoSource>,
    /// Every file path in the `HEAD` tree, when it was read for secret
    /// membership. `None` when the tree could not be read (unknown).
    head_files: Option<BTreeSet<Vec<u8>>>,
}

/// Raw source facts of one repository, before the privacy layer.
struct RepoSource {
    head: ObjectId,
    head_time: Option<i64>,
    dirty: bool,
    behind: Option<u64>,
    mainline: Mainline,
}

#[allow(clippy::too_many_arguments)]
fn read_repository(
    git_dir: &Path,
    root: &Path,
    root_index: usize,
    filters: &Filters,
    acc: &mut Acc<'_>,
    options: &GitOptions,
    deadline: Instant,
    want_source: bool,
    want_membership: bool,
    alias: &Mailmap,
) -> Result<RepoReport, Unreadable> {
    let hash = gix_hash::Kind::Sha1;
    if !git_dir.join("HEAD").is_file() {
        return Err(Unreadable);
    }
    let common = common_dir_of(git_dir).ok_or(Unreadable)?;
    if !has_known_format(&common) {
        return Err(Unreadable);
    }
    let store = if common == git_dir {
        gix_ref::file::Store::at(git_dir.to_path_buf(), hash)
    } else {
        gix_ref::file::Store::for_linked_worktree(git_dir.to_path_buf(), common, hash)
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
        source: None,
        head_files: None,
    };

    let Some(tip) = head_commit(&store, &odb, git_dir)? else {
        if want_membership {
            // A readable repository with no commit has no file in HEAD.
            report.head_files = Some(BTreeSet::new());
        }
        acc.secrets.repository(HashSet::new());
        return Ok(report);
    };
    // A repository's own `.mailmap` wins; `--author-alias` stands in for
    // repositories that have none.
    let mailmap = match fs::read(root.join(".mailmap")) {
        Ok(text) => Mailmap::parse(&text),
        Err(_) => alias.clone(),
    };
    let head = read_commit(&odb, &tip, &mut Vec::new()).ok_or(Unreadable)?;
    let head_tree = head_tree_files(&odb, head.tree, deadline);
    // The extractors read the version at `HEAD` when they read the file and
    // the file on disk is that version. A deleted or edited file is not.
    let same_size: Vec<_> = head_tree
        .iter()
        .flatten()
        .filter(|(path, id)| {
            let path = String::from_utf8_lossy(path).into_owned();
            acc.index.get(&(root_index, path)).is_some_and(|&file| {
                let file = &acc.files[file];
                file.read && matches!(odb.try_header(id), Ok(Some(h)) if h.size == file.size)
            })
        })
        .collect();
    acc.secrets.repository(
        same_size
            .into_par_iter()
            .filter(|(path, id)| {
                Instant::now() < deadline
                    && blob_id_of(&root.join(path_from_bytes(path))).as_ref() == Some(*id)
            })
            .map(|(_, id)| *id)
            .collect(),
    );
    if want_membership {
        report.head_files = head_tree.map(|files| files.into_keys().collect());
    }
    let dirty = want_source && is_dirty(root, git_dir, &odb, head.tree, deadline);

    let mut seen: HashSet<ObjectId> = HashSet::from([tip]);
    let mut queue: VecDeque<ObjectId> = VecDeque::from([tip]);
    let mut state = gix_diff::tree::State::default();
    // Whether the walk reached every commit that `HEAD` has.
    let mut whole = true;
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
            acc.secrets.unreadable_commit();
            whole = false;
            continue;
        };
        let boundary = shallow.contains(&id);
        whole &= !is_cut(&shallow, &id, &info);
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
        let (author, raw_author) = acc.author(&info, &mailmap);
        acc.record_commit(info.time);

        if boundary {
            continue;
        }
        let parent_tree = match info.parents.first() {
            None => Some(None),
            Some(parent) => read_commit(&odb, parent, &mut commit_buf).map(|p| Some(p.tree)),
        };
        let Some(parent_tree) = parent_tree else {
            acc.secrets.unreadable_commit();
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
            acc.secrets.unreadable_commit();
            continue;
        };
        acc.secrets.commit();
        let recent = info
            .time
            .is_some_and(|time| age_days(acc.now, time) <= RECENT_DAYS);
        let mut touched: Vec<u32> = Vec::new();
        // Lines added per area this commit touched.
        let mut areas: BTreeMap<String, u64> = BTreeMap::new();
        for change in changes {
            let Some((path, prev, new)) = file_change(&change) else {
                continue;
            };
            let key = (root_index, String::from_utf8_lossy(path).into_owned());
            acc.secrets
                .change(&odb, filters, &key.1, [new, prev].into_iter().flatten());
            let Some(&file) = acc.index.get(&key) else {
                acc.unscanned += 1;
                continue;
            };
            let (added, removed) = count_lines(&odb, prev, new, &mut blob_a, &mut blob_b);
            acc.record_file(file, author, raw_author, info.time, added, removed);
            touched.push(file as u32);
            let area = key.1.split_once('/').map_or(".", |(top, _)| top);
            *areas.entry(area.to_string()).or_default() += added;
        }
        for (area, added) in areas {
            let area = acc.areas.entry((root_index, area)).or_default();
            area.commits += 1;
            area.recent += u64::from(recent);
            let by_author = area.authors.entry(author).or_default();
            by_author.commits += 1;
            by_author.recent += u64::from(recent);
            by_author.added += added;
        }
        acc.record_cochange(touched);
    }
    acc.secrets.run(common.join("objects"), report.stopped);
    if want_source {
        let walked = HeadHistory {
            tip,
            seen: &seen,
            gap: match report.stopped {
                Some(_) => Some(MainlineStatus::LimitHit),
                None if !whole => Some(MainlineStatus::HistoryIncomplete),
                None => None,
            },
        };
        let behind = commits_behind(&store, &odb, common, git_dir, &shallow, &walked, deadline);
        let mainline = compare_with_mainline(&store, &odb, common, &shallow, &walked, deadline);
        report.source = Some(RepoSource {
            head: tip,
            head_time: head.time,
            dirty,
            behind,
            mainline,
        });
    }
    Ok(report)
}

/// Whether the repository keeps its objects and refs the way this reads them.
/// `config` names another object hash or ref storage under `extensions`.
fn has_known_format(common: &Path) -> bool {
    let config = fs::read(common.join("config")).unwrap_or_default();
    let mut in_extensions = false;
    String::from_utf8_lossy(&config).lines().all(|line| {
        let mut line = line.trim();
        if let Some((section, rest)) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
            in_extensions = section.trim().eq_ignore_ascii_case("extensions");
            line = rest;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_extensions) else {
            return true;
        };
        let value = value.split(['#', ';']).next().unwrap_or_default();
        let value = value.trim().trim_matches('"');
        match key.trim().to_ascii_lowercase().as_str() {
            "objectformat" => value == "sha1",
            "refstorage" => value == "files",
            _ => true,
        }
    })
}

/// The id git gives the content of a regular file. `None` when it cannot be
/// read.
fn blob_id_of(path: &Path) -> Option<ObjectId> {
    let meta = fs::symlink_metadata(path).ok().filter(|m| m.is_file())?;
    let mut file = fs::File::open(path).ok()?;
    let mut hasher = gix_hash::hasher(gix_hash::Kind::Sha1);
    hasher.update(&gix_object::encode::loose_header(
        gix_object::Kind::Blob,
        meta.len(),
    ));
    let mut buffer = vec![0; 64 * 1024];
    loop {
        match file.read(&mut buffer).ok()? {
            0 => return hasher.try_finalize().ok(),
            read => hasher.update(&buffer[..read]),
        }
    }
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
            // A symbolic HEAD whose branch does not exist yet: an empty
            // repository. A branch that exists and cannot be read is not.
            let head = fs::read_to_string(git_dir.join("HEAD")).unwrap_or_default();
            match head.strip_prefix("ref:").map(|name| name.trim()) {
                Some(branch) if matches!(store.try_find(branch), Ok(None)) => Ok(None),
                _ => Err(Unreadable),
            }
        }
    }
}

/// What the walk from `HEAD` found.
struct HeadHistory<'a> {
    tip: ObjectId,
    /// The commits reachable from `tip`, as far as the walk went.
    seen: &'a HashSet<ObjectId>,
    /// Why `seen` may lack some.
    gap: Option<MainlineStatus>,
}

/// Whether the parents of a commit were left out by a shallow clone.
fn is_cut(shallow: &HashSet<ObjectId>, id: &ObjectId, info: &CommitInfo) -> bool {
    shallow.contains(id) && !info.parents.is_empty()
}

/// Commits the branch's upstream ref has that `HEAD` does not, as of the last
/// fetch. `None` when there is no upstream ref, the count hit a limit, or the
/// history needed for it is not all there.
fn commits_behind(
    store: &gix_ref::file::Store,
    odb: &gix_odb::Handle,
    common: &Path,
    git_dir: &Path,
    shallow: &HashSet<ObjectId>,
    head: &HeadHistory<'_>,
    deadline: Instant,
) -> Option<u64> {
    let name = upstream_ref(common, git_dir)?;
    let mut reference = store.try_find_resolved(name.as_str()).ok()??;
    let tip = reference.peel_to_id(store, odb).ok()?;
    if tip == head.tip {
        return Some(0);
    }
    if head.gap == Some(MainlineStatus::LimitHit) {
        return None;
    }
    let mut seen: HashSet<ObjectId> = HashSet::new();
    let mut queue: VecDeque<ObjectId> = VecDeque::from([tip]);
    let mut buf = Vec::new();
    let mut count = 0u64;
    while let Some(id) = queue.pop_front() {
        if head.seen.contains(&id) || !seen.insert(id) {
            continue;
        }
        count += 1;
        if count > MAX_BEHIND || Instant::now() >= deadline {
            return None;
        }
        let info = read_commit(odb, &id, &mut buf)?;
        // A walk that does not end at a commit of `HEAD` may have passed one
        // that the gap hides.
        if is_cut(shallow, &id, &info) || (info.parents.is_empty() && head.gap.is_some()) {
            return None;
        }
        queue.extend(info.parents);
    }
    Some(count)
}

/// Where `HEAD` stands against the remote's default branch.
fn compare_with_mainline(
    store: &gix_ref::file::Store,
    odb: &gix_odb::Handle,
    common: &Path,
    shallow: &HashSet<ObjectId>,
    head: &HeadHistory<'_>,
    deadline: Instant,
) -> Mainline {
    let Some((tip, branch)) = mainline_tip(store, odb, common) else {
        return Mainline {
            status: MainlineStatus::NoRemoteDefault,
            default_branch: None,
            ahead: None,
            behind: None,
        };
    };
    let unknown = |status| Mainline {
        status,
        default_branch: Some(branch),
        ahead: None,
        behind: None,
    };
    let compared = |ahead: usize, behind: usize| Mainline {
        status: MainlineStatus::Compared,
        default_branch: Some(branch),
        ahead: Some(ahead as u64),
        behind: Some(behind as u64),
    };
    if tip == head.tip {
        return compared(0, 0);
    }
    if let Some(gap) = head.gap {
        return unknown(gap);
    }
    let mut seen: HashSet<ObjectId> = HashSet::from([tip]);
    let mut queue: VecDeque<ObjectId> = VecDeque::from([tip]);
    let mut buf = Vec::new();
    while let Some(id) = queue.pop_front() {
        if seen.len() as u64 > MAX_BEHIND || Instant::now() >= deadline {
            return unknown(MainlineStatus::LimitHit);
        }
        let Some(info) = read_commit(odb, &id, &mut buf).filter(|info| !is_cut(shallow, &id, info))
        else {
            return unknown(MainlineStatus::HistoryIncomplete);
        };
        for parent in info.parents {
            if seen.insert(parent) {
                queue.push_back(parent);
            }
        }
    }
    compared(
        head.seen.difference(&seen).count(),
        seen.difference(head.seen).count(),
    )
}

/// The commit of the first remote ref that says what the mainline is and can
/// be read, and how it was found. A `HEAD` that names a deleted branch does not
/// resolve, so the next name is tried.
fn mainline_tip(
    store: &gix_ref::file::Store,
    odb: &gix_odb::Handle,
    common: &Path,
) -> Option<(ObjectId, MainlineBranch)> {
    let config = fs::read_to_string(common.join("config")).unwrap_or_default();
    let named: BTreeSet<&str> = config
        .lines()
        .filter_map(|line| line.trim().strip_prefix("[remote \"")?.strip_suffix("\"]"))
        .filter(|name| *name != "origin")
        .collect();
    let mut names = std::iter::once("origin").chain(named).flat_map(|remote| {
        [
            ("HEAD", MainlineBranch::RemoteHead),
            ("main", MainlineBranch::GuessedFromName),
            ("master", MainlineBranch::GuessedFromName),
        ]
        .map(|(name, branch)| (format!("refs/remotes/{remote}/{name}"), branch))
    });
    names.find_map(|(name, branch)| {
        let mut reference = store.try_find_resolved(name.as_str()).ok()??;
        let tip = reference.peel_to_id(store, odb).ok()?;
        read_commit(odb, &tip, &mut Vec::new()).map(|_| (tip, branch))
    })
}

/// The full ref name of the current branch's upstream, from local config and
/// refs only. Falls back to `refs/remotes/origin/<branch>`.
fn upstream_ref(common: &Path, git_dir: &Path) -> Option<String> {
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let branch = head.trim().strip_prefix("ref: refs/heads/")?.to_string();
    let mut remote = None;
    let mut merge = None;
    if let Ok(config) = fs::read_to_string(common.join("config")) {
        let mut in_branch = false;
        for line in config.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_branch = line
                    .strip_prefix("[branch \"")
                    .and_then(|rest| rest.strip_suffix("\"]"))
                    .is_some_and(|name| name == branch);
                continue;
            }
            if !in_branch {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                match key.trim() {
                    "remote" => remote = Some(value.trim().to_string()),
                    "merge" => merge = Some(value.trim().to_string()),
                    _ => {}
                }
            }
        }
    }
    match (remote, merge) {
        (Some(remote), Some(merge)) if remote == "." => Some(merge),
        (Some(remote), Some(merge)) => Some(format!(
            "refs/remotes/{remote}/{}",
            merge.strip_prefix("refs/heads/").unwrap_or(&merge)
        )),
        _ => Some(format!("refs/remotes/origin/{branch}")),
    }
}

/// A file in the index: its blob id, size and modification time.
struct IndexFile {
    id: ObjectId,
    size: u32,
    mtime: u32,
}

/// Whether the index or the working tree differs from the tree of `HEAD`.
///
/// The index is compared with `HEAD`, then each indexed file with the
/// working tree (by stat first, by content when the stat differs), then the
/// working tree is walked for untracked files that git does not ignore. A
/// missing or unreadable index counts as empty, as in git. Returns early,
/// with what it found so far, when the deadline passes.
fn is_dirty(
    root: &Path,
    git_dir: &Path,
    odb: &gix_odb::Handle,
    head_tree: ObjectId,
    deadline: Instant,
) -> bool {
    let index = gix_index::File::at(
        git_dir.join("index"),
        gix_hash::Kind::Sha1,
        true,
        gix_index::decode::Options::default(),
    )
    .ok();
    let mut indexed: BTreeMap<Vec<u8>, IndexFile> = BTreeMap::new();
    if let Some(index) = &index {
        for entry in index.entries() {
            if entry.stage() != gix_index::entry::Stage::Unconflicted || entry.mode.is_submodule() {
                continue;
            }
            indexed.insert(
                entry.path(index).to_vec(),
                IndexFile {
                    id: entry.id,
                    size: entry.stat.size,
                    mtime: entry.stat.mtime.secs,
                },
            );
        }
    }

    let mut head_files: BTreeMap<Vec<u8>, ObjectId> = BTreeMap::new();
    tree_files(odb, head_tree, &mut head_files);
    if head_files.len() != indexed.len() {
        return true;
    }
    for (path, id) in &head_files {
        match indexed.get(path) {
            Some(file) if file.id == *id => {}
            _ => return true,
        }
    }

    let mut blob = Vec::new();
    for (path, file) in &indexed {
        if Instant::now() >= deadline {
            return false;
        }
        let full = root.join(path_from_bytes(path));
        let Ok(meta) = fs::symlink_metadata(&full) else {
            return true;
        };
        if meta.is_dir() {
            // A submodule directory: its commit id is not compared.
            continue;
        }
        if meta.len() == u64::from(file.size) && mtime_secs(&meta) == file.mtime {
            continue;
        }
        let Ok(known) = odb.find_blob(&file.id, &mut blob) else {
            return true;
        };
        let same = if meta.is_symlink() {
            fs::read_link(&full).is_ok_and(|target| path_bytes(target.as_os_str()) == known.data)
        } else {
            fs::read(&full).is_ok_and(|data| data == known.data)
        };
        if !same {
            return true;
        }
    }

    let mut builder = ignore::WalkBuilder::new(root);
    builder
        .hidden(false)
        .follow_links(false)
        .filter_entry(|entry| entry.file_name() != ".git");
    for entry in builder.build().flatten() {
        if Instant::now() >= deadline {
            return false;
        }
        if entry.file_type().is_some_and(|kind| kind.is_dir()) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        if !indexed.contains_key(&path_bytes(rel.as_os_str())) {
            return true;
        }
    }
    false
}

/// Every file (blob or symlink) in the `HEAD` tree with its blob id, by
/// slash-separated raw path bytes. Submodule entries are left out. Returns `None` when the
/// tree or any subtree cannot be read, or the deadline passes, so an unread
/// tree never makes a path look absent.
fn head_tree_files(
    odb: &gix_odb::Handle,
    tree: ObjectId,
    deadline: Instant,
) -> Option<BTreeMap<Vec<u8>, ObjectId>> {
    use gix_object::bstr::ByteSlice;
    use gix_object::tree::EntryKind;

    let mut files = BTreeMap::new();
    let mut stack = vec![(tree, Vec::new())];
    let mut buf = Vec::new();
    while let Some((id, prefix)) = stack.pop() {
        if Instant::now() >= deadline {
            return None;
        }
        let entries = odb.find_tree_iter(&id, &mut buf).ok()?;
        for entry in entries {
            let entry = entry.ok()?;
            let mut path = prefix.clone();
            path.extend_from_slice(entry.filename.as_bytes());
            match entry.mode.kind() {
                EntryKind::Tree => {
                    path.push(b'/');
                    stack.push((entry.oid.to_owned(), path));
                }
                EntryKind::Blob | EntryKind::BlobExecutable | EntryKind::Link => {
                    files.insert(path, entry.oid.to_owned());
                }
                EntryKind::Commit => {}
            }
        }
    }
    Some(files)
}

/// Every file (blob or symlink) in a tree, by slash-separated path. Submodule
/// entries are left out.
fn tree_files(odb: &gix_odb::Handle, tree: ObjectId, out: &mut BTreeMap<Vec<u8>, ObjectId>) {
    use gix_object::bstr::ByteSlice;
    use gix_object::tree::EntryKind;

    let mut stack = vec![(tree, Vec::new())];
    let mut buf = Vec::new();
    while let Some((id, prefix)) = stack.pop() {
        let Ok(entries) = odb.find_tree_iter(&id, &mut buf) else {
            continue;
        };
        for entry in entries.flatten() {
            let mut path = prefix.clone();
            path.extend_from_slice(entry.filename.as_bytes());
            match entry.mode.kind() {
                EntryKind::Tree => {
                    path.push(b'/');
                    stack.push((entry.oid.to_owned(), path));
                }
                EntryKind::Blob | EntryKind::BlobExecutable | EntryKind::Link => {
                    out.insert(path, entry.oid.to_owned());
                }
                EntryKind::Commit => {}
            }
        }
    }
}

fn mtime_secs(meta: &fs::Metadata) -> u32 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_secs().min(u64::from(u32::MAX)) as u32)
        .unwrap_or(0)
}

#[cfg(unix)]
fn path_bytes(path: &std::ffi::OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_bytes().to_vec()
}

#[cfg(not(unix))]
fn path_bytes(path: &std::ffi::OsStr) -> Vec<u8> {
    path.to_string_lossy().replace('\\', "/").into_bytes()
}

#[cfg(unix)]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).replace('/', std::path::MAIN_SEPARATOR_STR))
}

struct CommitInfo {
    tree: ObjectId,
    parents: Vec<ObjectId>,
    /// Author name and email as the commit records them, before any mailmap.
    author_name: Vec<u8>,
    author_email: Vec<u8>,
    time: Option<i64>,
}

fn read_commit(odb: &gix_odb::Handle, id: &ObjectId, buf: &mut Vec<u8>) -> Option<CommitInfo> {
    let commit = odb.find_commit(id, buf).ok()?;
    let author = commit.author().ok()?;
    Some(CommitInfo {
        tree: commit.tree(),
        parents: commit.parents().collect(),
        author_name: author.name.to_vec(),
        author_email: author.email.to_vec(),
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
    /// Counts the commit for its author. Returns the indices of the merged
    /// identity (minted on first sight) and of the raw one (counted separately
    /// for `raw_count`).
    fn author(&mut self, commit: &CommitInfo, mailmap: &Mailmap) -> (usize, usize) {
        let (name, email) = (&commit.author_name[..], &commit.author_email[..]);
        let raw_key = author_key(name, email);
        let raw = match self.raw_author_index.get(&raw_key) {
            Some(&index) => index,
            None => {
                let index = self.raw_author_index.len();
                self.raw_author_index.insert(raw_key, index);
                index
            }
        };
        let (mapped_name, mapped_email) = mailmap.map(name, email);
        let merged_key = author_key(&mapped_name, &mapped_email);
        let index = match self.author_index.get(&merged_key) {
            Some(&index) => index,
            None => {
                let index = self.authors.len();
                self.authors.push(AuthorAcc {
                    id: self.ids.author(&merged_key),
                    commits: 0,
                    last: None,
                });
                self.author_index.insert(merged_key, index);
                index
            }
        };
        let author = &mut self.authors[index];
        author.commits += 1;
        author.last = author.last.max(commit.time);
        (index, raw)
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

    #[allow(clippy::too_many_arguments)]
    fn record_file(
        &mut self,
        file: usize,
        author: usize,
        raw_author: usize,
        time: Option<i64>,
        add: u64,
        del: u64,
    ) {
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
        acc.raw_authors.insert(raw_author);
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

fn build(acc: Acc<'_>, options: &GitOptions) -> (Git, BlobSearch) {
    let now = acc.now;
    let mut authors: Vec<AuthorCommits> = acc
        .authors
        .iter()
        .map(|a| AuthorCommits {
            id: a.id.clone(),
            commits: a.commits,
            last_commit_age_days: a.last.map(|last| age_days(now, last)),
        })
        .collect();
    let recent_authors = authors
        .iter()
        .filter(|a| a.last_commit_age_days.is_some_and(|age| age <= RECENT_DAYS))
        .count() as u64;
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
            raw_distinct_authors: file.raw_authors.len() as u64,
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

    let mut areas: Vec<AreaHistory> = acc
        .areas
        .iter()
        .filter_map(|((root_index, dir), area)| {
            let mut authors: Vec<AreaAuthor> = area
                .authors
                .iter()
                .filter_map(|(&author, work)| {
                    Some(AreaAuthor {
                        author: acc.authors[author].id.clone()?,
                        commits: work.commits,
                        recent_commits: work.recent,
                        lines_added: work.added,
                    })
                })
                .collect();
            authors.sort_by(|a, b| {
                b.commits
                    .cmp(&a.commits)
                    .then_with(|| a.author.cmp(&b.author))
            });
            Some(AreaHistory {
                id: acc.ids.directory(*root_index, dir)?,
                commits: area.commits,
                recent_commits: area.recent,
                distinct_authors: area.authors.len() as u64,
                recent_authors: area.authors.values().filter(|a| a.recent > 0).count() as u64,
                authors,
            })
        })
        .collect();
    areas.sort_by(|a, b| a.id.cmp(&b.id));

    let git = Git {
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
            raw_count: acc.raw_author_index.len() as u64,
            recent_count: recent_authors,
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
        areas,
    };
    (git, acc.secrets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailmap_forms_map_like_git() {
        let map = Mailmap::parse(
            b"# comment line\n\
              \n\
              Proper Name <proper@example.com> <old@example.com>\n\
              Only Name <named@example.com> Old Name <named-old@example.com>\n\
              <canon@example.com> <alias@example.com>\n\
              Single Name <single@example.com>\n\
              Rename Only <rename@example.com> Old Committer <other@example.com>\n",
        );
        // A two-identity rule without an old name matches any commit name.
        assert_eq!(
            map.map(b"Old", b"old@example.com"),
            (b"Proper Name".to_vec(), b"proper@example.com".to_vec())
        );
        // With an old name, both name and email must match, ignoring case.
        assert_eq!(
            map.map(b"Old Name", b"named-old@example.com"),
            (b"Only Name".to_vec(), b"named@example.com".to_vec())
        );
        assert_eq!(
            map.map(b"OLD NAME", b"NAMED-OLD@EXAMPLE.COM"),
            (b"Only Name".to_vec(), b"named@example.com".to_vec())
        );
        assert_eq!(
            map.map(b"Other Name", b"named-old@example.com"),
            (b"Other Name".to_vec(), b"named-old@example.com".to_vec())
        );
        // An email-only rule keeps the commit name.
        assert_eq!(
            map.map(b"Old", b"alias@example.com"),
            (b"Old".to_vec(), b"canon@example.com".to_vec())
        );
        // A one-identity rule renames commits with that email.
        assert_eq!(
            map.map(b"Whatever", b"single@example.com"),
            (b"Single Name".to_vec(), b"single@example.com".to_vec())
        );
        assert_eq!(
            map.map(b"Old Committer", b"other@example.com"),
            (b"Rename Only".to_vec(), b"rename@example.com".to_vec())
        );
        // Unmatched identities pass through unchanged.
        assert_eq!(
            map.map(b"Someone", b"someone@example.com"),
            (b"Someone".to_vec(), b"someone@example.com".to_vec())
        );
    }

    #[test]
    fn mailmap_first_matching_rule_wins() {
        let map = Mailmap::parse(
            b"First <first@example.com> <x@example.com>\n\
              Second <second@example.com> <x@example.com>\n",
        );
        assert_eq!(
            map.map(b"X", b"x@example.com"),
            (b"First".to_vec(), b"first@example.com".to_vec())
        );
    }

    #[test]
    fn author_key_is_lowercased_email_or_name_without_email() {
        assert_eq!(
            author_key(b"Alice", b"Alice@Example.COM"),
            b"alice@example.com"
        );
        assert_eq!(author_key(b"Alice", b""), b"alice");
        assert_eq!(author_key(b"Alice", b"   "), b"alice");
    }

    #[test]
    fn an_alias_file_that_cannot_be_read_names_only_its_argument_path() {
        let error = load_alias(Path::new("/nonexistent/alias-file")).unwrap_err();
        assert!(error.contains("--author-alias file /nonexistent/alias-file"));
    }

    fn secret_entry(name: &str) -> Entry {
        Entry {
            root_index: 0,
            path: PathBuf::from(name),
            dirs: Vec::new(),
            name: name.to_string(),
            kind: super::super::walk::Kind::File,
            size: 1,
            gitignored: false,
            nested: false,
            excluded: false,
        }
    }

    #[test]
    fn secret_tracking_join_uses_walk_order_and_head_membership() {
        let entries = vec![secret_entry("tracked.py"), secret_entry("local.py")];
        let mut membership = SecretMembership::default();
        membership
            .head_files
            .insert(0, BTreeSet::from([b"tracked.py".to_vec()]));

        let mut secrets = Secrets::default();
        secrets.record_file_hits(FileKey::new(0), 2);
        secrets.record_file_hits(FileKey::new(1), 1);
        apply_secret_tracking(&membership, &mut secrets, &entries);

        use crate::report::SecretCount;
        assert_eq!(
            secrets.tracking["present_at_head"],
            SecretCount {
                files: 1,
                occurrences: 2
            }
        );
        assert_eq!(
            secrets.tracking["absent_at_head"],
            SecretCount {
                files: 1,
                occurrences: 1
            }
        );
        assert!(!secrets.tracking.contains_key("unknown"));
        assert!(secrets.file_hits.is_empty());
    }

    #[test]
    fn secret_membership_is_unknown_without_a_readable_head_tree() {
        let membership = SecretMembership::default();
        assert_eq!(membership.state(0, "a.py"), None);

        let mut membership = SecretMembership::default();
        membership.head_files.insert(0, BTreeSet::new());
        assert_eq!(membership.state(0, "a.py"), Some(false));
        assert_eq!(membership.state(1, "a.py"), None);
    }
}
