//! The per-file input an extractor receives.
//!
//! This is the whole extractor-facing view of a file, and it holds no path.
//! The file's identity is an [`Ident`] (already in the privacy level's form,
//! `None` in `aggregate`). Name checks go through predicates (`has_name`,
//! `has_extension`, `in_dir`) that compare against a literal the extractor
//! supplies, so an extractor can ask "is this `pom.xml`?" but cannot read the
//! name back and put it in the Report.
//!
//! The one thing it says about the path is a [`PathOrder`], an opaque sort
//! key.
//!
//! Only the engine can build one: the fields are visible to `crate::engine`
//! and nowhere else.

use tokei::LanguageType;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::coords::{Coordinate, PackageSystem, Purl};
use super::privacy::{Ident, Identifiers};
use super::vocab::{Encoding, EntityKind, LineEnding, Origin, ScanEntityKind, SkipReason};

/// What the engine read from the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::engine) enum Content {
    /// Decoded UTF-8 text.
    Text(String),
    /// Decoded, but too machine-made to measure: only searched for secrets.
    Minified(String),
    /// Recorded but not read for content.
    Skipped(SkipReason),
}

/// Where a file's path sorts among the paths of the scan, as a rank. Equal
/// relative paths in different roots share a rank. It orders files and nothing
/// else: it holds a number, not the path, and has no accessor, no `Display`
/// and no `Serialize`, so an extractor cannot turn it back into text.
///
/// ```compile_fail
/// // A `PathOrder` is not a string.
/// fn leak(order: codecensus::extract::PathOrder) -> String {
///     order.to_string()
/// }
/// ```
///
/// ```compile_fail
/// // It has no constructor an extractor can call.
/// let _ = codecensus::extract::PathOrder::new(0);
/// ```
///
/// ```compile_fail
/// // And it does not serialize into a Report.
/// fn needs_serialize<T: serde::Serialize>(_: T) {}
/// fn leak(order: codecensus::extract::PathOrder) {
///     needs_serialize(order);
/// }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PathOrder(usize);

impl PathOrder {
    /// A rank for extractor unit tests, which have no engine.
    #[cfg(test)]
    pub(crate) fn for_test(rank: usize) -> Self {
        Self(rank)
    }

    pub(in crate::engine) fn new(rank: usize) -> Self {
        Self(rank)
    }
}

impl std::fmt::Debug for PathOrder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PathOrder(..)")
    }
}

/// An opaque reference to one file of the scan, as far as an extractor may
/// know it: equal keys name the same file. It holds a number, not a path, and
/// has no accessor, no `Display` and no `Serialize`. The one way to get a key
/// for another file is [`FileInput::resolve_relative`], which only answers for
/// a file that exists. A key lets an extractor relate two manifests (a child
/// to its parent) without ever seeing a path.
///
/// ```compile_fail
/// // A `FileKey` is not a string.
/// fn leak(key: codecensus::extract::FileKey) -> String {
///     key.to_string()
/// }
/// ```
///
/// ```compile_fail
/// // It has no constructor an extractor can call.
/// let _ = codecensus::extract::FileKey::new(0);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileKey(usize);

impl FileKey {
    pub(in crate::engine) fn index(self) -> usize {
        self.0
    }

    pub(in crate::engine) fn new(index: usize) -> Self {
        Self(index)
    }
}

impl std::fmt::Debug for FileKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FileKey(..)")
    }
}

/// Every file of the scan by `(root index, relative path)`. Lives in the
/// engine; an extractor reaches it only through [`FileInput::resolve_relative`].
#[derive(Debug, Default)]
pub(in crate::engine) struct FileTable {
    keys: HashMap<(usize, String), FileKey>,
}

impl FileTable {
    pub(in crate::engine) fn insert(&mut self, root_index: usize, rel: String, key: FileKey) {
        self.keys.insert((root_index, rel), key);
    }
}

