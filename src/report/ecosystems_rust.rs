//! The Rust part of the `ecosystems` section, in the shape the other
//! languages have: `indicators` and `counts`. Every key is a closed enum; the
//! numbers are counts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems::Tally;

/// Rust facts. Every map key comes from a fixed vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct RustFacts {
    /// First-party `.rs` files read.
    pub source_files: u64,
    /// Frameworks and libraries found. Key is the indicator; value is the
    /// files that show it and the evidence count.
    pub indicators: BTreeMap<RustIndicator, Tally>,
    /// Counts of declarations and constructs.
    pub counts: BTreeMap<RustCount, u64>,
}

/// A Rust framework or library. A crate is recognized from `use` paths, from
/// a path to it written in an expression, type or attribute
/// (`tokio::spawn`, `#[tokio::main]`) and from `[dependencies]`,
/// `[dev-dependencies]`, `[build-dependencies]` and `[workspace.dependencies]`
/// in a `Cargo.toml`, by exact crate name, with `-` and `_` the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RustIndicator {
    /// `tokio`: the async runtime.
    Tokio,
    /// `actix-web`.
    ActixWeb,
    /// `axum`.
    Axum,
    /// `rocket`.
    Rocket,
    /// `warp`.
    Warp,
    /// `serde`, `serde_json` and `serde_derive`.
    Serde,
    /// `clap` and `clap_derive`.
    Clap,
    /// `tauri` and `tauri-build`.
    Tauri,
    /// `bevy` and the `bevy_*` crates.
    Bevy,
    /// `wasm-bindgen`, `wasm-bindgen-futures`, `js-sys` and `web-sys`.
    WasmBindgen,
}

/// A countable Rust construct. The counts are of syntax nodes, so a use inside
/// a macro invocation, whose arguments are not parsed, is not counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RustCount {
    /// `unsafe { }` blocks.
    UnsafeBlocks,
    /// `unsafe fn` declarations and `unsafe impl` and `unsafe trait` items.
    UnsafeItems,
    /// Calls of a method named `unwrap`.
    Unwraps,
    /// Calls of a method named `expect`.
    Expects,
    /// `async fn` declarations.
    AsyncFunctions,
    /// `.await` expressions.
    Awaits,
    /// Struct, enum, union and trait declarations.
    Types,
}
