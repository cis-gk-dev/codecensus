//! Infra and delivery: Dockerfiles, compose, Kubernetes, Helm, Terraform,
//! CloudFormation, CI configs, deployment descriptors and app servers.
//!
//! File names pick the kind (`Dockerfile`, `.gitlab-ci.yml`, a workflow
//! directory) and are never kept. An image reference is sorted by
//! [`image_family`] into a closed family; its registry, name and tag are
//! dropped. A Kubernetes `kind` is a variant of a closed enum picked by an
//! exact table, a service name is counted and not read.

use std::collections::{BTreeMap, BTreeSet};

use crate::extract::FileInput;
use crate::extractors::manifests::xml;
use crate::report::{
    AppServer, BaseImageFamily as F, CiSystem, DeploymentKind, IacKind, Infra, KubernetesKind as K,
    ScheduleKind,
};

use super::names::Hit;
use super::{yaml, Seen};

#[derive(Default)]
pub(super) struct Found {
    dockerfiles: u64,
    base_images: BTreeMap<F, u64>,
    compose_files: u64,
    compose_services: u64,
    compose_images: BTreeMap<F, u64>,
    kubernetes_files: u64,
    kubernetes_kinds: BTreeMap<K, u64>,
    helm_charts: u64,
    iac: BTreeMap<IacKind, u64>,
    ci: BTreeMap<CiSystem, u64>,
    deployment: BTreeMap<DeploymentKind, u64>,
    application_platforms: BTreeMap<AppServer, u64>,
}

fn bump<T: Ord>(map: &mut BTreeMap<T, u64>, key: T, n: u64) {
    *map.entry(key).or_default() += n;
}

impl Found {
    pub(super) fn fold(self, infra: &mut Infra) {
        infra.dockerfiles += self.dockerfiles;
        infra.compose_files += self.compose_files;
        infra.compose_services += self.compose_services;
        infra.kubernetes_files += self.kubernetes_files;
        infra.helm_charts += self.helm_charts;
        merge(&mut infra.base_images, self.base_images);
        merge(&mut infra.compose_images, self.compose_images);
        merge(&mut infra.kubernetes_kinds, self.kubernetes_kinds);
        merge(&mut infra.iac, self.iac);
        merge(&mut infra.ci, self.ci);
        merge(&mut infra.deployment, self.deployment);
        merge(&mut infra.application_platforms, self.application_platforms);
    }
}

fn merge<T: Ord>(into: &mut BTreeMap<T, u64>, from: BTreeMap<T, u64>) {
    for (key, n) in from {
        bump(into, key, n);
    }
}

fn is_yaml(file: &FileInput) -> bool {
    file.has_extension("yml") || file.has_extension("yaml")
}

fn is_dockerfile(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    name == "dockerfile"
        || name == "containerfile"
        || name.starts_with("dockerfile.")
        || name.starts_with("containerfile.")
        || name.ends_with(".dockerfile")
        || name.ends_with(".containerfile")
}

fn is_compose(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    is_yaml(file) && (name.starts_with("docker-compose") || name.starts_with("compose."))
}

fn ci_system(file: &FileInput) -> Option<CiSystem> {
    let name = file.name_lowercase();
    if file.in_dir(".github") && file.in_dir("workflows") && is_yaml(file) {
        return Some(CiSystem::GithubActions);
    }
    if file.in_dir(".circleci") && (name == "config.yml" || name == "config.yaml") {
        return Some(CiSystem::Circleci);
    }
    match name.as_str() {
        ".gitlab-ci.yml" | ".gitlab-ci.yaml" => Some(CiSystem::GitlabCi),
        "azure-pipelines.yml" | "azure-pipelines.yaml" => Some(CiSystem::AzurePipelines),
        "bitbucket-pipelines.yml" => Some(CiSystem::Bitbucket),
        "jenkinsfile" => Some(CiSystem::Jenkins),
        _ if name.starts_with("jenkinsfile.") || name.ends_with(".jenkinsfile") => {
            Some(CiSystem::Jenkins)
        }
        _ => None,
    }
}

