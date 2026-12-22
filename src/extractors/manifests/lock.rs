//! Lockfiles: counted, and read for the exact package versions they pin.
//!
//! The count says how many packages a lockfile pins. The listed packages
//! carry a package URL, the resolved version, whether a project declares them
//! directly, whether only development needs them, and the kind of source they
//! come from; no other field of the lockfile leaves this module, and a
//! resource name or integrity hash is never read. The JavaScript lockfiles are
//! in `lock_js.rs`. A legacy NuGet `packages.config` manifest contributes
//! exact literal pins with kind `packages_config` (not counted as a lockfile).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;

use super::lock_js;
use super::python::group_scope;
use crate::extract::{FileInput, PackageSystem, RegistryKind, Version};
use crate::report::{Lockfile, LockfileKind, OtherSource, Scope};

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
    /// Whether only development needs the package, when the lockfile says so.
    pub dev: Option<bool>,
    /// A source that is not the public registry, when the lockfile says so.
    pub source: Option<OtherSource>,
}

impl RawLocked {
    pub(super) fn new(system: PackageSystem, name: String, version: String) -> Self {
        Self {
            system,
            namespace: None,
            name,
            version,
            foreign: false,
            direct: None,
            dev: None,
            source: None,
        }
    }
}

/// Whether a lockfile could be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Read,
    /// Not valid JSON or TOML.
    Malformed,
    NotRead,
}

/// A lockfile read once: the count and the packages it pins.
#[derive(Debug, Clone)]
pub(super) struct Parsed {
    pub kind: LockfileKind,
    pub state: State,
    pub packages: u64,
    pub locked: Vec<RawLocked>,
    /// Yarn only: what the manifests are matched against.
    pub yarn: Option<lock_js::YarnGraph>,
}

/// The count and the packages of a well-formed lockfile, or `None`.
pub(super) type Contents = Option<(u64, Vec<RawLocked>)>;

/// For each package, whether only the `dev` roots reach it over `edges`.
/// `None` for a package no root reaches.
pub(super) fn dev_only(edges: &[Vec<usize>], prod: &[usize], dev: &[usize]) -> Vec<Option<bool>> {
    let mut found = vec![None; edges.len()];
    for (roots, only_dev) in [(prod, false), (dev, true)] {
        let mut queue = roots.to_vec();
        while let Some(at) = queue.pop() {
            if found[at].is_none() {
                found[at] = Some(only_dev);
                queue.extend(&edges[at]);
            }
        }
    }
    found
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
    } else if super::python::is_requirements_lock(&file.name_lowercase()) {
        Some(LockfileKind::RequirementsLock)
    } else {
        None
    }
}

/// The lockfile as the text says; nothing is known of a file without text.
pub(super) fn read(kind: LockfileKind, text: Option<&str>) -> Parsed {
    let mut parsed = Parsed {
        kind,
        state: State::NotRead,
        packages: 0,
        locked: Vec::new(),
        yarn: None,
    };
    let Some(text) = text else {
        return parsed;
    };
    let contents = match kind {
        LockfileKind::Npm => lock_js::npm(text),
        LockfileKind::Bun => lock_js::bun(text),
        LockfileKind::Pnpm => Some(lock_js::pnpm(text)),
        LockfileKind::YarnClassic | LockfileKind::YarnBerry => {
            let (kind, locked, graph) = lock_js::yarn(text);
            parsed.kind = kind;
            parsed.yarn = Some(graph);
            Some((locked.len() as u64, locked))
        }
        LockfileKind::PackagesConfig => None,
        LockfileKind::Composer => composer(text),
        LockfileKind::Cargo => cargo(text),
        LockfileKind::Pub => Some((lock_js::count_packages(text), pub_locked(text))),
        LockfileKind::Poetry => poetry(text),
        LockfileKind::Uv => uv(text),
        LockfileKind::Pipenv => pipenv(text),
        LockfileKind::SwiftPm => swiftpm(text),
        LockfileKind::GradleLock => {
            let locked = gradle(text);
            Some((locked.len() as u64, locked))
        }
        LockfileKind::NugetLock => nuget(text),
        LockfileKind::RequirementsLock => {
            let locked = super::python::requirements_locked(text);
            Some((locked.len() as u64, locked))
        }
    };
    parsed.state = State::Malformed;
    if let Some((packages, locked)) = contents {
        parsed.state = State::Read;
        parsed.packages = packages;
        parsed.locked = locked;
    }
    parsed
}

