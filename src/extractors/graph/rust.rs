//! Rust: what the graph reads from a file, and how it resolves a path.
//!
//! Rust modules are files, so Rust is graphed like Dart and JavaScript: no
//! package nodes, edges between files, and an external node for each crate
//! the code names. The graph has no type nodes and no inheritance edges for
//! Rust.
//!
//! # What is read
//!
//! - Every `mod name;` is an `import` edge from the file that declares it to
//!   the file that holds the module: `name.rs` or `name/mod.rs` beside the
//!   file for `lib.rs`, `main.rs`, `mod.rs` and the roots of `tests/`,
//!   `examples/`, `benches/` and `src/bin/`, and under `<stem>/` for any other
//!   file. A literal `#[path = "x.rs"]` names the file relative to the
//!   directory. A module whose file is not in the scan is `unresolved`. An
//!   inline module (`mod a { ... }`) is a module of the same file and gives no
//!   edge, but the `mod b;` inside it is a file under `a/`.
//! - Every `use` is one `import` edge per name it brings in:
//!   `use a::{b, c::d};` is two edges. A glob is one edge to the module it
//!   globs. `extern crate name;` is an edge to the crate. A `use` is read
//!   wherever it is written, in a function body too, but not in a macro
//!   body.
//!
//! # The module tree
//!
//! A crate root is a file named `lib.rs`, `main.rs` or `build.rs`, a file
//! under `tests/`, `examples/`, `benches/` or `bin/`, or the `[lib]` file of a
//! `Cargo.toml` of the scan (`src/lib.rs` unless it says `path`), that no
//! other file declares with `mod`. The `mod name;` declarations then place
//! every file reachable from it: its crate, its parent module and its name.
//! A file no root reaches is not in a tree: its `crate::`, `self::` and
//! `super::` paths are `unresolved`.
//!
//! # How a path resolves
//!
//! A `use` path is read as edition 2018 does, from the module that holds it:
//!
//! - `crate::` starts at the root of the file's crate, `self::` at the module
//!   itself and each `super::` at its parent.
//! - Another first segment is looked up in the module: a child module, then an
//!   item the module declares (`struct`, `enum`, `fn`, ...), then a name an
//!   earlier `use` of the module binds, which resolves as that `use` does.
//! - Failing that it names a crate. `std`, `core`, `alloc`, `proc_macro` and
//!   `test` are `external` in themselves. A crate a `Cargo.toml` of the scan
//!   defines (its `[lib] name`, else its package name with `-` as `_`) is
//!   `internal`, at the root of its library. Any other crate is `external`, in
//!   the crate.
//! - A leading `::` names a crate and nothing else.
//! - From there each segment is a child module, which the path enters, or the
//!   name of an item, which ends the path: the edge is to the file of the
//!   module that holds the item. A name the module does not declare is found
//!   through a glob re-export when the module has one, and is otherwise
//!   `unresolved`, as is a segment that names a module whose file is not in
//!   the scan. Re-exports are not followed: `crate::prelude::Item` is the
//!   edge to the file of `prelude`.
//!
//! Edition 2015 paths (absolute from the crate root without `crate::`) and
//! macro-generated modules are not read.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use tree_sitter::Node;

use super::{Facts, FileInput, FileKey, Index, Language, Reference, Resolution, Target, Use};
use crate::extract::PathOrder;
use crate::extractors::deeper;
use crate::extractors::parse::syntax_tree;
use crate::report::EdgeKind;

pub(super) struct Rust;

/// Crates the toolchain provides, named without a dependency.
const SYSTEM: &[&str] = &["std", "core", "alloc", "proc_macro", "test"];

/// Items and re-exports followed through `use` names and `super` before a
/// path is given up on.
const MAX_STEPS: usize = 32;

/// Where a `mod` declaration leads.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ModTarget {
    Inline,
    File(FileKey),
    Missing,
}

/// A `use` leaf, as written, and the inline module it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::extractors) struct UsePath {
    scope: Vec<String>,
    segments: Vec<String>,
    absolute: bool,
}

/// What the module tree and the resolver need of one file.
#[derive(Debug, Default)]
pub(in crate::extractors) struct Layout {
    /// The file could be a crate root, by name or place.
    root_candidate: bool,
    /// `mod` declarations by (inline scope, name).
    mods: HashMap<(String, String), ModTarget>,
    /// Names bound by items and by `use`, by (inline scope, name). A `use`
    /// binds the path it names.
    bound: HashMap<(String, String), Option<Vec<String>>>,
    /// Inline scopes that glob-import something.
    globs: HashSet<String>,
    /// Out-of-line modules in source order, with the inline scope that
    /// declares each.
    children: Vec<(Vec<String>, FileKey)>,
}

