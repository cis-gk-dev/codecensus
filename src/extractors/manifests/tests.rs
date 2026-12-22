//! Readers and resolution on small manifests, with no identifiers involved.

use std::collections::HashMap;

use super::model::{Project, RawDep};
use super::resolve::Projects;
use super::{cargo, composer, dotnet, gradle, lock, npm, pubspec, python, split_jar_name, xml};
use crate::extract::{Dialect, FileInput, PackageSystem, RegistryKind, Spec};
use crate::report::{BuildSystem, DependencyRole, Platform, RuntimeKind, Scope, VersionStatus};

fn dep<'a>(project: &'a Project, name: &str) -> &'a RawDep {
    project
        .deps
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no dependency {name}"))
}

fn gradle_build(text: &str) -> Project {
    let file = FileInput::for_test("build.gradle", text);
    gradle::build(&file, false, text)
}

#[test]
fn pom_parent_and_modules_resolve_to_files_that_exist() {
    let tree = ["pom.xml", "a/pom.xml", "b/pom.xml", "b/sub/other.xml"];
    let child = r#"<project><parent><artifactId>p</artifactId></parent></project>"#;
    let file = FileInput::for_test_in(&tree, "a/pom.xml", child);
    let project = xml::pom(&file, child).unwrap();
    let root = FileInput::for_test_in(&tree, "pom.xml", "").key();
    assert_eq!(project.parent, Some(root));

    let parent = r#"<project><modules><module>a</module><module>b/sub/other.xml</module><module>gone</module></modules></project>"#;
    let file = FileInput::for_test_in(&tree, "pom.xml", parent);
    let project = xml::pom(&file, parent).unwrap();
    let keys: Vec<_> = ["a/pom.xml", "b/sub/other.xml"]
        .iter()
        .map(|p| FileInput::for_test_in(&tree, p, "").key())
        .collect();
    assert_eq!(project.children, keys);
}

#[test]
fn an_empty_relative_path_and_a_missing_parent_file_mean_no_parent() {
    let tree = ["pom.xml", "a/pom.xml"];
    let empty = r#"<project><parent><artifactId>p</artifactId><relativePath/></parent></project>"#;
    let file = FileInput::for_test_in(&tree, "a/pom.xml", empty);
    assert_eq!(xml::pom(&file, empty).unwrap().parent, None);

    let tree = ["a/pom.xml"];
    let file = FileInput::for_test_in(&tree, "a/pom.xml", empty);
    let missing = r#"<project><parent><artifactId>p</artifactId></parent></project>"#;
    assert_eq!(xml::pom(&file, missing).unwrap().parent, None);
}

#[test]
fn a_reference_cannot_leave_the_root_or_name_an_absolute_path() {
    let file = FileInput::for_test_in(&["pom.xml", "a/pom.xml"], "a/pom.xml", "");
    assert!(file.resolve_relative("../pom.xml").is_some());
    assert!(file.resolve_relative("../../pom.xml").is_none());
    assert!(file.resolve_relative("/pom.xml").is_none());
    assert!(file.resolve_relative("C:/pom.xml").is_none());
    assert!(file.resolve_relative("..\\pom.xml").is_some());
}

#[test]
fn pom_reads_dependencies_plugins_scopes_and_boms() {
    let text = r#"<?xml version="1.0"?>
<project xmlns="http://maven.apache.org/POM/4.0.0">
  <properties><maven.compiler.source>1.8</maven.compiler.source></properties>
  <dependencyManagement><dependencies>
    <dependency><groupId>g</groupId><artifactId>bom</artifactId><version>1</version><type>pom</type><scope>import</scope></dependency>
    <dependency><groupId>g</groupId><artifactId>managed</artifactId><version>2</version></dependency>
  </dependencies></dependencyManagement>
  <dependencies>
    <dependency><groupId>g</groupId><artifactId>lib</artifactId><scope>test</scope></dependency>
  </dependencies>
  <build><plugins><plugin><artifactId>maven-compiler-plugin</artifactId>
    <configuration><target>11</target></configuration></plugin></plugins></build>
  <distributionManagement><repository><url>https://publish.example</url></repository></distributionManagement>
  <repositories><repository><url>https://repo1.maven.org/maven2</url></repository></repositories>
</project>"#;
    let file = FileInput::for_test("pom.xml", text);
    let project = xml::pom(&file, text).unwrap();
    assert_eq!(dep(&project, "bom").role, DependencyRole::Bom);
    assert_eq!(dep(&project, "managed").role, DependencyRole::Managed);
    assert_eq!(dep(&project, "lib").scope, Scope::Test);
    let plugin = dep(&project, "maven-compiler-plugin");
    assert_eq!(plugin.group.as_deref(), Some("org.apache.maven.plugins"));
    let kinds: Vec<_> = project.runtimes.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [RuntimeKind::Source, RuntimeKind::Target]);
    assert_eq!(project.repos.len(), 1, "distributionManagement is not read");
    assert_eq!(project.repos[0].kind, RegistryKind::MavenCentral);
}

#[test]
fn a_pom_that_is_not_xml_fails_to_parse() {
    let file = FileInput::for_test("pom.xml", "<project>");
    assert!(xml::pom(&file, "<project>").is_none());
}

#[test]
fn gradle_reads_string_named_and_kotlin_dependencies() {
    let project = gradle_build(
        r#"
        dependencies {
            implementation 'a.b:one:1.0'
            api("a.b:two:2.0") { exclude group: 'x', module: 'y' }
            testImplementation group: 'a.b', name: 'three', version: '3.0'
            runtimeOnly "a.b:four:${fourVersion}", 'a.b:five'
            implementation platform('a.b:bom:9')
            implementation project(':other')
            implementation(project(":kts"))
            implementation files('libs/x.jar')
            implementation kotlin("stdlib")
            annotationProcessor 'a.b:proc:1'
        }
        "#,
    );
    assert_eq!(dep(&project, "one").scope, Scope::Compile);
    assert_eq!(dep(&project, "two").version.as_deref(), Some("2.0"));
    assert_eq!(dep(&project, "three").scope, Scope::Test);
    assert_eq!(dep(&project, "four").scope, Scope::Runtime);
    assert_eq!(dep(&project, "five").version, None);
    assert_eq!(dep(&project, "bom").role, DependencyRole::Bom);
    assert_eq!(dep(&project, "proc").scope, Scope::AnnotationProcessor);
    assert_eq!(
        dep(&project, "kotlin-stdlib").group.as_deref(),
        Some("org.jetbrains.kotlin")
    );
    assert!(project
        .deps
        .iter()
        .all(|d| d.name != "other" && d.name != "kts"));
    assert_eq!(project.local_file_deps, 1);
    assert!(project
        .deps
        .iter()
        .all(|d| d.system == PackageSystem::Maven));
}

#[test]
fn gradle_comments_and_strings_do_not_confuse_the_reader() {
    let project = gradle_build(
        r#"
        // implementation 'commented:out:1'
        /* implementation 'block:out:1' */
        dependencies {
            implementation 'real:one:1' // trailing 'not:a:dep'
            implementation "real:two:2"
        }
        "#,
    );
    let names: Vec<_> = project.deps.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["one", "two"]);
}

#[test]
fn gradle_repositories_reduce_to_kinds() {
    let project = gradle_build(
        r#"
        repositories {
            mavenCentral()
            google()
            maven { url 'https://repo.private.example/m' }
            maven { url = uri("https://jitpack.io") }
            maven("https://repo.spring.io/milestone")
            maven { url = uri(someVariable) }
            flatDir { dirs 'libs' }
            mavenLocal()
        }
        "#,
    );
    let kinds: Vec<_> = project.repos.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            RegistryKind::MavenCentral,
            RegistryKind::GoogleMaven,
            RegistryKind::Custom,
            RegistryKind::Jitpack,
            RegistryKind::Spring,
            RegistryKind::Custom,
            RegistryKind::Local,
            RegistryKind::MavenLocal,
        ]
    );
}