/// The app server a file name implies, when the name alone decides.
fn server_for_name(name: &str) -> Option<AppServer> {
    Some(match name {
        "weblogic.xml" | "weblogic-application.xml" | "weblogic-ejb-jar.xml" => AppServer::Weblogic,
        "jboss-web.xml"
        | "jboss-deployment-structure.xml"
        | "jboss-ejb3.xml"
        | "standalone.xml" => AppServer::Wildfly,
        "ibm-web-ext.xml"
        | "ibm-web-bnd.xml"
        | "ibm-application-bnd.xml"
        | "ibm-application-ext.xml"
        | "ibm-ejb-jar-bnd.xml" => AppServer::Websphere,
        "glassfish-web.xml"
        | "glassfish-application.xml"
        | "glassfish-resources.xml"
        | "sun-web.xml"
        | "sun-application.xml" => AppServer::Glassfish,
        "jetty.xml" | "jetty-web.xml" | "jetty-env.xml" => AppServer::Jetty,
        "tomcat-users.xml" | "catalina.properties" | "catalina.policy" => AppServer::Tomcat,
        "nginx.conf" => AppServer::Nginx,
        "httpd.conf" | "apache2.conf" | ".htaccess" => AppServer::ApacheHttpd,
        "applicationhost.config" => AppServer::Iis,
        _ => return None,
    })
}

pub(super) fn wants_binary(file: &FileInput) -> bool {
    file.has_extension("war") || file.has_extension("ear")
}

/// Text files this module reads. Anything else the other readers want is not
/// looked at here.
pub(super) fn wants_text(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    is_dockerfile(file)
        || is_yaml(file)
        || ci_system(file).is_some()
        || name == "procfile"
        || name == "web.config"
        || name == "pom.xml"
        || name == "build.gradle"
        || name == "build.gradle.kts"
        || name == "chart.yaml"
        || server_for_name(&name).is_some()
        || matches!(name.as_str(), "server.xml" | "context.xml")
        || ["tf", "service", "timer", "json", "template", "cfn"]
            .iter()
            .any(|e| file.has_extension(e))
}

pub(super) fn read_binary(file: &FileInput, found: &mut Found) {
    if file.has_extension("war") {
        bump(&mut found.deployment, DeploymentKind::War, 1);
    }
    if file.has_extension("ear") {
        bump(&mut found.deployment, DeploymentKind::Ear, 1);
    }
}

pub(super) fn read(file: &FileInput, text: &str, found: &mut Found, seen: &mut Seen) {
    let name = file.name_lowercase();
    if let Some(ci) = ci_system(file) {
        bump(&mut found.ci, ci, 1);
    }
    if is_dockerfile(file) {
        found.dockerfiles += 1;
        dockerfile(text, found);
    }
    if file.has_extension("tf") {
        bump(&mut found.iac, IacKind::Terraform, 1);
    }
    if cloudformation(file, text) {
        bump(&mut found.iac, IacKind::Cloudformation, 1);
    }
    if is_yaml(file) {
        yaml_file(file, &name, text, found);
    }
    deployment(file, &name, text, found, seen);
    if let Some(server) = server_for_name(&name) {
        bump(&mut found.application_platforms, server, 1);
    }
    if name == "server.xml" || name == "context.xml" {
        server_xml(&name, text, found);
    }
}

fn cloudformation(file: &FileInput, text: &str) -> bool {
    let candidate = is_yaml(file)
        || ["json", "template", "cfn"]
            .iter()
            .any(|e| file.has_extension(e));
    candidate
        && (text.contains("AWSTemplateFormatVersion")
            || (text.contains("Resources") && text.contains("Type: AWS::"))
            || (text.contains("\"Resources\"") && text.contains("\"Type\": \"AWS::")))
}