fn scope_key(scope: &[String]) -> String {
    scope.join("::")
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// A `Cargo.toml`: the crate name that `use` paths resolve against and the
/// file of its library.
pub struct CargoToml {
    key: FileKey,
    root: usize,
    order: PathOrder,
    name: Option<String>,
    lib: Option<FileKey>,
}

pub(super) fn is_cargo(file: &FileInput) -> bool {
    file.has_name("Cargo.toml")
}

impl CargoToml {
    pub(super) fn read(file: &FileInput, text: &str) -> Self {
        let manifest: toml::Table = text.parse().unwrap_or_default();
        let table = |parent: &toml::Table, key: &str| {
            parent
                .get(key)
                .and_then(toml::Value::as_table)
                .cloned()
                .unwrap_or_default()
        };
        let string = |parent: &toml::Table, key: &str| {
            parent
                .get(key)
                .and_then(toml::Value::as_str)
                .map(str::to_string)
        };
        let package = table(&manifest, "package");
        let lib = table(&manifest, "lib");
        let name = string(&lib, "name")
            .or_else(|| string(&package, "name"))
            .map(|n| n.replace('-', "_"))
            .filter(|n| !n.is_empty());
        let path = string(&lib, "path").unwrap_or_else(|| "src/lib.rs".to_string());
        Self {
            key: file.key(),
            root: file.root_index(),
            order: file.path_order(),
            lib: file.resolve_relative(&path),
            name,
        }
    }

    pub(super) fn key(&self) -> FileKey {
        self.key
    }
}

/// The modules of every crate of the scan, built when the first path needs
/// them.
#[derive(Debug, Default)]
pub(super) struct Tree {
    places: Vec<Option<Place>>,
    /// Library crates by name, each as `(root index, path order, file)`.
    crates: HashMap<String, Vec<(usize, PathOrder, usize)>>,
}

#[derive(Debug, Clone)]
struct Place {
    krate: usize,
    parent: Option<(usize, Vec<String>)>,
}

/// A module: the file it is in, and its inline path within it.
type Module = (usize, Vec<String>);

pub(super) type Memo = OnceLock<Tree>;

impl Tree {
    fn build(index: &Index<'_>) -> Self {
        let files = index.files;
        let mut declared: HashSet<usize> = HashSet::new();
        let mut kids: Vec<Vec<(Vec<String>, usize)>> = vec![Vec::new(); files.len()];
        for (f, file) in files.iter().enumerate() {
            let Some(layout) = &file.facts.rust else {
                continue;
            };
            for (scope, key) in &layout.children {
                if let Some(child) = index.file_of(*key).filter(|c| *c != f) {
                    kids[f].push((scope.clone(), child));
                    declared.insert(child);
                }
            }
        }
        let mut crates: HashMap<String, Vec<(usize, PathOrder, usize)>> = HashMap::new();
        let mut libs: HashSet<usize> = HashSet::new();
        for cargo in index.cargos.values() {
            if let (Some(name), Some(file)) =
                (&cargo.name, cargo.lib.and_then(|key| index.file_of(key)))
            {
                libs.insert(file);
                crates
                    .entry(name.clone())
                    .or_default()
                    .push((cargo.root, cargo.order, file));
            }
        }
        for found in crates.values_mut() {
            found.sort_by_key(|&(root, order, file)| (order, root, file));
        }
        let mut roots: Vec<usize> = (0..files.len())
            .filter(|f| {
                let candidate = files[*f]
                    .facts
                    .rust
                    .as_ref()
                    .is_some_and(|l| l.root_candidate);
                (candidate || libs.contains(f)) && !declared.contains(f)
            })
            .collect();
        roots.sort_by_key(|&f| (files[f].order, files[f].root, f));
        let mut places: Vec<Option<Place>> = vec![None; files.len()];
        for &root in &roots {
            places[root] = Some(Place {
                krate: root,
                parent: None,
            });
        }
        for &root in &roots {
            let mut stack = vec![root];
            while let Some(f) = stack.pop() {
                for (scope, child) in &kids[f] {
                    if places[*child].is_none() {
                        places[*child] = Some(Place {
                            krate: root,
                            parent: Some((f, scope.clone())),
                        });
                        stack.push(*child);
                    }
                }
            }
        }
        Self { places, crates }
    }

    /// The library root of the crate `name`, as file `from` sees it.
    fn library(&self, index: &Index<'_>, from: usize, name: &str) -> Option<usize> {
        let all = self.crates.get(name)?;
        let root = index.files[from].root;
        all.iter()
            .find(|c| c.0 == root)
            .or_else(|| all.first())
            .map(|c| c.2)
    }

    fn parent(&self, module: &Module) -> Option<Module> {
        match module.1.split_last() {
            Some((_, rest)) => Some((module.0, rest.to_vec())),
            None => self.places[module.0].as_ref()?.parent.clone(),
        }
    }
}

/// A child module of `module`.
enum Child {
    Module(Module),
    Missing,
}

fn child(index: &Index<'_>, module: &Module, name: &str) -> Option<Child> {
    let layout = index.files[module.0].facts.rust.as_ref()?;
    match layout.mods.get(&(scope_key(&module.1), name.to_string()))? {
        ModTarget::Inline => {
            let mut scope = module.1.clone();
            scope.push(name.to_string());
            Some(Child::Module((module.0, scope)))
        }
        ModTarget::File(key) => Some(match index.file_of(*key) {
            Some(file) => Child::Module((file, Vec::new())),
            None => Child::Missing,
        }),
        ModTarget::Missing => Some(Child::Missing),
    }
}

/// What `module` binds `name` to: `Some(None)` for an item, `Some(Some(path))`
/// for a `use`.
fn binding<'a>(index: &Index<'a>, module: &Module, name: &str) -> Option<&'a Option<Vec<String>>> {
    let layout = index.files[module.0].facts.rust.as_ref()?;
    layout.bound.get(&(scope_key(&module.1), name.to_string()))
}

