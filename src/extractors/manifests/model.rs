//! What a manifest reader hands to `finish`: raw declarations, still holding
//! the names and versions as written. They stay in the partial. Only `finish`
//! turns them into Report types, through `Scan::coordinate` and
//! `Version::parse`.

use std::collections::HashMap;

use crate::extract::{Dialect, FileKey, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, Platform, RegistrySource, RuntimeKind, Scope};

/// One declared dependency, plugin, parent or bill of materials.
#[derive(Debug, Clone)]
pub(super) struct RawDep {
    pub system: PackageSystem,
    pub role: DependencyRole,
    pub scope: Scope,
    pub group: Option<String>,
    pub name: String,
    pub version: Option<String>,
    /// How many `features` a Cargo dependency enables. 0 for the others.
    pub features: u64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RawRepo {
    pub kind: RegistryKind,
    pub source: RegistrySource,
}

/// A runtime level as written; `finish` resolves properties in it.
#[derive(Debug, Clone)]
pub(super) struct RawRuntime {
    pub kind: RuntimeKind,
    pub value: String,
}

/// An engine constraint as written (`engines.node`, composer `require.php`);
/// `finish` reads it with `Spec::parse`.
#[derive(Debug, Clone)]
pub(super) struct RawEngine {
    pub platform: Platform,
    pub dialect: Dialect,
    pub value: String,
}

/// One project: a Maven pom, a Gradle build, an Ant build, an Ivy module, a
/// .NET project or solution, a `package.json` or a `composer.json`.
#[derive(Debug, Clone)]
pub(super) struct Project {
    pub system: BuildSystem,
    /// The group the project declares for itself.
    pub group: Option<String>,
    /// The artifact id the project declares for itself.
    pub artifact: Option<String>,
    pub version: Option<String>,
    /// The parent project, when the manifest points at one that exists.
    pub parent: Option<FileKey>,
    /// Child projects the manifest lists, when they exist.
    pub children: Vec<FileKey>,
    pub props: HashMap<String, String>,
    /// The `gradle.properties` beside a Gradle build.
    pub props_file: Option<FileKey>,
    pub deps: Vec<RawDep>,
    pub repos: Vec<RawRepo>,
    pub runtimes: Vec<RawRuntime>,
    /// .NET target frameworks as written: a moniker (`net8.0`), a legacy
    /// version (`v4.5.2`) or a property reference (`$(TargetFramework)`).
    /// `finish` resolves properties and splits `a;b`.
    pub tfms: Vec<String>,
    pub engines: Vec<RawEngine>,
    /// Rust editions as written (`2021`).
    pub editions: Vec<String>,
    pub local_file_deps: u64,
    /// Projects this one references (.NET `ProjectReference`) that exist in
    /// the scan, and how many it declares in all.
    pub references: Vec<FileKey>,
    pub references_declared: u64,
    /// Files whose properties and managed versions this project inherits
    /// (`Directory.Build.props`, `Directory.Packages.props`), nearest first.
    pub inherits: Vec<FileKey>,
    /// Lockfiles beside the project, that exist in the scan.
    pub locks: Vec<FileKey>,
}

impl Project {
    pub fn new(system: BuildSystem) -> Self {
        Self {
            system,
            group: None,
            artifact: None,
            version: None,
            parent: None,
            children: Vec::new(),
            props: HashMap::new(),
            props_file: None,
            deps: Vec::new(),
            repos: Vec::new(),
            runtimes: Vec::new(),
            tfms: Vec::new(),
            engines: Vec::new(),
            editions: Vec::new(),
            local_file_deps: 0,
            references: Vec::new(),
            references_declared: 0,
            inherits: Vec::new(),
            locks: Vec::new(),
        }
    }
}

/// A file that is not a project but says something about projects: a Maven
/// `settings.xml`, a Gradle `settings.gradle`, an `ivysettings.xml`.
#[derive(Debug, Clone)]
pub(super) struct Links {
    pub system: BuildSystem,
    pub repos: Vec<RawRepo>,
    /// The project that owns the children, when it exists.
    pub root: Option<FileKey>,
    pub children: Vec<FileKey>,
}
