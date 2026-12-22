//! Python: `pyproject.toml`, `requirements*.txt`, `setup.cfg` and `Pipfile`,
//! read as data and never run: no `pip`, no `setup.py`, no build backend.
//!
//! # Names
//!
//! Every project name is written in the normal form of PEP 503: lower case,
//! with each run of `-`, `_` and `.` one `-`. `Django`, `django` and
//! `DJANGO` are one coordinate, and the catalog is looked up in that form.
//! Extras (`requests[socks]`) and environment markers (`; python_version <
//! "3.9"`) are dropped.
//!
//! # `pyproject.toml`
//!
//! - `[project] name` and `version` are the project's own. A pyproject with
//!   neither and no dependency (a file that only configures a tool) is not a
//!   project. `requires-python` is an engine constraint on Python, read in the
//!   Python dialect.
//! - `[project] dependencies` are `Compile`. `[project.optional-dependencies]`
//!   entries are `Optional`, except for an extra named `test`, `tests` or
//!   `testing`, which is `Test`, and one named `dev`, which is `Dev`.
//! - `[dependency-groups]` (PEP 735) are `Dev`, and `Test` for a group named
//!   `test`, `tests` or `testing`. `{include-group = ...}` entries add nothing.
//! - `[build-system] requires` are build script dependencies in the `Other`
//!   scope.
//! - Poetry: `[tool.poetry] name` and `version` when `[project]` gives none;
//!   `dependencies` are `Compile`, `group.<name>.dependencies` are `Dev` (`Test`
//!   for a group named like a test group), `dev-dependencies` are `Dev`, and
//!   a dependency marked `optional = true` is `Optional`. The `python` key is
//!   an engine constraint, not a dependency. `[[tool.poetry.source]]` names a
//!   repository.
//! - uv: `[tool.uv] dev-dependencies` are `Dev`. `[tool.uv.sources]` says where
//!   a dependency of that name comes from, as below. `[[tool.uv.index]]` and
//!   `index-url` and `extra-index-url` name repositories.
//!
//! # Where a dependency comes from
//!
//! - A plain constraint (`>=1.2`, `^1.2`, `~=1.4`, `*`) or no version is the
//!   public package of that name. Versions are read in the Python dialect.
//! - `git`, `url` and a direct reference (`name @ https://...`) are
//!   `external`: the name is not looked up. A git source is a `vcs` registry.
//!   A URL is a registry of the kind its host is.
//! - `path`, `file:` and a uv `workspace = true` source are `local`, with a
//!   `local` registry.
//!
//! # `requirements*.txt`
//!
//! A file whose name starts with `requirements` or ends with `requirements.txt`
//! or `.in`, and a `.txt` file in a directory named `requirements`. One
//! requirement per line, in the scope the name says: `Test` when it contains
//! `test`, `Dev` when it contains `dev`, `lint`, `doc` or `local`, else
//! `Compile`. `-r` and `-c` lines are not followed. `-e` and bare URLs, paths
//! and `git+` lines are `external` or `local`; a name is read from `#egg=name`
//! when there is one. `--index-url`, `-i` and `--extra-index-url` name
//! repositories. Line continuations (`\`) and comments are read.
//!
//! # `setup.cfg` and `Pipfile`
//!
//! `setup.cfg` is read for `[metadata] name` and `version`, `[options]
//! python_requires`, `install_requires` (`Compile`), `setup_requires` (build
//! script), `tests_require` (`Test`) and `[options.extras_require]`. A
//! `Pipfile` is read for `[packages]` (`Compile`), `[dev-packages]` (`Dev`),
//! `[[source]]` URLs and `[requires] python_version`. `setup.py` is never
//! read: it is code.
//!
//! A `poetry.lock`, `uv.lock` or `Pipfile.lock` beside a pyproject or Pipfile
//! is related to it; see `lock.rs`.

use toml::{Table, Value};

use std::collections::HashMap;

use crate::extract::{Dialect, FileInput, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, OtherSource, Platform, RegistrySource, Scope};

use super::lock::RawLocked;
use super::model::{marker, url_source, Project, RawDep, RawEngine, RawRepo, GIT, LOCAL, URL};

/// Most dependencies read from one file.
const MAX_ENTRIES: usize = 20_000;

