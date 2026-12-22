//! Public coordinates a manifest declares, sorted by the same tables as
//! imports. Only the closed kinds of `names` come out; a package name that no
//! row matches is dropped. A `pubspec.yaml` and a `Cargo.toml` are read for their package names. Cloud SDKs, drivers and client libraries a build
//! file declares show here even when no source imports them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::extract::FileInput;
use crate::extractors::manifests::{self, cargo, xml};
use crate::extractors::yaml;

use super::names::{name_hits, Hit, Lang};
use super::Seen;

/// The direct runtime dependencies a manifest declares, by name and by whether
/// a row knows them, and the package names it declares itself.
#[derive(Default)]
pub(super) struct Dependencies {
    pub runtime: BTreeMap<(&'static str, String), bool>,
    pub own: BTreeSet<String>,
}

impl Dependencies {
    fn add(&mut self, lang: Lang, ecosystem: &'static str, name: &str) {
        let known = if lang == Lang::Python {
            python_modules(name)
                .iter()
                .any(|module| !name_hits(lang, module).is_empty())
        } else {
            !name_hits(lang, name).is_empty()
        };
        self.runtime.insert((ecosystem, name.to_string()), known);
    }
}

/// True for a version that names a package of this repository.
fn is_local(version: &str) -> bool {
    ["workspace:", "file:", "link:", "portal:"]
        .iter()
        .any(|start| version.starts_with(start))
}

/// Reads the runtime dependencies of one manifest.
pub(super) fn dependencies(file: &FileInput, text: &str) -> Dependencies {
    let mut found = Dependencies::default();
    let json = || serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok();
    if manifests::python::is_manifest(file) {
        for name in manifests::python::dependency_names(file, text) {
            found.add(Lang::Python, "python", &name);
        }
    } else if file.has_name("package.json") {
        let Some(root) = json() else {
            return found;
        };
        found
            .own
            .extend(root.get("name").and_then(Value::as_str).map(str::to_string));
        for section in ["dependencies", "optionalDependencies"] {
            for (name, version) in root
                .get(section)
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                if !version.as_str().is_some_and(is_local) && !name.starts_with("@types/") {
                    found.add(Lang::Js, "npm", name);
                }
            }
        }
    } else if file.has_name("composer.json") {
        let Some(root) = json() else {
            return found;
        };
        found
            .own
            .extend(root.get("name").and_then(Value::as_str).map(str::to_string));
        for name in root
            .get("require")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|m| m.keys())
        {
            if name.contains('/') {
                found.add(Lang::Php, "composer", name);
            }
        }
    } else if file.has_name("pubspec.yaml") {
        let entries = yaml::entries(text);
        let local: BTreeSet<&str> = entries
            .iter()
            .filter(|entry| entry.depth() == 2 && matches!(entry.key.as_str(), "path" | "sdk"))
            .filter_map(|entry| entry.parent(1))
            .collect();
        for entry in &entries {
            if entry.depth() == 0 && entry.key == "name" {
                found.own.insert(entry.value.clone());
            }
            if entry.depth() == 1
                && entry.parent(0) == Some("dependencies")
                && !local.contains(entry.key.as_str())
            {
                found.add(Lang::Dart, "pub", &entry.key);
            }
        }
    } else if file.has_name("Cargo.toml") {
        cargo_dependencies(text, &mut found);
    } else if file.has_name("pom.xml") {
        maven_dependencies(text, &mut found);
    } else if file.has_name("build.gradle") || file.has_name("build.gradle.kts") {
        for name in gradle_names(text) {
            found.add(Lang::Java, "maven", &name);
        }
    } else {
        for name in xml_names(text) {
            found.add(Lang::Csharp, "nuget", &name);
        }
    }
    found
}

