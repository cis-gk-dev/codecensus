//! What a manifest reader hands to `finish`: raw declarations, still holding
//! the names and versions as written. They stay in the partial. Only `finish`
//! turns them into Report types, through `Scan::coordinate` and
//! `Version::parse`.

use std::collections::HashMap;

use crate::extract::{Dialect, FileKey, PackageSystem, RegistryKind, Spec};
use crate::report::{
    BuildSystem, DependencyRole, OtherSource, Platform, RegistrySource, RuntimeKind, Scope,
};

/// Stand-ins for a version, written by the readers whose format names a source
/// in a field of its own. `Spec::parse` reads the first as `local` and the
/// others as `external`, like the npm versions they are the start of.
pub(super) const LOCAL: &str = "file:";
pub(super) const GIT: &str = "git+https:";
pub(super) const URL: &str = "https://";
pub(super) const REGISTRY: &str = "registry+https://";

/// The marker of a source that is a repository of this kind.
pub(super) fn marker(kind: RegistryKind) -> &'static str {
    match kind {
        RegistryKind::Vcs => GIT,
        RegistryKind::Local => LOCAL,
        _ => REGISTRY,
    }
}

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

impl RawDep {
    /// The source the version text names, when it is not a version. An npm
    /// alias (`npm:other@1`) comes from the registry, under another name.
    pub fn other_source(&self) -> Option<OtherSource> {
        if !names_a_source(self.system) {
            return None;
        }
        let text = self.version.as_deref()?.trim();
        match Spec::parse(Dialect::Npm, text) {
            Spec::Local => Some(OtherSource::Local),
            Spec::External if text.starts_with("npm:") => None,
            Spec::External if text.starts_with(REGISTRY) => Some(OtherSource::OtherRegistry),
            Spec::External => Some(url_source(text)),
            _ => None,
        }
    }
}

/// Whether a version of this system can be a source reference.
pub(super) fn names_a_source(system: PackageSystem) -> bool {
    matches!(
        system,
        PackageSystem::Npm
            | PackageSystem::Pub
            | PackageSystem::Cargo
            | PackageSystem::Pypi
            | PackageSystem::SwiftPm
    )
}

/// A source reference that is not local: a plain URL to a file, or git. What
/// has no scheme is a git host shorthand (`acme/lib`, `git@host:acme/lib`).
pub(super) fn url_source(text: &str) -> OtherSource {
    let path = text.split(['#', '?']).next().unwrap_or("");
    let file = (text.starts_with("https://") || text.starts_with("http://"))
        && !path.ends_with(".git")
        && !path.contains("://codeload.github.com/");
    if file {
        OtherSource::Url
    } else {
        OtherSource::Git
    }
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
    /// Pinned tool versions (`packageManager` of a `package.json`).
    pub pins: Vec<RawPin>,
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
            pins: Vec::new(),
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
    /// npm scopes (`@acme`) an `.npmrc` or `.yarnrc.yml` sends to another
    /// registry, for `root` and the projects below it.
    pub scopes: Vec<String>,
    /// Plugin versions of a `settings.gradle`.
    pub runtimes: Vec<RawRuntime>,
}

/// A version that a pin file or a CI workflow states, as written; `finish`
/// keeps it when it is a `Version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawPin {
    pub platform: Platform,
    pub kind: RuntimeKind,
    pub value: String,
}
