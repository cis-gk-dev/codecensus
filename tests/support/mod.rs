//! Builds git repositories at test time, without the `git` binary: objects
//! are written with the same pure-Rust `gix-*` crates the collector reads
//! them with, refs and config are plain files.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use gix_hash::ObjectId;
use gix_object::bstr::BString;
use gix_object::tree::{Entry, EntryKind};
use gix_object::{Blob, Commit, FindExt, Tree, Write};

pub struct Repo {
    pub root: PathBuf,
    odb: gix_odb::Handle,
    /// The working tree, as `path -> content`.
    pub files: BTreeMap<String, String>,
    /// Submodule entries, `path -> commit id` (mode 160000).
    pub gitlinks: BTreeMap<String, ObjectId>,
}

pub struct Who<'a> {
    pub name: &'a str,
    pub email: &'a str,
}

enum Node {
    File(Vec<u8>),
    Dir(BTreeMap<String, Node>),
    Gitlink(ObjectId),
}

impl Repo {
    /// An empty repository at `root` whose `HEAD` points at an unborn `main`.
    pub fn init(root: &Path) -> Self {
        let git = root.join(".git");
        fs::create_dir_all(git.join("objects")).unwrap();
        fs::create_dir_all(git.join("refs/heads")).unwrap();
        fs::create_dir_all(git.join("refs/tags")).unwrap();
        fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let odb = gix_odb::at(git.join("objects"), gix_hash::Kind::Sha1).unwrap();
        Self {
            root: root.to_path_buf(),
            odb,
            files: BTreeMap::new(),
            gitlinks: BTreeMap::new(),
        }
    }

    /// Records a submodule at `path` pointing at commit `id`, with an empty
    /// directory in the working tree.
    pub fn put_submodule(&mut self, path: &str, id: ObjectId) {
        fs::create_dir_all(self.root.join(path)).unwrap();
        self.gitlinks.insert(path.to_string(), id);
    }

