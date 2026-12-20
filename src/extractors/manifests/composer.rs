//! Composer: `composer.json`, read as data and never run: no install, no
//! script, no plugin.
//!
//! - `require` and `require-dev` are the dependencies, `vendor/name`: the
//!   vendor is the namespace. Platform requirements (`php`, `ext-*`, `lib-*`)
//!   are not packages; `php` is an engine constraint read with `Spec` in
//!   `finish`.
//! - `repositories` reduce to a `RegistryKind`: packagist, vcs, a path (`local`)
//!   or custom. The URL is dropped.
//! - A `composer.lock` beside the file is related to it; see `lock.rs`.

use serde_json::Value;

use crate::extract::{Dialect, FileInput, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, Platform, RegistrySource, Scope};

use super::model::{Project, RawDep, RawEngine, RawRepo};

const MAX_ENTRIES: usize = 20_000;

/// A requirement that names the platform, not a package.
fn is_platform(name: &str) -> bool {
    matches!(
        name,
        "php" | "php-64bit" | "php-ipv6" | "php-zts" | "php-debug" | "hhvm" | "composer"
    ) || name.starts_with("ext-")
        || name.starts_with("lib-")
        || name.starts_with("composer-")
}

fn repository_kind(entry: &Value) -> Option<RegistryKind> {
    let object = entry.as_object()?;
    let url = object.get("url").and_then(Value::as_str);
    // `{"packagist.org": false}` has no type: it only disables the default.
    let kind = object.get("type").and_then(Value::as_str)?;
    Some(match kind {
        "path" => RegistryKind::Local,
        "vcs" | "git" | "github" | "gitlab" | "bitbucket" | "git-bitbucket" | "hg" | "svn"
        | "fossil" | "perforce" => RegistryKind::Vcs,
        "composer" => url.map_or(RegistryKind::Custom, RegistryKind::from_url),
        // `package` (an inline definition), `artifact` (a directory of
        // archives) and anything else: a source that is not a public registry.
        _ => RegistryKind::Custom,
    })
}

fn repositories(value: Option<&Value>) -> Vec<RawRepo> {
    let entries: Vec<&Value> = match value {
        Some(Value::Array(list)) => list.iter().collect(),
        Some(Value::Object(map)) => map.values().collect(),
        _ => Vec::new(),
    };
    entries
        .into_iter()
        .take(1024)
        .filter_map(repository_kind)
        .map(|kind| RawRepo {
            kind,
            source: RegistrySource::Project,
        })
        .collect()
}

/// A `composer.json`, or `None` when the text is not a JSON object.
pub(super) fn manifest(file: &FileInput, text: &str) -> Option<Project> {
    let json: Value = serde_json::from_str(text).ok()?;
    let object = json.as_object()?;
    let mut project = Project::new(BuildSystem::Composer);
    if let Some((vendor, name)) = object
        .get("name")
        .and_then(Value::as_str)
        .and_then(|full| full.split_once('/'))
    {
        project.group = Some(vendor.to_string());
        project.artifact = Some(name.to_string());
    }
    for (section, scope) in [("require", Scope::Compile), ("require-dev", Scope::Dev)] {
        let Some(map) = object.get(section).and_then(Value::as_object) else {
            continue;
        };
        for (name, version) in map.iter().take(MAX_ENTRIES) {
            let Some(constraint) = version.as_str() else {
                continue;
            };
            if name == "php" && scope == Scope::Compile {
                project.engines.push(RawEngine {
                    platform: Platform::Php,
                    dialect: Dialect::Composer,
                    value: constraint.to_string(),
                });
                continue;
            }
            if is_platform(name) {
                continue;
            }
            let Some((vendor, package)) = name.split_once('/') else {
                continue;
            };
            project.deps.push(RawDep {
                features: 0,
                system: PackageSystem::Packagist,
                role: DependencyRole::Dependency,
                scope,
                group: Some(vendor.to_string()),
                name: package.to_string(),
                version: Some(constraint.to_string()),
            });
        }
    }
    project.repos = repositories(object.get("repositories"));
    project.locks.extend(file.resolve_relative("composer.lock"));
    Some(project)
}
