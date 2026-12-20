//! Swift: what the graph reads from a file, and how it resolves a module and a
//! type name.
//!
//! # What is read
//!
//! - Every `import` is an `import` edge from the file to the module it names:
//!   `import Foo`, `@testable import Foo`, `import struct Foo.Bar` (the module
//!   is `Foo`). Where it is written does not matter.
//! - A class, struct, enum, actor or protocol is a type, named as the metrics
//!   extractor names it: `Outer`, `Outer.Inner`, and `Name#2` for a second type
//!   of the same name. An `extension` is not a type of its own: its
//!   conformances are edges from the type it extends when the same file
//!   declares it, else from the file, and the types nested in it are named
//!   under the extended type. A type inside a function is not a node.
//! - The inheritance clause gives edges. A protocol extends the protocols it
//!   names. For a class the first name is `extends` and the others are
//!   `implements`, because the syntax does not tell a superclass from a
//!   protocol; for a struct, enum, actor or extension every name is
//!   `implements`. Generic arguments are dropped (`Base<T>` is `Base`).
//! - The unit of a file is its module, which the directory layout gives: the
//!   directory under `Sources` or `Tests` (the SwiftPM default for a target
//!   named as its directory), else the first directory of the path (an Xcode
//!   project folder), else the empty name. A `path:` override in a
//!   `Package.swift` is not read.
//!
//! # How a name resolves
//!
//! An import is `internal` when the scan declares a module of that name and
//! `external` otherwise (Apple frameworks and SwiftPM dependencies alike).
//! A type name is looked up in the same file, then in the file's own module,
//! then in each module the file imports. A name that is not declared there is
//! `external` in the Swift standard library for the common protocols and types
//! (`Codable`, `Equatable`, ...), else in the one framework the file imports
//! (a second one in the scan's imports, `Foundation` aside, makes the first of
//! them the answer), else `unresolved`.

use tree_sitter::Node;

use std::collections::HashMap;

use super::{Facts, FileInput, Index, Language, Reference, Resolution, Target, Use};
use crate::extractors::metrics::swift::type_name;
use crate::extractors::parse::syntax_tree;
use crate::report::EdgeKind;

pub(super) struct Swift;

/// Types and protocols of the standard library that a type commonly names in
/// its inheritance clause.
const STDLIB: &[&str] = &[
    "Any",
    "AnyObject",
    "Bool",
    "CaseIterable",
    "Character",
    "Codable",
    "CodingKey",
    "Collection",
    "Comparable",
    "CustomDebugStringConvertible",
    "CustomStringConvertible",
    "Decodable",
    "Double",
    "Encodable",
    "Equatable",
    "Error",
    "Float",
    "Hashable",
    "Identifiable",
    "Int",
    "Int16",
    "Int32",
    "Int64",
    "Int8",
    "IteratorProtocol",
    "OptionSet",
    "RawRepresentable",
    "Sendable",
    "Sequence",
    "String",
    "UInt",
    "UInt8",
];

/// The module a file belongs to, from where it sits.
fn module_of(file: &FileInput) -> String {
    let dirs = file.dir_names();
    match dirs.iter().position(|d| d == "Sources" || d == "Tests") {
        Some(at) => dirs.get(at + 1).cloned().unwrap_or_default(),
        None => dirs.first().cloned().unwrap_or_default(),
    }
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn children<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

/// Where a declaration sits: the qualified name of the scope it is in, and the
/// type that scope is, when it is one.
#[derive(Clone)]
struct Scope {
    qualified: String,
    ty: Option<usize>,
}

struct Reader<'s> {
    source: &'s [u8],
    facts: Facts,
    names: HashMap<String, u32>,
}

