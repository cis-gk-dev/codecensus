//! Relations between projects and static property resolution.
//!
//! Built in `finish`, once every manifest is read. A project's parent is the
//! project that lists it as a module, or that it names as `parent`, or the
//! Gradle settings root. Properties resolve by walking up that chain. Nothing
//! is evaluated: a `${name}` is looked up in the properties the scan holds and
//! is `unresolved` when nobody defines it.

use std::collections::HashMap;

use crate::extract::{FileKey, Version};
use crate::report::{DeclaredVersion, DependencyRole, VersionStatus};

use super::model::{Project, RawDep};

/// Longest parent chain or substitution depth followed.
const MAX_STEPS: usize = 64;

pub(super) struct Projects<'a> {
    pub projects: Vec<&'a Project>,
    pub parent: Vec<Option<usize>>,
    props_files: &'a HashMap<FileKey, HashMap<String, String>>,
}

impl<'a> Projects<'a> {
    /// `links` are `(owner, child)` pairs from settings files, where the owner
    /// is the project a Gradle settings file roots.
    pub fn new(
        projects: Vec<&'a Project>,
        keys: Vec<FileKey>,
        links: &[(FileKey, FileKey)],
        props_files: &'a HashMap<FileKey, HashMap<String, String>>,
    ) -> Self {
        let index: HashMap<FileKey, usize> =
            keys.iter().enumerate().map(|(i, k)| (*k, i)).collect();
        let mut parent: Vec<Option<usize>> = vec![None; projects.len()];
        let mut link = |child: Option<usize>, owner: Option<usize>| {
            if let (Some(child), Some(owner)) = (child, owner) {
                if child != owner && parent[child].is_none() {
                    parent[child] = Some(owner);
                }
            }
        };
        for (i, project) in projects.iter().enumerate() {
            link(Some(i), project.parent.and_then(|k| index.get(&k).copied()));
            for child in &project.children {
                link(index.get(child).copied(), Some(i));
            }
        }
        for (owner, child) in links {
            link(index.get(child).copied(), index.get(owner).copied());
        }
        Self {
            projects,
            parent,
            props_files,
        }
    }

