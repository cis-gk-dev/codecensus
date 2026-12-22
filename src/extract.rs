//! The Extractor seam.
//!
//! The engine walks the scan roots once, classifies each file and hands every
//! extractor a privacy-safe [`FileInput`]. An extractor turns one file into a
//! `Partial` (in parallel with other files, so it must be `Send + Sync`) and
//! folds all partials into its section of the Report in [`Extractor::finish`].
//! Partials arrive in a fixed file order, so the merged output is the same on
//! every run however the threads interleave.
//!
//! The core knows nothing about ecosystems. To add one, implement
//! [`Extractor`] and register it in `extractors::registry`. Nothing else
//! changes.
//!
//! # What an extractor cannot do
//!
//! - It gets no path, no file handle and no `Privacy`. `FileInput` has no
//!   public constructor and exposes only an [`Ident`], name predicates, the
//!   file stem (to read data a name encodes, such as `log4j-1.2.17`) and
//!   [`FileInput::resolve_relative`], which answers with an opaque [`FileKey`]
//!   for a file that exists, never a path. Reading a name is not emitting it:
//!   the Report types still cannot hold it.
//! - It cannot mint an `Ident` directly: the minting type is private to the
//!   engine. The one way to get an identifier for a type or function inside a
//!   file is [`FileInput::entity_id`], which the engine salts like every other
//!   identifier (`None` in `aggregate`). [`Scan::entity_id`] does the same in
//!   `finish` for entities no one file owns (packages, external targets).
//! - It cannot reach `Report::meta`, the only free-text fields. `finish` gets
//!   [`Sections`], a borrow of the section fields alone, and an extractor cannot
//!   build one. The only path-derived value it can see is [`PathOrder`], a rank.
//! - A package coordinate is a [`Coordinate`], built only by
//!   [`Scan::coordinate`]: named in clear only when the exact (group, artifact)
//!   pair is a row of the engine's catalog (or in `plain`), and then with the
//!   catalog's own text, never the caller's; else an [`Ident`]. A [`Version`] passes a strict
//!   grammar, a version constraint (npm, composer, NuGet) is read by [`Spec::parse`] into
//!   numbers or a status, and a repository URL reduces to a [`RegistryKind`].
//! - Every type reachable from `Sections` is built from numbers, field-less
//!   enums, an [`Ident`], or a vocabulary type whose payload sits in a private
//!   field (`LanguageKey` wraps a tokei `LanguageType`; `ExtensionToken` holds an
//!   index into a fixed list). Extractor code has no safe public constructor
//!   that puts a string from the scanned tree into a Report type.
//!
//! # Threat model
//!
//! The type system makes it impossible for extractor code to emit raw path or
//! name text through the Report types, by accident or through any safe public
//! constructor. That is the whole claim. Out of scope, and covered by code
//! review: deliberately encoding data into numeric fields (a covert channel no
//! type can close), `unsafe` code (forbidden in extractors), and
//! reflection-like tricks. A review finding that needs one of these is not a
//! finding against this boundary.
//!
//! `tests/boundary.rs` also fails the build if extractor source imports
//! `std::fs`, `std::path` or engine internals.
//!
//! ```compile_fail
//! // The engine, and the minting `Identifiers` in it, are private.
//! use codecensus::engine::privacy::Identifiers;
//! ```
//!
//! ```compile_fail
//! // Only the engine can build the minter behind `Scan::entity_id`.
//! let _ = codecensus::extract::ScanMinter::new;
//! ```
//!
//! ```compile_fail
//! // `Sections` has no `meta`, so `finish` cannot write free text there.
//! fn leak(report: &mut codecensus::report::Sections) {
//!     report.meta.generated_at = String::from("secret/path");
//! }
//! ```
//!
//! ```compile_fail
//! // `Sections` has a private field: no struct literal outside `Report::sections`.
//! let _ = codecensus::report::Sections { coverage: todo!(), inventory: todo!(), tokens: todo!(), metrics: todo!(), graph: todo!(), dependencies: todo!(), runtimes: todo!(), ecosystems: todo!(), clones: todo!(), invisible_logic: todo!(), tests: todo!(), text: todo!(), secrets: todo!(), touchpoints: todo!(), infra: todo!() };
//! ```
//!
//! ```compile_fail
//! // `FileInput` has no path accessor.
//! fn leak(file: &codecensus::extract::FileInput) -> String {
//!     file.rel_path().to_string()
//! }
//! ```
//!
//! ```compile_fail
//! // `FileInput` has no public constructor and no public fields.
//! let _ = codecensus::extract::FileInput { name: String::new() };
//! ```

