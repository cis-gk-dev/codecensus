//! Vetted types for package coordinates, versions and registries.
//!
//! A dependency coordinate (`org.springframework.boot:spring-boot-starter-web`)
//! is a public fact, but the client's own coordinates are identifiers: a
//! groupId or artifactId can carry the company or a product name. Likewise a
//! repository URL names an internal host. So nothing here takes a free string
//! from an extractor into the Report as text:
//!
//! - [`Coordinate`] is built only by the engine, from a name the extractor
//!   hands to `Scan::coordinate`. The coordinate is named in clear only when
//!   the exact `(group, artifact)` pair is a row of the embedded catalog
//!   (`catalog.rs`; Gradle plugin ids and groupless jar names by exact match)
//!   or of the embedded names in public advisories (`catalog_advisory.rs`).
//!   A group that merely sits under a public prefix vouches for nothing, and a
//!   public group does not vouch for its artifact: `org.apache.zebracorp:x`
//!   and `org.springframework.boot:zebra-starter` are both hashed. The clear
//!   text is the `'static` string of the catalog row, never the caller's
//!   input, so an extractor cannot write any text of its own choosing there.
//!   Anything not a row is an [`Ident`] (salted in `hashed`, absent in
//!   `aggregate`). The text sits in a private [`PublicName`].
//! - [`Version`] holds a string only after it passes a strict grammar: numeric
//!   runs and a closed list of qualifiers (`SNAPSHOT`, `RELEASE`, `rc`, ...).
//!   A version with any other word is not a `Version`.
//! - [`RegistryKind`] reduces a repository URL to a closed kind. The host is
//!   read and dropped; only the kind survives.
//!
//! `plain` privacy shows every name, as it does everywhere else.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::catalog;
use super::catalog_advisory::{self, Names};
use super::catalog_pkg;
use super::privacy::{Ident, Identifiers, PrivacyLevel};
use super::vocab::ScanEntityKind;

/// Which package ecosystem a coordinate belongs to. One variant per naming
/// scheme; a new ecosystem adds a variant and a catalog arm in [`catalog_entry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PackageSystem {
    /// `groupId:artifactId` coordinates: Maven, Gradle, Ivy and jar names.
    Maven,
    /// A Gradle plugin id.
    GradlePlugin,
    /// A NuGet package id (`Newtonsoft.Json`). Ids are case-insensitive.
    Nuget,
    /// An npm package name; a scoped one is `@scope/name`, kept as the
    /// namespace `@scope` and the name.
    Npm,
    /// A Packagist package, `vendor/name`: the vendor is the namespace.
    Packagist,
    /// A pub.dev package (`flutter_riverpod`): lower case `[a-z0-9_]`, no
    /// namespace.
    Pub,
    /// A crates.io crate (`serde_json`): lower case `[a-z0-9_-]`, no namespace.
    /// `-` and `_` spell the same crate.
    Cargo,
    /// A PyPI project (`django-cors-headers`), compared in the normal form of
    /// PEP 503: lower case, every run of `-`, `_` and `.` one `-`. No
    /// namespace.
    Pypi,
    /// A Swift package, keyed by its repository: `owner/repo` in lower case for
    /// a GitHub repository, and the bare lower case repository name for a
    /// package from any other host or a local path. The URL and the host are
    /// never kept. No namespace.
    SwiftPm,
}

/// A package URL without its version: `pkg:npm/lodash`,
/// `pkg:composer/vendor/name`, `pkg:maven/group/artifact`,
/// `pkg:nuget/Name`, `pkg:pub/name`, `pkg:cargo/name`, `pkg:pypi/django`
/// or `pkg:swift/owner/repo`. Built only by the engine (`Scan::purl`), so an
/// extractor cannot put arbitrary text here.
///
/// ```compile_fail
/// let _ = codecensus::report::Purl("pkg:npm/anything".to_string());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Purl(String);

impl Purl {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Mints the purl of a locked package: the catalog's public path when the
    /// coordinate is a catalog row and not declared in the scan or foreign,
    /// the raw names in `plain`, a salted identifier in `hashed`, and `None`
    /// in `aggregate` for a package that is not public.
    pub(in crate::engine) fn mint(
        ids: &Identifiers,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
        declared_in_scan: bool,
        foreign: bool,
    ) -> Option<Self> {
        let entry = if declared_in_scan || foreign {
            None
        } else {
            catalog_entry(system, namespace, name)
        };
        let kind = purl_type(system);
        if let Some((group, artifact)) = entry {
            let path = match group {
                Some(group) => format!("{group}/{artifact}"),
                None => artifact.to_string(),
            };
            return Some(Self(format!("pkg:{kind}/{path}")));
        }
        match ids.level() {
            PrivacyLevel::Aggregate => None,
            PrivacyLevel::Plain => {
                let path = match namespace {
                    Some(namespace) if !namespace.is_empty() => format!("{namespace}/{name}"),
                    _ => name.to_string(),
                };
                Some(Self(format!("pkg:{kind}/{path}")))
            }
            PrivacyLevel::Hashed => {
                let key = format!("{}:{}:{name}", system.tag(), namespace.unwrap_or(""));
                let ident = ids.scan_entity(ScanEntityKind::Coordinate, &key)?;
                Some(Self(format!("pkg:{kind}/{}", ident.as_str())))
            }
        }
    }
}

impl JsonSchema for Purl {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Purl".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A package URL without its version (`pkg:npm/lodash`, `pkg:maven/group/artifact`). A public catalog package is named in clear; a private, workspace or path package is a salted hash in hashed privacy and named only in plain.",
            "type": "string",
        })
    }
}

