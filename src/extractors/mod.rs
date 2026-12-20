//! The extractors that ship in v1. Each file here is one extractor.
//!
//! Code in this folder is the untrusted side of the privacy boundary: it may
//! import `crate::extract` and `crate::report` and nothing from the engine,
//! `std::fs` or `std::path`, `Privacy` or `crate::scan`, and may not use
//! `unsafe` (the module forbids it). `tests/boundary.rs` enforces that.

#![forbid(unsafe_code)]

use crate::extract::Registry;

pub mod clones;
pub mod ecosystems;
pub mod graph;
pub mod inventory;
pub mod invisible;
pub mod manifests;
pub mod metrics;
mod parse;
mod rust_use;
pub mod secrets;
pub mod testing;
pub mod text;
pub mod tokens;
pub mod touchpoints;
pub(in crate::extractors) mod yaml;

/// Stack that must be left before a walk steps one level deeper. It covers
/// one level of a walk plus everything that level calls without recursing:
/// tree-sitter accessors, string and map work, and the depth-capped type-name
/// helpers (the C# ones stop at 128 levels, a few dozen KiB). That is well
/// under 256 KiB, and a 2 MiB scan thread still uses seven eighths of its own
/// stack before the first switch.
const RED_ZONE: usize = 256 << 10;

/// Size of each heap stack segment `deeper` switches to: one default rayon
/// thread stack. A deep walk maps a segment per 1.75 MiB of stack it uses,
/// and a shallow file never maps one.
const SEGMENT: usize = 2 << 20;

/// Runs `f`, first moving to a fresh stack segment when less than
/// [`RED_ZONE`] is left. A syntax tree is as deep as the file is nested (a
/// 2 MiB `!!!...a` nests two million levels), so every function that recurses
/// along a tree wraps its body in this, and a deep file costs memory instead
/// of aborting the scan. `tests/stack_depth.rs` enforces that.
pub(in crate::extractors) fn deeper<R>(f: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(RED_ZONE, SEGMENT, f)
}

/// All extractors, in finish order.
pub fn registry() -> Registry {
    let mut registry = Registry::default();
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
    registry
}
