//! The `dependencies` and `runtimes` sections: what the build files declare.
//!
//! Facts only: coordinates, versions, scopes, repositories, runtime targets.
//! No CVE or end-of-life data, no verdict. Nothing here holds free text: a
//! coordinate is a vetted [`Coordinate`], a version a [`Version`], a repository
//! a closed [`RegistryKind`]; everything else is a number, an enum or an
//! [`Ident`].
//!
//! The shape is ecosystem-neutral. An ecosystem (Java, .NET, npm, composer)
//! adds variants to [`BuildSystem`], [`Platform`] and [`RuntimeKind`] and to
//! `PackageSystem`, and fills the same records.
//!
//! In `aggregate` there are no identifiers, so `manifests` is empty and every
//! `manifest` and `file` field is `None`. A dependency or artifact is listed
//! only when its coordinate is public (named in clear); the rest are counted in
//! `summary`.
//!
//! "Not named" never means "private". `Dependencies::public_catalog` says which
//! public names the collector knows, and `summary.locked_naming` why each
//! locked package is not named.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::Distribution;
use crate::engine::coords::{
    Coordinate, PackageSystem, PublicCatalog, Purl, RegistryKind, Version, Visibility,
};
use crate::privacy::Ident;

/// A build or dependency-management system, told apart by the file it reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BuildSystem {
    /// A `pom.xml`.
    Maven,
    /// `build.gradle`.
    GradleGroovy,
    /// `build.gradle.kts`.
    GradleKotlin,
    /// A `build.xml`.
    Ant,
    /// An `ivy.xml`.
    Ivy,
    /// An SDK-style `.csproj`, `.vbproj` or `.fsproj` (root `Sdk` attribute).
    DotnetSdk,
    /// A legacy (pre-SDK, verbose) `.csproj`, `.vbproj` or `.fsproj`.
    DotnetLegacy,
    /// A Visual Studio `.sln`: the projects it lists are its children.
    DotnetSolution,
    /// `Directory.Build.props` or `Directory.Packages.props` (central package
    /// management): properties and versions that projects below it inherit.
    DotnetProps,
    /// A legacy `packages.config`, a child of the project beside it.
    PackagesConfig,
    /// A `nuget.config`: package sources.
    NugetConfig,
    /// A `package.json`.
    Npm,
    /// An `.npmrc` or `.yarnrc.yml`: registries.
    NpmConfig,
    /// A `composer.json`.
    Composer,
    /// A Dart or Flutter `pubspec.yaml`.
    Pub,
    /// A Rust `Cargo.toml`: a package, or the root of a workspace.
    Cargo,
    /// A Python `pyproject.toml`: PEP 621 `[project]`, `[dependency-groups]`,
    /// Poetry, uv and the build backend's `[build-system]`.
    Pyproject,
    /// A Python `requirements*.txt`, or a `.txt` file in a `requirements`
    /// directory.
    Requirements,
    /// A Python `setup.cfg`.
    SetupCfg,
    /// A Pipenv `Pipfile`.
    Pipenv,
    /// A SwiftPM `Package.swift`, read as text and never run.
    SwiftPm,
}

/// A language platform, or a tool of its toolchain, a runtime target is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    /// The JVM: Maven, Gradle, Ant and Ivy builds.
    Java,
    /// .NET: `.csproj`, `.vbproj` and `.fsproj` projects.
    Dotnet,
    /// Node.js: `package.json` engine constraints, version files and CI.
    Node,
    /// PHP: `composer.json` requirements.
    Php,
    /// Dart: the `environment.sdk` constraint of a `pubspec.yaml`.
    Dart,
    /// Kotlin: the Kotlin Gradle plugin version and the JVM target of Kotlin
    /// code.
    Kotlin,
    /// Android: the `minSdk` and `targetSdk` of a Gradle build.
    Android,
    /// Rust: the `edition` and `rust-version` of a `Cargo.toml`.
    Rust,
    /// Python: `requires-python` of a `pyproject.toml` or `setup.cfg`, the
    /// Poetry `python` dependency and a Pipfile `[requires]` section.
    Python,
    /// Swift: the `swift-tools-version` of a `Package.swift`, and as `source`
    /// the `SWIFT_VERSION` language mode of an Xcode project.
    Swift,
    /// The minimum iOS version of a `Package.swift` `platforms` list or an
    /// Xcode project.
    Ios,
    /// The minimum macOS version of a `Package.swift` `platforms` list or an
    /// Xcode project.
    Macos,
    /// The minimum tvOS version of a `Package.swift` `platforms` list or an
    /// Xcode project.
    Tvos,
    /// The minimum watchOS version of a `Package.swift` `platforms` list or an
    /// Xcode project.
    Watchos,
    /// The minimum visionOS version of a `Package.swift` `platforms` list or an
    /// Xcode project.
    Visionos,
    /// The Flutter SDK.
    Flutter,
    /// Xcode.
    Xcode,
    /// Go.
    Go,
    /// Ruby.
    Ruby,
    /// The Gradle build tool.
    Gradle,
    /// The Maven build tool.
    MavenTool,
    /// The npm package manager.
    Npm,
    /// The pnpm package manager.
    Pnpm,
    /// The Yarn package manager.
    Yarn,
    /// Bun.
    Bun,
    /// Deno.
    Deno,
}