/// The package-url type of a package system.
fn purl_type(system: PackageSystem) -> &'static str {
    match system {
        PackageSystem::Maven => "maven",
        PackageSystem::GradlePlugin => "gradle",
        PackageSystem::Nuget => "nuget",
        PackageSystem::Npm => "npm",
        PackageSystem::Packagist => "composer",
        PackageSystem::Pub => "pub",
        PackageSystem::Cargo => "cargo",
        PackageSystem::Pypi => "pypi",
        PackageSystem::SwiftPm => "swift",
    }
}

impl PackageSystem {
    fn tag(self) -> &'static str {
        match self {
            Self::Maven => "maven",
            Self::GradlePlugin => "gradle_plugin",
            Self::Nuget => "nuget",
            Self::Npm => "npm",
            Self::Packagist => "packagist",
            Self::Pub => "pub",
            Self::Cargo => "cargo",
            Self::Pypi => "pypi",
            Self::SwiftPm => "swiftpm",
        }
    }
}

/// Whether a coordinate may be named in the Report, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// An exact row of the collector's lists of public coordinates: common
    /// packages, and packages that a public advisory names. Named in clear at
    /// every privacy level.
    Public,
    /// The namespace is declared by a project in the scan: the client's own
    /// module. An identifier, never named outside `plain`.
    DeclaredInScan,
    /// The collector cannot tell that the coordinate is public. It does NOT
    /// mean private: most of these are ordinary public packages that no list
    /// has. It is any coordinate that is not declared in the scan and is
    /// either in no list, or declared with a git, URL, path or alias source,
    /// where the name does not say what is fetched. An identifier, never named
    /// outside `plain`. See `public_catalog` for what the lists hold and
    /// `summary.other_sources` for the packages known to come from elsewhere.
    NotPublic,
}

/// Text that is safe to publish: a name from the public catalog, or any name
/// in `plain`. The field is private and only the engine builds one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(transparent)]
#[schemars(
    transparent,
    description = "A public coordinate part (group or artifact name), or any name in plain privacy."
)]
pub struct PublicName(Cow<'static, str>);

/// A dependency, plugin or artifact coordinate as the Report shows it. Built
/// only by the engine (`Scan::coordinate`), so an extractor cannot give it a
/// name to print.
///
/// ```compile_fail
/// // The fields are private; an extractor cannot build a `Coordinate`.
/// let _ = codecensus::report::Coordinate { system: todo!(), visibility: todo!(), namespace: None, name: None, id: None };
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
pub struct Coordinate {
    /// The package ecosystem whose naming scheme the coordinate follows.
    system: PackageSystem,
    /// Whether the coordinate is public, declared in the scan or not public.
    /// Decides whether it is named in clear.
    visibility: Visibility,
    /// The group (Maven). Present for a public coordinate that has one, and
    /// for every coordinate in `plain`.
    #[serde(skip_serializing_if = "Option::is_none")]
    namespace: Option<PublicName>,
    /// The artifact (Maven) or plugin id. Present for a public coordinate and
    /// for every coordinate in `plain`.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<PublicName>,
    /// Salted identifier of the coordinate, for a coordinate not named in
    /// clear. `None` in `aggregate` and in `plain` (the names are there).
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Ident>,
}

impl Coordinate {
    pub fn system(&self) -> PackageSystem {
        self.system
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    /// True when the coordinate is written in clear: public, or any in `plain`.
    pub fn is_named(&self) -> bool {
        self.name.is_some()
    }

    /// Mints the coordinate. `declared_in_scan` is the extractor's claim that
    /// the namespace belongs to a project in the scan; it can only make a
    /// coordinate less visible, never more.
    pub(in crate::engine) fn mint(
        ids: &Identifiers,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
        declared_in_scan: bool,
    ) -> Self {
        Self::mint_as(ids, system, namespace, name, declared_in_scan, false)
    }

    /// Like `mint`, for a dependency whose declaration points elsewhere than the
    /// public registry (an npm alias, a git or file source): the key names no
    /// public package, so the catalog is not consulted and it is `not_public`.
    pub(in crate::engine) fn mint_foreign(
        ids: &Identifiers,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
    ) -> Self {
        Self::mint_as(ids, system, namespace, name, false, true)
    }

    fn mint_as(
        ids: &Identifiers,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
        declared_in_scan: bool,
        foreign: bool,
    ) -> Self {
        let entry = if declared_in_scan || foreign {
            None
        } else {
            catalog_entry(system, namespace, name)
        };
        let visibility = if declared_in_scan {
            Visibility::DeclaredInScan
        } else if entry.is_some() {
            Visibility::Public
        } else {
            Visibility::NotPublic
        };
        let (namespace_text, name_text) = match entry {
            Some((group, artifact)) => (
                group.map(|g| PublicName(Cow::Borrowed(g))),
                Some(PublicName(Cow::Borrowed(artifact))),
            ),
            None if ids.level() == PrivacyLevel::Plain => (
                namespace.map(|n| PublicName(Cow::Owned(n.to_string()))),
                Some(PublicName(Cow::Owned(name.to_string()))),
            ),
            None => (None, None),
        };
        let id = if name_text.is_some() {
            None
        } else {
            let key = format!("{}:{}:{name}", system.tag(), namespace.unwrap_or(""));
            ids.scan_entity(ScanEntityKind::Coordinate, &key)
        };
        Self {
            system,
            visibility,
            namespace: namespace_text,
            name: name_text,
            id,
        }
    }
}

/// The public row for a coordinate: the group and artifact (or plugin id) as
/// the catalog, or else the list of names in public advisories, stores them.
/// Only an exact row matches; a group or prefix alone vouches for nothing. The
/// returned strings are the table's own, so the caller's text never reaches
/// the Report through this path.
fn catalog_entry(
    system: PackageSystem,
    namespace: Option<&str>,
    name: &str,
) -> Option<(Option<&'static str>, &'static str)> {
    let row = |table: &[&'static str], advisories: &Names, compare: &dyn Fn(&str) -> Ordering| {
        let known = table.binary_search_by(|row| compare(row)).ok();
        known
            .map(|at| table[at])
            .or_else(|| advisories.find(compare))
            .map(|name| (None, name))
    };
    match (system, namespace) {
        (PackageSystem::Maven, Some(group)) => {
            let in_catalog = || {
                let at = catalog::MAVEN
                    .binary_search_by(|(g, _)| (*g).cmp(group))
                    .ok()?;
                let (group, artifacts) = catalog::MAVEN[at];
                let at = artifacts.binary_search_by(|a| (*a).cmp(name)).ok()?;
                Some((Some(group), artifacts[at]))
            };
            in_catalog().or_else(|| {
                let full = format!("{group}:{name}");
                let (group, artifact) = catalog_advisory::MAVEN
                    .find(|row| row.cmp(&full))?
                    .split_once(':')?;
                Some((Some(group), artifact))
            })
        }
        // A jar name has no group: only an id on the exact list is public. A
        // generic artifact id (`core`, `api`, `utils`) is also a client's own
        // jar name, so the groupless path never falls back to the grouped table.
        (PackageSystem::Maven, None) => {
            let lower = name.to_ascii_lowercase();
            let at = catalog::JARS
                .binary_search_by(|j| (*j).cmp(lower.as_str()))
                .ok()?;
            Some((None, catalog::JARS[at]))
        }
        (PackageSystem::GradlePlugin, None) => {
            let at = catalog::PLUGINS.binary_search_by(|p| (*p).cmp(name)).ok()?;
            Some((None, catalog::PLUGINS[at]))
        }
        (PackageSystem::Nuget, None) => row(catalog_pkg::NUGET, &catalog_advisory::NUGET, &|row| {
            cmp_ignoring_case(row, name)
        }),
        (PackageSystem::Npm, scope) => {
            let full = match scope {
                Some(scope) => format!("{scope}/{name}"),
                None => name.to_string(),
            };
            row(catalog_pkg::NPM, &catalog_advisory::NPM, &|row| {
                row.cmp(&full)
            })
        }
        // Packagist names ignore case, and every row is lower case.
        (PackageSystem::Packagist, Some(vendor)) => {
            let full = format!("{vendor}/{name}").to_ascii_lowercase();
            row(
                catalog_pkg::PACKAGIST,
                &catalog_advisory::PACKAGIST,
                &|row| row.cmp(&full),
            )
        }
        (PackageSystem::Pub, None) => row(catalog_pkg::PUB, &catalog_advisory::PUB, &|row| {
            row.cmp(name)
        }),
        (PackageSystem::Cargo, None) => row(catalog_pkg::CARGO, &catalog_advisory::CARGO, &|row| {
            cmp_crate_names(row, name)
        }),
        (PackageSystem::Pypi, None) => row(catalog_pkg::PYPI, &catalog_advisory::PYPI, &|row| {
            row.cmp(name)
        }),
        (PackageSystem::SwiftPm, None) => {
            row(catalog_pkg::SWIFTPM, &catalog_advisory::SWIFTPM, &|row| {
                row.cmp(name)
            })
        }
        (PackageSystem::Packagist, None)
        | (
            PackageSystem::GradlePlugin
            | PackageSystem::Nuget
            | PackageSystem::Pub
            | PackageSystem::Cargo
            | PackageSystem::Pypi
            | PackageSystem::SwiftPm,
            Some(_),
        ) => None,
    }
}

/// The public names this build of the scanner can write in clear. A package it
/// does not name was in neither list on `advisory_date`, or comes from the scan
/// itself or from another source than the public registry
/// (`summary.locked_naming` tells which).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PublicCatalog {
    /// Date (`YYYY-MM-DD`) of the public advisory database (OSV) the advisory
    /// names were read from. A package on the public registry that is hashed
    /// had no advisory on that date, or is known only as
    /// malware: those names are left out, because they often copy a
    /// company's internal package.
    pub advisory_date: String,
    /// Rows of the two lists by package system. A system with no advisory list
    /// (`gradle_plugin`) has 0.
    pub names: BTreeMap<PackageSystem, CatalogNames>,
}

/// Sizes of the two lists of one package system. A name can be in both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CatalogNames {
    /// Common public packages.
    pub well_known: u64,
    /// Packages that a public advisory names.
    pub advisories: u64,
}

