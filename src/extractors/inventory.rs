//! Inventory extractor: files, encodings, line endings and code/comment/blank
//! lines per language.
//!
//! Lines are counted with tokei's per-language line parser on the decoded
//! UTF-8 text. That gives the same numbers as tokei's own walk for UTF-8
//! files, and it also counts Shift-JIS, EUC-JP and UTF-16 files, which tokei
//! reads as raw bytes and gets wrong. Lines are attributed to a file's primary
//! language, plus the child languages tokei splits out as blobs (the
//! templates, scripts and styles of a `.vue` or `.svelte` file, and code
//! fences in Markdown): each blob counts under its own language and kind.

use tokei::{Config, LanguageType};

use crate::extract::{Extractor, Failure, FileInput, Ident, Scan};
use crate::extractors::manifests::python::is_requirements_lock;
use crate::report::{
    Encoding, FileFacts, LanguageKey, LineCounts, LineEnding, Lines, Origin, Sections,
};

pub struct InventoryExtractor;

/// What one file contributes to the inventory.
pub struct Facts {
    version_source: Option<&'static str>,
    id: Option<Ident>,
    language: Option<LanguageType>,
    origin: Origin,
    gitignored: bool,
    size_bytes: u64,
    encoding: Option<Encoding>,
    line_endings: Option<LineEnding>,
    /// The file's primary language counts.
    lines: Option<Lines>,
    /// Child languages tokei split out of the file, in its own order.
    blobs: Vec<(LanguageKey, Lines)>,
}

fn lines_of(code: usize, comments: usize, blanks: usize) -> Lines {
    Lines {
        code: code as u64,
        comments: comments as u64,
        blanks: blanks as u64,
    }
}

fn add_lines(total: &mut Lines, part: &Lines) {
    total.code += part.code;
    total.comments += part.comments;
    total.blanks += part.blanks;
}

/// Collects tokei's child-language blobs, including blobs inside a blob, into
/// `out`, and adds their counts to `total`.
fn collect_blobs(
    blobs: &std::collections::BTreeMap<LanguageType, tokei::CodeStats>,
    total: &mut Lines,
    out: &mut Vec<(LanguageKey, Lines)>,
) {
    for (language, stats) in blobs {
        let part = lines_of(stats.code, stats.comments, stats.blanks);
        add_lines(total, &part);
        out.push((LanguageKey::from(*language), part));
        collect_blobs(&stats.blobs, total, out);
    }
}

// Count candidate inputs independently from successful manifest parsing.
fn version_source(file: &FileInput) -> Option<&'static str> {
    if file.is_foreign() || file.origin() == Origin::Vendored {
        return None;
    }
    let filename = file.name_lowercase();
    [
        "bun.lock",
        "bun.lockb",
        "package-lock.json",
        "npm-shrinkwrap.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "cargo.lock",
        "pubspec.lock",
        "packages.config",
        "packages.lock.json",
        "package.resolved",
        "podfile.lock",
        "composer.lock",
        "poetry.lock",
        "pdm.lock",
        "pipfile.lock",
        "uv.lock",
        "gradle.lockfile",
        "go.sum",
        "gemfile.lock",
    ]
    .into_iter()
    .find(|name| filename == *name)
    .or_else(|| is_requirements_lock(&filename).then_some("requirements.lock"))
}

impl Extractor for InventoryExtractor {
    type Partial = Facts;