/// The normal form of a project name (PEP 503).
pub(in crate::extractors) fn normalize(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut dash = false;
    for c in name.trim().chars() {
        if matches!(c, '-' | '_' | '.') {
            dash = true;
        } else {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

pub(in crate::extractors) fn is_manifest(file: &FileInput) -> bool {
    file.has_name("pyproject.toml")
        || file.has_name("setup.cfg")
        || file.has_name("Pipfile")
        || is_requirements(file)
}

fn is_requirements(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    let stem_ok = name.starts_with("requirements")
        || name.ends_with("requirements.txt")
        || name.ends_with("requirements.in");
    (stem_ok && (name.ends_with(".txt") || name.ends_with(".in")))
        || (file.has_extension("txt") && file.in_dir("requirements"))
}

/// `requirements.lock`, `requirements-dev.lock`: a requirements file a tool
/// wrote as a lockfile. Takes a lower case file name.
pub(in crate::extractors) fn is_requirements_lock(name: &str) -> bool {
    name.strip_suffix(".lock")
        .is_some_and(|stem| stem.starts_with("requirements") || stem.ends_with("requirements"))
}

/// The `name==version` lines of a requirements lockfile. Any other version
/// gives an entry without one. A `requirements-dev.lock` usually lists the
/// shipped packages too, so its name says nothing about each of them.
pub(super) fn requirements_locked(text: &str) -> Vec<RawLocked> {
    requirements(Scope::Compile, text)
        .deps
        .into_iter()
        .map(|dep| {
            let source = dep.other_source();
            let version = dep.version.unwrap_or_default();
            let version = version.strip_prefix("==").unwrap_or("");
            RawLocked {
                foreign: source.is_some(),
                source,
                ..RawLocked::new(PackageSystem::Pypi, dep.name, version.trim().to_string())
            }
        })
        .collect()
}

/// A manifest of any of the four kinds, or `None` when it names no package and
/// declares no dependency.
pub(super) fn manifest(file: &FileInput, text: &str) -> Option<Project> {
    let project = if file.has_name("pyproject.toml") {
        pyproject(file, text)
    } else if file.has_name("setup.cfg") {
        setup_cfg(text)
    } else if file.has_name("Pipfile") {
        pipfile(file, text)
    } else {
        Some(requirements(requirements_scope(file), text))
    }?;
    (project.artifact.is_some() || !project.deps.is_empty() || !project.repos.is_empty())
        .then_some(project)
}

/// The normalized names a Python manifest declares, for the extractors that
/// read dependencies as evidence (tests and touchpoints).
pub(in crate::extractors) fn dependency_names(file: &FileInput, text: &str) -> Vec<String> {
    if !is_manifest(file) {
        return Vec::new();
    }
    manifest(file, text)
        .map(|p| p.deps.into_iter().map(|d| d.name).collect())
        .unwrap_or_default()
}

/// The marker of a direct reference (`https://...`, `git+...`, `file:...`).
fn reference(url: &str) -> &'static str {
    if url.starts_with("file:") {
        LOCAL
    } else if url_source(url) == OtherSource::Url {
        URL
    } else {
        GIT
    }
}

/// A requirement as PEP 508 writes it: `name[extra] (>=1.0) ; marker`, or
/// `name @ url`. The version is the text after the name, or a marker for a
/// direct reference.
fn requirement(raw: &str) -> Option<(String, Option<String>)> {
    let raw = raw.split(" #").next().unwrap_or("");
    let raw = raw.split(';').next().unwrap_or("").trim();
    let name_end = raw
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
        .unwrap_or(raw.len());
    let name = &raw[..name_end];
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !name.ends_with(|c: char| c.is_ascii_alphanumeric())
    {
        return None;
    }
    let mut rest = raw[name_end..].trim_start();
    if rest.starts_with('[') {
        rest = rest.split_once(']')?.1.trim_start();
    }
    let version = if let Some(url) = rest.strip_prefix('@') {
        Some(reference(url.trim_start()).to_string())
    } else {
        let spec = rest
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim()
            .to_string();
        (!spec.is_empty() && spec.len() <= 256).then_some(spec)
    };
    Some((normalize(name), version))
}

fn dep(role: DependencyRole, scope: Scope, name: String, version: Option<String>) -> RawDep {
    RawDep {
        system: PackageSystem::Pypi,
        role,
        scope,
        group: None,
        name,
        version,
        features: 0,
    }
}

fn repo(kind: RegistryKind) -> RawRepo {
    RawRepo {
        kind,
        source: RegistrySource::Project,
    }
}

/// The scope a dependency group or extra of this name is for.
pub(super) fn group_scope(name: &str, default: Scope) -> Scope {
    match normalize(name).as_str() {
        "test" | "tests" | "testing" => Scope::Test,
        "dev" | "develop" | "development" => Scope::Dev,
        _ => default,
    }
}

/// Adds the requirements of a TOML array of PEP 508 strings.
fn add_requirements(out: &mut Project, value: Option<&Value>, role: DependencyRole, scope: Scope) {
    let Some(items) = value.and_then(Value::as_array) else {
        return;
    };
    for item in items {
        if out.deps.len() >= MAX_ENTRIES {
            return;
        }
        if let Some((name, version)) = item.as_str().and_then(requirement) {
            out.deps.push(dep(role, scope, name, version));
        }
    }
}

/// A Poetry dependency table: `name = "^1.2"` or `name = { version = ..., git
/// = ... }`. `python` is the interpreter, not a package.
fn add_poetry(out: &mut Project, table: Option<&Value>, scope: Scope) {
    let Some(table) = table.and_then(Value::as_table) else {
        return;
    };
    for (key, value) in table {
        if out.deps.len() >= MAX_ENTRIES {
            return;
        }
        if key == "python" {
            continue;
        }
        let spec = match value {
            Value::Array(options) => options.first().unwrap_or(value),
            other => other,
        };
        let (mut version, mut scope) = (None, scope);
        match spec {
            Value::String(constraint) => version = Some(constraint.clone()),
            Value::Table(spec) => {
                version = spec
                    .get("version")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if spec.contains_key("path") {
                    version = Some(LOCAL.to_string());
                    out.repos.push(repo(RegistryKind::Local));
                } else if spec.contains_key("git") {
                    version = Some(GIT.to_string());
                    out.repos.push(repo(RegistryKind::Vcs));
                } else if let Some(url) = spec.get("url").and_then(Value::as_str) {
                    version = Some(URL.to_string());
                    out.repos.push(repo(RegistryKind::from_url(url)));
                }
                if spec.get("optional").and_then(Value::as_bool) == Some(true) {
                    scope = Scope::Optional;
                }
            }
            _ => {}
        }
        out.deps.push(dep(
            DependencyRole::Dependency,
            scope,
            normalize(key),
            version,
        ));
    }
}

fn str_at<'a>(table: &'a Table, path: &[&str]) -> Option<&'a str> {
    let (last, parents) = path.split_last()?;
    let mut at = table;
    for key in parents {
        at = at.get(*key)?.as_table()?;
    }
    at.get(*last)?.as_str()
}

