//! Touchpoints and infrastructure: what the system reaches out to, and how it
//! is built and shipped.
//!
//! Touchpoints are database drivers and connection-string kinds, message
//! queues, SOAP and WSDL, REST clients, mail, FTP and SFTP, LDAP, file-path
//! I/O, cron and batch definitions, cloud SDK families, and a fixed allowlist
//! of configuration key names. Infra is Dockerfiles and their base image
//! families, compose services, Kubernetes kinds, Helm charts, Terraform and
//! CloudFormation, CI systems, deployment descriptors and app servers. The
//! `report::touchpoints` types document the output.
//!
//! Counts and closed kinds only. A connection string, URL, image reference,
//! key or name is read to be sorted into a variant of a closed enum by one
//! exact table ([`names`] for touchpoints, `infra` for images and kinds) and
//! dropped; no part of it reaches the Report, and no host, user, password,
//! database name, registry, image name, service name, queue or topic is ever
//! stored. Config keys are counted only when they are a row of the allowlist.
//!
//! Sources:
//! - code, read with tree-sitter, so a name in a comment is not a hit: imports
//!   and `use` declarations, created and declared types, annotations, calls,
//!   and string literals (read only for connection-string and URL shapes);
//! - configuration: `.properties`, YAML, `.env`, `appsettings.json`, XML
//!   (`web.config`, `app.config`, Spring, `persistence.xml`), and PHP config
//!   arrays;
//! - the public coordinates a manifest declares (`package.json`,
//!   `composer.json`, `pubspec.yaml`, `Cargo.toml`, `pom.xml`, `.csproj`), sorted by the same tables;
//! - file names and kinds (`.wsdl`, `crontab`, `Dockerfile`, CI paths).
//!
//! Counting rule: for one file and one kind, the evidence is the number of
//! uses (a created or declared type, a call, a connection string, a config
//! entry); a file that only imports the library counts one.
//!
//! What only the whole scan can tell is decided in `finish`: whether an S3 or
//! OpenAI client talks to its own vendor, which database an object mapper
//! uses, which hosts and dependencies no table knows, and whether a page file
//! belongs to a framework the scan declares.

use std::collections::{BTreeMap, BTreeSet};

use crate::extract::{Extractor, Failure, FileInput, Ident, PrivacyLevel, Scan, ScanEntityKind};
use crate::extractors::{component, sql};
use crate::report::{
    AuthKind, CloudKind, ConfigKey, DatabaseKind, EvidenceRole, Origin, ProviderCategory,
    ProviderKind, QueueKind, RouteFramework, ScheduleKind, Sections, StorageKind, Tally,
    TouchpointFinding, TouchpointTarget,
};

mod code;
mod commands;
mod config;
mod delivery;
mod devices;
mod hosts;
mod infra;
mod json;
mod lines;
mod manifest;
mod markup;
mod migration_steps;
mod migrations;
mod names;
mod ops;
mod own;
mod scope;
mod surface;
mod vendors;
mod wrangler;

#[cfg(test)]
mod tests;

use names::Hit;

pub struct TouchpointsExtractor;

#[derive(Clone, Copy)]
enum LocationKind {
    Hit(Hit),
    Key(ConfigKey),
}

/// One located evidence occurrence for plain findings.
#[derive(Clone, Copy)]
struct Location {
    line: u64,
    kind: LocationKind,
}

/// What one file touches: uses, imports and allowlisted keys.
pub(super) struct Seen {
    uses: BTreeMap<Hit, u64>,
    imports: BTreeSet<Hit>,
    keys: BTreeMap<ConfigKey, u64>,
    /// One location per recorded use or key occurrence.
    locations: Vec<Location>,
    /// First line an import of each hit appeared on.
    import_lines: BTreeMap<Hit, u64>,
    /// Current 1-based line set by the reader before recording.
    pub line: u64,
    /// External hosts, whether a table knows each, and where it first stands.
    hosts: BTreeMap<String, (bool, u64)>,
    /// Hosts that are the product's own addresses.
    own_hosts: BTreeSet<String>,
    /// Providers whose credential a variable here is named for.
    tokens: BTreeSet<ProviderKind>,
    /// Strings of code that end in `.json`: files it imports or reads.
    json_refs: BTreeSet<String>,
    /// The storage product a host of this file belongs to.
    storage_host: Option<StorageKind>,
    /// Environment variable names the file reads.
    env: BTreeSet<String>,
    /// Names read from a Worker's `env`, which also holds bindings.
    worker_env: BTreeSet<String>,
}