    fn name(&self) -> &'static str {
        "inventory"
    }

    /// Every file, so skipped and non-first-party files are inventoried too.
    fn wants(&self, _: &FileInput) -> bool {
        true
    }

    fn extract(&self, file: &FileInput) -> Result<Facts, Failure> {
        let mut blobs = Vec::new();
        let lines = match (file.text(), file.language()) {
            (Some(text), Some(language)) => {
                // tokei splits lines on `\n` only, so classic Mac text (lone
                // `\r`) would count as one line.
                let text = match file.line_endings() {
                    Some(LineEnding::Cr) => text.replace('\r', "\n").into(),
                    _ => std::borrow::Cow::Borrowed(text),
                };
                let stats = language.parse_from_str(text, &Config::default());
                let primary = lines_of(stats.code, stats.comments, stats.blanks);
                let mut total = primary;
                collect_blobs(&stats.blobs, &mut total, &mut blobs);
                Some(primary)
            }
            _ => None,
        };
        Ok(Facts {
            version_source: version_source(file),
            id: file.id().cloned(),
            language: file.language(),
            origin: file.origin(),
            gitignored: file.is_gitignored(),
            size_bytes: file.size_bytes(),
            encoding: file.encoding(),
            line_endings: file.line_endings(),
            lines,
            blobs,
        })
    }

    fn finish(&self, partials: Vec<Facts>, scan: &Scan, report: &mut Sections) {
        let inventory = &mut report.inventory;
        inventory.roots = scan.roots.clone();
        for facts in partials {
            if let Some(kind) = facts.version_source {
                let source = inventory
                    .version_sources
                    .entry(kind.replace(['.', '-'], "_"))
                    .or_default();
                source.detected += 1;
                if let Some(id) = &facts.id {
                    source.files.push(id.clone());
                }
            }
            *inventory.origins.entry(facts.origin).or_default() += 1;
            inventory.gitignored_files += u64::from(facts.gitignored);
            if let Some(encoding) = facts.encoding {
                *inventory.encodings.entry(encoding).or_default() += 1;
            }
            if let Some(ending) = facts.line_endings {
                *inventory.line_endings.entry(ending).or_default() += 1;
            }

            let total_lines = facts.lines.map(|primary| {
                let mut total = primary;
                for (_, blob) in &facts.blobs {
                    add_lines(&mut total, blob);
                }
                (primary, total)
            });
            if let Some((primary_lines, all_lines)) = total_lines {
                let all = LineCounts {
                    files: 1,
                    code: all_lines.code,
                    comments: all_lines.comments,
                    blanks: all_lines.blanks,
                };
                match facts.origin {
                    Origin::FirstParty => {
                        inventory.totals.add(&all);
                        if let Some(language) = facts.language {
                            let key = LanguageKey::from(language);
                            let primary = LineCounts {
                                files: 1,
                                code: primary_lines.code,
                                comments: primary_lines.comments,
                                blanks: primary_lines.blanks,
                            };
                            inventory.kinds.entry(key.kind()).or_default().add(&primary);
                            inventory.languages.entry(key).or_default().add(&primary);
                        }
                        // A blob is not a file of its own: it adds lines to
                        // its language and kind, never to a file count.
                        for (language, blob) in &facts.blobs {
                            let part = LineCounts {
                                files: 0,
                                code: blob.code,
                                comments: blob.comments,
                                blanks: blob.blanks,
                            };
                            inventory
                                .kinds
                                .entry(language.kind())
                                .or_default()
                                .add(&part);
                            inventory.languages.entry(*language).or_default().add(&part);
                        }
                    }
                    Origin::Generated => inventory.generated.add(&all),
                    Origin::Vendored => inventory.vendored.add(&all),
                }
            } else if facts.language.is_none()
                && facts.encoding.is_some()
                && facts.origin == Origin::FirstParty
            {
                inventory.unrecognized_files += 1;
            }

            if let Some(id) = facts.id {
                let mut total = facts.lines;
                if let Some(lines) = &mut total {
                    for (_, blob) in &facts.blobs {
                        add_lines(lines, blob);
                    }
                }
                inventory.files.push(FileFacts {
                    id,
                    language: facts.language.map(LanguageKey::from),
                    origin: facts.origin,
                    gitignored: facts.gitignored,
                    size_bytes: facts.size_bytes,
                    encoding: facts.encoding,
                    line_endings: facts.line_endings,
                    lines: total,
                });
            }
        }
    }
}