/// What a runtime target version says: a source level, a target level, a
/// `--release` level, a toolchain request, the `java.version` property, a .NET
/// framework family or an engine constraint bound.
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
    /// .NET Framework (`net48`, `TargetFrameworkVersion v4.5.2`).
    NetFramework,
    /// .NET Core (`netcoreapp3.1`).
    NetCore,
    /// .NET Standard (`netstandard2.0`).
    NetStandard,
    /// .NET 5 and later (`net8.0`).
    Net,
    /// The lowest version an engine constraint names (`engines.node`,
    /// composer `require.php`): `>=18` and `^18` give 18.
    ConstraintMin,
    /// The highest version an engine constraint names: `^18` gives 19
    /// (exclusive), `<=20` gives 20. Absent when the constraint has no ceiling.
    ConstraintMax,
    /// The Kotlin version of an `org.jetbrains.kotlin` Gradle plugin written
    /// with a literal version (`kotlin("jvm") version "1.9.22"`). Platform
    /// `kotlin`.
    KotlinVersion,
    /// The JVM bytecode level Kotlin compiles to (`jvmTarget`). Platform
    /// `kotlin`.
    KotlinJvmTarget,
    /// The Android `minSdk` or `minSdkVersion` API level. Platform `android`.
    AndroidMinSdk,
    /// The Android `targetSdk` or `targetSdkVersion` API level. Platform
    /// `android`.
    AndroidTargetSdk,
    /// The version of the Android Gradle plugin written with a literal version
    /// in a build or settings script. Platform `android`.
    AndroidGradlePlugin,
    /// The version a version manager or wrapper installs: `.nvmrc`,
    /// `.node-version`, `.python-version`, `.ruby-version`, `.java-version`,
    /// `.go-version`, `.flutter-version`, `.xcode-version`, `.fvmrc`,
    /// `fvm_config.json`, `.tool-versions`, `mise.toml`, `rust-toolchain`,
    /// `rust-toolchain.toml`, `global.json`, a Gradle or Maven wrapper, and
    /// `volta` in a `package.json`. An alias (`lts/*`, `stable`) names no
    /// version and is left out.
    VersionFile,
    /// The version a GitHub Actions step asks a setup action for
    /// (`node-version: 22`), with a value of the job's `matrix` or the file's
    /// `env` filled in. One record per distinct version of a file. A version
    /// given another way (`node-version-file`, an expression) is left out.
    CiSetup,
    /// The `packageManager` or `devEngines.packageManager` of a `package.json`.
    PackageManager,
}

/// What a dependency declaration is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DependencyRole {
    /// A library the project uses.
    Dependency,
    /// A version constraint under `dependencyManagement`, or a pub
    /// `dependency_overrides` entry.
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