fn cargo_dependencies(text: &str, found: &mut Dependencies) {
    let Ok(root) = text.parse::<toml::Table>() else {
        return;
    };
    let table = |value: Option<&toml::Value>| value.and_then(toml::Value::as_table).cloned();
    if let Some(name) = table(root.get("package")).and_then(|p| p.get("name").cloned()) {
        found.own.extend(name.as_str().map(str::to_string));
    }
    let mut sections = vec![table(root.get("dependencies"))];
    for target in table(root.get("target")).into_iter().flatten() {
        sections.push(table(target.1.get("dependencies")));
    }
    for (key, spec) in sections.into_iter().flatten().flatten() {
        if spec.get("path").is_none() {
            let name = spec
                .get("package")
                .and_then(toml::Value::as_str)
                .unwrap_or(&key);
            found.add(Lang::Rust, "cargo", name);
        }
    }
}

/// `dependency` elements of a `pom.xml`, without those under
/// `dependencyManagement` and `plugin` and those of `test`, `provided` or
/// `import` scope.
fn maven_dependencies(text: &str, found: &mut Dependencies) {
    let Some(doc) = xml::parse(text) else {
        return;
    };
    let child = |node: roxmltree::Node<'_, '_>, name: &str| {
        node.children()
            .find(|c| c.is_element() && c.tag_name().name() == name)
            .and_then(|c| c.text())
            .map(|t| t.trim().to_string())
    };
    let root = doc.root_element();
    if let (Some(group), Some(artifact)) = (child(root, "groupId"), child(root, "artifactId")) {
        found.own.insert(format!("{group}.{artifact}"));
    }
    for node in doc.descendants().filter(|n| n.is_element()) {
        let managed = node.ancestors().any(|up| {
            matches!(
                up.tag_name().name(),
                "dependencyManagement" | "plugin" | "exclusions"
            )
        });
        if node.tag_name().name() != "dependency" || managed {
            continue;
        }
        let scope = child(node, "scope").unwrap_or_default();
        if matches!(scope.as_str(), "test" | "provided" | "import") {
            continue;
        }
        if let (Some(group), Some(artifact)) = (child(node, "groupId"), child(node, "artifactId")) {
            found.add(Lang::Java, "maven", &format!("{group}.{artifact}"));
        }
    }
}

/// `implementation("group:artifact:version")` and the like in a Gradle build
/// file, as `group.artifact`. Version catalogs and test configurations are not
/// read.
fn gradle_names(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = ["implementation", "api", "runtimeOnly", "compile"]
                .iter()
                .find_map(|word| line.strip_prefix(word))
                .filter(|rest| rest.starts_with([' ', '(']))?;
            let quoted = rest.split(['"', '\'']).nth(1)?;
            let mut parts = quoted.split(':');
            let (group, artifact) = (parts.next()?, parts.next()?);
            let plain = |part: &str| !part.is_empty() && !part.contains(['$', ' ', '/']);
            (plain(group) && plain(artifact)).then(|| format!("{group}.{artifact}"))
        })
        .collect()
}

pub(super) fn wants(file: &FileInput) -> bool {
    file.has_name("package.json")
        || file.has_name("build.gradle")
        || file.has_name("build.gradle.kts")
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

/// Records the hits of a declared name. Only the line of a hit's first import
/// is kept, so the file is searched once per kind and not once per name.
fn import_named(text: &str, name: &str, hits: Vec<Hit>, seen: &mut Seen) {
    if hits.iter().any(|hit| !seen.imports.contains(hit)) {
        seen.line = line_for(text, name);
    }
    for hit in hits {
        seen.import_of(hit);
    }
}

pub(super) fn read(file: &FileInput, text: &str, seen: &mut Seen) {
    if manifests::python::is_manifest(file) {
        for name in manifests::python::dependency_names(file, text) {
            let modules = python_modules(&name);
            let hits = modules.iter().flat_map(|m| name_hits(Lang::Python, m));
            import_named(text, &name, hits.collect(), seen);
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
    } else if file.has_name("build.gradle") || file.has_name("build.gradle.kts") {
        (Lang::Java, gradle_names(text))
    } else {
        (Lang::Csharp, xml_names(text))
    };
    for name in names {
        import_named(text, &name, name_hits(lang, &name), seen);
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
                && matches!(entry.parent(0), Some("dependencies" | "dev_dependencies"))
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
