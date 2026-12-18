//! What a manifest reader hands to `finish`: raw declarations, still holding
//! the names and versions as written. They stay in the partial. Only `finish`
//! turns them into Report types, through `Scan::coordinate` and
//! `Version::parse`.

use std::collections::HashMap;

use crate::extract::{FileKey, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, RegistrySource, RuntimeKind, Scope};

/// One declared dependency, plugin, parent or bill of materials.
#[derive(Debug, Clone)]
pub(super) struct RawDep {
    pub system: PackageSystem,
    pub role: DependencyRole,
    pub scope: Scope,
    pub group: Option<String>,
    pub name: String,
    pub version: Option<String>,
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

/// One project: a Maven pom, a Gradle build, an Ant build or an Ivy module.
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
    pub local_file_deps: u64,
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
            local_file_deps: 0,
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