use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};

pub use crate::engine::coords::{
    Coordinate, PackageSystem, Purl, RegistryKind, Version, Visibility,
};
pub use crate::engine::input::{FileInput, FileKey, PathOrder, ScanMinter};
pub use crate::engine::privacy::{Ident, PrivacyLevel};
pub use crate::engine::ranges::{target_framework, Bounds, Dialect, Framework, Spec};
pub use crate::engine::vocab::{EntityKind, ScanEntityKind};
use crate::report::{FailureKind, Origin, Sections};

/// A file-level failure. Only the kind is recorded; a message could carry a
/// path or source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failure(pub(crate) FailureKind);

impl Failure {
    pub fn io() -> Self {
        Self(FailureKind::Io)
    }

    pub fn parse() -> Self {
        Self(FailureKind::Parse)
    }

    pub fn internal() -> Self {
        Self(FailureKind::Internal)
    }
}

/// How far an extractor reads a file. Drives the `parsed` vs `counted_only`
/// coverage status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// Counts and classification only.
    Counts,
    /// Parses the content into structure.
    Parses,
}

/// Scan-wide facts available when an extractor folds its partials.
pub struct Scan {
    pub privacy: PrivacyLevel,
    /// One identifier per scan root, in command-line order. Empty in `aggregate`.
    pub roots: Vec<Ident>,
    minter: ScanMinter,
}

impl Scan {
    pub(crate) fn new(privacy: PrivacyLevel, roots: Vec<Ident>, minter: ScanMinter) -> Self {
        Self {
            privacy,
            roots,
            minter,
        }
    }

    /// Mints the identifier of an entity that belongs to no single file: a
    /// package that many files declare, or a dependency target outside the
    /// scan. The same `kind` and `name` give the same identifier wherever it is
    /// asked for, so edges from different files meet at one node. `None` in
    /// `aggregate`. In `hashed` the name is salted into the hash and never
    /// appears in the Report. Extractors cannot mint any other way.
    pub fn entity_id(&self, kind: ScanEntityKind, name: &str) -> Option<Ident> {
        self.minter.entity_id(kind, name)
    }

    /// Mints the [`Coordinate`] of a dependency, plugin or artifact. The
    /// engine decides how it is written: in clear when the coordinate is in its
    /// catalog of public ones (an exact row, not a prefix; or in `plain`), else as a salted identifier
    /// (`hashed`) or not at all (`aggregate`). `declared_in_scan` says the
    /// namespace belongs to a project in the scan, which only ever hides the
    /// name. Extractors cannot build a `Coordinate` any other way.
    pub fn coordinate(
        &self,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
        declared_in_scan: bool,
    ) -> Coordinate {
        self.minter
            .coordinate(system, namespace, name, declared_in_scan)
    }

    /// Mints the [`Coordinate`] of a dependency whose version points at a
    /// source other than the public registry (an alias, a git URL, a path).
    /// The key is then only a local name: never public.
    pub fn foreign_coordinate(
        &self,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
    ) -> Coordinate {
        self.minter.foreign_coordinate(system, namespace, name)
    }

    /// Mints the [`Purl`] of a package a lockfile pins, with the same
    /// visibility rules as `coordinate`: a public catalog package is named in
    /// clear, `plain` names every package, `hashed` uses a salted identifier
    /// for anything else (private, workspace and path packages), and
    /// `aggregate` omits a package that is not public (`None`).
    /// `declared_in_scan` and `foreign` can only hide the name.
    pub fn purl(
        &self,
        system: PackageSystem,
        namespace: Option<&str>,
        name: &str,
        declared_in_scan: bool,
        foreign: bool,
    ) -> Option<Purl> {
        self.minter
            .purl(system, namespace, name, declared_in_scan, foreign)
    }
}

