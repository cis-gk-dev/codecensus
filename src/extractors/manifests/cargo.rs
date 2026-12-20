//! Rust: `Cargo.toml`, read as data and never run: no `cargo metadata`, no
//! build script, no network.
//!
//! - `package.name` and `package.version` are the project's own. A manifest
//!   with a `[workspace]` and no `[package]` (a virtual workspace) is a
//!   project with no name.
//! - `package.edition` is a `Source` runtime target of the Rust platform
//!   (`2021`), and `package.rust-version` is an engine constraint on the
//!   toolchain (`>=1.70`), read with the Cargo dialect. In a virtual
//!   workspace the values come from `[workspace.package]`. A member that
//!   inherits them (`edition.workspace = true`) states none of its own.
//! - `[dependencies]`, `[dev-dependencies]` and `[build-dependencies]`, at the
//!   top and under `[target.<cfg>.*]`, are dependencies in the `Compile`,
//!   `Dev` and `Other` scopes (an `optional = true` one is `Optional`).
//!   `[workspace.dependencies]` is `Managed`: a member's `name.workspace =
//!   true` takes its version from there. A renamed dependency (`package =
//!   "real"`) is the crate it renames. Version requirements (`1.2`, `^1.2`,
//!   `=1.2.3`, `>=1, <2`) are read in `finish` with the Cargo dialect: a bare
//!   version is a caret requirement. The number of `features` a dependency
//!   enables is kept, never their names.
//! - The source of a dependency decides what the Report says of it:
//!   - crates.io (no `path`, `git` or `registry`): the public crate.
//!   - `path`: `local`, and its name is not looked up. When the path points at
//!     a crate in the scan, the name is declared in the scan. The repository
//!     is `local`.
//!   - `git`: `external`, and its name is not looked up. The repository is a
//!     `vcs` registry.
//!   - `registry = "name"`: the index URL of `[registries.name]` in the same
//!     file, reduced to a `RegistryKind`. A registry that is not crates.io
//!     holds no public crate, so the dependency is `external`. A registry the
//!     file does not define (it lives in `.cargo/config.toml`, which is not
//!     read) is `custom`.
//! - `workspace.members` patterns resolve to the `Cargo.toml` files that exist,
//!   the children of the workspace root, less `workspace.exclude`.
//! - A `Cargo.lock` beside the file is related to it; see `lock.rs`.
//!
//! The same dependencies are read as test evidence by the tests extractor.

use toml::{Table, Value};

use crate::extract::{Dialect, FileInput, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, Platform, RegistrySource, Scope};

use super::model::{Project, RawDep, RawEngine, RawRepo};

/// Most dependencies and workspace patterns read from one file.
const MAX_ENTRIES: usize = 20_000;
const MAX_PATTERNS: usize = 256;

/// Versions `Spec::parse` reads as a local and as an external source.
const LOCAL: &str = "file:";
const EXTERNAL: &str = "git+https:";

const SECTIONS: &[(&str, Scope)] = &[
    ("dependencies", Scope::Compile),
    ("dev-dependencies", Scope::Dev),
    ("build-dependencies", Scope::Other),
    // The pre-1.0 spellings Cargo still reads.
    ("dev_dependencies", Scope::Dev),
    ("build_dependencies", Scope::Other),
];

fn table<'a>(parent: &'a Table, key: &str) -> Option<&'a Table> {
    parent.get(key).and_then(Value::as_table)
}

/// The text of a string value, or of `workspace = true` inheriting from
/// `inherited`.
fn string_or_inherited<'a>(
    value: Option<&'a Value>,
    inherited: Option<&'a Value>,
) -> Option<&'a str> {
    match value? {
        Value::String(text) => Some(text),
        Value::Table(table) if table.get("workspace").and_then(Value::as_bool) == Some(true) => {
            inherited.and_then(Value::as_str)
        }
        _ => None,
    }
}

/// Where a registry name points, by the `[registries]` table of the file.
fn registry_kind(registries: Option<&Table>, name: &str) -> RegistryKind {
    let index = registries
        .and_then(|r| table(r, name))
        .and_then(|r| r.get("index"))
        .and_then(Value::as_str);
    match index {
        Some(url) => RegistryKind::from_url(url),
        None if name == "crates-io" => RegistryKind::CratesIo,
        None => RegistryKind::Custom,
    }
}