/// The scope or configuration a dependency is declared in. Maven reads the
/// `scope` element of a dependency and of a `dependencyManagement` entry, and
/// Ivy reads the first name of `conf` (the text before `-`, `>`, `,` or `;`).
/// A Maven dependency or `dependencyManagement` entry with no scope, or an Ivy
/// `conf` of `default` or `master` or none, is `compile`. See
/// `src/extractors/manifests/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// The Maven `compile` scope (also the default, for a dependency and for a
    /// `dependencyManagement` entry), Gradle `compile`, `api` and
    /// `implementation`, npm `dependencies`, composer `require`, pub
    /// `dependencies`, Python `dependencies` of a `[project]`, a Poetry
    /// `dependencies` table, `install_requires`, a plain `requirements.txt`
    /// and a Pipfile `[packages]`, a .NET package
    /// reference outside a test project and without `PrivateAssets="all"`, and
    /// an Ivy `compile`, `default` or `master` conf.
    Compile,
    /// The Maven `provided` scope, Gradle configurations starting with
    /// `compileOnly` or `provided`, and an Ivy `provided` conf.
    Provided,
    /// The Maven `runtime` scope, Gradle configurations starting with
    /// `runtime`, and an Ivy `runtime` conf.
    Runtime,
    /// The Maven `test` scope, Gradle configurations starting with `test` or
    /// containing `androidTest`, packages of a .NET project that sets
    /// `IsTestProject` to `true`, and an Ivy `test` conf.
    Test,
    /// The Maven `system` scope.
    System,
    /// The Maven `import` scope and a Gradle `platform(...)` dependency: a
    /// bill of materials.
    Import,
    /// A Gradle annotation processor configuration.
    AnnotationProcessor,
    /// `devDependencies` (npm), `require-dev` (composer),
    /// `dev_dependencies` (pub), `dev-dependencies` (Cargo), a
    /// `[dependency-groups]` or Poetry group of development tools (Python),
    /// `requirements-dev.txt`, a Pipfile `[dev-packages]`, a development
    /// dependency (`packages.config`), and a .NET package reference with
    /// `PrivateAssets="all"`.
    Dev,
    /// `peerDependencies`.
    Peer,
    /// `optionalDependencies`, a Cargo dependency with `optional = true`, and
    /// the Python extras of `[project.optional-dependencies]`,
    /// `extras_require` and a Poetry dependency marked `optional`.
    Optional,
    /// A Maven scope, Gradle configuration or Ivy conf not listed above, and
    /// declarations that carry no scope: build plugins (Maven and Gradle),
    /// Maven parents, dependencies of a Gradle `buildscript`, and .NET
    /// `PackageVersion` entries (central package management) and pub
    /// `dependency_overrides`. A Maven
    /// `dependencyManagement` entry without a scope is `compile`, not `other`.
    /// Cargo `build-dependencies` and `[workspace.dependencies]` entries are
    /// `other` too.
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
    /// A range or dynamic version (`[1.0,2.0)`, `1.+`, `latest.release`,
    /// `^1.2.3`, `>=7.4`). The numbers a constraint names are in `min` and `max`.
    Range,
    /// A path, link or workspace reference (`file:../x`, `workspace:*`): the
    /// dependency is a project in or beside the tree, not a published version.
    Local,
    /// A source or archive URL, or a git shorthand, instead of a published
    /// version.
    External,
    /// A property reference or expression that the scan could not resolve.
    Unresolved,
    /// No version, and none in the scan supplies one (a bill of materials or
    /// parent outside the scan, or a plugin without one).
    Absent,
}

/// The version a declaration states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DeclaredVersion {
    /// How the version was stated and whether it could be read.
    pub status: VersionStatus,
    /// The version, when `status` is `literal`, `from_property` or `managed`
    /// and it is a plain version.
    pub value: Option<Version>,
    /// For `range`: the lowest version the constraint names. An exclusive lower
    /// bound (`>1.2`) is reported as written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<Version>,
    /// For `range`: the highest version the constraint names, exclusive unless
    /// `max_inclusive`. Absent when the range has no ceiling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<Version>,
    /// True when `max` is an inclusive bound. Omitted when false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schemars(default)]
    pub max_inclusive: bool,
}

