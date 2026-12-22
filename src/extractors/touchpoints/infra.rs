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
use crate::extractors::manifests::{gradle, xml};
use crate::report::{
    AppServer, BaseImageFamily as F, CiSystem, CloudKind, DeploymentKind, IacKind, Infra,
    KubernetesKind as K, MigrationTool, OpsFacts, QueueKind, ScheduleKind, TerraformProvider,
    TerraformService,
};

use super::names::Hit;
use super::{commands, delivery, devices, migrations, ops, wrangler, Seen};
use crate::extractors::yaml;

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
    terraform_providers: BTreeMap<TerraformProvider, u64>,
    terraform_services: BTreeMap<TerraformService, u64>,
    ci_deploy_jobs: u64,
    ops: OpsFacts,
    migration_tools: BTreeMap<MigrationTool, u64>,
    node_versions: BTreeMap<String, u64>,
    delivery: delivery::Found,
    pub(super) bindings: wrangler::Bindings,
    /// A configuration file of a known kind that does not parse.
    pub(super) unreadable: bool,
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
        merge(&mut infra.terraform_providers, self.terraform_providers);
        merge(&mut infra.terraform_services, self.terraform_services);
        infra.ci_deploy_jobs += self.ci_deploy_jobs;
        infra.ops.add(&self.ops);
        merge(&mut infra.migration_tools, self.migration_tools);
        merge(&mut infra.node_versions, self.node_versions);
        merge(&mut infra.ci_runners, self.delivery.runners);
        merge(&mut infra.release_channels, self.delivery.channels);
        infra.ci_disabled_jobs += self.delivery.disabled_jobs;
        infra.ci_release_jobs += self.delivery.release_jobs;
        infra.scripts.add(&self.delivery.scripts);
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

