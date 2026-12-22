//! Which of the walked files belong to the scanned repository.
//!
//! Two facts a directory walk cannot see on its own:
//!
//! - A file in the git index is the repository's own file even when a
//!   `.gitignore` matches it: git keeps tracking it.
//! - A directory with its own `.git` that the index does not know is a clone
//!   of another project that happens to sit inside the tree.
//!
//! The index is read as data, with the same rules for a repository at the
//! scan root, one above it (only paths below the root count), a linked
//! worktree and a submodule. It is read with `--no-git` too: it decides which
//! files are measured, like `.git/info/exclude`, and is not history.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use super::git::{common_dir_of, git_dir_of};

/// How deep submodules inside submodules are followed.
const MAX_SUBMODULE_DEPTH: usize = 16;
/// Most bytes of indexes read under one root, about four million paths.
const MAX_INDEX_BYTES: u64 = 512 * 1024 * 1024;

/// What the indexes say about the files under one scan root. Paths are
/// relative to the root, with forward slashes.
#[derive(Default)]
pub(super) struct Ownership {
    tracked: BTreeSet<String>,
    gitlinks: BTreeSet<String>,
    /// Directories that hold another project's repository, outermost only.
    nested: BTreeSet<String>,
    /// Entries of `nested` that are not linked worktrees of the repository
    /// around them, by whether an ignore pattern matches them.
    pub nested_repositories: u64,
    pub ignored_nested_repositories: u64,
    pub submodules: u64,
    /// Submodules with no files of their own in the tree.
    pub submodules_missing: u64,
    /// Indexes that exist and were not used: damaged, or over a limit here.
    pub unreadable_indexes: u64,
    /// Git directories whose index was read. A second directory that names one
    /// of them does not read it again, so repositories that lead back to each
    /// other end.
    read: HashSet<PathBuf>,
    index_bytes: u64,
}

/// A repository whose index names at least one path.
struct Owner {
    dir: String,
    common_dir: Option<PathBuf>,
}

impl Ownership {
    /// `git_dirs` are the directories below the root (relative to it) where
    /// the walk saw a `.git`, with whether an ignore pattern matches each.
    pub fn of_root(root: &Path, git_dirs: BTreeMap<String, bool>) -> Self {
        let mut out = Self::default();
        let mut owners = Vec::new();
        if let Some((repository, below)) = enclosing_repository(root) {
            let owner = out.load(root, &repository, &below, "", 0);
            // Only a repository at the root itself makes the ones inside it
            // foreign. A root without its own is a folder of projects.
            owners.extend(owner.filter(|_| below.is_empty()));
        }
        // A directory sorts before everything inside it.
        for (dir, ignored) in git_dirs {
            let path = root.join(&dir);
            if out.is_nested(&dir) || out.gitlinks.contains(&dir) || !is_repository(&path) {
                continue;
            }
            match owners.iter().find(|owner| is_below(&dir, &owner.dir)) {
                // A plain folder of repositories: each is scanned as its own.
                None => owners.extend(out.load(root, &path, "", &dir, 0)),
                Some(_) if out.tracks_under(&dir) => {}
                Some(owner) => {
                    let worktree = owner
                        .common_dir
                        .as_deref()
                        .is_some_and(|common| is_linked_worktree(&path, common));
                    if !worktree && ignored {
                        out.ignored_nested_repositories += 1;
                    } else if !worktree {
                        out.nested_repositories += 1;
                    }
                    out.nested.insert(dir);
                }
            }
        }
        out.submodules = out.gitlinks.len() as u64;
        out.submodules_missing = out
            .gitlinks
            .iter()
            .filter(|dir| {
                !is_directory_below(root, dir)
                    || fs::read_dir(root.join(dir))
                        .map_or(true, |mut entries| entries.next().is_none())
            })
            .count() as u64;
        out
    }

    pub fn is_tracked(&self, rel: &str) -> bool {
        self.tracked.contains(rel)
    }

    /// Whether `rel` is, or lies inside, another project's repository.
    pub fn is_nested(&self, rel: &str) -> bool {
        !self.nested.is_empty()
            && std::iter::successors(Some(rel), |path| path.rsplit_once('/').map(|(up, _)| up))
                .any(|path| self.nested.contains(path))
    }

    fn tracks_under(&self, dir: &str) -> bool {
        let prefix = format!("{dir}/");
        self.tracked
            .range(prefix.clone()..)
            .next()
            .is_some_and(|path| path.starts_with(&prefix))
    }

