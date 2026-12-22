//! Lockfiles: counted, and read for the exact package versions they pin.
//!
//! The count says how many packages a lockfile pins. The listed packages
//! carry a package URL, the resolved version and whether a manifest of the
//! scan declares them directly; no other field of the lockfile leaves this
//! module, and a resource name or integrity hash is never read. Bun's text
//! `bun.lock` is read as JSONC for npm packages, and a legacy NuGet
//! `packages.config` manifest contributes exact literal pins with kind
//! `packages_config` (not counted as a lockfile).

use std::collections::{BTreeMap, HashSet};

use serde_json::Value;

use crate::extract::{FileInput, PackageSystem, Version};
use crate::report::{Lockfile, LockfileKind};

/// One package a lockfile pins, before the privacy layer and version grammar.
#[derive(Debug, Clone)]
pub(super) struct RawLocked {
    pub system: PackageSystem,
    pub namespace: Option<String>,
    pub name: String,
    pub version: String,
    /// A path, git, workspace or other non-registry source: never named in
    /// clear unless the privacy level is `plain`.
    pub foreign: bool,
    /// Directness the lockfile states itself; `None` defers to the manifests
    /// of the scan.
    pub direct: Option<bool>,
}

/// A lockfile read once: the count and the packages it pins.
#[derive(Debug, Clone)]
pub(super) struct Parsed {
    pub kind: LockfileKind,
    pub packages: u64,
    pub locked: Vec<RawLocked>,
}

impl Parsed {
    pub(super) fn lockfile(&self) -> Lockfile {
        Lockfile {
            kind: self.kind,
            packages: self.packages,
        }
    }
}

pub(super) fn kind_of(file: &FileInput) -> Option<LockfileKind> {
    if file.in_dir("node_modules") {
        return None;
    }
    if file.has_name("package-lock.json") || file.has_name("npm-shrinkwrap.json") {
        Some(LockfileKind::Npm)
    } else if file.has_name("bun.lock") {
        Some(LockfileKind::Bun)
    } else if file.has_name("pnpm-lock.yaml") {
        Some(LockfileKind::Pnpm)
    } else if file.has_name("composer.lock") {
        Some(LockfileKind::Composer)
    } else if file.has_name("pubspec.lock") {
        Some(LockfileKind::Pub)
    } else if file.has_name("Cargo.lock") && !file.in_dir("target") {
        Some(LockfileKind::Cargo)
    } else if file.has_name("poetry.lock") {
        Some(LockfileKind::Poetry)
    } else if file.has_name("uv.lock") {
        Some(LockfileKind::Uv)
    } else if file.has_name("Pipfile.lock") {
        Some(LockfileKind::Pipenv)
    } else if file.has_name("Package.resolved") {
        Some(LockfileKind::SwiftPm)
    } else if file.has_name("yarn.lock") {
        // Told apart by the text, in `read`.
        Some(LockfileKind::YarnClassic)
    } else if file.has_name("gradle.lockfile") {
        Some(LockfileKind::GradleLock)
    } else if file.has_name("packages.lock.json") {
        Some(LockfileKind::NugetLock)
    } else {
        None
    }
}

/// The lockfile as the text says; `packages` is 0 when there is no text.
pub(super) fn read(kind: LockfileKind, text: Option<&str>) -> Parsed {
    let Some(text) = text else {
        return Parsed {
            kind,
            packages: 0,
            locked: Vec::new(),
        };
    };
    let (kind, packages, locked) = match kind {
        LockfileKind::Npm => (kind, npm(text), npm_locked(text)),
        LockfileKind::Bun => {
            let (count, pins) = bun_locked(text);
            (kind, count, pins)
        }
        LockfileKind::PackagesConfig => (kind, 0, Vec::new()),
        LockfileKind::Composer => (kind, composer(text), composer_locked(text)),
        LockfileKind::Cargo => (kind, cargo(text), cargo_locked(text)),
        LockfileKind::Pnpm => (kind, pnpm(text), pnpm_locked(text, "packages:")),
        LockfileKind::Pub => (kind, pnpm(text), pub_locked(text)),
        LockfileKind::Poetry => (kind, toml_packages(text), poetry_locked(text)),
        LockfileKind::Uv => (kind, toml_packages(text), uv_locked(text)),
        LockfileKind::Pipenv => (kind, pipenv(text), pipenv_locked(text)),
        LockfileKind::SwiftPm => (kind, swiftpm(text), swiftpm_locked(text)),
        LockfileKind::GradleLock => (kind, gradle(text), gradle_locked(text)),
        LockfileKind::NugetLock => (kind, nuget(text), nuget_locked(text)),
        LockfileKind::YarnClassic | LockfileKind::YarnBerry => {
            let berry = text.lines().any(|line| line.starts_with("__metadata:"));
            let kind = if berry {
                LockfileKind::YarnBerry
            } else {
                LockfileKind::YarnClassic
            };
            (kind, yarn(text), yarn_locked(text))
        }
    };
    Parsed {
        kind,
        packages,
        locked,
    }
}

