//! The one walker. Lists every entry under the scan roots, once.
//!
//! - Parallel (`ignore`'s parallel walker).
//! - Never follows a symlink: a link is listed as a link and skipped later.
//! - Does not honor ignore files for what it lists. `.gitignore`d files are
//!   listed and marked (`gitignored`), not dropped. A file in the git index is
//!   the repository's own file, so no pattern marks it.
//! - Marks the files of another project's repository inside a root (`nested`).
//! - Excludes `.git` at any depth, and the `--out` directory when it sits
//!   inside a root.
//! - `--include` / `--exclude` globs (gitignore syntax, relative to the root)
//!   mark entries `excluded`. They are still listed, so coverage records them.
//! - Output is sorted by (root, relative path), so everything built from it is
//!   deterministic however the threads interleaved.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{WalkBuilder, WalkState};

use super::ownership::Ownership;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    File,
    Symlink,
    /// Socket, device, FIFO. Never opened: opening a FIFO can block.
    Special,
}

#[derive(Debug)]
pub(super) struct Entry {
    pub root_index: usize,
    pub path: PathBuf,
    /// Directory names between the root and the file.
    pub dirs: Vec<String>,
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    pub gitignored: bool,
    /// Inside another project's repository. Listed, never read.
    pub nested: bool,
    /// Left out by `--include` / `--exclude`. Listed, never read.
    pub excluded: bool,
}

impl Entry {
    /// Forward-slash path relative to the root, the input of the identifier.
    pub fn rel(&self) -> String {
        let mut parts = self.dirs.clone();
        parts.push(self.name.clone());
        parts.join("/")
    }
}

pub(super) struct Walked {
    pub entries: Vec<Entry>,
    /// Directories the walker could not list.
    pub unreadable: u64,
    pub repositories: Repositories,
}

/// What the git indexes said about the roots, summed over them.
#[derive(Default)]
pub(super) struct Repositories {
    /// Entries a `.gitignore` matches that the index holds, so not ignored.
    pub tracked_ignored: u64,
    pub nested: u64,
    pub ignored_nested: u64,
    pub submodules: u64,
    pub submodules_missing: u64,
    pub unreadable_indexes: u64,
}

impl Repositories {
    fn add(&mut self, ownership: &Ownership) {
        self.nested += ownership.nested_repositories;
        self.ignored_nested += ownership.ignored_nested_repositories;
        self.submodules += ownership.submodules;
        self.submodules_missing += ownership.submodules_missing;
        self.unreadable_indexes += ownership.unreadable_indexes;
    }
}

/// A scan root, canonicalized once so every entry path shares its prefix.
pub(super) struct Root {
    pub index: usize,
    pub path: PathBuf,
}

/// `--include` / `--exclude` globs, compiled once per root.
pub(super) struct Filters {
    include: Option<Gitignore>,
    exclude: Option<Gitignore>,
}

impl Filters {
    pub fn new(root: &Path, include: &[String], exclude: &[String]) -> Result<Self, String> {
        let compile = |patterns: &[String]| -> Result<Option<Gitignore>, String> {
            if patterns.is_empty() {
                return Ok(None);
            }
            let mut builder = GitignoreBuilder::new(root);
            for pattern in patterns {
                builder
                    .add_line(None, pattern)
                    .map_err(|e| format!("invalid glob {pattern:?}: {e}"))?;
            }
            builder.build().map(Some).map_err(|e| e.to_string())
        };
        Ok(Self {
            include: compile(include)?,
            exclude: compile(exclude)?,
        })
    }

    pub fn excludes(&self, rel: &Path) -> bool {
        let hit = |matcher: &Gitignore| matcher.matched_path_or_any_parents(rel, false).is_ignore();
        self.exclude.as_ref().is_some_and(hit) || self.include.as_ref().is_some_and(|m| !hit(m))
    }
}

pub(super) struct WalkOptions<'a> {
    pub exclude: Option<&'a Path>,
    pub include: &'a [String],
    pub exclude_globs: &'a [String],
    pub threads: Option<usize>,
}

pub(super) fn walk(roots: &[Root], options: &WalkOptions) -> Result<Walked, String> {
    let exclude = options.exclude;
    let threads = options.threads;
    let mut entries = Vec::new();
    let mut unreadable = 0;
    let mut repositories = Repositories::default();
    for root in roots {
        let filters = Filters::new(&root.path, options.include, options.exclude_globs)?;
        let kept = non_ignored_files(&root.path, exclude, threads);
        let (mut found, git_dirs, errors) = list(root, exclude, &kept, &filters, threads);
        let ownership = Ownership::of_root(&root.path, git_dirs);
        for entry in &mut found {
            let rel = entry.rel();
            if entry.gitignored && ownership.is_tracked(&rel) {
                entry.gitignored = false;
                repositories.tracked_ignored += 1;
            }
            entry.nested = ownership.is_nested(&rel);
        }
        repositories.add(&ownership);
        entries.extend(found);
        unreadable += errors;
    }
    entries.sort_by_cached_key(|e| (e.root_index, e.rel()));
    Ok(Walked {
        entries,
        unreadable,
        repositories,
    })
}

