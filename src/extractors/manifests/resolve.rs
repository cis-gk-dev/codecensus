//! Relations between projects and static property resolution.
//!
//! Built in `finish`, once every manifest is read. A project's parent is the
//! project that lists it as a module, or that it names as `parent`, or the
//! Gradle settings root, or the workspace or solution that lists it.
//! Properties resolve by walking up that chain, and in each project's
//! `inherits` files (`Directory.Build.props`). Nothing is evaluated: a
//! `${name}` or `$(Name)` is looked up in the properties the scan holds and is
//! `unresolved` when nobody defines it.
//!
//! A version of npm, composer or NuGet is a constraint: `Spec` reads it into an
//! exact version or numeric bounds.

use std::collections::HashMap;

use crate::extract::{Dialect, FileKey, PackageSystem, Spec, Version};
use crate::report::{DeclaredVersion, DependencyRole, VersionStatus};

use super::model::{Project, RawDep};

/// Longest parent chain or substitution depth followed.
const MAX_STEPS: usize = 64;

pub(super) struct Projects<'a> {
    pub projects: Vec<&'a Project>,
    pub parent: Vec<Option<usize>>,
    /// Projects each project references that exist in the scan.
    pub references: Vec<Vec<usize>>,
    /// Projects each project lists as children that exist in the scan.
    pub listed_in_scan: Vec<u64>,
    /// Inherited property and package-version files, nearest first.
    inherits: Vec<Vec<usize>>,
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
        let resolve = |keys: &[FileKey]| -> Vec<usize> {
            let mut found: Vec<usize> = keys.iter().filter_map(|k| index.get(k).copied()).collect();
            found.dedup();
            found
        };
        let references = projects.iter().map(|p| resolve(&p.references)).collect();
        let inherits = projects.iter().map(|p| resolve(&p.inherits)).collect();
        let listed_in_scan = projects
            .iter()
            .map(|p| resolve(&p.children).len() as u64)
            .collect();
        Self {
            projects,
            parent,
            references,
            listed_in_scan,
            inherits,
            props_files,
        }
    }

    /// Each project of the chain from `start`, followed by the files it
    /// inherits from.
    fn reach(&self, start: usize) -> Vec<usize> {
        let mut found = Vec::new();
        for i in self.chain(start) {
            for j in std::iter::once(i).chain(self.inherits[i].iter().copied()) {
                if !found.contains(&j) {
                    found.push(j);
                }
            }
        }
        found
    }

    /// `start` and then each ancestor, nearest first.
    pub fn chain(&self, start: usize) -> impl Iterator<Item = usize> + '_ {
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
        self.reach(project).into_iter().find_map(|i| {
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
                } else if let Some(msbuild) = after.strip_prefix('(') {
                    let end = msbuild.find(')')?;
                    (&msbuild[..end], end + 2)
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

    /// The `dependencyManagement` (or central package) version for `dep` that
    /// `project` or an ancestor declares, directly or through a bill of
    /// materials that is itself a project of the scan. Returns the project
    /// whose properties the version reads, and the version as written.
    fn managed(&self, project: usize, dep: &RawDep) -> Option<(usize, &str)> {
        self.managed_within(project, dep, 0)
    }

    fn managed_within(&self, project: usize, dep: &RawDep, depth: usize) -> Option<(usize, &str)> {
        let same = |d: &RawDep| {
            d.system == dep.system
                && d.group.as_deref() == dep.group.as_deref()
                && if dep.system == PackageSystem::Nuget {
                    d.name.eq_ignore_ascii_case(&dep.name)
                } else {
                    d.name == dep.name
                }
        };
        let direct = self.reach(project).into_iter().find_map(|i| {
            self.projects[i]
                .deps
                .iter()
                .find(|d| d.role == DependencyRole::Managed && same(d))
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
                    self.managed_within(at, dep, depth + 1)
                })
        })
    }

    /// How a declaration states its version, and what it is when readable.
    pub fn declared_version(&self, project: usize, dep: &RawDep) -> DeclaredVersion {
        let managed = match (&dep.version, dep.role) {
            (None, DependencyRole::Dependency) => self.managed(project, dep),
            _ => None,
        };
        // A managed version reads the properties of the project that manages it.
        let project = managed.map_or(project, |(owner, _)| owner);
        let Some(raw) = dep.version.as_deref().or(managed.map(|(_, v)| v)) else {
            return DeclaredVersion::new(VersionStatus::Absent, None);
        };
        let from_managed = managed.is_some();
        let dialect = match dep.system {
            PackageSystem::Npm => Some(Dialect::Npm),
            PackageSystem::Pub => Some(Dialect::Pub),
            PackageSystem::Cargo => Some(Dialect::Cargo),
            PackageSystem::Pypi => Some(Dialect::Python),
            PackageSystem::SwiftPm => Some(Dialect::Npm),
            PackageSystem::Packagist => Some(Dialect::Composer),
            PackageSystem::Nuget => Some(Dialect::Nuget),
            _ => None,
        };
        let plain = if from_managed {
            VersionStatus::Managed
        } else {
            VersionStatus::Literal
        };
        if let Some(dialect) = dialect {
            if raw.contains('$') {
                return match self.interpolate(project, raw) {
                    Some(text) => from_spec(
                        dialect,
                        &text,
                        if from_managed {
                            VersionStatus::Managed
                        } else {
                            VersionStatus::FromProperty
                        },
                    ),
                    None => DeclaredVersion::new(VersionStatus::Unresolved, None),
                };
            }
            return from_spec(dialect, raw, plain);
        }
        if is_range(raw) {
            return DeclaredVersion::new(VersionStatus::Range, None);
        }
        if raw.contains('$') {
            return match self.interpolate(project, raw) {
                Some(text) if is_range(&text) => DeclaredVersion::new(VersionStatus::Range, None),
                Some(text) => DeclaredVersion::new(
                    if from_managed {
                        VersionStatus::Managed
                    } else {
                        VersionStatus::FromProperty
                    },
                    Version::parse(&text),
                ),
                None => DeclaredVersion::new(VersionStatus::Unresolved, None),
            };
        }
        DeclaredVersion::new(plain, Version::parse(raw))
    }
}

/// A constraint as a status and numbers. `exact` is the status of a single
/// version; the text of anything else is dropped.
fn from_spec(dialect: Dialect, text: &str, exact: VersionStatus) -> DeclaredVersion {
    match Spec::parse(dialect, text) {
        Spec::Exact(version) => DeclaredVersion::new(exact, Some(version)),
        Spec::Range(bounds) => DeclaredVersion {
            min: bounds.min,
            max: bounds.max,
            max_inclusive: bounds.max_inclusive,
            ..DeclaredVersion::new(VersionStatus::Range, None)
        },
        Spec::Local => DeclaredVersion::new(VersionStatus::Local, None),
        Spec::External => DeclaredVersion::new(VersionStatus::External, None),
        Spec::Unreadable => DeclaredVersion::new(VersionStatus::Unresolved, None),
    }
}

fn is_range(text: &str) -> bool {
    text.starts_with(['[', '('])
        || text.contains(',')
        || text.ends_with('+')
        || text.starts_with("latest.")
}