/// The relative path `reference` names from the directory `dirs`, or `None`
/// when it is absolute, leaves the root or is malformed.
fn join_reference(dirs: &[String], reference: &str) -> Option<String> {
    if reference.is_empty()
        || reference.len() > 512
        || reference.contains(['\0', ':'])
        || reference.starts_with(['/', '\\'])
    {
        return None;
    }
    let mut parts: Vec<&str> = dirs.iter().map(String::as_str).collect();
    for segment in reference.split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// True when the directory chain `dirs` is exactly what the pattern
/// `segments` describes: `*` inside a segment matches any run of characters
/// but not a `/`, and a `**` segment matches any number of directories.
fn glob_dirs(dirs: &[&str], segments: &[&str]) -> bool {
    match segments.split_first() {
        None => dirs.is_empty(),
        Some((&"**", rest)) => (0..=dirs.len()).any(|skip| glob_dirs(&dirs[skip..], rest)),
        Some((segment, rest)) => dirs
            .split_first()
            .is_some_and(|(dir, tail)| glob_segment(segment, dir) && glob_dirs(tail, rest)),
    }
}

fn glob_segment(pattern: &str, text: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let tail: Vec<&str> = parts.collect();
    let Some((last, middle)) = tail.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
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

    pub(crate) fn coordinate(
        &self,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
        declared_in_scan: bool,
    ) -> Coordinate {
        Coordinate::mint(&self.ids, system, namespace, name, declared_in_scan)
    }

    pub(crate) fn foreign_coordinate(
        &self,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
    ) -> Coordinate {
        Coordinate::mint_foreign(&self.ids, system, namespace, name)
    }

    pub(crate) fn purl(
        &self,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
        declared_in_scan: bool,
        foreign: bool,
    ) -> Option<Purl> {
        Purl::mint(
            &self.ids,
            system,
            namespace,
            name,
            declared_in_scan,
            foreign,
        )
    }
}

#[derive(Debug, Clone)]
pub struct FileInput {
    pub(in crate::engine) minter: Minter,
    pub(in crate::engine) table: Arc<FileTable>,
    pub(in crate::engine) key: FileKey,
    pub(in crate::engine) order: PathOrder,
    pub(in crate::engine) id: Option<Ident>,
    pub(in crate::engine) dirs: Vec<String>,
    pub(in crate::engine) name: String,
    pub(in crate::engine) language: Option<LanguageType>,
    pub(in crate::engine) encoding: Option<Encoding>,
    pub(in crate::engine) line_endings: Option<LineEnding>,
    pub(in crate::engine) origin: Origin,
    pub(in crate::engine) gitignored: bool,
    pub(in crate::engine) nested: bool,
    pub(in crate::engine) in_build_scope: bool,
    pub(in crate::engine) root_has_product: bool,
    pub(in crate::engine) size_bytes: u64,
    pub(in crate::engine) content: Content,
    pub(in crate::engine) syntax: SyntaxCache,
}

/// The last syntax tree parsed from a file's text, with its grammar, so the
/// extractors that read one file with one grammar parse it once. A clone
/// starts empty.
#[derive(Default)]
pub(in crate::engine) struct SyntaxCache(
    Mutex<Option<(tree_sitter::Language, Option<tree_sitter::Tree>)>>,
);

impl Clone for SyntaxCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for SyntaxCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SyntaxCache(..)")
    }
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

    /// Where the file's path relative to its root sorts among all files. An
    /// opaque key for ordering; the path cannot be read back from it.
    pub fn path_order(&self) -> PathOrder {
        self.order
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

    /// A `.gitignore` matches the file and git does not track it.
    pub fn is_gitignored(&self) -> bool {
        self.gitignored
    }

    /// Inside another project's repository. Only an extractor that lists such
    /// files is given one; see `Extractor::lists_nested`.
    pub fn is_nested(&self) -> bool {
        self.nested
    }

    /// Not one of the scanned repository's own files: ignored, or inside
    /// another project's repository. Listed, never read.
    pub fn is_foreign(&self) -> bool {
        self.gitignored || self.nested
    }

    /// False when the engine's prepass found this C# file under an explicit,
    /// unconditional legacy project compile list that omits it. True for every
    /// other file, including SDK projects, conditional or wildcard lists and
    /// missing or incomplete project data. A scope hint, never a verified
    /// build result.
    pub fn in_build_scope(&self) -> bool {
        self.in_build_scope
    }

    /// Whether the file's scan root holds a program outside the directories of
    /// tools and scripts. When it does not, what those directories hold is the
    /// product itself.
    pub fn root_has_product(&self) -> bool {
        self.root_has_product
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
            Content::Minified(_) | Content::Skipped(_) => None,
        }
    }

    /// [`text`](Self::text), and also the text of a minified file. For
    /// searching, never for measuring: a minified file is skipped in coverage.
    pub fn searchable_text(&self) -> Option<&str> {
        match &self.content {
            Content::Text(text) | Content::Minified(text) => Some(text),
            Content::Skipped(_) => None,
        }
    }

    /// The syntax tree of [`text`](Self::text) read with `grammar`: from
    /// `parse` on the first call for that grammar, shared after. `None` when
    /// the file has no text or `parse` gave up (and it is not asked again).
    pub fn syntax_tree(
        &self,
        grammar: &tree_sitter::Language,
        parse: impl FnOnce(&tree_sitter::Language, &str) -> Option<tree_sitter::Tree>,
    ) -> Option<tree_sitter::Tree> {
        let text = self.text()?;
        let mut cached = self.syntax.0.lock().unwrap_or_else(|e| e.into_inner());
        match &*cached {
            Some((cached_grammar, tree)) if cached_grammar == grammar => tree.clone(),
            _ => {
                let tree = parse(grammar, text);
                *cached = Some((grammar.clone(), tree.clone()));
                tree
            }
        }
    }

    pub fn skip_reason(&self) -> Option<SkipReason> {
        match &self.content {
            Content::Skipped(reason) => Some(*reason),
            Content::Minified(_) => Some(SkipReason::Minified),
            Content::Text(_) => None,
        }
    }

    /// This file's own key, for relating it to files that resolve to it.
    pub fn key(&self) -> FileKey {
        self.key
    }

    /// The file `reference` names, read as a path relative to this file's
    /// directory (`..` and either slash allowed), when it exists in the same
    /// scan root. The answer is an opaque [`FileKey`], never a path: this is
    /// how an extractor follows a `relativePath` or a module include from one
    /// manifest to another. `None` for a missing file, an absolute path or a
    /// path that leaves the root. A directory is not a file, so a reference to
    /// one is `None`; try the manifest name inside it.
    pub fn resolve_relative(&self, reference: &str) -> Option<FileKey> {
        let rel = join_reference(&self.dirs, reference)?;
        self.table.keys.get(&(self.minter.root_index, rel)).copied()
    }

    /// The files named `file_name` in the directories a workspace pattern
    /// names, read relative to this file's directory: `packages/*` is the
    /// `file_name` of each direct subdirectory of `packages`, `apps/**` of every
    /// directory at or below `apps`, `tools/cli` of that one directory. The
    /// answers are opaque [`FileKey`]s of files that exist in the same scan
    /// root, in file order. A pattern that is absolute, leaves the root or
    /// negates (`!x`) matches nothing.
    pub fn resolve_pattern(&self, pattern: &str, file_name: &str) -> Vec<FileKey> {
        let pattern = pattern.trim();
        if pattern.is_empty()
            || pattern.len() > 256
            || pattern.starts_with(['!', '/', '\\'])
            || pattern.contains(['\0', ':'])
            || file_name.contains(['/', '\\'])
        {
            return Vec::new();
        }
        let mut base: Vec<&str> = self.dirs.iter().map(String::as_str).collect();
        let mut segments: Vec<&str> = Vec::new();
        for segment in pattern.split(['/', '\\']) {
            match segment {
                "" | "." => {}
                ".." => {
                    if segments.pop().is_none() && base.pop().is_none() {
                        return Vec::new();
                    }
                }
                other => segments.push(other),
            }
        }
        if segments.len() > 16 || segments.iter().filter(|s| **s == "**").count() > 2 {
            return Vec::new();
        }
        let mut found: Vec<FileKey> = self
            .table
            .keys
            .iter()
            .filter(|((root, _), _)| *root == self.minter.root_index)
            .filter(|((_, rel), _)| {
                let parts: Vec<&str> = rel.split('/').collect();
                let Some((name, dirs)) = parts.split_last() else {
                    return false;
                };
                *name == file_name
                    && dirs.starts_with(&base)
                    && glob_dirs(&dirs[base.len()..], &segments)
            })
            .map(|(_, key)| *key)
            .collect();
        found.sort_by_key(|key| key.0);
        found
    }

    /// The file name without its last extension (`log4j-1.2.17` for
    /// `log4j-1.2.17.jar`), for reading data the name encodes, such as an
    /// artifact and version. Reading is not emitting: nothing derived from it
    /// reaches the Report except through a vetted type (`Scan::coordinate`,
    /// `Version::parse`).
    pub fn file_stem(&self) -> &str {
        match self.name.rsplit_once('.') {
            Some((stem, _)) if !stem.is_empty() => stem,
            _ => &self.name,
        }
    }

    /// True when the file name equals `name` exactly (`has_name("pom.xml")`).
    pub fn has_name(&self, name: &str) -> bool {
        self.name == name
    }

    /// The file name in lowercase, for matching names that differ in case
    /// (`Web.config`, `web.config`). Reading it is not emitting it.
    pub fn name_lowercase(&self) -> String {
        self.name.to_lowercase()
    }

    /// True when the file extension equals `extension`, ignoring case and the
    /// leading dot (`has_extension("csproj")`).
    pub fn has_extension(&self, extension: &str) -> bool {
        let wanted = extension.trim_start_matches('.');
        self.name
            .rsplit_once('.')
            .is_some_and(|(stem, ext)| !stem.is_empty() && ext.eq_ignore_ascii_case(wanted))
    }

    /// The names of the directories above the file within its scan root,
    /// outermost first. Reading is not emitting: a language reads a package's
    /// dotted name from them, and the name reaches the Report only as an
    /// entity identifier.
    pub fn dir_names(&self) -> &[String] {
        &self.dirs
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
        Self::for_test_in(&[path], path, text)
    }

    /// A text file in a tree whose files are `tree` (relative paths), for
    /// tests that follow references between files.
    pub fn for_test_in(tree: &[&str], path: &str, text: &str) -> Self {
        let mut table = FileTable::default();
        for (index, file) in tree.iter().enumerate() {
            table.insert(0, (*file).to_string(), FileKey::new(index));
        }
        let key = tree
            .iter()
            .position(|file| *file == path)
            .map(FileKey::new)
            .expect("path is in the tree");
        let mut dirs: Vec<String> = path.split('/').map(String::from).collect();
        let name = dirs.pop().expect("path has a name");
        let privacy =
            super::privacy::Privacy::new(super::privacy::PrivacyLevel::Aggregate, false, Some("t"))
                .unwrap();
        Self {
            table: Arc::new(table),
            key,
            minter: Minter {
                ids: Arc::new(Identifiers::new(privacy)),
                root_index: 0,
                rel: path.to_string(),
            },
            order: PathOrder::new(0),
            id: None,
            dirs,
            name,
            language: LanguageType::from_path(path, &tokei::Config::default()),
            encoding: Some(Encoding::Utf8),
            line_endings: Some(super::classify::line_ending(text)),
            origin: Origin::FirstParty,
            gitignored: false,
            nested: false,
            in_build_scope: true,
            root_has_product: true,
            size_bytes: text.len() as u64,
            content: Content::Text(text.to_string()),
            syntax: SyntaxCache::default(),
        }
    }
}