/// Directories below a root where the walk saw a `.git`.
type GitDirs = Arc<Mutex<Vec<PathBuf>>>;

fn builder(
    root: &Path,
    exclude: Option<&Path>,
    threads: Option<usize>,
    git_dirs: Option<GitDirs>,
) -> WalkBuilder {
    let exclude = exclude.map(Path::to_path_buf);
    let mut builder = WalkBuilder::new(root);
    builder
        .standard_filters(false)
        .hidden(false)
        .follow_links(false)
        .threads(threads.unwrap_or(0))
        .filter_entry(move |entry| {
            if entry.file_name() == ".git" {
                if let (Some(found), Some(dir)) = (&git_dirs, entry.path().parent()) {
                    found
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(dir.to_path_buf());
                }
                return false;
            }
            exclude.as_deref() != Some(entry.path())
        });
    builder
}

/// Paths a `.gitignore`-honoring walk would have listed. The difference
/// against the full listing is the set of files that match an ignore pattern. The `.gitignore`
/// files inside the root count, and so does the root repository's
/// `.git/info/exclude`, where tools such as Claude Code exclude their local
/// worktree copies. Global and parent ignore files live outside the scan root
/// and are never read.
fn non_ignored_files(
    root: &Path,
    exclude: Option<&Path>,
    threads: Option<usize>,
) -> HashSet<PathBuf> {
    let (tx, rx) = mpsc::channel();
    builder(root, exclude, threads, None)
        .git_ignore(true)
        .git_exclude(true)
        .require_git(false)
        .parents(false)
        .build_parallel()
        .run(|| {
            let tx = tx.clone();
            Box::new(move |result| {
                if let Ok(entry) = result {
                    let _ = tx.send(entry.into_path());
                }
                WalkState::Continue
            })
        });
    drop(tx);
    rx.into_iter().collect()
}

fn list(
    root: &Root,
    exclude: Option<&Path>,
    kept: &HashSet<PathBuf>,
    filters: &Filters,
    threads: Option<usize>,
) -> (Vec<Entry>, BTreeMap<String, bool>, u64) {
    let (tx, rx) = mpsc::channel();
    let errors = AtomicU64::new(0);
    let git_dirs = GitDirs::default();
    builder(&root.path, exclude, threads, Some(Arc::clone(&git_dirs)))
        .build_parallel()
        .run(|| {
            let tx = tx.clone();
            let errors = &errors;
            Box::new(move |result| {
                match result {
                    Ok(entry) => {
                        if let Some(found) = to_entry(root, &entry, kept, filters) {
                            let _ = tx.send(found);
                        }
                    }
                    Err(_) => {
                        errors.fetch_add(1, Ordering::Relaxed);
                    }
                }
                WalkState::Continue
            })
        });
    drop(tx);
    let found = git_dirs.lock().unwrap_or_else(|e| e.into_inner());
    let git_dirs = found
        .iter()
        .filter_map(|dir| Some((dir, dir.strip_prefix(&root.path).ok()?)))
        .filter(|(_, rel)| !rel.as_os_str().is_empty())
        .map(|(dir, rel)| {
            let parts: Vec<_> = rel
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            (parts.join("/"), !kept.contains(dir))
        })
        .collect();
    (rx.into_iter().collect(), git_dirs, errors.into_inner())
}

fn to_entry(
    root: &Root,
    entry: &ignore::DirEntry,
    kept: &HashSet<PathBuf>,
    filters: &Filters,
) -> Option<Entry> {
    let file_type = entry.file_type()?;
    if file_type.is_dir() {
        return None;
    }
    let kind = if file_type.is_symlink() {
        Kind::Symlink
    } else if file_type.is_file() {
        Kind::File
    } else {
        Kind::Special
    };

    let path = entry.path();
    let mut parts: Vec<String> = if entry.depth() == 0 {
        // The root is itself a file: its name is the whole relative path.
        vec![entry.file_name().to_string_lossy().into_owned()]
    } else {
        path.strip_prefix(&root.path)
            .ok()?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect()
    };
    let name = parts.pop()?;
    let size = if kind == Kind::File {
        entry.metadata().map(|m| m.len()).unwrap_or(0)
    } else {
        0
    };
    let excluded = {
        let rel: PathBuf = parts.iter().chain(std::iter::once(&name)).collect();
        filters.excludes(&rel)
    };
    Some(Entry {
        root_index: root.index,
        path: path.to_path_buf(),
        dirs: parts,
        name,
        kind,
        size,
        gitignored: !kept.contains(path),
        nested: false,
        excluded,
    })
}