fn json(text: &str) -> Option<serde_json::Map<String, Value>> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn registry_source(url: &str, public: RegistryKind) -> Option<OtherSource> {
    (RegistryKind::from_url(url) != public).then_some(OtherSource::OtherRegistry)
}

/// `composer.lock`. A package from Packagist or another Composer registry
/// carries the `notification-url` of that registry; one from a `vcs` or `path`
/// repository carries none.
fn composer(text: &str) -> Contents {
    let root = json(text)?;
    let mut out = Vec::new();
    let mut count = 0;
    for (section, dev) in [("packages", false), ("packages-dev", true)] {
        for package in root
            .get(section)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            count += 1;
            let text = |path: &[&str]| {
                let mut at = package;
                for key in path {
                    at = at.get(*key)?;
                }
                at.as_str()
            };
            let Some(full) = text(&["name"]) else {
                continue;
            };
            let (namespace, name) = match full.split_once('/') {
                Some((vendor, name)) => (Some(vendor.to_string()), name),
                None => (None, full),
            };
            let source = if text(&["dist", "type"]) == Some("path") {
                Some(OtherSource::Local)
            } else if let Some(url) = text(&["notification-url"]) {
                registry_source(url, RegistryKind::Packagist)
            } else {
                match (text(&["source", "type"]), text(&["dist", "type"])) {
                    (Some(_), _) => Some(OtherSource::Git),
                    (None, Some(_)) => Some(OtherSource::Url),
                    (None, None) => None,
                }
            };
            let version = text(&["version"]).unwrap_or("");
            let version = version.trim_start_matches(['v', 'V']).to_string();
            out.push(RawLocked {
                namespace,
                dev: Some(dev),
                source,
                foreign: source.is_some_and(|source| source != OtherSource::OtherRegistry),
                ..RawLocked::new(PackageSystem::Packagist, name.to_string(), version)
            });
        }
    }
    Some((count, out))
}

/// The `[[package]]` tables of a TOML lockfile.
fn toml_packages(text: &str) -> Option<Vec<toml::Table>> {
    let mut root: toml::Table = text.parse().ok()?;
    Some(match root.remove("package") {
        Some(toml::Value::Array(list)) => list
            .into_iter()
            .filter_map(|package| match package {
                toml::Value::Table(table) => Some(table),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    })
}

fn text_of<'a>(table: &'a toml::Table, key: &str) -> &'a str {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or("")
        .trim()
}

/// Packages by name, to follow a lockfile's own dependency lists. What an
/// entry names is one node: a package by its place in the list, or past the
/// end of it a group, for the packages that share a name. Listing a group for
/// every entry that names it would be quadratic.
struct ByName<'a> {
    packages: usize,
    nodes: HashMap<(&'a str, Option<&'a str>), usize>,
    groups: Vec<Vec<usize>>,
}

impl<'a> ByName<'a> {
    fn new(packages: &'a [RawLocked]) -> Self {
        let mut index: HashMap<(&str, Option<&str>), Vec<usize>> = HashMap::new();
        for (at, package) in packages.iter().enumerate() {
            for version in [None, Some(package.version.as_str())] {
                index.entry((&package.name, version)).or_default().push(at);
            }
        }
        let mut groups = Vec::new();
        let nodes = index
            .into_iter()
            .map(|(name, members)| match members.as_slice() {
                [only] => (name, *only),
                _ => {
                    groups.push(members);
                    (name, packages.len() + groups.len() - 1)
                }
            })
            .collect();
        Self {
            packages: packages.len(),
            nodes,
            groups,
        }
    }

    /// The node of a dependency entry. A lockfile writes the version only
    /// where it holds several of the name; every one is meant when it does not.
    fn find(&self, name: &'a str, version: Option<&'a str>) -> Option<usize> {
        self.nodes.get(&(name, version)).copied()
    }

    /// The packages that nodes stand for, each once.
    fn packages(&self, nodes: &[usize]) -> BTreeSet<usize> {
        let nodes: BTreeSet<usize> = nodes.iter().copied().collect();
        nodes
            .into_iter()
            .flat_map(|node| match node.checked_sub(self.packages) {
                Some(group) => self.groups[group].clone(),
                None => vec![node],
            })
            .collect()
    }
}

