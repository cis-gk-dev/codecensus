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
//! - Classes (abstract ones included), interfaces and enums declared at the
//!   top of a file, with or without `export`, are types, named as the metrics
//!   extractor names them. `extends` and `implements` give edges from the
//!   type; an interface's `extends` list is `extends`. A class expression with
//!   no name, and a class nested in a function, are not graph nodes.
//! - A base that is imported (`import { Base } from './base'`, `import * as
//!   ns` then `ns.Base`, `const { Base } = require(...)`) is a reference to a
//!   member of that module.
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
//! 1. `node:` specifiers are `external`.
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

use serde_json::Value;
use tree_sitter::Node;

use super::{Facts, FileInput, FileKey, Index, Language, Reference, Resolution, Target, Use};
use crate::extract::PathOrder;
use crate::extractors::parse::parse;
use crate::report::EdgeKind;
use tokei::LanguageType;

pub(super) struct Js;

/// Extensions tried after a specifier, in order.
const EXTENSIONS: &[&str] = &[".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts"];

/// How many directories up a file looks for its configuration.
const MAX_ANCESTORS: usize = 24;

/// Most uses recorded from one file.
const MAX_USES: usize = 100_000;

/// Configuration files read besides sources.
const CONFIG_NAMES: &[&str] = &[
    "tsconfig.json",
    "jsconfig.json",
    "package.json",
    "tsconfig.base.json",
    "tsconfig.app.json",
    "tsconfig.build.json",
    "tsconfig.paths.json",
    "tsconfig.common.json",
];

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

pub(super) fn is_config(file: &FileInput) -> bool {
    CONFIG_NAMES.iter().any(|name| file.has_name(name))
}

/// A path inside the scan that a specifier can name: the path as written, a
/// `.ts` file for a `.js` one, the path with an extension, then as a
/// directory. `None` when no file exists.
fn probe(from: &FileInput, base: &str) -> Option<FileKey> {
    if let Some(key) = from.resolve_relative(base) {
        return Some(key);
    }
    for (js, ts) in [
        (".js", ".ts"),
        (".jsx", ".tsx"),
        (".mjs", ".mts"),
        (".cjs", ".cts"),
    ] {
        if let Some(stem) = base.strip_suffix(js) {
            if let Some(key) = from.resolve_relative(&format!("{stem}{ts}")) {
                return Some(key);
            }
            if js == ".js" {
                if let Some(key) = from.resolve_relative(&format!("{stem}.tsx")) {
                    return Some(key);
                }
            }
        }
    }
    let base = base.trim_end_matches('/');
    EXTENSIONS
        .iter()
        .find_map(|ext| from.resolve_relative(&format!("{base}{ext}")))
        .or_else(|| {
            EXTENSIONS
                .iter()
                .find_map(|ext| from.resolve_relative(&format!("{base}/index{ext}")))
        })
}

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