#[test]
fn gradle_reads_plugins_runtime_levels_and_group() {
    let project = gradle_build(
        r#"
        plugins {
            id 'java'
            id("org.springframework.boot") version "3.1.0"
            id 'x.y.z' version libs.versions.z
        }
        apply plugin: 'war'
        group = 'com.example'
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = '11'
        java { toolchain { languageVersion = JavaLanguageVersion.of(17) } }
        tasks.withType(JavaCompile) { options.release = 21 }
        "#,
    );
    assert_eq!(
        dep(&project, "org.springframework.boot").version.as_deref(),
        Some("3.1.0")
    );
    assert_eq!(
        dep(&project, "x.y.z").version.as_deref(),
        Some("$unresolved")
    );
    assert_eq!(dep(&project, "war").role, DependencyRole::Plugin);
    assert_eq!(project.group.as_deref(), Some("com.example"));
    let levels: Vec<_> = project
        .runtimes
        .iter()
        .map(|r| (r.kind, r.value.as_str()))
        .collect();
    assert_eq!(
        levels,
        [
            (RuntimeKind::Source, "1.8"),
            (RuntimeKind::Target, "11"),
            (RuntimeKind::Toolchain, "17"),
            (RuntimeKind::Release, "21"),
        ]
    );
}

#[test]
fn gradle_kotlin_dsl_reads_the_kotlin_plugin_targets_and_android_levels() {
    let project = gradle_build(
        r#"
        plugins {
            id("com.android.application")
            kotlin("android") version "1.9.22"
        }
        android {
            defaultConfig {
                minSdk = 24
                targetSdk = 34
            }
            kotlinOptions { jvmTarget = "17" }
        }
        kotlin { jvmToolchain(21) }
        tasks.withType<KotlinCompile> { compilerOptions.jvmTarget.set(JvmTarget.JVM_11) }
        dependencies {
            implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.7.3")
            testImplementation(kotlin("test"))
        }
        "#,
    );
    assert_eq!(
        dep(&project, "org.jetbrains.kotlin.android")
            .version
            .as_deref(),
        Some("1.9.22")
    );
    assert!(project
        .deps
        .iter()
        .any(|d| d.name == "kotlinx-coroutines-core"));
    let levels: Vec<_> = project
        .runtimes
        .iter()
        .map(|r| (r.kind, r.value.as_str()))
        .collect();
    assert_eq!(
        levels,
        [
            (RuntimeKind::KotlinVersion, "1.9.22"),
            (RuntimeKind::AndroidMinSdk, "24"),
            (RuntimeKind::AndroidTargetSdk, "34"),
            (RuntimeKind::KotlinJvmTarget, "17"),
            (RuntimeKind::Toolchain, "21"),
            (RuntimeKind::KotlinJvmTarget, "11"),
        ]
    );
}

#[test]
fn gradle_settings_lists_included_projects_that_have_a_build_file() {
    let tree = [
        "settings.gradle",
        "build.gradle",
        "a/build.gradle",
        "b/c/build.gradle.kts",
    ];
    let text = "include ':a', ':b:c', ':nobuild'\n";
    let file = FileInput::for_test_in(&tree, "settings.gradle", text);
    let links = gradle::settings(&file, false, text);
    let key = |p: &str| FileInput::for_test_in(&tree, p, "").key();
    assert_eq!(links.root, Some(key("build.gradle")));
    assert_eq!(
        links.children,
        [key("a/build.gradle"), key("b/c/build.gradle.kts")]
    );
}

#[test]
fn jar_names_split_at_the_first_dash_before_a_digit() {
    assert_eq!(
        split_jar_name("log4j-1.2.17"),
        Some(("log4j".into(), "1.2.17".into()))
    );
    assert_eq!(
        split_jar_name("spring-core-5.3.9"),
        Some(("spring-core".into(), "5.3.9".into()))
    );
    assert_eq!(split_jar_name("legacy"), None);
    assert_eq!(split_jar_name("ojdbc14"), None);
}

fn property_project(props: &[(&str, &str)], deps: Vec<RawDep>) -> Project {
    let mut project = Project::new(crate::report::BuildSystem::Maven);
    project.props = props
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    project.deps = deps;
    project
}

fn raw(name: &str, version: Option<&str>) -> RawDep {
    RawDep {
        features: 0,
        system: PackageSystem::Maven,
        role: DependencyRole::Dependency,
        scope: Scope::Compile,
        group: Some("g".into()),
        name: name.into(),
        version: version.map(str::to_string),
    }
}

#[test]
fn properties_resolve_through_the_parent_chain_and_nested_references() {
    let tree = ["pom.xml", "a/pom.xml"];
    let key = |p: &str| FileInput::for_test_in(&tree, p, "").key();
    let parent = property_project(&[("outer", "${inner}.RELEASE"), ("inner", "2.1")], vec![]);
    let mut child = property_project(
        &[],
        vec![
            raw("nested", Some("${outer}")),
            raw("missing", Some("${nope}")),
            raw("range", Some("[1.0,2.0)")),
            raw("dynamic", Some("1.+")),
            raw("plain", Some("1.0")),
            raw("odd", Some("1.0-ACME")),
        ],
    );
    child.parent = Some(key("pom.xml"));
    let props_files = HashMap::new();
    let graph = Projects::new(
        vec![&parent, &child],
        vec![key("pom.xml"), key("a/pom.xml")],
        &[],
        &props_files,
    );
    assert_eq!(graph.depth(1), 1);
    let status = |name: &str| {
        let declared = graph.declared_version(1, dep(&child, name));
        (
            declared.status,
            declared.value.map(|v| v.as_str().to_string()),
        )
    };
    assert_eq!(
        status("nested"),
        (VersionStatus::FromProperty, Some("2.1.RELEASE".into()))
    );
    assert_eq!(status("missing"), (VersionStatus::Unresolved, None));
    assert_eq!(status("range"), (VersionStatus::Range, None));
    assert_eq!(status("dynamic"), (VersionStatus::Range, None));
    assert_eq!(
        status("plain"),
        (VersionStatus::Literal, Some("1.0".into()))
    );
    assert_eq!(status("odd"), (VersionStatus::Literal, None));
}

#[test]
fn a_property_cycle_is_unresolved_not_an_endless_loop() {
    let project = property_project(
        &[("a", "${b}"), ("b", "${a}")],
        vec![raw("x", Some("${a}"))],
    );
    let props_files = HashMap::new();
    let key = FileInput::for_test("pom.xml", "").key();
    let graph = Projects::new(vec![&project], vec![key], &[], &props_files);
    assert_eq!(
        graph.declared_version(0, &project.deps[0]).status,
        VersionStatus::Unresolved
    );
}

fn file_in(tree: &[&str], path: &str, text: &str) -> FileInput {
    FileInput::for_test_in(tree, path, text)
}

fn key_of(tree: &[&str], path: &str) -> crate::extract::FileKey {
    file_in(tree, path, "").key()
}

#[test]
fn an_sdk_attribute_makes_a_project_sdk_style_and_the_rest_legacy() {
    let sdk = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net8.0</TargetFramework></PropertyGroup></Project>"#;
    let legacy = r#"<Project ToolsVersion="15.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003"><PropertyGroup><TargetFrameworkVersion>v4.5.2</TargetFrameworkVersion></PropertyGroup></Project>"#;
    let file = FileInput::for_test("a.csproj", sdk);
    let project = dotnet::project(&file, sdk).unwrap();
    assert_eq!(project.system, BuildSystem::DotnetSdk);
    assert_eq!(project.tfms, ["net8.0"]);
    let file = FileInput::for_test("a.vbproj", legacy);
    let project = dotnet::project(&file, legacy).unwrap();
    assert_eq!(project.system, BuildSystem::DotnetLegacy);
    assert_eq!(project.tfms, ["v4.5.2"]);
    assert!(dotnet::project(&file, "<configuration/>").is_none());
    assert!(dotnet::project(&file, "not xml").is_none());
}

