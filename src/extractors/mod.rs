//! The extractors that ship in v1. Each file here is one extractor.
//!
//! Code in this folder is the untrusted side of the privacy boundary: it may
//! import `crate::extract` and `crate::report` and nothing from the engine,
//! `std::fs` or `std::path`, `Privacy` or `crate::scan`, and may not use
//! `unsafe` (the module forbids it). `tests/boundary.rs` enforces that.

#![forbid(unsafe_code)]

use crate::extract::Registry;

pub mod clones;
mod component;
pub mod ecosystems;
pub mod graph;
#[cfg(test)]
mod growth_tests;
pub mod inventory;
pub mod invisible;
mod jsonc;
mod locales;
pub mod manifests;
pub mod metrics;
mod parse;
mod role;
mod rust_use;
pub mod secrets;
mod sql;
pub mod targets;
pub mod testing;
pub mod text;
pub mod tokens;
pub mod touchpoints;
pub(in crate::extractors) mod yaml;

/// All extractors, in finish order.
pub fn registry() -> Registry {
    let mut registry = Registry::default();
    registry.product_test(role::is_product_program);
    registry.register(inventory::InventoryExtractor);
    registry.register(tokens::TokensExtractor);
    registry.register(metrics::MetricsExtractor);
    registry.register(graph::GraphExtractor);
    registry.register(manifests::ManifestsExtractor);
    registry.register(ecosystems::EcosystemsExtractor);
    registry.register(clones::ClonesExtractor::default());
    registry.register(invisible::InvisibleLogicExtractor);
    registry.register(testing::TestingExtractor);
    registry.register(text::TextExtractor);
    registry.register(secrets::SecretsExtractor);
    registry.register(touchpoints::TouchpointsExtractor);
    registry.register(targets::TargetsExtractor);
    registry
}
