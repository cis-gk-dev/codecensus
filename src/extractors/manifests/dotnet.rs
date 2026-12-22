//! .NET: project files, solutions, `Directory.*.props`, `packages.config` and
//! `nuget.config`. All XML (or, for a `.sln`, a line format), read as text and
//! never evaluated: no MSBuild, no restore, no import is followed. A property
//! is looked up only in the files the scan holds.
//!
//! - A project is SDK-style when its root has an `Sdk` attribute (or an `Sdk`
//!   element); otherwise it is legacy. Both are read for `PackageReference`,
//!   `ProjectReference`, the target framework(s), and `Reference` elements
//!   that point at a file instead of a package.
//! - A `ProjectReference` resolves, through `FileInput::resolve_relative`, to
//!   the manifest of the referenced project when the scan holds it. The path
//!   text is dropped.
//! - `Directory.Build.props` and `Directory.Packages.props` (central package
//!   management) are found by walking up from each project, nearest first. A
//!   `PackageReference` with no version reads its version from
//!   `Directory.Packages.props`.
//! - `nuget.config` is read for `packageSources` only; credentials sections
//!   are never read.

use roxmltree::Node;

use crate::extract::{FileInput, FileKey, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, RegistrySource, Scope};

use super::model::{Links, Project, RawDep, RawRepo};
use super::xml::{child_text, parse, text_of};

/// Project file extensions of .NET and the other MSBuild languages a solution
/// lists.
const PROJECT_EXTENSIONS: &[&str] = &[
    "csproj", "vbproj", "fsproj", "vcxproj", "sqlproj", "wixproj", "dcproj", "shproj", "njsproj",
    "pyproj", "proj",
];

/// How far above a project to look for `Directory.*.props`.
const MAX_LEVELS: usize = 12;

pub(super) fn is_project_file(file: &FileInput) -> bool {
    ["csproj", "vbproj", "fsproj"]
        .iter()
        .any(|ext| file.has_extension(ext))
}

pub(super) fn is_solution_file(file: &FileInput) -> bool {
    file.has_extension("sln") || file.has_extension("slnx")
}

pub(super) fn is_nuget_config(file: &FileInput) -> bool {
    [
        "nuget.config",
        "NuGet.Config",
        "NuGet.config",
        "Nuget.config",
    ]
    .iter()
    .any(|name| file.has_name(name))
}

/// An attribute by name, without regard to case (MSBuild is case-insensitive).
fn attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name().eq_ignore_ascii_case(name))
        .map(|a| a.value().trim())
        .filter(|v| !v.is_empty())
}

/// An attribute, or a child element of the same name: MSBuild accepts both
/// (`Version="1.0"` and `<Version>1.0</Version>`).
fn attr_or_child(node: Node<'_, '_>, name: &str) -> Option<String> {
    attr(node, name)
        .map(str::to_string)
        .or_else(|| child_text(node, name))
}

/// The nearest file named `name` in this directory or above.
fn nearest(file: &FileInput, name: &str) -> Option<FileKey> {
    (0..MAX_LEVELS).find_map(|level| {
        let mut reference = "../".repeat(level);
        reference.push_str(name);
        file.resolve_relative(&reference)
    })
}

fn properties(root: Node<'_, '_>, project: &mut Project) {
    for group in root
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "PropertyGroup")
    {
        for property in group.children().filter(|n| n.is_element()) {
            if project.props.len() >= 512 {
                return;
            }
            if let Some(value) = text_of(property) {
                project
                    .props
                    .entry(property.tag_name().name().to_string())
                    .or_insert(value);
            }
        }
    }
}

/// `PackageReference` and friends under any `ItemGroup`.
fn items<'a, 'i>(root: Node<'a, 'i>, tag: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    root.children()
        .filter(|n| n.is_element() && n.tag_name().name() == "ItemGroup")
        .flat_map(|group| group.children().filter(|n| n.is_element()))
        .filter(move |n| n.tag_name().name() == tag)
}

fn package_dep(node: Node<'_, '_>, role: DependencyRole, scope: Scope) -> Option<RawDep> {
    let name = attr(node, "Include")
        .or_else(|| attr(node, "Update"))
        .map(str::to_string)?;
    let version = attr_or_child(node, "VersionOverride").or_else(|| attr_or_child(node, "Version"));
    Some(RawDep {
        features: 0,
        system: PackageSystem::Nuget,
        role,
        scope,
        group: None,
        name,
        version,
    })
}

