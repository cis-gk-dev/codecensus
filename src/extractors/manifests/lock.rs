//! Lockfiles: counted, never read for names. A lockfile says how many packages
//! the build pins; the names and versions stay in the file.

use serde_json::Value;

use crate::extract::FileInput;
use crate::report::{Lockfile, LockfileKind};

/// How deep a v1 `package-lock.json` is followed.
const MAX_DEPTH: usize = 16;

pub(super) fn kind_of(file: &FileInput) -> Option<LockfileKind> {
    if file.in_dir("node_modules") {
        return None;
    }
    if file.has_name("package-lock.json") || file.has_name("npm-shrinkwrap.json") {
        Some(LockfileKind::Npm)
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
    } else {
        None
    }
}

/// The lockfile as the text says; `packages` is 0 when there is no text.
pub(super) fn read(kind: LockfileKind, text: Option<&str>) -> Lockfile {
    let Some(text) = text else {
        return Lockfile { kind, packages: 0 };
    };
    match kind {
        LockfileKind::Npm => Lockfile {
            kind,
            packages: npm(text),
        },
        LockfileKind::Composer => Lockfile {
            kind,
            packages: composer(text),
        },
        LockfileKind::Cargo => Lockfile {
            kind,
            packages: cargo(text),
        },
        LockfileKind::Pnpm | LockfileKind::Pub => Lockfile {
            kind,
            packages: pnpm(text),
        },
        LockfileKind::Poetry | LockfileKind::Uv => Lockfile {
            kind,
            packages: toml_packages(text),
        },
        LockfileKind::Pipenv => Lockfile {
            kind,
            packages: pipenv(text),
        },
        LockfileKind::SwiftPm => Lockfile {
            kind,
            packages: swiftpm(text),
        },
        LockfileKind::YarnClassic | LockfileKind::YarnBerry => {
            let berry = text.lines().any(|line| line.starts_with("__metadata:"));
            Lockfile {
                kind: if berry {
                    LockfileKind::YarnBerry
                } else {
                    LockfileKind::YarnClassic
                },
                packages: yarn(text),
            }
        }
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

/// `pnpm-lock.yaml` and `pubspec.lock`: each key two spaces in, under the top-level `packages:`.
fn pnpm(text: &str) -> u64 {
    let mut in_packages = false;
    let mut count = 0;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            in_packages = line.trim_end() == "packages:";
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