fn nested(dependencies: &serde_json::Map<String, Value>, depth: usize) -> u64 {
    dependencies
        .values()
        .map(|entry| {
            1 + match (depth < MAX_DEPTH, entry.get("dependencies")) {
                (true, Some(Value::Object(inner))) => nested(inner, depth + 1),
                _ => 0,
            }
        })
        .sum()
}

const MAX_DEPTH: usize = 16;

fn npm(text: &str) -> u64 {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return 0;
    };
    if let Some(Value::Object(packages)) = root.get("packages") {
        // The empty key is the root project itself.
        return packages.keys().filter(|key| !key.is_empty()).count() as u64;
    }
    match root.get("dependencies") {
        Some(Value::Object(dependencies)) => nested(dependencies, 0),
        _ => 0,
    }
}

fn composer(text: &str) -> u64 {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return 0;
    };
    ["packages", "packages-dev"]
        .iter()
        .filter_map(|key| root.get(*key).and_then(Value::as_array))
        .map(|list| list.len() as u64)
        .sum()
}

/// Yarn 1 and Yarn 2+: an entry is an unindented line that ends with `:`.
fn yarn(text: &str) -> u64 {
    text.lines()
        .filter(|line| {
            !line.starts_with([' ', '\t', '#'])
                && line.trim_end().ends_with(':')
                && !line.starts_with("__metadata:")
        })
        .count() as u64
}

/// `Cargo.lock`: the `[[package]]` tables that name a `source`. A crate of the
/// workspace itself has none, and is not a package the build pins.
fn cargo(text: &str) -> u64 {
    let (mut count, mut in_package) = (0, false);
    for line in text.lines() {
        let line = line.trim_end();
        if line == "[[package]]" {
            in_package = true;
        } else if line.starts_with('[') {
            in_package = false;
        } else if in_package && line.starts_with("source = ") {
            count += 1;
            in_package = false;
        }
    }
    count
}

/// `poetry.lock` and `uv.lock`: one `[[package]]` table per pinned package.
fn toml_packages(text: &str) -> u64 {
    text.lines()
        .filter(|line| line.trim_end() == "[[package]]")
        .count() as u64
}

/// `Package.resolved`: the pins of version 2 and 3, or of the `object` of
/// version 1.
fn swiftpm(text: &str) -> u64 {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return 0;
    };
    let pins = root
        .get("pins")
        .or_else(|| root.get("object").and_then(|o| o.get("pins")));
    pins.and_then(Value::as_array).map_or(0, |p| p.len() as u64)
}

/// `Pipfile.lock`: the entries of `default` and `develop`.
fn pipenv(text: &str) -> u64 {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return 0;
    };
    ["default", "develop"]
        .iter()
        .filter_map(|section| root.get(*section)?.as_object())
        .map(|packages| packages.len() as u64)
        .sum()
}

/// `gradle.lockfile`: one `group:artifact:version=configurations` line per
/// pinned module. Comment lines and the `empty=` line do not count.
fn gradle(text: &str) -> u64 {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#') && gradle_entry(line).is_some())
        .count() as u64
}

fn gradle_entry(line: &str) -> Option<(&str, &str, &str)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (coords, _) = line.split_once('=')?;
    let mut parts = coords.split(':');
    let group = parts.next()?;
    let artifact = parts.next()?;
    let version = parts.next()?;
    if parts.next().is_some() || group.is_empty() || artifact.is_empty() || version.is_empty() {
        return None;
    }
    Some((group, artifact, version))
}