#[test]
fn package_and_project_references_are_read_and_resolved_to_files_that_exist() {
    let tree = [
        "a/a.csproj",
        "b/b.csproj",
        "a/packages.config",
        "Directory.Build.props",
    ];
    let text = r#"<Project Sdk="Microsoft.NET.Sdk">
        <PropertyGroup><IsTestProject>true</IsTestProject></PropertyGroup>
        <ItemGroup>
          <PackageReference Include="Serilog" Version="3.1.1" />
          <PackageReference Include="Polly"><Version>[8.0,9.0)</Version></PackageReference>
          <PackageReference Include="NoVersion" />
          <ProjectReference Include="..\b\b.csproj" />
          <ProjectReference Include="..\gone\gone.csproj" />
        </ItemGroup>
        <ItemGroup>
          <Reference Include="Vendor"><HintPath>..\libs\Vendor.dll</HintPath></Reference>
          <Reference Include="FromPackage"><HintPath>..\packages\X.1.0\X.dll</HintPath></Reference>
        </ItemGroup></Project>"#;
    let file = file_in(&tree, "a/a.csproj", text);
    let project = dotnet::project(&file, text).unwrap();
    assert_eq!(project.deps.len(), 3);
    assert!(project.deps.iter().all(|d| d.scope == Scope::Test));
    assert_eq!(dep(&project, "Polly").version.as_deref(), Some("[8.0,9.0)"));
    assert_eq!(dep(&project, "NoVersion").version, None);
    assert_eq!(project.references, [key_of(&tree, "b/b.csproj")]);
    assert_eq!(project.references_declared, 2);
    assert_eq!(project.local_file_deps, 1);
    assert_eq!(project.children, [key_of(&tree, "a/packages.config")]);
    assert_eq!(project.inherits, [key_of(&tree, "Directory.Build.props")]);
}

#[test]
fn central_package_versions_and_inherited_properties_reach_the_project() {
    let tree = [
        "Directory.Packages.props",
        "Directory.Build.props",
        "src/a.csproj",
    ];
    let packages = r#"<Project><PropertyGroup><V>2.0.0</V></PropertyGroup><ItemGroup>
        <PackageVersion Include="serilog" Version="$(V)" /></ItemGroup></Project>"#;
    let build = r#"<Project><PropertyGroup><TargetFramework>net6.0</TargetFramework></PropertyGroup></Project>"#;
    let project_text = r#"<Project Sdk="Microsoft.NET.Sdk"><ItemGroup>
        <PackageReference Include="Serilog" /><PackageReference Include="Other" Version="1.0" />
        </ItemGroup></Project>"#;
    let central = dotnet::props(packages).unwrap();
    let props = dotnet::props(build).unwrap();
    let project =
        dotnet::project(&file_in(&tree, "src/a.csproj", project_text), project_text).unwrap();
    assert_eq!(project.inherits.len(), 2);
    let keys = tree.map(|p| key_of(&tree, p)).to_vec();
    let files = HashMap::new();
    let graph = Projects::new(vec![&central, &props, &project], keys, &[], &files);
    let declared = graph.declared_version(2, dep(&project, "Serilog"));
    assert_eq!(
        declared.status,
        VersionStatus::Managed,
        "NuGet ids ignore case"
    );
    assert_eq!(
        declared.value.map(|v| v.as_str().to_string()),
        Some("2.0.0".into())
    );
    assert_eq!(
        graph.declared_version(2, dep(&project, "Other")).status,
        VersionStatus::Literal
    );
    assert_eq!(
        graph.interpolate(2, "$(TargetFramework)"),
        Some("net6.0".into())
    );
    assert_eq!(graph.interpolate(2, "$(Nope)"), None);
}

#[test]
fn a_solution_lists_projects_and_ignores_solution_folders() {
    let tree = ["a.sln", "src/x/x.csproj", "src/y/y.fsproj", "b.slnx"];
    let sln = "Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"x\", \"src\\x\\x.csproj\", \"{1}\"\r\n\
               EndProject\r\n\
               Project(\"{FAE04EC0}\") = \"y\", \"src\\y\\y.fsproj\", \"{2}\"\r\nEndProject\r\n\
               Project(\"{2150E333}\") = \"Items\", \"Items\", \"{3}\"\r\nEndProject\r\n\
               Project(\"{FAE04EC0}\") = \"gone\", \"src\\gone\\gone.csproj\", \"{4}\"\r\nEndProject\r\n";
    let project = dotnet::solution(&file_in(&tree, "a.sln", sln), sln);
    assert_eq!(project.system, BuildSystem::DotnetSolution);
    assert_eq!(project.references_declared, 3);
    assert_eq!(
        project.children,
        [
            key_of(&tree, "src/x/x.csproj"),
            key_of(&tree, "src/y/y.fsproj")
        ]
    );
    let slnx = r#"<Solution><Project Path="src/x/x.csproj" /><Folder Name="/f/"><Project Path="src/y/y.fsproj" /></Folder></Solution>"#;
    let project = dotnet::solution(&file_in(&tree, "b.slnx", slnx), slnx);
    assert_eq!(project.children.len(), 2);
}

#[test]
fn nuget_config_reduces_sources_to_kinds_and_never_reads_credentials() {
    let text = r#"<configuration><packageSources><clear/>
        <add key="a" value="https://api.nuget.org/v3/index.json"/>
        <add key="b" value="https://pkgs.example.internal/nuget"/>
        <add key="c" value="../local-feed"/></packageSources>
        <packageSourceCredentials><b><add key="ClearTextPassword" value="https://leak.example"/></b></packageSourceCredentials>
        </configuration>"#;
    let links = dotnet::nuget_config(text).unwrap();
    let kinds: Vec<_> = links.repos.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            RegistryKind::Nuget,
            RegistryKind::Custom,
            RegistryKind::Local
        ]
    );
    assert!(dotnet::nuget_config("<other/>").is_none());
}

#[test]
fn packages_config_marks_development_dependencies() {
    let text = r#"<packages><package id="A" version="1.0.0"/><package id="B" version="2.0" developmentDependency="true"/><package/></packages>"#;
    let project = dotnet::packages_config(text).unwrap();
    assert_eq!(project.deps.len(), 2);
    assert_eq!(dep(&project, "A").scope, Scope::Compile);
    assert_eq!(dep(&project, "B").scope, Scope::Dev);
}

#[test]
fn package_json_reads_every_dependency_kind_scopes_engines_and_workspaces() {
    let tree = [
        "package.json",
        "packages/a/package.json",
        "packages/b/package.json",
        "packages/b/nested/package.json",
        "apps/web/package.json",
        "package-lock.json",
        "yarn.lock",
    ];
    let text = r#"{"name":"@acme/root","dependencies":{"react":"^18","@acme/a":"workspace:*"},
        "devDependencies":{"vite":"~5.0"},"peerDependencies":{"p":">=1"},
        "optionalDependencies":{"o":"1.2.3"},"engines":{"node":">=18"},
        "workspaces":{"packages":["packages/*","apps/**","!packages/b"]},
        "publishConfig":{"registry":"https://npm.pkg.github.com/"}}"#;
    let project = npm::package(&file_in(&tree, "package.json", text), text).unwrap();
    assert_eq!(project.group.as_deref(), Some("@acme"));
    assert_eq!(project.artifact.as_deref(), Some("root"));
    let scopes: Vec<_> = project
        .deps
        .iter()
        .map(|d| (d.name.as_str(), d.scope))
        .collect();
    assert!(scopes.contains(&("react", Scope::Compile)));
    assert!(scopes.contains(&("vite", Scope::Dev)));
    assert!(scopes.contains(&("p", Scope::Peer)));
    assert!(scopes.contains(&("o", Scope::Optional)));
    let scoped = dep(&project, "a");
    assert_eq!(
        (scoped.group.as_deref(), scoped.system),
        (Some("@acme"), PackageSystem::Npm)
    );
    assert_eq!(project.engines.len(), 1);
    assert_eq!(project.repos[0].kind, RegistryKind::GithubPackages);
    assert_eq!(
        project.children,
        [
            key_of(&tree, "packages/a/package.json"),
            key_of(&tree, "packages/b/package.json"),
            key_of(&tree, "apps/web/package.json"),
        ],
        "`*` is one level; `!` negates nothing"
    );
    assert_eq!(
        project.locks,
        [
            key_of(&tree, "package-lock.json"),
            key_of(&tree, "yarn.lock")
        ]
    );
    assert!(npm::package(&file_in(&tree, "package.json", "[]"), "[]").is_none());
    assert!(npm::package(&file_in(&tree, "package.json", "{"), "{").is_none());
}

#[test]
fn a_workspace_pattern_cannot_leave_the_root_or_name_an_absolute_path() {
    let tree = [
        "a/package.json",
        "package.json",
        "x/package.json",
        "a/b/package.json",
    ];
    let file = file_in(&tree, "a/package.json", "");
    assert!(file.resolve_pattern("/x", "package.json").is_empty());
    assert!(file.resolve_pattern("../../x", "package.json").is_empty());
    assert!(file.resolve_pattern("!b", "package.json").is_empty());
    assert!(file.resolve_pattern("C:\\x", "package.json").is_empty());
    assert_eq!(
        file.resolve_pattern("../x", "package.json"),
        [key_of(&tree, "x/package.json")]
    );
    assert_eq!(
        file.resolve_pattern("*", "package.json"),
        [key_of(&tree, "a/b/package.json")]
    );
    assert_eq!(
        file.resolve_pattern("**", "package.json"),
        [
            key_of(&tree, "a/package.json"),
            key_of(&tree, "a/b/package.json")
        ]
    );
    assert!(file.resolve_pattern("b", "../package.json").is_empty());
}

