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
//! for exact pins, as are exact literal `packages.config` versions),
//! committed jars and DLLs, and the files that pin a runtime or tool version
//! (see `pins.rs`). It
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
    Artifact, ArtifactKind, BuildSystem, Dependency, DependencyRole, Distribution, LockedPackage,
    Lockfile, LockfileKind, Manifest, ModuleStats, Origin, OtherSource, Platform, Registry,
    RuntimeKind, RuntimeTarget, Scope, Sections,
};

pub(in crate::extractors) mod cargo;
mod composer;
mod dotnet;
pub(in crate::extractors) mod gradle;
mod lock;
mod lock_js;
mod model;
mod npm;
mod pins;
mod pubspec;
pub(in crate::extractors) mod python;
mod resolve;
pub(in crate::extractors) mod swift;
pub(in crate::extractors) mod xml;

#[cfg(test)]
mod tests;

use model::{names_a_source, Links, Project, RawPin, RawRuntime};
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
    Lockfile {
        parsed: lock::Parsed,
        ignored: bool,
    },
    /// A file that pins runtime or tool versions.
    Pins(Vec<RawPin>),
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
        && !file.is_foreign()
        && file.origin() != Origin::Generated
}

fn is_manifest(file: &FileInput) -> bool {
    MANIFEST_NAMES.iter().any(|name| file.has_name(name))
        || dotnet::is_project_file(file)
        || dotnet::is_solution_file(file)
        || dotnet::is_nuget_config(file)
        || python::is_manifest(file)
        || swift::is_manifest(file)
        || pins::is_pin_file(file)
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
        && !file.is_foreign()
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
            Body::Lockfile {
                parsed: lock::read(kind, file.text()),
                ignored: file.is_gitignored(),
            }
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
            } else if pins::is_pin_file(file) {
                Body::Pins(pins::read(file, text))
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
    /// npm scopes that come from another registry, by the project whose
    /// settings say so.
    scopes: HashSet<(FileKey, String)>,
    keys: Vec<FileKey>,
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
        let scopes = partials
            .iter()
            .filter_map(|p| match &p.body {
                Body::Links(Links {
                    root: Some(root),
                    scopes,
                    ..
                }) => Some(scopes.iter().map(|scope| (*root, scope.clone()))),
                _ => None,
            })
            .flatten()
            .collect();
        let graph = Projects::new(projects, keys.clone(), &links, props_files);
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
                Body::Lockfile { parsed, .. } => Some((p.key, parsed.lockfile())),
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
            scopes,
            keys,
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
            && names_a_source(dep.system)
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

    /// Where a declared dependency comes from, when that is not the public
    /// registry: the declaration says so, or the settings of the project or of
    /// one above it send its npm scope elsewhere.
    fn other_source(&self, project: usize, dep: &model::RawDep) -> Option<OtherSource> {
        dep.other_source().or_else(|| {
            let scope = dep.group.as_ref()?;
            let sent = dep.system == PackageSystem::Npm
                && self
                    .graph
                    .chain(project)
                    .any(|i| self.scopes.contains(&(self.keys[i], scope.clone())));
            sent.then_some(OtherSource::OtherRegistry)
        })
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
                let source = self.other_source(i, dep);
                let sources = dependencies
                    .summary
                    .other_sources
                    .entry(dep.system)
                    .or_default();
                if let Some(source) = source {
                    sources.declared.add(source);
                }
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
                    source,
                    features: dep.features,
                });
            }
            for repo in &project.repos {
                self.add_registry(dependencies, project.system, manifest.clone(), *repo);
            }
            for runtime in &project.runtimes {
                let resolved = self.graph.interpolate(i, &runtime.value);
                write_runtime(report.runtimes, &manifest, runtime, resolved.as_deref());
            }
            for pin in &project.pins {
                write_pin(report.runtimes, &manifest, pin);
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
        for partial in self.partials {
            match &partial.body {
                Body::Pins(pins) => {
                    for pin in pins {
                        write_pin(report.runtimes, &partial.id, pin);
                    }
                }
                Body::Links(links) => {
                    for runtime in &links.runtimes {
                        let value = Some(runtime.value.as_str());
                        write_runtime(report.runtimes, &partial.id, runtime, value);
                    }
                }
                _ => {}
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
        let everywhere = self.declared_by(0..self.graph.projects.len());
        for partial in self.partials {
            let Body::Lockfile { parsed, ignored } = &partial.body else {
                continue;
            };
            let owners = self.owners(partial.key);
            let near = (!owners.is_empty()).then(|| self.declared_by(owners.iter().copied()));
            let declared = near.as_ref().unwrap_or(&everywhere);
            let mut locked = parsed.locked.clone();
            if let Some(graph) = parsed.yarn.as_ref().filter(|_| !owners.is_empty()) {
                self.match_yarn(graph, &owners, &mut locked);
            }
            let mut listed = 0;
            for raw in &locked {
                let direct = raw.direct.unwrap_or_else(|| {
                    declared.contains(&(
                        raw.system,
                        dep_key(raw.system, raw.namespace.as_deref(), &raw.name),
                    ))
                });
                listed += u64::from(self.add_locked(
                    dependencies,
                    partial.id.as_ref(),
                    parsed.kind,
                    raw,
                    direct,
                ));
            }
            let summary = &mut dependencies.summary;
            *summary.lockfiles.entry(parsed.kind).or_default() += 1;
            let results = summary.lockfile_results.entry(parsed.kind).or_default();
            *match parsed.state {
                lock::State::Read if listed > 0 => &mut results.with_versions,
                lock::State::Read => &mut results.without_versions,
                lock::State::Malformed => &mut results.malformed,
                lock::State::NotRead if *ignored => &mut results.ignored,
                lock::State::NotRead => &mut results.not_read,
            } += 1;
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
                self.add_locked(
                    dependencies,
                    partial.id.as_ref(),
                    LockfileKind::PackagesConfig,
                    &raw,
                    raw.direct.unwrap_or(true),
                );
            }
        }
    }

    /// The dependencies these projects declare, by system and name.
    fn declared_by(
        &self,
        projects: impl Iterator<Item = usize>,
    ) -> HashSet<(PackageSystem, String)> {
        projects
            .flat_map(|i| &self.graph.projects[i].deps)
            .map(|dep| {
                let key = dep_key(dep.system, dep.group.as_deref(), &dep.name);
                (dep.system, key)
            })
            .collect()
    }

    /// The projects a lockfile is for: those beside it and the ones below them
    /// in the workspace.
    fn owners(&self, lockfile: FileKey) -> Vec<usize> {
        let projects = &self.graph.projects;
        (0..projects.len())
            .filter(|&i| {
                self.graph
                    .chain(i)
                    .any(|j| projects[j].locks.contains(&lockfile))
            })
            .collect()
    }

    /// Finds the entries of a `yarn.lock` that its projects ask for, by name
    /// and range.
    fn match_yarn(
        &self,
        graph: &lock_js::YarnGraph,
        owners: &[usize],
        locked: &mut [lock::RawLocked],
    ) {
        let (mut prod, mut dev) = (Vec::new(), Vec::new());
        for dep in owners.iter().flat_map(|&i| &self.graph.projects[i].deps) {
            let name = dep_key(dep.system, dep.group.as_deref(), &dep.name);
            let range = dep.version.as_deref().unwrap_or("");
            let roots = if dep.scope == Scope::Dev {
                &mut dev
            } else {
                &mut prod
            };
            roots.extend(graph.find(&name, range));
        }
        if prod.is_empty() && dev.is_empty() {
            return;
        }
        let only_dev = graph.dev_only(&prod, &dev);
        for (package, only_dev) in locked.iter_mut().zip(only_dev) {
            package.direct = Some(false);
            package.dev = only_dev;
        }
        for at in prod.into_iter().chain(dev) {
            locked[at].direct = Some(true);
        }
    }

    /// Counts one lockfile entry, and lists it when it has a version. Returns
    /// whether it has one.
    fn add_locked(
        &self,
        dependencies: &mut crate::report::Dependencies,
        lockfile: Option<&Ident>,
        kind: LockfileKind,
        raw: &lock::RawLocked,
        direct: bool,
    ) -> bool {
        let namespace = raw.namespace.as_deref();
        let summary = &mut dependencies.summary;
        let sources = summary.other_sources.entry(raw.system).or_default();
        if let Some(source) = raw.source {
            sources.locked.add(source);
        }
        let naming = summary.locked_naming.entry(raw.system).or_default();
        let Some(version) = Version::parse(&raw.version) else {
            naming.version_unreadable += 1;
            return false;
        };
        let own = self.declared_in_scan(raw.system, namespace, &raw.name);
        let looked_up = || {
            self.scan
                .coordinate(raw.system, namespace, &raw.name, false)
        };
        *if own {
            &mut naming.declared_in_scan
        } else if raw.foreign {
            &mut naming.other_source
        } else if looked_up().visibility() == Visibility::Public {
            &mut naming.public
        } else {
            &mut naming.not_listed
        } += 1;
        let purl = self
            .scan
            .purl(raw.system, namespace, &raw.name, own, raw.foreign);
        if let Some(purl) = purl {
            dependencies.locked_packages.push(LockedPackage {
                lockfile: lockfile.cloned(),
                kind,
                purl,
                version,
                direct,
                dev: raw.dev,
                source: raw.source,
            });
        }
        true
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

/// Adds a level or version a build script declares, when it is a `Version`.
fn write_runtime(
    runtimes: &mut crate::report::Runtimes,
    manifest: &Option<Ident>,
    runtime: &RawRuntime,
    value: Option<&str>,
) {
    let platform = match runtime.kind {
        RuntimeKind::KotlinVersion | RuntimeKind::KotlinJvmTarget => Platform::Kotlin,
        RuntimeKind::AndroidMinSdk
        | RuntimeKind::AndroidTargetSdk
        | RuntimeKind::AndroidGradlePlugin => Platform::Android,
        _ => Platform::Java,
    };
    if let Some(version) = value.and_then(Version::parse) {
        add_runtime(runtimes, manifest.clone(), platform, runtime.kind, version);
    }
}

fn write_pin(runtimes: &mut crate::report::Runtimes, file: &Option<Ident>, pin: &RawPin) {
    if let Some(version) = Version::parse(&pin.value) {
        add_runtime(runtimes, file.clone(), pin.platform, pin.kind, version);
    }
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