/// The catalog is part of the build, so an empty section already states it.
impl Default for PublicCatalog {
    fn default() -> Self {
        let maven = catalog::MAVEN.iter().map(|(_, a)| a.len()).sum();
        let sizes = [
            (PackageSystem::Maven, maven, Some(&catalog_advisory::MAVEN)),
            (PackageSystem::GradlePlugin, catalog::PLUGINS.len(), None),
            (
                PackageSystem::Nuget,
                catalog_pkg::NUGET.len(),
                Some(&catalog_advisory::NUGET),
            ),
            (
                PackageSystem::Npm,
                catalog_pkg::NPM.len(),
                Some(&catalog_advisory::NPM),
            ),
            (
                PackageSystem::Packagist,
                catalog_pkg::PACKAGIST.len(),
                Some(&catalog_advisory::PACKAGIST),
            ),
            (
                PackageSystem::Pub,
                catalog_pkg::PUB.len(),
                Some(&catalog_advisory::PUB),
            ),
            (
                PackageSystem::Cargo,
                catalog_pkg::CARGO.len(),
                Some(&catalog_advisory::CARGO),
            ),
            (
                PackageSystem::Pypi,
                catalog_pkg::PYPI.len(),
                Some(&catalog_advisory::PYPI),
            ),
            (
                PackageSystem::SwiftPm,
                catalog_pkg::SWIFTPM.len(),
                Some(&catalog_advisory::SWIFTPM),
            ),
        ];
        let names = sizes.map(|(system, well_known, advisories)| {
            let advisories = advisories.map_or(0, |list| list.rows().len() as u64);
            let well_known = well_known as u64;
            (
                system,
                CatalogNames {
                    well_known,
                    advisories,
                },
            )
        });
        Self {
            advisory_date: catalog_advisory::DATE.to_string(),
            names: names.into(),
        }
    }
}

