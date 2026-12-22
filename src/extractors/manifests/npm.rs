//! npm: `package.json`, `.npmrc`, `.yarnrc.yml` and `pnpm-workspace.yaml`.
//! Read as data, never run: no script, no install, no registry call.
//!
//! - Dependencies come from `dependencies`, `devDependencies`,
//!   `peerDependencies` and `optionalDependencies`. A version is kept as
//!   written in the partial and read by `Spec` in `finish`, so only numbers
//!   reach the Report.
//! - `engines` of Node and the package managers are constraints, read the same
//!   way. `packageManager` and `volta` are pinned versions: see `pins.rs`.
//! - `workspaces` (an array, or an object with `packages`) and
//!   `pnpm-workspace.yaml` list patterns that `FileInput::resolve_pattern`
//!   turns into the `package.json` files that exist: the children of the
//!   workspace root.
//! - `.npmrc` and `.yarnrc.yml` are read for registry URLs only, reduced to a
//!   `RegistryKind`, and for the scopes sent to another registry than npmjs.
//!   Auth tokens and everything else are dropped, and no scope is reported.

use serde_json::Value;

use crate::extract::{Dialect, FileInput, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, Platform, RegistrySource, Scope};

use super::model::{Links, Project, RawDep, RawEngine, RawRepo};
use super::pins;

/// Most dependencies read from one section, and workspace patterns followed.
const MAX_ENTRIES: usize = 20_000;
const MAX_PATTERNS: usize = 256;

const LOCKFILES: &[&str] = &[
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lock",
];

const SECTIONS: &[(&str, Scope)] = &[
    ("dependencies", Scope::Compile),
    ("devDependencies", Scope::Dev),
    ("peerDependencies", Scope::Peer),
    ("optionalDependencies", Scope::Optional),
];

pub(super) fn is_config(file: &FileInput) -> bool {
    file.has_name(".npmrc") || file.has_name(".yarnrc.yml")
}

/// `@scope/name` is `(Some("@scope"), "name")`.
pub(super) fn split_name(full: &str) -> (Option<String>, String) {
    match full.split_once('/') {
        Some((scope, name)) if scope.starts_with('@') && !name.is_empty() => {
            (Some(scope.to_string()), name.to_string())
        }
        _ => (None, full.to_string()),
    }
}

fn patterns(value: Option<&Value>) -> Vec<&str> {
    let list = match value {
        Some(Value::Array(list)) => Some(list),
        Some(Value::Object(map)) => map.get("packages").and_then(Value::as_array),
        _ => None,
    };
    list.into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(MAX_PATTERNS)
        .collect()
}

/// A `package.json`, or `None` when the text is not a JSON object.
pub(super) fn package(file: &FileInput, text: &str) -> Option<Project> {
    let json: Value = serde_json::from_str(text).ok()?;
    let object = json.as_object()?;
    let mut project = Project::new(BuildSystem::Npm);
    if let Some(name) = object.get("name").and_then(Value::as_str) {
        let (scope, name) = split_name(name);
        project.group = scope;
        project.artifact = Some(name);
    }
    for (section, scope) in SECTIONS {
        let Some(map) = object.get(*section).and_then(Value::as_object) else {
            continue;
        };
        for (name, version) in map.iter().take(MAX_ENTRIES) {
            let (group, name) = split_name(name);
            project.deps.push(RawDep {
                features: 0,
                system: PackageSystem::Npm,
                role: DependencyRole::Dependency,
                scope: *scope,
                group,
                name,
                version: version.as_str().map(str::to_string),
            });
        }
    }
    for (name, platform) in [
        ("node", Platform::Node),
        ("npm", Platform::Npm),
        ("pnpm", Platform::Pnpm),
        ("yarn", Platform::Yarn),
        ("bun", Platform::Bun),
    ] {
        let range = object.get("engines").and_then(|all| all.get(name));
        if let Some(value) = range.and_then(Value::as_str) {
            project.engines.push(RawEngine {
                platform,
                dialect: Dialect::Npm,
                value: value.to_string(),
            });
        }
    }
    project.pins = pins::of_package_json(object);
    if let Some(url) = object
        .get("publishConfig")
        .and_then(Value::as_object)
        .and_then(|config| config.get("registry"))
        .and_then(Value::as_str)
    {
        project.repos.push(RawRepo {
            kind: RegistryKind::from_url(url),
            source: RegistrySource::Project,
        });
    }
    let own = file.key();
    for pattern in patterns(object.get("workspaces")) {
        for key in file.resolve_pattern(pattern, "package.json") {
            if key != own && !project.children.contains(&key) {
                project.children.push(key);
            }
        }
    }
    for name in LOCKFILES {
        project.locks.extend(file.resolve_relative(name));
    }
    Some(project)
}

