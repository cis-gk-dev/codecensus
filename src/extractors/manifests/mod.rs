//! Manifests extractor: what the build files declare.
//!
//! Reads Maven (`pom.xml`, `settings.xml`), Gradle (`build.gradle`,
//! `build.gradle.kts`, `settings.gradle[.kts]`, `gradle.properties`), Ant
//! (`build.xml`), Ivy (`ivy.xml`, `ivysettings.xml`), .NET (`.csproj`,
//! `.vbproj`, `.fsproj`, `.sln`, `Directory.Build.props`,
//! `Directory.Packages.props`, `packages.config`, `nuget.config`), npm
//! (`package.json`, Bun `bun.lock`, `.npmrc`, `.yarnrc.yml`,
//! `pnpm-workspace.yaml`), composer (`composer.json`), Dart and Flutter
//! (`pubspec.yaml`), Rust (`Cargo.toml`), Python (`pyproject.toml`,
//! `requirements*.txt`, `setup.cfg`, `Pipfile`), lockfiles (counted and read
//! for exact pins, as are exact literal `packages.config` versions) and
//! committed jars and DLLs. It
//! parses; it never runs a build tool, a wrapper or a script, and it never
//! evaluates Gradle (see `gradle.rs`) or MSBuild (see `dotnet.rs`). The
//! `report::manifests` types document the output.
//!
//! What stays out of the Report as text:
//!
//! - Coordinates. Each one goes through `Scan::coordinate`, so only a public
//!   one is named; the client's own and any unlisted one is an identifier.
//! - Versions pass `Version::parse`: numbers and known qualifiers only. A npm,
//!   composer or NuGet constraint goes through `Spec::parse` and becomes an
//!   exact version, a range of numeric bounds, `local` or `external`.
//! - Repositories reduce to a `RegistryKind`; the host is dropped.
//! - Manifests relate to each other through opaque `FileKey`s from
//!   `FileInput::resolve_relative`, never through paths.
//!
//! To add an ecosystem: a reader per manifest in its own file that fills
//! `Project`, a `PackageSystem` and `BuildSystem` variant, and a catalog arm
//! for what counts as public. `finish` and the report shape do not change.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::extract::{
    target_framework, Coordinate, Depth, Extractor, Failure, FileInput, FileKey, Framework, Ident,
    PackageSystem, Scan, Spec, Version, Visibility,
};
use crate::extract::{Dialect, PrivacyLevel};
use crate::report::{
    Artifact, ArtifactKind, BuildSystem, Dependency, DependencyRole, Distribution, Lockfile,
    Manifest, ModuleStats, Origin, Platform, Registry, RuntimeKind, RuntimeTarget, Sections,
};

pub(in crate::extractors) mod cargo;
mod composer;
mod dotnet;
pub(in crate::extractors) mod gradle;
mod lock;
mod model;
mod npm;
mod pubspec;
pub(in crate::extractors) mod python;
mod resolve;
pub(in crate::extractors) mod swift;
pub(in crate::extractors) mod xml;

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
    /// A committed .NET assembly: its file name without the extension.
    Dll(String),
    Lockfile(lock::Parsed),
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
    "package.json",
    "composer.json",
    "pubspec.yaml",
    "Cargo.toml",
    "packages.config",
    "Directory.Build.props",
    "Directory.Packages.props",
    ".npmrc",
    ".yarnrc.yml",
    "pnpm-workspace.yaml",
];

/// A crate name as crates.io compares it: lower case, `-` and `_` the same.
fn crate_key(name: &str) -> String {
    name.to_ascii_lowercase().replace('_', "-")
}

/// A dependency name in the normalized form its package system compares:
/// Cargo crates, PyPI projects, NuGet ids and Swift packages ignore case or
/// separators; the others compare as written.
fn dep_key(system: PackageSystem, group: Option<&str>, name: &str) -> String {
    let name = match system {
        PackageSystem::Cargo => crate_key(name),
        PackageSystem::Pypi => crate::extractors::manifests::python::normalize(name),
        _ => name.to_string(),
    };
    let full = match group {
        Some(group) if !group.is_empty() => format!("{group}/{name}"),
        _ => name,
    };
    if matches!(system, PackageSystem::Nuget | PackageSystem::SwiftPm) {
        full.to_ascii_lowercase()
    } else {
        full
    }
}