/// Orders two crate names the way crates.io reads them: `-` and `_` are the
/// same character and case does not matter. `CARGO` is sorted in this order.
pub(super) fn cmp_crate_names(a: &str, b: &str) -> Ordering {
    let fold = |c: u8| match c.to_ascii_lowercase() {
        b'_' => b'-',
        other => other,
    };
    a.bytes().map(fold).cmp(b.bytes().map(fold))
}

/// Orders two ids by their ASCII lower case form, the order `NUGET` is sorted in.
fn cmp_ignoring_case(a: &str, b: &str) -> Ordering {
    a.bytes()
        .map(|c| c.to_ascii_lowercase())
        .cmp(b.bytes().map(|c| c.to_ascii_lowercase()))
}

/// A version after it passed the grammar: dot, dash, underscore or plus
/// separated runs of digits (at most 12) and letters from a closed qualifier
/// list. The field is private, so only [`Version::parse`] builds one.
///
/// ```compile_fail
/// // A `Version` is not built from a string directly.
/// let _ = codecensus::report::Version("1.0".to_string());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Version(String);

/// Qualifier words a version may carry. Lower case.
const QUALIFIERS: &[&str] = &[
    "a",
    "alpha",
    "android",
    "b",
    "beta",
    "canary",
    "cr",
    "dev",
    "final",
    "ga",
    "jdk",
    "jre",
    "m",
    "milestone",
    "next",
    "patch",
    "post",
    "pr",
    "preview",
    "rc",
    "release",
    "sp",
    "snapshot",
];

impl Version {
    /// The version text when it is numbers and closed qualifiers only. A
    /// property reference, range, or any other word gives `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() || text.len() > 64 {
            return None;
        }
        if !text.starts_with(|c: char| c.is_ascii_digit())
            || !text.ends_with(|c: char| c.is_ascii_alphanumeric())
        {
            return None;
        }
        let mut run = String::new();
        let mut digits = true;
        let check = |run: &mut String, digits: bool| -> bool {
            if run.is_empty() {
                return true;
            }
            let ok = if digits {
                run.len() <= 12
            } else {
                QUALIFIERS.contains(&run.to_ascii_lowercase().as_str())
            };
            run.clear();
            ok
        };
        for c in text.chars() {
            if c.is_ascii_digit() || c.is_ascii_alphabetic() {
                let is_digit = c.is_ascii_digit();
                if is_digit != digits && !run.is_empty() && !check(&mut run, digits) {
                    return None;
                }
                digits = is_digit;
                run.push(c);
            } else if matches!(c, '.' | '-' | '_' | '+') {
                if !check(&mut run, digits) {
                    return None;
                }
                digits = true;
            } else {
                return None;
            }
        }
        check(&mut run, digits).then(|| Self(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}

impl JsonSchema for Version {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Version".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A version: numbers and a closed list of qualifiers (SNAPSHOT, RELEASE, rc, ...), separated by . - _ or +.",
            "type": "string",
        })
    }
}

/// What kind of repository a URL points at. The host is never kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RegistryKind {
    MavenCentral,
    Jcenter,
    GoogleMaven,
    Jitpack,
    GradlePluginPortal,
    /// Sonatype OSS and Central Portal.
    Sonatype,
    /// Spring's public repositories.
    Spring,
    /// JBoss and Red Hat public repositories.
    Jboss,
    /// The Apache Software Foundation's repository.
    Apache,
    /// The machine's local Maven repository (`mavenLocal()`).
    MavenLocal,
    /// A directory or `file:` URL in or beside the tree.
    Local,
    /// nuget.org.
    Nuget,
    /// The public npm registry (npmjs.org, and the Yarn mirror of it).
    Npmjs,
    /// GitHub Packages (Maven, npm, NuGet): a registry of an organization's
    /// own packages.
    GithubPackages,
    /// packagist.org, and the public Composer registries of Drupal and of
    /// WordPress plugins.
    Packagist,
    /// pub.dev, and the mirrors of it.
    PubDev,
    /// crates.io and its index.
    CratesIo,
    /// pypi.org and files.pythonhosted.org.
    Pypi,
    /// A composer repository of type `vcs`, `git`, `github`, `svn` and the
    /// like: a dependency fetched from a source repository, not a registry.
    Vcs,
    /// Any other repository: a company or third-party server.
    Custom,
}

