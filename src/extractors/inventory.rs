//! Inventory extractor: files, encodings, line endings and code/comment/blank
//! lines per language.
//!
//! Lines are counted with tokei's per-language line parser on the decoded
//! UTF-8 text. That gives the same numbers as tokei's own walk for UTF-8
//! files, and it also counts Shift-JIS, EUC-JP and UTF-16 files, which tokei
//! reads as raw bytes and gets wrong. Lines are attributed to a file's primary
//! language; embedded languages (JavaScript inside HTML) are not split out.

use tokei::{Config, LanguageType};

use crate::extract::{Extractor, Failure, FileInput, Ident, Scan};
use crate::report::{
    Encoding, FileFacts, LanguageKey, LineCounts, LineEnding, Lines, Origin, Sections,
};

pub struct InventoryExtractor;

/// What one file contributes to the inventory.
pub struct Facts {
    id: Option<Ident>,
    language: Option<LanguageType>,
    origin: Origin,
    gitignored: bool,
    size_bytes: u64,
    encoding: Option<Encoding>,
    line_endings: Option<LineEnding>,
    lines: Option<Lines>,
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
        let lines = match (file.text(), file.language()) {
            (Some(text), Some(language)) => {
                // tokei splits lines on `\n` only, so classic Mac text (lone
                // `\r`) would count as one line.
                let text = match file.line_endings() {
                    Some(LineEnding::Cr) => text.replace('\r', "\n").into(),
                    _ => std::borrow::Cow::Borrowed(text),
                };
                let stats = language.parse_from_str(text, &Config::default());
                Some(Lines {
                    code: stats.code as u64,
                    comments: stats.comments as u64,
                    blanks: stats.blanks as u64,
                })
            }
            _ => None,
        };
        Ok(Facts {
            id: file.id().cloned(),
            language: file.language(),
            origin: file.origin(),
            gitignored: file.is_gitignored(),
            size_bytes: file.size_bytes(),
            encoding: file.encoding(),
            line_endings: file.line_endings(),
            lines,
        })
    }

    fn finish(&self, partials: Vec<Facts>, scan: &Scan, report: &mut Sections) {
        let inventory = &mut report.inventory;
        inventory.roots = scan.roots.clone();
        for facts in partials {
            *inventory.origins.entry(facts.origin).or_default() += 1;
            inventory.gitignored_files += u64::from(facts.gitignored);
            if let Some(encoding) = facts.encoding {
                *inventory.encodings.entry(encoding).or_default() += 1;
            }
            if let Some(ending) = facts.line_endings {
                *inventory.line_endings.entry(ending).or_default() += 1;
            }

            match (facts.language, facts.lines) {
                (Some(language), Some(lines)) => {
                    let counts = LineCounts {
                        files: 1,
                        code: lines.code,
                        comments: lines.comments,
                        blanks: lines.blanks,
                    };
                    match facts.origin {
                        Origin::FirstParty => {
                            let language = LanguageKey::from(language);
                            inventory.totals.add(&counts);
                            inventory
                                .kinds
                                .entry(language.kind())
                                .or_default()
                                .add(&counts);
                            inventory
                                .languages
                                .entry(language)
                                .or_default()
                                .add(&counts);
                        }
                        Origin::Generated => inventory.generated.add(&counts),
                        Origin::Vendored => inventory.vendored.add(&counts),
                    }
                }
                (None, _) if facts.encoding.is_some() && facts.origin == Origin::FirstParty => {
                    inventory.unrecognized_files += 1;
                }
                _ => {}
            }

            if let Some(id) = facts.id {
                inventory.files.push(FileFacts {
                    id,
                    language: facts.language.map(LanguageKey::from),
                    origin: facts.origin,
                    gitignored: facts.gitignored,
                    size_bytes: facts.size_bytes,
                    encoding: facts.encoding,
                    line_endings: facts.line_endings,
                    lines: facts.lines,
                });
            }
        }
    }
}