    /// Adds the index of `repository`, and those of its submodules. `below` is
    /// the scan root relative to the repository, `at` the repository relative
    /// to the scan root; one of them is empty. `None` when the index names no
    /// path under the root, so the repository says nothing about it.
    fn load(
        &mut self,
        root: &Path,
        repository: &Path,
        below: &str,
        at: &str,
        depth: usize,
    ) -> Option<Owner> {
        let git_dir = git_dir_of(repository)?;
        let path = git_dir.join("index");
        let bytes = fs::metadata(&path).ok().filter(|m| m.is_file())?.len();
        let Some(index) = self.read_index(&git_dir, path, bytes, depth) else {
            self.unreadable_indexes += 1;
            return None;
        };
        let mut submodules = Vec::new();
        let mut any = false;
        for entry in index.entries() {
            let path = String::from_utf8_lossy(entry.path(&index));
            let path = match below {
                "" => path.as_ref(),
                below => match path.strip_prefix(below).and_then(|p| p.strip_prefix('/')) {
                    Some(path) => path,
                    None => continue,
                },
            };
            any = true;
            let path = join(at, path);
            if entry.mode.is_submodule() {
                submodules.push(path.clone());
                self.gitlinks.insert(path);
            } else {
                self.tracked.insert(path);
            }
        }
        for dir in submodules {
            if is_directory_below(root, &dir) {
                let _ = self.load(root, &root.join(&dir), "", &dir, depth + 1);
            }
        }
        any.then(|| Owner {
            dir: at.to_string(),
            common_dir: common_dir_of(&git_dir).and_then(|dir| dir.canonicalize().ok()),
        })
    }

    /// `None` when the index is damaged, was read before or is over a limit.
    fn read_index(
        &mut self,
        git_dir: &Path,
        path: PathBuf,
        bytes: u64,
        depth: usize,
    ) -> Option<gix_index::File> {
        let git_dir = git_dir.canonicalize().ok()?;
        let total = self.index_bytes.saturating_add(bytes);
        if depth > MAX_SUBMODULE_DEPTH || total > MAX_INDEX_BYTES || !self.read.insert(git_dir) {
            return None;
        }
        self.index_bytes = total;
        gix_index::File::at(
            path,
            gix_hash::Kind::Sha1,
            true,
            gix_index::decode::Options::default(),
        )
        .ok()
    }
}

/// Whether `dir`, a path from an index, is a directory inside `root` with no
/// symbolic link on the way: the only kind the walk lists files of.
fn is_directory_below(root: &Path, dir: &str) -> bool {
    let mut path = root.to_path_buf();
    Path::new(dir).components().all(|part| {
        path.push(part);
        matches!(part, Component::Normal(_))
            && fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir())
    })
}

fn join(dir: &str, path: &str) -> String {
    if dir.is_empty() {
        path.to_string()
    } else {
        format!("{dir}/{path}")
    }
}

fn is_below(path: &str, dir: &str) -> bool {
    dir.is_empty()
        || path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// A `.git` that git would accept: a directory with a `HEAD`, or a file that
/// names one, even when its target is gone.
fn is_repository(dir: &Path) -> bool {
    let dot_git = dir.join(".git");
    git_dir_of(dir).is_some() && (dot_git.is_file() || dot_git.join("HEAD").is_file())
}

/// The repository whose working tree holds `root`: at the root itself, or the
/// nearest one above it. With the root's path relative to it.
fn enclosing_repository(root: &Path) -> Option<(PathBuf, String)> {
    let repository = root.ancestors().find(|dir| is_repository(dir))?;
    let below: Vec<String> = root
        .strip_prefix(repository)
        .ok()?
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some((repository.to_path_buf(), below.join("/")))
}

/// Whether the repository at `dir` is a linked worktree of the one that owns
/// `common`: another checkout of the same project, not a clone.
fn is_linked_worktree(dir: &Path, common: &Path) -> bool {
    git_dir_of(dir).is_some_and(|git_dir| {
        let resolved = git_dir.canonicalize().unwrap_or(git_dir);
        resolved.starts_with(common.join("worktrees"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_covers_the_directory_and_everything_below_it_only() {
        let ownership = Ownership {
            nested: BTreeSet::from(["tools/clone".to_string()]),
            ..Ownership::default()
        };
        assert!(ownership.is_nested("tools/clone"));
        assert!(ownership.is_nested("tools/clone/src/a.py"));
        assert!(!ownership.is_nested("tools/clone-notes.md"));
        assert!(!ownership.is_nested("tools/a.py"));
    }

    #[test]
    fn tracked_paths_below_a_directory_ignore_siblings_with_the_same_prefix() {
        let ownership = Ownership {
            tracked: BTreeSet::from(["lib-old/a.c".to_string(), "lib/a.c".to_string()]),
            ..Ownership::default()
        };
        assert!(ownership.tracks_under("lib"));
        assert!(ownership.tracks_under("lib-old"));
        assert!(!ownership.tracks_under("li"));
    }
}