#[test]
fn npmrc_and_yarnrc_yield_registry_kinds_only() {
    let npmrc = "registry=https://registry.npmjs.org/\n@acme:registry=https://npm.acme.example/\n\
                 //npm.acme.example/:_authToken=secret-token\n; comment\nalways-auth=true\n";
    let file = FileInput::for_test(".npmrc", npmrc);
    let kinds: Vec<_> = npm::config(&file, npmrc)
        .repos
        .iter()
        .map(|r| r.kind)
        .collect();
    assert_eq!(kinds, [RegistryKind::Npmjs, RegistryKind::Custom]);
    let yarnrc = "npmRegistryServer: \"https://registry.yarnpkg.com\"\nnpmScopes:\n  acme:\n    npmRegistryServer: \"https://npm.acme.example\"\n    npmAuthToken: secret\n";
    let file = FileInput::for_test(".yarnrc.yml", yarnrc);
    let kinds: Vec<_> = npm::config(&file, yarnrc)
        .repos
        .iter()
        .map(|r| r.kind)
        .collect();
    assert_eq!(kinds, [RegistryKind::Npmjs, RegistryKind::Custom]);
}

#[test]
fn pnpm_workspace_lists_members_of_the_package_json_beside_it() {
    let tree = [
        "pnpm-workspace.yaml",
        "package.json",
        "pkgs/a/package.json",
        "pkgs/b/package.json",
        "tools/package.json",
    ];
    let text =
        "packages:\n  - 'pkgs/*'\n  - \"!pkgs/b\"\n  - tools # the tools\nother:\n  - nope\n";
    let links = npm::pnpm_workspace(&file_in(&tree, "pnpm-workspace.yaml", text), text);
    assert_eq!(links.root, Some(key_of(&tree, "package.json")));
    assert_eq!(
        links.children,
        [
            key_of(&tree, "pkgs/a/package.json"),
            key_of(&tree, "pkgs/b/package.json"),
            key_of(&tree, "tools/package.json"),
        ]
    );
}

#[test]
fn composer_json_skips_platform_requirements_and_reads_repositories_as_kinds() {
    let tree = ["composer.json", "composer.lock"];
    let text = r#"{"name":"acme/app","require":{"php":">=8.1","ext-json":"*","lib-curl":"*","acme/lib":"^1.0","monolog/monolog":"^3"},
        "require-dev":{"phpunit/phpunit":"^10","php":"*"},
        "repositories":[{"type":"composer","url":"https://repo.packagist.org"},
          {"type":"vcs","url":"git@git.example:a/b.git"},{"type":"path","url":"../x"},
          {"type":"composer","url":"https://packages.example/"},{"type":"package","package":{}},{"packagist.org":false}]}"#;
    let project = composer::manifest(&file_in(&tree, "composer.json", text), text).unwrap();
    assert_eq!(
        (project.group.as_deref(), project.artifact.as_deref()),
        (Some("acme"), Some("app"))
    );
    let names: Vec<_> = project
        .deps
        .iter()
        .map(|d| (d.group.clone().unwrap(), d.name.clone(), d.scope))
        .collect();
    assert_eq!(names.len(), 3);
    assert!(names.contains(&("acme".into(), "lib".into(), Scope::Compile)));
    assert!(names.contains(&("phpunit".into(), "phpunit".into(), Scope::Dev)));
    assert_eq!(project.engines.len(), 1, "only the `require` php counts");
    let kinds: Vec<_> = project.repos.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            RegistryKind::Packagist,
            RegistryKind::Vcs,
            RegistryKind::Local,
            RegistryKind::Custom,
            RegistryKind::Custom
        ]
    );
    assert_eq!(project.locks, [key_of(&tree, "composer.lock")]);
}

#[test]
fn pubspec_reads_the_project_and_the_sdk_constraint_and_relates_the_lock() {
    let tree = ["pubspec.yaml", "pubspec.lock"];
    let text = "name: app\nversion: 1.2.3+4\nenvironment:\n  sdk: \">=3.0.0 <4.0.0\"\n  flutter: \">=3.10.0\"\ndependencies:\n  flutter:\n    sdk: flutter\n  http: ^1.0.0\n";
    let project = pubspec::manifest(&file_in(&tree, "pubspec.yaml", text), text).unwrap();
    assert_eq!(project.system, BuildSystem::Pub);
    assert_eq!(
        (project.artifact.as_deref(), project.version.as_deref()),
        (Some("app"), Some("1.2.3+4"))
    );
    let engines: Vec<_> = project
        .engines
        .iter()
        .map(|e| (e.platform, e.value.as_str()))
        .collect();
    assert_eq!(
        engines,
        [
            (Platform::Dart, ">=3.0.0 <4.0.0"),
            (Platform::Flutter, ">=3.10.0")
        ]
    );
    assert_eq!(project.locks, [key_of(&tree, "pubspec.lock")]);
    assert!(pubspec::manifest(&file_in(&tree, "pubspec.yaml", "x: 1\n"), "x: 1\n").is_none());
}

const PUBSPEC_DEPS: &str = r#"name: app
dependencies:
  flutter:
    sdk: flutter
  http: ^1.1.0
  provider:
    version: ">=6.0.0 <7.0.0"
  intl: any
  bare:
  mirror:
    hosted: https://pub.dev
    version: ^2.0.0
  internal:
    hosted:
      name: internal
      url: https://pub.acme.internal
    version: ^3.0.0
  remote:
    git:
      url: https://github.com/acme/remote.git
      ref: main
      path: sub/dir
  shorthand:
    git: https://github.com/acme/shorthand.git
  core:
    path: ../core
dev_dependencies:
  flutter_test:
    sdk: flutter
  build_runner: ^2.4.0
dependency_overrides:
  http: 1.2.0
flutter:
  uses-material-design: true
  assets:
    - assets/
"#;

#[test]
fn pubspec_reads_dependencies_scopes_and_every_source() {
    let tree = ["pubspec.yaml"];
    let project =
        pubspec::manifest(&file_in(&tree, "pubspec.yaml", PUBSPEC_DEPS), PUBSPEC_DEPS).unwrap();
    assert!(project
        .deps
        .iter()
        .all(|d| d.system == PackageSystem::Pub && d.group.is_none()));
    let find = |name: &str, scope: Scope| {
        project
            .deps
            .iter()
            .find(|d| d.name == name && d.scope == scope)
            .unwrap_or_else(|| panic!("no {name} in {scope:?}"))
    };
    let version = |name: &str| dep(&project, name).version.as_deref();

    assert_eq!(
        find("http", Scope::Compile).version.as_deref(),
        Some("^1.1.0")
    );
    assert_eq!(version("provider"), Some(">=6.0.0 <7.0.0"));
    assert_eq!(version("intl"), Some("any"));
    assert_eq!(version("bare"), None, "a null constraint is any version");
    assert_eq!(
        version("mirror"),
        Some("^2.0.0"),
        "pub.dev hosted is the registry"
    );
    assert_eq!(
        find("build_runner", Scope::Dev).version.as_deref(),
        Some("^2.4.0")
    );
    assert_eq!(find("flutter_test", Scope::Dev).version, None);

    // The SDK packages are public and carry no version.
    assert_eq!(find("flutter", Scope::Compile).version, None);

    // An override is a managed constraint, not a second dependency.
    let pinned = find("http", Scope::Other);
    assert_eq!(pinned.role, DependencyRole::Managed);
    assert_eq!(pinned.version.as_deref(), Some("1.2.0"));
    assert!(project
        .deps
        .iter()
        .filter(|d| d.role == DependencyRole::Dependency)
        .all(|d| matches!(d.scope, Scope::Compile | Scope::Dev)));

    // Git, path and a hosted server that is not pub.dev are not the public
    // package the key spells; the version carries no text of the source.
    for (name, text) in [
        ("remote", "git+https:"),
        ("shorthand", "git+https:"),
        ("internal", "registry+https://"),
        ("core", "file:"),
    ] {
        assert_eq!(version(name), Some(text), "{name}");
    }
    assert_eq!(Spec::parse(Dialect::Npm, "git+https:"), Spec::External);
    for marker in ["registry+https://", "https://"] {
        assert_eq!(Spec::parse(Dialect::Npm, marker), Spec::External);
    }
    assert_eq!(Spec::parse(Dialect::Npm, "file:"), Spec::Local);

    let kinds: Vec<_> = project.repos.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            RegistryKind::PubDev,
            RegistryKind::Custom,
            RegistryKind::Vcs,
            RegistryKind::Vcs,
            RegistryKind::Local,
        ],
        "one repository per dependency that names a source"
    );
}