impl DeclaredVersion {
    /// A version with no bounds.
    pub fn new(status: VersionStatus, value: Option<Version>) -> Self {
        Self {
            status,
            value,
            min: None,
            max: None,
            max_inclusive: false,
        }
    }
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

/// The `dependencies` section: manifests, declared dependencies, repositories
/// and committed binary artifacts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Dependencies {
    /// Counts over every declaration, including those not listed below.
    pub summary: DependencySummary,
    /// One record per project manifest. Empty in `aggregate`.
    pub manifests: Vec<Manifest>,
    /// One record per declaration, of every role. In `aggregate` only the
    /// declarations whose coordinate is public are listed; `summary` counts
    /// them all.
    pub dependencies: Vec<Dependency>,
    /// Every repository declared in a build or settings file.
    pub registries: Vec<Registry>,
    /// Committed binary artifacts (jars and .NET assemblies). In `aggregate`
    /// only those with a public coordinate are listed.
    pub artifacts: Vec<Artifact>,
    /// Packages lockfiles pin to a resolved version, and exact literal legacy
    /// `packages.config` entries, in file order of the lockfiles. A package
    /// whose name is in `public_catalog` is named in clear in its `purl`;
    /// others are salted identifiers in `hashed` and named only in `plain`.
    /// `summary.locked_naming` states the rule for a public name from another
    /// source, which differs by lockfile. A package whose version does not parse as a `Version` is
    /// omitted, and counted in `summary.locked_naming` as
    /// `version_unreadable`. In `aggregate` only packages named in clear are
    /// listed.
    pub locked_packages: Vec<LockedPackage>,
    /// The public package names this collector can write in clear, and their
    /// date: what it means that a package is not named.
    pub public_catalog: PublicCatalog,
}

/// A source of a package other than the public registry of its ecosystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OtherSource {
    /// A git (or other version control) repository. Every Swift package is
    /// one, so for Swift only a repository that is not on github.com is.
    Git,
    /// A file at a URL that is not a package registry.
    Url,
    /// A registry that is not the ecosystem's public one: a company's own, or
    /// a mirror or proxy of the public one.
    OtherRegistry,
    /// A path, link, archive or workspace member in or beside the tree.
    Local,
}

/// Counts of packages by `OtherSource`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SourceCounts {
    /// From a git repository.
    pub git: u64,
    /// From a URL that is not a registry.
    pub url: u64,
    /// From a registry that is not the ecosystem's public one.
    pub other_registry: u64,
    /// From a path, link, archive or workspace member.
    pub local: u64,
}

impl SourceCounts {
    pub(crate) fn add(&mut self, source: OtherSource) {
        let slot = match source {
            OtherSource::Git => &mut self.git,
            OtherSource::Url => &mut self.url,
            OtherSource::OtherRegistry => &mut self.other_registry,
            OtherSource::Local => &mut self.local,
        };
        *slot += 1;
    }
}

/// Packages of one package system that do not come from its public registry.
/// A package is counted only when its own entry says so. A registry that a
/// settings file sets for every package is in `summary.registries` instead,
/// and does not count here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct OtherSources {
    /// Declarations in manifests, of every role.
    pub declared: SourceCounts,
    /// Lockfile entries, so packages that another package pulls in count too.
    /// Yarn, npm, pnpm, Bun, Composer, Cargo, Poetry, uv, Pipenv, pub and
    /// SwiftPM lockfiles state the source. For NuGet only a project reference
    /// counts, and a Gradle lockfile states none.
    pub locked: SourceCounts,
}

/// Why each lockfile entry of one package system is or is not named. Every
/// entry read from a lockfile or a `packages.config` is in exactly one field.
///
/// A name in `public_catalog` can come from somewhere else than the public
/// registry. Whether it is still named depends on the lockfile:
///
/// - Another registry (`other_registry`): npm, Yarn, Bun, Composer, Cargo,
///   Pipenv and pub entries are named in clear, as `public`, since the name is
///   public wherever the copy is kept. Poetry and uv entries are hashed, as
///   `other_source`.
/// - Git, a URL, a path or a workspace: hashed, as `other_source`, in every
///   lockfile but Composer's, whose entries are named in clear.
/// - SwiftPM: every package is a git repository. One on github.com is named
///   in clear when its `owner/repo` is in the list; one elsewhere is looked up
///   by its repository name alone, which is no row of the list.
/// - pnpm, NuGet, Gradle and requirements lockfiles and `packages.config` do
///   not state the registry of an entry, so the name alone decides.
///
/// So a clear name says that the name is public, not that the package came
/// from the public registry: `LockedPackage.source` says that.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LockedNaming {
    /// Named in clear at every privacy level: a row of `public_catalog`. The
    /// package can still be from another registry.
    pub public: u64,
    /// A project of the scan declares the name. Hashed in `hashed`.
    pub declared_in_scan: u64,
    /// The entry comes from a git, URL, path or workspace source (not in a
    /// Composer lockfile), or for Poetry and uv from a registry other than
    /// PyPI, so its name was not looked up. Hashed in `hashed`.
    pub other_source: u64,
    /// In no list of `public_catalog`. Hashed in `hashed`. Usually an ordinary
    /// public package with no advisory on `public_catalog.advisory_date`; it
    /// can also be a private one. The collector cannot tell which.
    pub not_listed: u64,
    /// No version, or one that is not a `Version`: not in `locked_packages` at
    /// any privacy level.
    pub version_unreadable: u64,
}