impl Default for Seen {
    fn default() -> Self {
        Self {
            uses: BTreeMap::new(),
            imports: BTreeSet::new(),
            keys: BTreeMap::new(),
            locations: Vec::new(),
            import_lines: BTreeMap::new(),
            line: 1,
            hosts: BTreeMap::new(),
            own_hosts: BTreeSet::new(),
            tokens: BTreeSet::new(),
            json_refs: BTreeSet::new(),
            storage_host: None,
            env: BTreeSet::new(),
            worker_env: BTreeSet::new(),
        }
    }
}

impl Seen {
    fn use_of(&mut self, hit: Hit) {
        *self.uses.entry(hit).or_default() += 1;
        self.locations.push(Location {
            line: self.line.max(1),
            kind: LocationKind::Hit(hit),
        });
    }

    fn import_of(&mut self, hit: Hit) {
        self.imports.insert(hit);
        self.import_lines.entry(hit).or_insert(self.line.max(1));
    }

    /// Records the external host a URL value names, and what it is.
    fn url(&mut self, value: &str) {
        let Some(found) = hosts::external(value) else {
            return;
        };
        for hit in &found.hits {
            if let Hit::Storage(kind) = hit {
                self.storage_host = Some(*kind);
            }
            self.use_of(*hit);
        }
        let known = !found.hits.is_empty();
        let host = self.hosts.entry(found.host).or_insert((known, self.line));
        host.0 |= known;
    }

    /// Records the host of a value as an address of the product itself.
    fn own_url(&mut self, value: &str) {
        self.own_hosts.extend(hosts::own(value));
    }

    /// Takes over what another reading of the same file found.
    fn absorb(&mut self, other: Seen) {
        for (hit, n) in other.uses {
            *self.uses.entry(hit).or_default() += n;
        }
        self.locations.extend(other.locations);
        self.hosts.extend(other.hosts);
        self.tokens.extend(other.tokens);
    }

    fn token(&mut self, name: &str) {
        self.tokens.extend(vendors::token_provider(name));
    }

    fn key(&mut self, key: ConfigKey) {
        *self.keys.entry(key).or_default() += 1;
        self.locations.push(Location {
            line: self.line.max(1),
            kind: LocationKind::Key(key),
        });
    }

    /// Evidence per hit: the uses, or one for an import with no use.
    fn evidence(&self) -> BTreeMap<Hit, u64> {
        let mut out = self.uses.clone();
        for hit in &self.imports {
            out.entry(*hit).or_insert(1);
        }
        out
    }
}

/// What one file contributes.
pub struct Partial {
    seen: Seen,
    infra: infra::Found,
    syntax_errors: bool,
    /// Rust scoped path heads and the file's own `use` roots.
    rust: code::RustSignals,
    facts: surface::Facts,
    dependencies: manifest::Dependencies,
    /// The framework whose page this file is, if the scan declares it.
    page: Option<RouteFramework>,
    role: EvidenceRole,
    /// A JSON file whose addresses count when code reads the file.
    json: Option<json::Pending>,
    /// The hosts of this file come from a JSON file.
    only_json: bool,
    /// Tables that this SQL file creates.
    sql_tables: BTreeSet<String>,
    /// Crate names declared by this file when it is a `Cargo.toml`.
    cargo_crates: Vec<String>,
    /// The file identifier for plain findings (`None` in `aggregate`).
    file: Option<Ident>,
}

/// A page by file convention. The framework still has to be a dependency.
fn page(file: &FileInput) -> Option<RouteFramework> {
    if scope::is_test(file) {
        return None;
    }
    let name = file.name_lowercase();
    let component = |extensions: &[&str]| extensions.iter().any(|e| file.has_extension(e));
    if name.starts_with("+page.") && component(&["svelte", "md", "svx"]) {
        return Some(RouteFramework::Sveltekit);
    }
    if file.in_dir("app") && file.file_stem() == "page" && component(&["tsx", "jsx", "js", "mdx"]) {
        return Some(RouteFramework::Nextjs);
    }
    if !file.in_dir("pages") || file.in_dir("api") || name.starts_with('_') {
        return None;
    }
    if component(&["astro"]) {
        Some(RouteFramework::Astro)
    } else if component(&["vue"]) {
        Some(RouteFramework::Nuxt)
    } else if component(&["tsx", "jsx"]) {
        Some(RouteFramework::Nextjs)
    } else {
        None
    }
}