/// Directories whose assemblies are tool output or caches.
const DLL_SKIP_DIRS: &[&str] = &["obj", ".vs", "node_modules", "target", ".git"];

fn is_committed_dll(file: &FileInput) -> bool {
    file.has_extension("dll")
        && !DLL_SKIP_DIRS.iter().any(|dir| file.in_dir(dir))
        && !file.is_gitignored()
        && file.origin() != Origin::Generated
}

fn is_manifest(file: &FileInput) -> bool {
    MANIFEST_NAMES.iter().any(|name| file.has_name(name))
        || dotnet::is_project_file(file)
        || dotnet::is_solution_file(file)
        || dotnet::is_nuget_config(file)
        || python::is_manifest(file)
        || swift::is_manifest(file)
}

/// The package system a build system declares its dependencies in.
fn package_system(system: BuildSystem) -> Option<PackageSystem> {
    match system {
        BuildSystem::Maven
        | BuildSystem::GradleGroovy
        | BuildSystem::GradleKotlin
        | BuildSystem::Ant
        | BuildSystem::Ivy => Some(PackageSystem::Maven),
        BuildSystem::DotnetSdk
        | BuildSystem::DotnetLegacy
        | BuildSystem::DotnetProps
        | BuildSystem::PackagesConfig => Some(PackageSystem::Nuget),
        BuildSystem::Npm => Some(PackageSystem::Npm),
        BuildSystem::Composer => Some(PackageSystem::Packagist),
        BuildSystem::Pub => Some(PackageSystem::Pub),
        BuildSystem::Cargo => Some(PackageSystem::Cargo),
        BuildSystem::Pyproject
        | BuildSystem::Requirements
        | BuildSystem::SetupCfg
        | BuildSystem::Pipenv => Some(PackageSystem::Pypi),
        BuildSystem::SwiftPm => Some(PackageSystem::SwiftPm),
        BuildSystem::DotnetSolution | BuildSystem::NugetConfig | BuildSystem::NpmConfig => None,
    }
}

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
        if is_committed_jar(file) || is_committed_dll(file) || lock::kind_of(file).is_some() {
            return true;
        }
        file.text().is_some() && file.origin() == Origin::FirstParty && is_manifest(file)
    }

    fn extract(&self, file: &FileInput) -> Result<ManifestFile, Failure> {
        let body = if let Some(kind) = lock::kind_of(file) {
            Body::Lockfile(lock::read(kind, file.text()))
        } else if file.has_extension("dll") {
            Body::Dll(file.file_stem().to_string())
        } else if file.text().is_none() {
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
            } else if name_is("package.json") {
                parsed(Some(npm::package(file, text).ok_or_else(Failure::parse)?))
            } else if name_is("composer.json") {
                parsed(Some(
                    composer::manifest(file, text).ok_or_else(Failure::parse)?,
                ))
            } else if name_is("pubspec.yaml") {
                parsed(pubspec::manifest(file, text))
            } else if name_is("Cargo.toml") {
                parsed(cargo::manifest(file, text))
            } else if python::is_manifest(file) {
                parsed(python::manifest(file, text))
            } else if swift::is_manifest(file) {
                parsed(swift::manifest(file, text))
            } else if npm::is_config(file) {
                Body::Links(npm::config(file, text))
            } else if name_is("pnpm-workspace.yaml") {
                Body::Links(npm::pnpm_workspace(file, text))
            } else if dotnet::is_project_file(file) {
                parsed(dotnet::project(file, text))
            } else if dotnet::is_solution_file(file) {
                parsed(Some(dotnet::solution(file, text)))
            } else if name_is("Directory.Build.props") || name_is("Directory.Packages.props") {
                parsed(dotnet::props(text))
            } else if name_is("packages.config") {
                parsed(dotnet::packages_config(text))
            } else if dotnet::is_nuget_config(file) {
                links(dotnet::nuget_config(text))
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
    /// Namespaces and names the scan's own projects declare, by system.
    own: HashSet<(PackageSystem, String)>,
    lockfiles: HashMap<FileKey, Lockfile>,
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
        let mut own = HashSet::new();
        for i in 0..graph.projects.len() {
            let project = graph.projects[i];
            match package_system(project.system) {
                Some(PackageSystem::Maven) => {
                    own.extend(
                        graph
                            .group(i)
                            .map(|g| (PackageSystem::Maven, g.to_string())),
                    );
                }
                Some(PackageSystem::Nuget) => {
                    own.extend(
                        project
                            .artifact
                            .as_ref()
                            .map(|a| (PackageSystem::Nuget, a.to_ascii_lowercase())),
                    );
                }
                Some(
                    system @ (PackageSystem::Npm
                    | PackageSystem::Packagist
                    | PackageSystem::Pub
                    | PackageSystem::Pypi
                    | PackageSystem::SwiftPm),
                ) => {
                    // The full name: `@scope/name`, `vendor/name` or a pub name.
                    let full = match (&project.group, &project.artifact) {
                        (Some(group), Some(name)) => Some(format!("{group}/{name}")),
                        (None, Some(name)) if system != PackageSystem::Packagist => {
                            Some(name.clone())
                        }
                        _ => None,
                    };
                    own.extend(full.map(|f| {
                        let f = if system == PackageSystem::SwiftPm {
                            f.to_ascii_lowercase()
                        } else {
                            f
                        };
                        (system, f)
                    }));
                }
                Some(PackageSystem::Cargo) => {
                    own.extend(
                        project
                            .artifact
                            .as_ref()
                            .map(|a| (PackageSystem::Cargo, crate_key(a))),
                    );
                }
                _ => {}
            }
        }
        let lockfiles = partials
            .iter()
            .filter_map(|p| match &p.body {
                Body::Lockfile(parsed) => Some((p.key, parsed.lockfile())),
                _ => None,
            })
            .collect();
        Self {
            scan,
            partials,
            graph,
            ids,
            own,
            lockfiles,
        }
    }

    fn declared_in_scan(&self, system: PackageSystem, group: Option<&str>, name: &str) -> bool {
        let has = |text: &str| self.own.contains(&(system, text.to_string()));
        match system {
            PackageSystem::Maven => group.is_some_and(|group| {
                self.own.iter().any(|(s, own)| {
                    *s == PackageSystem::Maven
                        && (group == own
                            || group
                                .strip_prefix(own.as_str())
                                .is_some_and(|rest| rest.starts_with('.')))
                })
            }),
            PackageSystem::Nuget => {
                let lower = name.to_ascii_lowercase();
                self.own.iter().any(|(s, own)| {
                    *s == PackageSystem::Nuget
                        && (lower == *own
                            || lower
                                .strip_prefix(own.as_str())
                                .is_some_and(|rest| rest.starts_with('.')))
                })
            }
            PackageSystem::Npm
            | PackageSystem::Packagist
            | PackageSystem::Pub
            | PackageSystem::Pypi
            | PackageSystem::SwiftPm => match group {
                Some(group) => has(&format!("{group}/{name}")),
                None => has(name),
            },
            PackageSystem::Cargo => has(&crate_key(name)),
            PackageSystem::GradlePlugin => false,
        }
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
        let declared = self.declared_in_scan(dep.system, group.as_deref(), &name);
        // An npm alias, git, file or tarball source, a pub git, path or
        // custom-hosted source, and a Cargo git, path or custom registry, is
        // not the public package its key spells.
        if !declared
            && matches!(
                dep.system,
                PackageSystem::Npm
                    | PackageSystem::Pub
                    | PackageSystem::Cargo
                    | PackageSystem::Pypi
                    | PackageSystem::SwiftPm
            )
            && matches!(
                dep.version.as_deref().map(|v| Spec::parse(Dialect::Npm, v)),
                Some(Spec::External | Spec::Local)
            )
        {
            return self
                .scan
                .foreign_coordinate(dep.system, group.as_deref(), &name);
        }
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
                    features: dep.features,
                });
            }
            for repo in &project.repos {
                self.add_registry(dependencies, project.system, manifest.clone(), *repo);
            }
            for runtime in &project.runtimes {
                let resolved = self.graph.interpolate(i, &runtime.value);
                if let Some(version) = resolved.as_deref().and_then(Version::parse) {
                    let platform = match runtime.kind {
                        RuntimeKind::KotlinVersion | RuntimeKind::KotlinJvmTarget => {
                            Platform::Kotlin
                        }
                        RuntimeKind::AndroidMinSdk | RuntimeKind::AndroidTargetSdk => {
                            Platform::Android
                        }
                        _ => Platform::Java,
                    };
                    add_runtime(
                        report.runtimes,
                        manifest.clone(),
                        platform,
                        runtime.kind,
                        version,
                    );
                }
            }
            for edition in &project.editions {
                if let Some(version) = Version::parse(edition) {
                    add_runtime(
                        report.runtimes,
                        manifest.clone(),
                        Platform::Rust,
                        RuntimeKind::Source,
                        version,
                    );
                }
            }
            for raw in &project.tfms {
                let Some(resolved) = self.graph.interpolate(i, raw) else {
                    continue;
                };
                for moniker in resolved.split(';').take(32) {
                    if let Some((framework, version)) = target_framework(moniker) {
                        let kind = match framework {
                            Framework::NetFramework => RuntimeKind::NetFramework,
                            Framework::NetCore => RuntimeKind::NetCore,
                            Framework::NetStandard => RuntimeKind::NetStandard,
                            Framework::Net => RuntimeKind::Net,
                        };
                        add_runtime(
                            report.runtimes,
                            manifest.clone(),
                            Platform::Dotnet,
                            kind,
                            version,
                        );
                    }
                }
            }
            for constraint in &project.engines {
                let bounds = match Spec::parse(constraint.dialect, &constraint.value) {
                    Spec::Exact(version) => (Some(version.clone()), Some(version)),
                    Spec::Range(bounds) => (bounds.min, bounds.max),
                    _ => (None, None),
                };
                for (kind, version) in [
                    (RuntimeKind::ConstraintMin, bounds.0),
                    (RuntimeKind::ConstraintMax, bounds.1),
                ] {
                    if let Some(version) = version {
                        add_runtime(
                            report.runtimes,
                            manifest.clone(),
                            constraint.platform,
                            kind,
                            version,
                        );
                    }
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
        self.write_lockfiles(dependencies);
    }

    /// A key that tells namespaces apart without keeping their text beyond the
    /// count: the group, or the name when there is no group.
    fn namespace_key(&self, project: usize, dep: &model::RawDep) -> String {
        // A NuGet id is read as `Company.Product`: the company is the namespace.
        let group = match (dep.system, dep.group.as_deref()) {
            (PackageSystem::Nuget, _) => dep.name.split('.').next().unwrap_or(&dep.name),
            (_, group) => group.unwrap_or(&dep.name),
        };
        let text = self
            .graph
            .interpolate(project, group)
            .unwrap_or_else(|| group.to_string());
        format!("{:?}:{text}", dep.system)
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

    /// Every lockfile in the tree, by kind, whether or not a manifest sits
    /// beside it.
    fn write_lockfiles(&self, dependencies: &mut crate::report::Dependencies) {
        // Every dependency a project of the scan declares, by system and name,
        // so a locked package a manifest declares directly is `direct`.
        let mut declared: HashSet<(PackageSystem, String)> = HashSet::new();
        for project in self.graph.projects.iter() {
            let Some(system) = package_system(project.system) else {
                continue;
            };
            for dep in &project.deps {
                declared.insert((system, dep_key(system, dep.group.as_deref(), &dep.name)));
            }
        }
        for partial in self.partials {
            let Body::Lockfile(parsed) = &partial.body else {
                continue;
            };
            *dependencies
                .summary
                .lockfiles
                .entry(parsed.kind)
                .or_default() += 1;
            for raw in &parsed.locked {
                let Some(version) = Version::parse(&raw.version) else {
                    continue;
                };
                let own = self.declared_in_scan(raw.system, raw.namespace.as_deref(), &raw.name);
                let Some(purl) = self.scan.purl(
                    raw.system,
                    raw.namespace.as_deref(),
                    &raw.name,
                    own,
                    raw.foreign,
                ) else {
                    continue;
                };
                let direct = raw.direct.unwrap_or_else(|| {
                    declared.contains(&(
                        raw.system,
                        dep_key(raw.system, raw.namespace.as_deref(), &raw.name),
                    ))
                });
                dependencies
                    .locked_packages
                    .push(crate::report::LockedPackage {
                        lockfile: partial.id.clone(),
                        kind: parsed.kind,
                        purl,
                        version,
                        direct,
                    });
            }
        }
        // Legacy `packages.config` is a manifest with exact literal versions,
        // not a lockfile: its pins have their own kind and are not counted in
        // `summary.lockfiles`.
        for partial in self.partials {
            let Body::Project(project) = &partial.body else {
                continue;
            };
            if project.system != BuildSystem::PackagesConfig {
                continue;
            }
            for raw in lock::packages_config_locked(project) {
                let Some(version) = Version::parse(&raw.version) else {
                    continue;
                };
                let own = self.declared_in_scan(raw.system, raw.namespace.as_deref(), &raw.name);
                let Some(purl) = self.scan.purl(
                    raw.system,
                    raw.namespace.as_deref(),
                    &raw.name,
                    own,
                    raw.foreign,
                ) else {
                    continue;
                };
                dependencies
                    .locked_packages
                    .push(crate::report::LockedPackage {
                        lockfile: partial.id.clone(),
                        kind: crate::report::LockfileKind::PackagesConfig,
                        purl,
                        version,
                        direct: raw.direct.unwrap_or(true),
                    });
            }
        }
    }

    fn write_modules(&self, dependencies: &mut crate::report::Dependencies) {
        let count = self.graph.projects.len();
        let mut children = vec![0u64; count];
        for parent in self.graph.parent.iter().flatten() {
            children[*parent] += 1;
        }
        let mut by_system: BTreeMap<BuildSystem, Tally> = BTreeMap::new();
        for (i, project) in self.graph.projects.iter().enumerate() {
            let depth = self.graph.depth(i);
            let entry = by_system.entry(project.system).or_default();
            entry.depths.push(depth);
            entry.kids.push(children[i]);
            entry.with_parent += u64::from(self.graph.parent[i].is_some());
            entry.references += project.references_declared;
            entry.in_scan += self.graph.references[i].len() as u64
                + if project.system == BuildSystem::DotnetSolution {
                    self.graph.listed_in_scan[i]
                } else {
                    0
                };
            if let Some(id) = self.ids[i] {
                dependencies.manifests.push(Manifest {
                    id: id.clone(),
                    build_system: project.system,
                    parent: self.graph.parent[i].and_then(|p| self.ids[p].cloned()),
                    depth,
                    children: children[i],
                    references: self.graph.references[i]
                        .iter()
                        .filter_map(|r| self.ids[*r].cloned())
                        .collect(),
                    lockfiles: project
                        .locks
                        .iter()
                        .filter_map(|key| self.lockfiles.get(key).copied())
                        .collect(),
                });
            }
        }
        for (system, tally) in by_system {
            dependencies.summary.modules.insert(
                system,
                ModuleStats {
                    projects: tally.depths.len() as u64,
                    with_parent: tally.with_parent,
                    max_depth: tally.depths.iter().copied().max().unwrap_or(0),
                    depth: Distribution::of(tally.depths),
                    children: Distribution::of(tally.kids),
                    references: tally.references,
                    references_in_scan: tally.in_scan,
                },
            );
        }
    }

    fn write_jars(&self, dependencies: &mut crate::report::Dependencies) {
        let aggregate = self.scan.privacy == PrivacyLevel::Aggregate;
        for partial in self.partials {
            if let Body::Dll(stem) = &partial.body {
                // The name is the NuGet id only when it is exactly a catalog
                // row; the assembly's own version is not read.
                dependencies
                    .summary
                    .private_dependency_indicators
                    .committed_dlls += 1;
                let coordinate = self
                    .scan
                    .coordinate(PackageSystem::Nuget, None, stem, false);
                let named = coordinate.is_named();
                if aggregate && !named {
                    continue;
                }
                dependencies.artifacts.push(Artifact {
                    kind: ArtifactKind::Dll,
                    file: partial.id.clone(),
                    coordinate: named.then_some(coordinate),
                    version: None,
                });
                continue;
            }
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
                kind: ArtifactKind::Jar,
                file: partial.id.clone(),
                coordinate,
                version,
            });
        }
    }
}

/// What `write_modules` adds up for the projects of one build system.
#[derive(Default)]
struct Tally {
    depths: Vec<u64>,
    kids: Vec<u64>,
    with_parent: u64,
    references: u64,
    in_scan: u64,
}

fn add_runtime(
    runtimes: &mut crate::report::Runtimes,
    manifest: Option<Ident>,
    platform: Platform,
    kind: RuntimeKind,
    version: Version,
) {
    *runtimes
        .summary
        .entry(platform)
        .or_default()
        .entry(kind)
        .or_default()
        .entry(version.clone())
        .or_default() += 1;
    runtimes.targets.push(RuntimeTarget {
        manifest,
        platform,
        kind,
        version,
    });
}
