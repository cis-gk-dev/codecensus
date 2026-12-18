//! The `dependencies` and `runtimes` sections: what the build files declare.
//!
//! Facts only: coordinates, versions, scopes, repositories, runtime targets.
//! No CVE or end-of-life data, no verdict. Nothing here holds free text: a
//! coordinate is a vetted [`Coordinate`], a version a [`Version`], a repository
//! a closed [`RegistryKind`]; everything else is a number, an enum or an
//! [`Ident`].
//!
//! The shape is ecosystem-neutral. A new ecosystem (.NET, npm, composer) adds
//! variants to [`BuildSystem`], [`Platform`] and [`RuntimeKind`] and to
//! `PackageSystem`, and fills the same records.
//!
//! In `aggregate` there are no identifiers, so `manifests` is empty and every
//! `manifest` and `file` field is `None`. A dependency or artifact is listed
//! only when its coordinate is public (named in clear); the rest are counted in
//! `summary`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::Distribution;
use crate::engine::coords::{Coordinate, RegistryKind, Version, Visibility};
use crate::privacy::Ident;

/// A build or dependency-management system, told apart by the file it reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BuildSystem {
    Maven,
    /// `build.gradle`.
    GradleGroovy,
    /// `build.gradle.kts`.
    GradleKotlin,
    Ant,
    Ivy,
}

/// A language platform a runtime target is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Java,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeKind {
    /// Language level the source is written for (`maven.compiler.source`,
    /// `sourceCompatibility`, `javac source`).
    Source,
    /// Class file level (`maven.compiler.target`, `targetCompatibility`).
    Target,
    /// The `--release` level (`maven.compiler.release`, `options.release`).
    Release,
    /// A toolchain request (`java.toolchain`, `languageVersion`).
    Toolchain,
    /// The `java.version` property, as Spring Boot parents read it.
    JavaVersionProperty,
}

/// What a dependency declaration is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DependencyRole {
    /// A library the project uses.
    Dependency,
    /// A version constraint under `dependencyManagement`.
    Managed,
    /// A bill of materials imported by `scope import` or `platform(...)`.
    Bom,
    /// A build plugin.
    Plugin,
    /// The parent project (Maven `parent`).
    Parent,
    /// A dependency of the build script itself (`buildscript` classpath).
    BuildScript,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Compile,
    Provided,
    Runtime,
    Test,
    System,
    Import,
    /// A Gradle annotation processor configuration.
    AnnotationProcessor,
    /// No scope stated, or a configuration not listed above.
    Other,
}

/// How a version was stated, and whether it could be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VersionStatus {
    /// Written in the declaration.
    Literal,
    /// A property reference, resolved from a property defined in the same file
    /// or in a parent or properties file of the scan. Static only.
    FromProperty,
    /// No version on the declaration; a `dependencyManagement` entry in the
    /// scan supplies it.
    Managed,
    /// A range or dynamic version (`[1.0,2.0)`, `1.+`, `latest.release`).
    Range,
    /// A property reference or expression that the scan could not resolve.
    Unresolved,
    /// No version, and none in the scan supplies one (a bill of materials or
    /// parent outside the scan, or a plugin without one).
    Absent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DeclaredVersion {
    pub status: VersionStatus,
    /// The version, when `status` is `literal`, `from_property` or `managed`
    /// and it is a plain version.
    pub value: Option<Version>,
}

/// Where a repository was declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RegistrySource {
    /// A `pom.xml`, `build.gradle`, `build.xml` or `ivy.xml`.
    Project,
    /// A `settings.xml`, `settings.gradle` or `ivysettings.xml`.
    Settings,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Dependencies {
    pub summary: DependencySummary,
    /// One record per project manifest. Empty in `aggregate`.
    pub manifests: Vec<Manifest>,
    pub dependencies: Vec<Dependency>,
    /// Every repository declared in a build or settings file.
    pub registries: Vec<Registry>,
    /// Committed binary artifacts (jars).
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct DependencySummary {
    /// Project manifests by build system.
    pub manifests: BTreeMap<BuildSystem, u64>,
    /// Module structure by build system: how projects relate to each other.
    pub modules: BTreeMap<BuildSystem, ModuleStats>,
    pub by_role: BTreeMap<DependencyRole, u64>,
    /// Declarations with role `dependency`, by scope.
    pub by_scope: BTreeMap<Scope, u64>,
    /// Declarations of every role, by how the coordinate may be written.
    pub by_visibility: BTreeMap<Visibility, u64>,
    pub by_version_status: BTreeMap<VersionStatus, u64>,
    /// Repository declarations by kind.
    pub registries: BTreeMap<RegistryKind, u64>,
    pub private_dependency_indicators: PrivateIndicators,
}

/// Structure of the projects of one build system.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct ModuleStats {
    /// Project manifests of this system.
    pub projects: u64,
    /// Projects whose parent or aggregator is a project in the scan.
    pub with_parent: u64,
    /// Longest chain of parents in the scan; a project with none is depth 0.
    pub max_depth: u64,
    /// Depth over every project.
    pub depth: Distribution,
    /// Direct child projects over every project.
    pub children: Distribution,
}

/// Counts that show where a build may need something that is not public.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PrivateIndicators {
    /// Repository declarations that are not a well-known public repository.
    pub custom_registries: u64,
    /// Jars committed in the tree.
    pub committed_jars: u64,
    /// Committed jars whose name gave an artifact and a version.
    pub committed_jars_with_version: u64,
    /// Declarations on a namespace that a project of the scan declares.
    pub declared_in_scan_dependencies: u64,
    /// Declarations that are neither public nor declared in the scan.
    pub not_public_dependencies: u64,
    /// Distinct namespaces among `not_public_dependencies`.
    pub not_public_namespaces: u64,
    /// `files(...)` and `fileTree(...)` dependencies in Gradle.
    pub local_file_dependencies: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Manifest {
    pub id: Ident,
    pub build_system: BuildSystem,
    /// The parent or aggregating manifest, when it is in the scan.
    pub parent: Option<Ident>,
    pub depth: u64,
    /// Direct child projects.
    pub children: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Dependency {
    /// The manifest that declares it. `None` in `aggregate`.
    pub manifest: Option<Ident>,
    pub build_system: BuildSystem,
    pub role: DependencyRole,
    pub scope: Scope,
    pub coordinate: Coordinate,
    pub version: DeclaredVersion,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Registry {
    pub manifest: Option<Ident>,
    pub build_system: BuildSystem,
    pub source: RegistrySource,
    pub kind: RegistryKind,
}

/// A jar in the tree. The name and version are read from the file name.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Artifact {
    pub file: Option<Ident>,
    /// `None` when the name gave no version.
    pub coordinate: Option<Coordinate>,
    pub version: Option<Version>,
}

/// Runtime and language targets the build files declare.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Runtimes {
    /// Declarations by platform, kind and version.
    pub summary: BTreeMap<Platform, BTreeMap<RuntimeKind, BTreeMap<Version, u64>>>,
    pub targets: Vec<RuntimeTarget>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RuntimeTarget {
    pub manifest: Option<Ident>,
    pub platform: Platform,
    pub kind: RuntimeKind,
    pub version: Version,
}