    /// Sets a file in the working tree (and on disk).
    pub fn put(&mut self, path: &str, content: &str) {
        let target = self.root.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, content).unwrap();
        self.files.insert(path.to_string(), content.to_string());
    }

    /// Removes a file from the working tree (and from disk).
    pub fn remove(&mut self, path: &str) {
        fs::remove_file(self.root.join(path)).unwrap();
        self.files.remove(path);
    }

    /// Commits the working tree on top of `parents`. Does not move any ref.
    pub fn commit(&self, who: &Who, time: i64, message: &str, parents: &[ObjectId]) -> ObjectId {
        let tree = self.write_tree();
        let signature = gix_actor::Signature {
            name: who.name.into(),
            email: who.email.into(),
            time: gix_date::Time {
                seconds: time,
                offset: 0,
            },
        };
        let commit = Commit {
            tree,
            parents: parents.iter().copied().collect(),
            author: signature.clone(),
            committer: signature,
            encoding: None,
            message: message.into(),
            extra_headers: Vec::new(),
        };
        let id = self.odb.write(&commit).unwrap();
        // Committing stages everything, as `git add -A && git commit` would,
        // so a scan of the repository sees a clean tree.
        self.write_index();
        id
    }

    /// Deletes a loose object, as a partial clone or a damaged one lacks it.
    pub fn forget(&self, id: ObjectId) {
        let hex = id.to_string();
        let objects = self.root.join(".git/objects");
        fs::remove_file(objects.join(&hex[..2]).join(&hex[2..])).unwrap();
    }

    /// The top tree of a commit.
    pub fn tree_of(&self, commit: ObjectId) -> ObjectId {
        let mut buffer = Vec::new();
        let commit = self.odb.find_commit(&commit, &mut buffer).unwrap();
        commit.tree()
    }

    /// Writes `.git/index` (version 2) for the current `files`, stage 0. The
    /// stat fields come from the working tree when the file is there.
    pub fn write_index(&self) {
        // Every entry, sorted by path as git writes them.
        let mut entries: Vec<(Vec<u8>, u32, ObjectId, u32, u32)> = Vec::new();
        for (path, content) in &self.files {
            let oid = self
                .odb
                .write(&Blob {
                    data: content.as_bytes().into(),
                })
                .unwrap();
            let disk = fs::metadata(self.root.join(path)).ok();
            let (size, mtime) = match &disk {
                Some(meta) => (
                    meta.len().min(u64::from(u32::MAX)) as u32,
                    meta.modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs().min(u64::from(u32::MAX)) as u32)
                        .unwrap_or(0),
                ),
                None => (u32::try_from(content.len()).unwrap_or(0), 0),
            };
            entries.push((path.clone().into_bytes(), 0o100644, oid, size, mtime));
        }
        for (path, oid) in &self.gitlinks {
            entries.push((path.clone().into_bytes(), 0o160000, *oid, 0, 0));
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"DIRC");
        bytes.extend_from_slice(&2u32.to_be_bytes());
        bytes.extend_from_slice(&(entries.len() as u32).to_be_bytes());
        for (path, mode, oid, size, mtime) in &entries {
            let start = bytes.len();
            for value in [0u32, 0, *mtime, 0, 0, 0, *mode, 0, 0, *size] {
                bytes.extend_from_slice(&value.to_be_bytes());
            }
            bytes.extend_from_slice(oid.as_bytes());
            bytes.extend_from_slice(&(path.len().min(0xfff) as u16).to_be_bytes());
            bytes.extend_from_slice(path);
            let written = bytes.len() - start;
            let padding = if written % 8 == 0 { 8 } else { 8 - written % 8 };
            bytes.extend(std::iter::repeat_n(0u8, padding));
        }
        // The trailing checksum is left zero: the collector reads the index
        // without verifying it.
        bytes.extend_from_slice(&[0u8; 20]);
        fs::write(self.root.join(".git/index"), bytes).unwrap();
    }

    /// Sets the remote-tracking ref `refs/remotes/<remote>/<branch>`.
    pub fn set_remote_branch(&self, remote: &str, branch: &str, id: ObjectId) {
        let dir = self.root.join(".git/refs/remotes").join(remote);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(branch), format!("{id}\n")).unwrap();
    }

    /// Writes a config that names `origin` and makes `branch` track it.
    pub fn set_upstream(&self, branch: &str, remote: &str) {
        fs::write(
            self.root.join(".git/config"),
            format!(
                "[remote \"{remote}\"]\n\turl = https://git.corp-example.test/secret/repo.git\n\
                 [branch \"{branch}\"]\n\tremote = {remote}\n\tmerge = refs/heads/{branch}\n"
            ),
        )
        .unwrap();
    }

    /// Points `refs/heads/<branch>` at `id`.
    pub fn set_branch(&self, branch: &str, id: ObjectId) {
        fs::write(
            self.root.join(".git/refs/heads").join(branch),
            format!("{id}\n"),
        )
        .unwrap();
    }

    pub fn set_tag(&self, tag: &str, id: ObjectId) {
        fs::write(
            self.root.join(".git/refs/tags").join(tag),
            format!("{id}\n"),
        )
        .unwrap();
    }

    pub fn set_remote(&self, url: &str) {
        fs::write(
            self.root.join(".git/config"),
            format!("[remote \"origin\"]\n\turl = {url}\n"),
        )
        .unwrap();
    }

    fn write_tree(&self) -> ObjectId {
        let mut top = BTreeMap::new();
        let mut insert = |path: &str, node: Node| {
            let mut parts: Vec<&str> = path.split('/').collect();
            let name = parts.pop().unwrap();
            let mut dir = &mut top;
            for part in parts {
                let child = dir
                    .entry(part.to_string())
                    .or_insert_with(|| Node::Dir(BTreeMap::new()));
                let Node::Dir(next) = child else {
                    panic!("file and directory share a name")
                };
                dir = next;
            }
            dir.insert(name.to_string(), node);
        };
        for (path, content) in &self.files {
            insert(path, Node::File(content.clone().into_bytes()));
        }
        for (path, id) in &self.gitlinks {
            insert(path, Node::Gitlink(*id));
        }
        self.write_dir(top)
    }

    fn write_dir(&self, nodes: BTreeMap<String, Node>) -> ObjectId {
        let mut entries = Vec::new();
        for (name, node) in nodes {
            let (kind, oid) = match node {
                Node::File(data) => (EntryKind::Blob, self.odb.write(&Blob { data }).unwrap()),
                Node::Dir(children) => (EntryKind::Tree, self.write_dir(children)),
                Node::Gitlink(id) => (EntryKind::Commit, id),
            };
            entries.push(Entry {
                mode: kind.into(),
                filename: BString::from(name),
                oid,
            });
        }
        entries.sort();
        self.odb.write(&Tree { entries }).unwrap()
    }
}

/// What `git init --object-format=sha256` and a commit of `ignored.py` leave
/// behind, without the objects. A `.gitignore` matches the file.
pub fn sha256_repository(root: &Path) {
    let git = root.join(".git");
    fs::create_dir_all(git.join("objects")).unwrap();
    fs::create_dir_all(git.join("refs/heads")).unwrap();
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(git.join("refs/heads/main"), "ab".repeat(32) + "\n").unwrap();
    fs::write(
        git.join("config"),
        "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat = sha256\n",
    )
    .unwrap();
    fs::write(root.join(".gitignore"), "ignored.py\n").unwrap();
    fs::write(root.join("ignored.py"), "print(1)\n").unwrap();
    let mut index = b"DIRC\0\0\0\x02\0\0\0\x01".to_vec();
    for value in [0u32, 0, 0, 0, 0, 0, 0o100644, 0, 0, 9] {
        index.extend_from_slice(&value.to_be_bytes());
    }
    index.extend_from_slice(&[0xab; 32]);
    index.extend_from_slice(&10u16.to_be_bytes());
    index.extend_from_slice(b"ignored.py\0\0\0\0");
    index.extend_from_slice(&[0; 32]);
    fs::write(git.join("index"), index).unwrap();
}