/// The npm package that a page convention belongs to.
fn page_package(framework: RouteFramework) -> &'static str {
    match framework {
        RouteFramework::Astro => "astro",
        RouteFramework::Nuxt => "nuxt",
        RouteFramework::Sveltekit => "@sveltejs/kit",
        _ => "next",
    }
}

/// Packages that make a repository's scripts user interface code.
const UI_PACKAGES: &[&str] = &[
    "react",
    "vue",
    "svelte",
    "preact",
    "solid-js",
    "@angular/core",
    "nuxt",
    "next",
    "astro",
    "jquery",
];

/// What `finish` learns from the whole scan before it folds the files.
#[derive(Default)]
struct Whole {
    s3: surface::Clients,
    boto: surface::Clients,
    openai: surface::Clients,
    databases: BTreeSet<DatabaseKind>,
    /// An object mapper names its dialect somewhere.
    dialect: bool,
    npm: BTreeSet<String>,
}

impl Whole {
    fn of(partials: &[Partial]) -> Self {
        let mut whole = Whole::default();
        for partial in partials {
            whole.s3.add(&partial.facts.s3);
            whole.boto.add(&partial.facts.boto);
            whole.openai.add(&partial.facts.openai);
            for hit in partial.seen.uses.keys().chain(&partial.seen.imports) {
                match hit {
                    Hit::Db(kind) => {
                        whole.databases.insert(*kind);
                    }
                    Hit::Orm(Some(_)) => whole.dialect = true,
                    _ => {}
                }
            }
            for (ecosystem, name) in partial.dependencies.runtime.keys() {
                if *ecosystem == "npm" {
                    whole.npm.insert(name.clone());
                }
            }
        }
        whole
    }

    /// The stores S3 clients talk to. Empty means Amazon S3.
    fn s3_stores(&self) -> BTreeSet<StorageKind> {
        if self.s3.own > 0 {
            return BTreeSet::new();
        }
        let named: BTreeSet<StorageKind> = self.s3.custom.iter().flatten().copied().collect();
        if named.is_empty() && self.s3.custom.contains(&None) {
            return BTreeSet::from([StorageKind::S3Compatible]);
        }
        named
    }

    /// True when a database of the same family is named by a driver, a binding
    /// or a URL.
    fn has_family(&self, dialect: DatabaseKind) -> bool {
        use DatabaseKind as D;
        let family: &[D] = match dialect {
            D::Sqlite => &[
                D::Sqlite,
                D::Libsql,
                D::CloudflareD1,
                D::DurableObjectSqlite,
            ],
            D::Mysql => &[D::Mysql, D::Mariadb],
            _ => return self.databases.contains(&dialect),
        };
        family.iter().any(|kind| self.databases.contains(kind))
    }

    /// The hits of the report for one hit of the tables.
    fn resolve(&self, hit: Hit) -> Vec<Hit> {
        match hit {
            Hit::S3Client => {
                let stores = self.s3_stores();
                if stores.is_empty() {
                    return vec![
                        Hit::Storage(StorageKind::AmazonS3),
                        Hit::Cloud(CloudKind::Aws),
                    ];
                }
                stores.into_iter().map(Hit::Storage).collect()
            }
            Hit::Boto if self.boto.own == 0 && !self.boto.custom.is_empty() => Vec::new(),
            Hit::Boto => vec![Hit::Cloud(CloudKind::Aws)],
            Hit::OpenaiSdk => {
                let elsewhere = self.openai.own == 0
                    && self.openai.unknown == 0
                    && self.openai.custom.iter().next().is_some();
                vec![Hit::Provider(if elsewhere {
                    ProviderKind::OpenaiCompatible
                } else {
                    ProviderKind::Openai
                })]
            }
            Hit::Orm(None) if self.databases.is_empty() && !self.dialect => {
                vec![Hit::Db(DatabaseKind::Other)]
            }
            Hit::Orm(Some(dialect)) if !self.has_family(dialect) => vec![Hit::Db(dialect)],
            Hit::Orm(_) => Vec::new(),
            other => vec![other],
        }
    }
}

impl Extractor for TouchpointsExtractor {
    type Partial = Partial;

