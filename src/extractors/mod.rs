//! The extractors that ship in v1. Each file here is one extractor.
//!
//! Code in this folder is the untrusted side of the privacy boundary: it may
//! import `crate::extract` and `crate::report` and nothing from the engine,
//! `std::fs` or `std::path`. `tests/boundary.rs` enforces that.

use crate::extract::Registry;

pub mod inventory;

/// All extractors, in finish order.
pub fn registry() -> Registry {
    let mut registry = Registry::default();
    registry.register(inventory::InventoryExtractor);
    registry
}