fn deployment(file: &FileInput, name: &str, text: &str, found: &mut Found, seen: &mut Seen) {
    match name {
        "procfile" => bump(&mut found.deployment, DeploymentKind::Procfile, 1),
        "web.config" => {
            bump(&mut found.deployment, DeploymentKind::IisConfig, 1);
            bump(&mut found.application_platforms, AppServer::Iis, 1);
        }
        "pom.xml" => {
            if let Some(doc) = xml::parse(text) {
                let packaging = doc
                    .root_element()
                    .children()
                    .find(|c| c.is_element() && c.tag_name().name() == "packaging")
                    .and_then(|c| c.text())
                    .map(str::trim);
                match packaging {
                    Some("war") => bump(&mut found.deployment, DeploymentKind::War, 1),
                    Some("ear") => bump(&mut found.deployment, DeploymentKind::Ear, 1),
                    _ => {}
                }
            }
        }
        "build.gradle" | "build.gradle.kts" => {
            for plugin in gradle_plugins(text) {
                match plugin.as_str() {
                    "war" => bump(&mut found.deployment, DeploymentKind::War, 1),
                    "ear" => bump(&mut found.deployment, DeploymentKind::Ear, 1),
                    _ => {}
                }
            }
        }
        _ => {}
    }
    if file.has_extension("service") && text.contains("[Service]") {
        bump(&mut found.deployment, DeploymentKind::SystemdService, 1);
    }
    if file.has_extension("timer") && text.contains("[Timer]") {
        bump(&mut found.deployment, DeploymentKind::SystemdTimer, 1);
        seen.use_of(Hit::Sched(ScheduleKind::SystemdTimer));
    }
}

/// Plugin ids a Gradle build applies, in the forms `id 'war'`, `id("war")`,
/// `apply plugin: 'war'` and `` `war` ``. The line is read for the id only.
fn gradle_plugins(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let squeezed: String = line
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| if c == '"' { '\'' } else { c })
            .collect();
        for prefix in ["id'", "id('", "applyplugin:'", "plugin:'"] {
            if let Some(rest) = squeezed.strip_prefix(prefix) {
                if let Some(end) = rest.find('\'') {
                    out.insert(rest[..end].to_string());
                }
            }
        }
        if let Some(rest) = squeezed.strip_prefix('`') {
            if let Some(end) = rest.find('`') {
                out.insert(rest[..end].to_string());
            }
        }
    }
    out
}

/// `server.xml` and `context.xml`: the root element tells Tomcat from Liberty.
fn server_xml(name: &str, text: &str, found: &mut Found) {
    let Some(doc) = xml::parse(text) else {
        return;
    };
    let root = doc.root_element();
    let server = match (name, root.tag_name().name()) {
        ("server.xml", "Server") | ("context.xml", "Context") => Some(AppServer::Tomcat),
        ("server.xml", "server")
            if doc
                .descendants()
                .any(|n| n.is_element() && n.tag_name().name() == "featureManager") =>
        {
            Some(AppServer::Liberty)
        }
        _ => None,
    };
    if let Some(server) = server {
        bump(&mut found.application_platforms, server, 1);
    }
}

/// Stages and base image families. A stage that builds on an earlier stage's
/// alias is not a base image.
fn dockerfile(text: &str, found: &mut Found) {
    let mut aliases: BTreeSet<String> = BTreeSet::new();
    for raw in text.lines() {
        let line = raw.trim();
        let Some(rest) = strip_instruction(line, "from") else {
            continue;
        };
        let mut words = rest.split_whitespace().filter(|w| !w.starts_with("--"));
        let Some(image) = words.next() else {
            continue;
        };
        let alias = match (words.next(), words.next()) {
            (Some(as_word), Some(alias)) if as_word.eq_ignore_ascii_case("as") => {
                Some(alias.to_ascii_lowercase())
            }
            _ => None,
        };
        if !aliases.contains(&image.to_ascii_lowercase()) {
            bump(&mut found.base_images, image_family(image), 1);
        }
        if let Some(alias) = alias {
            aliases.insert(alias);
        }
    }
}

fn strip_instruction<'a>(line: &'a str, instruction: &str) -> Option<&'a str> {
    let head = line.get(..instruction.len())?;
    let rest = line.get(instruction.len()..)?;
    (head.eq_ignore_ascii_case(instruction) && rest.starts_with(char::is_whitespace))
        .then(|| rest.trim())
}

