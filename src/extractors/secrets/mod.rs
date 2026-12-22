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

use crate::extract::{Extractor, Failure, FileInput, Ident, PrivacyLevel, Scan};
use crate::report::{Origin, PathClass, SecretFinding, Sections};

mod detect;
mod gitleaks;

pub struct SecretsExtractor;

pub struct Found {
    key: crate::extract::FileKey,
    hits: detect::Hits,
    class: PathClass,
    file: Option<Ident>,
}

/// The kind of path a file is, from its directory and file name alone.
fn path_class(file: &FileInput) -> PathClass {
    let name = file.name_lowercase();
    let in_any = |dirs: &[&str]| dirs.iter().any(|dir| file.in_dir(dir));
    if in_any(&["test", "tests", "__tests__", "spec", "specs"])
        || name.contains("test")
        || name.contains("spec")
    {
        return PathClass::Test;
    }
    if in_any(&["fixture", "fixtures", "testdata", "__fixtures__"]) || name.contains("fixture") {
        return PathClass::Fixture;
    }
    if in_any(&["example", "examples", "sample", "samples", "demo", "demos"])
        || ["example", "sample", "demo"]
            .iter()
            .any(|word| name.contains(word))
    {
        return PathClass::Example;
    }
    if name.starts_with(".env")
        || CONFIG_EXTENSIONS.iter().any(|e| file.has_extension(e))
        || file.has_extension("xml")
        || file.has_extension("plist")
        || name == "dockerfile"
        || name.starts_with("dockerfile.")
    {
        return PathClass::Config;
    }
    PathClass::Source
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
            key: file.key(),
            hits: detect::scan_file(text, style_of(file), &file.name_lowercase()),
            class: path_class(file),
            file: file.id().cloned(),
        })
    }

    fn finish(&self, partials: Vec<Found>, scan: &Scan, report: &mut Sections) {
        let plain = scan.privacy == PrivacyLevel::Plain;
        let section = &mut *report.secrets;
        for found in partials {
            if plain {
                if let Some(id) = &found.file {
                    for detail in &found.hits.details {
                        section.findings.push(SecretFinding {
                            file: id.clone(),
                            line_start: detail.line_start,
                            line_end: detail.line_end,
                            kind: detail.kind,
                            rule: detail.rule.clone(),
                        });
                    }
                }
            }
            section.files_scanned += 1;
            let total = found.hits.total();
            if total == 0 {
                continue;
            }
            section.files_with_secrets += 1;
            section.record_file_hits(found.key, total);
            section.total += total;
            section
                .path_classes
                .entry(found.class)
                .or_default()
                .add_file(total);
            if found.hits.placeholders > 0 {
                section
                    .placeholders
                    .get_or_insert_with(Default::default)
                    .add_file(found.hits.placeholders);
            }
            for (kind, n) in found.hits.kinds {
                section.kinds.entry(kind).or_default().add_file(n);
            }
            for (bucket, n) in found.hits.entropy {
                section.entropy.entry(bucket).or_default().add_file(n);
            }
            for (rule, n) in found.hits.rules {
                section.rules.entry(rule).or_default().add_file(n);
            }
        }
        section.findings.sort_by(|a, b| {
            a.file
                .cmp(&b.file)
                .then(a.line_start.cmp(&b.line_start))
                .then(a.line_end.cmp(&b.line_end))
                .then(a.kind.cmp(&b.kind))
                .then(a.rule.cmp(&b.rule))
        });
    }
}

#[cfg(test)]
mod detect_tests;