fn table_at<'a>(table: &'a Table, path: &[&str]) -> Option<&'a Table> {
    let mut at = table;
    for key in path {
        at = at.get(*key)?.as_table()?;
    }
    Some(at)
}

fn pyproject(file: &FileInput, text: &str) -> Option<Project> {
    let root: Table = text.parse().ok()?;
    let mut project = Project::new(BuildSystem::Pyproject);
    let poetry = table_at(&root, &["tool", "poetry"]);

    let name = str_at(&root, &["project", "name"])
        .or_else(|| str_at(&root, &["tool", "poetry", "name"]))
        .map(normalize)
        .filter(|n| !n.is_empty());
    project.artifact = name;
    project.version = str_at(&root, &["project", "version"])
        .or_else(|| str_at(&root, &["tool", "poetry", "version"]))
        .filter(|v| !v.is_empty())
        .map(str::to_string);

    let requires_python = str_at(&root, &["project", "requires-python"])
        .or_else(|| str_at(&root, &["tool", "poetry", "dependencies", "python"]));
    if let Some(value) = requires_python {
        project.engines.push(RawEngine {
            platform: Platform::Python,
            dialect: Dialect::Python,
            value: value.to_string(),
        });
    }

    let section = table_at(&root, &["project"]);
    add_requirements(
        &mut project,
        section.and_then(|s| s.get("dependencies")),
        DependencyRole::Dependency,
        Scope::Compile,
    );
    if let Some(extras) = section
        .and_then(|s| s.get("optional-dependencies"))
        .and_then(Value::as_table)
    {
        for (extra, list) in extras {
            add_requirements(
                &mut project,
                Some(list),
                DependencyRole::Dependency,
                group_scope(extra, Scope::Optional),
            );
        }
    }
    if let Some(groups) = root.get("dependency-groups").and_then(Value::as_table) {
        for (group, list) in groups {
            add_requirements(
                &mut project,
                Some(list),
                DependencyRole::Dependency,
                group_scope(group, Scope::Dev),
            );
        }
    }
    add_requirements(
        &mut project,
        table_at(&root, &["build-system"]).and_then(|s| s.get("requires")),
        DependencyRole::BuildScript,
        Scope::Other,
    );

    if let Some(poetry) = poetry {
        add_poetry(&mut project, poetry.get("dependencies"), Scope::Compile);
        add_poetry(&mut project, poetry.get("dev-dependencies"), Scope::Dev);
        if let Some(groups) = poetry.get("group").and_then(Value::as_table) {
            for (group, body) in groups {
                add_poetry(
                    &mut project,
                    body.get("dependencies"),
                    group_scope(group, Scope::Dev),
                );
            }
        }
        if let Some(sources) = poetry.get("source").and_then(Value::as_array) {
            for url in sources
                .iter()
                .filter_map(|s| s.get("url").and_then(Value::as_str))
            {
                project.repos.push(repo(RegistryKind::from_url(url)));
            }
        }
    }

    if let Some(uv) = table_at(&root, &["tool", "uv"]) {
        add_requirements(
            &mut project,
            uv.get("dev-dependencies"),
            DependencyRole::Dependency,
            Scope::Dev,
        );
        for key in ["index-url", "extra-index-url"] {
            match uv.get(key) {
                Some(Value::String(url)) => project.repos.push(repo(RegistryKind::from_url(url))),
                Some(Value::Array(urls)) => {
                    for url in urls.iter().filter_map(Value::as_str) {
                        project.repos.push(repo(RegistryKind::from_url(url)));
                    }
                }
                _ => {}
            }
        }
        let mut index_kinds: HashMap<String, RegistryKind> = HashMap::new();
        if let Some(indexes) = uv.get("index").and_then(Value::as_array) {
            for entry in indexes {
                if let Some(url) = entry.get("url").and_then(Value::as_str) {
                    let kind = RegistryKind::from_url(url);
                    project.repos.push(repo(kind));
                    if let Some(name) = entry.get("name").and_then(Value::as_str) {
                        index_kinds.insert(name.to_string(), kind);
                    }
                }
            }
        }
        if let Some(sources) = uv.get("sources").and_then(Value::as_table) {
            apply_uv_sources(&mut project, sources, &index_kinds);
        }
    }

    for lock in ["poetry.lock", "uv.lock"] {
        project.locks.extend(file.resolve_relative(lock));
    }
    Some(project)
}