/// The family of an image reference. The registry, namespace, name and tag are
/// matched against the table and dropped.
pub(super) fn image_family(image: &str) -> F {
    let image = image.trim();
    if image.contains('$') {
        return F::Unresolved;
    }
    let image = image.split('@').next().unwrap_or("").to_ascii_lowercase();
    if image == "scratch" {
        return F::Scratch;
    }
    let mut segments: Vec<&str> = image.split('/').collect();
    if segments.len() > 1
        && (segments[0].contains('.') || segments[0].contains(':') || segments[0] == "localhost")
    {
        segments.remove(0);
    }
    let last = segments.pop().unwrap_or("");
    let name = last.split(':').next().unwrap_or("");
    let first = segments.first().copied().unwrap_or("");
    if first == "dotnet" || (first == "microsoft" && name.starts_with("dotnet")) || name == "dotnet"
    {
        return F::Dotnet;
    }
    if segments.contains(&"payara") {
        return F::Payara;
    }
    match name {
        "openjdk" => F::Openjdk,
        "eclipse-temurin" | "adoptopenjdk" => F::Temurin,
        "amazoncorretto" | "corretto" => F::Corretto,
        "ibmjava" | "ibm-semeru-runtimes" => F::Ibm,
        "tomcat" => F::Tomcat,
        "jetty" => F::Jetty,
        "wildfly" => F::Wildfly,
        "open-liberty" | "websphere-liberty" => F::Liberty,
        "node" => F::Node,
        "nginx" => F::Nginx,
        "httpd" => F::Httpd,
        "php" | "php-fpm" => F::Php,
        "python" => F::Python,
        "ruby" => F::Ruby,
        "golang" => F::Golang,
        "maven" => F::Maven,
        "gradle" => F::Gradle,
        "alpine" => F::Alpine,
        "ubuntu" => F::Ubuntu,
        "debian" => F::Debian,
        "centos" => F::Centos,
        "rhel" | "ubi" | "ubi7" | "ubi8" | "ubi9" | "ubi-minimal" | "ubi8-minimal"
        | "ubi9-minimal" => F::Rhel,
        "amazonlinux" => F::Amazonlinux,
        "busybox" => F::Busybox,
        "mysql" => F::Mysql,
        "postgres" => F::Postgres,
        "mariadb" => F::Mariadb,
        "mongo" => F::Mongo,
        "redis" => F::Redis,
        "rabbitmq" => F::Rabbitmq,
        "kafka" => F::Kafka,
        _ => F::Other,
    }
}

/// Kubernetes `kind` values, exact.
fn kubernetes_kind(kind: &str) -> K {
    match kind {
        "Deployment" => K::Deployment,
        "StatefulSet" => K::StatefulSet,
        "DaemonSet" => K::DaemonSet,
        "ReplicaSet" => K::ReplicaSet,
        "Job" => K::Job,
        "CronJob" => K::CronJob,
        "Pod" => K::Pod,
        "Service" => K::Service,
        "Ingress" => K::Ingress,
        "ConfigMap" => K::ConfigMap,
        "Secret" => K::Secret,
        "PersistentVolumeClaim" => K::PersistentVolumeClaim,
        "PersistentVolume" => K::PersistentVolume,
        "Namespace" => K::Namespace,
        "ServiceAccount" => K::ServiceAccount,
        "Role" => K::Role,
        "ClusterRole" => K::ClusterRole,
        "RoleBinding" => K::RoleBinding,
        "ClusterRoleBinding" => K::ClusterRoleBinding,
        "HorizontalPodAutoscaler" => K::HorizontalPodAutoscaler,
        "NetworkPolicy" => K::NetworkPolicy,
        "StorageClass" => K::StorageClass,
        "CustomResourceDefinition" => K::CustomResourceDefinition,
        "Kustomization" => K::Kustomization,
        _ => K::Other,
    }
}