/// `@scope/name` or `name`, from a specifier that may carry a subpath.
fn package_of(specifier: &str) -> &str {
    let mut parts = specifier.splitn(3, '/');
    let first = parts.next().unwrap_or("");
    if first.starts_with('@') {
        let end = first.len() + parts.next().map_or(0, |second| second.len() + 1);
        &specifier[..end]
    } else {
        first
    }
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
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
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
                        let declarator = node
                            .parent()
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
            stack.extend(children(node).into_iter().rev());
        }
    }

    /// The reference a base class or interface expression makes.
    fn base(&self, node: Node<'_>) -> Option<Reference> {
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
            "generic_type" => return self.base(node.child_by_field_name("name")?),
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

fn grammar(language: LanguageType) -> tree_sitter::Language {
    match language {
        LanguageType::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        LanguageType::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        _ => tree_sitter_javascript::LANGUAGE.into(),
    }
}

impl Language for Js {
    fn declares_units(&self) -> bool {
        false
    }

    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let language = file.language()?;
        let tree = parse(&grammar(language), text)?;
        let root = tree.root_node();
        let mut reader = Reader {
            source: text.as_bytes(),
            file,
            facts: Facts {
                syntax_errors: root.has_error(),
                configs: governing_configs(file),
                ..Facts::default()
            },
            bindings: HashMap::new(),
        };
        reader.imports(root);

        let mut declarations: Vec<Node<'_>> = Vec::new();
        for node in children(root) {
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

/// What a `tsconfig.json` or `package.json` says about specifiers. Kept as a
/// partial of its own until the sources are resolved.
pub struct PathConfig {
    input: FileInput,
    key: FileKey,
    root: usize,
    order: PathOrder,
    is_package: bool,
    base_url: Option<String>,
    /// `compilerOptions.paths`, or a package's `imports`: pattern, targets.
    paths: Vec<Pattern>,
    extends: Vec<FileKey>,
    name: Option<String>,
    /// Where a workspace package's entry may be, relative to its directory.
    entries: Vec<String>,
}

/// JSON with comments and trailing commas, as `tsconfig.json` allows.
fn strip_jsonc(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}');
    let chars: Vec<char> = text.chars().collect();
    let mut plain = String::with_capacity(text.len());
    let (mut i, mut in_string) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            plain.push(c);
            if c == '\\' && i + 1 < chars.len() {
                plain.push(chars[i + 1]);
                i += 1;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            plain.push(c);
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 1;
            plain.push(' ');
        } else {
            plain.push(c);
        }
        i += 1;
    }
    // Trailing commas, now that no comment can sit between one and its bracket.
    let chars: Vec<char> = plain.chars().collect();
    let mut out = String::with_capacity(plain.len());
    let mut in_string = false;
    for (i, &c) in chars.iter().enumerate() {
        if in_string {
            out.push(c);
            let escaped = i > 0 && chars[i - 1] == '\\' && (i < 2 || chars[i - 2] != '\\');
            if c == '"' && !escaped {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == ',' {
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if !matches!(next, Some('}' | ']')) {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The string a package field names: the value, or the first string leaf of
/// a conditions object, preferring `default`, `import` and `require`.
fn leaf(value: &Value) -> Option<&str> {
    match value {
        Value::String(s) => Some(s),
        Value::Object(map) => ["default", "import", "require", "node"]
            .iter()
            .find_map(|key| map.get(*key).and_then(leaf))
            .or_else(|| map.values().find_map(leaf)),
        _ => None,
    }
}

impl PathConfig {
    pub(super) fn key(&self) -> FileKey {
        self.key
    }

    /// Reads a configuration file. Text that is not a JSON object is empty.
    pub(super) fn read(file: &FileInput, text: &str) -> Self {
        let mut config = Self {
            input: file.clone(),
            key: file.key(),
            root: file.root_index(),
            order: file.path_order(),
            is_package: file.has_name("package.json"),
            base_url: None,
            paths: Vec::new(),
            extends: Vec::new(),
            name: None,
            entries: Vec::new(),
        };
        let json: Option<Value> = serde_json::from_str(&strip_jsonc(text)).ok();
        let Some(object) = json.as_ref().and_then(Value::as_object) else {
            return config;
        };
        let string = |key: &str| object.get(key).and_then(Value::as_str).map(String::from);
        if config.is_package {
            config.name = string("name");
            for field in ["main", "module", "source"] {
                config.entries.extend(string(field));
            }
            if let Some(exports) = object.get("exports") {
                let dot = exports
                    .as_object()
                    .and_then(|m| m.get("."))
                    .unwrap_or(exports);
                config.entries.extend(leaf(dot).map(String::from));
            }
            config.entries.extend(string("types"));
            if let Some(imports) = object.get("imports").and_then(Value::as_object) {
                for (pattern, target) in imports {
                    if let Some(target) = leaf(target) {
                        config
                            .paths
                            .push((pattern.clone(), vec![target.to_string()]));
                    }
                }
            }
            return config;
        }
        let options = object.get("compilerOptions").and_then(Value::as_object);
        config.base_url = options
            .and_then(|o| o.get("baseUrl"))
            .and_then(Value::as_str)
            .map(String::from);
        if let Some(paths) = options
            .and_then(|o| o.get("paths"))
            .and_then(Value::as_object)
        {
            for (pattern, targets) in paths {
                let targets: Vec<String> = targets
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|t| t.as_str().map(String::from))
                    .collect();
                config.paths.push((pattern.clone(), targets));
            }
        }
        let extends: Vec<&str> = match object.get("extends") {
            Some(Value::String(s)) => vec![s.as_str()],
            Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        for reference in extends.into_iter().filter(|r| r.starts_with('.')) {
            let with_json = format!("{reference}.json");
            let key = file
                .resolve_relative(reference)
                .or_else(|| file.resolve_relative(&with_json));
            config.extends.extend(key);
        }
        config
    }

    /// The files this config's `package.json` entry names, first that exists.
    fn entry(&self, subpath: &str) -> Option<FileKey> {
        if subpath.is_empty() {
            self.entries
                .iter()
                .map(String::as_str)
                .chain(["index", "src/index"])
                .find_map(|entry| probe(&self.input, entry))
        } else {
            let sub = subpath.trim_start_matches('/');
            probe(&self.input, sub).or_else(|| probe(&self.input, &format!("src/{sub}")))
        }
    }
}

/// A path pattern and the targets it maps to.
type Pattern = (String, Vec<String>);

/// The base URL and paths a file's configs settle on, each with the config
/// that declared it (a path is relative to it).
struct Effective<'a> {
    base: Option<(&'a PathConfig, &'a str)>,
    paths: Option<(&'a PathConfig, &'a [Pattern])>,
}

fn settle<'a>(index: &Index<'a>, config: &'a PathConfig, depth: usize, out: &mut Effective<'a>) {
    if depth > 8 || (out.base.is_some() && out.paths.is_some()) {
        return;
    }
    if out.base.is_none() {
        out.base = config.base_url.as_deref().map(|url| (config, url));
    }
    if out.paths.is_none() && !config.paths.is_empty() {
        out.paths = Some((config, config.paths.as_slice()));
    }
    for parent in config.extends.iter().rev() {
        if let Some(parent) = index.config(*parent) {
            settle(index, parent, depth + 1, out);
        }
    }
}

/// The captured part of `specifier` when `pattern` matches it.
fn matches<'s>(pattern: &str, specifier: &'s str) -> Option<&'s str> {
    match pattern.split_once('*') {
        None => (pattern == specifier).then_some(""),
        Some((prefix, suffix)) => {
            let rest = specifier.strip_prefix(prefix)?;
            let middle = rest.strip_suffix(suffix)?;
            (specifier.len() >= prefix.len() + suffix.len()).then_some(middle)
        }
    }
}

/// The target of the longest pattern that matches, as the files it names.
/// `None` when no pattern matches.
fn through_patterns(
    owner: &PathConfig,
    patterns: &[Pattern],
    base: Option<(&PathConfig, &str)>,
    specifier: &str,
) -> Option<Option<FileKey>> {
    let (_, captured, targets) = patterns
        .iter()
        .filter_map(|(pattern, targets)| {
            matches(pattern, specifier).map(|captured| (pattern, captured, targets))
        })
        .max_by_key(|(pattern, _, _)| pattern.split('*').next().map_or(0, str::len))?;
    let found = targets.iter().find_map(|target| {
        let target = target.replacen('*', captured, 1);
        match base {
            Some((owner, url)) => probe(&owner.input, &format!("{url}/{target}")),
            None => probe(&owner.input, &target),
        }
    });
    Some(found)
}

fn resolve_specifier(index: &Index<'_>, from: usize, specifier: &str) -> Resolution {
    if specifier.starts_with("node:") {
        return Resolution::External("node".to_string());
    }
    let internal = |key: Option<FileKey>| match key {
        None => Resolution::Unresolved,
        Some(key) => match index.file_of(key) {
            Some(file) => Resolution::Internal(Target::File(file)),
            None => Resolution::Skip,
        },
    };
    let configs: Vec<&PathConfig> = index
        .facts(from)
        .configs
        .iter()
        .filter_map(|key| index.config(*key))
        .collect();

    if specifier.starts_with('#') {
        let package = configs.iter().find(|c| c.is_package);
        return match package {
            Some(package) => match through_patterns(package, &package.paths, None, specifier) {
                Some(found) => internal(found),
                None => Resolution::Unresolved,
            },
            None => Resolution::Unresolved,
        };
    }

    let mut settled = Effective {
        base: None,
        paths: None,
    };
    for config in configs.iter().filter(|c| !c.is_package) {
        settle(index, config, 0, &mut settled);
        if settled.base.is_some() && settled.paths.is_some() {
            break;
        }
    }
    if let Some((owner, patterns)) = settled.paths {
        if let Some(found) = through_patterns(owner, patterns, settled.base, specifier) {
            return internal(found);
        }
    }
    if let Some((owner, url)) = settled.base {
        if let Some(key) = probe(&owner.input, &format!("{url}/{specifier}")) {
            return internal(Some(key));
        }
    }

    let package = package_of(specifier);
    if let Some(workspace) = index.package(from, package) {
        return internal(workspace.entry(&specifier[package.len()..]));
    }
    Resolution::External(package.to_string())
}

impl PathConfig {
    pub(super) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Where the config's file sorts, and its root, for choosing among
    /// workspace packages of one name.
    pub(super) fn rank(&self) -> (PathOrder, usize) {
        (self.order, self.root)
    }

    pub(super) fn root(&self) -> usize {
        self.root
    }
}
