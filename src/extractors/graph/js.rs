//! JavaScript, JSX, TypeScript and TSX: what the graph reads from a file, and
//! how it resolves a module.
//!
//! # What is read
//!
//! - A module is a file. There are no package or namespace nodes, so the
//!   package-level statistics are empty.
//! - Every module reference is an `import` edge from the file: `import`,
//!   `import type`, `export ... from`, `import x = require('m')`,
//!   `require('m')` anywhere in the file, and `import('m')`. A specifier is
//!   read when it is a string literal or a template literal with no
//!   substitution. Any other argument to `require` or `import(...)` is never
//!   evaluated: the edge is `unresolved`.
//! - A Vue, Svelte, Astro or HTML file with script in it is a module like any
//!   other: its regions (`extractors::component`) are read as one file, and an
//!   import of it is an internal edge. Components a framework registers without
//!   an import, and `<script src>`, give no edge.
//! - Classes (abstract ones included), interfaces and enums declared at the
//!   top of a file, with or without `export`, are types, named as the metrics
//!   extractor names them. `extends` and `implements` give edges from the
//!   type; an interface's `extends` list is `extends`. A class expression with
//!   no name, and a class nested in a function, are not graph nodes.
//! - A base that is imported (`import { Base } from './base'`, `import * as
//!   ns` then `ns.Base`, `const { Base } = require(...)`) is a reference to a
//!   member of that module.
//!
//! A base class that is a JavaScript global (`extends Error`, `extends Array`)
//! and is not declared or imported in the file is `external`, reported as the
//! package `global`.
//!
//! # How a module resolves
//!
//! A relative specifier (`./x`, `../x`) is looked up through the engine,
//! relative to the importing file, within its scan root: the path as written,
//! then with `.ts .tsx .js .jsx .mjs .cjs .mts .cts` added, then as a
//! directory with `index` and each of those. A `.js` specifier also finds the
//! `.ts` file next to it, as TypeScript's ESM convention writes imports. A
//! literal that names no file is `unresolved`. A file that exists but is not
//! code the graph reads (`./style.css`, `./data.json`, a vendored file) is not
//! a dependency the graph records: no edge.
//!
//! A bare specifier is tried, in order:
//!
//! 1. `node:` specifiers are `external`, reported as the package `node`.
//! 2. A `#name` specifier is an entry of the nearest `package.json`'s
//!    `imports`. A match whose target file is missing, or no match, is
//!    `unresolved`.
//! 3. `compilerOptions.paths` of the nearest `tsconfig.json` or
//!    `jsconfig.json` (following relative `extends` between configs named
//!    `tsconfig.json`, `jsconfig.json`, `tsconfig.base.json`, `tsconfig.app.json`,
//!    `tsconfig.build.json`, `tsconfig.paths.json` or `tsconfig.common.json`).
//!    The longest matching pattern wins; each of its targets is tried in
//!    order, relative to `baseUrl` when set, else to the config. A pattern
//!    that matches but finds no file is `unresolved`: it is declared to be an
//!    alias of the scan.
//! 4. `baseUrl`: the specifier as a path under it, when such a file exists.
//! 5. A workspace package: a `package.json` in the scan whose `name` is the
//!    specifier's package. The bare name resolves to the first of `main`,
//!    `module`, `source`, `exports` (a string or its `"."` entry) and `types`
//!    that names a file, else `index`, `src/index`; a subpath (`pkg/x`) is
//!    looked up under the package directory and its `src`. No file is
//!    `unresolved`. Duplicates of a name resolve like duplicate types: the
//!    root of the importing file, then the smallest path.
//! 6. Otherwise the package is outside the scan: `external`, named by its
//!    package (`@scope/name` or `name`), never by the subpath. External
//!    targets are identifiers, never names, in `hashed`.
//!
//! `paths` patterns have at most one `*`. Configs are read as JSON with
//! comments and trailing commas; a config that does not parse is empty.

use std::collections::HashMap;

use tree_sitter::{Node, Tree};

use super::js_config::{probe, resolve_specifier};
use super::{Facts, FileInput, FileKey, Index, Language, Reference, Resolution, Target, Use};
use crate::extractors::component::{self, ScriptLanguage};
use crate::extractors::parse::syntax_tree;
use crate::report::EdgeKind;
use tokei::LanguageType;

pub(super) struct Js;

/// How many directories up a file looks for its configuration.
const MAX_ANCESTORS: usize = 24;

/// Most uses recorded from one file.
const MAX_USES: usize = 100_000;

