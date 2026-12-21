//! Public coordinates a manifest declares, sorted by the same tables as
//! imports. Only the closed kinds of `names` come out; a package name that no
//! row matches is dropped. A `pubspec.yaml` and a `Cargo.toml` are read for their package names. Cloud SDKs, drivers and client libraries a build
//! file declares show here even when no source imports them.

use serde_json::Value;

use crate::extract::FileInput;
use crate::extractors::manifests::{self, cargo, xml};
use crate::extractors::yaml;

use super::names::{name_hits, Lang};
use super::Seen;

pub(super) fn wants(file: &FileInput) -> bool {
    file.has_name("package.json")
        || file.has_name("pubspec.yaml")
        || file.has_name("Cargo.toml")
        || file.has_name("composer.json")
        || file.has_name("pom.xml")
        || file.has_name("packages.config")
        || file.has_extension("csproj")
        || file.has_extension("props")
        || manifests::python::is_manifest(file)
}

/// The module names a Python distribution may be imported as: the name, with
/// `-` as `_` and as `.` (`confluent-kafka` is `confluent_kafka`,
/// `google-cloud-storage` is `google.cloud.storage`), and without a
/// `-binary` suffix (`psycopg2-binary` is `psycopg2`).
fn python_modules(name: &str) -> Vec<String> {
    let base = name.strip_suffix("-binary").unwrap_or(name);
    vec![
        base.to_string(),
        base.replace('-', "_"),
        base.replace('-', "."),
    ]
}

/// The 1-based line of the first line naming `name` in a manifest's text.
fn line_for(text: &str, name: &str) -> u64 {
    let needle = name.to_ascii_lowercase();
    text.to_ascii_lowercase()
        .lines()
        .position(|line| line.contains(&needle))
        .map_or(1, |index| index as u64 + 1)
}

pub(super) fn read(file: &FileInput, text: &str, seen: &mut Seen) {
    if manifests::python::is_manifest(file) {
        for name in manifests::python::dependency_names(file, text) {
            seen.line = line_for(text, &name);
            for module in python_modules(&name) {
                for hit in name_hits(Lang::Python, &module) {
                    seen.import_of(hit);
                }
            }
        }
        return;
    }
    let (lang, names) = if file.has_name("package.json") {
        (
            Lang::Js,
            json_keys(
                text,
                &[
                    "dependencies",
                    "devDependencies",
                    "peerDependencies",
                    "optionalDependencies",
                ],
            ),
        )
    } else if file.has_name("composer.json") {
        (Lang::Php, json_keys(text, &["require", "require-dev"]))
    } else if file.has_name("pubspec.yaml") {
        (Lang::Dart, pubspec_names(text))
    } else if file.has_name("Cargo.toml") {
        (Lang::Rust, cargo::names(text))
    } else if file.has_name("pom.xml") {
        (Lang::Java, xml_names(text))
    } else {
        (Lang::Csharp, xml_names(text))
    };
    for name in names {
        seen.line = line_for(text, &name);
        for hit in name_hits(lang, &name) {
            seen.import_of(hit);
        }
    }
}

/// Every crate name a `Cargo.toml` makes available to Rust paths: the
/// `[package]` and `[workspace.package]` names, and each dependency key and
/// its `package` rename in every dependency table. Names only.
pub(super) fn cargo_crate_names(text: &str) -> Vec<String> {
    use toml::Value;

    fn as_table(value: Option<&Value>) -> Option<&toml::Table> {
        value.and_then(Value::as_table)
    }
    fn add_section(section: &toml::Table, out: &mut Vec<String>) {
        for (key, spec) in section {
            out.push(key.clone());
            if let Some(package) = spec.get("package").and_then(Value::as_str) {
                out.push(package.to_string());
            }
        }
    }
    let Ok(root) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for package in [
        as_table(root.get("package")),
        as_table(root.get("workspace").and_then(|w| w.get("package"))),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(name) = package.get("name").and_then(Value::as_str) {
            out.push(name.to_string());
        }
    }
    const SECTIONS: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];
    for key in SECTIONS {
        if let Some(section) = as_table(root.get(*key)) {
            add_section(section, &mut out);
        }
    }
    if let Some(workspace) = as_table(root.get("workspace")) {
        if let Some(section) = as_table(workspace.get("dependencies")) {
            add_section(section, &mut out);
        }
    }
    if let Some(targets) = as_table(root.get("target")) {
        for target in targets.values().filter_map(Value::as_table) {
            for key in SECTIONS {
                if let Some(section) = as_table(target.get(*key)) {
                    add_section(section, &mut out);
                }
            }
        }
    }
    out
}

/// The package names under `dependencies` and `dev_dependencies`.
fn pubspec_names(text: &str) -> Vec<String> {
    yaml::entries(text)
        .into_iter()
        .filter(|entry| {
            entry.depth() == 1
                && !entry.key.is_empty()
                && matches!(
                    entry.parents[0].as_str(),
                    "dependencies" | "dev_dependencies"
                )
        })
        .map(|entry| entry.key)
        .collect()
}

fn json_keys(text: &str, sections: &[&str]) -> Vec<String> {
    let Ok(Value::Object(root)) =
        serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
    else {
        return Vec::new();
    };
    sections
        .iter()
        .filter_map(|section| root.get(*section)?.as_object())
        .flat_map(|map| map.keys().cloned())
        .collect()
}

/// Maven `groupId` and `groupId.artifactId`, NuGet `Include` and
/// `packages.config` `id`.
fn xml_names(text: &str) -> Vec<String> {
    let Some(doc) = xml::parse(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "dependency" | "plugin" => {
                let child = |name: &str| {
                    node.children()
                        .find(|c| c.is_element() && c.tag_name().name() == name)
                        .and_then(|c| c.text())
                        .map(|t| t.trim().to_string())
                };
                if let Some(group) = child("groupId") {
                    if let Some(artifact) = child("artifactId") {
                        out.push(format!("{group}.{artifact}"));
                    }
                    out.push(group);
                }
            }
            "PackageReference" | "PackageVersion" => {
                if let Some(include) = node.attribute("Include") {
                    out.push(include.to_string());
                }
            }
            "package" => {
                if let Some(id) = node.attribute("id") {
                    out.push(id.to_string());
                }
            }
            _ => {}
        }
    }
    out
}