/// The registry URLs of an `.npmrc` (`registry=`, `@scope:registry=`) or a
/// `.yarnrc.yml` (`npmRegistryServer:`, `npmRegistries:` keys and
/// `npmScopes.*.npmRegistryServer`), as kinds.
pub(super) fn config(file: &FileInput, text: &str) -> Links {
    let yarn = file.has_name(".yarnrc.yml");
    let mut repos = Vec::new();
    let mut scopes = Vec::new();
    // The `npmScopes:` entry the lines below belong to.
    let mut yarn_scope = None;
    for line in text.lines().take(10_000) {
        let indent = line.len() - line.trim_start().len();
        let line = line.trim();
        if line.starts_with(['#', ';']) || line.is_empty() {
            continue;
        }
        let (scope, url) = if yarn {
            match (indent, line.strip_suffix(':')) {
                (0, _) => yarn_scope = None,
                (1..=2, Some(name)) => yarn_scope = Some(format!("@{}", unquote(name))),
                _ => {}
            }
            (yarn_scope.clone(), yarn_registry(line))
        } else {
            let scope = line.split_once(":registry").map(|(s, _)| s.to_string());
            (scope, npmrc_registry(line))
        };
        if let Some(url) = url {
            let kind = RegistryKind::from_url(&url);
            repos.push(RawRepo {
                kind,
                source: RegistrySource::Settings,
            });
            if kind != RegistryKind::Npmjs {
                scopes.extend(scope);
            }
        }
    }
    Links {
        system: BuildSystem::NpmConfig,
        repos,
        root: file.resolve_relative("package.json"),
        children: Vec::new(),
        scopes,
        runtimes: Vec::new(),
    }
}

fn unquote(value: &str) -> &str {
    value.trim().trim_matches(['"', '\''])
}

fn npmrc_registry(line: &str) -> Option<String> {
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    // `registry=...` and `@acme:registry=...`; `//host/:_authToken=` is not one.
    if key == "registry" || (key.starts_with('@') && key.ends_with(":registry")) {
        let value = unquote(value);
        (!value.is_empty()).then(|| value.to_string())
    } else {
        None
    }
}

fn yarn_registry(line: &str) -> Option<String> {
    let line = line.trim_start_matches("- ");
    if let Some(value) = line.strip_prefix("npmRegistryServer:") {
        let value = unquote(value);
        return (!value.is_empty()).then(|| value.to_string());
    }
    // `"https://registry.example.com":` under `npmRegistries:` is a URL key.
    let key = line.strip_suffix(':')?;
    let key = unquote(key);
    key.contains("://").then(|| key.to_string())
}

/// `pnpm-workspace.yaml`: the `packages:` list. A negated pattern is ignored
/// by `resolve_pattern`. The root is the `package.json` beside the file.
pub(super) fn pnpm_workspace(file: &FileInput, text: &str) -> Links {
    let mut children = Vec::new();
    let mut in_packages = false;
    let mut seen = 0;
    for line in text.lines().take(10_000) {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with([' ', '\t', '-']) {
            in_packages = line.trim_end().trim_end_matches(':') == "packages"
                && line.trim_end().ends_with(':');
            continue;
        }
        if !in_packages {
            continue;
        }
        let Some(item) = line.trim_start().strip_prefix('-') else {
            continue;
        };
        seen += 1;
        if seen > MAX_PATTERNS {
            break;
        }
        let pattern = unquote(item.split(" #").next().unwrap_or(""));
        for key in file.resolve_pattern(pattern, "package.json") {
            if !children.contains(&key) {
                children.push(key);
            }
        }
    }
    Links {
        system: BuildSystem::NpmConfig,
        repos: Vec::new(),
        root: file.resolve_relative("package.json"),
        children,
        scopes: Vec::new(),
        runtimes: Vec::new(),
    }
}