pub trait Extractor: Send + Sync + 'static {
    /// What one file contributes. Kept until `finish`, so keep it small.
    type Partial: Send + 'static;

    /// Stable name, for diagnostics.
    fn name(&self) -> &'static str;

    fn depth(&self) -> Depth {
        Depth::Counts
    }

    /// The files this extractor cares about. The default is readable
    /// first-party files: generated and vendored code stays out of main
    /// measurements unless an extractor opts in.
    fn wants(&self, file: &FileInput) -> bool {
        file.text().is_some() && file.origin() == Origin::FirstParty
    }

    /// Whether this extractor is given the files of another project's
    /// repository inside a scan root. They are never read and are not the
    /// scanned project's, so an extractor that counts by name or size must not
    /// see them. Only the inventory, which lists every file, says yes.
    fn lists_nested(&self) -> bool {
        false
    }

    /// Read one wanted file. Runs on any thread.
    fn extract(&self, file: &FileInput) -> Result<Self::Partial, Failure>;

    /// Fold the partials, in file order, into this extractor's section of
    /// `report`. Files whose `extract` failed are absent.
    fn finish(&self, partials: Vec<Self::Partial>, scan: &Scan, report: &mut Sections);

    /// True when the file parsed but its tree holds error nodes, so the partial
    /// covers only what parsed. Recorded in coverage as a syntax error; the
    /// file still counts as `parsed`. Return `Err(Failure::parse())` from
    /// `extract` instead when nothing could be parsed.
    fn has_syntax_errors(&self, _partial: &Self::Partial) -> bool {
        false
    }
}

/// Object-safe form of [`Extractor`], so one list can hold different `Partial`
/// types. Implemented for every `Extractor`; not for outside use.
pub(crate) trait Erased: Send + Sync {
    fn depth(&self) -> Depth;
    fn wants(&self, file: &FileInput) -> bool;
    /// The partial, and whether it came from a file with syntax errors.
    fn extract(&self, file: &FileInput) -> Result<(Box<dyn Any + Send>, bool), Failure>;
    fn finish(&self, partials: Vec<Box<dyn Any + Send>>, scan: &Scan, report: &mut Sections);
}

impl<E: Extractor> Erased for E {
    fn depth(&self) -> Depth {
        Extractor::depth(self)
    }

    fn wants(&self, file: &FileInput) -> bool {
        (!file.is_nested() || self.lists_nested()) && Extractor::wants(self, file)
    }

    /// A panic in an extractor fails that one file, not the scan.
    fn extract(&self, file: &FileInput) -> Result<(Box<dyn Any + Send>, bool), Failure> {
        match catch_unwind(AssertUnwindSafe(|| Extractor::extract(self, file))) {
            Ok(Ok(partial)) => {
                let errors = Extractor::has_syntax_errors(self, &partial);
                Ok((Box::new(partial), errors))
            }
            Ok(Err(failure)) => Err(failure),
            Err(_) => Err(Failure::internal()),
        }
    }

    fn finish(&self, partials: Vec<Box<dyn Any + Send>>, scan: &Scan, report: &mut Sections) {
        let partials = partials
            .into_iter()
            .map(|boxed| {
                *boxed
                    .downcast::<E::Partial>()
                    .expect("partial comes from the same extractor")
            })
            .collect();
        Extractor::finish(self, partials, scan, report);
    }
}

/// The extractors a scan runs, in finish order.
#[derive(Default)]
pub struct Registry {
    extractors: Vec<Box<dyn Erased>>,
    product: Option<fn(&FileInput) -> bool>,
}

impl Registry {
    pub fn register(&mut self, extractor: impl Extractor) {
        self.extractors.push(Box::new(extractor));
    }

    /// Sets the test for a program that is a product by its name alone. It runs
    /// before any file is read and decides `FileInput::root_has_product`.
    pub fn product_test(&mut self, test: fn(&FileInput) -> bool) {
        self.product = Some(test);
    }

    /// True as well when no test is set.
    pub(crate) fn is_product(&self, file: &FileInput) -> bool {
        self.product.is_none_or(|test| test(file))
    }

    pub(crate) fn extractors(&self) -> &[Box<dyn Erased>] {
        &self.extractors
    }
}
