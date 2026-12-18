//! Vetted types for package coordinates, versions and registries.
//!
//! A dependency coordinate (`org.springframework.boot:spring-boot-starter-web`)
//! is a public fact, but the client's own coordinates are identifiers: a
//! groupId or artifactId can carry the company or a product name. Likewise a
//! repository URL names an internal host. So nothing here takes a free string
//! from an extractor into the Report as text:
//!
//! - [`Coordinate`] is built only by the engine, from a name the extractor
//!   hands to `Scan::coordinate`. The engine decides by a closed catalog
//!   ([`catalog`]) whether the coordinate is a public one and may be written in
//!   clear. Anything else is an [`Ident`] (salted in `hashed`, absent in
//!   `aggregate`). The text sits in a private [`PublicName`], so no extractor
//!   can put a string of its choosing there.
//! - [`Version`] holds a string only after it passes a strict grammar: numeric
//!   runs and a closed list of qualifiers (`SNAPSHOT`, `RELEASE`, `rc`, ...).
//!   A version with any other word is not a `Version`.
//! - [`RegistryKind`] reduces a repository URL to a closed kind. The host is
//!   read and dropped; only the kind survives.
//!
//! `plain` privacy shows every name, as it does everywhere else.

use std::cmp::Ordering;

use schemars::JsonSchema;
use serde::Serialize;

use super::privacy::{Ident, Identifiers, PrivacyLevel};
use super::vocab::ScanEntityKind;