    fn name(&self) -> &'static str {
        "touchpoints"
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.origin() == Origin::FirstParty
            && !file.is_foreign()
            && (file.text().is_some()
                && (code::lang(file).is_some()
                    || component::holds_code(file)
                    || config::kind(file).is_some()
                    || manifest::wants(file)
                    || infra::wants_text(file)
                    || page(file).is_some()
                    || markup::wants(file)
                    || own::wants(file)
                    || is_rails_routes(file)
                    || file.has_extension("prisma"))
                || infra::wants_binary(file)
                || file.has_extension("wsdl")
                || file.has_extension("asmx"))
    }

    fn extract(&self, file: &FileInput) -> Result<Partial, Failure> {
        let mut partial = Partial {
            seen: Seen::default(),
            infra: infra::Found::default(),
            syntax_errors: false,
            rust: code::RustSignals::default(),
            facts: surface::Facts::default(),
            dependencies: manifest::Dependencies::default(),
            page: page(file),
            role: scope::evidence_role(file, manifest::wants(file) || infra::is_dockerfile(file)),
            json: None,
            only_json: false,
            sql_tables: BTreeSet::new(),
            cargo_crates: Vec::new(),
            file: file.id().cloned(),
        };
        if file.has_extension("wsdl") {
            partial
                .seen
                .use_of(Hit::Web(crate::report::WebServiceKind::WsdlFile));
        }
        if file.has_extension("asmx") {
            partial
                .seen
                .use_of(Hit::Web(crate::report::WebServiceKind::AsmxFile));
        }
        let Some(text) = file.text() else {
            infra::read_binary(file, &mut partial.infra);
            return Ok(partial);
        };
        if let Some(lang) = code::lang(file) {
            let (errors, rust) =
                code::read(lang, file, text, &mut partial.seen, &mut partial.facts)?;
            partial.syntax_errors = errors;
            partial.rust = rust;
        } else if component::holds_code(file) {
            partial.syntax_errors =
                code::read_component(file, text, &mut partial.seen, &mut partial.facts)?;
        }
        if let Some(kind) = config::kind(file) {
            let wanted = config::wanted(file, kind, text, infra::ci_system(file).is_some());
            config::read(kind, text, wanted, &mut partial.seen);
        }
        if !scope::is_test(file) {
            if partial.role != EvidenceRole::Documentation && markup::wants(file) {
                markup::read(text, &mut partial.seen);
            }
            own::read(file, text, &mut partial.seen);
            partial.json = json::read(file, text);
            for name in partial.seen.env.iter().chain(&partial.seen.worker_env) {
                partial.seen.tokens.extend(vendors::token_provider(name));
            }
        }
        if file.has_extension("prisma") {
            prisma(text, &mut partial.seen);
        }
        if file.has_extension("sql") && !scope::is_test(file) {
            partial.sql_tables = sql::created(text, sql::Place::File);
        }
        if file.has_extension("sql") && surface::is_queue_query(text) {
            partial.seen.line = 1;
            partial.seen.use_of(Hit::Queue(QueueKind::DatabaseQueue));
        }
        if is_rails_routes(file) {
            rails_routes(text, &mut partial.facts);
        }
        if manifest::wants(file) {
            manifest::read(file, text, &mut partial.seen);
            if !scope::is_test(file) {
                partial.dependencies = manifest::dependencies(file, text);
            }
            if file.has_name("Cargo.toml") {
                partial.cargo_crates = manifest::cargo_crate_names(text);
            }
        }
        infra::read(file, text, &mut partial.infra, &mut partial.seen);
        partial.syntax_errors |= partial.infra.unreadable;
        Ok(partial)
    }

    fn has_syntax_errors(&self, partial: &Partial) -> bool {
        partial.syntax_errors
    }

    fn finish(&self, mut partials: Vec<Partial>, scan: &Scan, report: &mut Sections) {
        json::resolve(&mut partials);
        count_tables(&partials, report);
        name_by_token(&mut partials);
        // Crates the scan's Cargo.toml files declare. A Rust scoped path
        // head only names an external crate when the file `use`s it (already
        // in `seen`) or a manifest of the scan declares that crate.
        let declared: BTreeSet<String> = partials
            .iter()
            .flat_map(|partial| partial.cargo_crates.iter().cloned())
            .collect();
        let plain = scan.privacy == PrivacyLevel::Plain;
        let whole = Whole::of(&partials);
        let ui = UI_PACKAGES.iter().any(|name| whole.npm.contains(*name));
        let mut totals = Totals::default();
        for partial in partials {
            let mut seen = partial.seen;
            if !ui {
                for line in &partial.facts.pending_timers {
                    seen.line = *line;
                    seen.use_of(Hit::Sched(ScheduleKind::RecurringTimer));
                }
            }
            let page = partial
                .page
                .filter(|framework| whole.npm.contains(page_package(*framework)));
            totals.add(
                &seen,
                partial.only_json,
                partial.dependencies,
                &partial.infra.bindings,
            );
            surface_counts(&partial.facts, page, report);
            for (kind, n) in &partial.infra.bindings.counts {
                *report
                    .touchpoints
                    .cloudflare_bindings
                    .entry(*kind)
                    .or_default() += n;
            }
            if !declared.is_empty() {
                for (head, line) in &partial.rust.heads {
                    if declared.contains(head) {
                        seen.line = *line;
                        for hit in names::name_hits(names::Lang::Rust, head) {
                            seen.import_of(hit);
                        }
                    }
                }
            }
            fold(
                &seen,
                &whole,
                partial.role,
                partial.file.as_ref(),
                plain,
                report,
            );
            partial.infra.fold(report.infra);
        }
        totals.write(scan, report);
        report.touchpoints.findings.sort();
    }
}