/// Globals a class commonly extends, with no import.
const GLOBALS: &[&str] = &[
    "Error",
    "TypeError",
    "RangeError",
    "SyntaxError",
    "Array",
    "Map",
    "Set",
    "WeakMap",
    "WeakSet",
    "Promise",
    "Object",
    "Date",
    "RegExp",
    "Function",
    "EventTarget",
    "Event",
    "HTMLElement",
    "Element",
    "Node",
    "Uint8Array",
    "ArrayBuffer",
    "Readonly",
    "Partial",
    "Record",
    "Iterable",
    "Iterator",
    "AsyncIterable",
    "PromiseLike",
    "ArrayLike",
];

fn is_relative(specifier: &str) -> bool {
    specifier == "."
        || specifier == ".."
        || specifier.starts_with("./")
        || specifier.starts_with("../")
}

/// The reference a literal specifier makes, resolved against files already
/// where it names a path.
fn module_reference(file: &FileInput, specifier: &str) -> Reference {
    if is_relative(specifier) {
        return probe(file, specifier).map_or(Reference::Opaque, Reference::File);
    }
    if specifier.is_empty() || specifier.starts_with('/') || specifier.contains("://") {
        return Reference::Opaque;
    }
    Reference::Specifier(specifier.to_string())
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn children<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

/// The text of a string literal, or of a template literal with no
/// substitution.
fn literal(node: Node<'_>, source: &[u8]) -> Option<String> {
    match node.kind() {
        "string" | "template_string" => {
            let mut value = String::new();
            for part in children(node) {
                match part.kind() {
                    "string_fragment" => value.push_str(text(part, source)),
                    "escape_sequence" | "template_substitution" => return None,
                    _ => {}
                }
            }
            Some(value)
        }
        _ => None,
    }
}

/// Where an imported name came from: the module, and the member it names
/// (`None` for a default export or a whole module).
type Binding = (Reference, Option<String>);

struct Reader<'s> {
    source: &'s [u8],
    file: &'s FileInput,
    facts: Facts,
    bindings: HashMap<String, Binding>,
}

