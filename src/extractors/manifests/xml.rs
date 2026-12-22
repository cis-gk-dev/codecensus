//! Maven, Ivy and Ant files: all XML, read as a tree and never evaluated.

use std::collections::HashMap;

use roxmltree::{Document, Node, ParsingOptions};

use crate::extract::{FileInput, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, RegistrySource, RuntimeKind, Scope};

use super::model::{Links, Project, RawDep, RawRepo, RawRuntime};

/// Parses XML. DTDs are allowed (Ant files use them for entities); the parser
/// bounds entity expansion itself.
pub(in crate::extractors) fn parse(text: &str) -> Option<Document<'_>> {
    Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: true,
            nodes_limit: 1 << 20,
            ..ParsingOptions::default()
        },
    )
    .ok()
}

pub(super) fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

pub(super) fn children<'a, 'i>(
    node: Node<'a, 'i>,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

pub(super) fn text_of(node: Node<'_, '_>) -> Option<String> {
    let text: String = node.text()?.trim().to_string();
    (!text.is_empty()).then_some(text)
}

pub(super) fn child_text(node: Node<'_, '_>, name: &str) -> Option<String> {
    child(node, name).and_then(text_of)
}

fn maven_scope(text: Option<&str>) -> Scope {
    match text {
        None | Some("compile") => Scope::Compile,
        Some("provided") => Scope::Provided,
        Some("runtime") => Scope::Runtime,
        Some("test") => Scope::Test,
        Some("system") => Scope::System,
        Some("import") => Scope::Import,
        Some(_) => Scope::Other,
    }
}

/// Repositories declared anywhere in a Maven or settings file, except
/// `distributionManagement`, which is where the project publishes to.
fn maven_repos(root: Node<'_, '_>, source: RegistrySource) -> Vec<RawRepo> {
    root.descendants()
        .filter(|n| {
            n.is_element()
                && matches!(
                    n.tag_name().name(),
                    "repository" | "pluginRepository" | "mirror"
                )
                && !n.ancestors().any(|a| {
                    a.is_element()
                        && matches!(a.tag_name().name(), "distributionManagement" | "reporting")
                })
        })
        .filter_map(|n| child_text(n, "url"))
        .map(|url| RawRepo {
            kind: RegistryKind::from_url(&url),
            source,
        })
        .collect()
}

fn dependency_nodes<'a, 'i>(container: Option<Node<'a, 'i>>) -> impl Iterator<Item = Node<'a, 'i>> {
    container
        .into_iter()
        .flat_map(|c| c.children().filter(|n| n.is_element()))
        .filter(|n| n.tag_name().name() == "dependency")
}

fn maven_dep(node: Node<'_, '_>, role: DependencyRole) -> Option<RawDep> {
    let name = child_text(node, "artifactId")?;
    let scope_text = child_text(node, "scope");
    let scope = maven_scope(scope_text.as_deref());
    let imported = scope == Scope::Import && child_text(node, "type").as_deref() == Some("pom");
    Some(RawDep {
        features: 0,
        system: PackageSystem::Maven,
        role: if imported && role == DependencyRole::Managed {
            DependencyRole::Bom
        } else {
            role
        },
        scope,
        group: child_text(node, "groupId"),
        name,
        version: child_text(node, "version"),
    })
}

fn maven_plugins(root: Node<'_, '_>, project: &mut Project) {
    let Some(build) = child(root, "build") else {
        return;
    };
    let containers = [child(build, "plugins"), {
        child(build, "pluginManagement").and_then(|m| child(m, "plugins"))
    }];
    for plugins in containers.into_iter().flatten() {
        for plugin in children(plugins, "plugin") {
            let Some(name) = child_text(plugin, "artifactId") else {
                continue;
            };
            let group = child_text(plugin, "groupId")
                .unwrap_or_else(|| "org.apache.maven.plugins".to_string());
            if name == "maven-compiler-plugin" {
                if let Some(config) = child(plugin, "configuration") {
                    for (tag, kind) in [
                        ("source", RuntimeKind::Source),
                        ("target", RuntimeKind::Target),
                        ("release", RuntimeKind::Release),
                    ] {
                        if let Some(value) = child_text(config, tag) {
                            project.runtimes.push(RawRuntime { kind, value });
                        }
                    }
                }
            }
            project.deps.push(RawDep {
                features: 0,
                system: PackageSystem::Maven,
                role: DependencyRole::Plugin,
                scope: Scope::Other,
                group: Some(group),
                name,
                version: child_text(plugin, "version"),
            });
        }
    }
}

/// Resolves a Maven `module` or `relativePath` to a manifest: the path itself,
/// or a `pom.xml` in the directory it names.
fn pom_at(file: &FileInput, reference: &str) -> Option<crate::extract::FileKey> {
    file.resolve_relative(reference).or_else(|| {
        file.resolve_relative(&format!(
            "{}/pom.xml",
            reference.trim_end_matches(['/', '\\'])
        ))
    })
}

/// A `pom.xml`, or `None` when it is not a Maven project file.
pub(super) fn pom(file: &FileInput, text: &str) -> Option<Project> {
    let doc = parse(text)?;
    let root = doc.root_element();
    if root.tag_name().name() != "project" {
        return None;
    }
    let mut project = Project::new(BuildSystem::Maven);
    project.group = child_text(root, "groupId");
    project.artifact = child_text(root, "artifactId");
    project.version = child_text(root, "version");

    if let Some(parent) = child(root, "parent") {
        let relative = match child(parent, "relativePath") {
            None => Some("../pom.xml".to_string()),
            Some(node) => text_of(node),
        };
        project.parent = relative.and_then(|r| pom_at(file, &r));
        if let Some(name) = child_text(parent, "artifactId") {
            project.deps.push(RawDep {
                features: 0,
                system: PackageSystem::Maven,
                role: DependencyRole::Parent,
                scope: Scope::Other,
                group: child_text(parent, "groupId"),
                name,
                version: child_text(parent, "version"),
            });
        }
    }
    if let Some(modules) = child(root, "modules") {
        project.children = children(modules, "module")
            .filter_map(text_of)
            .filter_map(|m| pom_at(file, &m))
            .collect();
    }
    if let Some(properties) = child(root, "properties") {
        for property in properties.children().filter(|n| n.is_element()) {
            if let Some(value) = text_of(property) {
                project
                    .props
                    .insert(property.tag_name().name().to_string(), value);
            }
        }
    }
    for (property, kind) in [
        ("maven.compiler.source", RuntimeKind::Source),
        ("maven.compiler.target", RuntimeKind::Target),
        ("maven.compiler.release", RuntimeKind::Release),
        ("java.version", RuntimeKind::JavaVersionProperty),
    ] {
        if let Some(value) = project.props.get(property) {
            project.runtimes.push(RawRuntime {
                kind,
                value: value.clone(),
            });
        }
    }

    let managed = child(root, "dependencyManagement").and_then(|m| child(m, "dependencies"));
    for node in dependency_nodes(managed) {
        project
            .deps
            .extend(maven_dep(node, DependencyRole::Managed));
    }
    for node in dependency_nodes(child(root, "dependencies")) {
        project
            .deps
            .extend(maven_dep(node, DependencyRole::Dependency));
    }
    maven_plugins(root, &mut project);
    project.repos = maven_repos(root, RegistrySource::Project);
    Some(project)
}

/// A Maven `settings.xml`: its repositories and mirrors.
pub(super) fn maven_settings(text: &str) -> Option<Links> {
    let doc = parse(text)?;
    let root = doc.root_element();
    (root.tag_name().name() == "settings").then(|| Links {
        system: BuildSystem::Maven,
        repos: maven_repos(root, RegistrySource::Settings),
        root: None,
        children: Vec::new(),
        scopes: Vec::new(),
        runtimes: Vec::new(),
    })
}

/// An `ivy.xml`: its module and dependencies.
pub(super) fn ivy(text: &str) -> Option<Project> {
    let doc = parse(text)?;
    let root = doc.root_element();
    if root.tag_name().name() != "ivy-module" {
        return None;
    }
    let mut project = Project::new(BuildSystem::Ivy);
    if let Some(info) = child(root, "info") {
        project.group = info.attribute("organisation").map(str::to_string);
        project.artifact = info.attribute("module").map(str::to_string);
        project.version = info.attribute("revision").map(str::to_string);
    }
    if let Some(dependencies) = child(root, "dependencies") {
        for node in children(dependencies, "dependency") {
            let Some(name) = node.attribute("name") else {
                continue;
            };
            let conf = node
                .attribute("conf")
                .and_then(|c| c.split(['-', '>', ',', ';']).next())
                .map(str::trim);
            project.deps.push(RawDep {
                features: 0,
                system: PackageSystem::Maven,
                role: DependencyRole::Dependency,
                scope: match conf {
                    Some("test") => Scope::Test,
                    Some("runtime") => Scope::Runtime,
                    Some("provided") => Scope::Provided,
                    Some("compile") | Some("default") | Some("master") | None => Scope::Compile,
                    Some(_) => Scope::Other,
                },
                group: node.attribute("org").map(str::to_string),
                name: name.to_string(),
                version: node.attribute("rev").map(str::to_string),
            });
        }
    }
    Some(project)
}

/// An `ivysettings.xml`: the resolvers' repository roots.
pub(super) fn ivy_settings(text: &str) -> Option<Links> {
    let doc = parse(text)?;
    let root = doc.root_element();
    if root.tag_name().name() != "ivysettings" {
        return None;
    }
    let mut repos = Vec::new();
    for node in root.descendants().filter(|n| n.is_element()) {
        let kind = match node.tag_name().name() {
            "ibiblio" => Some(match node.attribute("root") {
                Some(url) => RegistryKind::from_url(url),
                None => RegistryKind::MavenCentral,
            }),
            "filesystem" => Some(RegistryKind::Local),
            "url" | "sftp" | "ssh" | "vfs" => Some(
                node.descendants()
                    .find_map(|n| n.attribute("pattern"))
                    .map_or(RegistryKind::Custom, RegistryKind::from_url),
            ),
            _ => None,
        };
        if let Some(kind) = kind {
            repos.push(RawRepo {
                kind,
                source: RegistrySource::Settings,
            });
        }
    }
    Some(Links {
        system: BuildSystem::Ivy,
        repos,
        root: None,
        children: Vec::new(),
        scopes: Vec::new(),
        runtimes: Vec::new(),
    })
}

/// An Ant `build.xml`: the `javac` levels and the sub-builds it calls.
pub(super) fn ant(file: &FileInput, text: &str) -> Option<Project> {
    let doc = parse(text)?;
    let root = doc.root_element();
    if root.tag_name().name() != "project" {
        return None;
    }
    let mut project = Project::new(BuildSystem::Ant);
    let mut props: HashMap<String, String> = HashMap::new();
    for node in root.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "property" => {
                if let (Some(name), Some(value)) = (node.attribute("name"), node.attribute("value"))
                {
                    props.insert(name.to_string(), value.to_string());
                }
            }
            "javac" => {
                for (attribute, kind) in [
                    ("source", RuntimeKind::Source),
                    ("target", RuntimeKind::Target),
                    ("release", RuntimeKind::Release),
                ] {
                    if let Some(value) = node.attribute(attribute) {
                        project.runtimes.push(RawRuntime {
                            kind,
                            value: value.to_string(),
                        });
                    }
                }
            }
            "ant" => {
                let dir = node.attribute("dir").unwrap_or(".");
                let build = node.attribute("antfile").unwrap_or("build.xml");
                let reference = format!("{}/{build}", dir.trim_end_matches(['/', '\\']));
                project.children.extend(file.resolve_relative(&reference));
            }
            _ => {}
        }
    }
    project.props = props;
    Some(project)
}