/// A host of a provider's domain is a plain link until a credential of that
/// provider is read too, by the product or by the same part of the repository:
/// the token of a release script says nothing about a link in the product.
fn name_by_token(partials: &mut [Partial]) {
    let tokens: BTreeSet<(EvidenceRole, ProviderKind)> = partials
        .iter()
        .flat_map(|partial| {
            let tokens = partial.seen.tokens.iter();
            tokens.map(|provider| (partial.role, *provider))
        })
        .collect();
    if tokens.is_empty() {
        return;
    }
    for partial in partials {
        let read = |provider| {
            [EvidenceRole::Product, partial.role]
                .iter()
                .any(|role| tokens.contains(&(*role, provider)))
        };
        let seen = &mut partial.seen;
        let mut named: BTreeMap<ProviderKind, u64> = BTreeMap::new();
        for (host, (known, line)) in &mut seen.hosts {
            for hit in hosts::siblings(host) {
                if let Hit::Provider(provider) = hit {
                    if !*known && read(provider) {
                        named.entry(provider).or_insert(*line);
                    }
                }
            }
        }
        for (provider, line) in named {
            let hit = Hit::Provider(provider);
            if !seen.uses.contains_key(&hit) {
                seen.line = line;
                seen.use_of(hit);
            }
        }
    }
}

fn count_tables(partials: &[Partial], report: &mut Sections) {
    let code: BTreeSet<&String> = partials.iter().flat_map(|p| &p.facts.tables).collect();
    let files: BTreeSet<&String> = partials.iter().flat_map(|p| &p.sql_tables).collect();
    let tables = &mut report.invisible_logic.created_tables;
    tables.in_code = code.len() as u64;
    tables.in_sql_files = files.len() as u64;
    tables.in_both = code.intersection(&files).count() as u64;
}

/// The routes of one file, and the page it is.
fn surface_counts(facts: &surface::Facts, page: Option<RouteFramework>, report: &mut Sections) {
    let surface = &mut report.touchpoints.http_surface;
    for (framework, n) in &facts.routes {
        *surface.routes.entry(*framework).or_default() += n;
    }
    if let Some(framework) = page {
        *surface.pages.entry(framework).or_default() += 1;
    }
    surface.webhook_handlers += facts.webhooks;
    surface.webhook_signature_checks += facts.signatures;
    surface.webhook_handlers_by_signature += u64::from(facts.signed_webhook);
    surface.middleware_paths += facts.middleware_paths;
    let touchpoints = &mut *report.touchpoints;
    if facts.outbound_webhooks > 0 {
        touchpoints
            .outbound_webhooks
            .add_file(facts.outbound_webhooks);
    }
    touchpoints.session_replay.files += u64::from(facts.replay);
    touchpoints.session_replay.input_masking_off += facts.unmasked;
}