#[test]
fn pubspec_dependencies_end_at_the_next_top_level_key() {
    let text = "name: app\ndependencies:\n  http: ^1.0.0\nflutter:\n  assets:\n    - a.png\nenvironment:\n  sdk: ^3.0.0\n";
    let tree = ["pubspec.yaml"];
    let project = pubspec::manifest(&file_in(&tree, "pubspec.yaml", text), text).unwrap();
    assert_eq!(project.deps.len(), 1);
    assert_eq!(project.engines.len(), 1);
}

#[test]
fn lockfiles_are_counted_without_reading_a_name() {
    use crate::report::LockfileKind::*;
    let count = |kind, text: &str| lock::read(kind, Some(text)).packages;
    let v3 = r#"{"lockfileVersion":3,"packages":{"":{},"node_modules/a":{},"node_modules/b":{}}}"#;
    assert_eq!(count(Npm, v3), 2);
    let v1 = r#"{"dependencies":{"a":{"dependencies":{"c":{}}},"b":{}}}"#;
    assert_eq!(count(Npm, v1), 3);
    assert_eq!(count(Npm, "not json"), 0);
    assert_eq!(
        count(Composer, r#"{"packages":[{},{}],"packages-dev":[{}]}"#),
        3
    );
    let classic = "# yarn lockfile v1\n\na@^1:\n  version \"1\"\n\n\"@s/b@^2\":\n  version \"2\"\n";
    let classic_parsed = lock::read(YarnClassic, Some(classic));
    assert_eq!(
        (classic_parsed.kind, classic_parsed.packages),
        (YarnClassic, 2)
    );
    let berry = "__metadata:\n  version: 6\n\n\"a@npm:^1\":\n  version: 1\n";
    let berry_parsed = lock::read(YarnClassic, Some(berry));
    assert_eq!((berry_parsed.kind, berry_parsed.packages), (YarnBerry, 1));
    let pnpm = "lockfileVersion: '6.0'\n\npackages:\n\n  /a@1.0.0:\n    resolution: {}\n  /b@2.0.0:\n    dev: true\nsnapshots:\n  x:\n";
    assert_eq!(count(Pnpm, pnpm), 2);
    let pub_lock = "packages:\n  http:\n    dependency: \"direct main\"\n    version: \"1.0.0\"\n  meta:\n    dependency: transitive\nsdks:\n  dart: \">=3.0.0 <4.0.0\"\n";
    assert_eq!(count(Pub, pub_lock), 2);
    assert_eq!(
        lock::read(Composer, None).packages,
        0,
        "an unreadable file is counted, not named"
    );
}

#[test]
fn the_package_version_grammar_gives_numbers_or_a_status_never_text() {
    let project = |system, version: &str| {
        let mut p = Project::new(BuildSystem::Npm);
        p.deps.push(RawDep {
            features: 0,
            system,
            role: DependencyRole::Dependency,
            scope: Scope::Compile,
            group: None,
            name: "x".into(),
            version: Some(version.into()),
        });
        p
    };
    let files = HashMap::new();
    let status = |system, version: &str| {
        let p = project(system, version);
        let graph = Projects::new(
            vec![&p],
            vec![FileInput::for_test("package.json", "").key()],
            &[],
            &files,
        );
        let d = graph.declared_version(0, &p.deps[0]);
        (
            d.status,
            d.value.map(|v| v.as_str().to_string()),
            d.min.map(|v| v.as_str().to_string()),
            d.max.map(|v| v.as_str().to_string()),
        )
    };
    use PackageSystem::{Npm, Nuget, Packagist};
    assert_eq!(status(Npm, "1.2.3").0, VersionStatus::Literal);
    assert_eq!(
        status(Npm, "^1.2.3"),
        (
            VersionStatus::Range,
            None,
            Some("1.2.3".into()),
            Some("2".into())
        )
    );
    assert_eq!(
        status(Npm, "~1.2.3"),
        (
            VersionStatus::Range,
            None,
            Some("1.2.3".into()),
            Some("1.3".into())
        )
    );
    assert_eq!(status(Npm, "workspace:*").0, VersionStatus::Local);
    assert_eq!(
        status(Npm, "git+https://github.com/acme/secret.git").0,
        VersionStatus::External
    );
    assert_eq!(
        status(Npm, "latest"),
        (VersionStatus::Range, None, None, None)
    );
    assert_eq!(
        status(Npm, "https://acme.example/secret.tgz").0,
        VersionStatus::External
    );
    assert_eq!(
        status(Npm, "1.2.3-acme-secret").0,
        VersionStatus::Unresolved
    );
    assert_eq!(status(Packagist, "~2.3").2, Some("2.3".into()));
    assert_eq!(
        status(Packagist, "dev-master as 1.0").0,
        VersionStatus::Range
    );
    assert_eq!(
        status(Nuget, "[1.0,2.0)"),
        (
            VersionStatus::Range,
            None,
            Some("1.0".into()),
            Some("2.0".into())
        )
    );
    assert_eq!(status(Nuget, "$(Missing)").0, VersionStatus::Unresolved);
    for text in ["secret-token", "ACME", "1.0.0-ACME", "@acme/x"] {
        for system in [Npm, Packagist, Nuget] {
            let (_, value, min, max) = status(system, text);
            for kept in [value, min, max].into_iter().flatten() {
                assert!(
                    kept.starts_with(|c: char| c.is_ascii_digit()),
                    "{system:?} {text}: {kept}"
                );
            }
        }
    }
}

const CARGO_APP: &str = r#"[package]
name = "app"
version = "0.3.1"
edition = "2021"
rust-version = "1.70"

[dependencies]
serde = { version = "1", features = ["derive", "rc"] }
tokio = "1.35"
json = { package = "serde_json", version = "=1.0.100" }
opt = { version = "0.1", optional = true }
core = { path = "../core" }
remote = { git = "https://github.com/acme/remote.git" }
private = { version = "2", registry = "acme" }
shared.workspace = true

[dev-dependencies]
insta = "1"

[build-dependencies]
cc = "1"

[target.'cfg(unix)'.dependencies]
libc = "0.2"

[registries.acme]
index = "https://crates.acme.internal/index"
"#;

#[test]
fn cargo_reads_dependencies_scopes_sources_and_features() {
    let tree = ["Cargo.toml", "Cargo.lock"];
    let project = cargo::manifest(&file_in(&tree, "Cargo.toml", CARGO_APP), CARGO_APP).unwrap();
    assert_eq!(project.system, BuildSystem::Cargo);
    assert_eq!(
        (project.artifact.as_deref(), project.version.as_deref()),
        (Some("app"), Some("0.3.1"))
    );
    assert_eq!(project.editions, ["2021"]);
    assert_eq!(project.engines.len(), 1);
    assert_eq!(project.engines[0].value, ">=1.70");
    assert_eq!(project.locks, [key_of(&tree, "Cargo.lock")]);
    assert!(project
        .deps
        .iter()
        .all(|d| d.system == PackageSystem::Cargo));

    assert_eq!(dep(&project, "serde").features, 2);
    assert_eq!(dep(&project, "tokio").features, 0);
    assert_eq!(
        dep(&project, "serde_json").version.as_deref(),
        Some("=1.0.100")
    );
    assert_eq!(dep(&project, "opt").scope, Scope::Optional);
    assert_eq!(dep(&project, "insta").scope, Scope::Dev);
    assert_eq!(dep(&project, "cc").scope, Scope::Other);
    assert_eq!(dep(&project, "libc").scope, Scope::Compile);
    assert_eq!(dep(&project, "core").version.as_deref(), Some("file:"));
    assert_eq!(
        dep(&project, "remote").version.as_deref(),
        Some("git+https:")
    );
    assert_eq!(
        dep(&project, "private").version.as_deref(),
        Some("registry+https://"),
        "a custom registry holds no public crate"
    );
    assert_eq!(dep(&project, "shared").version, None);
    let kinds: Vec<_> = project.repos.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [RegistryKind::Local, RegistryKind::Custom, RegistryKind::Vcs]
    );
}