/// `[tool.uv.sources]` moves a dependency off the public index.
fn apply_uv_sources(
    project: &mut Project,
    sources: &Table,
    index_kinds: &HashMap<String, RegistryKind>,
) {
    for (name, source) in sources {
        let Some(source) = source.as_table() else {
            continue;
        };
        let (version, kind) = if source.contains_key("git") {
            (GIT, RegistryKind::Vcs)
        } else if source.contains_key("path")
            || source.get("workspace").and_then(Value::as_bool) == Some(true)
        {
            (LOCAL, RegistryKind::Local)
        } else if let Some(url) = source.get("url").and_then(Value::as_str) {
            (URL, RegistryKind::from_url(url))
        } else if let Some(index) = source.get("index").and_then(Value::as_str) {
            match index_kinds
                .get(index)
                .copied()
                .unwrap_or(RegistryKind::Custom)
            {
                // A source on the public PyPI index stays public; any other
                // named index, or one the scan does not define, is private.
                RegistryKind::Pypi => continue,
                kind => (marker(kind), kind),
            }
        } else {
            continue;
        };
        let name = normalize(name);
        let mut found = false;
        for dep in project.deps.iter_mut().filter(|d| d.name == name) {
            dep.version = Some(version.to_string());
            found = true;
        }
        if found {
            project.repos.push(repo(kind));
        }
    }
}

/// The scope a requirements file's name says.
fn requirements_scope(file: &FileInput) -> Scope {
    let name = file.name_lowercase();
    let stem = name
        .rsplit_once('.')
        .map_or(name.as_str(), |(stem, _)| stem);
    if stem.contains("test") {
        Scope::Test
    } else if ["dev", "lint", "doc", "local"]
        .iter()
        .any(|word| stem.contains(word))
    {
        Scope::Dev
    } else {
        Scope::Compile
    }
}

/// The name an `#egg=name` fragment gives a direct reference.
fn egg_name(line: &str) -> Option<String> {
    let egg = line.split("#egg=").nth(1)?;
    let end = egg.find(['&', ' ', '[']).unwrap_or(egg.len());
    let name = normalize(&egg[..end]);
    (!name.is_empty()).then_some(name)
}

