//! Conservative C# build-scope classification for explicit legacy project
//! compile items.
//!
//! A non-SDK `.csproj` lists C# source files explicitly with `<Compile
//! Include="...">`. Files under that project directory that are absent from
//! the list are put outside active clone and function analysis, while the
//! inventory still records every scanned file. This is source classification,
//! never a build result: no MSBuild evaluation, restore, import or compiler is
//! run.
//!
//! Anything uncertain stays in active scope: SDK or default-item projects,
//! conditional compile items, wildcards, property references, remove/update or
//! exclude attributes, `Directory.Build.*` files, missing or unreadable project
//! files, and paths outside the scan root. A project is trusted only when its
//! visible compile list is explicit, unconditional and complete over its local
//! paths.

use std::collections::{BTreeSet, HashSet};

use roxmltree::{Document, Node, ParsingOptions};

/// Parsed compile scope of one `.csproj`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedProject {
    /// Explicit compile paths normalized relative to the scan root, lower-case
    /// for matching. Paths from an untrusted project are still kept so a file
    /// another project links stays active.
    pub(crate) explicit: BTreeSet<String>,
    /// True only for a non-SDK project whose compile list is explicit,
    /// unconditional and free of wildcards or unresolved references.
    pub(crate) trusted: bool,
}

impl ParsedProject {
    pub(crate) fn open() -> Self {
        Self {
            explicit: BTreeSet::new(),
            trusted: false,
        }
    }
}

/// One `.csproj` found in the walk. Every project is a barrier for the files
/// below it, even when it is unreadable or untrusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Project {
    pub(crate) root_index: usize,
    /// Project directory relative to its scan root, forward slashes, empty at
    /// the root.
    pub(crate) dir: String,
    pub(crate) explicit: BTreeSet<String>,
    pub(crate) trusted: bool,
}

/// All project data of one scan.
#[derive(Debug, Default)]
pub(crate) struct BuildScope {
    projects: Vec<Project>,
    explicit: HashSet<(usize, String)>,
}

impl BuildScope {
    pub(crate) fn add_project(&mut self, project: Project) {
        for path in &project.explicit {
            self.explicit.insert((project.root_index, path.clone()));
        }
        self.projects.push(project);
    }

    /// False only when this is a `.cs` file under a trusted explicit legacy
    /// project and no project of the root explicitly includes it. Every other
    /// file stays active: other languages, files outside any project, SDK or
    /// default projects, incomplete project data and conservative fallbacks.
    pub(crate) fn in_scope(
        &self,
        root_index: usize,
        dirs: &[String],
        rel: &str,
        is_csharp: bool,
    ) -> bool {
        if !is_csharp {
            return true;
        }
        let lower = rel.to_ascii_lowercase();
        if self.explicit.contains(&(root_index, lower)) {
            return true;
        }
        let mut nearest_depth = None;
        let mut nearest: Vec<&Project> = Vec::new();
        for project in &self.projects {
            if project.root_index != root_index || !is_under(&project.dir, dirs) {
                continue;
            }
            let depth = depth(&project.dir);
            match nearest_depth {
                None => {
                    nearest_depth = Some(depth);
                    nearest.push(project);
                }
                Some(current) if depth > current => {
                    nearest_depth = Some(depth);
                    nearest.clear();
                    nearest.push(project);
                }
                Some(current) if depth == current => nearest.push(project),
                _ => {}
            }
        }
        let Some(_) = nearest_depth else {
            return true;
        };
        nearest.iter().any(|project| !project.trusted)
    }
}

fn depth(dir: &str) -> usize {
    if dir.is_empty() {
        0
    } else {
        dir.split('/').count()
    }
}

fn is_under(project_dir: &str, dirs: &[String]) -> bool {
    if project_dir.is_empty() {
        return true;
    }
    let parts: Vec<&str> = project_dir.split('/').collect();
    parts.len() <= dirs.len() && parts.iter().zip(dirs).all(|(a, b)| a == b)
}

fn attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name().eq_ignore_ascii_case(name))
        .map(|a| a.value().trim())
        .filter(|v| !v.is_empty())
}

fn has_condition(node: Node<'_, '_>) -> bool {
    node.attributes()
        .any(|a| a.name().eq_ignore_ascii_case("Condition") && !a.value().trim().is_empty())
}

fn tag_is(node: Node<'_, '_>, name: &str) -> bool {
    node.is_element() && node.tag_name().name().eq_ignore_ascii_case(name)
}

fn ancestors_are_untrusted(node: Node<'_, '_>) -> bool {
    node.ancestors().any(|ancestor| {
        ancestor.is_element()
            && (matches!(
                ancestor.tag_name().name().to_ascii_lowercase().as_str(),
                "target" | "choose" | "when" | "otherwise"
            ) || has_condition(ancestor))
    })
}