fn has_glob(index: &Index<'_>, module: &Module) -> bool {
    index.files[module.0]
        .facts
        .rust
        .as_ref()
        .is_some_and(|l| l.globs.contains(&scope_key(&module.1)))
}

fn file(file: usize) -> Resolution {
    Resolution::Internal(Target::File(file))
}

/// Follows `segments` from `start`: child modules are entered, and the first
/// name that is not one ends the path at the module that holds it.
fn walk(index: &Index<'_>, start: Module, segments: &[String]) -> Resolution {
    let tree = index.rust_tree();
    let mut current = start;
    for segment in segments {
        match segment.as_str() {
            "self" => continue,
            "super" => match tree.parent(&current) {
                Some(parent) => {
                    current = parent;
                    continue;
                }
                None => return Resolution::Unresolved,
            },
            _ => {}
        }
        match child(index, &current, segment) {
            Some(Child::Module(next)) => current = next,
            Some(Child::Missing) => return Resolution::Unresolved,
            None => {
                return if binding(index, &current, segment).is_some() || has_glob(index, &current) {
                    file(current.0)
                } else {
                    Resolution::Unresolved
                };
            }
        }
    }
    file(current.0)
}

/// A first segment that no module of the file holds: a crate.
fn crate_path(index: &Index<'_>, from: usize, name: &str, rest: &[String]) -> Resolution {
    if SYSTEM.contains(&name) {
        return Resolution::External(name.to_string());
    }
    match index.rust_tree().library(index, from, name) {
        Some(root) => walk(index, (root, Vec::new()), rest),
        None => Resolution::External(name.to_string()),
    }
}

fn resolve_use(index: &Index<'_>, from: usize, path: &UsePath, steps: usize) -> Resolution {
    let tree = index.rust_tree();
    let here: Module = (from, path.scope.clone());
    let Some((first, rest)) = path.segments.split_first() else {
        return Resolution::Unresolved;
    };
    match first.as_str() {
        "crate" => match &tree.places[from] {
            Some(place) => walk(index, (place.krate, Vec::new()), rest),
            None => Resolution::Unresolved,
        },
        "self" | "super" => walk(index, here, &path.segments),
        _ if path.absolute => crate_path(index, from, first, rest),
        name => {
            if child(index, &here, name).is_some() {
                return walk(index, here, &path.segments);
            }
            match binding(index, &here, name) {
                Some(None) => return file(from),
                Some(Some(target)) if steps < MAX_STEPS && target.first() != Some(first) => {
                    let mut segments = target.clone();
                    segments.extend_from_slice(rest);
                    let bound = UsePath {
                        scope: path.scope.clone(),
                        segments,
                        absolute: false,
                    };
                    return resolve_use(index, from, &bound, steps + 1);
                }
                _ => {}
            }
            crate_path(index, from, name, rest)
        }
    }
}