pub(super) fn is_dockerfile(file: &FileInput) -> bool {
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

pub(super) fn ci_system(file: &FileInput) -> Option<CiSystem> {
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
    file.has_extension("war")
        || file.has_extension("ear")
        || ["msi", "msix", "msixbundle"]
            .iter()
            .any(|extension| file.has_extension(extension))
}

fn is_wrangler_config(name: &str) -> bool {
    matches!(name, "wrangler.toml" | "wrangler.json" | "wrangler.jsonc")
        || (name.starts_with("wrangler.")
            && ["toml", "json", "jsonc"]
                .iter()
                .any(|extension| name.ends_with(&format!(".{extension}"))))
        || name.starts_with("wrangler.config.")
        || name.starts_with("cloudflare.config.")
}

fn is_installer_name(name: &str) -> bool {
    [".vdproj", ".wixproj", ".wxs", ".iss", ".nsi", ".aip"]
        .iter()
        .any(|extension| name.ends_with(extension))
}

fn is_windows_project_name(name: &str) -> bool {
    name.ends_with(".csproj") || name.ends_with(".vbproj") || name.ends_with(".fsproj")
}

fn is_node_version_name(name: &str) -> bool {
    name == ".nvmrc" || name == ".node-version"
}

fn is_code_file(file: &FileInput) -> bool {
    [
        "js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "java", "cs", "kt", "kts", "php",
        "py", "rs", "dart", "swift",
    ]
    .iter()
    .any(|extension| file.has_extension(extension))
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
        || is_wrangler_config(&name)
        || is_installer_name(&name)
        || is_windows_project_name(&name)
        || is_node_version_name(&name)
        || ops::wants(file)
        || migrations::wants(file)
        || delivery::is_script(file)
        || devices::wants(file)
}

pub(super) fn read_binary(file: &FileInput, found: &mut Found) {
    if file.has_extension("war") {
        bump(&mut found.deployment, DeploymentKind::War, 1);
    }
    if file.has_extension("ear") {
        bump(&mut found.deployment, DeploymentKind::Ear, 1);
    }
    if ["msi", "msix", "msixbundle"]
        .iter()
        .any(|extension| file.has_extension(extension))
    {
        bump(
            &mut found.deployment,
            DeploymentKind::WindowsInstallerArtifact,
            1,
        );
    }
}

pub(super) fn read(file: &FileInput, text: &str, found: &mut Found, seen: &mut Seen) {
    let name = file.name_lowercase();
    let ci = ci_system(file);
    if let Some(system) = ci {
        bump(&mut found.ci, system, 1);
        let blocks = job_blocks(system, text);
        found.ci_deploy_jobs += deploy_jobs(system, text);
        if system == CiSystem::GithubActions {
            delivery::github_jobs(&blocks, &mut found.delivery);
        }
        delivery::release_jobs(&blocks, &mut found.delivery);
        delivery::count_channels(text, &mut found.delivery);
        ci_schedules(system, text, seen);
    }
    if ci.is_none() && delivery::is_script(file) {
        commands::of_script(text, seen);
    }
    if delivery::is_script(file) {
        delivery::script(text, &mut found.delivery);
    } else if name == "package.json" {
        delivery::package_json(text, &mut found.delivery);
    } else if name.ends_with(".plist") || name.ends_with(".csproj") || name == "pubspec.yaml" {
        delivery::updater_settings(text, &mut found.delivery);
    }
    if devices::wants(file) {
        devices::read(file, text, seen);
    }
    if wrangler::is_config(&name) {
        found.unreadable |= !wrangler::read(&name, text, &mut found.bindings, seen);
    }
    if name == "actor.json" && file.in_dir(".actor") {
        bump(&mut found.deployment, DeploymentKind::ApifyActor, 1);
    }
    ops::read(file, text, ci.is_some(), &mut found.ops);
    let tools = migrations::read(file, text, &mut found.ops.migrations);
    for tool in tools {
        bump(&mut found.migration_tools, tool, 1);
    }
    if is_dockerfile(file) {
        found.dockerfiles += 1;
        dockerfile(text, found);
        commands::of_dockerfile(text, seen);
    }
    if file.has_extension("tf") {
        bump(&mut found.iac, IacKind::Terraform, 1);
        terraform(text, found, seen);
    }
    if cloudformation(file, text) {
        bump(&mut found.iac, IacKind::Cloudformation, 1);
    }
    if is_yaml(file) {
        yaml_file(file, &name, text, found, seen);
    }
    deployment(file, &name, text, found, seen);
    if let Some(server) = server_for_name(&name) {
        bump(&mut found.application_platforms, server, 1);
    }
    if name == "server.xml" || name == "context.xml" {
        server_xml(&name, text, found);
    }
    release_evidence(file, &name, text, found);
}

/// Release and platform indicators: Wrangler configs, Durable Objects, Windows
/// project types and installers, and Node version files.
fn release_evidence(file: &FileInput, name: &str, text: &str, found: &mut Found) {
    if is_wrangler_config(name) {
        bump(&mut found.deployment, DeploymentKind::CloudflareWrangler, 1);
    }
    if durable_objects_evidence(file, name, text) {
        bump(
            &mut found.deployment,
            DeploymentKind::CloudflareDurableObjects,
            1,
        );
    }
    if is_windows_project_name(name) {
        windows_project(text, found);
    }
    if is_installer_name(name) {
        bump(&mut found.deployment, DeploymentKind::WindowsInstaller, 1);
    }
    if is_node_version_name(name) {
        node_version_file(text, found);
    }
}

fn durable_objects_evidence(file: &FileInput, name: &str, text: &str) -> bool {
    if is_wrangler_config(name) {
        return [
            "durable_objects",
            "durableObject",
            "new_sqlite_classes",
            "new_classes",
        ]
        .iter()
        .any(|marker| text.contains(marker));
    }
    is_code_file(file)
        && (text.contains("DurableObject")
            || text.contains("durableObject")
            || text.contains("durable_objects")
            || text.contains("partyserver"))
}

/// A Windows project's `OutputType`, and whether a `Library` project is
/// Windows-targeted. Legacy non-SDK projects count as Windows-targeted.
fn windows_project(text: &str, found: &mut Found) {
    let Some(doc) = xml::parse(text) else {
        return;
    };
    let root = doc.root_element();
    if root.tag_name().name() != "Project" {
        return;
    }
    let sdk_style = root.attribute("Sdk").is_some();
    let mut win_exe = false;
    let mut library = false;
    let mut windows_target = !sdk_style;
    for node in doc.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "OutputType" => match node.text().map(str::trim) {
                Some(value) if value.eq_ignore_ascii_case("WinExe") => win_exe = true,
                Some(value) if value.eq_ignore_ascii_case("Library") => library = true,
                _ => {}
            },
            "TargetFrameworkVersion" => windows_target = true,
            "TargetFramework" | "TargetFrameworks" => {
                if node
                    .text()
                    .is_some_and(|value| value.to_ascii_lowercase().contains("-windows"))
                {
                    windows_target = true;
                }
            }
            "UseWPF" | "UseWindowsForms" | "UseWinUI" => {
                if node
                    .text()
                    .is_none_or(|value| !value.trim().eq_ignore_ascii_case("false"))
                {
                    windows_target = true;
                }
            }
            "Reference" => {
                if let Some(include) = node.attribute("Include") {
                    let lower = include.to_ascii_lowercase();
                    if [
                        "system.windows.forms",
                        "presentationframework",
                        "windowsformsintegration",
                        "microsoft.winui",
                        "microsoft.windowsappsdk",
                    ]
                    .iter()
                    .any(|prefix| lower.starts_with(prefix))
                    {
                        windows_target = true;
                    }
                }
            }
            "PackageReference" => {
                if let Some(include) = node.attribute("Include") {
                    let lower = include.to_ascii_lowercase();
                    if lower == "microsoft.windowsappsdk" || lower == "microsoft.winui" {
                        windows_target = true;
                    }
                }
            }
            _ => {}
        }
    }
    if win_exe {
        bump(&mut found.deployment, DeploymentKind::WindowsWinExe, 1);
    }
    if library && windows_target {
        bump(&mut found.deployment, DeploymentKind::WindowsLibrary, 1);
    }
}

/// A numeric version with dot-separated digit groups. A leading `v` is
/// dropped. With `allow_tag_suffix`, a Docker tag may continue after the
/// version with `-` (`22-bookworm`, `20.11.0-alpine`).
fn numeric_version(raw: &str, allow_tag_suffix: bool) -> Option<String> {
    let raw = raw.trim();
    let raw = raw.strip_prefix(['v', 'V']).unwrap_or(raw);
    let end = raw
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(raw.len());
    let (numeric, rest) = raw.split_at(end);
    if numeric.is_empty()
        || numeric.starts_with('.')
        || numeric.ends_with('.')
        || !numeric
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    if rest.is_empty() || (allow_tag_suffix && (rest.starts_with('-') || rest.starts_with('@'))) {
        Some(numeric.to_string())
    } else {
        None
    }
}