/// Normalize one `Include` path relative to the project directory. Returns
/// `None` for an absolute path, a drive path, a path that leaves the scan root
/// or an empty path.
fn normalize_path(project_dir: &str, raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.contains('\0') || raw.contains(':') || raw.starts_with(['/', '\\']) {
        return None;
    }
    let mut parts: Vec<&str> = if project_dir.is_empty() {
        Vec::new()
    } else {
        project_dir.split('/').collect()
    };
    for segment in raw.split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/").to_ascii_lowercase())
}

fn has_expansion_or_wildcard(path: &str) -> bool {
    path.contains(['*', '?', '$', '@', '%'])
}

fn parse_sdk(root: Node<'_, '_>) -> bool {
    if attr(root, "Sdk").is_some() {
        return true;
    }
    if root.children().any(|child| tag_is(child, "Sdk")) {
        return true;
    }
    root.descendants()
        .filter(|n| tag_is(*n, "Import"))
        .any(|import| {
            if attr(import, "Sdk").is_some() {
                return true;
            }
            let Some(project) = attr(import, "Project") else {
                return false;
            };
            let lower = project.to_ascii_lowercase();
            lower.ends_with("sdk.props") || lower.ends_with("sdk.targets")
        })
}

fn parse_default_items(root: Node<'_, '_>) -> bool {
    root.descendants().any(|node| {
        node.is_element()
            && matches!(
                node.tag_name().name().to_ascii_lowercase().as_str(),
                "enabledefaultcompileitems" | "enabledefaultitems"
            )
            && node
                .text()
                .map(str::trim)
                .is_some_and(|value| value.eq_ignore_ascii_case("true") || value.contains('$'))
    })
}

