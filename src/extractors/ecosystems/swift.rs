//! Swift: Apple frameworks, server and app libraries by import and by declared
//! package, plus a few Swift-specific constructs.
//!
//! Source is read with `tree-sitter-swift`, so a name in a comment or a string
//! is not a hit. A library is decided by [`indicator_for`] on the exact module
//! of an `import`, and on the exact repository name a `Package.swift` depends
//! on (read by `manifests::swift`), never by prefix. Only `Firebase*` modules
//! match by prefix.

use std::collections::BTreeMap;

use tree_sitter::Node;

use super::ml;
use crate::extract::{Failure, FileInput};
use crate::extractors::manifests;
use crate::extractors::parse::syntax_tree;
use crate::report::{MlFramework, SwiftCount, SwiftFacts, SwiftIndicator};

pub(super) type Found = super::Found<SwiftIndicator, (), (), SwiftCount>;

pub(super) fn fold(found: Found, facts: &mut SwiftFacts) {
    super::fold(
        found,
        &mut facts.source_files,
        &mut facts.indicators,
        &mut BTreeMap::new(),
        &mut BTreeMap::new(),
        &mut facts.counts,
    );
}

fn is_source(file: &FileInput) -> bool {
    file.has_extension("swift") && !manifests::swift::is_manifest(file)
}

pub(super) fn wants(file: &FileInput) -> bool {
    is_source(file) || manifests::swift::is_manifest(file)
}

pub(super) fn read(file: &FileInput, text: &str) -> Result<Found, Failure> {
    let mut found = Found::new(is_source(file));
    if is_source(file) {
        let grammar = tree_sitter_swift::LANGUAGE.into();
        let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
        let root = tree.root_node();
        found.syntax_errors = root.has_error();
        walk(root, text.as_bytes(), &mut found);
    } else {
        for name in manifests::swift::dependency_names(text) {
            if name.starts_with("mlx-swift") {
                found.ml(Some(MlFramework::Mlx));
            }
            if let Some(indicator) = package_indicator(&name) {
                found.evidence(indicator, 1);
            }
        }
    }
    Ok(found)
}

/// The indicator an imported module gives.
fn indicator_for(module: &str) -> Option<SwiftIndicator> {
    use SwiftIndicator as I;
    Some(match module {
        "SwiftUI" => I::SwiftUi,
        "UIKit" => I::Uikit,
        "AppKit" => I::Appkit,
        "Combine" => I::Combine,
        "SwiftData" => I::Swiftdata,
        "CoreData" => I::Coredata,
        "Vapor" => I::Vapor,
        "ComposableArchitecture" => I::ComposableArchitecture,
        "RxSwift" | "RxCocoa" => I::Rxswift,
        "Alamofire" => I::Alamofire,
        "Realm" | "RealmSwift" => I::Realm,
        "GRDB" => I::Grdb,
        "Kingfisher" => I::Kingfisher,
        "SnapKit" => I::Snapkit,
        m if m.starts_with("Firebase") => I::Firebase,
        _ => return None,
    })
}

/// The indicator a declared package gives, by its lower case repository name.
fn package_indicator(name: &str) -> Option<SwiftIndicator> {
    use SwiftIndicator as I;
    Some(match name.to_ascii_lowercase().as_str() {
        "vapor" => I::Vapor,
        "swift-composable-architecture" => I::ComposableArchitecture,
        "rxswift" => I::Rxswift,
        "alamofire" => I::Alamofire,
        "realm-swift" | "realm-cocoa" => I::Realm,
        "firebase-ios-sdk" => I::Firebase,
        "grdb.swift" => I::Grdb,
        "kingfisher" => I::Kingfisher,
        "snapkit" => I::Snapkit,
        _ => return None,
    })
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn import(node: Node<'_>, source: &[u8], found: &mut Found) {
    let mut cursor = node.walk();
    let Some(path) = node
        .children(&mut cursor)
        .find(|c| c.kind() == "identifier")
    else {
        return;
    };
    let top = text(path, source).split('.').next().unwrap_or("");
    found.ml(ml::swift(top));
    if let Some(indicator) = indicator_for(top) {
        found.evidence(indicator, 1);
    }
}

fn is_async(node: Node<'_>, source: &[u8]) -> bool {
    let mut cursor = node.walk();
    let found = node
        .children(&mut cursor)
        .take_while(|c| c.kind() != "function_body")
        .any(|c| c.kind() == "async" || (!c.is_named() && text(c, source) == "async"));
    found
}

fn is_force_try(node: Node<'_>, source: &[u8]) -> bool {
    let mut cursor = node.walk();
    let found = node
        .children(&mut cursor)
        .take_while(|c| c.kind() != "call_expression")
        .any(|c| c.kind().contains("try") && text(c, source).ends_with('!'));
    found
}

fn walk(root: Node<'_>, source: &[u8], found: &mut Found) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "import_declaration" => import(node, source, found),
            "class_declaration" => {
                found.count(SwiftCount::Types, 1);
                if node
                    .child_by_field_name("declaration_kind")
                    .is_some_and(|k| k.kind() == "actor")
                {
                    found.count(SwiftCount::Actors, 1);
                }
            }
            "protocol_declaration" => found.count(SwiftCount::Types, 1),
            "function_declaration" | "protocol_function_declaration" => {
                if is_async(node, source) {
                    found.count(SwiftCount::AsyncFunctions, 1);
                }
            }
            "await_expression" => found.count(SwiftCount::Awaits, 1),
            "postfix_expression" => {
                let mut cursor = node.walk();
                if node.children(&mut cursor).any(|c| c.kind() == "bang") {
                    found.count(SwiftCount::ForceUnwraps, 1);
                }
            }
            "try_expression" => {
                if is_force_try(node, source) {
                    found.count(SwiftCount::ForceTries, 1);
                }
            }
            "attribute" => {
                if text(node, source)
                    .trim_start_matches('@')
                    .starts_with("objc")
                {
                    found.count(SwiftCount::ObjcAttributes, 1);
                }
            }
            "comment" | "multiline_comment" => continue,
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