fn docker_node_version(image: &str) -> Option<String> {
    if image.contains('$') {
        return None;
    }
    let no_digest = image.split('@').next().unwrap_or("");
    let last = no_digest.rsplit('/').next().unwrap_or("");
    let (_, tag) = last.split_once(':')?;
    numeric_version(tag, true)
}

fn node_version_file(text: &str, found: &mut Found) {
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let token = line.split_whitespace().next().unwrap_or("");
        if let Some(version) = numeric_version(token, false) {
            bump(
                &mut found.node_versions,
                format!("version_file:{version}"),
                1,
            );
        }
        break;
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
            for plugin in gradle::applied_plugins(text) {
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
        seen.line = text
            .lines()
            .position(|line| line.contains("[Timer]"))
            .map_or(1, |index| index as u64 + 1);
        seen.use_of(Hit::Sched(ScheduleKind::SystemdTimer));
    }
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
/// alias is not a base image. Node stages also feed `node_versions`: the last
/// stage is `docker_final`, earlier external Node stages are `docker_build`.
fn dockerfile(text: &str, found: &mut Found) {
    let mut aliases: BTreeSet<String> = BTreeSet::new();
    let mut alias_images: BTreeMap<String, String> = BTreeMap::new();
    let mut stages: Vec<(String, bool)> = Vec::new();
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
        let image_lower = image.to_ascii_lowercase();
        let from_alias = alias_images.get(&image_lower).cloned();
        if !aliases.contains(&image_lower) {
            bump(&mut found.base_images, image_family(image), 1);
            match image_pin(image) {
                Some(Pin::Latest) => found.ops.image_pinning.latest += 1,
                Some(Pin::Tag) => found.ops.image_pinning.tag += 1,
                Some(Pin::Digest) => found.ops.image_pinning.digest += 1,
                None => {}
            }
        }
        let resolved = from_alias.clone().unwrap_or_else(|| image.to_string());
        stages.push((resolved.clone(), from_alias.is_some()));
        if let Some(alias) = alias {
            alias_images.insert(alias.clone(), resolved);
            aliases.insert(alias);
        }
    }
    let final_index = stages.len().checked_sub(1);
    for (index, (image, from_alias)) in stages.iter().enumerate() {
        let is_final = Some(index) == final_index;
        // A non-final stage that only extends an earlier stage adds no new
        // builder base image.
        if *from_alias && !is_final {
            continue;
        }
        if image_family(image) != F::Node {
            continue;
        }
        let Some(version) = docker_node_version(image) else {
            continue;
        };
        let key = if is_final {
            format!("docker_final:{version}")
        } else {
            format!("docker_build:{version}")
        };
        bump(&mut found.node_versions, key, 1);
    }
}

fn strip_instruction<'a>(line: &'a str, instruction: &str) -> Option<&'a str> {
    let head = line.get(..instruction.len())?;
    let rest = line.get(instruction.len()..)?;
    (head.eq_ignore_ascii_case(instruction) && rest.starts_with(char::is_whitespace))
        .then(|| rest.trim())
}

/// How a Dockerfile base image is pinned.
enum Pin {
    Latest,
    Tag,
    Digest,
}