/// What reading the lockfiles of one kind gave. Every lockfile counted in
/// `summary.lockfiles` is in exactly one field. Only the files in
/// `with_versions` add to `locked_packages`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LockfileResults {
    /// Read, and at least one package with a version found.
    pub with_versions: u64,
    /// Read, and no package with a version found: the project locks nothing,
    /// or the file has a form the collector does not know.
    pub without_versions: u64,
    /// Not valid JSON or TOML where the format is one of them.
    pub malformed: u64,
    /// Not read, because it is larger than the size limit, looks minified or
    /// binary, or could not be opened. Its packages are missing from the
    /// report.
    pub not_read: u64,
    /// Not read, because a `.gitignore` matches it. A fresh checkout does not
    /// have it.
    pub ignored: u64,
}

/// One package a lockfile pins, or a legacy `packages.config` declares, to an
/// exact version.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
pub struct LockedPackage {
    /// Identifier of the source file that pins it: a lockfile, or a
    /// `packages.config` manifest. `None` in `aggregate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub lockfile: Option<Ident>,
    /// Which package manager wrote the lockfile, or `packages_config` for an
    /// exact literal version declared by a legacy `packages.config`.
    pub kind: LockfileKind,
    /// Package URL without the version (`pkg:npm/lodash`,
    /// `pkg:composer/vendor/name`, `pkg:maven/group/artifact`,
    /// `pkg:nuget/Name`, `pkg:pub/name`, `pkg:cargo/name`,
    /// `pkg:pypi/django`, `pkg:swift/owner/repo`).
    pub purl: Purl,
    /// The resolved version the lockfile pins, or the exact literal version
    /// declared by a legacy `packages.config`.
    pub version: Version,
    /// True when a project manifest of the scan declares this package
    /// directly, or the package is a top-level `packages.config` entry; false
    /// for a package seen only as a dependency of another package. A flat
    /// `packages.config` list does not establish dependency depth.
    ///
    /// Where a lockfile has several versions of a package, only the one a
    /// project resolves to is direct. npm (version 2 and later), pnpm, Bun,
    /// Cargo, uv, pub and NuGet lockfiles state it, and Yarn's is matched by
    /// name and range. For the others, and an npm lockfile that lists no
    /// dependency of its projects, it is the name, compared with the
    /// manifests beside the lockfile and their workspace members, or with every
    /// manifest of the scan when none is beside it.
    pub direct: bool,
    /// True when only development dependencies need the package, false when
    /// the shipped project does (an optional dependency of it included). It
    /// covers indirect packages. npm, Composer, Poetry, Pipenv and pub
    /// lockfiles state it, and pnpm before version 9. For pnpm 9, uv, Bun and
    /// Yarn it is followed from the projects through the lockfile's own
    /// dependency lists. Absent when the lockfile does not tell: Cargo, SwiftPM,
    /// Gradle and NuGet lockfiles, a Poetry lockfile without groups, and an
    /// indirect pub package. `packages.config` states true only.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub dev: Option<bool>,
    /// Where the package comes from, when that is not the public registry of
    /// its ecosystem. Absent otherwise, and when the lockfile does not say.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub source: Option<OtherSource>,
}

