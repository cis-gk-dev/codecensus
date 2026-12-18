//! Secrets extractor: likely secrets counted by kind.
//!
//! Pattern and entropy based, over every readable first-party text file. The
//! kinds are the closed list [`SecretKind`](crate::report::SecretKind); the
//! rules are in `detect`. Only counts leave a file: no value, no part of one
//! and no location. A value is neither decoded (a JWT is not split) nor kept,
//! and the file's own identifier is not recorded either, so the section says
//! how many files hold secrets and nothing about which.
//!
//! The extractor sees the whole of a file, comments included: a secret in a
//! comment is as leaked as one in code. A fake credential in a test fixture
//! counts too; the extractor does not try to tell it from a real one, beyond
//! the documentation keys and placeholders named in `detect`.

use crate::extract::{Extractor, Failure, FileInput, Scan};
use crate::report::{Origin, Sections};

mod detect;

pub struct SecretsExtractor;

pub struct Found {
    hits: detect::Hits,
}

/// Extensions whose files are `key = value` or `key: value` config, which take
/// bare values and the entropy rule.
const CONFIG_EXTENSIONS: &[&str] = &[
    "env",
    "properties",
    "ini",
    "yml",
    "yaml",
    "toml",
    "conf",
    "cfg",
    "json",
];

/// Lock files that hold integrity hashes, not secrets.
const HASH_FILES: &[&str] = &["package-lock.json", "npm-shrinkwrap.json"];

fn style_of(file: &FileInput) -> detect::Style {
    let name = file.name_lowercase();
    if HASH_FILES.contains(&name.as_str()) {
        return detect::Style::Code;
    }
    if name.starts_with(".env") || CONFIG_EXTENSIONS.iter().any(|e| file.has_extension(e)) {
        detect::Style::Config
    } else {
        detect::Style::Code
    }
}

impl Extractor for SecretsExtractor {
    type Partial = Found;

    fn name(&self) -> &'static str {
        "secrets"
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.text().is_some() && file.origin() == Origin::FirstParty
    }

    fn extract(&self, file: &FileInput) -> Result<Found, Failure> {
        let text = file.text().ok_or_else(Failure::internal)?;
        Ok(Found {
            hits: detect::scan(text, style_of(file)),
        })
    }

    fn finish(&self, partials: Vec<Found>, _: &Scan, report: &mut Sections) {
        let section = &mut *report.secrets;
        for found in partials {
            section.files_scanned += 1;
            if found.hits.is_empty() {
                continue;
            }
            section.files_with_secrets += 1;
            for (kind, n) in found.hits {
                section.kinds.entry(kind).or_default().add_file(n);
                section.total += n;
            }
        }
    }
}

#[cfg(test)]
mod detect_tests;