impl Reader<'_> {
    fn full(&self) -> bool {
        self.facts.uses.len() >= MAX_USES
    }

    fn import(&mut self, reference: Reference) {
        if !self.full() {
            self.facts.uses.push(Use {
                from: None,
                kind: EdgeKind::Import,
                reference,
            });
        }
    }

    fn named(&self, node: Node<'_>) -> String {
        text(node, self.source).to_string()
    }

    /// Records what an `import` clause binds.
    fn clause(&mut self, clause: Node<'_>, reference: &Reference) {
        for part in children(clause) {
            match part.kind() {
                "identifier" => {
                    let name = self.named(part);
                    self.bindings.insert(name, (reference.clone(), None));
                }
                "namespace_import" => {
                    if let Some(name) = children(part)
                        .into_iter()
                        .find(|c| c.kind() == "identifier")
                    {
                        let name = self.named(name);
                        self.bindings.insert(name, (reference.clone(), None));
                    }
                }
                "named_imports" => {
                    for specifier in children(part)
                        .into_iter()
                        .filter(|c| c.kind() == "import_specifier")
                    {
                        let Some(name) = specifier.child_by_field_name("name") else {
                            continue;
                        };
                        let imported = self.named(name);
                        let local = specifier
                            .child_by_field_name("alias")
                            .map_or_else(|| imported.clone(), |a| self.named(a));
                        let member = (imported != "default").then_some(imported);
                        self.bindings.insert(local, (reference.clone(), member));
                    }
                }
                _ => {}
            }
        }
    }

    /// A `require` or `import()` call's reference, and whether it is one.
    fn call(&mut self, call: Node<'_>) -> Option<Reference> {
        let function = call.child_by_field_name("function")?;
        let is_import = function.kind() == "import";
        if !is_import
            && !(function.kind() == "identifier" && text(function, self.source) == "require")
        {
            return None;
        }
        let argument = call
            .child_by_field_name("arguments")
            .and_then(|arguments| children(arguments).into_iter().find(Node::is_named));
        Some(
            argument
                .and_then(|a| literal(a, self.source))
                .map_or(Reference::Opaque, |specifier| {
                    module_reference(self.file, &specifier)
                }),
        )
    }

    /// The names `const X = require(..)` or `const { A, B: C } = require(..)` binds.
    fn declarator(&mut self, declarator: Node<'_>, reference: &Reference) {
        let Some(pattern) = declarator.child_by_field_name("name") else {
            return;
        };
        match pattern.kind() {
            "identifier" => {
                let name = self.named(pattern);
                self.bindings.insert(name, (reference.clone(), None));
            }
            "object_pattern" => {
                for part in children(pattern) {
                    match part.kind() {
                        "shorthand_property_identifier_pattern" => {
                            let name = self.named(part);
                            self.bindings
                                .insert(name.clone(), (reference.clone(), Some(name)));
                        }
                        "pair_pattern" => {
                            let key = part.child_by_field_name("key");
                            let value = part.child_by_field_name("value");
                            if let (Some(key), Some(value)) = (key, value) {
                                if value.kind() == "identifier" {
                                    let member = self.named(key);
                                    let local = self.named(value);
                                    self.bindings
                                        .insert(local, (reference.clone(), Some(member)));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    /// Every module reference in the file, in source order.
    fn imports(&mut self, root: Node<'_>) {
        // Each node with its parent: `Node::parent` costs the node's depth.
        let mut stack: Vec<(Node<'_>, Option<Node<'_>>)> = vec![(root, None)];
        while let Some((node, parent)) = stack.pop() {
            match node.kind() {
                "import_statement" | "export_statement" => {
                    let source = node.child_by_field_name("source").or_else(|| {
                        children(node)
                            .into_iter()
                            .find(|c| c.kind() == "import_require_clause")
                            .and_then(|c| c.child_by_field_name("source"))
                    });
                    if let Some(source) = source {
                        let reference = literal(source, self.source)
                            .map_or(Reference::Opaque, |s| module_reference(self.file, &s));
                        self.import(reference.clone());
                        for part in children(node) {
                            if part.kind() == "import_clause" {
                                self.clause(part, &reference);
                            } else if part.kind() == "import_require_clause" {
                                if let Some(name) = children(part)
                                    .into_iter()
                                    .find(|c| c.kind() == "identifier")
                                {
                                    let name = self.named(name);
                                    self.bindings.insert(name, (reference.clone(), None));
                                }
                            }
                        }
                        continue;
                    }
                }
                "call_expression" => {
                    if let Some(reference) = self.call(node) {
                        self.import(reference.clone());
                        let declarator = parent
                            .filter(|p| p.kind() == "variable_declarator")
                            .filter(|p| {
                                p.child_by_field_name("value")
                                    .is_some_and(|v| v.id() == node.id())
                            });
                        if let Some(declarator) = declarator {
                            self.declarator(declarator, &reference);
                        }
                    }
                }
                _ => {}
            }
            stack.extend(children(node).into_iter().rev().map(|c| (c, Some(node))));
        }
    }

    /// The reference a base class or interface expression makes.
    fn base(&self, node: Node<'_>) -> Option<Reference> {
        let node = match node.kind() {
            "generic_type" => node.child_by_field_name("name")?,
            _ => node,
        };
        let (head, member) = match node.kind() {
            "identifier" | "type_identifier" => (self.named(node), None),
            "member_expression" => {
                let object = node.child_by_field_name("object")?;
                let property = node.child_by_field_name("property")?;
                if object.kind() != "identifier" {
                    return None;
                }
                (self.named(object), Some(self.named(property)))
            }
            "nested_type_identifier" => {
                let module = node.child_by_field_name("module")?;
                let name = node.child_by_field_name("name")?;
                if module.kind() != "identifier" {
                    return None;
                }
                (self.named(module), Some(self.named(name)))
            }
            _ => return None,
        };
        if self.facts.types.contains(&head) && member.is_none() {
            return Some(Reference::Name(head));
        }
        match self.bindings.get(&head) {
            Some((reference, imported)) => Some(Reference::Member(
                Box::new(reference.clone()),
                member.or_else(|| imported.clone()),
            )),
            None => Some(Reference::Name(match member {
                Some(member) => format!("{head}.{member}"),
                None => head,
            })),
        }
    }

    fn declare(&mut self, node: Node<'_>, used: &mut HashMap<String, u32>) {
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let mut qualified = self.named(name);
        let count = used.entry(qualified.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            qualified = format!("{qualified}#{count}");
        }
        let this = self.facts.types.len();
        self.facts.types.push(qualified);
        self.facts.interfaces.resize(this, false);
        self.facts
            .interfaces
            .push(node.kind() == "interface_declaration");
    }

    fn heritage(&mut self, node: Node<'_>, this: usize) {
        for part in children(node) {
            match part.kind() {
                "class_heritage" => {
                    for clause in children(part) {
                        match clause.kind() {
                            "extends_clause" => {
                                let value = clause.child_by_field_name("value");
                                self.edge(this, EdgeKind::Extends, value);
                            }
                            "implements_clause" => {
                                for ty in children(clause).into_iter().filter(Node::is_named) {
                                    self.edge(this, EdgeKind::Implements, Some(ty));
                                }
                            }
                            "extends" | "," => {}
                            _ if clause.is_named() => {
                                self.edge(this, EdgeKind::Extends, Some(clause));
                            }
                            _ => {}
                        }
                    }
                }
                "extends_type_clause" => {
                    let mut cursor = part.walk();
                    let types: Vec<Node<'_>> =
                        part.children_by_field_name("type", &mut cursor).collect();
                    for ty in types {
                        self.edge(this, EdgeKind::Extends, Some(ty));
                    }
                }
                _ => {}
            }
        }
    }

    fn edge(&mut self, from: usize, kind: EdgeKind, base: Option<Node<'_>>) {
        if self.full() {
            return;
        }
        if let Some(reference) = base.and_then(|b| self.base(b)) {
            self.facts.uses.push(Use {
                from: Some(from),
                kind,
                reference,
            });
        }
    }
}

fn is_type_declaration(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "abstract_class_declaration"
            | "interface_declaration"
            | "enum_declaration"
    )
}

/// The ancestors' configuration files: up to two of `tsconfig.json` and
/// `jsconfig.json`, and the nearest `package.json`, nearest first.
fn governing_configs(file: &FileInput) -> Vec<FileKey> {
    let mut found = Vec::new();
    let (mut ts, mut package) = (0, false);
    for up in 0..MAX_ANCESTORS {
        let prefix = "../".repeat(up);
        for name in ["tsconfig.json", "jsconfig.json"] {
            if ts < 2 {
                if let Some(key) = file.resolve_relative(&format!("{prefix}{name}")) {
                    found.push(key);
                    ts += 1;
                    break;
                }
            }
        }
        if !package {
            if let Some(key) = file.resolve_relative(&format!("{prefix}package.json")) {
                found.push(key);
                package = true;
            }
        }
        if ts >= 2 && package {
            break;
        }
    }
    found
}

/// The file's trees: one for a source file, one per region for a component.
fn trees(file: &FileInput) -> Option<Vec<Tree>> {
    let grammar = match file.language()? {
        LanguageType::TypeScript => ScriptLanguage::TypeScript,
        LanguageType::Tsx => ScriptLanguage::Tsx,
        LanguageType::JavaScript | LanguageType::Jsx => ScriptLanguage::JavaScript,
        _ => {
            let scripts = component::scripts_of(file).ok()?;
            return Some(scripts.trees.into_iter().map(|t| t.tree).collect());
        }
    }
    .grammar();
    Some(vec![syntax_tree(file, &grammar)?])
}

impl Language for Js {
    fn declares_units(&self) -> bool {
        false
    }

    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let trees = trees(file)?;
        let mut reader = Reader {
            source: text.as_bytes(),
            file,
            facts: Facts {
                syntax_errors: trees.iter().any(|t| t.root_node().has_error()),
                configs: governing_configs(file),
                ..Facts::default()
            },
            bindings: HashMap::new(),
        };
        // The regions of a component share one module scope.
        for tree in &trees {
            reader.imports(tree.root_node());
        }

        let mut declarations: Vec<Node<'_>> = Vec::new();
        for node in trees.iter().flat_map(|t| children(t.root_node())) {
            if is_type_declaration(node.kind()) {
                declarations.push(node);
            } else if node.kind() == "export_statement" {
                declarations.extend(children(node).into_iter().filter(|c| {
                    is_type_declaration(c.kind())
                        || (c.kind() == "class" && c.child_by_field_name("name").is_some())
                }));
            }
        }
        let mut used = HashMap::new();
        let mut declared = Vec::new();
        for node in declarations {
            let before = reader.facts.types.len();
            reader.declare(node, &mut used);
            if reader.facts.types.len() > before {
                declared.push((node, before));
            }
        }
        for (node, this) in declared {
            reader.heritage(node, this);
        }
        Some(reader.facts)
    }

    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution {
        resolve_reference(index, from, &usage.reference)
    }
}

fn resolve_reference(index: &Index<'_>, from: usize, reference: &Reference) -> Resolution {
    match reference {
        Reference::File(key) => match index.file_of(*key) {
            Some(file) => Resolution::Internal(Target::File(file)),
            None => Resolution::Skip,
        },
        Reference::Specifier(specifier) => resolve_specifier(index, from, specifier),
        Reference::Name(name) => {
            if let Some(t) = index.facts(from).types.iter().position(|t| t == name) {
                Resolution::Internal(Target::Type(from, t))
            } else if GLOBALS.contains(&name.as_str()) {
                Resolution::External("global".to_string())
            } else {
                Resolution::Unresolved
            }
        }
        Reference::Member(module, member) => match resolve_reference(index, from, module) {
            Resolution::Internal(Target::File(file)) => {
                let declared = member
                    .as_ref()
                    .and_then(|m| index.facts(file).types.iter().position(|t| t == m));
                match declared {
                    Some(t) => Resolution::Internal(Target::Type(file, t)),
                    None => Resolution::Internal(Target::File(file)),
                }
            }
            other => other,
        },
        _ => Resolution::Unresolved,
    }
}
