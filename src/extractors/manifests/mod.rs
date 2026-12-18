//! Manifests extractor: what the build files declare.
//!
//! Reads Maven (`pom.xml`, `settings.xml`), Gradle (`build.gradle`,
//! `build.gradle.kts`, `settings.gradle[.kts]`, `gradle.properties`), Ant
//! (`build.xml`), Ivy (`ivy.xml`, `ivysettings.xml`) and committed jars. It
//! parses; it never runs a build tool, a wrapper or a script, and it never
//! evaluates Gradle (see `gradle.rs`). The `report::manifests` types document
//! the output.
//!
//! What stays out of the Report as text:
//!
//! - Coordinates. Each one goes through `Scan::coordinate`, so only a public
//!   one is named; the client's own and any unlisted one is an identifier.
//! - Versions pass `Version::parse`: numbers and known qualifiers only.
//! - Repositories reduce to a `RegistryKind`; the host is dropped.
//! - Manifests relate to each other through opaque `FileKey`s from
//!   `FileInput::resolve_relative`, never through paths.
//!
//! To add an ecosystem (.NET, npm, composer): a reader per manifest in its own
//! file that fills `Project`, a `PackageSystem` and `BuildSystem` variant, and
//! a catalog arm for what counts as public. `finish` and the report shape do
//! not change.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::extract::PrivacyLevel;
use crate::extract::{
    Coordinate, Depth, Extractor, Failure, FileInput, FileKey, Ident, PackageSystem, Scan, Version,
    Visibility,
};
use crate::report::{
    Artifact, BuildSystem, Dependency, DependencyRole, Distribution, Manifest, ModuleStats, Origin,
    Platform, Registry, RuntimeTarget, Sections,
};

mod gradle;
mod model;
mod resolve;
mod xml;

#[cfg(test)]
mod tests;

use model::{Links, Project};
use resolve::Projects;

pub struct ManifestsExtractor;

/// What one file contributes.
pub struct ManifestFile {
    id: Option<Ident>,
    key: FileKey,
    body: Body,
}

enum Body {
    Project(Box<Project>),
    Links(Links),
    Properties(HashMap<String, String>),
    /// A jar: its file name split into artifact and version, when it has both.
    Jar(Option<(String, String)>),
    /// A file that has the name of a manifest but is not one.
    Other,
}

const MANIFEST_NAMES: &[&str] = &[
    "pom.xml",
    "settings.xml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "gradle.properties",
    "build.xml",
    "ivy.xml",
    "ivysettings.xml",
];

/// Directories whose jars are tool output or caches, not committed libraries.
const JAR_SKIP_DIRS: &[&str] = &["target", "build", ".gradle", ".m2", "node_modules"];

fn is_committed_jar(file: &FileInput) -> bool {
    file.has_extension("jar")
        && !file.has_name("gradle-wrapper.jar")
        && !file.has_name("maven-wrapper.jar")
        && !JAR_SKIP_DIRS.iter().any(|dir| file.in_dir(dir))
        && file.origin() != Origin::Generated
}

/// `log4j-1.2.17` is `("log4j", "1.2.17")`: the artifact before the first dash
/// that starts a version, and the version after it.
fn split_jar_name(stem: &str) -> Option<(String, String)> {
    let bytes = stem.as_bytes();
    let at = (1..bytes.len().saturating_sub(1))
        .find(|&i| bytes[i] == b'-' && bytes[i + 1].is_ascii_digit())?;
    Some((stem[..at].to_string(), stem[at + 1..].to_string()))
}

impl Extractor for ManifestsExtractor {
    type Partial = ManifestFile;

    fn name(&self) -> &'static str {
        "manifests"
    }

    fn depth(&self) -> Depth {
        Depth::Parses
    }

    fn wants(&self, file: &FileInput) -> bool {
        if is_committed_jar(file) {
            return true;
        }
        file.text().is_some()
            && file.origin() == Origin::FirstParty
            && MANIFEST_NAMES.iter().any(|name| file.has_name(name))
    }

    fn extract(&self, file: &FileInput) -> Result<ManifestFile, Failure> {
        let body = if file.text().is_none() {
            Body::Jar(split_jar_name(file.file_stem()))
        } else {
            let text = file.text().ok_or_else(Failure::internal)?;
            let parsed = |project: Option<Project>| {
                project.map_or(Body::Other, |p| Body::Project(Box::new(p)))
            };
            let links = |links: Option<Links>| links.map_or(Body::Other, Body::Links);
            let name_is = |name: &str| file.has_name(name);
            if name_is("pom.xml") {
                parsed(Some(xml::pom(file, text).ok_or_else(Failure::parse)?))
            } else if name_is("settings.xml") {
                links(xml::maven_settings(text))
            } else if name_is("build.xml") {
                parsed(xml::ant(file, text))
            } else if name_is("ivy.xml") {
                parsed(xml::ivy(text))
            } else if name_is("ivysettings.xml") {
                links(xml::ivy_settings(text))
            } else if name_is("build.gradle") || name_is("build.gradle.kts") {
                parsed(Some(gradle::build(file, name_is("build.gradle.kts"), text)))
            } else if name_is("settings.gradle") || name_is("settings.gradle.kts") {
                Body::Links(gradle::settings(file, name_is("settings.gradle.kts"), text))
            } else {
                Body::Properties(gradle::properties(text))
            }
        };
        Ok(ManifestFile {
            id: file.id().cloned(),
            key: file.key(),
            body,
        })
    }

    fn finish(&self, partials: Vec<ManifestFile>, scan: &Scan, report: &mut Sections) {
        let props_files: HashMap<FileKey, HashMap<String, String>> = partials
            .iter()
            .filter_map(|p| match &p.body {
                Body::Properties(map) => Some((p.key, map.clone())),
                _ => None,
            })
            .collect();
        Builder::new(&partials, scan, &props_files).write(report);
    }
}