/// Names that count once however many files hold them.
#[derive(Default)]
struct Totals {
    /// Whether a table knows a host, and whether only JSON names it.
    hosts: BTreeMap<String, (bool, bool)>,
    own_hosts: BTreeSet<String>,
    env: BTreeSet<String>,
    worker_env: BTreeSet<String>,
    bindings: BTreeSet<String>,
    dependencies: BTreeMap<(&'static str, String), bool>,
    own: BTreeSet<String>,
}

impl Totals {
    fn add(
        &mut self,
        seen: &Seen,
        json: bool,
        dependencies: manifest::Dependencies,
        bindings: &wrangler::Bindings,
    ) {
        for (host, (known, _)) in &seen.hosts {
            let total = self.hosts.entry(host.clone()).or_insert((false, true));
            total.0 |= known;
            total.1 &= json;
        }
        self.own_hosts.extend(seen.own_hosts.iter().cloned());
        self.env.extend(seen.env.iter().cloned());
        self.worker_env.extend(seen.worker_env.iter().cloned());
        self.bindings.extend(bindings.names.iter().cloned());
        self.dependencies.extend(dependencies.runtime);
        self.own.extend(dependencies.own);
    }

    fn write(self, scan: &Scan, report: &mut Sections) {
        let section = &mut *report.touchpoints;
        for category in ProviderCategory::ALL {
            let count = section
                .providers
                .keys()
                .filter(|provider| provider.category() == category)
                .count() as u64;
            section.providers_by_category.insert(category, count);
        }
        section.external_hosts.own = self.own_hosts.len() as u64;
        for (host, (known, only_json)) in &self.hosts {
            if self.own_hosts.contains(host) {
                continue;
            }
            let seen = &section.providers_by_role;
            let known = *known
                || hosts::siblings(host)
                    .any(|hit| matches!(hit, Hit::Provider(kind) if seen.contains_key(&kind)));
            if known {
                section.external_hosts.recognized += 1;
                continue;
            }
            section.external_hosts.unrecognized += 1;
            section.external_hosts.only_in_json += u64::from(*only_json);
            if scan.privacy == PrivacyLevel::Plain {
                section
                    .external_hosts
                    .unrecognized_names
                    .extend(scan.entity_id(ScanEntityKind::External, host));
            }
        }
        let env: BTreeSet<String> = self
            .worker_env
            .difference(&self.bindings)
            .cloned()
            .chain(self.env)
            .collect();
        section.environment_variables.names = env.len() as u64;
        section.environment_variables.credential_like = env
            .iter()
            .filter(|name| surface::is_credential_name(name))
            .count() as u64;
        for ((_, name), known) in &self.dependencies {
            if self.own.contains(name) {
                continue;
            }
            if *known {
                section.runtime_dependencies.classified += 1;
            } else {
                section.runtime_dependencies.unclassified += 1;
            }
        }
    }
}

/// The `provider` of a Prisma `datasource` block.
fn prisma(text: &str, seen: &mut Seen) {
    let mut in_datasource = false;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.starts_with("datasource ") {
            in_datasource = true;
        } else if line == "}" {
            in_datasource = false;
        } else if in_datasource && line.starts_with("provider") {
            let value = line.split('"').nth(1).unwrap_or("");
            if let Some(hit) = names::driver_hit(value) {
                seen.line = index as u64 + 1;
                seen.use_of(hit);
            }
        }
    }
}

fn is_rails_routes(file: &FileInput) -> bool {
    file.has_name("routes.rb") && file.in_dir("config")
}

/// Route lines of `config/routes.rb`. `resources` declares several routes and
/// counts one.
fn rails_routes(text: &str, facts: &mut surface::Facts) {
    for line in text.lines().map(str::trim) {
        let word = line.split([' ', '(']).next().unwrap_or("");
        if !matches!(
            word,
            "get"
                | "post"
                | "put"
                | "patch"
                | "delete"
                | "match"
                | "root"
                | "resources"
                | "resource"
        ) {
            continue;
        }
        *facts.routes.entry(RouteFramework::Rails).or_default() += 1;
        if matches!(word, "post" | "match" | "resources" | "resource")
            && surface::names_webhook(line)
        {
            facts.webhooks += 1;
        }
    }
}