/// The pin of an image reference, or `None` for `scratch` and a `$VAR`
/// reference that names no literal image. A digest wins over a tag.
fn image_pin(image: &str) -> Option<Pin> {
    let image = image.trim();
    if image.contains('$') {
        return None;
    }
    if image
        .split_once('@')
        .is_some_and(|(_, digest)| !digest.is_empty())
    {
        return Some(Pin::Digest);
    }
    let lower = image.to_ascii_lowercase();
    if lower == "scratch" {
        return None;
    }
    // The last path segment holds the tag; an earlier colon is a registry port.
    let last = lower.rsplit('/').next().unwrap_or("");
    match last.split_once(':') {
        Some((_, "latest")) | None => Some(Pin::Latest),
        Some((_, "")) => Some(Pin::Latest),
        Some((_, _)) => Some(Pin::Tag),
    }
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

fn yaml_file(file: &FileInput, name: &str, text: &str, found: &mut Found, seen: &mut Seen) {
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
            let in_services = entry.parent(0) == Some("services");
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
    for entry in &entries {
        if entry.depth() == 0 && entry.key == "kind" && entry.value == "CronJob" {
            seen.line = entry.line;
            seen.use_of(Hit::Sched(ScheduleKind::KubernetesCronJob));
        }
    }
}

/// Cron lines of a CI file's own schedule.
fn ci_schedules(system: CiSystem, text: &str, seen: &mut Seen) {
    let section = match system {
        CiSystem::GithubActions => "on.schedule.cron",
        CiSystem::AzurePipelines => "schedules.cron",
        _ => return,
    };
    for entry in yaml::entries(text) {
        if entry.path() == section {
            seen.line = entry.line;
            seen.use_of(Hit::Sched(ScheduleKind::CiSchedule));
        }
    }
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

/// Every Terraform `resource` and `data` block's type in a `.tf` file, from
/// lines of the form `resource "type" "name" {` or `data "type" "name" {`.
/// Only the type is kept; the name is skipped unread.
fn terraform_types(text: &str) -> Vec<(&str, u64)> {
    let mut types = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let rest = line.trim_start();
        let Some(rest) = rest
            .strip_prefix("resource")
            .or_else(|| rest.strip_prefix("data"))
        else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let Some((ty, rest)) = quoted_ident(rest) else {
            continue;
        };
        let Some((_, rest)) = quoted_ident(rest) else {
            continue;
        };
        if rest.trim_start().starts_with('{') {
            types.push((ty, index as u64 + 1));
        }
    }
    types
}

/// A quoted identifier at the start of `rest` (after spaces), and what follows
/// the closing quote.
fn quoted_ident(rest: &str) -> Option<(&str, &str)> {
    let rest = rest.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    let (ident, tail) = rest.split_at(end);
    Some((ident, &tail[1..]))
}

/// Provider from the first part of a Terraform type.
fn terraform_provider(ty: &str) -> TerraformProvider {
    match ty.split('_').next().unwrap_or("") {
        "aws" => TerraformProvider::Aws,
        "azurerm" | "azuread" | "azuredevops" | "azure" => TerraformProvider::Azure,
        "google" | "google-beta" => TerraformProvider::Gcp,
        _ => TerraformProvider::Other,
    }
}

/// Service family of a Terraform type, from an exact table; `Other` outside it.
fn terraform_service(ty: &str) -> TerraformService {
    use TerraformService::*;
    const TABLE: &[(&str, TerraformService)] = &[
        ("aws_cloudwatch_event_rule", Scheduler),
        ("aws_cloudwatch_event_target", Scheduler),
        ("aws_scheduler_schedule", Scheduler),
        ("aws_scheduler_schedule_group", Scheduler),
        ("google_cloud_scheduler_job", Scheduler),
        ("azurerm_automation_schedule", Scheduler),
        ("aws_sqs_queue", Queue),
        ("aws_sns_topic", Queue),
        ("aws_mq_broker", Queue),
        ("aws_mq_configuration", Queue),
        ("google_pubsub_topic", Queue),
        ("google_pubsub_subscription", Queue),
        ("azurerm_servicebus_queue", Queue),
        ("azurerm_servicebus_topic", Queue),
        ("azurerm_servicebus_namespace", Queue),
        ("azurerm_eventhub", Queue),
        ("azurerm_eventhub_namespace", Queue),
        ("aws_db_instance", Database),
        ("aws_rds_cluster", Database),
        ("aws_dynamodb_table", Database),
        ("aws_docdb_cluster", Database),
        ("google_sql_database_instance", Database),
        ("google_sql_database", Database),
        ("google_bigquery_dataset", Database),
        ("google_spanner_instance", Database),
        ("azurerm_mssql_server", Database),
        ("azurerm_mssql_database", Database),
        ("azurerm_postgresql_flexible_server", Database),
        ("azurerm_mysql_flexible_server", Database),
        ("azurerm_cosmosdb_account", Database),
        ("aws_elasticache_cluster", Cache),
        ("aws_elasticache_replication_group", Cache),
        ("google_redis_instance", Cache),
        ("google_memcache_instance", Cache),
        ("azurerm_redis_cache", Cache),
        ("aws_instance", Compute),
        ("aws_launch_template", Compute),
        ("aws_autoscaling_group", Compute),
        ("aws_lambda_function", Compute),
        ("google_compute_instance", Compute),
        ("google_compute_instance_template", Compute),
        ("google_cloudfunctions_function", Compute),
        ("google_cloudfunctions2_function", Compute),
        ("azurerm_linux_virtual_machine", Compute),
        ("azurerm_windows_virtual_machine", Compute),
        ("azurerm_virtual_machine", Compute),
        ("azurerm_function_app", Compute),
        ("azurerm_linux_function_app", Compute),
        ("azurerm_windows_function_app", Compute),
        ("azurerm_app_service", Compute),
        ("azurerm_service_plan", Compute),
        ("aws_ecs_cluster", Container),
        ("aws_ecs_service", Container),
        ("aws_ecs_task_definition", Container),
        ("aws_eks_cluster", Container),
        ("aws_eks_node_group", Container),
        ("aws_ecr_repository", Container),
        ("aws_ecr_repository_policy", Container),
        ("aws_ecs_task_execution", Container),
        ("google_cloud_run_service", Container),
        ("google_cloud_run_service_iam_member", Container),
        ("google_container_cluster", Container),
        ("google_container_node_pool", Container),
        ("google_artifact_registry_repository", Container),
        ("azurerm_kubernetes_cluster", Container),
        ("azurerm_kubernetes_cluster_node_pool", Container),
        ("azurerm_container_group", Container),
        ("azurerm_container_registry", Container),
        ("azurerm_container_app", Container),
        ("aws_s3_bucket", Storage),
        ("aws_s3_bucket_versioning", Storage),
        ("aws_ebs_volume", Storage),
        ("aws_efs_file_system", Storage),
        ("google_storage_bucket", Storage),
        ("google_storage_bucket_object", Storage),
        ("google_filestore_instance", Storage),
        ("azurerm_storage_account", Storage),
        ("azurerm_storage_container", Storage),
        ("azurerm_storage_blob", Storage),
        ("azurerm_managed_disk", Storage),
        ("azurerm_storage_share", Storage),
        ("aws_vpc", Network),
        ("aws_subnet", Network),
        ("aws_security_group", Network),
        ("aws_lb", Network),
        ("aws_alb", Network),
        ("aws_elb", Network),
        ("aws_internet_gateway", Network),
        ("aws_nat_gateway", Network),
        ("aws_route_table", Network),
        ("aws_route53_zone", Network),
        ("aws_route53_record", Network),
        ("aws_cloudfront_distribution", Network),
        ("aws_api_gateway_rest_api", Network),
        ("aws_apigatewayv2_api", Network),
        ("google_compute_network", Network),
        ("google_compute_subnetwork", Network),
        ("google_compute_firewall", Network),
        ("google_compute_forwarding_rule", Network),
        ("google_compute_router", Network),
        ("google_dns_managed_zone", Network),
        ("google_cloud_cdn", Network),
        ("azurerm_virtual_network", Network),
        ("azurerm_subnet", Network),
        ("azurerm_network_security_group", Network),
        ("azurerm_lb", Network),
        ("azurerm_application_gateway", Network),
        ("azurerm_public_ip", Network),
        ("azurerm_dns_zone", Network),
        ("azurerm_frontdoor", Network),
        ("azurerm_api_management", Network),
        ("aws_iam_role", Identity),
        ("aws_iam_policy", Identity),
        ("aws_iam_role_policy_attachment", Identity),
        ("aws_iam_user", Identity),
        ("aws_iam_group", Identity),
        ("aws_iam_instance_profile", Identity),
        ("aws_iam_policy_document", Identity),
        ("google_service_account", Identity),
        ("google_project_iam_member", Identity),
        ("google_project_iam_binding", Identity),
        ("google_service_account_iam_member", Identity),
        ("google_project_iam_custom_role", Identity),
        ("azurerm_role_assignment", Identity),
        ("azurerm_role_definition", Identity),
        ("azurerm_user_assigned_identity", Identity),
        ("azuread_application", Identity),
        ("azuread_service_principal", Identity),
        ("azuread_group", Identity),
        ("aws_cloudwatch_metric_alarm", Monitoring),
        ("aws_cloudwatch_log_group", Monitoring),
        ("aws_cloudwatch_dashboard", Monitoring),
        ("google_monitoring_alert_policy", Monitoring),
        ("google_monitoring_notification_channel", Monitoring),
        ("google_logging_project_sink", Monitoring),
        ("azurerm_monitor_metric_alert", Monitoring),
        ("azurerm_monitor_action_group", Monitoring),
        ("azurerm_log_analytics_workspace", Monitoring),
        ("azurerm_application_insights", Monitoring),
        ("aws_secretsmanager_secret", Secret),
        ("aws_secretsmanager_secret_version", Secret),
        ("aws_ssm_parameter", Secret),
        ("aws_kms_key", Secret),
        ("google_secret_manager_secret", Secret),
        ("google_secret_manager_secret_version", Secret),
        ("google_kms_key_ring", Secret),
        ("google_kms_crypto_key", Secret),
        ("azurerm_key_vault", Secret),
        ("azurerm_key_vault_secret", Secret),
        ("azurerm_key_vault_key", Secret),
    ];
    TABLE
        .iter()
        .find(|(name, _)| *name == ty)
        .map_or(Other, |(_, service)| *service)
}

/// Terraform blocks: counts by provider and service, and the cloud, queue and
/// schedule touchpoints they imply.
fn terraform(text: &str, found: &mut Found, seen: &mut Seen) {
    for (ty, line) in terraform_types(text) {
        seen.line = line;
        let provider = terraform_provider(ty);
        bump(&mut found.terraform_providers, provider, 1);
        bump(&mut found.terraform_services, terraform_service(ty), 1);
        let cloud = match provider {
            TerraformProvider::Aws => Some(CloudKind::Aws),
            TerraformProvider::Azure => Some(CloudKind::Azure),
            TerraformProvider::Gcp => Some(CloudKind::Gcp),
            TerraformProvider::Other => None,
        };
        if let Some(cloud) = cloud {
            seen.use_of(Hit::Cloud(cloud));
        }
        let queue = match ty {
            "aws_sqs_queue" => Some(QueueKind::Sqs),
            "google_pubsub_topic" | "google_pubsub_subscription" => Some(QueueKind::GooglePubsub),
            "azurerm_servicebus_queue" | "azurerm_servicebus_topic" => {
                Some(QueueKind::AzureServiceBus)
            }
            _ => None,
        };
        if let Some(queue) = queue {
            seen.use_of(Hit::Queue(queue));
        }
        let schedule = match ty {
            "aws_cloudwatch_event_rule"
            | "aws_cloudwatch_event_target"
            | "aws_scheduler_schedule" => Some(ScheduleKind::AwsEventBridge),
            "google_cloud_scheduler_job" => Some(ScheduleKind::GcpCloudScheduler),
            "azurerm_automation_schedule" => Some(ScheduleKind::AzureAutomation),
            _ => None,
        };
        if let Some(schedule) = schedule {
            seen.use_of(Hit::Sched(schedule));
        }
    }
}

/// Commands in a CI job block that deploy: Terraform, Kubernetes, cloud
/// deploy actions, platform CLIs and mobile store uploads.
const DEPLOY_MARKERS: &[&str] = &[
    "terraform apply",
    "kubectl apply",
    "cdk deploy",
    "sam deploy",
    "serverless deploy",
    "firebase deploy",
    "wrangler deploy",
    "flyctl deploy",
    "vercel deploy",
    "amplify publish",
    "eas submit",
    "fastlane pilot",
    "fastlane deliver",
    "fastlane supply",
    "fastlane release",
    "upload-google-play",
    "upload-testflight",
    "app-store-connect",
    "play-store-upload",
    "google_play",
];

fn deploy_text(block: &str) -> bool {
    block.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        if DEPLOY_MARKERS.iter().any(|marker| lower.contains(marker)) {
            return true;
        }
        let trimmed = lower.trim_start().trim_start_matches("- ").trim_start();
        (trimmed.starts_with("uses:") || trimmed.starts_with("task:")) && trimmed.contains("deploy")
    })
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// Blocks of the immediate children of a top-level YAML mapping `key:`.
fn mapping_blocks(text: &str, key: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let header = format!("{key}:");
    let Some(start) = lines
        .iter()
        .position(|line| indent_of(line) == 0 && line.trim_end() == header)
        .map(|at| at + 1)
    else {
        return Vec::new();
    };
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    let mut child_indent: Option<usize> = None;
    for line in &lines[start..] {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            if let Some(block) = &mut current {
                block.push_str(line);
                block.push('\n');
            }
            continue;
        }
        let indent = indent_of(line);
        if indent == 0 {
            break;
        }
        if child_indent.is_none() {
            child_indent = Some(indent);
        }
        if Some(indent) == child_indent && !trimmed.starts_with('-') && trimmed.contains(':') {
            if let Some(block) = current.take() {
                blocks.push(block);
            }
            current = Some(format!("{line}\n"));
        } else if let Some(block) = &mut current {
            block.push_str(line);
            block.push('\n');
        }
    }
    if let Some(block) = current {
        blocks.push(block);
    }
    blocks
}