/// `packages.lock.json`: every resolved entry of every target framework.
fn nuget(text: &str) -> u64 {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return 0;
    };
    let Some(Value::Object(frameworks)) = root.get("dependencies") else {
        return 0;
    };
    frameworks
        .values()
        .filter_map(Value::as_object)
        .map(|packages| packages.len() as u64)
        .sum()
}

/// `pnpm-lock.yaml` and `pubspec.lock`: each key two spaces in, under the top-level `packages:`.
fn pnpm(text: &str) -> u64 {
    count_two_space_keys(text, "packages:")
}

fn count_two_space_keys(text: &str, header: &str) -> u64 {
    let mut in_packages = false;
    let mut count = 0;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            in_packages = line.trim_end() == header;
            continue;
        }
        if in_packages
            && line.starts_with("  ")
            && !line.starts_with("   ")
            && line.trim_end().ends_with(':')
        {
            count += 1;
        }
    }
    count
}

fn toml_version(value: Option<&toml::Value>) -> Option<String> {
    value
        .and_then(toml::Value::as_str)
        .map(|v| v.trim().to_string())
}

fn pypi_name(name: &str) -> String {
    super::python::normalize(name)
}

fn split_npm(full: &str) -> (Option<String>, String) {
    let full = full.trim();
    if let Some(rest) = full.strip_prefix('@') {
        if let Some((scope, name)) = rest.split_once('/') {
            if !scope.is_empty() && !name.is_empty() {
                return (Some(format!("@{scope}")), name.to_string());
            }
        }
    }
    (None, full.to_string())
}

fn npm_locked(text: &str) -> Vec<RawLocked> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(Value::Object(packages)) = root.get("packages") {
        for (key, entry) in packages {
            if key.is_empty() {
                continue;
            }
            let Some(version) = entry.get("version").and_then(Value::as_str) else {
                continue;
            };
            let name = key.rsplit("node_modules/").next().unwrap_or(key);
            if name.is_empty() {
                continue;
            }
            let (namespace, bare) = split_npm(name);
            let link = entry.get("link").and_then(Value::as_bool) == Some(true);
            let resolved = entry.get("resolved").and_then(Value::as_str);
            let foreign = link
                || resolved.is_some_and(|r| r.starts_with("file:") || r.starts_with("link:"))
                || resolved.is_none();
            out.push(RawLocked {
                system: PackageSystem::Npm,
                namespace,
                name: bare,
                version: version.to_string(),
                foreign,
                direct: None,
            });
        }
    } else if let Some(Value::Object(dependencies)) = root.get("dependencies") {
        npm_v1(dependencies, &mut out, 0);
    }
    out
}

fn npm_v1(deps: &serde_json::Map<String, Value>, out: &mut Vec<RawLocked>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for (name, entry) in deps {
        let Some(version) = entry.get("version").and_then(Value::as_str) else {
            continue;
        };
        let (namespace, bare) = split_npm(name);
        let foreign = entry
            .get("resolved")
            .and_then(Value::as_str)
            .is_some_and(|r| {
                r.starts_with("file:") || r.starts_with("git+") || r.starts_with("link:")
            });
        out.push(RawLocked {
            system: PackageSystem::Npm,
            namespace,
            name: bare,
            version: version.to_string(),
            foreign,
            direct: None,
        });
        if let Some(Value::Object(inner)) = entry.get("dependencies") {
            npm_v1(inner, out, depth + 1);
        }
    }
}

