//! Readers and resolution on small manifests, with no identifiers involved.

use std::collections::HashMap;

use super::model::{Project, RawDep};
use super::resolve::Projects;
use super::{gradle, split_jar_name, xml};
use crate::extract::{FileInput, PackageSystem, RegistryKind};
use crate::report::{DependencyRole, RuntimeKind, Scope, VersionStatus};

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