/// GitLab CI jobs: top-level keys that are not reserved words and hold a
/// `script:` or `run:`.
fn gitlab_job_blocks(text: &str) -> Vec<String> {
    const RESERVED: &[&str] = &[
        "stages",
        "variables",
        "workflow",
        "default",
        "include",
        "image",
        "services",
        "before_script",
        "after_script",
        "cache",
        "types",
        "spec",
    ];
    let is_job = |block: &str| {
        let key = block
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches(':');
        !key.is_empty()
            && !key.starts_with('.')
            && !RESERVED.contains(&key)
            && block.lines().skip(1).any(|line| {
                let trimmed = line.trim_start();
                trimmed.starts_with("script:") || trimmed.starts_with("run:")
            })
    };
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let starts_top = indent_of(line) == 0
            && !line.trim().is_empty()
            && !line.trim_start().starts_with('#')
            && !line.trim_start().starts_with('-');
        if starts_top {
            if let Some(block) = current.take() {
                if is_job(&block) {
                    blocks.push(block);
                }
            }
            current = Some(format!("{line}\n"));
        } else if let Some(block) = &mut current {
            block.push_str(line);
            block.push('\n');
        }
    }
    if let Some(block) = current {
        if is_job(&block) {
            blocks.push(block);
        }
    }
    blocks
}