/// `Cargo.lock`. A crate without a `source` is in the tree: it is not a
/// package the build pins, and what it depends on is direct.
fn cargo(text: &str) -> Contents {
    let packages = toml_packages(text)?;
    let mut out = Vec::new();
    for package in &packages {
        let source = text_of(package, "source");
        let registry = source.starts_with("registry+") || source.starts_with("sparse+");
        out.push(RawLocked {
            foreign: !registry,
            source: if source.is_empty() {
                Some(OtherSource::Local)
            } else if !registry {
                Some(OtherSource::Git)
            } else if source.contains("github.com/rust-lang/crates.io-index") {
                None
            } else {
                registry_source(
                    source.trim_start_matches("registry+"),
                    RegistryKind::CratesIo,
                )
            },
            ..RawLocked::new(
                PackageSystem::Cargo,
                text_of(package, "name").to_string(),
                text_of(package, "version").to_string(),
            )
        });
    }
    let by_name = ByName::new(&out);
    let mut direct = Vec::new();
    for package in packages.iter().filter(|p| !p.contains_key("source")) {
        let listed = package.get("dependencies").and_then(toml::Value::as_array);
        for entry in listed.into_iter().flatten().filter_map(toml::Value::as_str) {
            // `name`, `name 1.2.3` or `name 1.2.3 (source)`.
            let mut words = entry.split(' ');
            direct.extend(by_name.find(words.next().unwrap_or(""), words.next()));
        }
    }
    let direct = by_name.packages(&direct);
    mark_direct(&mut out, &direct);
    let pinned = packages.iter().filter(|p| p.contains_key("source")).count();
    Some((pinned as u64, out))
}

/// Marks what the projects in a lockfile list as direct and the rest as not.
/// Nothing is known when they list nothing.
fn mark_direct(packages: &mut [RawLocked], direct: &BTreeSet<usize>) {
    if direct.is_empty() {
        return;
    }
    for package in packages.iter_mut() {
        package.direct = Some(false);
    }
    for at in direct {
        packages[*at].direct = Some(true);
    }
}

fn poetry(text: &str) -> Contents {
    let packages = toml_packages(text)?;
    let locked: Vec<RawLocked> = packages
        .iter()
        .map(|package| {
            let source = package.get("source").and_then(toml::Value::as_table);
            let source = source.and_then(|source| match text_of(source, "type") {
                "git" => Some(OtherSource::Git),
                "url" => Some(OtherSource::Url),
                "directory" | "file" => Some(OtherSource::Local),
                "legacy" => registry_source(text_of(source, "url"), RegistryKind::Pypi),
                _ => None,
            });
            // `groups` since Poetry 2, `category` before 1.5.
            let groups = package.get("groups").and_then(toml::Value::as_array);
            let dev = match (groups, text_of(package, "category")) {
                (Some(groups), _) => Some(!groups.iter().any(|g| g.as_str() == Some("main"))),
                (None, "") => None,
                (None, category) => Some(category == "dev"),
            };
            RawLocked {
                foreign: source.is_some(),
                dev,
                source,
                ..RawLocked::new(
                    PackageSystem::Pypi,
                    pypi_name(text_of(package, "name")),
                    text_of(package, "version").to_string(),
                )
            }
        })
        .collect();
    Some((locked.len() as u64, locked))
}