/// `bun.lock` is JSONC: comments and trailing commas are allowed.
fn strip_jsonc(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut without_comments = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            without_comments.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            without_comments.push(b);
            i += 1;
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            without_comments.push(b' ');
        } else {
            without_comments.push(b);
            i += 1;
        }
    }
    let mut out = Vec::with_capacity(without_comments.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;
    while i < without_comments.len() {
        let b = without_comments[i];
        if in_string {
            out.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            out.push(b);
            i += 1;
            continue;
        }
        if b == b',' {
            let mut j = i + 1;
            while j < without_comments.len() && without_comments[j].is_ascii_whitespace() {
                j += 1;
            }
            if without_comments
                .get(j)
                .is_some_and(|&next| next == b'}' || next == b']')
            {
                i += 1;
                continue;
            }
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

fn parse_bun_json(text: &str) -> Option<serde_json::Map<String, Value>> {
    let stripped = strip_jsonc(text.trim_start_matches('\u{feff}'));
    let Value::Object(root) = serde_json::from_str(&stripped).ok()? else {
        return None;
    };
    Some(root)
}

fn bun_direct_names(root: &serde_json::Map<String, Value>) -> Option<HashSet<String>> {
    let Value::Object(workspaces) = root.get("workspaces")? else {
        return None;
    };
    let mut names = HashSet::new();
    for workspace in workspaces.values().filter_map(Value::as_object) {
        for section in [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
        ] {
            if let Some(deps) = workspace.get(section).and_then(Value::as_object) {
                names.extend(deps.keys().cloned());
            }
        }
    }
    Some(names)
}

/// `name@version` or `@scope/name@version` from the first element of a Bun
/// package entry. An alias or a malformed identity is left out.
fn split_bun_package(identity: &str) -> Option<(String, String)> {
    let identity = identity.trim();
    let at = identity.rfind('@')?;
    if at == 0 {
        return None;
    }
    let name = &identity[..at];
    let version = &identity[at + 1..];
    if name.is_empty() || version.is_empty() {
        return None;
    }
    if name.starts_with('@') {
        let (scope, bare) = name.split_once('/')?;
        if scope.len() < 2 || bare.is_empty() || bare.contains('@') {
            return None;
        }
    } else if name.contains('@') {
        return None;
    }
    Some((name.to_string(), version.to_string()))
}

fn bun_foreign(version: &str, registry: &str) -> bool {
    let protocol = |text: &str, list: &[&str]| list.iter().any(|p| text.starts_with(p));
    protocol(version, &["file:", "link:", "workspace:", "portal:"])
        || protocol(version, &["git+", "github:", "git:", "http:", "https:"])
        || protocol(registry, &["file:", "link:", "workspace:", "portal:"])
}

fn bun_locked(text: &str) -> (u64, Vec<RawLocked>) {
    let Some(root) = parse_bun_json(text) else {
        return (0, Vec::new());
    };
    let direct_names = bun_direct_names(&root);
    let Some(Value::Object(packages)) = root.get("packages") else {
        return (0, Vec::new());
    };
    let mut out = Vec::new();
    for (key, entry) in packages {
        let Some(fields) = entry.as_array() else {
            continue;
        };
        let Some(identity) = fields.first().and_then(Value::as_str) else {
            continue;
        };
        let Some((full, version)) = split_bun_package(identity) else {
            continue;
        };
        let registry = fields.get(1).and_then(Value::as_str).unwrap_or("");
        let foreign = bun_foreign(&version, registry);
        let direct = direct_names
            .as_ref()
            .map(|names| names.contains(&full) && key.as_str() == full);
        let (namespace, name) = split_npm(&full);
        out.push(RawLocked {
            system: PackageSystem::Npm,
            namespace,
            name,
            version,
            foreign,
            direct,
        });
    }
    (packages.len() as u64, out)
}

/// Exact literal versions a legacy `packages.config` declares. The file is a
/// manifest, not a lockfile; its pins keep a distinct kind in the report.
pub(super) fn packages_config_locked(project: &super::model::Project) -> Vec<RawLocked> {
    project
        .deps
        .iter()
        .filter_map(|dep| {
            let version = dep.version.as_deref()?;
            Version::parse(version)?;
            Some(RawLocked {
                system: PackageSystem::Nuget,
                namespace: None,
                name: dep.name.clone(),
                version: version.to_string(),
                foreign: false,
                direct: Some(true),
            })
        })
        .collect()
}

fn composer_locked(text: &str) -> Vec<RawLocked> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for section in ["packages", "packages-dev"] {
        let Some(list) = root.get(section).and_then(Value::as_array) else {
            continue;
        };
        for package in list {
            let (Some(full), Some(version)) = (
                package.get("name").and_then(Value::as_str),
                package.get("version").and_then(Value::as_str),
            ) else {
                continue;
            };
            let (namespace, name) = match full.split_once('/') {
                Some((vendor, name)) => (Some(vendor.to_string()), name.to_string()),
                None => (None, full.to_string()),
            };
            out.push(RawLocked {
                system: PackageSystem::Packagist,
                namespace,
                name,
                version: version.trim_start_matches(['v', 'V']).to_string(),
                foreign: false,
                direct: None,
            });
        }
    }
    out
}

fn cargo_locked(text: &str) -> Vec<RawLocked> {
    let Ok(root) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    let Some(packages) = root.get("package").and_then(toml::Value::as_array) else {
        return Vec::new();
    };
    packages
        .iter()
        .filter_map(|package| {
            let name = package.get("name")?.as_str()?.to_string();
            let version = toml_version(package.get("version"))?;
            let source = package.get("source").and_then(toml::Value::as_str);
            let foreign =
                !source.is_some_and(|s| s.starts_with("registry+") || s.starts_with("sparse+"));
            Some(RawLocked {
                system: PackageSystem::Cargo,
                namespace: None,
                name,
                version,
                foreign,
                direct: None,
            })
        })
        .collect()
}

fn poetry_locked(text: &str) -> Vec<RawLocked> {
    let Ok(root) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    let Some(packages) = root.get("package").and_then(toml::Value::as_array) else {
        return Vec::new();
    };
    packages
        .iter()
        .filter_map(|package| {
            let name = pypi_name(package.get("name")?.as_str()?);
            let version = toml_version(package.get("version"))?;
            let foreign = package
                .get("source")
                .and_then(toml::Value::as_table)
                .is_some_and(|s| {
                    let kind = s.get("type").and_then(toml::Value::as_str).unwrap_or("");
                    let url = s.get("url").and_then(toml::Value::as_str).unwrap_or("");
                    matches!(kind, "git" | "directory" | "file" | "url")
                        || (kind == "legacy" && !url.is_empty() && !url.contains("pypi.org"))
                });
            Some(RawLocked {
                system: PackageSystem::Pypi,
                namespace: None,
                name,
                version,
                foreign,
                direct: None,
            })
        })
        .collect()
}

fn uv_locked(text: &str) -> Vec<RawLocked> {
    let Ok(root) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    let Some(packages) = root.get("package").and_then(toml::Value::as_array) else {
        return Vec::new();
    };
    packages
        .iter()
        .filter_map(|package| {
            let name = pypi_name(package.get("name")?.as_str()?);
            let version = toml_version(package.get("version"))?;
            let foreign = match package.get("source") {
                Some(toml::Value::Table(source)) => {
                    if let Some(registry) = source.get("registry").and_then(toml::Value::as_str) {
                        !registry.contains("pypi.org")
                    } else {
                        source.keys().any(|key| {
                            matches!(
                                key.as_str(),
                                "editable" | "virtual" | "directory" | "path" | "git" | "url"
                            )
                        })
                    }
                }
                Some(toml::Value::String(text)) => !text.contains("pypi.org"),
                _ => false,
            };
            Some(RawLocked {
                system: PackageSystem::Pypi,
                namespace: None,
                name,
                version,
                foreign,
                direct: None,
            })
        })
        .collect()
}

fn pipenv_locked(text: &str) -> Vec<RawLocked> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for section in ["default", "develop"] {
        let Some(Value::Object(packages)) = root.get(section) else {
            continue;
        };
        for (name, entry) in packages {
            let raw_version = match entry {
                Value::String(version) => Some(version.as_str()),
                Value::Object(spec) => spec.get("version").and_then(Value::as_str),
                _ => None,
            };
            let Some(version) = raw_version else {
                continue;
            };
            let version = version.trim_start_matches('=');
            if version.is_empty() {
                continue;
            }
            let foreign = entry.as_object().is_some_and(|spec| {
                ["path", "git", "file"]
                    .iter()
                    .any(|key| spec.contains_key(*key))
            });
            out.push(RawLocked {
                system: PackageSystem::Pypi,
                namespace: None,
                name: pypi_name(name),
                version: version.to_string(),
                foreign,
                direct: None,
            });
        }
    }
    out
}

fn swift_locked(text: &str) -> Vec<RawLocked> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(pins) = root
        .get("pins")
        .or_else(|| root.get("object").and_then(|o| o.get("pins")))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for pin in pins {
        let Some(version) = pin
            .get("state")
            .and_then(|state| state.get("version"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let location = pin
            .get("location")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let location = location.trim_end_matches(".git");
        let name = if let Some(rest) = location.split("github.com/").nth(1) {
            let parts: Vec<&str> = rest.trim_matches('/').split('/').collect();
            if parts.len() >= 2 {
                format!("{}/{}", parts[0], parts[1])
            } else {
                rest.trim_matches('/').to_string()
            }
        } else {
            location
                .rsplit('/')
                .next()
                .unwrap_or("")
                .trim_matches('/')
                .to_string()
        };
        if name.is_empty() {
            continue;
        }
        let foreign = location.starts_with("file:") || location.starts_with(".");
        out.push(RawLocked {
            system: PackageSystem::SwiftPm,
            namespace: None,
            name,
            version: version.trim_start_matches(['v', 'V']).to_string(),
            foreign,
            direct: None,
        });
    }
    out
}

fn swiftpm_locked(text: &str) -> Vec<RawLocked> {
    swift_locked(text)
}

fn gradle_locked(text: &str) -> Vec<RawLocked> {
    text.lines()
        .filter_map(|line| {
            let (group, artifact, version) = gradle_entry(line)?;
            Some(RawLocked {
                system: PackageSystem::Maven,
                namespace: Some(group.to_string()),
                name: artifact.to_string(),
                version: version.to_string(),
                foreign: false,
                direct: None,
            })
        })
        .collect()
}

fn nuget_locked(text: &str) -> Vec<RawLocked> {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(Value::Object(frameworks)) = root.get("dependencies") else {
        return Vec::new();
    };
    // One entry per (name, version), direct if any framework declares it direct.
    let mut by_key: BTreeMap<(String, String), RawLocked> = BTreeMap::new();
    for packages in frameworks.values().filter_map(Value::as_object) {
        for (name, entry) in packages {
            let Some(version) = entry.get("resolved").and_then(Value::as_str) else {
                continue;
            };
            let kind = entry.get("type").and_then(Value::as_str).unwrap_or("");
            let direct = kind == "Direct";
            let key = (name.to_ascii_lowercase(), version.to_string());
            let foreign = kind == "Project";
            let slot = by_key.entry(key).or_insert_with(|| RawLocked {
                system: PackageSystem::Nuget,
                namespace: None,
                name: name.clone(),
                version: version.to_string(),
                foreign,
                direct: Some(direct),
            });
            if direct {
                slot.direct = Some(true);
            }
        }
    }
    by_key.into_values().collect()
}

/// One entry of a Yarn 1 or Berry lockfile: header line, body lines.
struct YarnBlock<'a> {
    header: &'a str,
    body: &'a str,
}

fn yarn_blocks(text: &str) -> Vec<YarnBlock<'_>> {
    let mut blocks = Vec::new();
    let mut start: Option<(usize, &str)> = None;
    let mut offset = 0;
    for line in text.lines() {
        let header = !line.starts_with([' ', '\t', '#'])
            && line.trim_end().ends_with(':')
            && !line.starts_with("__metadata:");
        if header {
            if let Some((at, head)) = start.take() {
                blocks.push(YarnBlock {
                    header: head,
                    body: &text[at..offset],
                });
            }
            start = Some((offset, line));
        }
        offset += line.len() + 1;
    }
    if let Some((at, head)) = start {
        let end = offset.min(text.len());
        blocks.push(YarnBlock {
            header: head,
            body: &text[at..end],
        });
    }
    blocks
}