/// The module tree of a language's files, built once.
pub(super) fn tree_of<'i>(memo: &'i Memo, index: &Index<'_>) -> &'i Tree {
    memo.get_or_init(|| Tree::build(index))
}

struct Reader<'s> {
    source: &'s [u8],
    file: &'s FileInput,
    facts: Facts,
    layout: Layout,
    scope: Vec<String>,
    /// Directories, relative to the file's, that hold the modules it declares.
    bases: Vec<String>,
}

impl Reader<'_> {
    fn push(&mut self, kind: EdgeKind, reference: Reference) {
        self.facts.uses.push(Use {
            from: None,
            kind,
            reference,
        });
    }

    fn bind(&mut self, name: &str, path: Option<Vec<String>>) {
        self.layout
            .bound
            .entry((scope_key(&self.scope), name.to_string()))
            .or_insert(path);
    }

    fn visit(&mut self, node: Node<'_>, module_level: bool) {
        deeper(|| {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                match child.kind() {
                    "token_tree" => {}
                    "use_declaration" => {
                        if let Some(argument) = child.child_by_field_name("argument") {
                            self.leaves(argument, &mut Vec::new(), false);
                        }
                    }
                    "extern_crate_declaration" => self.extern_crate(child),
                    "mod_item" if module_level => self.module(child),
                    "function_item" | "struct_item" | "enum_item" | "union_item" | "trait_item"
                    | "type_item" | "const_item" | "static_item" | "macro_definition" => {
                        if module_level {
                            if let Some(name) = child.child_by_field_name("name") {
                                let name = text(name, self.source).to_string();
                                self.bind(&name, None);
                            }
                        }
                        self.visit(child, false);
                    }
                    _ => self.visit(child, false),
                }
            }
        })
    }

    fn extern_crate(&mut self, node: Node<'_>) {
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let name = text(name, self.source).to_string();
        if name == "self" {
            return;
        }
        let alias = node
            .child_by_field_name("alias")
            .map(|a| text(a, self.source).to_string());
        self.leaf(&[], vec![name], true, alias, false);
    }

    fn module(&mut self, node: Node<'_>) {
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let name = text(name, self.source).to_string();
        self.bind(&name, None);
        let at = (scope_key(&self.scope), name.clone());
        if let Some(body) = node.child_by_field_name("body") {
            self.layout.mods.insert(at, ModTarget::Inline);
            self.scope.push(name);
            self.visit(body, true);
            self.scope.pop();
            return;
        }
        match self.file_of(node, &name) {
            Some(key) => {
                self.layout.mods.insert(at, ModTarget::File(key));
                self.layout.children.push((self.scope.clone(), key));
                self.push(EdgeKind::Import, Reference::File(key));
            }
            None => {
                self.layout.mods.insert(at, ModTarget::Missing);
                self.push(EdgeKind::Import, Reference::Opaque);
            }
        }
    }

    /// The `path` a `#[path = "..."]` attribute of the module gives.
    fn path_attribute(&self, node: Node<'_>) -> Option<String> {
        let mut sibling = node.prev_named_sibling();
        while let Some(previous) = sibling {
            match previous.kind() {
                "attribute_item" => {
                    let attribute = previous.named_child(0)?;
                    let is_path = attribute
                        .named_child(0)
                        .is_some_and(|n| text(n, self.source) == "path");
                    if is_path {
                        let value = attribute.child_by_field_name("value")?;
                        return Some(text(value, self.source).trim_matches('"').to_string());
                    }
                }
                "line_comment" | "block_comment" => {}
                _ => return None,
            }
            sibling = previous.prev_named_sibling();
        }
        None
    }

    fn file_of(&self, node: Node<'_>, name: &str) -> Option<FileKey> {
        let inline: String = self.scope.iter().map(|s| format!("{s}/")).collect();
        if let Some(path) = self.path_attribute(node) {
            return self.file.resolve_relative(&format!("{inline}{path}"));
        }
        self.bases.iter().find_map(|base| {
            let stem = format!("{base}{inline}{name}");
            self.file
                .resolve_relative(&format!("{stem}.rs"))
                .or_else(|| self.file.resolve_relative(&format!("{stem}/mod.rs")))
        })
    }

    /// The segments of a path and whether it starts with `::`.
    fn segments(&self, node: Node<'_>) -> Option<(Vec<String>, bool)> {
        let mut reversed = Vec::new();
        let mut current = node;
        let mut absolute = false;
        loop {
            match current.kind() {
                "scoped_identifier" => {
                    reversed.push(text(current.child_by_field_name("name")?, self.source));
                    match current.child_by_field_name("path") {
                        Some(path) => current = path,
                        None => {
                            absolute = true;
                            break;
                        }
                    }
                }
                "identifier" | "crate" | "self" | "super" => {
                    reversed.push(text(current, self.source));
                    break;
                }
                _ => return None,
            }
        }
        reversed.reverse();
        Some((reversed.into_iter().map(str::to_string).collect(), absolute))
    }

    fn leaves(&mut self, node: Node<'_>, prefix: &mut Vec<String>, absolute: bool) {
        deeper(|| match node.kind() {
            "identifier" | "crate" | "self" | "super" | "scoped_identifier" => {
                if let Some((tail, abs)) = self.segments(node) {
                    self.leaf(prefix, tail, absolute || abs, None, false);
                }
            }
            "use_as_clause" => {
                let path = node
                    .child_by_field_name("path")
                    .and_then(|p| self.segments(p));
                if let Some((tail, abs)) = path {
                    let alias = node
                        .child_by_field_name("alias")
                        .map(|a| text(a, self.source).to_string());
                    self.leaf(prefix, tail, absolute || abs, alias, false);
                }
            }
            "use_wildcard" => {
                let path = node.named_child(0).and_then(|p| self.segments(p));
                if let Some((tail, abs)) = path {
                    self.leaf(prefix, tail, absolute || abs, None, true);
                }
            }
            "use_list" => {
                let mut cursor = node.walk();
                for item in node.named_children(&mut cursor) {
                    self.leaves(item, prefix, absolute);
                }
            }
            "scoped_use_list" => {
                let head = node
                    .child_by_field_name("path")
                    .and_then(|p| self.segments(p));
                let (tail, abs) = match head {
                    Some(found) => found,
                    None => (Vec::new(), true),
                };
                let before = prefix.len();
                prefix.extend(tail);
                if let Some(list) = node.child_by_field_name("list") {
                    self.leaves(list, prefix, absolute || abs);
                }
                prefix.truncate(before);
            }
            _ => {}
        })
    }

    fn leaf(
        &mut self,
        prefix: &[String],
        tail: Vec<String>,
        absolute: bool,
        alias: Option<String>,
        glob: bool,
    ) {
        let mut segments = prefix.to_vec();
        segments.extend(tail);
        if segments.len() > 1 && segments.last().is_some_and(|s| s == "self") {
            segments.pop();
        }
        if glob {
            self.layout.globs.insert(scope_key(&self.scope));
        } else if let Some(name) = alias.as_ref().or(segments.last()).cloned() {
            if name != "_" {
                self.bind(&name, Some(segments.clone()));
            }
        }
        let path = UsePath {
            scope: self.scope.clone(),
            segments,
            absolute,
        };
        self.push(EdgeKind::Import, Reference::Rust(Box::new(path)));
    }
}

