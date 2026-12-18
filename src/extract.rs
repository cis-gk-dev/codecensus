//! The Extractor seam.
//!
//! An extractor reads the scan roots and fills its own section(s) of the
//! Report. The core knows nothing about ecosystems: to add one, implement
//! [`Extractor`] and list it in [`registry`]. Nothing else changes.

use std::error::Error;
use std::path::{Path, PathBuf};

use crate::inventory::InventoryExtractor;
use crate::privacy::{Ident, Identifiers, Privacy, PrivacyLevel};
use crate::report::Report;

/// Everything an extractor may see. Extractors only read inside `roots`.
///
/// Identifiers come only from [`Context::ident`] and [`Context::root_ident`].
/// `Ident` has no public constructor, so an extractor cannot put a raw path or
/// name in the Report. Both return `None` in `aggregate`: emit distributions
/// and totals there, and build per-entity records only from a `Some`.
pub struct Context {
    pub roots: Vec<PathBuf>,
    identifiers: Identifiers,
}

impl Context {
    pub fn new(roots: Vec<PathBuf>, privacy: Privacy) -> Self {
        Self {
            roots,
            identifiers: Identifiers::new(privacy),
        }
    }

    pub fn privacy_level(&self) -> PrivacyLevel {
        self.identifiers.level()
    }

    /// Identifier for a path under one of the scan roots.
    pub fn ident(&self, path: &Path) -> Option<Ident> {
        self.identifiers.ident(&self.roots, path)
    }

    /// Identifier for the scan root at `index`.
    pub fn root_ident(&self, index: usize) -> Option<Ident> {
        self.identifiers.root_ident(&self.roots, index)
    }
}

pub type ExtractResult = Result<(), Box<dyn Error + Send + Sync>>;

/// `Send + Sync` so later tickets can run extractors in parallel.
pub trait Extractor: Send + Sync {
    /// Stable name, used for diagnostics and later for coverage entries.
    fn name(&self) -> &'static str;

    /// Fill this extractor's section(s) of `report`.
    fn extract(&self, ctx: &Context, report: &mut Report) -> ExtractResult;
}

/// All extractors, in run order.
pub fn registry() -> Vec<Box<dyn Extractor>> {
    vec![Box::new(InventoryExtractor)]
}