struct Builder<'a> {
    scan: &'a Scan,
    partials: &'a [ManifestFile],
    graph: Projects<'a>,
    /// The partial each project came from.
    ids: Vec<Option<&'a Ident>>,
    own_groups: HashSet<String>,
}

impl<'a> Builder<'a> {
    fn new(
        partials: &'a [ManifestFile],
        scan: &'a Scan,
        props_files: &'a HashMap<FileKey, HashMap<String, String>>,
    ) -> Self {
        let mut projects = Vec::new();
        let mut keys = Vec::new();
        let mut ids = Vec::new();
        let mut links = Vec::new();
        for partial in partials {
            match &partial.body {
                Body::Project(project) => {
                    projects.push(&**project);
                    keys.push(partial.key);
                    ids.push(partial.id.as_ref());
                }
                Body::Links(Links {
                    root: Some(root),
                    children,
                    ..
                }) => links.extend(children.iter().map(|child| (*root, *child))),
                _ => {}
            }
        }
        let graph = Projects::new(projects, keys, &links, props_files);
        let own_groups = (0..graph.projects.len())
            .filter_map(|i| graph.group(i))
            .map(str::to_string)
            .collect();
        Self {
            scan,
            partials,
            graph,
            ids,
            own_groups,
        }
    }

    fn declared_in_scan(&self, group: &str) -> bool {
        self.own_groups.iter().any(|own| {
            group == own
                || group
                    .strip_prefix(own.as_str())
                    .is_some_and(|rest| rest.starts_with('.'))
        })
    }

    fn coordinate(&self, project: usize, dep: &model::RawDep) -> Coordinate {
        let resolve = |text: &str| {
            if text.contains('$') {
                self.graph
                    .interpolate(project, text)
                    .unwrap_or_else(|| text.to_string())
            } else {
                text.to_string()
            }
        };
        let group = dep.group.as_deref().map(resolve);
        let name = resolve(&dep.name);
        let declared = dep.system == PackageSystem::Maven
            && group.as_deref().is_some_and(|g| self.declared_in_scan(g));
        self.scan
            .coordinate(dep.system, group.as_deref(), &name, declared)
    }

    fn write(&self, report: &mut Sections) {
        let aggregate = self.scan.privacy == PrivacyLevel::Aggregate;
        let dependencies = &mut *report.dependencies;
        let mut not_public_namespaces: HashSet<String> = HashSet::new();

        for (i, project) in self.graph.projects.iter().enumerate() {
            let manifest = self.ids[i].cloned();
            *dependencies
                .summary
                .manifests
                .entry(project.system)
                .or_default() += 1;
            dependencies
                .summary
                .private_dependency_indicators
                .local_file_dependencies += project.local_file_deps;

            for dep in &project.deps {
                let coordinate = self.coordinate(i, dep);
                let version = self.graph.declared_version(i, dep);
                *dependencies.summary.by_role.entry(dep.role).or_default() += 1;
                if dep.role == DependencyRole::Dependency {
                    *dependencies.summary.by_scope.entry(dep.scope).or_default() += 1;
                }
                *dependencies
                    .summary
                    .by_visibility
                    .entry(coordinate.visibility())
                    .or_default() += 1;
                *dependencies
                    .summary
                    .by_version_status
                    .entry(version.status)
                    .or_default() += 1;
                let indicators = &mut dependencies.summary.private_dependency_indicators;
                match coordinate.visibility() {
                    Visibility::Public => {}
                    Visibility::DeclaredInScan => indicators.declared_in_scan_dependencies += 1,
                    Visibility::NotPublic => {
                        indicators.not_public_dependencies += 1;
                        not_public_namespaces.insert(self.namespace_key(i, dep));
                    }
                }
                if aggregate && !coordinate.is_named() {
                    continue;
                }
                dependencies.dependencies.push(Dependency {
                    manifest: manifest.clone(),
                    build_system: project.system,
                    role: dep.role,
                    scope: dep.scope,
                    coordinate,
                    version,
                });
            }
            for repo in &project.repos {
                self.add_registry(dependencies, project.system, manifest.clone(), *repo);
            }
            for runtime in &project.runtimes {
                let resolved = self.graph.interpolate(i, &runtime.value);
                if let Some(version) = resolved.as_deref().and_then(Version::parse) {
                    add_runtime(report.runtimes, manifest.clone(), runtime.kind, version);
                }
            }
        }
        let dependencies = &mut *report.dependencies;
        dependencies
            .summary
            .private_dependency_indicators
            .not_public_namespaces = not_public_namespaces.len() as u64;

        self.write_modules(dependencies);
        self.write_settings(dependencies);
        self.write_jars(dependencies);
    }