/// Parse one `.csproj` document. `project_dir` is relative to its scan root
/// with forward slashes. `directory_build_present` is true when a
/// `Directory.Build.props` or `Directory.Build.targets` sits in the project
/// directory or an ancestor inside the same root.
pub(crate) fn parse_project(
    text: &str,
    project_dir: &str,
    directory_build_present: bool,
) -> ParsedProject {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: 1 << 20,
        ..ParsingOptions::default()
    };
    let Ok(document) = Document::parse_with_options(text, options) else {
        return ParsedProject::open();
    };
    let root = document.root_element();
    if !tag_is(root, "project") {
        return ParsedProject::open();
    }
    let mut trusted = !directory_build_present && !parse_sdk(root) && !parse_default_items(root);
    let mut explicit = BTreeSet::new();

    for node in root.descendants().filter(|n| tag_is(*n, "Compile")) {
        if ancestors_are_untrusted(node) {
            trusted = false;
        }
        for attribute in ["Remove", "Update", "Exclude"] {
            if attr(node, attribute).is_some() {
                trusted = false;
            }
        }
        let Some(include) = attr(node, "Include") else {
            trusted = false;
            continue;
        };
        let mut added = false;
        for raw in include.split(';') {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            if has_expansion_or_wildcard(raw) {
                trusted = false;
                continue;
            }
            match normalize_path(project_dir, raw) {
                Some(path) => {
                    explicit.insert(path);
                    added = true;
                }
                None => trusted = false,
            }
        }
        if !added {
            trusted = false;
        }
    }
    if explicit.is_empty() {
        trusted = false;
    }
    ParsedProject { explicit, trusted }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn explicit(paths: &[&str]) -> BTreeSet<String> {
        paths.iter().map(|p| (*p).to_string()).collect()
    }

    #[test]
    fn legacy_explicit_compile_items_are_trusted_and_normalized() {
        let project = r#"<Project ToolsVersion="14.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003">
          <ItemGroup>
            <Compile Include="Program.cs" />
            <Compile Include="Forms\Main.cs"><SubType>Form</SubType></Compile>
            <Compile Include="..\Shared\Linked.cs"><Link>Linked.cs</Link></Compile>
          </ItemGroup>
        </Project>"#;
        let parsed = parse_project(project, "src/app", false);
        assert!(parsed.trusted);
        assert_eq!(
            parsed.explicit,
            explicit(&[
                "src/app/program.cs",
                "src/app/forms/main.cs",
                "src/shared/linked.cs"
            ])
        );
    }

    #[test]
    fn sdk_projects_stay_open() {
        for project in [
            r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup /></Project>"#,
            r#"<Project><Sdk Name="Microsoft.NET.Sdk" /></Project>"#,
            r#"<Project><Import Project="Sdk.props" Sdk="Microsoft.NET.Sdk" /></Project>"#,
            r#"<Project><PropertyGroup><EnableDefaultCompileItems>true</EnableDefaultCompileItems></PropertyGroup></Project>"#,
        ] {
            assert!(!parse_project(project, "", false).trusted, "{project}");
        }
    }

    #[test]
    fn conditions_wildcards_and_other_implicit_forms_stay_open() {
        let cases = [
            r#"<Project><ItemGroup><Compile Include="A.cs" Condition="'$(X)'=='1'" /></ItemGroup></Project>"#,
            r#"<Project><ItemGroup Condition="'$(X)'=='1'"><Compile Include="A.cs" /></ItemGroup></Project>"#,
            r#"<Project><Target Name="T"><ItemGroup><Compile Include="A.cs" /></ItemGroup></Target></Project>"#,
            r#"<Project><Choose><When Condition="true"><ItemGroup><Compile Include="A.cs" /></ItemGroup></When></Choose></Project>"#,
            r#"<Project><ItemGroup><Compile Include="**\*.cs" /></ItemGroup></Project>"#,
            r#"<Project><ItemGroup><Compile Include="$(Source)\A.cs" /></ItemGroup></Project>"#,
            r#"<Project><ItemGroup><Compile Include="A.cs" Remove="A.cs" /></ItemGroup></Project>"#,
            r#"<Project><ItemGroup><Compile Update="A.cs" /></ItemGroup></Project>"#,
            r#"<Project><ItemGroup><Compile Remove="A.cs" /></ItemGroup></Project>"#,
            r#"<Project><ItemGroup /></Project>"#,
            r#"<Project><ItemGroup></Project>"#,
        ];
        for project in cases {
            assert!(!parse_project(project, "", false).trusted, "{project}");
        }
        assert!(
            !parse_project(
                r#"<Project><ItemGroup><Compile Include="A.cs" /></ItemGroup></Project>"#,
                "",
                true,
            )
            .trusted
        );
    }

    #[test]
    fn paths_outside_the_root_and_absolute_paths_stay_open() {
        for raw in [
            "..\\..\\..\\Out\\A.cs",
            "C:\\src\\A.cs",
            "\\src\\A.cs",
            "/src/A.cs",
        ] {
            let project =
                format!(r#"<Project><ItemGroup><Compile Include="{raw}" /></ItemGroup></Project>"#);
            let parsed = parse_project(&project, "src/app", false);
            assert!(!parsed.trusted, "{raw}");
        }
    }

    #[test]
    fn semicolon_lists_are_explicit() {
        let project =
            r#"<Project><ItemGroup><Compile Include="A.cs;B.cs" /></ItemGroup></Project>"#;
        let parsed = parse_project(project, "app", false);
        assert!(parsed.trusted);
        assert_eq!(parsed.explicit, explicit(&["app/a.cs", "app/b.cs"]));
    }

    #[test]
    fn untrusted_projects_keep_visible_explicit_paths_for_link_matching() {
        let project = r#"<Project><ItemGroup>
          <Compile Include="A.cs" Condition="'$(X)'=='1'" />
          <Compile Include="..\Shared\B.cs" />
        </ItemGroup></Project>"#;
        let parsed = parse_project(project, "app", false);
        assert!(!parsed.trusted);
        assert_eq!(parsed.explicit, explicit(&["app/a.cs", "shared/b.cs"]));
    }

    #[test]
    fn scope_selects_nearest_project_and_keeps_open_or_unknown_files_active() {
        let mut scope = BuildScope::default();
        scope.add_project(Project {
            root_index: 0,
            dir: "app".to_string(),
            explicit: explicit(&["app/main.cs", "shared/linked.cs"]),
            trusted: true,
        });
        scope.add_project(Project {
            root_index: 0,
            dir: "app/sdk".to_string(),
            explicit: BTreeSet::new(),
            trusted: false,
        });
        let dirs = |parts: &[&str]| parts.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert!(scope.in_scope(0, &dirs(&["app"]), "app/main.cs", true));
        assert!(scope.in_scope(0, &dirs(&["shared"]), "shared/linked.cs", true));
        assert!(!scope.in_scope(0, &dirs(&["app"]), "app/unused.cs", true));
        assert!(scope.in_scope(0, &dirs(&["app", "sdk"]), "app/sdk/unused.cs", true));
        assert!(scope.in_scope(0, &dirs(&["other"]), "other/unused.cs", true));
        assert!(scope.in_scope(0, &dirs(&["app"]), "app/unused.js", false));
        assert!(scope.in_scope(1, &dirs(&["app"]), "app/unused.cs", true));
    }
}