fn is_direct(line: &str) -> bool {
    line.contains("://") || line.starts_with("git+") || line.starts_with("file:")
}

fn is_path(line: &str) -> bool {
    line.starts_with(['.', '/', '~']) || line.starts_with("file:")
}

fn requirements(scope: Scope, text: &str) -> Project {
    let mut project = Project::new(BuildSystem::Requirements);
    let mut joined = String::new();
    for physical in text.lines() {
        let physical = physical.trim_end();
        if let Some(head) = physical.strip_suffix('\\') {
            if joined.len() < 4096 {
                joined.push_str(head);
                joined.push(' ');
            }
            continue;
        }
        joined.push_str(physical);
        let line = std::mem::take(&mut joined);
        if project.deps.len() >= MAX_ENTRIES {
            break;
        }
        let line = line.split(" #").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        requirement_line(&mut project, line, scope);
    }
    project
}

fn requirement_line(project: &mut Project, line: &str, scope: Scope) {
    // `--hash=...` and other per-requirement options follow the requirement.
    let line = line.split(" --").next().unwrap_or(line).trim();
    if let Some(option) = line.strip_prefix('-') {
        let (flag, value) = option
            .split_once([' ', '='])
            .map_or((option, ""), |(f, v)| (f, v.trim()));
        match flag.trim_start_matches('-') {
            "i" | "index-url" | "extra-index-url" => {
                if !value.is_empty() {
                    project.repos.push(repo(RegistryKind::from_url(value)));
                }
            }
            "e" | "editable" => direct_reference(project, value, scope),
            _ => {}
        }
        return;
    }
    // `name @ https://...` is a named requirement with a direct reference;
    // `requirement` reads it as it does in `pyproject.toml`.
    let named = line
        .split_once('@')
        .is_some_and(|(name, _)| !name.trim().is_empty() && !name.contains(['/', ':']));
    if !named && (is_direct(line) || is_path(line)) {
        direct_reference(project, line, scope);
        return;
    }
    if let Some((name, version)) = requirement(line) {
        let (version, repo_kind) = match version.as_deref() {
            Some(v) if v == LOCAL => (version.clone(), Some(RegistryKind::Local)),
            Some(v) if v == GIT || v == URL => (version.clone(), Some(RegistryKind::Vcs)),
            _ => (version, None),
        };
        project
            .deps
            .push(dep(DependencyRole::Dependency, scope, name, version));
        project.repos.extend(repo_kind.map(repo));
    }
}

/// A requirement that is a URL, a VCS reference or a path.
fn direct_reference(project: &mut Project, line: &str, scope: Scope) {
    // `file:///abs/path` is a local source, like `file:../rel` and `./path`.
    let local = (is_path(line) && !line.contains("://")) || line.starts_with("file://");
    if local {
        project.local_file_deps += 1;
        project.repos.push(repo(RegistryKind::Local));
    }
    let (version, kind) = if local {
        (LOCAL, RegistryKind::Local)
    } else if line.starts_with("git+") {
        (GIT, RegistryKind::Vcs)
    } else {
        (reference(line), RegistryKind::from_url(line))
    };
    if !local {
        project.repos.push(repo(kind));
    }
    // A VCS or URL reference without `#egg=` names no package, but the
    // registry it comes from is still known.
    let Some(name) = egg_name(line) else {
        return;
    };
    project.deps.push(dep(
        DependencyRole::Dependency,
        scope,
        name,
        Some(version.to_string()),
    ));
}

/// The `key = value` pairs of an INI file, by section. A value continues on
/// the indented lines below it.
fn ini(text: &str) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(['#', ';']) {
            continue;
        }
        if line.starts_with(char::is_whitespace) {
            if let Some((.., value)) = out.last_mut() {
                if value.len() < 65_536 {
                    value.push('\n');
                    value.push_str(trimmed);
                }
            }
        } else if let Some(name) = trimmed.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            section = name.trim().to_ascii_lowercase();
        } else if let Some((key, value)) = trimmed.split_once(['=', ':']) {
            out.push((
                section.clone(),
                key.trim().to_ascii_lowercase(),
                value.trim().to_string(),
            ));
        }
    }
    out
}