fn yarn_locked(text: &str) -> Vec<RawLocked> {
    let berry = text.lines().any(|line| line.starts_with("__metadata:"));
    let mut out = Vec::new();
    for block in yarn_blocks(text) {
        let header = block.header.trim().trim_end_matches(':').trim_matches('"');
        let first = header.split(',').next().unwrap_or("").trim();
        let Some(at) = first.rfind('@') else {
            continue;
        };
        if at == 0 {
            continue;
        }
        let name = &first[..at];
        if name.is_empty() {
            continue;
        }
        let version = block.body.lines().find_map(|line| {
            let line = line.trim();
            let rest = if berry {
                line.strip_prefix("version:")?
            } else {
                line.strip_prefix("version ")?
            };
            Some(rest.trim().trim_matches('"').to_string())
        });
        let Some(version) = version else {
            continue;
        };
        let foreign = header.contains("@workspace:")
            || block.body.lines().any(|line| {
                let line = line.trim();
                (line.starts_with("resolved ") || line.starts_with("resolution:"))
                    && (line.contains("file:")
                        || line.contains("portal:")
                        || line.contains("link:"))
            });
        let (namespace, bare) = split_npm(name);
        out.push(RawLocked {
            system: PackageSystem::Npm,
            namespace,
            name: bare,
            version,
            foreign,
            direct: None,
        });
    }
    out
}