    /// `start` and then each ancestor, nearest first.
    fn chain(&self, start: usize) -> impl Iterator<Item = usize> + '_ {
        let mut next = Some(start);
        let mut steps = 0;
        std::iter::from_fn(move || {
            let current = next?;
            steps += 1;
            next = if steps < MAX_STEPS {
                self.parent[current]
            } else {
                None
            };
            Some(current)
        })
    }

    pub fn depth(&self, project: usize) -> u64 {
        self.chain(project).count() as u64 - 1
    }

    /// The group the project has, its own or the nearest ancestor's.
    pub fn group(&self, project: usize) -> Option<&str> {
        self.chain(project)
            .find_map(|i| self.projects[i].group.as_deref())
            .or_else(|| {
                self.parent_dep(project)
                    .and_then(|dep| dep.group.as_deref())
            })
    }

    fn parent_dep(&self, project: usize) -> Option<&RawDep> {
        self.projects[project]
            .deps
            .iter()
            .find(|d| d.role == DependencyRole::Parent)
    }

    fn version(&self, project: usize) -> Option<&str> {
        self.projects[project]
            .version
            .as_deref()
            .or_else(|| self.parent_dep(project).and_then(|d| d.version.as_deref()))
    }

    fn lookup(&self, project: usize, name: &str) -> Option<String> {
        match name {
            "project.version" | "pom.version" | "version" => {
                if let Some(version) = self.version(project) {
                    return Some(version.to_string());
                }
            }
            "project.parent.version" | "parent.version" => {
                return self.parent_dep(project).and_then(|d| d.version.clone());
            }
            "project.groupId" | "pom.groupId" | "project.group" => {
                return self.group(project).map(str::to_string);
            }
            _ => {}
        }
        let short = name.rsplit('.').next().unwrap_or(name);
        self.chain(project).find_map(|i| {
            let own = &self.projects[i].props;
            let file = self.projects[i]
                .props_file
                .and_then(|k| self.props_files.get(&k));
            [name, short]
                .into_iter()
                .find_map(|n| own.get(n).or_else(|| file.and_then(|f| f.get(n))))
                .cloned()
        })
    }

    /// `raw` with every `${name}` and `$name` replaced from the properties in
    /// reach, or `None` when one is not defined.
    pub fn interpolate(&self, project: usize, raw: &str) -> Option<String> {
        let mut current = raw.to_string();
        for _ in 0..8 {
            if !current.contains('$') {
                return Some(current);
            }
            let mut out = String::new();
            let mut rest = current.as_str();
            while let Some(at) = rest.find('$') {
                out.push_str(&rest[..at]);
                let after = &rest[at + 1..];
                let (name, used) = if let Some(braced) = after.strip_prefix('{') {
                    let end = braced.find('}')?;
                    (&braced[..end], end + 2)
                } else {
                    let end = after
                        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .unwrap_or(after.len());
                    (&after[..end], end)
                };
                if name.is_empty() {
                    return None;
                }
                out.push_str(&self.lookup(project, name)?);
                rest = &after[used..];
            }
            out.push_str(rest);
            current = out;
        }
        None
    }

    /// The `dependencyManagement` version for `(group, name)` that `project`
    /// or an ancestor declares, directly or through a bill of materials that
    /// is itself a project of the scan. Returns the project whose properties
    /// the version reads, and the version as written.
    fn managed(&self, project: usize, group: &str, name: &str) -> Option<(usize, &str)> {
        self.managed_within(project, group, name, 0)
    }

    fn managed_within(
        &self,
        project: usize,
        group: &str,
        name: &str,
        depth: usize,
    ) -> Option<(usize, &str)> {
        let direct = self.chain(project).find_map(|i| {
            self.projects[i]
                .deps
                .iter()
                .find(|d| {
                    d.role == DependencyRole::Managed
                        && d.group.as_deref() == Some(group)
                        && d.name == name
                })
                .and_then(|d| d.version.as_deref().map(|v| (i, v)))
        });
        if direct.is_some() || depth >= 4 {
            return direct;
        }
        self.chain(project).find_map(|i| {
            self.projects[i]
                .deps
                .iter()
                .filter(|d| d.role == DependencyRole::Bom)
                .find_map(|bom| {
                    let bom_group = self.interpolate(i, bom.group.as_deref()?)?;
                    let at = (0..self.projects.len()).find(|&j| {
                        j != project
                            && self.group(j) == Some(bom_group.as_str())
                            && self.projects[j].artifact.as_deref() == Some(bom.name.as_str())
                    })?;
                    self.managed_within(at, group, name, depth + 1)
                })
        })
    }

    /// How a declaration states its version, and what it is when readable.
    pub fn declared_version(&self, project: usize, dep: &RawDep) -> DeclaredVersion {
        let managed = match (&dep.version, &dep.group) {
            (None, Some(group)) if dep.role == DependencyRole::Dependency => {
                self.managed(project, group, &dep.name)
            }
            _ => None,
        };
        // A managed version reads the properties of the project that manages it.
        let project = managed.map_or(project, |(owner, _)| owner);
        let Some(raw) = dep.version.as_deref().or(managed.map(|(_, v)| v)) else {
            return DeclaredVersion {
                status: VersionStatus::Absent,
                value: None,
            };
        };
        let from_managed = managed.is_some();
        if is_range(raw) {
            return DeclaredVersion {
                status: VersionStatus::Range,
                value: None,
            };
        }
        if raw.contains('$') {
            return match self.interpolate(project, raw) {
                Some(text) if is_range(&text) => DeclaredVersion {
                    status: VersionStatus::Range,
                    value: None,
                },
                Some(text) => DeclaredVersion {
                    status: if from_managed {
                        VersionStatus::Managed
                    } else {
                        VersionStatus::FromProperty
                    },
                    value: Version::parse(&text),
                },
                None => DeclaredVersion {
                    status: VersionStatus::Unresolved,
                    value: None,
                },
            };
        }
        DeclaredVersion {
            status: if from_managed {
                VersionStatus::Managed
            } else {
                VersionStatus::Literal
            },
            value: Version::parse(raw),
        }
    }
}

fn is_range(text: &str) -> bool {
    text.starts_with(['[', '('])
        || text.contains(',')
        || text.ends_with('+')
        || text.starts_with("latest.")
}