/// The report target of a resolved hit.
fn target_of(hit: Hit) -> Option<TouchpointTarget> {
    Some(match hit {
        Hit::Db(kind) => TouchpointTarget::Database { kind },
        Hit::Queue(kind) => TouchpointTarget::Queue { kind },
        Hit::Http(kind) => TouchpointTarget::HttpClient { kind },
        Hit::Web(kind) => TouchpointTarget::WebService { kind },
        Hit::Proto(kind) => TouchpointTarget::Protocol { kind },
        Hit::Sched(kind) => TouchpointTarget::Schedule { kind },
        Hit::Cloud(kind) => TouchpointTarget::Cloud { kind },
        Hit::Provider(kind) => TouchpointTarget::Provider { kind },
        Hit::Browser(kind) => TouchpointTarget::BrowserAutomation { kind },
        Hit::Storage(kind) => TouchpointTarget::Storage { kind },
        Hit::Device(kind) => TouchpointTarget::Device { kind },
        Hit::Scrape(kind) => TouchpointTarget::WebScraping { kind },
        Hit::Auth(kind) => TouchpointTarget::Authentication { kind },
        Hit::FileIo => TouchpointTarget::FileIo,
        Hit::S3Client | Hit::Boto | Hit::OpenaiSdk | Hit::Orm(_) => return None,
    })
}

fn fold(
    seen: &Seen,
    whole: &Whole,
    role: EvidenceRole,
    file: Option<&Ident>,
    plain: bool,
    report: &mut Sections,
) {
    use crate::report::Touchpoints;
    let section: &mut Touchpoints = report.touchpoints;
    let add = |tally: &mut Tally, n: u64| tally.add_file(n);
    let mut evidence: BTreeMap<Hit, u64> = BTreeMap::new();
    for (hit, n) in seen.evidence() {
        for resolved in whole.resolve(hit) {
            let already = seen.uses.contains_key(&hit) || !evidence.contains_key(&resolved);
            if already {
                *evidence.entry(resolved).or_default() += n;
            }
        }
    }
    let hosted: u64 = evidence
        .iter()
        .filter_map(|(hit, n)| match hit {
            Hit::Provider(kind) if kind.category() == ProviderCategory::Authentication => Some(n),
            _ => None,
        })
        .sum();
    if hosted > 0 && role == EvidenceRole::Product {
        evidence.insert(Hit::Auth(AuthKind::HostedIdentityProvider), hosted);
    }
    for (hit, n) in evidence {
        match hit {
            Hit::Db(k) => add(section.databases.entry(k).or_default(), n),
            Hit::Queue(k) => add(section.queues.entry(k).or_default(), n),
            Hit::Http(k) => add(section.http_clients.entry(k).or_default(), n),
            Hit::Web(k) => add(section.web_services.entry(k).or_default(), n),
            Hit::Proto(k) => add(section.protocols.entry(k).or_default(), n),
            Hit::Sched(k) => add(section.schedules.entry(k).or_default(), n),
            Hit::Cloud(k) => add(section.cloud.entry(k).or_default(), n),
            Hit::Provider(k) => {
                let roles = section.providers_by_role.entry(k).or_default();
                add(roles.entry(role).or_default(), n);
                if role == EvidenceRole::Product {
                    add(section.providers.entry(k).or_default(), n);
                }
            }
            Hit::Browser(k) => add(section.browser_automation.entry(k).or_default(), n),
            Hit::Storage(k) => add(section.storage.entry(k).or_default(), n),
            Hit::Device(k) => add(section.devices.entry(k).or_default(), n),
            Hit::Scrape(k) => add(section.web_scraping.entry(k).or_default(), n),
            Hit::Auth(k) => add(section.http_surface.authentication.entry(k).or_default(), n),
            Hit::FileIo => add(&mut section.file_io, n),
            // `resolve` leaves none of these.
            Hit::S3Client | Hit::Boto | Hit::OpenaiSdk | Hit::Orm(_) => {}
        }
    }
    for (key, n) in &seen.keys {
        *section.config_keys.entry(*key).or_default() += n;
    }
    if plain {
        if let Some(file) = file {
            let mut push = |line: u64, target: TouchpointTarget| {
                section.findings.push(TouchpointFinding {
                    file: file.clone(),
                    line_start: line,
                    line_end: line,
                    target,
                });
            };
            for location in &seen.locations {
                match location.kind {
                    LocationKind::Hit(hit) => {
                        for target in whole.resolve(hit).into_iter().filter_map(target_of) {
                            push(location.line, target);
                        }
                    }
                    LocationKind::Key(key) => {
                        push(location.line, TouchpointTarget::ConfigKey { key });
                    }
                }
            }
            for (hit, line) in &seen.import_lines {
                if !seen.uses.contains_key(hit) {
                    for target in whole.resolve(*hit).into_iter().filter_map(target_of) {
                        push(*line, target);
                    }
                }
            }
        }
    }
}
