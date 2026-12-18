//! The Extractor seam.
//!
//! An extractor reads the scan roots and fills its own section(s) of the
//! Report. The core knows nothing about ecosystems: to add one, implement
//! [`Extractor`] and list it in [`registry`]. Nothing else changes.

use std::error::Error;
use std::path::PathBuf;

use crate::inventory::InventoryExtractor;
use crate::report::Report;

/// Everything an extractor may see. Extractors only read inside `roots`.
///
/// Privacy hook point (#9): identifier mapping (hashed, aggregate, plain)
/// will be added here, so extractors cannot emit an identifier without it.
pub struct Context {
    pub roots: Vec<PathBuf>,
}

pub type ExtractResult = Result<(), Box<dyn Error + Send + Sync>>;

pub trait Extractor {
    /// Stable name, used for diagnostics and later for coverage entries.
    fn name(&self) -> &'static str;

    /// Fill this extractor's section(s) of `report`.
    fn extract(&self, ctx: &Context, report: &mut Report) -> ExtractResult;
}

/// All extractors, in run order.
pub fn registry() -> Vec<Box<dyn Extractor>> {
    vec![Box::new(InventoryExtractor)]
}