/// Which package ecosystem a coordinate belongs to. One variant per naming
/// scheme; a new ecosystem adds a variant and a catalog arm in [`is_public`].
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
    /// In the collector's catalog of public coordinates. Named in clear at
    /// every privacy level.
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
pub struct PublicName(String);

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
        let well_formed = well_formed(name) && namespace.is_none_or(well_formed);
        let visibility = if declared_in_scan {
            Visibility::DeclaredInScan
        } else if well_formed && is_public(system, namespace, name) {
            Visibility::Public
        } else {
            Visibility::NotPublic
        };
        let level = ids.level();
        let named = visibility == Visibility::Public || level == PrivacyLevel::Plain;
        let (namespace_text, name_text) = if named {
            (
                namespace.map(|n| PublicName(n.to_string())),
                Some(PublicName(name.to_string())),
            )
        } else {
            (None, None)
        };
        let id = if named {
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

/// A name the catalog will consider: short, with only the characters a
/// coordinate part has. Keeps text like `${x}` or a path out of clear.
fn well_formed(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// `name` starts with `prefix` at a segment boundary: equal, or followed by a dot.
fn under_namespace(name: &str, prefix: &str) -> bool {
    name == prefix
        || name
            .strip_prefix(prefix)
            .is_some_and(|r| r.starts_with('.'))
}

fn is_public(system: PackageSystem, namespace: Option<&str>, name: &str) -> bool {
    let lower_name = name.to_ascii_lowercase();
    match (system, namespace) {
        (PackageSystem::Maven, Some(group)) => {
            let group = group.to_ascii_lowercase();
            PUBLIC_GROUPS.iter().any(|p| under_namespace(&group, p))
        }
        // A jar name has no group: only a well-known artifact is public.
        (PackageSystem::Maven, None) => PUBLIC_ARTIFACTS.contains(&lower_name.as_str()),
        (PackageSystem::GradlePlugin, _) => {
            PUBLIC_PLUGINS.contains(&lower_name.as_str())
                || PUBLIC_GROUPS
                    .iter()
                    .any(|p| under_namespace(&lower_name, p))
        }
    }
}

/// Reverse-DNS namespaces owned by public projects and vendors. A group at or
/// under one of these is a published library. Lower case.
const PUBLIC_GROUPS: &[&str] = &[
    "antlr",
    "aopalliance",
    "asm",
    "ch.qos.logback",
    "ch.qos.reload4j",
    "cglib",
    "com.amazonaws",
    "com.auth0",
    "com.azure",
    "com.fasterxml",
    "com.github.ben-manes",
    "com.github.spotbugs",
    "com.google",
    "com.h2database",
    "com.jayway",
    "com.mysql",
    "com.oracle",
    "com.rabbitmq",
    "com.squareup",
    "com.sun",
    "com.thoughtworks.xstream",
    "com.microsoft.sqlserver",
    "com.zaxxer",
    "commons-beanutils",
    "commons-cli",
    "commons-codec",
    "commons-collections",
    "commons-dbcp",
    "commons-digester",
    "commons-fileupload",
    "commons-httpclient",
    "commons-io",
    "commons-lang",
    "commons-logging",
    "commons-net",
    "commons-pool",
    "commons-validator",
    "dom4j",
    "io.github.resilience4j",
    "io.grpc",
    "io.jsonwebtoken",
    "io.lettuce",
    "io.micrometer",
    "io.netty",
    "io.opentelemetry",
    "io.projectreactor",
    "io.prometheus",
    "io.reactivex",
    "io.rest-assured",
    "io.spring",
    "io.swagger",
    "jakarta",
    "javassist",
    "javax",
    "joda-time",
    "junit",
    "log4j",
    "mysql",
    "net.bytebuddy",
    "net.sf.ehcache",
    "net.sourceforge",
    "org.antlr",
    "org.apache",
    "org.aspectj",
    "org.assertj",
    "org.bouncycastle",
    "org.codehaus",
    "org.ehcache",
    "org.elasticsearch",
    "org.eclipse",
    "org.flywaydb",
    "org.freemarker",
    "org.glassfish",
    "org.hamcrest",
    "org.hibernate",
    "org.javassist",
    "org.jboss",
    "org.jdom",
    "org.jetbrains",
    "org.joda",
    "org.json",
    "org.junit",
    "org.keycloak",
    "org.liquibase",
    "org.mapstruct",
    "org.mariadb",
    "org.mockito",
    "org.mongodb",
    "org.mybatis",
    "org.neo4j",
    "org.opensaml",
    "org.ow2",
    "org.postgresql",
    "org.projectlombok",
    "org.quartz-scheduler",
    "org.scala-lang",
    "org.slf4j",
    "org.springframework",
    "org.testcontainers",
    "org.thymeleaf",
    "org.wildfly",
    "org.yaml",
    "redis.clients",
    "software.amazon",
    "struts",
    "xalan",
    "xerces",
    "xml-apis",
];

/// Well-known artifact ids, for jars whose name has no group. Exact names, so
/// `commons-lang` is public and `commons-acme` is not. Lower case.
const PUBLIC_ARTIFACTS: &[&str] = &[
    "activation",
    "ant",
    "ant-launcher",
    "antlr",
    "aopalliance",
    "asm",
    "aspectjrt",
    "aspectjweaver",
    "axis",
    "axis-jaxrpc",
    "axis-saaj",
    "bcmail-jdk15",
    "bcprov-jdk15",
    "c3p0",
    "castor",
    "catalina",
    "cglib",
    "cglib-nodep",
    "commons-beanutils",
    "commons-cli",
    "commons-codec",
    "commons-collections",
    "commons-collections4",
    "commons-configuration",
    "commons-dbcp",
    "commons-digester",
    "commons-discovery",
    "commons-email",
    "commons-fileupload",
    "commons-httpclient",
    "commons-io",
    "commons-lang",
    "commons-lang3",
    "commons-logging",
    "commons-math",
    "commons-net",
    "commons-pool",
    "commons-text",
    "commons-validator",
    "derby",
    "dom4j",
    "ehcache",
    "ehcache-core",
    "freemarker",
    "gson",
    "guava",
    "h2",
    "hamcrest-core",
    "hibernate",
    "hibernate-core",
    "hibernate-validator",
    "hsqldb",
    "httpclient",
    "httpcore",
    "itext",
    "jackson-annotations",
    "jackson-core",
    "jackson-databind",
    "jakarta.servlet-api",
    "javassist",
    "javax.servlet-api",
    "jaxb-api",
    "jaxen",
    "jcifs",
    "jdom",
    "jsp-api",
    "joda-time",
    "jstl",
    "jta",
    "junit",
    "log4j",
    "log4j-api",
    "log4j-core",
    "logback-classic",
    "logback-core",
    "lucene-core",
    "mail",
    "mockito-core",
    "mysql-connector-java",
    "ognl",
    "ojdbc14",
    "ojdbc6",
    "ojdbc7",
    "ojdbc8",
    "opencsv",
    "persistence-api",
    "poi",
    "poi-ooxml",
    "postgresql",
    "quartz",
    "saaj",
    "servlet-api",
    "slf4j-api",
    "slf4j-log4j12",
    "slf4j-simple",
    "snakeyaml",
    "spring",
    "spring-aop",
    "spring-beans",
    "spring-context",
    "spring-core",
    "spring-jdbc",
    "spring-orm",
    "spring-tx",
    "spring-web",
    "spring-webmvc",
    "standard",
    "struts",
    "struts-core",
    "struts-el",
    "struts-extras",
    "struts-taglib",
    "struts-tiles",
    "struts2-core",
    "tiles-core",
    "velocity",
    "wsdl4j",
    "xalan",
    "xercesimpl",
    "xml-apis",
    "xmlbeans",
    "xstream",
    "xwork",
    "xwork-core",
];

/// Gradle plugin ids that ship with Gradle or a major public project.
const PUBLIC_PLUGINS: &[&str] = &[
    "application",
    "base",
    "checkstyle",
    "distribution",
    "ear",
    "eclipse",
    "groovy",
    "idea",
    "jacoco",
    "java",
    "java-gradle-plugin",
    "java-library",
    "java-platform",
    "jvm-test-suite",
    "maven",
    "maven-publish",
    "pmd",
    "scala",
    "signing",
    "war",
];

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
    fn group_catalog_matches_at_a_boundary() {
        assert!(is_public(
            PackageSystem::Maven,
            Some("org.springframework.boot"),
            "x"
        ));
        assert!(!is_public(
            PackageSystem::Maven,
            Some("org.springframeworkx"),
            "x"
        ));
        assert!(!is_public(PackageSystem::Maven, Some("com.acme"), "x"));
        assert!(is_public(PackageSystem::Maven, None, "commons-lang"));
        assert!(!is_public(PackageSystem::Maven, None, "commons-acme"));
    }
}