/// `uv.lock`. A package with a path source is a project in the tree: what it
/// lists is direct, and only its `dev-dependencies` are for development.
fn uv(text: &str) -> Contents {
    let packages = toml_packages(text)?;
    let locked: Vec<RawLocked> = packages
        .iter()
        .map(|package| {
            let source = match package.get("source") {
                Some(toml::Value::Table(source)) => {
                    let has = |keys: &[&str]| keys.iter().any(|key| source.contains_key(*key));
                    if has(&["registry"]) {
                        registry_source(text_of(source, "registry"), RegistryKind::Pypi)
                    } else if has(&["editable", "virtual", "directory", "path"]) {
                        Some(OtherSource::Local)
                    } else if has(&["git"]) {
                        Some(OtherSource::Git)
                    } else {
                        has(&["url"]).then_some(OtherSource::Url)
                    }
                }
                _ => None,
            };
            RawLocked {
                foreign: source.is_some(),
                source,
                ..RawLocked::new(
                    PackageSystem::Pypi,
                    pypi_name(text_of(package, "name")),
                    text_of(package, "version").to_string(),
                )
            }
        })
        .collect();
    let by_name = ByName::new(&locked);
    let targets = |value: Option<&toml::Value>| -> Vec<usize> {
        // A list of dependencies, or a table of such lists by extra or group.
        let lists: Vec<&toml::Value> = match value {
            Some(toml::Value::Table(groups)) => groups.values().collect(),
            other => other.into_iter().collect(),
        };
        lists
            .into_iter()
            .filter_map(toml::Value::as_array)
            .flatten()
            .filter_map(toml::Value::as_table)
            .filter_map(|entry| {
                let version = entry.get("version").and_then(toml::Value::as_str);
                by_name.find(text_of(entry, "name"), version)
            })
            .collect()
    };
    let (mut prod, mut dev) = (Vec::new(), Vec::new());
    let mut edges = Vec::new();
    for (package, raw) in packages.iter().zip(&locked) {
        let mut needs = targets(package.get("dependencies"));
        let project = raw.source == Some(OtherSource::Local);
        let extras = package.get("optional-dependencies");
        for (extra, list) in extras.and_then(toml::Value::as_table).into_iter().flatten() {
            // The scope a `pyproject.toml` extra of that name has.
            let shipped = group_scope(extra, Scope::Optional) == Scope::Optional;
            if shipped || !project {
                needs.extend(targets(Some(list)));
            } else {
                dev.extend(targets(Some(list)));
            }
        }
        if project {
            prod.extend(&needs);
            dev.extend(targets(package.get("dev-dependencies")));
        }
        edges.push(needs);
    }
    edges.extend(by_name.groups.iter().cloned());
    let only_dev = dev_only(&edges, &prod, &dev);
    prod.extend(&dev);
    let direct = by_name.packages(&prod);
    let mut locked = locked;
    for (package, only_dev) in locked.iter_mut().zip(only_dev) {
        package.dev = only_dev;
    }
    mark_direct(&mut locked, &direct);
    Some((locked.len() as u64, locked))
}

fn pypi_name(name: &str) -> String {
    super::python::normalize(name)
}

/// `Pipfile.lock`: a package in both sections is needed outside development.
fn pipenv(text: &str) -> Contents {
    let root = json(text)?;
    let section = |name: &str| root.get(name).and_then(Value::as_object);
    let index_url = |name: &str| {
        let sources = root.get("_meta")?.get("sources")?.as_array()?;
        let source = sources.iter().find(|s| s["name"] == name)?;
        source.get("url")?.as_str()
    };
    let mut out = Vec::new();
    for (key, develop) in [("default", false), ("develop", true)] {
        for (name, entry) in section(key).into_iter().flatten() {
            let field = |key: &str| entry.get(key).and_then(Value::as_str);
            let version = entry.as_str().or_else(|| field("version")).unwrap_or("");
            let source = if field("path").is_some() || field("file").is_some() {
                Some(OtherSource::Local)
            } else if field("git").is_some() {
                Some(OtherSource::Git)
            } else {
                field("index")
                    .and_then(index_url)
                    .and_then(|url| registry_source(url, RegistryKind::Pypi))
            };
            let in_default = section("default").is_some_and(|d| d.contains_key(name));
            out.push(RawLocked {
                foreign: matches!(source, Some(OtherSource::Local | OtherSource::Git)),
                dev: Some(develop && !in_default),
                source,
                ..RawLocked::new(
                    PackageSystem::Pypi,
                    pypi_name(name),
                    version.trim_start_matches('=').to_string(),
                )
            });
        }
    }
    Some((out.len() as u64, out))
}

