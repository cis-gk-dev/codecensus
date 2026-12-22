//! Dart and Flutter: `pubspec.yaml`, read as data and never run: no `pub get`.
//!
//! - `name` and `version` are the project's own.
//! - `environment.sdk` is an engine constraint on the Dart SDK, read with
//!   `Spec` in `finish` (`^3.2.0` and `">=3.0.0 <4.0.0"` give bounds), and
//!   `environment.flutter` one on the Flutter SDK.
//! - `dependencies` and `dev_dependencies` are dependencies in the `Compile`
//!   and `Dev` scopes. `dependency_overrides` pin a version for the whole
//!   resolution, so they are `Managed` entries, as a Maven
//!   `dependencyManagement` is, and do not add to the scope counts. Pub
//!   constraints (`^1.2.0`, `">=1.0.0 <2.0.0"`, `any`) are read with the pub
//!   dialect (npm's grammar with pub's caret: `^0.0.3` is below `0.1`), in
//!   `finish`.
//! - The source of a dependency decides what the Report says of it:
//!   - hosted, as a plain constraint or `hosted:` with no URL or a pub.dev one:
//!     the public package. A `hosted:` URL is a registry, reduced to a
//!     `RegistryKind`. A server that is not pub.dev holds no public package,
//!     so the dependency is `external`, its name is not looked up, and the
//!     registry is `custom`.
//!   - `git:` is `external`, its name is not looked up, and the repository is a
//!     `vcs` registry, as for a composer `vcs` repository.
//!   - `path:` is `local` and its name is not looked up. When the path points
//!     at a package in the scan, the name is declared in the scan. The
//!     repository is `local`, as for a composer `path` repository.
//!   - `sdk: flutter` names a package that ships with the SDK. It has no
//!     version and is public.
//!
//!   The version of a `git`, `path` and custom hosted dependency is a marker
//!   `Spec::parse` reads as `external` or `local`: the path and the URL stay
//!   out of the Report.
//! - A `pubspec.lock` beside the file is related to it; see `lock.rs`.
//!
//! The `dependencies` and `dev_dependencies` are also read as test evidence by
//! the tests extractor.

use crate::extract::{Dialect, FileInput, PackageSystem, RegistryKind};
use crate::extractors::yaml;
use crate::report::{BuildSystem, DependencyRole, Platform, RegistrySource, Scope};

use super::model::{marker, Project, RawDep, RawEngine, RawRepo, GIT, LOCAL};

/// Most dependencies read from one file.
const MAX_ENTRIES: usize = 20_000;

const SECTIONS: &[(&str, DependencyRole, Scope)] = &[
    ("dependencies", DependencyRole::Dependency, Scope::Compile),
    ("dev_dependencies", DependencyRole::Dependency, Scope::Dev),
    (
        "dependency_overrides",
        DependencyRole::Managed,
        Scope::Other,
    ),
];

/// One dependency as its lines declare it.
#[derive(Default)]
struct Declared {
    name: String,
    role: Option<(DependencyRole, Scope)>,
    constraint: String,
    sdk: bool,
    git: bool,
    path: bool,
    hosted: bool,
    url: String,
}

impl Declared {
    /// The dependency, and the repository its source names.
    fn finish(self) -> Option<(RawDep, Option<RawRepo>)> {
        let (role, scope) = self.role?;
        let repo = |kind| {
            Some(RawRepo {
                kind,
                source: RegistrySource::Project,
            })
        };
        let (version, repo) = if self.path {
            (Some(LOCAL.to_string()), repo(RegistryKind::Local))
        } else if self.git {
            (Some(GIT.to_string()), repo(RegistryKind::Vcs))
        } else if self.sdk {
            (None, None)
        } else if self.hosted && !self.url.is_empty() {
            match RegistryKind::from_url(&self.url) {
                RegistryKind::PubDev => (self.constraint_or_none(), repo(RegistryKind::PubDev)),
                kind => (Some(marker(kind).to_string()), repo(kind)),
            }
        } else {
            (self.constraint_or_none(), None)
        };
        let dep = RawDep {
            features: 0,
            system: PackageSystem::Pub,
            role,
            scope,
            group: None,
            name: self.name,
            version,
        };
        Some((dep, repo))
    }

    fn constraint_or_none(&self) -> Option<String> {
        (!self.constraint.is_empty()).then(|| self.constraint.clone())
    }
}

/// The dependencies of every section, in file order, with the repositories
/// their sources name.
fn dependencies(entries: &[yaml::Entry]) -> (Vec<RawDep>, Vec<RawRepo>) {
    let mut declared: Vec<Declared> = Vec::new();
    let mut open = false;
    for entry in entries {
        let Some(section) = entry.parents.first() else {
            // A top-level key ends the section the last dependency was in.
            open = false;
            continue;
        };
        let Some(&(_, role, scope)) = SECTIONS.iter().find(|(name, ..)| name == section) else {
            open = false;
            continue;
        };
        if entry.depth() == 1 && !entry.key.is_empty() {
            open = declared.len() < MAX_ENTRIES;
            if open {
                declared.push(Declared {
                    name: entry.key.clone(),
                    role: Some((role, scope)),
                    constraint: entry.value.clone(),
                    ..Declared::default()
                });
            }
            continue;
        }
        let Some(current) = declared.last_mut().filter(|_| open) else {
            continue;
        };
        if entry.parents.get(1) != Some(&current.name) {
            continue;
        }
        match (entry.depth(), entry.key.as_str()) {
            (2, "version") => current.constraint = entry.value.clone(),
            (2, "sdk") => current.sdk = true,
            (2, "git") => current.git = true,
            (2, "path") => current.path = true,
            (2, "hosted") => {
                current.hosted = true;
                current.url = entry.value.clone();
            }
            (3, "url") if entry.parents.get(2).is_some_and(|p| p == "hosted") => {
                current.url = entry.value.clone();
            }
            _ => {}
        }
    }
    let mut deps = Vec::new();
    let mut repos = Vec::new();
    for (dep, repo) in declared.into_iter().filter_map(Declared::finish) {
        deps.push(dep);
        repos.extend(repo);
    }
    (deps, repos)
}

/// A `pubspec.yaml`, or `None` when it names no package.
pub(super) fn manifest(file: &FileInput, text: &str) -> Option<Project> {
    let mut project = Project::new(BuildSystem::Pub);
    let entries = yaml::entries(text);
    for entry in &entries {
        match (entry.path.as_str(), entry.depth()) {
            ("name", 0) if !entry.value.is_empty() => project.artifact = Some(entry.value.clone()),
            ("version", 0) if !entry.value.is_empty() => {
                project.version = Some(entry.value.clone())
            }
            ("environment.sdk" | "environment.flutter", 1) if !entry.value.is_empty() => {
                project.engines.push(RawEngine {
                    platform: if entry.key == "sdk" {
                        Platform::Dart
                    } else {
                        Platform::Flutter
                    },
                    dialect: Dialect::Pub,
                    value: entry.value.clone(),
                });
            }
            _ => {}
        }
    }
    (project.deps, project.repos) = dependencies(&entries);
    project.locks.extend(file.resolve_relative("pubspec.lock"));
    project.artifact.is_some().then_some(project)
}