    /// A key that tells namespaces apart without keeping their text beyond the
    /// count: the group, or the name when there is no group.
    fn namespace_key(&self, project: usize, dep: &model::RawDep) -> String {
        let group = dep.group.as_deref().unwrap_or(&dep.name);
        self.graph
            .interpolate(project, group)
            .unwrap_or_else(|| group.to_string())
    }

    fn add_registry(
        &self,
        dependencies: &mut crate::report::Dependencies,
        system: BuildSystem,
        manifest: Option<Ident>,
        repo: model::RawRepo,
    ) {
        *dependencies
            .summary
            .registries
            .entry(repo.kind)
            .or_default() += 1;
        if repo.kind.is_custom() {
            dependencies
                .summary
                .private_dependency_indicators
                .custom_registries += 1;
        }
        dependencies.registries.push(Registry {
            manifest,
            build_system: system,
            source: repo.source,
            kind: repo.kind,
        });
    }

    /// Repositories in settings files.
    fn write_settings(&self, dependencies: &mut crate::report::Dependencies) {
        for partial in self.partials {
            if let Body::Links(links) = &partial.body {
                for repo in &links.repos {
                    self.add_registry(dependencies, links.system, partial.id.clone(), *repo);
                }
            }
        }
    }

    fn write_modules(&self, dependencies: &mut crate::report::Dependencies) {
        let count = self.graph.projects.len();
        let mut children = vec![0u64; count];
        for parent in self.graph.parent.iter().flatten() {
            children[*parent] += 1;
        }
        let mut by_system: BTreeMap<BuildSystem, (Vec<u64>, Vec<u64>, u64)> = BTreeMap::new();
        for (i, project) in self.graph.projects.iter().enumerate() {
            let depth = self.graph.depth(i);
            let entry = by_system.entry(project.system).or_default();
            entry.0.push(depth);
            entry.1.push(children[i]);
            entry.2 += u64::from(self.graph.parent[i].is_some());
            if let Some(id) = self.ids[i] {
                dependencies.manifests.push(Manifest {
                    id: id.clone(),
                    build_system: project.system,
                    parent: self.graph.parent[i].and_then(|p| self.ids[p].cloned()),
                    depth,
                    children: children[i],
                });
            }
        }
        for (system, (depths, kids, with_parent)) in by_system {
            dependencies.summary.modules.insert(
                system,
                ModuleStats {
                    projects: depths.len() as u64,
                    with_parent,
                    max_depth: depths.iter().copied().max().unwrap_or(0),
                    depth: Distribution::of(depths),
                    children: Distribution::of(kids),
                },
            );
        }
    }

    fn write_jars(&self, dependencies: &mut crate::report::Dependencies) {
        let aggregate = self.scan.privacy == PrivacyLevel::Aggregate;
        for partial in self.partials {
            let Body::Jar(name) = &partial.body else {
                continue;
            };
            let indicators = &mut dependencies.summary.private_dependency_indicators;
            indicators.committed_jars += 1;
            let inferred = name.as_ref().and_then(|(artifact, version)| {
                let version = Version::parse(version)?;
                let coordinate = self
                    .scan
                    .coordinate(PackageSystem::Maven, None, artifact, false);
                Some((coordinate, version))
            });
            if inferred.is_some() {
                indicators.committed_jars_with_version += 1;
            }
            let (coordinate, version) = match inferred {
                Some((coordinate, version)) => (Some(coordinate), Some(version)),
                None => (None, None),
            };
            let named = coordinate.as_ref().is_some_and(Coordinate::is_named);
            if aggregate && !named {
                continue;
            }
            dependencies.artifacts.push(Artifact {
                file: partial.id.clone(),
                coordinate,
                version,
            });
        }
    }
}

fn add_runtime(
    runtimes: &mut crate::report::Runtimes,
    manifest: Option<Ident>,
    kind: crate::report::RuntimeKind,
    version: Version,
) {
    *runtimes
        .summary
        .entry(Platform::Java)
        .or_default()
        .entry(kind)
        .or_default()
        .entry(version.clone())
        .or_default() += 1;
    runtimes.targets.push(RuntimeTarget {
        manifest,
        platform: Platform::Java,
        kind,
        version,
    });
}