/// Counts over every dependency declaration, repository, lockfile and manifest
/// read. These hold at every privacy level.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct DependencySummary {
    /// Project manifests by build system.
    pub manifests: BTreeMap<BuildSystem, u64>,
    /// Module structure by build system: how projects relate to each other.
    pub modules: BTreeMap<BuildSystem, ModuleStats>,
    /// Declarations by role.
    pub by_role: BTreeMap<DependencyRole, u64>,
    /// Declarations with role `dependency`, by scope.
    pub by_scope: BTreeMap<Scope, u64>,
    /// Declarations of every role, by how the coordinate may be written.
    pub by_visibility: BTreeMap<Visibility, u64>,
    /// Declarations of every role, by how the version was stated.
    pub by_version_status: BTreeMap<VersionStatus, u64>,
    /// Repository declarations by kind.
    pub registries: BTreeMap<RegistryKind, u64>,
    /// Lockfiles in the tree by kind, whether or not a manifest sits beside them.
    pub lockfiles: BTreeMap<LockfileKind, u64>,
    /// What reading those lockfiles gave, by kind: a lockfile that was found
    /// and gave no package is not a project without packages.
    pub lockfile_results: BTreeMap<LockfileKind, LockfileResults>,
    /// Lockfile entries by package system and by why they are or are not
    /// named. A package system with no lockfile entry is absent.
    pub locked_naming: BTreeMap<PackageSystem, LockedNaming>,
    /// Packages from git, a URL, a path or another registry, by package system.
    /// A package system with no declaration and no lockfile entry is absent.
    pub other_sources: BTreeMap<PackageSystem, OtherSources>,
    /// Counts that show where a build may need something that is not public.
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
    /// Project-to-project references the manifests declare: .NET
    /// `ProjectReference`, and the projects a solution lists. 0 for the others.
    pub references: u64,
    /// Those references whose target is a project in the scan.
    pub references_in_scan: u64,
}

/// A lockfile kind, told apart by the file it reads, plus legacy
/// `packages.config` as an exact-pin source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LockfileKind {
    /// `package-lock.json` or `npm-shrinkwrap.json`.
    Npm,
    /// A Yarn 1 `yarn.lock`.
    YarnClassic,
    /// A Yarn 2 or later (berry) `yarn.lock`.
    YarnBerry,
    /// `pnpm-lock.yaml`.
    Pnpm,
    /// Bun's text `bun.lock` (JSONC).
    Bun,
    /// `composer.lock`.
    Composer,
    /// `pubspec.lock`.
    Pub,
    /// `Cargo.lock`.
    Cargo,
    /// `poetry.lock`.
    Poetry,
    /// uv's `uv.lock`.
    Uv,
    /// `Pipfile.lock`.
    Pipenv,
    /// SwiftPM's `Package.resolved`.
    SwiftPm,
    /// Gradle's `gradle.lockfile`.
    GradleLock,
    /// NuGet's `packages.lock.json`.
    NugetLock,
    /// A pip requirements file named as a lockfile (`requirements.lock`,
    /// `requirements-dev.lock`), as uv, Rye and pip-compile users write it.
    /// Only its `name==version` lines pin a version.
    RequirementsLock,
    /// A legacy `packages.config` manifest with exact literal versions. It is
    /// counted in `manifests`, not in `summary.lockfiles`.
    PackagesConfig,
}

/// A lockfile beside a manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Lockfile {
    /// Which package manager wrote the lockfile.
    pub kind: LockfileKind,
    /// Packages the lockfile pins, counted without reading what they are. 0
    /// when the file was not or could not be read: see
    /// `summary.lockfile_results`.
    pub packages: u64,
}

/// Counts that show where a build may need something that is not public.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PrivateIndicators {
    /// Repository declarations that are not a well-known public repository.
    pub custom_registries: u64,
    /// Jars committed in the tree.
    pub committed_jars: u64,
    /// .NET assemblies (`.dll`) committed in the tree, outside `obj`, `.vs`
    /// and ignored build output.
    pub committed_dlls: u64,
    /// Committed jars whose name gave an artifact and a version.
    pub committed_jars_with_version: u64,
    /// Declarations on a namespace that a project of the scan declares.
    pub declared_in_scan_dependencies: u64,
    /// Declarations that are neither known to be public nor declared in the
    /// scan. Not a count of private packages: see `Visibility::not_public`, and
    /// `summary.other_sources` for the packages that come from elsewhere than
    /// the public registry.
    pub not_public_dependencies: u64,
    /// Distinct namespaces among `not_public_dependencies`.
    pub not_public_namespaces: u64,
    /// `files(...)` and `fileTree(...)` dependencies in Gradle, and .NET
    /// `Reference` elements whose `HintPath` is outside `packages`.
    pub local_file_dependencies: u64,
}