fn python_project(tree: &[&str], path: &str, text: &str) -> Option<Project> {
    python::manifest(&file_in(tree, path, text), text)
}

fn declared(project: &Project) -> Vec<(String, Scope, Option<String>)> {
    project
        .deps
        .iter()
        .map(|d| (d.name.clone(), d.scope, d.version.clone()))
        .collect()
}

#[test]
fn pyproject_reads_pep_621_groups_and_the_build_system() {
    let tree = ["pyproject.toml", "uv.lock", "poetry.lock"];
    let text = r#"
[build-system]
requires = ["setuptools>=61", "wheel"]

[project]
name = "My_App"
version = "1.2.3"
requires-python = ">=3.9,<4"
dependencies = ["Django>=4.2", "requests[socks] (>=2.0) ; python_version < '3.12'", "internal-lib @ https://x.example/lib.whl", "local-lib @ file:///tmp/x"]

[project.optional-dependencies]
postgres = ["psycopg2-binary"]
test = ["pytest>=7"]

[dependency-groups]
dev = ["ruff"]
docs = ["sphinx", {include-group = "dev"}]

[tool.uv]
dev-dependencies = ["mypy"]
index-url = "https://pypi.org/simple"

[tool.uv.sources]
internal-lib = { git = "https://example.com/x.git" }

[[tool.uv.index]]
url = "https://pkgs.acme.internal/simple"
"#;
    let project = python_project(&tree, "pyproject.toml", text).unwrap();
    assert_eq!(project.system, BuildSystem::Pyproject);
    assert_eq!(
        (project.artifact.as_deref(), project.version.as_deref()),
        (Some("my-app"), Some("1.2.3"))
    );
    assert_eq!(project.engines.len(), 1);
    assert_eq!(project.engines[0].dialect, Dialect::Python);
    assert_eq!(project.engines[0].value, ">=3.9,<4");
    let by_name = |n: &str| dep(&project, n);
    assert_eq!(by_name("django").scope, Scope::Compile);
    assert_eq!(by_name("django").version.as_deref(), Some(">=4.2"));
    assert_eq!(by_name("requests").version.as_deref(), Some(">=2.0"));
    assert_eq!(by_name("local-lib").version.as_deref(), Some("file:"));
    assert_eq!(
        by_name("internal-lib").version.as_deref(),
        Some("git+https:")
    );
    assert_eq!(by_name("psycopg2-binary").scope, Scope::Optional);
    assert_eq!(by_name("pytest").scope, Scope::Test);
    assert_eq!(by_name("ruff").scope, Scope::Dev);
    assert_eq!(by_name("sphinx").scope, Scope::Dev);
    assert_eq!(by_name("mypy").scope, Scope::Dev);
    assert_eq!(by_name("setuptools").role, DependencyRole::BuildScript);
    assert_eq!(by_name("wheel").scope, Scope::Other);
    let kinds: Vec<_> = project.repos.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [RegistryKind::Pypi, RegistryKind::Custom, RegistryKind::Vcs]
    );
    assert_eq!(
        project.locks,
        [key_of(&tree, "poetry.lock"), key_of(&tree, "uv.lock")]
    );
}

#[test]
fn cargo_workspaces_list_members_and_manage_versions() {
    let tree = [
        "Cargo.toml",
        "crates/a/Cargo.toml",
        "crates/b/Cargo.toml",
        "crates/skip/Cargo.toml",
    ];
    let root = r#"[workspace]
members = ["crates/*"]
exclude = ["crates/skip"]

[workspace.package]
edition = "2018"
rust-version = "1.60"

[workspace.dependencies]
shared = "1.2"
"#;
    let member = "[package]\nname = \"a\"\nedition.workspace = true\n[dependencies]\nshared.workspace = true\n";
    let root_file = file_in(&tree, "Cargo.toml", root);
    let top = cargo::manifest(&root_file, root).unwrap();
    assert_eq!(top.artifact, None, "a virtual workspace has no name");
    assert_eq!(top.editions, ["2018"]);
    assert_eq!(top.engines[0].value, ">=1.60");
    let expected: Vec<_> = ["crates/a/Cargo.toml", "crates/b/Cargo.toml"]
        .iter()
        .map(|p| key_of(&tree, p))
        .collect();
    assert_eq!(top.children, expected);
    assert_eq!(top.deps[0].role, DependencyRole::Managed);

    let child = cargo::manifest(&file_in(&tree, "crates/a/Cargo.toml", member), member).unwrap();
    assert!(
        child.editions.is_empty(),
        "an inherited edition is not its own"
    );
    let keys = vec![
        key_of(&tree, "Cargo.toml"),
        key_of(&tree, "crates/a/Cargo.toml"),
    ];
    let files = HashMap::new();
    let graph = Projects::new(vec![&top, &child], keys, &[], &files);
    let declared = graph.declared_version(1, &child.deps[0]);
    assert_eq!(
        declared.status,
        VersionStatus::Range,
        "a managed requirement is still a range"
    );
    assert_eq!(
        declared.min.map(|v| v.as_str().to_string()),
        Some("1.2".into())
    );
    assert_eq!(
        declared.max.map(|v| v.as_str().to_string()),
        Some("2".into())
    );
}

#[test]
fn pyproject_reads_poetry_dependencies_groups_and_sources() {
    let text = r#"
[tool.poetry]
name = "svc"
version = "0.1.0"

[tool.poetry.dependencies]
python = "^3.10"
fastapi = "^0.110"
numpy = { version = ">=1.26", optional = true }
mine = { path = "../mine" }
fork = { git = "https://github.com/a/b.git" }

[tool.poetry.group.test.dependencies]
pytest = "*"

[tool.poetry.group.lint.dependencies]
Flake8 = "^7"

[tool.poetry.dev-dependencies]
black = "*"

[[tool.poetry.source]]
name = "private"
url = "https://pypi.acme.internal/simple"
"#;
    let tree = ["pyproject.toml"];
    let project = python_project(&tree, "pyproject.toml", text).unwrap();
    assert_eq!(project.artifact.as_deref(), Some("svc"));
    assert_eq!(project.engines[0].value, "^3.10");
    assert!(project.deps.iter().all(|d| d.name != "python"));
    assert_eq!(
        declared(&project),
        [
            ("fastapi".into(), Scope::Compile, Some("^0.110".into())),
            ("fork".into(), Scope::Compile, Some("git+https:".into())),
            ("mine".into(), Scope::Compile, Some("file:".into())),
            ("numpy".into(), Scope::Optional, Some(">=1.26".into())),
            ("black".into(), Scope::Dev, Some("*".into())),
            ("flake8".into(), Scope::Dev, Some("^7".into())),
            ("pytest".into(), Scope::Test, Some("*".into())),
        ]
    );
    assert!(project.repos.iter().any(|r| r.kind == RegistryKind::Custom));
}

#[test]
fn a_pyproject_that_only_configures_tools_is_not_a_project() {
    let text = "[tool.black]\nline-length = 100\n";
    assert!(python_project(&["pyproject.toml"], "pyproject.toml", text).is_none());
    assert!(python_project(&["pyproject.toml"], "pyproject.toml", "= not toml").is_none());
}

#[test]
fn a_named_direct_reference_in_requirements_is_a_dependency() {
    let text = "acme-tool @ https://files.example.internal/acme_tool-1.0.whl\n";
    let project = python_project(&["requirements.txt"], "requirements.txt", text).unwrap();
    let names: Vec<String> = declared(&project).into_iter().map(|d| d.0).collect();
    assert_eq!(names, ["acme-tool"]);
}