impl Reader<'_> {
    fn import(&mut self, node: Node<'_>) {
        let module = children(node)
            .into_iter()
            .find(|c| c.kind() == "identifier")
            .map(|m| text(m, self.source))
            .and_then(|m| m.split('.').next())
            .filter(|m| !m.is_empty());
        if let Some(module) = module {
            self.facts.uses.push(Use {
                from: None,
                kind: EdgeKind::Import,
                reference: Reference::Path(module.to_string()),
            });
        }
    }

    /// Declares the type or extension `node` in `parent`, reads its
    /// inheritance clause and returns the scope its members are in.
    fn declare(&mut self, node: Node<'_>, parent: Option<&Scope>) -> Scope {
        let name = type_name(node, self.source).unwrap_or_default();
        let mut qualified = match parent {
            Some(p) => format!("{}.{name}", p.qualified),
            None => name.clone(),
        };
        let used = self.names.entry(qualified.clone()).or_insert(0);
        *used += 1;
        if *used > 1 {
            qualified = format!("{qualified}#{used}");
        }
        let keyword = node
            .child_by_field_name("declaration_kind")
            .map_or("protocol", |k| text(k, self.source));
        let extension = keyword == "extension";
        let ty = if extension {
            self.facts.types.iter().position(|t| *t == name)
        } else {
            self.facts.types.push(qualified.clone());
            self.facts
                .interfaces
                .resize(self.facts.types.len() - 1, false);
            self.facts.interfaces.push(keyword == "protocol");
            Some(self.facts.types.len() - 1)
        };
        for (n, specifier) in children(node)
            .into_iter()
            .filter(|c| c.kind() == "inheritance_specifier")
            .enumerate()
        {
            let Some(inherited) = specifier.child_by_field_name("inherits_from") else {
                continue;
            };
            let written = text(inherited, self.source);
            let bare = written.split('<').next().unwrap_or(written).trim();
            if bare.is_empty() {
                continue;
            }
            let kind = match keyword {
                "protocol" => EdgeKind::Extends,
                "class" if n == 0 => EdgeKind::Extends,
                _ => EdgeKind::Implements,
            };
            self.facts.uses.push(Use {
                from: ty,
                kind,
                reference: Reference::Name(bare.to_string()),
            });
        }
        Scope { qualified, ty }
    }
}

impl Language for Swift {
    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let tree = syntax_tree(file, &tree_sitter_swift::LANGUAGE.into())?;
        let root = tree.root_node();
        let mut reader = Reader {
            source: text.as_bytes(),
            facts: Facts {
                unit: module_of(file),
                syntax_errors: root.has_error(),
                ..Facts::default()
            },
            names: HashMap::new(),
        };
        let mut stack: Vec<(Node<'_>, Option<Scope>, bool)> = vec![(root, None, false)];
        while let Some((node, scope, in_function)) = stack.pop() {
            let (mut inner, mut inside) = (scope.clone(), in_function);
            match node.kind() {
                "import_declaration" => reader.import(node),
                "class_declaration" | "protocol_declaration" if !in_function => {
                    inner = Some(reader.declare(node, scope.as_ref()));
                }
                "function_declaration"
                | "init_declaration"
                | "deinit_declaration"
                | "computed_property"
                | "willset_didset_block"
                | "lambda_literal" => {
                    inside = true;
                }
                _ => {}
            }
            for child in children(node).into_iter().rev() {
                stack.push((child, inner.clone(), inside));
            }
        }
        Some(reader.facts)
    }

    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution {
        match &usage.reference {
            Reference::Path(module) => {
                if index.has_unit(module) {
                    Resolution::Internal(Target::Unit(module.clone()))
                } else {
                    Resolution::External(module.clone())
                }
            }
            Reference::Name(name) => resolve_name(index, from, name),
            _ => Resolution::Unresolved,
        }
    }
}

fn resolve_name(index: &Index<'_>, from: usize, name: &str) -> Resolution {
    let facts = index.facts(from);
    if let Some(t) = facts.types.iter().position(|t| t == name) {
        return Resolution::Internal(Target::Type(from, t));
    }
    let imported: Vec<&str> = facts
        .uses
        .iter()
        .filter_map(|u| match &u.reference {
            Reference::Path(m) => Some(m.as_str()),
            _ => None,
        })
        .collect();
    let (module, member) = match name.split_once('.') {
        Some((module, member)) => (Some(module), member),
        None => (None, name),
    };
    for unit in std::iter::once(facts.unit.as_str()).chain(imported.iter().copied()) {
        if let Some((f, t)) = index.find(from, unit, name) {
            return Resolution::Internal(Target::Type(f, t));
        }
    }
    if let Some(module) = module {
        if let Some((f, t)) = index.find(from, module, member) {
            return Resolution::Internal(Target::Type(f, t));
        }
        if imported.contains(&module) && !index.has_unit(module) {
            return Resolution::External(module.to_string());
        }
    }
    if STDLIB.contains(&name) {
        return Resolution::External("Swift".to_string());
    }
    let frameworks = imported.iter().filter(|m| !index.has_unit(m));
    let preferred = frameworks
        .clone()
        .find(|m| **m != "Foundation")
        .or_else(|| frameworks.clone().next());
    match preferred {
        Some(framework) => Resolution::External((*framework).to_string()),
        None => Resolution::Unresolved,
    }
}