/// One project manifest in the scan.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Manifest {
    /// Identifier of the manifest file: a salted hash in `hashed`, the relative
    /// path in `plain`.
    pub id: Ident,
    /// The build system the manifest belongs to.
    pub build_system: BuildSystem,
    /// The parent or aggregating manifest, when it is in the scan.
    pub parent: Option<Ident>,
    /// Length of the chain of parents above this manifest in the scan. 0 when
    /// it has no parent in the scan.
    pub depth: u64,
    /// Direct child projects.
    pub children: u64,
    /// Projects in the scan this one references (.NET `ProjectReference`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(default)]
    pub references: Vec<Ident>,
    /// Lockfiles beside this manifest.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(default)]
    pub lockfiles: Vec<Lockfile>,
}

/// One dependency declaration.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Dependency {
    /// The manifest that declares it. `None` in `aggregate`.
    pub manifest: Option<Ident>,
    /// The build system of the declaring manifest.
    pub build_system: BuildSystem,
    /// What the declaration is for.
    pub role: DependencyRole,
    /// The scope or configuration it is declared in.
    pub scope: Scope,
    /// The package the declaration names. Named in clear only for a public
    /// coordinate or in `plain`; otherwise an identifier.
    pub coordinate: Coordinate,
    /// The version it states.
    pub version: DeclaredVersion,
    /// Where the package comes from, when the declaration names something else
    /// than the public registry of its ecosystem. Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub source: Option<OtherSource>,
    /// How many Cargo `features` the declaration enables, by count: the names
    /// are not kept. Absent for 0 and for every other build system.
    #[serde(skip_serializing_if = "is_zero")]
    #[schemars(default)]
    pub features: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// One repository declaration: a place packages are fetched from or, for an
/// npm `publishConfig.registry`, published to.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Registry {
    /// The file that declares it, a manifest or a settings file. `None` in
    /// `aggregate`.
    pub manifest: Option<Ident>,
    /// The build system of the declaring file.
    pub build_system: BuildSystem,
    /// Whether it was declared in a project file or a settings file.
    pub source: RegistrySource,
    /// What kind of repository its URL points at. The host is never kept.
    pub kind: RegistryKind,
}

/// The kind of a committed binary artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    /// A `.jar` file.
    Jar,
    /// A .NET assembly, a `.dll` file.
    Dll,
}

/// A jar or assembly in the tree. The name and version are read from the file
/// name.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Artifact {
    /// Whether the file is a jar or an assembly.
    pub kind: ArtifactKind,
    /// Identifier of the file. `None` in `aggregate`.
    pub file: Option<Ident>,
    /// A jar: `None` when the name gave no version. A DLL: the file name
    /// without `.dll`, read as a NuGet package id. When it matches a catalog
    /// id, ignoring case, the catalog's spelling as a `public` coordinate. Any
    /// other name is a `not_public` coordinate in `plain` and `None` in
    /// `hashed`; in `aggregate` such a DLL is not listed.
    pub coordinate: Option<Coordinate>,
    /// The version read from a jar's file name. `None` for an assembly, whose
    /// version is not read, and for a jar whose name gave none.
    pub version: Option<Version>,
}

/// Runtime and language targets that build files, version files and CI
/// workflows declare.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Runtimes {
    /// Declarations by platform, kind and version.
    pub summary: BTreeMap<Platform, BTreeMap<RuntimeKind, BTreeMap<Version, u64>>>,
    /// One record per declaration. Holds the same declarations `summary` counts.
    pub targets: Vec<RuntimeTarget>,
}

/// One runtime, language or toolchain version that a build file, a version file
/// or a CI workflow declares.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RuntimeTarget {
    /// The manifest that declares it. `None` in `aggregate`.
    pub manifest: Option<Ident>,
    /// The language platform the version is for.
    pub platform: Platform,
    /// What the version says: a source level, a target level, a `release`
    /// level, a `toolchain` request, the `java_version_property`, a .NET
    /// framework family, an engine constraint bound, or where a pinned version
    /// is written (`version_file`, `ci_setup`, `package_manager`).
    pub kind: RuntimeKind,
    /// The declared version.
    pub version: Version,
}
