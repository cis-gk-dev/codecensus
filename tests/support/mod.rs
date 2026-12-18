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
use gix_object::{Blob, Commit, Tree, Write};

pub struct Repo {
    pub root: PathBuf,
    odb: gix_odb::Handle,
    /// The working tree, as `path -> content`.
    pub files: BTreeMap<String, String>,
}

pub struct Who<'a> {
    pub name: &'a str,
    pub email: &'a str,
}

enum Node {
    File(Vec<u8>),
    Dir(BTreeMap<String, Node>),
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
        }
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
        let tree = self.write_tree(&self.files);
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
        self.odb.write(&commit).unwrap()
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

    fn write_tree(&self, files: &BTreeMap<String, String>) -> ObjectId {
        let mut top = BTreeMap::new();
        for (path, content) in files {
            let mut parts: Vec<&str> = path.split('/').collect();
            let name = parts.pop().unwrap();
            let mut dir = &mut top;
            for part in parts {
                let node = dir
                    .entry(part.to_string())
                    .or_insert_with(|| Node::Dir(BTreeMap::new()));
                let Node::Dir(next) = node else {
                    panic!("file and directory share a name")
                };
                dir = next;
            }
            dir.insert(name.to_string(), Node::File(content.clone().into_bytes()));
        }
        self.write_dir(top)
    }

    fn write_dir(&self, nodes: BTreeMap<String, Node>) -> ObjectId {
        let mut entries = Vec::new();
        for (name, node) in nodes {
            let (kind, oid) = match node {
                Node::File(data) => (EntryKind::Blob, self.odb.write(&Blob { data }).unwrap()),
                Node::Dir(children) => (EntryKind::Tree, self.write_dir(children)),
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