/// Directories, relative to the file's, that hold the modules it declares.
fn bases(file: &FileInput, candidate: bool) -> Vec<String> {
    let stem = format!("{}/", file.file_stem());
    if file.has_name("mod.rs")
        || file.has_name("lib.rs")
        || file.has_name("main.rs")
        || file.has_name("build.rs")
    {
        vec![String::new()]
    } else if candidate {
        vec![String::new(), stem]
    } else {
        vec![stem]
    }
}

impl Language for Rust {
    fn declares_units(&self) -> bool {
        false
    }

    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let tree = syntax_tree(file, &tree_sitter_rust::LANGUAGE.into())?;
        let root = tree.root_node();
        let candidate = file.has_name("lib.rs")
            || file.has_name("main.rs")
            || file.has_name("build.rs")
            || ["tests", "examples", "benches", "bin"]
                .iter()
                .any(|d| file.in_dir(d));
        let mut reader = Reader {
            source: text.as_bytes(),
            file,
            facts: Facts {
                syntax_errors: root.has_error(),
                ..Facts::default()
            },
            layout: Layout {
                root_candidate: candidate,
                ..Layout::default()
            },
            scope: Vec::new(),
            bases: bases(file, candidate),
        };
        reader.visit(root, true);
        reader.facts.rust = Some(reader.layout);
        Some(reader.facts)
    }

    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution {
        match &usage.reference {
            Reference::File(key) => match index.file_of(*key) {
                Some(found) => file(found),
                None => Resolution::Skip,
            },
            Reference::Rust(path) => resolve_use(index, from, path, 0),
            _ => Resolution::Unresolved,
        }
    }
}
