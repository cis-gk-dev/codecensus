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

use crate::extract::{Extractor, Failure, FileInput, Scan};
use crate::report::{Origin, Sections, Tally};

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

/// What one file touches: uses, imports and allowlisted keys.
#[derive(Default)]
pub(super) struct Seen {
    uses: BTreeMap<Hit, u64>,
    imports: BTreeSet<Hit>,
    keys: BTreeMap<crate::report::ConfigKey, u64>,
}

impl Seen {
    fn use_of(&mut self, hit: Hit) {
        *self.uses.entry(hit).or_default() += 1;
    }

    fn import_of(&mut self, hit: Hit) {
        self.imports.insert(hit);
    }

    fn key(&mut self, key: crate::report::ConfigKey) {
        *self.keys.entry(key).or_default() += 1;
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

    fn finish(&self, partials: Vec<Partial>, _: &Scan, report: &mut Sections) {
        // Crates the scan's Cargo.toml files declare. A Rust scoped path
        // head only names an external crate when the file `use`s it (already
        // in `seen`) or a manifest of the scan declares that crate.
        let declared: BTreeSet<String> = partials
            .iter()
            .flat_map(|partial| partial.cargo_crates.iter().cloned())
            .collect();
        for partial in partials {
            let mut seen = partial.seen;
            if !declared.is_empty() {
                for head in &partial.rust.heads {
                    if declared.contains(head) {
                        for hit in names::name_hits(names::Lang::Rust, head) {
                            seen.import_of(hit);
                        }
                    }
                }
            }
            fold(&seen, report);
            partial.infra.fold(report.infra);
        }
    }
}

fn fold(seen: &Seen, report: &mut Sections) {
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
            Hit::FileIo => add(&mut section.file_io, n),
        }
    }
    for (key, n) in &seen.keys {
        *section.config_keys.entry(*key).or_default() += n;
    }
}
