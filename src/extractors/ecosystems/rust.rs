//! Rust: frameworks and libraries, and a few constructs worth counting.
//!
//! Source is read with `tree-sitter-rust`, so a name in a comment or a string
//! is not a hit. A crate is decided by [`indicator_for`] on the exact crate
//! name, with `-` and `_` the same, never by prefix, except the `bevy_*` family.
//! The name comes from the first segment of a `use` path, of any path written
//! in an expression, type or attribute (`tokio::spawn`, `#[tokio::main]`), and
//! of a `Cargo.toml` dependency in any section. Each such path or dependency
//! is one piece of evidence.
//!
//! The counts are of syntax nodes: `unsafe` blocks, `unsafe fn`, `unsafe impl`
//! and `unsafe trait`, method calls named `unwrap` and `expect`, `async fn`,
//! `.await` and type declarations. The arguments of a macro invocation are not
//! parsed by the grammar, so none of these is seen inside one.

use tree_sitter::Node;

use super::ml;
use crate::extract::{Failure, FileInput};
use crate::extractors::manifests::cargo;
use crate::extractors::parse::syntax_tree;
use crate::extractors::rust_use;
use crate::report::{RustCount, RustFacts, RustIndicator};

pub(super) type Found = super::Found<RustIndicator, (), (), RustCount>;

pub(super) fn fold(found: Found, facts: &mut RustFacts) {
    super::fold(
        found,
        &mut facts.source_files,
        &mut facts.indicators,
        &mut std::collections::BTreeMap::new(),
        &mut std::collections::BTreeMap::new(),
        &mut facts.counts,
    );
}

fn is_source(file: &FileInput) -> bool {
    file.has_extension("rs")
}

pub(super) fn wants(file: &FileInput) -> bool {
    is_source(file) || file.has_name("Cargo.toml")
}

pub(super) fn read(file: &FileInput, text: &str) -> Result<Found, Failure> {
    let mut found = Found::new(is_source(file));
    if is_source(file) {
        let tree =
            syntax_tree(file, &tree_sitter_rust::LANGUAGE.into()).ok_or_else(Failure::parse)?;
        let root = tree.root_node();
        found.syntax_errors = root.has_error();
        walk(root, text.as_bytes(), &mut found);
    } else {
        for name in cargo::names(text) {
            found.ml(ml::cargo(&name));
            if let Some(indicator) = indicator_for(&name) {
                found.evidence(indicator, 1);
            }
        }
    }
    Ok(found)
}

/// The indicator an exact crate name gives.
fn indicator_for(name: &str) -> Option<RustIndicator> {
    use RustIndicator as I;
    let name = name.replace('-', "_");
    Some(match name.as_str() {
        "tokio" => I::Tokio,
        "actix_web" => I::ActixWeb,
        "axum" => I::Axum,
        "rocket" => I::Rocket,
        "warp" => I::Warp,
        "serde" | "serde_json" | "serde_derive" => I::Serde,
        "clap" | "clap_derive" => I::Clap,
        "tauri" | "tauri_build" => I::Tauri,
        "bevy" => I::Bevy,
        n if n.starts_with("bevy_") => I::Bevy,
        "wasm_bindgen" | "wasm_bindgen_futures" | "js_sys" | "web_sys" => I::WasmBindgen,
        _ => return None,
    })
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// The leftmost segment of `a::b::c`, when it is a plain name.
fn leftmost(node: Node<'_>, source: &[u8]) -> Option<String> {
    let mut current = node;
    while matches!(
        current.kind(),
        "scoped_identifier" | "scoped_type_identifier"
    ) {
        current = current.child_by_field_name("path")?;
    }
    (current.kind() == "identifier").then(|| text(current, source).to_string())
}

fn has_keyword(node: Node<'_>, keyword: &str) -> bool {
    let mut cursor = node.walk();
    let found = node.children(&mut cursor).any(|c| c.kind() == keyword);
    found
}

fn walk(root: Node<'_>, source: &[u8], found: &mut Found) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "use_declaration" => {
                if let Some(argument) = node.child_by_field_name("argument") {
                    for leaf in rust_use::leaves(argument, source) {
                        found.ml(leaf.segments.first().and_then(|s| ml::cargo(s)));
                        if let Some(indicator) =
                            leaf.segments.first().and_then(|s| indicator_for(s))
                        {
                            found.evidence(indicator, 1);
                        }
                    }
                }
                continue;
            }
            "extern_crate_declaration" => {
                if let Some(indicator) = node
                    .child_by_field_name("name")
                    .and_then(|n| indicator_for(text(n, source)))
                {
                    found.evidence(indicator, 1);
                }
                continue;
            }
            "scoped_identifier" | "scoped_type_identifier" => {
                let first = leftmost(node, source);
                found.ml(first.as_deref().and_then(ml::cargo));
                if let Some(indicator) = first.and_then(|n| indicator_for(&n)) {
                    found.evidence(indicator, 1);
                }
                continue;
            }
            "unsafe_block" => found.count(RustCount::UnsafeBlocks, 1),
            "function_item" => {
                let mut cursor = node.walk();
                let modifiers = node
                    .children(&mut cursor)
                    .find(|c| c.kind() == "function_modifiers");
                if let Some(modifiers) = modifiers {
                    if has_keyword(modifiers, "unsafe") {
                        found.count(RustCount::UnsafeItems, 1);
                    }
                    if has_keyword(modifiers, "async") {
                        found.count(RustCount::AsyncFunctions, 1);
                    }
                }
            }
            "impl_item" | "trait_item" => {
                if has_keyword(node, "unsafe") {
                    found.count(RustCount::UnsafeItems, 1);
                }
                if node.kind() == "trait_item" {
                    found.count(RustCount::Types, 1);
                }
            }
            "struct_item" | "enum_item" | "union_item" => found.count(RustCount::Types, 1),
            "await_expression" => found.count(RustCount::Awaits, 1),
            "call_expression" => {
                let method = node
                    .child_by_field_name("function")
                    .filter(|f| f.kind() == "field_expression")
                    .and_then(|f| f.child_by_field_name("field"));
                match method.map(|m| text(m, source)) {
                    Some("unwrap") => found.count(RustCount::Unwraps, 1),
                    Some("expect") => found.count(RustCount::Expects, 1),
                    _ => {}
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

#[cfg(test)]
pub(super) fn read_for_test(path: &str, text: &str) -> Found {
    let file = FileInput::for_test(path, text);
    read(&file, text).expect("reads")
}