/// Hosts of public repositories. A URL host matches when it equals the entry
/// or is a subdomain of it.
const PUBLIC_REGISTRY_HOSTS: &[(&str, RegistryKind)] = &[
    ("repo.maven.apache.org", RegistryKind::MavenCentral),
    ("repo1.maven.org", RegistryKind::MavenCentral),
    ("repo2.maven.org", RegistryKind::MavenCentral),
    ("central.maven.org", RegistryKind::MavenCentral),
    ("jcenter.bintray.com", RegistryKind::Jcenter),
    ("maven.google.com", RegistryKind::GoogleMaven),
    ("dl.google.com", RegistryKind::GoogleMaven),
    ("jitpack.io", RegistryKind::Jitpack),
    ("plugins.gradle.org", RegistryKind::GradlePluginPortal),
    ("oss.sonatype.org", RegistryKind::Sonatype),
    ("s01.oss.sonatype.org", RegistryKind::Sonatype),
    ("central.sonatype.com", RegistryKind::Sonatype),
    ("repo.spring.io", RegistryKind::Spring),
    ("maven.springframework.org", RegistryKind::Spring),
    ("repository.jboss.org", RegistryKind::Jboss),
    ("maven.repository.redhat.com", RegistryKind::Jboss),
    ("repository.apache.org", RegistryKind::Apache),
    ("api.nuget.org", RegistryKind::Nuget),
    ("www.nuget.org", RegistryKind::Nuget),
    ("nuget.org", RegistryKind::Nuget),
    ("registry.npmjs.org", RegistryKind::Npmjs),
    ("registry.npmjs.com", RegistryKind::Npmjs),
    ("registry.yarnpkg.com", RegistryKind::Npmjs),
    ("maven.pkg.github.com", RegistryKind::GithubPackages),
    ("npm.pkg.github.com", RegistryKind::GithubPackages),
    ("nuget.pkg.github.com", RegistryKind::GithubPackages),
    ("packagist.org", RegistryKind::Packagist),
    ("repo.packagist.org", RegistryKind::Packagist),
    ("packages.drupal.org", RegistryKind::Packagist),
    ("wpackagist.org", RegistryKind::Packagist),
    ("pub.dev", RegistryKind::PubDev),
    ("pub.dartlang.org", RegistryKind::PubDev),
    ("pub.flutter-io.cn", RegistryKind::PubDev),
    ("crates.io", RegistryKind::CratesIo),
    ("pypi.org", RegistryKind::Pypi),
    ("pypi.python.org", RegistryKind::Pypi),
    ("files.pythonhosted.org", RegistryKind::Pypi),
];