/// Azure Pipelines `- job:` and `- deployment:` items.
fn azure_job_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<(usize, String)> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("- job:") || trimmed.starts_with("- deployment:") {
            if let Some((_, block)) = current.take() {
                blocks.push(block);
            }
            current = Some((indent_of(line), format!("{line}\n")));
            continue;
        }
        if let Some((indent, block)) = &mut current {
            if !trimmed.is_empty() && indent_of(line) <= *indent {
                let (_, done) = current.take().unwrap();
                blocks.push(done);
                continue;
            }
            block.push_str(line);
            block.push('\n');
        }
    }
    if let Some((_, block)) = current {
        blocks.push(block);
    }
    blocks
}

/// Bitbucket Pipelines `- step:` items.
fn bitbucket_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<(usize, String)> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("- step:") {
            if let Some((_, block)) = current.take() {
                blocks.push(block);
            }
            current = Some((indent_of(line), format!("{line}\n")));
            continue;
        }
        if let Some((indent, block)) = &mut current {
            if !trimmed.is_empty() && indent_of(line) <= *indent {
                let (_, done) = current.take().unwrap();
                blocks.push(done);
                continue;
            }
            block.push_str(line);
            block.push('\n');
        }
    }
    if let Some((_, block)) = current {
        blocks.push(block);
    }
    blocks
}

