//! The per-file input an extractor receives.
//!
//! This is the whole extractor-facing view of a file, and it holds no path.
//! The file's identity is an [`Ident`] (already in the privacy level's form,
//! `None` in `aggregate`). Name checks go through predicates (`has_name`,
//! `has_extension`, `in_dir`) that compare against a literal the extractor
//! supplies, so an extractor can ask "is this `pom.xml`?" but cannot read the
//! name back and put it in the Report.
//!
//! Only the engine can build one: the fields are visible to `crate::engine`
//! and nowhere else.

use tokei::LanguageType;

use std::sync::Arc;

use super::privacy::{Ident, Identifiers};
use super::vocab::{Encoding, EntityKind, LineEnding, Origin, ScanEntityKind, SkipReason};

/// What the engine read from the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::engine) enum Content {
    /// Decoded UTF-8 text.
    Text(String),
    /// Recorded but not read for content.
    Skipped(SkipReason),
}

/// What the engine needs to mint identifiers for entities inside one file.
#[derive(Debug, Clone)]
pub(in crate::engine) struct Minter {
    pub(in crate::engine) ids: Arc<Identifiers>,
    pub(in crate::engine) root_index: usize,
    /// Path relative to the root. Never leaves the engine.
    pub(in crate::engine) rel: String,
}

/// Mints identifiers for entities that belong to no single file. Held by
/// `Scan`; only the engine can build one.
#[derive(Debug, Clone)]
pub struct ScanMinter {
    ids: Arc<Identifiers>,
}

impl ScanMinter {
    pub(in crate::engine) fn new(ids: Arc<Identifiers>) -> Self {
        Self { ids }
    }

    pub(crate) fn entity_id(&self, kind: ScanEntityKind, name: &str) -> Option<Ident> {
        self.ids.scan_entity(kind, name)
    }
}

#[derive(Debug, Clone)]
pub struct FileInput {
    pub(in crate::engine) minter: Minter,
    pub(in crate::engine) id: Option<Ident>,
    pub(in crate::engine) dirs: Vec<String>,
    pub(in crate::engine) name: String,
    pub(in crate::engine) language: Option<LanguageType>,
    pub(in crate::engine) encoding: Option<Encoding>,
    pub(in crate::engine) line_endings: Option<LineEnding>,
    pub(in crate::engine) origin: Origin,
    pub(in crate::engine) gitignored: bool,
    pub(in crate::engine) size_bytes: u64,
    pub(in crate::engine) content: Content,
}

impl FileInput {
    /// The file's identifier. `None` in `aggregate`: emit totals, not records.
    pub fn id(&self) -> Option<&Ident> {
        self.id.as_ref()
    }

    /// Mints the identifier of a type or function inside this file.
    /// `qualified_local_name` is the name qualified within the file, such as
    /// `Outer.Inner.method(int)`; it must be unique per `kind` in the file.
    /// `None` in `aggregate`. In `hashed` the name is salted into the hash and
    /// never appears in the Report. Extractors cannot mint any other way.
    pub fn entity_id(&self, kind: EntityKind, qualified_local_name: &str) -> Option<Ident> {
        let m = &self.minter;
        m.ids
            .entity(m.root_index, &m.rel, kind, qualified_local_name)
    }

    /// The index of the scan root the file is under, in the order the roots
    /// were given. For resolving across roots; not an identifier.
    pub fn root_index(&self) -> usize {
        self.minter.root_index
    }

    /// The file's path relative to its root. For ordering in memory only:
    /// putting it in a Report would break the privacy levels.
    pub fn rel_path(&self) -> &str {
        &self.minter.rel
    }

    pub fn language(&self) -> Option<LanguageType> {
        self.language
    }

    /// `None` when the file was not read (binary, oversized, symlink, ...).
    pub fn encoding(&self) -> Option<Encoding> {
        self.encoding
    }

    pub fn line_endings(&self) -> Option<LineEnding> {
        self.line_endings
    }

    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// Listed in a `.gitignore`. Marked, never skipped.
    pub fn is_gitignored(&self) -> bool {
        self.gitignored
    }

    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// The content as UTF-8, transcoded when the file is not UTF-8. `None`
    /// when the file was not read. For an `unknown` encoding the text is a
    /// best-effort decode.
    pub fn text(&self) -> Option<&str> {
        match &self.content {
            Content::Text(text) => Some(text),
            Content::Skipped(_) => None,
        }
    }

    pub fn skip_reason(&self) -> Option<SkipReason> {
        match &self.content {
            Content::Skipped(reason) => Some(*reason),
            Content::Text(_) => None,
        }
    }

    /// True when the file name equals `name` exactly (`has_name("pom.xml")`).
    pub fn has_name(&self, name: &str) -> bool {
        self.name == name
    }

    /// True when the file extension equals `extension`, ignoring case and the
    /// leading dot (`has_extension("csproj")`).
    pub fn has_extension(&self, extension: &str) -> bool {
        let wanted = extension.trim_start_matches('.');
        self.name
            .rsplit_once('.')
            .is_some_and(|(stem, ext)| !stem.is_empty() && ext.eq_ignore_ascii_case(wanted))
    }

    /// True when some directory above the file is named `dir`.
    pub fn in_dir(&self, dir: &str) -> bool {
        self.dirs.iter().any(|d| d == dir)
    }
}

#[cfg(test)]
impl FileInput {
    /// A text file for extractor unit tests.
    pub fn for_test(path: &str, text: &str) -> Self {
        let mut dirs: Vec<String> = path.split('/').map(String::from).collect();
        let name = dirs.pop().expect("path has a name");
        let privacy =
            super::privacy::Privacy::new(super::privacy::PrivacyLevel::Aggregate, false, Some("t"))
                .unwrap();
        Self {
            minter: Minter {
                ids: Arc::new(Identifiers::new(privacy)),
                root_index: 0,
                rel: path.to_string(),
            },
            id: None,
            dirs,
            name,
            language: LanguageType::from_path(path, &tokei::Config::default()),
            encoding: Some(Encoding::Utf8),
            line_endings: Some(super::classify::line_ending(text)),
            origin: Origin::FirstParty,
            gitignored: false,
            size_bytes: text.len() as u64,
            content: Content::Text(text.to_string()),
        }
    }
}