fn parse_pnpm_key(raw: &str) -> Option<(Option<String>, String, String)> {
    let mut key = raw
        .trim()
        .trim_end_matches(':')
        .trim_matches('\'')
        .trim_matches('"');
    if let Some(at) = key.find('(') {
        key = &key[..at];
    }
    let key = key.strip_prefix('/').unwrap_or(key);
    if let Some(at) = key.rfind('@') {
        if at > 0 {
            let version = &key[at + 1..];
            if version.starts_with(|c: char| c.is_ascii_digit()) {
                let (namespace, name) = split_npm(&key[..at]);
                return Some((namespace, name, version.to_string()));
            }
        }
    }
    let (name, version) = key.rsplit_once('/')?;
    if !version.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let name = name.strip_prefix('/').unwrap_or(name);
    let (namespace, bare) = split_npm(name);
    Some((namespace, bare, version.to_string()))
}

fn pnpm_locked(text: &str, header: &str) -> Vec<RawLocked> {
    let mut out = Vec::new();
    let mut in_packages = false;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            in_packages = line.trim_end() == header;
            continue;
        }
        if !in_packages || !line.starts_with("  ") || line.starts_with("   ") {
            continue;
        }
        let trimmed = line.trim_end();
        if !trimmed.ends_with(':') {
            continue;
        }
        let key = trimmed.trim().trim_end_matches(':');
        let Some((namespace, name, version)) = parse_pnpm_key(key) else {
            continue;
        };
        let foreign = key.contains("file:") || key.contains("link:") || key.contains("workspace:");
        out.push(RawLocked {
            system: PackageSystem::Npm,
            namespace,
            name,
            version,
            foreign,
            direct: None,
        });
    }
    out
}

