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
//!   (`catalog.rs`; Gradle plugin ids and groupless jar names by exact match).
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

use schemars::JsonSchema;
use serde::Serialize;

use super::catalog;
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
}

impl PackageSystem {
    fn tag(self) -> &'static str {
        match self {
            Self::Maven => "maven",
            Self::GradlePlugin => "gradle_plugin",
        }
    }
}

/// Whether a coordinate may be named in the Report, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// An exact row of the collector's catalog of public coordinates. Named in
    /// clear at every privacy level.
    Public,
    /// The namespace is declared by a project in the scan: the client's own
    /// module. An identifier, never named outside `plain`.
    DeclaredInScan,
    /// Neither in the catalog nor declared in the scan: an internal library
    /// from another repository, or a public one the catalog does not list. An
    /// identifier, never named outside `plain`.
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
    system: PackageSystem,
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
        let entry = if declared_in_scan {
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

/// The catalog row for a coordinate: the group and artifact (or plugin id) as
/// the table stores them. Only an exact row matches; a group or prefix alone
/// vouches for nothing. The returned strings are the table's own, so the
/// caller's text never reaches the Report through this path.
fn catalog_entry(
    system: PackageSystem,
    namespace: Option<&str>,
    name: &str,
) -> Option<(Option<&'static str>, &'static str)> {
    match (system, namespace) {
        (PackageSystem::Maven, Some(group)) => {
            let (group, artifacts) = catalog::MAVEN
                .binary_search_by(|(g, _)| (*g).cmp(group))
                .ok()
                .map(|i| catalog::MAVEN[i])?;
            let at = artifacts.binary_search_by(|a| (*a).cmp(name)).ok()?;
            Some((Some(group), artifacts[at]))
        }
        // A jar name has no group: only a well-known artifact id is public.
        (PackageSystem::Maven, None) => {
            let lower = name.to_ascii_lowercase();
            if let Ok(i) = catalog::JARS.binary_search_by(|j| (*j).cmp(lower.as_str())) {
                return Some((None, catalog::JARS[i]));
            }
            catalog::MAVEN
                .iter()
                .flat_map(|(_, artifacts)| artifacts.iter())
                .find(|a| a.eq_ignore_ascii_case(name))
                .map(|a| (None, *a))
        }
        (PackageSystem::GradlePlugin, None) => {
            let at = catalog::PLUGINS.binary_search_by(|p| (*p).cmp(name)).ok()?;
            Some((None, catalog::PLUGINS[at]))
        }
        (PackageSystem::GradlePlugin, Some(_)) => None,
    }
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
    "alpha",
    "android",
    "b",
    "beta",
    "cr",
    "dev",
    "final",
    "ga",
    "jdk",
    "jre",
    "m",
    "milestone",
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

    /// True for a repository that is not a well-known public one: the private
    /// dependency indicator.
    pub fn is_custom(self) -> bool {
        matches!(self, Self::Custom)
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
}