/// A `.csproj`, `.vbproj` or `.fsproj`, or `None` when it is not a project.
pub(super) fn project(file: &FileInput, text: &str) -> Option<Project> {
    let doc = parse(text)?;
    let root = doc.root_element();
    if root.tag_name().name() != "Project" {
        return None;
    }
    let sdk = attr(root, "Sdk").is_some()
        || root
            .children()
            .any(|n| n.is_element() && n.tag_name().name() == "Sdk");
    let mut project = Project::new(if sdk {
        BuildSystem::DotnetSdk
    } else {
        BuildSystem::DotnetLegacy
    });
    properties(root, &mut project);
    project.artifact = ["PackageId", "AssemblyName"]
        .iter()
        .find_map(|name| {
            project
                .props
                .get(*name)
                .filter(|v| !v.contains('$'))
                .cloned()
        })
        .or_else(|| Some(file.file_stem().to_string()));

    let is_test = project
        .props
        .get("IsTestProject")
        .is_some_and(|v| v.eq_ignore_ascii_case("true"));
    for node in items(root, "PackageReference") {
        let dev =
            attr_or_child(node, "PrivateAssets").is_some_and(|v| v.eq_ignore_ascii_case("all"));
        let scope = if is_test {
            Scope::Test
        } else if dev {
            Scope::Dev
        } else {
            Scope::Compile
        };
        if attr(node, "Update").is_some() && attr(node, "Include").is_none() {
            continue;
        }
        project
            .deps
            .extend(package_dep(node, DependencyRole::Dependency, scope));
    }
    for node in items(root, "ProjectReference") {
        project.references_declared += 1;
        if let Some(key) = attr(node, "Include").and_then(|path| file.resolve_relative(path)) {
            if !project.references.contains(&key) {
                project.references.push(key);
            }
        }
    }
    for node in items(root, "Reference") {
        // A reference that names a file outside a restored package.
        if let Some(hint) = child_text(node, "HintPath") {
            let lower = hint.to_ascii_lowercase();
            if !lower.contains("packages\\") && !lower.contains("packages/") {
                project.local_file_deps += 1;
            }
        }
    }

    for name in [
        "TargetFramework",
        "TargetFrameworks",
        "TargetFrameworkVersion",
    ] {
        if let Some(value) = project.props.get(name) {
            project.tfms.push(value.clone());
        }
    }
    if project.tfms.is_empty() {
        // Inherited from a `Directory.Build.props`, if the scan holds one.
        project.tfms.push("$(TargetFramework)".to_string());
        project.tfms.push("$(TargetFrameworks)".to_string());
    }

    project
        .inherits
        .extend(nearest(file, "Directory.Build.props"));
    project
        .inherits
        .extend(nearest(file, "Directory.Packages.props"));
    project
        .children
        .extend(file.resolve_relative("packages.config"));
    Some(project)
}

/// `Directory.Build.props` or `Directory.Packages.props`: properties and
/// package versions that the projects below inherit.
pub(super) fn props(text: &str) -> Option<Project> {
    let doc = parse(text)?;
    let root = doc.root_element();
    if root.tag_name().name() != "Project" {
        return None;
    }
    let mut project = Project::new(BuildSystem::DotnetProps);
    properties(root, &mut project);
    for node in items(root, "PackageVersion") {
        project
            .deps
            .extend(package_dep(node, DependencyRole::Managed, Scope::Other));
    }
    for node in items(root, "GlobalPackageReference") {
        project
            .deps
            .extend(package_dep(node, DependencyRole::Dependency, Scope::Dev));
    }
    for node in items(root, "PackageReference") {
        project.deps.extend(package_dep(
            node,
            DependencyRole::Dependency,
            Scope::Compile,
        ));
    }
    Some(project)
}

/// A legacy `packages.config`.
pub(super) fn packages_config(text: &str) -> Option<Project> {
    let doc = parse(text)?;
    let root = doc.root_element();
    if root.tag_name().name() != "packages" {
        return None;
    }
    let mut project = Project::new(BuildSystem::PackagesConfig);
    for node in root
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "package")
    {
        let Some(name) = attr(node, "id") else {
            continue;
        };
        let dev =
            attr(node, "developmentDependency").is_some_and(|v| v.eq_ignore_ascii_case("true"));
        project.deps.push(RawDep {
            features: 0,
            system: PackageSystem::Nuget,
            role: DependencyRole::Dependency,
            scope: if dev { Scope::Dev } else { Scope::Compile },
            group: None,
            name: name.to_string(),
            version: attr(node, "version").map(str::to_string),
        });
    }
    Some(project)
}

/// A `nuget.config`: the package sources, reduced to a kind.
pub(super) fn nuget_config(text: &str) -> Option<Links> {
    let doc = parse(text)?;
    let root = doc.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("configuration") {
        return None;
    }
    let sources = root
        .children()
        .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("packageSources"));
    let repos = sources
        .into_iter()
        .flat_map(|s| s.children().filter(|n| n.is_element()))
        .filter(|n| n.tag_name().name().eq_ignore_ascii_case("add"))
        .filter_map(|n| attr(n, "value"))
        .map(|url| RawRepo {
            kind: RegistryKind::from_url(url),
            source: RegistrySource::Settings,
        })
        .collect();
    Some(Links {
        system: BuildSystem::NugetConfig,
        repos,
        root: None,
        children: Vec::new(),
        scopes: Vec::new(),
        runtimes: Vec::new(),
    })
}

/// A `.sln` or `.slnx`: the projects it lists, as children where the scan
/// holds them.
pub(super) fn solution(file: &FileInput, text: &str) -> Project {
    let mut project = Project::new(BuildSystem::DotnetSolution);
    let mut add = |path: &str| {
        let lower = path.to_ascii_lowercase();
        let is_project = lower
            .rsplit_once('.')
            .is_some_and(|(_, ext)| PROJECT_EXTENSIONS.contains(&ext));
        if !is_project {
            return;
        }
        project.references_declared += 1;
        if let Some(key) = file.resolve_relative(path) {
            if !project.children.contains(&key) {
                project.children.push(key);
            }
        }
    };
    if file.has_extension("slnx") {
        if let Some(doc) = parse(text) {
            for node in doc
                .root_element()
                .descendants()
                .filter(|n| n.is_element() && n.tag_name().name() == "Project")
            {
                if let Some(path) = attr(node, "Path") {
                    add(path);
                }
            }
        }
    } else {
        for line in text.lines() {
            // Project("{type-guid}") = "Name", "relative\path.csproj", "{guid}"
            let line = line.trim();
            if !line.starts_with("Project(") {
                continue;
            }
            let Some((_, fields)) = line.split_once('=') else {
                continue;
            };
            let quoted: Vec<&str> = fields.split('"').skip(1).step_by(2).collect();
            if let Some(path) = quoted.get(1) {
                add(path);
            }
        }
    }
    project
}