fn setup_cfg(text: &str) -> Option<Project> {
    let mut project = Project::new(BuildSystem::SetupCfg);
    for (section, key, value) in ini(text) {
        let list = |project: &mut Project, role, scope| {
            for line in value.lines() {
                if project.deps.len() >= MAX_ENTRIES {
                    return;
                }
                if let Some((name, version)) = requirement(line.trim()) {
                    project.deps.push(dep(role, scope, name, version));
                }
            }
        };
        match (section.as_str(), key.as_str()) {
            ("metadata", "name") => {
                project.artifact = Some(normalize(&value)).filter(|n| !n.is_empty());
            }
            ("metadata", "version") if value.starts_with(|c: char| c.is_ascii_digit()) => {
                project.version = Some(value.clone());
            }
            ("options", "python_requires") => project.engines.push(RawEngine {
                platform: Platform::Python,
                dialect: Dialect::Python,
                value: value.clone(),
            }),
            ("options", "install_requires") => {
                list(&mut project, DependencyRole::Dependency, Scope::Compile);
            }
            ("options", "setup_requires") => {
                list(&mut project, DependencyRole::BuildScript, Scope::Other);
            }
            ("options", "tests_require") => {
                list(&mut project, DependencyRole::Dependency, Scope::Test);
            }
            ("options.extras_require", extra) => {
                list(
                    &mut project,
                    DependencyRole::Dependency,
                    group_scope(extra, Scope::Optional),
                );
            }
            _ => {}
        }
    }
    Some(project)
}

fn pipfile(file: &FileInput, text: &str) -> Option<Project> {
    let root: Table = text.parse().ok()?;
    let mut project = Project::new(BuildSystem::Pipenv);
    // `[[source]]` name to registry kind, so a package's `index = "name"`
    // tells a private index from the public PyPI one.
    let mut index_kinds: HashMap<String, RegistryKind> = HashMap::new();
    if let Some(sources) = root.get("source").and_then(Value::as_array) {
        for source in sources {
            if let Some(url) = source.get("url").and_then(Value::as_str) {
                let kind = RegistryKind::from_url(url);
                if let Some(name) = source.get("name").and_then(Value::as_str) {
                    index_kinds.insert(name.to_string(), kind);
                }
            }
        }
    }
    for (section, scope) in [("packages", Scope::Compile), ("dev-packages", Scope::Dev)] {
        let Some(packages) = root.get(section).and_then(Value::as_table) else {
            continue;
        };
        for (name, value) in packages {
            if project.deps.len() >= MAX_ENTRIES {
                break;
            }
            let mut version = None;
            let mut repo_kind = None;
            match value {
                Value::String(constraint) => version = Some(constraint.clone()),
                Value::Table(spec) => {
                    version = spec
                        .get("version")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    if spec.contains_key("path") || spec.contains_key("file") {
                        version = Some(LOCAL.to_string());
                        repo_kind = Some(RegistryKind::Local);
                    } else if spec.contains_key("git") {
                        version = Some(GIT.to_string());
                        repo_kind = Some(RegistryKind::Vcs);
                    } else if let Some(index) = spec.get("index").and_then(Value::as_str) {
                        // A named index other than the public PyPI one, or
                        // one this Pipfile does not define, is private.
                        let kind = index_kinds
                            .get(index)
                            .copied()
                            .unwrap_or(RegistryKind::Custom);
                        if kind != RegistryKind::Pypi {
                            version = Some(marker(kind).to_string());
                            repo_kind = Some(kind);
                        }
                    }
                }
                _ => {}
            }
            if let Some(kind) = repo_kind {
                project.repos.push(repo(kind));
            }
            project.deps.push(dep(
                DependencyRole::Dependency,
                scope,
                normalize(name),
                version,
            ));
        }
    }
    if let Some(sources) = root.get("source").and_then(Value::as_array) {
        for url in sources
            .iter()
            .filter_map(|s| s.get("url").and_then(Value::as_str))
        {
            project.repos.push(repo(RegistryKind::from_url(url)));
        }
    }
    if let Some(version) = str_at(&root, &["requires", "python_full_version"])
        .or_else(|| str_at(&root, &["requires", "python_version"]))
    {
        project.engines.push(RawEngine {
            platform: Platform::Python,
            dialect: Dialect::Python,
            value: version.to_string(),
        });
    }
    project.locks.extend(file.resolve_relative("Pipfile.lock"));
    Some(project)
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn names_are_normalized_as_pep_503_says() {
        assert_eq!(normalize("Django"), "django");
        assert_eq!(normalize("Flask_SQLAlchemy"), "flask-sqlalchemy");
        assert_eq!(normalize("zope.interface"), "zope-interface");
        assert_eq!(normalize("a__b--c..d"), "a-b-c-d");
        assert_eq!(normalize("-x-"), "x");
    }
}