#[test]
fn requirements_files_scope_by_name_and_read_every_kind_of_line() {
    let text = "# base\n-r base.txt\n--index-url https://pypi.org/simple\n--extra-index-url=https://pypi.acme.internal/simple\n\
Django==4.2.1 --hash=sha256:abc \\\n    --hash=sha256:def\nrequests>=2,<3  # http\nnumpy ; python_version>'3'\n\
git+https://example.com/x.git#egg=Private_Pkg\n-e ./vendor/thing\n-e git+https://example.com/y.git#egg=other\n./local/path\nhttps://example.com/z.whl\n";
    let tree = [
        "requirements.txt",
        "requirements-dev.txt",
        "requirements-test.txt",
        "requirements-lint.txt",
        "requirements/test.txt",
    ];
    let project = python_project(&tree, "requirements.txt", text).unwrap();
    assert_eq!(project.system, BuildSystem::Requirements);
    assert_eq!(
        declared(&project),
        [
            ("django".into(), Scope::Compile, Some("==4.2.1".into())),
            ("requests".into(), Scope::Compile, Some(">=2,<3".into())),
            ("numpy".into(), Scope::Compile, None),
            (
                "private-pkg".into(),
                Scope::Compile,
                Some("git+https:".into())
            ),
            ("other".into(), Scope::Compile, Some("git+https:".into())),
        ]
    );
    assert_eq!(project.local_file_deps, 2);
    let kinds: Vec<_> = project.repos.iter().map(|r| r.kind).collect();
    assert!(kinds.contains(&RegistryKind::Pypi) && kinds.contains(&RegistryKind::Custom));

    let dev = python_project(&tree, "requirements-dev.txt", "pytest\n").unwrap();
    assert_eq!(dev.deps[0].scope, Scope::Dev);
    let test = python_project(&tree, "requirements-test.txt", "pytest\n").unwrap();
    assert_eq!(test.deps[0].scope, Scope::Test);
    let lint = python_project(&tree, "requirements-lint.txt", "ruff\n").unwrap();
    assert_eq!(lint.deps[0].scope, Scope::Dev);
    let nested = python_project(&tree, "requirements/test.txt", "pytest\n").unwrap();
    assert_eq!(nested.deps[0].scope, Scope::Test);
}

#[test]
fn file_url_entries_are_local_and_nameless_vcs_lines_keep_their_registry() {
    let tree = ["requirements.txt"];
    let text = "-e file:///opt/vendor/thing#egg=thing\n-e git+https://example.com/noname.git\n";
    let project = python_project(&tree, "requirements.txt", text).unwrap();
    // `file:///abs/path` is a local source, like `file:../rel` and `./path`.
    assert_eq!(dep(&project, "thing").version.as_deref(), Some("file:"));
    assert_eq!(project.local_file_deps, 1);
    // A git reference without `#egg=` names no package, but its registry is
    // still recorded.
    let names: Vec<String> = declared(&project).into_iter().map(|d| d.0).collect();
    assert_eq!(names, ["thing"]);
    let kinds: Vec<_> = project.repos.iter().map(|r| r.kind).collect();
    assert!(kinds.contains(&RegistryKind::Local));
    assert!(kinds.contains(&RegistryKind::Vcs));
}

#[test]
fn a_dependency_pinned_to_a_private_index_moves_off_the_public_registry() {
    let pyproject = "[project]\nname = \"app\"\ndependencies = [\"django>=4.2\", \"flask\"]\n\n\
[tool.uv.sources]\ndjango = { index = \"company\" }\nflask = { index = \"public\" }\nunknown = { index = \"not-in-this-file\" }\n\n\
[[tool.uv.index]]\nname = \"company\"\nurl = \"https://pkgs.acme.internal/simple\"\n\n\
[[tool.uv.index]]\nname = \"public\"\nurl = \"https://pypi.org/simple\"\n";
    let project = python_project(&["pyproject.toml"], "pyproject.toml", pyproject).unwrap();
    assert_eq!(
        dep(&project, "django").version.as_deref(),
        Some("registry+https://")
    );
    // A source on the public PyPI index stays public.
    assert_eq!(dep(&project, "flask").version, None);
    assert!(project.repos.iter().any(|r| r.kind == RegistryKind::Custom));

    let pipfile = "[[source]]\nurl = \"https://pypi.org/simple\"\nname = \"pypi\"\n\n\
[[source]]\nurl = \"https://pkgs.acme.internal/simple\"\nname = \"company\"\n\n\
[packages]\nrequests = {version = \"==2.31.0\", index = \"company\"}\nflask = {version = \">=2\", index = \"pypi\"}\n\
django = {index = \"missing-from-sources\"}\n";
    let project = python_project(&["Pipfile"], "Pipfile", pipfile).unwrap();
    assert_eq!(
        dep(&project, "requests").version.as_deref(),
        Some("registry+https://")
    );
    // On the public index the declared version is kept.
    assert_eq!(dep(&project, "flask").version.as_deref(), Some(">=2"));
    // An index name the Pipfile does not define counts as private.
    assert_eq!(
        dep(&project, "django").version.as_deref(),
        Some("registry+https://")
    );
}

#[test]
fn setup_cfg_and_pipfile_are_read_as_data() {
    let cfg = "[metadata]\nname = Legacy_Pkg\nversion = 2.0\n\n[options]\npython_requires = >=3.7\ninstall_requires =\n    six\n    attrs>=20  # pinned\nsetup_requires = wheel\ntests_require = pytest\n\n[options.extras_require]\ntest = mock\nfull =\n    pandas\n\n[flake8]\nmax-line-length = 100\n";
    let tree = ["setup.cfg"];
    let project = python_project(&tree, "setup.cfg", cfg).unwrap();
    assert_eq!(project.system, BuildSystem::SetupCfg);
    assert_eq!(project.artifact.as_deref(), Some("legacy-pkg"));
    assert_eq!(project.engines[0].value, ">=3.7");
    assert_eq!(
        declared(&project),
        [
            ("six".into(), Scope::Compile, None),
            ("attrs".into(), Scope::Compile, Some(">=20".into())),
            ("wheel".into(), Scope::Other, None),
            ("pytest".into(), Scope::Test, None),
            ("mock".into(), Scope::Test, None),
            ("pandas".into(), Scope::Optional, None),
        ]
    );
    assert!(python_project(&tree, "setup.cfg", "[flake8]\nx = 1\n").is_none());

    let pipfile = "[[source]]\nurl = \"https://pypi.org/simple\"\nname = \"pypi\"\n\n[packages]\nrequests = \"*\"\nflask = {version = \">=2\", extras = [\"async\"]}\nlocal = {path = \".\", editable = true}\n\n[dev-packages]\npytest = \"*\"\n\n[requires]\npython_version = \"3.11\"\n";
    let tree = ["Pipfile", "Pipfile.lock"];
    let project = python_project(&tree, "Pipfile", pipfile).unwrap();
    assert_eq!(project.system, BuildSystem::Pipenv);
    assert_eq!(project.engines[0].value, "3.11");
    assert_eq!(project.locks, [key_of(&tree, "Pipfile.lock")]);
    assert_eq!(
        declared(&project),
        [
            ("flask".into(), Scope::Compile, Some(">=2".into())),
            ("local".into(), Scope::Compile, Some("file:".into())),
            ("requests".into(), Scope::Compile, Some("*".into())),
            ("pytest".into(), Scope::Dev, Some("*".into())),
        ]
    );
}

#[test]
fn a_cargo_toml_without_package_or_workspace_is_not_a_project() {
    let tree = ["Cargo.toml"];
    let text = "[dependencies]\nx = \"1\"\n";
    assert!(cargo::manifest(&file_in(&tree, "Cargo.toml", text), text).is_none());
    assert!(cargo::manifest(&file_in(&tree, "Cargo.toml", "= broken"), "= broken").is_none());
}

#[test]
fn cargo_lock_counts_the_pinned_packages_not_the_workspace_crates() {
    let text = "version = 3\n\n[[package]]\nname = \"app\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"x\"\n\n[[package]]\nname = \"g\"\nsource = \"git+https://example.com/g\"\n";
    assert_eq!(
        lock::read(crate::report::LockfileKind::Cargo, Some(text)).packages,
        2
    );
}

#[test]
fn python_manifest_names_are_found_by_convention() {
    let wants = |path: &str| python::is_manifest(&FileInput::for_test(path, "x"));
    for path in [
        "pyproject.toml",
        "setup.cfg",
        "Pipfile",
        "requirements.txt",
        "requirements-dev.txt",
        "dev-requirements.txt",
        "requirements.in",
        "requirements/base.txt",
        "docker/requirements_test.txt",
    ] {
        assert!(wants(path), "{path}");
    }
    for path in [
        "notes.txt",
        "setup.py",
        "robots.txt",
        "docs/requirements.md",
    ] {
        assert!(!wants(path), "{path}");
    }
}