/// One dependency entry, and the repository its source names.
fn dependency(
    name: &str,
    spec: &Value,
    role: DependencyRole,
    scope: Scope,
    registries: Option<&Table>,
) -> (RawDep, Option<RawRepo>) {
    let repo = |kind| {
        Some(RawRepo {
            kind,
            source: RegistrySource::Project,
        })
    };
    let mut real_name = name;
    let mut version = None;
    let mut features = 0;
    let mut scope = scope;
    let mut source = (None, None);
    if let Value::String(requirement) = spec {
        version = Some(requirement.clone());
    } else if let Value::Table(spec) = spec {
        real_name = spec.get("package").and_then(Value::as_str).unwrap_or(name);
        version = spec
            .get("version")
            .and_then(Value::as_str)
            .map(str::to_string);
        features = spec
            .get("features")
            .and_then(Value::as_array)
            .map_or(0, |list| list.len() as u64);
        if spec.get("optional").and_then(Value::as_bool) == Some(true)
            && role == DependencyRole::Dependency
            && scope == Scope::Compile
        {
            scope = Scope::Optional;
        }
        source = if spec.contains_key("path") {
            (Some(LOCAL.to_string()), repo(RegistryKind::Local))
        } else if spec.contains_key("git") {
            (Some(EXTERNAL.to_string()), repo(RegistryKind::Vcs))
        } else if let Some(registry) = spec.get("registry").and_then(Value::as_str) {
            match registry_kind(registries, registry) {
                RegistryKind::CratesIo => (None, repo(RegistryKind::CratesIo)),
                kind => (Some(EXTERNAL.to_string()), repo(kind)),
            }
        } else {
            (None, None)
        };
    }
    let (marker, repo) = source;
    let dep = RawDep {
        system: PackageSystem::Cargo,
        role,
        scope,
        group: None,
        name: real_name.to_string(),
        version: marker.or(version),
        features,
    };
    (dep, repo)
}

/// The dependencies of every section of `manifest` and of its
/// `[target.*]` tables, in key order, with the repositories their sources
/// name.
fn dependencies(manifest: &Table) -> (Vec<RawDep>, Vec<RawRepo>) {
    let registries = table(manifest, "registries");
    let mut deps = Vec::new();
    let mut repos = Vec::new();
    let mut add = |section: &Table, role, scope| {
        for (name, spec) in section.iter() {
            if deps.len() >= MAX_ENTRIES {
                return;
            }
            let (dep, repo) = dependency(name, spec, role, scope, registries);
            deps.push(dep);
            repos.extend(repo);
        }
    };
    for (key, scope) in SECTIONS {
        if let Some(section) = table(manifest, key) {
            add(section, DependencyRole::Dependency, *scope);
        }
    }
    if let Some(targets) = table(manifest, "target") {
        for target in targets.values().filter_map(Value::as_table) {
            for (key, scope) in SECTIONS {
                if let Some(section) = table(target, key) {
                    add(section, DependencyRole::Dependency, *scope);
                }
            }
        }
    }
    if let Some(section) = table(manifest, "workspace").and_then(|w| table(w, "dependencies")) {
        add(section, DependencyRole::Managed, Scope::Other);
    }
    (deps, repos)
}

/// The crate names a `Cargo.toml` depends on, in every section, for the
/// touchpoints extractor. Names only: no version or source is read.
pub(in crate::extractors) fn names(text: &str) -> Vec<String> {
    let Ok(manifest) = text.parse::<Table>() else {
        return Vec::new();
    };
    dependencies(&manifest)
        .0
        .into_iter()
        .map(|dep| dep.name)
        .collect()
}

fn patterns<'a>(workspace: &'a Table, key: &str) -> Vec<&'a str> {
    workspace
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(MAX_PATTERNS)
        .collect()
}

/// A `Cargo.toml`, or `None` when it has neither `[package]` nor
/// `[workspace]`.
pub(super) fn manifest(file: &FileInput, text: &str) -> Option<Project> {
    let manifest: Table = text.parse().ok()?;
    let package = table(&manifest, "package");
    let workspace = table(&manifest, "workspace");
    if package.is_none() && workspace.is_none() {
        return None;
    }
    let shared = workspace.and_then(|w| table(w, "package"));
    let mut project = Project::new(BuildSystem::Cargo);
    if let Some(package) = package {
        project.artifact = package
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string);
        project.version = string_or_inherited(
            package.get("version"),
            shared.and_then(|s| s.get("version")),
        )
        .map(str::to_string);
    }
    let own = |key: &str| {
        package
            .and_then(|p| p.get(key))
            .or_else(|| shared?.get(key))
    };
    if let Some(edition) = own("edition").and_then(Value::as_str) {
        project.editions.push(edition.to_string());
    }
    if let Some(version) = own("rust-version").and_then(Value::as_str) {
        project.engines.push(RawEngine {
            platform: Platform::Rust,
            dialect: Dialect::Cargo,
            value: format!(">={version}"),
        });
    }
    (project.deps, project.repos) = dependencies(&manifest);
    if let Some(workspace) = workspace {
        let key = file.key();
        let excluded: Vec<_> = patterns(workspace, "exclude")
            .into_iter()
            .flat_map(|p| file.resolve_pattern(p, "Cargo.toml"))
            .collect();
        for pattern in patterns(workspace, "members") {
            for child in file.resolve_pattern(pattern, "Cargo.toml") {
                if child != key && !excluded.contains(&child) && !project.children.contains(&child)
                {
                    project.children.push(child);
                }
            }
        }
    }
    project.locks.extend(file.resolve_relative("Cargo.lock"));
    Some(project)
}