fn yaml_file(file: &FileInput, name: &str, text: &str, found: &mut Found) {
    if ci_system(file).is_some() {
        return;
    }
    let entries = yaml::entries(text);
    if name == "chart.yaml" {
        let top = |key: &str| entries.iter().any(|e| e.depth() == 0 && e.key == key);
        if top("apiVersion") && top("name") {
            found.helm_charts += 1;
        }
        return;
    }
    if is_compose(file) {
        found.compose_files += 1;
        for entry in &entries {
            let in_services = entry.parents.first().map(String::as_str) == Some("services");
            if in_services && entry.depth() == 1 && entry.value.is_empty() && !entry.key.is_empty()
            {
                found.compose_services += 1;
            }
            if in_services && entry.depth() == 2 && entry.key == "image" {
                bump(&mut found.compose_images, image_family(&entry.value), 1);
            }
        }
        return;
    }
    kubernetes(&entries, found);
}

/// Resources per document: a document with a top-level `apiVersion` and
/// `kind`. A `kind` that is a template expression is skipped.
fn kubernetes(entries: &[yaml::Entry], found: &mut Found) {
    let mut docs: BTreeMap<usize, (bool, Option<&str>)> = BTreeMap::new();
    for entry in entries.iter().filter(|e| e.depth() == 0) {
        let doc = docs.entry(entry.doc).or_default();
        match entry.key.as_str() {
            "apiVersion" => doc.0 = true,
            "kind" => doc.1 = Some(entry.value.as_str()),
            _ => {}
        }
    }
    let mut any = false;
    for (has_api, kind) in docs.into_values() {
        let Some(kind) = kind.filter(|_| has_api) else {
            continue;
        };
        if kind.contains('{') {
            continue;
        }
        any = true;
        bump(&mut found.kubernetes_kinds, kubernetes_kind(kind), 1);
    }
    if any {
        found.kubernetes_files += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{dockerfile, gradle_plugins, image_family, kubernetes, Found};
    use crate::extractors::touchpoints::yaml;
    use crate::report::{BaseImageFamily as F, KubernetesKind as K};

    #[test]
    fn image_families_drop_registry_name_and_tag() {
        for (image, family) in [
            (
                "registry.internal.corp:5000/team/eclipse-temurin:17-jre",
                F::Temurin,
            ),
            ("openjdk:8", F::Openjdk),
            ("mcr.microsoft.com/dotnet/aspnet:8.0", F::Dotnet),
            ("docker.io/library/nginx@sha256:abcd", F::Nginx),
            ("quay.io/payara/server-full:6", F::Payara),
            ("scratch", F::Scratch),
            ("${BASE_IMAGE}", F::Unresolved),
            ("registry.internal/team/billing-service:1.2", F::Other),
            ("localhost/mysql", F::Mysql),
        ] {
            assert_eq!(image_family(image), family, "{image}");
        }
    }

    #[test]
    fn dockerfile_counts_stages_but_not_stage_references() {
        let mut found = Found::default();
        dockerfile(
            "# FROM mongo\nFROM --platform=$BUILDPLATFORM maven:3.9 AS build\nRUN x\n\
             from build AS test\nFROM registry.corp/tomcat:9\nCOPY --from=build /a /b\n",
            &mut found,
        );
        assert_eq!(found.base_images.get(&F::Maven), Some(&1));
        assert_eq!(found.base_images.get(&F::Tomcat), Some(&1));
        assert_eq!(found.base_images.values().sum::<u64>(), 2);
    }

    #[test]
    fn kubernetes_kinds_are_counted_per_document() {
        let mut found = Found::default();
        let entries = yaml::entries(
            "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: billing-internal\n---\n\
             apiVersion: v1\nkind: Service\n---\nkind: Weird\n---\napiVersion: v1\nkind: {{ .Values.k }}\n",
        );
        kubernetes(&entries, &mut found);
        assert_eq!(found.kubernetes_kinds.get(&K::Deployment), Some(&1));
        assert_eq!(found.kubernetes_kinds.get(&K::Service), Some(&1));
        assert_eq!(found.kubernetes_kinds.values().sum::<u64>(), 2);
        assert_eq!(found.kubernetes_files, 1);
    }

    #[test]
    fn gradle_war_plugin_forms() {
        for line in ["id 'war'", "id(\"war\")", "apply plugin: 'war'", "`war`"] {
            assert!(gradle_plugins(line).contains("war"), "{line}");
        }
        assert!(!gradle_plugins("// id 'war'").contains("war"));
    }
}