#[test]
fn python_lockfiles_are_counted() {
    use crate::report::LockfileKind::*;
    let count = |kind, text: &str| lock::read(kind, Some(text)).packages;
    let toml = "version = 1\n\n[[package]]\nname = \"a\"\n\n[[package]]\nname = \"b\"\n\n[package.dependencies]\nx = 1\n";
    assert_eq!(count(Poetry, toml), 2);
    assert_eq!(count(Uv, toml), 2);
    let pipenv = r#"{"_meta":{},"default":{"a":{},"b":{}},"develop":{"c":{}}}"#;
    assert_eq!(count(Pipenv, pipenv), 3);
    assert_eq!(count(Pipenv, "not json"), 0);
}

const PACKAGE_SWIFT: &str = r#"// swift-tools-version: 5.9
// .package(url: "https://github.com/commented/out.git", from: "1.0.0")
import PackageDescription

let package = Package(
    name: "Shop",
    platforms: [.iOS(.v15), .macOS(.v10_15), .visionOS("1.0")],
    dependencies: [
        .package(url: "https://github.com/Alamofire/Alamofire.git", from: "5.8.0"),
        .package(url: "git@github.com:pointfreeco/swift-composable-architecture.git", .upToNextMinor(from: "1.7.0")),
        .package(url: "https://token:x@git.internal.example/team/Billing.git", exact: "2.1.0"),
        .package(url: "https://github.com/acme/Fork", branch: "main"),
        .package(url: "https://github.com/vapor/vapor", "4.0.0"..<"5.0.0"),
        .package(path: "../Core"),
    ],
    targets: [
        .target(name: "Shop", dependencies: [.product(name: "Alamofire", package: "Alamofire")]),
        .testTarget(name: "ShopTests", dependencies: ["Shop"]),
    ]
)
"#;

#[test]
fn package_swift_reads_name_platforms_and_dependencies() {
    use crate::report::Platform;
    let file = FileInput::for_test("Package.swift", PACKAGE_SWIFT);
    assert!(super::swift::is_manifest(&file));
    let project = super::swift::manifest(&file, PACKAGE_SWIFT).unwrap();
    assert_eq!(project.system, BuildSystem::SwiftPm);
    assert_eq!(project.artifact.as_deref(), Some("Shop"));
    assert!(project
        .deps
        .iter()
        .all(|d| d.system == PackageSystem::SwiftPm && d.group.is_none()));
    let names: Vec<&str> = project.deps.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "alamofire/alamofire",
            "pointfreeco/swift-composable-architecture",
            "billing",
            "acme/fork",
            "vapor/vapor",
            "core"
        ]
    );
    let version = |name: &str| dep(&project, name).version.as_deref();
    assert_eq!(version("alamofire/alamofire"), Some("^5.8.0"));
    assert_eq!(
        version("pointfreeco/swift-composable-architecture"),
        Some("~1.7.0")
    );
    assert_eq!(version("billing"), Some("2.1.0"));
    assert_eq!(version("acme/fork"), None);
    assert_eq!(version("vapor/vapor"), Some(">=4.0.0 <5.0.0"));
    assert_eq!(version("core"), Some("file:"));
    let engines: Vec<(Platform, &str)> = project
        .engines
        .iter()
        .map(|e| (e.platform, e.value.as_str()))
        .collect();
    assert_eq!(
        engines,
        [
            (Platform::Swift, ">=5.9"),
            (Platform::Ios, ">=15"),
            (Platform::Macos, ">=10.15"),
            (Platform::Visionos, ">=1.0"),
        ]
    );
    let kinds: Vec<RegistryKind> = project.repos.iter().map(|r| r.kind).collect();
    assert_eq!(kinds[2], RegistryKind::Custom);
    assert_eq!(kinds[5], RegistryKind::Local);
    assert!(super::swift::manifest(&file, "let x = 1\n").is_none());
}

#[test]
fn swiftpm_resolved_pins_are_counted() {
    use crate::report::LockfileKind::SwiftPm;
    let count = |text: &str| lock::read(SwiftPm, Some(text)).packages;
    assert_eq!(
        count(r#"{"pins":[{"identity":"a"},{"identity":"b"}],"version":2}"#),
        2
    );
    assert_eq!(
        count(r#"{"object":{"pins":[{"package":"a"}]},"version":1}"#),
        1
    );
    assert_eq!(count("nope"), 0);
}

#[test]
fn bun_lock_reads_jsonc_scoped_versions_and_directness() {
    use crate::report::LockfileKind::Bun;
    let tree = ["package.json", "bun.lock"];
    let text = r##"{
      // Bun writes JSONC with comments and trailing commas.
      "lockfileVersion": 1,
      "workspaces": {
        "": {
          "devDependencies": {
            "@scope/direct": "^2.0.0",
            "dup": "^1.0.0",
          },
        },
        "packages/app": {
          "dependencies": { "local": "file:../local" }, /* block comment */
        },
      },
      "packages": {
        "@scope/direct": ["@scope/direct@2.1.0", "", {}, "sha512-ignored"],
        "dup": ["dup@1.0.0", "", { "dependencies": { "helper": "^1" } }, "sha512-//not-a-comment"],
        "parent/dup": ["dup@2.0.0", "", {}, "sha512-x"],
        "helper": ["helper@1.2.3", "", {}, "sha512-y"],
        "local": ["local@1.0.0", "file:../local", {}, "sha512-z"],
      },
    }"##;
    let bun_file = file_in(&tree, "bun.lock", text);
    assert_eq!(lock::kind_of(&bun_file), Some(Bun));
    let parsed = lock::read(Bun, Some(text));
    assert_eq!((parsed.kind, parsed.packages), (Bun, 5));
    let by = |name: &str, version: &str| {
        parsed
            .locked
            .iter()
            .find(|p| p.name == name && p.version == version)
            .unwrap_or_else(|| panic!("no {name}@{version}"))
    };
    let scoped = by("direct", "2.1.0");
    assert_eq!(
        (
            scoped.system,
            scoped.namespace.as_deref(),
            scoped.name.as_str(),
            scoped.foreign,
            scoped.direct
        ),
        (
            PackageSystem::Npm,
            Some("@scope"),
            "direct",
            false,
            Some(true)
        )
    );
    assert_eq!(by("dup", "1.0.0").direct, Some(true));
    assert_eq!(
        by("dup", "2.0.0").direct,
        Some(false),
        "a nested duplicate is not directly declared"
    );
    assert_eq!(by("helper", "1.2.3").direct, Some(false));
    assert_eq!(by("local", "1.0.0").direct, Some(true));
    assert!(by("local", "1.0.0").foreign);
    assert!(!by("dup", "1.0.0").foreign);

    let no_workspaces = r#"{"packages":{"a":["a@1.0.0","",{},""]}}"#;
    assert_eq!(
        lock::read(Bun, Some(no_workspaces)).locked[0].direct,
        None,
        "without workspace declarations directness defers to manifests"
    );
    assert_eq!(lock::read(Bun, Some("not json")).packages, 0);
    assert_eq!(lock::read(Bun, None).packages, 0);

    let package = npm::package(&file_in(&tree, "package.json", "{}"), "{}").unwrap();
    assert_eq!(package.locks, [key_of(&tree, "bun.lock")]);
}

#[test]
fn legacy_packages_config_yields_exact_nuget_pins() {
    let text = r#"<packages><package id="Newtonsoft.Json" version="13.0.3"/><package id="Range" version="[1.0,2.0)"/><package id="NoVersion"/></packages>"#;
    let project = dotnet::packages_config(text).unwrap();
    let pins = lock::packages_config_locked(&project);
    assert_eq!(pins.len(), 1, "only exact literal versions are pins");
    let pin = &pins[0];
    assert_eq!(
        (
            pin.system,
            pin.namespace.as_deref(),
            pin.name.as_str(),
            pin.version.as_str(),
            pin.foreign,
            pin.direct
        ),
        (
            PackageSystem::Nuget,
            None,
            "Newtonsoft.Json",
            "13.0.3",
            false,
            Some(true)
        )
    );
    assert_eq!(
        lock::kind_of(&file_in(&["packages.config"], "packages.config", "")),
        None,
        "packages.config is a manifest, not a counted lockfile"
    );
}