impl RegistryKind {
    /// Reduces a repository URL (or a path) to its kind. A URL with a
    /// variable, a private host or no recognizable host is `custom`.
    pub fn from_url(url: &str) -> Self {
        let url = url.trim();
        let lower = url.to_ascii_lowercase();
        if lower.starts_with("file:") {
            return Self::Local;
        }
        let Some((_, rest)) = lower.split_once("://") else {
            let looks_like_path = !lower.is_empty()
                && !lower.contains("${")
                && (lower.starts_with(['.', '/', '~']) || lower.contains(['/', '\\']));
            return if looks_like_path {
                Self::Local
            } else {
                Self::Custom
            };
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host = authority.rsplit('@').next().unwrap_or("");
        let host = host.split(':').next().unwrap_or("").trim_end_matches('.');
        PUBLIC_REGISTRY_HOSTS
            .iter()
            .find(|(known, _)| host == *known || host.ends_with(&format!(".{known}")))
            .map_or(Self::Custom, |(_, kind)| *kind)
    }

    /// True for a repository that is not a well-known public registry: the
    /// private dependency indicator. A company server, an organization's
    /// GitHub Packages and a composer source repository all count.
    pub fn is_custom(self) -> bool {
        matches!(self, Self::Custom | Self::GithubPackages | Self::Vcs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_pass_numbers_and_closed_qualifiers_only() {
        for ok in [
            "1",
            "1.8",
            "3.2.1",
            "3.2.1.RELEASE",
            "1.0-SNAPSHOT",
            "2.0.0-M1",
            "4.0.0.RC2",
            "5.3.9-jre",
            "20231105",
            "1.2.3+4",
            "2.0.0-next.7",
            "1.0a1",
            "1.0.post1",
        ] {
            assert!(Version::parse(ok).is_some(), "{ok}");
        }
        for bad in [
            "",
            "${acme.version}",
            "[1.0,2.0)",
            "1.0-ACME",
            "acme",
            "1.0 beta",
            "latest.release",
            "1.+",
            "1234567890123",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn registry_kind_drops_the_host_and_is_not_fooled_by_lookalikes() {
        use RegistryKind::*;
        let cases = [
            ("https://repo.maven.apache.org/maven2", MavenCentral),
            ("https://repo1.maven.org/maven2/", MavenCentral),
            ("https://jitpack.io", Jitpack),
            ("https://user:pw@maven.google.com/", GoogleMaven),
            ("https://nexus.acme.internal:8443/repository/m", Custom),
            ("https://repo1.maven.org.evil.example/maven2", Custom),
            ("https://notjitpack.io", Custom),
            ("file:///opt/repo", Local),
            ("../libs", Local),
            ("${repo.url}", Custom),
            ("", Custom),
        ];
        for (url, kind) in cases {
            assert_eq!(RegistryKind::from_url(url), kind, "{url}");
        }
    }

    #[test]
    fn only_an_exact_catalog_row_is_public() {
        let hit = |ns: Option<&str>, name: &str| catalog_entry(PackageSystem::Maven, ns, name);
        assert!(hit(Some("org.springframework.boot"), "spring-boot-starter-web").is_some());
        assert!(hit(Some("org.postgresql"), "postgresql").is_some());
        // Public group, internal artifact.
        assert!(hit(Some("org.springframework.boot"), "zebrainternal-starter").is_none());
        assert!(hit(Some("org.apache.struts"), "struts-core-zebra").is_none());
        // Internal group under a public prefix.
        assert!(hit(Some("org.apache.zebracorp"), "zebrapayroll-core").is_none());
        assert!(hit(Some("com.google.zebracorp"), "guava").is_none());
        assert!(hit(Some("org.springframeworkx"), "spring-core").is_none());
        assert!(hit(Some("com.zebra"), "x").is_none());
        // Groupless jar names are exact.
        assert!(hit(None, "commons-lang").is_some());
        assert!(hit(None, "Commons-Lang").is_some());
        assert!(hit(None, "commons-zebra").is_none());
        // A groupless jar is matched against the jar list only, never against
        // the artifact id of a coordinate: `core-1.0.jar` is not `core`, and
        // `slf4j-api` as a jar is not a row of the Maven table.
        assert!(hit(None, "core").is_none());
        assert!(hit(None, "api").is_none());
        let plugin = |id: &str| catalog_entry(PackageSystem::GradlePlugin, None, id);
        assert!(plugin("org.springframework.boot").is_some());
        assert!(plugin("java-library").is_some());
        assert!(plugin("org.springframework.boot.zebra").is_none());
        assert!(plugin("org.apache.zebracorp.conventions").is_none());
    }

    #[test]
    fn the_clear_text_comes_from_the_table_not_the_caller() {
        let (group, name) =
            catalog_entry(PackageSystem::Maven, Some("org.slf4j"), "slf4j-api").unwrap();
        let table_group = catalog::MAVEN
            .iter()
            .find(|(g, _)| *g == "org.slf4j")
            .unwrap()
            .0;
        assert!(std::ptr::eq(group.unwrap(), table_group));
        assert_eq!(name, "slf4j-api");
    }

    #[test]
    fn a_caller_supplied_name_never_comes_out_in_clear_unless_it_is_a_row() {
        use crate::engine::privacy::Privacy;
        let mint = |level, system, ns: Option<&str>, name: &str| {
            let ids = Identifiers::new(Privacy::new(level, true, Some("salt")).unwrap());
            let c = Coordinate::mint(&ids, system, ns, name, false);
            serde_json::to_string(&c).unwrap()
        };
        for level in [PrivacyLevel::Hashed, PrivacyLevel::Aggregate] {
            for (system, ns, name) in [
                (PackageSystem::Maven, Some("org.apache"), "zebra-file-stem"),
                (
                    PackageSystem::Maven,
                    Some("org.apache.zebra"),
                    "commons-lang3",
                ),
                (
                    PackageSystem::Maven,
                    Some("org.springframework.boot"),
                    "zebra",
                ),
                (PackageSystem::Maven, None, "zebra"),
                (
                    PackageSystem::GradlePlugin,
                    None,
                    "org.springframework.boot.zebra",
                ),
                (PackageSystem::GradlePlugin, None, "zebra"),
            ] {
                let json = mint(level, system, ns, name);
                assert!(!json.contains("zebra"), "{level:?} {name}: {json}");
                assert!(json.contains("not_public"), "{json}");
            }
        }
        let named = mint(
            PrivacyLevel::Hashed,
            PackageSystem::Maven,
            Some("org.slf4j"),
            "slf4j-api",
        );
        assert!(
            named.contains("slf4j-api") && named.contains("\"public\""),
            "{named}"
        );
        let plain = mint(
            PrivacyLevel::Plain,
            PackageSystem::Maven,
            Some("x.zebra"),
            "zebra",
        );
        assert!(plain.contains("zebra"), "plain names everything: {plain}");
    }

    #[test]
    fn catalog_tables_are_sorted_without_duplicates() {
        fn strictly_sorted(items: &[&str]) -> bool {
            items.windows(2).all(|w| w[0] < w[1])
        }
        let groups: Vec<&str> = catalog::MAVEN.iter().map(|(g, _)| *g).collect();
        assert!(strictly_sorted(&groups), "MAVEN groups");
        for (group, artifacts) in catalog::MAVEN {
            assert!(!artifacts.is_empty(), "{group} has no artifacts");
            assert!(strictly_sorted(artifacts), "artifacts of {group}");
        }
        assert!(strictly_sorted(catalog::PLUGINS), "PLUGINS");
        assert!(strictly_sorted(catalog::JARS), "JARS");
        assert!(
            catalog::JARS.iter().all(|j| *j == j.to_ascii_lowercase()),
            "JARS are lower case"
        );
        let pairs: usize = catalog::MAVEN.iter().map(|(_, a)| a.len()).sum();
        assert!(pairs >= 500, "the catalog stays generous: {pairs}");
    }

    #[test]
    fn package_catalogs_are_sorted_without_duplicates_and_generous() {
        fn strictly_sorted_by<T: ?Sized>(items: &[&T], cmp: impl Fn(&T, &T) -> Ordering) -> bool {
            items.windows(2).all(|w| cmp(w[0], w[1]) == Ordering::Less)
        }
        assert!(
            strictly_sorted_by(catalog_pkg::NUGET, |a: &str, b: &str| cmp_ignoring_case(
                a, b
            )),
            "NUGET sorted by lower case id, no id twice"
        );
        assert!(
            strictly_sorted_by(catalog_pkg::NPM, |a: &str, b: &str| a.cmp(b)),
            "NPM"
        );
        assert!(
            strictly_sorted_by(catalog_pkg::PACKAGIST, |a: &str, b: &str| a.cmp(b)),
            "PACKAGIST"
        );
        assert!(
            strictly_sorted_by(catalog_pkg::PUB, |a: &str, b: &str| a.cmp(b)),
            "PUB"
        );
        assert!(catalog_pkg::PUB.len() >= 100);
        assert!(
            strictly_sorted_by(catalog_pkg::CARGO, cmp_crate_names),
            "CARGO"
        );
        assert!(catalog_pkg::CARGO.len() >= 400);
        assert!(
            catalog_pkg::CARGO.iter().all(|n| !n.is_empty()
                && n.bytes().all(|c| c.is_ascii_lowercase()
                    || c.is_ascii_digit()
                    || c == b'_'
                    || c == b'-')),
            "crate names are lower case [a-z0-9_-]"
        );
        assert!(
            catalog_pkg::PUB.iter().all(|n| !n.is_empty()
                && n.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')),
            "pub names are lower case [a-z0-9_]"
        );
        assert!(
            strictly_sorted_by(catalog_pkg::PYPI, |a: &str, b: &str| a.cmp(b)),
            "PYPI"
        );
        assert!(catalog_pkg::PYPI.len() >= 400);
        assert!(
            catalog_pkg::PYPI.iter().all(|n| !n.is_empty()
                && !n.starts_with('-')
                && !n.ends_with('-')
                && !n.contains("--")
                && n.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')),
            "PyPI names are in PEP 503 normal form"
        );
        assert!(
            strictly_sorted_by(catalog_pkg::SWIFTPM, |a: &str, b: &str| a.cmp(b)),
            "SWIFTPM"
        );
        assert!(
            catalog_pkg::SWIFTPM
                .iter()
                .all(|n| n.split('/').count() == 2
                    && n.bytes().all(|c| c.is_ascii_lowercase()
                        || c.is_ascii_digit()
                        || matches!(c, b'-' | b'_' | b'.' | b'/'))),
            "SwiftPM rows are lower case owner/repo"
        );
        assert!(catalog_pkg::NUGET.len() >= 1500);
        assert!(catalog_pkg::NPM.len() >= 2500);
        assert!(catalog_pkg::PACKAGIST.len() >= 1000);
        assert!(
            catalog_pkg::NPM
                .iter()
                .all(|n| *n == n.to_ascii_lowercase()),
            "npm names are lower case"
        );
        assert!(
            catalog_pkg::PACKAGIST
                .iter()
                .all(|n| *n == n.to_ascii_lowercase() && n.matches('/').count() == 1),
            "packagist names are lower case vendor/name"
        );
        assert!(
            catalog_pkg::NUGET
                .iter()
                .all(|n| !n.is_empty() && !n.contains(['/', ' '])),
            "NuGet ids are plain"
        );
    }

    #[test]
    fn only_an_exact_nuget_npm_or_packagist_row_is_public() {
        let nuget = |name: &str| catalog_entry(PackageSystem::Nuget, None, name);
        assert_eq!(nuget("newtonsoft.json").unwrap().1, "Newtonsoft.Json");
        assert!(nuget("Microsoft.Extensions.Logging").is_some());
        assert!(nuget("Newtonsoft.Json.Zebra").is_none());
        assert!(nuget("Zebra.Newtonsoft.Json").is_none());
        assert!(nuget("Microsoft.Zebra").is_none());
        assert!(catalog_entry(PackageSystem::Nuget, Some("Microsoft"), "Logging").is_none());

        let npm = |scope: Option<&str>, name: &str| catalog_entry(PackageSystem::Npm, scope, name);
        assert!(npm(None, "react").is_some());
        assert!(npm(Some("@babel"), "core").is_some());
        assert!(npm(Some("@types"), "node").is_some());
        // The scope and the unscoped name vouch for nothing.
        assert!(npm(Some("@babel"), "zebra-internal").is_none());
        assert!(npm(Some("@zebra"), "core").is_none());
        assert!(npm(None, "core").is_none());
        assert!(npm(None, "react-zebra").is_none());
        assert!(npm(None, "React").is_none(), "npm names are exact");

        let packagist = |vendor: Option<&str>, name: &str| {
            catalog_entry(PackageSystem::Packagist, vendor, name)
        };
        assert!(packagist(Some("laravel"), "framework").is_some());
        assert!(packagist(Some("symfony"), "console").is_some());
        assert!(packagist(Some("laravel"), "zebra-internal").is_none());
        assert!(packagist(Some("zebra"), "framework").is_none());
        assert!(packagist(None, "framework").is_none());

        let pubdev = |ns: Option<&str>, name: &str| catalog_entry(PackageSystem::Pub, ns, name);
        assert!(pubdev(None, "flutter_riverpod").is_some());
        assert!(pubdev(None, "http").is_some());
        assert!(pubdev(None, "http_zebra").is_none());
        assert!(pubdev(None, "core").is_none());
        assert!(pubdev(None, "Http").is_none(), "pub names are exact");
        assert!(pubdev(Some("acme"), "http").is_none());

        let cargo = |ns: Option<&str>, name: &str| catalog_entry(PackageSystem::Cargo, ns, name);
        assert_eq!(cargo(None, "serde_json").unwrap().1, "serde_json");
        assert_eq!(cargo(None, "serde-json").unwrap().1, "serde_json");
        assert_eq!(cargo(None, "TOKIO_UTIL").unwrap().1, "tokio-util");
        assert!(cargo(None, "serde_zebra").is_none());
        assert!(cargo(None, "core").is_none());
        assert!(cargo(Some("acme"), "serde").is_none());
        let pypi = |ns: Option<&str>, name: &str| catalog_entry(PackageSystem::Pypi, ns, name);
        assert!(pypi(None, "django").is_some());
        assert!(pypi(None, "django-cors-headers").is_some());
        assert!(pypi(None, "django-zebra-internal").is_none());
        assert!(pypi(None, "Django").is_none(), "names are normalized first");
        assert!(pypi(Some("acme"), "django").is_none());

        let swiftpm =
            |ns: Option<&str>, name: &str| catalog_entry(PackageSystem::SwiftPm, ns, name);
        assert!(swiftpm(None, "alamofire/alamofire").is_some());
        assert!(swiftpm(None, "vapor/vapor").is_some());
        assert!(
            swiftpm(None, "alamofire").is_none(),
            "a bare name is not a row"
        );
        assert!(
            swiftpm(None, "acme/alamofire").is_none(),
            "a fork is not a row"
        );
        assert!(swiftpm(Some("acme"), "alamofire/alamofire").is_none());
    }

    /// Advisory rows of each system, with the way a caller spells one.
    fn advisory_rows() -> Vec<(PackageSystem, &'static Names)> {
        vec![
            (PackageSystem::Maven, &catalog_advisory::MAVEN),
            (PackageSystem::Nuget, &catalog_advisory::NUGET),
            (PackageSystem::Npm, &catalog_advisory::NPM),
            (PackageSystem::Packagist, &catalog_advisory::PACKAGIST),
            (PackageSystem::Pub, &catalog_advisory::PUB),
            (PackageSystem::Cargo, &catalog_advisory::CARGO),
            (PackageSystem::Pypi, &catalog_advisory::PYPI),
            (PackageSystem::SwiftPm, &catalog_advisory::SWIFTPM),
        ]
    }

    fn split(system: PackageSystem, row: &str) -> (Option<&str>, &str) {
        let separator = match system {
            PackageSystem::Maven => ':',
            PackageSystem::Packagist => '/',
            PackageSystem::Npm if row.starts_with('@') => '/',
            _ => return (None, row),
        };
        let (namespace, name) = row.split_once(separator).unwrap();
        (Some(namespace), name)
    }

    #[test]
    fn every_package_a_public_advisory_names_is_found_and_so_can_be_checked() {
        for (system, names) in advisory_rows() {
            assert!(!names.rows().is_empty(), "{system:?}");
            for row in names.rows() {
                let (namespace, name) = split(system, row);
                assert!(
                    catalog_entry(system, namespace, name).is_some(),
                    "{system:?} {row}: the list is not in search order"
                );
            }
        }
        // As a lockfile spells them, which is not how the row does.
        for (system, namespace, name) in [
            (PackageSystem::Packagist, Some("KnpLabs"), "knp-snappy"),
            (PackageSystem::Nuget, None, "SYSTEM.TEXT.JSON"),
        ] {
            assert!(catalog_entry(system, namespace, name).is_some(), "{name}");
        }
    }

    #[test]
    fn a_private_name_beside_an_advisory_name_stays_hashed() {
        use crate::engine::privacy::Privacy;
        for level in [PrivacyLevel::Hashed, PrivacyLevel::Aggregate] {
            let ids = Identifiers::new(Privacy::new(level, false, Some("salt")).unwrap());
            for (system, names) in advisory_rows() {
                let row = names.rows()[names.rows().len() / 2];
                let (namespace, name) = split(system, row);
                // The names that sort right beside a row, and one that shares
                // its namespace.
                for private in [
                    format!("{name}-zebracorp"),
                    format!("{name}zebracorp"),
                    format!("zebracorp-{name}"),
                    "zebracorp".to_string(),
                ] {
                    let purl = Purl::mint(&ids, system, namespace, &private, false, false);
                    let text = purl.map_or(String::new(), |p| p.as_str().to_string());
                    assert!(!text.contains("zebra"), "{level:?} {system:?}: {text}");
                    let coordinate = Coordinate::mint(&ids, system, namespace, &private, false);
                    assert_eq!(coordinate.visibility(), Visibility::NotPublic);
                    assert!(!coordinate.is_named());
                }
                // The row's own name is hashed when the scan declares it or it
                // comes from a git, file or alias source.
                for (own, foreign) in [(true, false), (false, true)] {
                    let purl = Purl::mint(&ids, system, namespace, name, own, foreign);
                    let text = purl.map_or(String::new(), |p| p.as_str().to_string());
                    assert!(!text.contains(name), "{level:?} {system:?}: {text}");
                }
            }
        }
    }

    /// A package that is malware often copies an internal name. A real package
    /// that was hijacked for some releases is still a public one.
    #[test]
    fn a_package_that_is_malware_is_not_named_and_a_hijacked_one_is() {
        use crate::engine::privacy::Privacy;
        let privacy = Privacy::new(PrivacyLevel::Hashed, false, Some("salt")).unwrap();
        let ids = Identifiers::new(privacy);
        let named = |system, name| {
            Purl::mint(&ids, system, None, name, false, false)
                .is_some_and(|purl| purl.as_str().ends_with(&format!("/{name}")))
        };
        assert!(!named(PackageSystem::Npm, "ali-contributor"));
        assert!(!named(PackageSystem::Cargo, "mysten-metrics"));
        assert!(named(PackageSystem::Npm, "ua-parser-js"));
        assert!(named(PackageSystem::Pypi, "num2words"));
    }

    #[test]
    fn the_public_catalog_states_its_date_and_sizes() {
        let catalog = PublicCatalog::default();
        assert_eq!(catalog.advisory_date.len(), "2026-01-01".len());
        assert_eq!(catalog.names.len(), 9);
        for (system, names) in &catalog.names {
            assert!(names.well_known > 0, "{system:?}");
            assert_eq!(
                names.advisories == 0,
                *system == PackageSystem::GradlePlugin,
                "{system:?}"
            );
        }
    }

    #[test]
    fn registry_kind_reduces_npm_nuget_and_composer_hosts() {
        use RegistryKind::*;
        let cases = [
            ("https://api.nuget.org/v3/index.json", Nuget),
            ("https://registry.npmjs.org/", Npmjs),
            ("https://registry.yarnpkg.com", Npmjs),
            ("https://npm.pkg.github.com/", GithubPackages),
            (
                "https://nuget.pkg.github.com/acme/index.json",
                GithubPackages,
            ),
            ("https://repo.packagist.org", Packagist),
            ("https://packages.drupal.org/8", Packagist),
            ("https://packagist.org.evil.example/", Custom),
            ("https://pub.dev", PubDev),
            ("https://pub.dartlang.org/", PubDev),
            ("https://pub.dev.evil.example", Custom),
            ("https://pub.acme.internal", Custom),
            ("sparse+https://index.crates.io/", CratesIo),
            ("https://github.com/rust-lang/crates.io-index", Custom),
            ("https://crates.io.evil.example/", Custom),
            ("https://crates.acme.internal/index", Custom),
            ("https://pypi.org/simple", Pypi),
            ("https://files.pythonhosted.org/packages/x", Pypi),
            ("https://pypi.org.evil.example/simple", Custom),
            ("https://pypi.acme.internal/simple", Custom),
            ("https://pkgs.acme.internal/nuget/v3/index.json", Custom),
        ];
        for (url, kind) in cases {
            assert_eq!(RegistryKind::from_url(url), kind, "{url}");
        }
        assert!(GithubPackages.is_custom() && Vcs.is_custom() && Custom.is_custom());
        assert!(
            !Nuget.is_custom()
                && !Npmjs.is_custom()
                && !Packagist.is_custom()
                && !PubDev.is_custom()
                && !CratesIo.is_custom()
                && !Pypi.is_custom()
        );
    }
}