/// `Package.resolved`: the pins of version 2 and 3, or of the `object` of
/// version 1. A pin on a branch or a revision has no version.
fn swiftpm(text: &str) -> Contents {
    let root = json(text)?;
    let pins = root
        .get("pins")
        .or_else(|| root.get("object").and_then(|o| o.get("pins")))
        .and_then(Value::as_array);
    let mut out = Vec::new();
    let mut count = 0;
    for pin in pins.into_iter().flatten() {
        count += 1;
        let version = pin
            .get("state")
            .and_then(|state| state.get("version"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let location = pin
            .get("location")
            .or_else(|| pin.get("repositoryURL"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let location = location.trim_end_matches(".git");
        let on_github = location
            .split(['/', '@', ':'])
            .any(|part| part == "github.com");
        let segments: Vec<&str> = location
            .split(['/', ':'])
            .filter(|part| !part.is_empty())
            .collect();
        let name = match segments.as_slice() {
            [.., owner, repo] if on_github && !owner.contains("github.com") => {
                format!("{owner}/{repo}")
            }
            [.., repo] => (*repo).to_string(),
            [] => continue,
        };
        let local = location.starts_with("file:") || location.starts_with(['.', '/']);
        out.push(RawLocked {
            foreign: local,
            source: if local {
                Some(OtherSource::Local)
            } else {
                (!on_github).then_some(OtherSource::Git)
            },
            ..RawLocked::new(
                PackageSystem::SwiftPm,
                name,
                version.trim_start_matches(['v', 'V']).to_string(),
            )
        });
    }
    Some((count, out))
}

/// `gradle.lockfile`: one `group:artifact:version=configurations` line per
/// pinned module. Comment lines and the `empty=` line do not count.
fn gradle(text: &str) -> Vec<RawLocked> {
    text.lines()
        .filter_map(gradle_entry)
        .map(|(group, artifact, version)| RawLocked {
            namespace: Some(group.to_string()),
            ..RawLocked::new(
                PackageSystem::Maven,
                artifact.to_string(),
                version.to_string(),
            )
        })
        .collect()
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

/// `packages.lock.json`: the count is every resolved entry of every target
/// framework; the packages are one per name and version, direct when any
/// framework says so.
fn nuget(text: &str) -> Contents {
    let root = json(text)?;
    let frameworks = root.get("dependencies").and_then(Value::as_object);
    let mut count = 0;
    let mut by_key: BTreeMap<(String, String), RawLocked> = BTreeMap::new();
    for packages in frameworks
        .into_iter()
        .flat_map(|f| f.values())
        .filter_map(Value::as_object)
    {
        for (name, entry) in packages {
            count += 1;
            let kind = entry.get("type").and_then(Value::as_str).unwrap_or("");
            let resolved = entry.get("resolved").and_then(Value::as_str);
            if resolved.is_none() && kind != "Project" {
                continue;
            }
            let version = resolved.unwrap_or("").to_string();
            let project = kind == "Project";
            let slot = by_key
                .entry((name.to_ascii_lowercase(), version.clone()))
                .or_insert_with(|| RawLocked {
                    foreign: project,
                    direct: Some(false),
                    source: project.then_some(OtherSource::Local),
                    ..RawLocked::new(PackageSystem::Nuget, name.clone(), version)
                });
            if kind == "Direct" {
                slot.direct = Some(true);
            }
        }
    }
    Some((count, by_key.into_values().collect()))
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
                direct: Some(true),
                dev: (dep.scope == Scope::Dev).then_some(true),
                ..RawLocked::new(PackageSystem::Nuget, dep.name.clone(), version.to_string())
            })
        })
        .collect()
}

/// One package block of `pubspec.lock`.
#[derive(Default)]
struct PubFields {
    name: String,
    version: Option<String>,
    source: Option<String>,
    dependency: Option<String>,
    url: Option<String>,
}

/// `pubspec.lock`: each package block names its version, source, dependency
/// kind (direct or transitive) and hosted, path or git source.
fn pub_locked(text: &str) -> Vec<RawLocked> {
    let mut out = Vec::new();
    let mut current: Option<PubFields> = None;
    let flush = |current: &mut Option<PubFields>, out: &mut Vec<RawLocked>| {
        let Some(PubFields {
            name,
            version,
            source,
            dependency,
            url,
        }) = current.take()
        else {
            return;
        };
        let Some(version) = version else {
            return;
        };
        let foreign = source.as_deref().is_some_and(|source| source != "hosted");
        let source = match source.as_deref() {
            Some("git") => Some(OtherSource::Git),
            Some("path") => Some(OtherSource::Local),
            Some("hosted") => url.and_then(|url| registry_source(&url, RegistryKind::PubDev)),
            _ => None,
        };
        let dev = match dependency.as_deref() {
            Some("direct main") => Some(false),
            Some("direct dev") => Some(true),
            _ => None,
        };
        out.push(RawLocked {
            foreign,
            direct: dependency.as_deref().map(|d| d.starts_with("direct")),
            dev,
            source,
            ..RawLocked::new(PackageSystem::Pub, name, version)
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
            current = Some(PubFields {
                name: trimmed.trim().trim_end_matches(':').to_string(),
                ..PubFields::default()
            });
        } else if let (4 | 6, Some(block), Some((key, value))) =
            (indent, &mut current, trimmed.trim().split_once(':'))
        {
            let value = Some(value.trim().trim_matches(['"', '\'']).to_string());
            match (indent, key) {
                (4, "version") => block.version = value,
                (4, "source") => block.source = value,
                (4, "dependency") => block.dependency = value,
                (6, "url") => block.url = value,
                _ => {}
            }
        }
    }
    flush(&mut current, &mut out);
    out
}