/// Jenkinsfile `stage(...) { ... }` blocks, matched by braces.
fn jenkins_stage_blocks(text: &str) -> Vec<String> {
    const KEYWORD: &[u8] = b"stage";
    let bytes = text.as_bytes();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i + KEYWORD.len() <= bytes.len() {
        if &bytes[i..i + KEYWORD.len()] == KEYWORD {
            let before_ok =
                i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let mut j = i + KEYWORD.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'(' {
                let mut depth = 0i32;
                while j < bytes.len() {
                    match bytes[j] {
                        b'(' => depth += 1,
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
            }
            if before_ok && j < bytes.len() && bytes[j] == b'{' {
                let mut depth = 0i32;
                let mut k = j;
                while k < bytes.len() {
                    match bytes[k] {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                k += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    k += 1;
                }
                if depth == 0 {
                    if let Ok(block) = std::str::from_utf8(&bytes[i..k]) {
                        blocks.push(block.to_string());
                    }
                    i = k;
                    continue;
                }
            }
        }
        i += 1;
    }
    blocks
}

/// The text of each job of a CI config file.
fn job_blocks(system: CiSystem, text: &str) -> Vec<String> {
    match system {
        CiSystem::GithubActions | CiSystem::Circleci => mapping_blocks(text, "jobs"),
        CiSystem::GitlabCi => gitlab_job_blocks(text),
        CiSystem::AzurePipelines => azure_job_blocks(text),
        CiSystem::Bitbucket => bitbucket_blocks(text),
        CiSystem::Jenkins => jenkins_stage_blocks(text),
    }
}

/// CI jobs that deploy in one CI config file, without those switched off.
fn deploy_jobs(system: CiSystem, text: &str) -> u64 {
    let blocks = job_blocks(system, text);
    if blocks.is_empty() {
        return u64::from(deploy_text(text));
    }
    blocks
        .iter()
        .filter(|block| deploy_text(block) && !delivery::is_disabled(block))
        .count() as u64
}

#[cfg(test)]
mod tests {
    use super::{dockerfile, image_family, kubernetes, release_evidence, Found};
    use crate::extract::FileInput;
    use crate::extractors::yaml;
    use crate::report::{BaseImageFamily as F, DeploymentKind as D, KubernetesKind as K};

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
    fn terraform_resource_types_map_to_providers_services_and_touchpoints() {
        use super::super::{names::Hit, Seen};
        use super::terraform;
        use crate::report::{
            CloudKind, QueueKind, ScheduleKind, TerraformProvider, TerraformService,
        };
        let text = "resource \"aws_sqs_queue\" \"orders\" {}\n\
                    resource \"google_cloud_scheduler_job\" \"nightly\" {\n  schedule = \"0 2 * * *\"\n}\n\
                    data \"azurerm_servicebus_queue\" \"jobs\" {}\n\
                    resource \"aws_cloudwatch_event_rule\" \"tick\" {}\n\
                    resource \"google_pubsub_topic\" \"events\" {}\n\
                    resource \"aws_db_instance\" \"db\" {}\n\
                    resource \"random_pet\" \"name\" {}\n";
        let mut found = Found::default();
        let mut seen = Seen::default();
        terraform(text, &mut found, &mut seen);
        assert_eq!(found.terraform_providers[&TerraformProvider::Aws], 3);
        assert_eq!(found.terraform_providers[&TerraformProvider::Gcp], 2);
        assert_eq!(found.terraform_providers[&TerraformProvider::Azure], 1);
        assert_eq!(found.terraform_providers[&TerraformProvider::Other], 1);
        assert_eq!(found.terraform_services[&TerraformService::Queue], 3);
        assert_eq!(found.terraform_services[&TerraformService::Scheduler], 2);
        assert_eq!(found.terraform_services[&TerraformService::Database], 1);
        assert_eq!(found.terraform_services[&TerraformService::Other], 1);
        let hits = seen.evidence();
        assert_eq!(hits[&Hit::Queue(QueueKind::Sqs)], 1);
        assert_eq!(hits[&Hit::Queue(QueueKind::GooglePubsub)], 1);
        assert_eq!(hits[&Hit::Queue(QueueKind::AzureServiceBus)], 1);
        assert_eq!(hits[&Hit::Sched(ScheduleKind::AwsEventBridge)], 1);
        assert_eq!(hits[&Hit::Sched(ScheduleKind::GcpCloudScheduler)], 1);
        assert_eq!(hits[&Hit::Cloud(CloudKind::Aws)], 3);
        assert_eq!(hits[&Hit::Cloud(CloudKind::Gcp)], 2);
        assert_eq!(hits[&Hit::Cloud(CloudKind::Azure)], 1);
    }

    #[test]
    fn ci_deploy_jobs_are_counted_per_job() {
        use super::deploy_jobs;
        use crate::report::CiSystem;
        let gh = [
            "name: ci",
            "on: [push]",
            "jobs:",
            "  build:",
            "    steps:",
            "      - run: npm test",
            "  deploy:",
            "    steps:",
            "      - uses: aws-actions/amazon-ecs-deploy-task-definition@v1",
            "      - run: kubectl apply -f k8s/",
            "  release:",
            "    steps:",
            "      - run: fastlane pilot upload",
        ]
        .join("\n");
        assert_eq!(deploy_jobs(CiSystem::GithubActions, &gh), 2);
        let gitlab = [
            "stages: [build]",
            "build:",
            "  script:",
            "    - mvn verify",
            "deploy:",
            "  script:",
            "    - terraform apply -auto-approve",
        ]
        .join("\n");
        assert_eq!(deploy_jobs(CiSystem::GitlabCi, &gitlab), 1);
        let azure = [
            "trigger: [main]",
            "jobs:",
            "- job: build",
            "  steps:",
            "  - script: dotnet build",
            "- job: ship",
            "  steps:",
            "  - script: terraform apply",
        ]
        .join("\n");
        assert_eq!(deploy_jobs(CiSystem::AzurePipelines, &azure), 1);
        let bb = [
            "pipelines:",
            "  branches:",
            "    main:",
            "      - step:",
            "          script:",
            "            - mvn verify",
            "      - step:",
            "          script:",
            "            - fastlane supply",
        ]
        .join("\n");
        assert_eq!(deploy_jobs(CiSystem::Bitbucket, &bb), 1);
        let circle = [
            "version: 2.1",
            "jobs:",
            "  build:",
            "    steps:",
            "      - run: make",
            "  deploy:",
            "    steps:",
            "      - run: ./x && kubectl apply -f y",
        ]
        .join("\n");
        assert_eq!(deploy_jobs(CiSystem::Circleci, &circle), 1);
        let jenkins = [
            "pipeline {",
            "  stages {",
            "    stage('Build') {",
            "      steps { sh 'mvn verify' }",
            "    }",
            "    stage('Deploy') {",
            "      steps { sh 'kubectl apply -f k8s/' }",
            "    }",
            "  }",
            "}",
        ]
        .join("\n");
        assert_eq!(deploy_jobs(CiSystem::Jenkins, &jenkins), 1);
    }

    #[test]
    fn dockerfile_node_versions_split_final_and_build() {
        let mut found = Found::default();
        dockerfile(
            "FROM node:20.11-alpine AS deps\n\
             FROM node:22-bookworm AS builder\n\
             FROM node:22-bookworm AS production\n",
            &mut found,
        );
        assert_eq!(found.node_versions.get("docker_build:20.11"), Some(&1));
        assert_eq!(found.node_versions.get("docker_build:22"), Some(&1));
        assert_eq!(found.node_versions.get("docker_final:22"), Some(&1));
        assert_eq!(found.node_versions.len(), 3);

        let mut found = Found::default();
        dockerfile("FROM node:20 AS build\nFROM nginx:1.27\n", &mut found);
        assert_eq!(found.node_versions.get("docker_build:20"), Some(&1));
        assert_eq!(found.node_versions.len(), 1);

        let mut found = Found::default();
        dockerfile("FROM node:20 AS base\nFROM base AS runtime\n", &mut found);
        assert_eq!(found.node_versions.get("docker_build:20"), Some(&1));
        assert_eq!(found.node_versions.get("docker_final:20"), Some(&1));

        let mut found = Found::default();
        dockerfile(
            "FROM node:lts AS a\nFROM node:22.x AS b\nFROM node@sha256:abc AS c\n",
            &mut found,
        );
        assert!(found.node_versions.is_empty());
    }

    #[test]
    fn node_version_files_require_a_numeric_version() {
        let mut found = Found::default();
        let files = [
            (".nvmrc", "v22\n"),
            (".node-version", "20.11.1\n"),
            (".nvmrc", "lts/*\n"),
            (".nvmrc", "# comment\n22.x\n"),
            (".node-version", "node\n"),
        ];
        for (name, text) in files {
            let file = FileInput::for_test(name, text);
            release_evidence(&file, name, text, &mut found);
        }
        assert_eq!(found.node_versions.get("version_file:22"), Some(&1));
        assert_eq!(found.node_versions.get("version_file:20.11.1"), Some(&1));
        assert_eq!(found.node_versions.len(), 2);
    }

    #[test]
    fn windows_projects_and_installers_are_counted() {
        let mut found = Found::default();
        let win_exe = r#"<Project ToolsVersion="15.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003"><PropertyGroup><OutputType>WinExe</OutputType><TargetFrameworkVersion>v4.8</TargetFrameworkVersion></PropertyGroup></Project>"#;
        let legacy_library = r#"<Project ToolsVersion="15.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003"><PropertyGroup><OutputType>Library</OutputType><TargetFrameworkVersion>v4.8</TargetFrameworkVersion></PropertyGroup></Project>"#;
        let modern_library = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>Library</OutputType><TargetFramework>net8.0</TargetFramework></PropertyGroup></Project>"#;
        let windows_library = r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>Library</OutputType><TargetFramework>net8.0-windows</TargetFramework><UseWPF>true</UseWPF></PropertyGroup></Project>"#;
        for (name, text) in [
            ("App.csproj", win_exe),
            ("Legacy.csproj", legacy_library),
            ("CrossPlatform.csproj", modern_library),
            ("WindowsLib.csproj", windows_library),
            ("Setup.vdproj", "\"DeployProject\""),
            ("package.iss", "[Setup]"),
        ] {
            let file = FileInput::for_test(name, text);
            release_evidence(&file, &name.to_ascii_lowercase(), text, &mut found);
        }
        assert_eq!(found.deployment.get(&D::WindowsWinExe), Some(&1));
        assert_eq!(found.deployment.get(&D::WindowsLibrary), Some(&2));
        assert_eq!(found.deployment.get(&D::WindowsInstaller), Some(&2));
    }

    #[test]
    fn wrangler_and_durable_objects_evidence_is_counted_per_file() {
        let mut found = Found::default();
        let wrangler =
            r#"{"name":"x","durable_objects":{"bindings":[{"name":"P","class_name":"P"}]}}"#;
        let file = FileInput::for_test("wrangler.jsonc", wrangler);
        release_evidence(&file, "wrangler.jsonc", wrangler, &mut found);
        assert_eq!(found.deployment.get(&D::CloudflareWrangler), Some(&1));
        assert_eq!(found.deployment.get(&D::CloudflareDurableObjects), Some(&1));

        let plain = "{}";
        let file = FileInput::for_test("worker/wrangler.toml", plain);
        release_evidence(&file, "wrangler.toml", plain, &mut found);
        assert_eq!(found.deployment.get(&D::CloudflareWrangler), Some(&2));
        assert_eq!(found.deployment.get(&D::CloudflareDurableObjects), Some(&1));

        let worker = "type Env = { Pile: DurableObjectNamespace };";
        let file = FileInput::for_test("party/src/index.ts", worker);
        release_evidence(&file, "index.ts", worker, &mut found);
        assert_eq!(found.deployment.get(&D::CloudflareDurableObjects), Some(&2));

        let config = "bindings.durableObject({ worker: \"x\" })";
        let file = FileInput::for_test("party/cloudflare.config.ts", config);
        release_evidence(&file, "cloudflare.config.ts", config, &mut found);
        assert_eq!(found.deployment.get(&D::CloudflareWrangler), Some(&3));
        assert_eq!(found.deployment.get(&D::CloudflareDurableObjects), Some(&3));
    }
}
