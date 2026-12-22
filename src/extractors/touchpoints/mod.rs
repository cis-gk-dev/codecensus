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

use std::collections::{BTreeMap, BTreeSet};

use crate::extract::{Extractor, Failure, FileInput, Ident, PrivacyLevel, Scan};
use crate::extractors::component;
use crate::report::{ConfigKey, Origin, Sections, Tally, TouchpointFinding, TouchpointTarget};

mod code;
mod config;
mod infra;
mod manifest;
mod names;
mod ops;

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
    /// Crate names declared by this file when it is a `Cargo.toml`.
    cargo_crates: Vec<String>,
    /// The file identifier for plain findings (`None` in `aggregate`).
    file: Option<Ident>,
}

impl Extractor for TouchpointsExtractor {
    type Partial = Partial;

    fn name(&self) -> &'static str {
        "touchpoints"
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.origin() == Origin::FirstParty
            && (file.text().is_some()
                && (code::lang(file).is_some()
                    || component::holds_code(file)
                    || config::kind(file).is_some()
                    || manifest::wants(file)
                    || infra::wants_text(file))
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
            let (errors, rust) = code::read(lang, file, text, &mut partial.seen)?;
            partial.syntax_errors = errors;
            partial.rust = rust;
        } else if component::holds_code(file) {
            partial.syntax_errors = code::read_component(file, text, &mut partial.seen)?;
        }
        if let Some(kind) = config::kind(file) {
            config::read(kind, text, &mut partial.seen);
        }
        if manifest::wants(file) {
            manifest::read(file, text, &mut partial.seen);
            if file.has_name("Cargo.toml") {
                partial.cargo_crates = manifest::cargo_crate_names(text);
            }
        }
        infra::read(file, text, &mut partial.infra, &mut partial.seen);
        Ok(partial)
    }

    fn has_syntax_errors(&self, partial: &Partial) -> bool {
        partial.syntax_errors
    }

    fn finish(&self, partials: Vec<Partial>, scan: &Scan, report: &mut Sections) {
        // Crates the scan's Cargo.toml files declare. A Rust scoped path
        // head only names an external crate when the file `use`s it (already
        // in `seen`) or a manifest of the scan declares that crate.
        let declared: BTreeSet<String> = partials
            .iter()
            .flat_map(|partial| partial.cargo_crates.iter().cloned())
            .collect();
        let plain = scan.privacy == PrivacyLevel::Plain;
        for partial in partials {
            let mut seen = partial.seen;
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
            fold(&seen, partial.file.as_ref(), plain, report);
            partial.infra.fold(report.infra);
        }
        report.touchpoints.findings.sort();
    }
}

fn target_of(hit: Hit) -> TouchpointTarget {
    match hit {
        Hit::Db(kind) => TouchpointTarget::Database { kind },
        Hit::Queue(kind) => TouchpointTarget::Queue { kind },
        Hit::Http(kind) => TouchpointTarget::HttpClient { kind },
        Hit::Web(kind) => TouchpointTarget::WebService { kind },
        Hit::Proto(kind) => TouchpointTarget::Protocol { kind },
        Hit::Sched(kind) => TouchpointTarget::Schedule { kind },
        Hit::Cloud(kind) => TouchpointTarget::Cloud { kind },
        Hit::Provider(kind) => TouchpointTarget::Provider { kind },
        Hit::Browser(kind) => TouchpointTarget::BrowserAutomation { kind },
        Hit::FileIo => TouchpointTarget::FileIo,
    }
}

fn fold(seen: &Seen, file: Option<&Ident>, plain: bool, report: &mut Sections) {
    use crate::report::Touchpoints;
    let section: &mut Touchpoints = report.touchpoints;
    let add = |tally: &mut Tally, n: u64| tally.add_file(n);
    for (hit, n) in seen.evidence() {
        match hit {
            Hit::Db(k) => add(section.databases.entry(k).or_default(), n),
            Hit::Queue(k) => add(section.queues.entry(k).or_default(), n),
            Hit::Http(k) => add(section.http_clients.entry(k).or_default(), n),
            Hit::Web(k) => add(section.web_services.entry(k).or_default(), n),
            Hit::Proto(k) => add(section.protocols.entry(k).or_default(), n),
            Hit::Sched(k) => add(section.schedules.entry(k).or_default(), n),
            Hit::Cloud(k) => add(section.cloud.entry(k).or_default(), n),
            Hit::Provider(k) => add(section.providers.entry(k).or_default(), n),
            Hit::Browser(k) => add(section.browser_automation.entry(k).or_default(), n),
            Hit::FileIo => add(&mut section.file_io, n),
        }
    }
    for (key, n) in &seen.keys {
        *section.config_keys.entry(*key).or_default() += n;
    }
    if plain {
        if let Some(file) = file {
            for location in &seen.locations {
                let target = match location.kind {
                    LocationKind::Hit(hit) => target_of(hit),
                    LocationKind::Key(key) => TouchpointTarget::ConfigKey { key },
                };
                section.findings.push(TouchpointFinding {
                    file: file.clone(),
                    line_start: location.line,
                    line_end: location.line,
                    target,
                });
            }
            for (hit, line) in &seen.import_lines {
                if !seen.uses.contains_key(hit) {
                    section.findings.push(TouchpointFinding {
                        file: file.clone(),
                        line_start: *line,
                        line_end: *line,
                        target: target_of(*hit),
                    });
                }
            }
        }
    }
}