/// One package block of `pubspec.lock`: name, version, source, dependency.
type PubFields = (String, Option<String>, Option<String>, Option<String>);

/// `pubspec.lock`: each package block names its version, source, dependency
/// kind (direct or transitive) and hosted, path or git source.
fn pub_locked(text: &str) -> Vec<RawLocked> {
    let mut out = Vec::new();
    let mut current: Option<PubFields> = None;
    let flush = |current: &mut Option<PubFields>, out: &mut Vec<RawLocked>| {
        let Some((name, version, source, dependency)) = current.take() else {
            return;
        };
        let Some(version) = version else {
            return;
        };
        let foreign = source.as_deref().is_some_and(|source| source != "hosted");
        let direct = dependency.as_deref().map(|d| d.starts_with("direct"));
        out.push(RawLocked {
            system: PackageSystem::Pub,
            namespace: None,
            name,
            version,
            foreign,
            direct,
        });
    };
    let mut in_packages = false;
    for line in text.lines() {
        let trimmed = line.trim_end();
        if trimmed.trim().is_empty() || trimmed.trim_start().starts_with('#') {
            continue;
        }
        let indent = trimmed.len() - trimmed.trim_start().len();
        if indent == 0 {
            flush(&mut current, &mut out);
            in_packages = trimmed == "packages:";
            continue;
        }
        if !in_packages {
            continue;
        }
        if indent == 2 && trimmed.trim_end().ends_with(':') {
            flush(&mut current, &mut out);
            let name = trimmed.trim().trim_end_matches(':').to_string();
            current = Some((name, None, None, None));
        } else if indent == 4 {
            if let Some((_, version, source, dependency)) = &mut current {
                let field = trimmed.trim();
                if let Some(value) = field.strip_prefix("version:") {
                    *version = Some(value.trim().trim_matches(['"', '\'']).to_string());
                } else if let Some(value) = field.strip_prefix("source:") {
                    *source = Some(value.trim().trim_matches(['"', '\'']).to_string());
                } else if let Some(value) = field.strip_prefix("dependency:") {
                    *dependency = Some(value.trim().trim_matches(['"', '\'']).to_string());
                }
            }
        }
    }
    flush(&mut current, &mut out);
    out
}
