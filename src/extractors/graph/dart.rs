//! Dart: what the graph reads from a file, and how it resolves a name.
//!
//! Dart modules are files, so Dart is graphed like JavaScript: no package
//! or namespace nodes, edges between files, and types as children of their
//! file. Flutter code is Dart; nothing here is Flutter specific.
//!
//! # What is read
//!
//! - Every `import`, `export`, `part` and `part of` directive with a URI is an
//!   `import` edge from the file. That is the one edge kind for all four:
//!   `export` re-exports a library's names and `part` and `part of` join
//!   files into one library, and each is a dependency of the file that
//!   writes it. A conditional import (`import 'a.dart' if (dart.library.io)
//!   'a_io.dart';`) gives one edge per URI it names. `part of my.lib;`
//!   names a library, not a file, and gives no edge.
//! - A URI is read as written. `dart:io` names an SDK library. `package:n/p`
//!   names the file `p` under `lib/` of the package `n`. Anything else
//!   (`../x.dart`, `src/x.dart`) is a path relative to the file's directory.
//!   A URI with another scheme (`file:`, `http:`) is never followed: the edge
//!   is `unresolved`.
//! - Classes (including class aliases such as `class A = B with C;`),
//!   mixins, enums, extensions and extension types are types, named as the
//!   metrics extractor names them. Dart has no nested types.
//! - `extends` and `with` clauses, and the `on` constraint of a mixin, give
//!   `extends` edges from the type. `implements` gives `implements` edges. An
//!   extension's `on` type is not inheritance and gives no edge.
//!   Mixins count as `extends` because `with` brings their code into the
//!   class, as a PHP trait does. Type arguments are not read. Dependency
//!   injection is not read.
//!
//! # How a URI resolves
//!
//! - A relative URI that names a file of the scan is `internal`. One that
//!   names no file of the scan is `unresolved`: this is what a `part
//!   'x.g.dart';` of generated code that is not checked in looks like.
//! - `package:n/p` is `internal` when the scan holds a `pubspec.yaml` whose
//!   `name` is `n` and a file `lib/p` beside it. `n` may be the package the
//!   file itself belongs to or another package of the scan (a monorepo).
//!   If that `pubspec.yaml` is in the scan and `lib/p` is not, the edge is
//!   `unresolved`. If no `pubspec.yaml` of the scan names `n`, the edge is
//!   `external`, in the package `n`. When several packages of the scan
//!   share a name, the one in the importing file's root wins, then the
//!   smallest path.
//! - `dart:x` is `external`, in the unit `dart:x`.
//!
//! # How a name resolves
//!
//! A name in a heritage clause (`extends Base`, `with p.Mixin`) is resolved
//! like Dart scopes it, from the library the file belongs to (the file, its
//! `part` files, or for a part file the library it is part of):
//!
//! 1. A type the library declares.
//! 2. A type an import brings in: the imported file declares it, or
//!    re-exports it with `export`, to a depth of 8 files. `show` and `hide`
//!    combinators are honored, on imports and on exports. A name written
//!    with a prefix (`p.Base`) is looked up only in imports `as p`, and a
//!    plain name only in imports with no prefix.
//! 3. A type of `dart:core` named without an import (`Object`, `Exception`,
//!    `Comparable`, ...): `external` in `dart:core`.
//! 4. Otherwise a type some library outside the scan holds. The scan cannot
//!    read it, so the name is attributed by elimination: the external
//!    imports the name could have come from (a `show` list that names it, or
//!    no `show` list, and no `hide` of it). Several imports of one package
//!    (`package:flutter/material.dart`, `package:flutter/widgets.dart`) are
//!    one candidate. If exactly one package is a candidate the edge is
//!    `external` in that package, even when SDK libraries are also imported,
//!    because those declare few types that code extends. If no package is a
//!    candidate and exactly one SDK library is, it is `external` in that
//!    library. With several candidate packages, or none, the edge is
//!    `unresolved`, except for the base classes of Flutter (`StatelessWidget`,
//!    `StatefulWidget`, `State`, `ChangeNotifier`, ...), which are `external`
//!    in `flutter` when that package is one of the candidates.
//!
//! The same type can be declared in several files. Of several declarations
//! that satisfy a lookup, the first import in source order wins.

use std::collections::HashSet;

use tree_sitter::Node;

use super::{Facts, FileInput, FileKey, Index, Language, Reference, Resolution, Target, Use};
use crate::extract::PathOrder;
use crate::extractors::parse::syntax_tree;
use crate::extractors::yaml;
use crate::report::EdgeKind;

pub(super) struct Dart;

/// How far an `export` chain is followed.
const EXPORT_DEPTH: usize = 8;

/// Types of `dart:core` that source names without an import.
const CORE: &[&str] = &[
    "Object",
    "Enum",
    "Record",
    "Function",
    "Exception",
    "Error",
    "ArgumentError",
    "StateError",
    "UnsupportedError",
    "UnimplementedError",
    "FormatException",
    "RangeError",
    "AssertionError",
    "TypeError",
    "Comparable",
    "Iterable",
    "Iterator",
    "List",
    "Map",
    "Set",
    "Future",
    "Stream",
    "String",
    "StringBuffer",
    "Pattern",
    "Match",
    "Sink",
    "Duration",
    "DateTime",
    "Uri",
    "RegExp",
    "BigInt",
    "Stopwatch",
    "StackTrace",
    "Type",
    "Symbol",
    "num",
    "int",
    "double",
    "bool",
];

/// The base classes of `package:flutter` that source extends. When `flutter`
/// is one of several candidate packages for one of these, it is the package.
const FLUTTER: &[&str] = &[
    "StatelessWidget",
    "StatefulWidget",
    "State",
    "InheritedWidget",
    "InheritedNotifier",
    "InheritedModel",
    "ChangeNotifier",
    "ValueNotifier",
    "LocalizationsDelegate",
    "CustomPainter",
    "WidgetsBindingObserver",
    "ThemeExtension",
    "Listenable",
    "Intent",
    "Action",
    "RenderBox",
    "SingleChildRenderObjectWidget",
    "LeafRenderObjectWidget",
    "ScrollController",
    "TextEditingController",
    "AnimationController",
];

/// Which directive a URI came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::extractors) enum Kind {
    Import,
    Export,
    Part,
    PartOf,
}

/// Where a directive's URI points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::extractors) enum Source {
    /// A relative URI that names this file of the scan.
    File(FileKey),
    /// `package:name/path`.
    Package(String, String),
    /// `dart:name`, as written.
    Sdk(String),
    /// A URI that names nothing the scan holds, or that is not followed.
    Opaque,
}

/// One `import`, `export`, `part` or `part of` directive, with what it
/// brings into scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::extractors) struct Directive {
    pub kind: Kind,
    pub source: Source,
    /// The `as` prefix of an import.
    pub prefix: Option<String>,
    pub show: Vec<String>,
    pub hide: Vec<String>,
}

impl Directive {
    /// The directive brings the name into scope.
    fn exposes(&self, name: &str) -> bool {
        (self.show.is_empty() || self.show.iter().any(|n| n == name))
            && !self.hide.iter().any(|n| n == name)
    }
}

/// A `pubspec.yaml`: the package name that `package:` URIs resolve against,
/// and where its `lib/` is.
pub struct Pubspec {
    input: FileInput,
    key: FileKey,
    root: usize,
    order: PathOrder,
    name: Option<String>,
}

pub(super) fn is_pubspec(file: &FileInput) -> bool {
    file.has_name("pubspec.yaml")
}

impl Pubspec {
    pub(super) fn read(file: &FileInput, text: &str) -> Self {
        let name = yaml::entries(text)
            .into_iter()
            .find(|e| e.doc == 0 && e.depth() == 0 && e.key == "name")
            .map(|e| e.value)
            .filter(|n| !n.is_empty());
        Self {
            input: file.clone(),
            key: file.key(),
            root: file.root_index(),
            order: file.path_order(),
            name,
        }
    }

    pub(super) fn key(&self) -> FileKey {
        self.key
    }

    pub(super) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub(super) fn rank(&self) -> (PathOrder, usize) {
        (self.order, self.root)
    }

    pub(super) fn root(&self) -> usize {
        self.root
    }

    /// The file `path` under this package's `lib/`.
    fn lib_file(&self, path: &str) -> Option<FileKey> {
        self.input.resolve_relative(&format!("lib/{path}"))
    }
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn children<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

/// The URI a `uri` node holds, without its quotes.
fn uri_text(node: Node<'_>, source: &[u8]) -> String {
    text(node, source)
        .trim()
        .trim_start_matches(['r', 'R'])
        .trim_matches(['\'', '"'])
        .to_string()
}

/// The URIs a directive names: the one URI, or a conditional import's
/// default and each alternative.
fn uris(node: Node<'_>, source: &[u8]) -> Vec<String> {
    match node.kind() {
        "uri" => vec![uri_text(node, source)],
        "configurable_uri" => children(node)
            .into_iter()
            .flat_map(|c| match c.kind() {
                "uri" => vec![c],
                "configuration_uri" => children(c)
                    .into_iter()
                    .filter(|u| u.kind() == "uri")
                    .collect(),
                _ => Vec::new(),
            })
            .map(|u| uri_text(u, source))
            .collect(),
        _ => Vec::new(),
    }
}

/// The `show` and `hide` name lists of a directive's combinators.
fn combinators(directive: Node<'_>, source: &[u8]) -> (Vec<String>, Vec<String>) {
    let (mut show, mut hide) = (Vec::new(), Vec::new());
    for combinator in children(directive)
        .into_iter()
        .filter(|c| c.kind() == "combinator")
    {
        let parts = children(combinator);
        let names = parts
            .iter()
            .filter(|c| c.kind() == "identifier")
            .map(|c| text(*c, source).to_string());
        match parts.first().map(|c| c.kind()) {
            Some("show") => show.extend(names),
            Some("hide") => hide.extend(names),
            _ => {}
        }
    }
    (show, hide)
}

/// The type a `type` node names: `Base`, or `p.Base` for a prefixed name.
fn type_name(node: Node<'_>, source: &[u8]) -> String {
    children(node)
        .into_iter()
        .filter(|c| c.kind() == "type_identifier")
        .map(|c| text(c, source))
        .collect::<Vec<_>>()
        .join(".")
}

struct Reader<'s> {
    source: &'s [u8],
    file: &'s FileInput,
    facts: Facts,
    used: std::collections::HashMap<String, u32>,
}

impl Reader<'_> {
    fn push(&mut self, from: Option<usize>, kind: EdgeKind, reference: Reference) {
        self.facts.uses.push(Use {
            from,
            kind,
            reference,
        });
    }

    fn source_of(&self, uri: &str) -> Source {
        if uri.starts_with("dart:") {
            Source::Sdk(uri.to_string())
        } else if let Some(rest) = uri.strip_prefix("package:") {
            match rest.split_once('/') {
                Some((name, path)) if !name.is_empty() && !path.is_empty() => {
                    Source::Package(name.to_string(), path.to_string())
                }
                _ => Source::Opaque,
            }
        } else {
            self.file
                .resolve_relative(uri)
                .map_or(Source::Opaque, Source::File)
        }
    }

    fn directive(&mut self, node: Node<'_>, kind: Kind) {
        let spec = if node.kind() == "import_specification" {
            Some(node)
        } else {
            None
        };
        let holder = spec.unwrap_or(node);
        let uri_node = holder
            .child_by_field_name("uri")
            .or_else(|| children(holder).into_iter().find(|c| c.kind() == "uri"));
        let Some(uri_node) = uri_node else {
            return;
        };
        let prefix = holder
            .child_by_field_name("alias")
            .map(|a| text(a, self.source).to_string());
        let (show, hide) = combinators(holder, self.source);
        for uri in uris(uri_node, self.source) {
            let directive = Directive {
                kind,
                source: self.source_of(&uri),
                prefix: prefix.clone(),
                show: show.clone(),
                hide: hide.clone(),
            };
            self.push(
                None,
                EdgeKind::Import,
                Reference::Directive(Box::new(directive)),
            );
        }
    }

    fn declare(&mut self, node: Node<'_>) {
        let Some(name) = crate::extractors::metrics::dart::type_name(node, self.source) else {
            return;
        };
        let mut qualified = name;
        let used = self.used.entry(qualified.clone()).or_insert(0);
        *used += 1;
        if *used > 1 {
            qualified = format!("{qualified}#{used}");
        }
        let this = self.facts.types.len();
        self.facts.types.push(qualified);
        self.heritage(node, this);
    }

    /// The `extends`, `with`, `on` and `implements` types under `node`.
    fn heritage(&mut self, root: Node<'_>, this: usize) {
        enum Item<'t> {
            Visit(Node<'t>),
            Type(Node<'t>, EdgeKind),
        }
        let mut stack = vec![Item::Visit(root)];
        while let Some(item) = stack.pop() {
            let node = match item {
                Item::Type(part, edge) => {
                    let name = type_name(part, self.source);
                    if !name.is_empty() {
                        self.push(Some(this), edge, Reference::Name(name));
                    }
                    continue;
                }
                Item::Visit(node) => node,
            };
            let edge = match node.kind() {
                "interfaces" => EdgeKind::Implements,
                _ => EdgeKind::Extends,
            };
            let direct = matches!(
                node.kind(),
                "superclass" | "mixin_application" | "mixin_declaration" | "mixins" | "interfaces"
            );
            for part in children(node).into_iter().rev() {
                match part.kind() {
                    "type" if direct => stack.push(Item::Type(part, edge)),
                    "superclass"
                    | "mixins"
                    | "interfaces"
                    | "mixin_application"
                    | "mixin_application_class" => stack.push(Item::Visit(part)),
                    _ => {}
                }
            }
        }
    }
}

impl Language for Dart {
    fn declares_units(&self) -> bool {
        false
    }

    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let tree = syntax_tree(file, &tree_sitter_dart::LANGUAGE.into())?;
        let root = tree.root_node();
        let mut reader = Reader {
            source: text.as_bytes(),
            file,
            facts: Facts {
                syntax_errors: root.has_error(),
                ..Facts::default()
            },
            used: std::collections::HashMap::new(),
        };
        for node in children(root) {
            match node.kind() {
                "import_or_export" => {
                    for directive in children(node) {
                        match directive.kind() {
                            "library_import" => {
                                for spec in children(directive)
                                    .into_iter()
                                    .filter(|c| c.kind() == "import_specification")
                                {
                                    reader.directive(spec, Kind::Import);
                                }
                            }
                            "library_export" => reader.directive(directive, Kind::Export),
                            _ => {}
                        }
                    }
                }
                "part_directive" => reader.directive(node, Kind::Part),
                "part_of_directive" => reader.directive(node, Kind::PartOf),
                "class_declaration"
                | "mixin_declaration"
                | "enum_declaration"
                | "extension_declaration"
                | "extension_type_declaration" => reader.declare(node),
                _ => {}
            }
        }
        Some(reader.facts)
    }

    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution {
        match &usage.reference {
            Reference::Directive(directive) => resolve_source(index, from, &directive.source),
            Reference::Name(name) => resolve_name(index, from, name),
            _ => Resolution::Unresolved,
        }
    }
}

/// What a URI names.
fn resolve_source(index: &Index<'_>, from: usize, source: &Source) -> Resolution {
    match source {
        Source::File(key) => match index.file_of(*key) {
            Some(file) => Resolution::Internal(Target::File(file)),
            None => Resolution::Skip,
        },
        Source::Sdk(library) => Resolution::External(library.clone()),
        Source::Opaque => Resolution::Unresolved,
        Source::Package(name, path) => match index.pubspec(from, name) {
            None => Resolution::External(name.clone()),
            Some(pubspec) => match pubspec.lib_file(path) {
                None => Resolution::Unresolved,
                Some(key) => match index.file_of(key) {
                    Some(file) => Resolution::Internal(Target::File(file)),
                    None => Resolution::Skip,
                },
            },
        },
    }
}

/// The file a directive of `from` leads to, when it is in the scan.
fn target_file(index: &Index<'_>, from: usize, directive: &Directive) -> Option<usize> {
    match resolve_source(index, from, &directive.source) {
        Resolution::Internal(Target::File(file)) => Some(file),
        _ => None,
    }
}

fn directives<'a>(index: &Index<'a>, file: usize) -> impl Iterator<Item = &'a Directive> {
    index
        .facts(file)
        .uses
        .iter()
        .filter_map(|usage| match &usage.reference {
            Reference::Directive(directive) => Some(&**directive),
            _ => None,
        })
}

/// The files of the library `from` belongs to: the library's own file first,
/// then its parts. A part file belongs to the library it is `part of`.
fn library(index: &Index<'_>, from: usize) -> Vec<usize> {
    let root = directives(index, from)
        .filter(|d| d.kind == Kind::PartOf)
        .find_map(|d| target_file(index, from, d))
        .unwrap_or(from);
    let mut files = vec![root];
    for part in directives(index, root).filter(|d| d.kind == Kind::Part) {
        if let Some(file) = target_file(index, root, part) {
            if !files.contains(&file) {
                files.push(file);
            }
        }
    }
    if !files.contains(&from) {
        files.push(from);
    }
    files
}

fn declared(index: &Index<'_>, file: usize, name: &str) -> Option<Resolution> {
    index
        .facts(file)
        .types
        .iter()
        .position(|t| t == name)
        .map(|t| Resolution::Internal(Target::Type(file, t)))
}

/// A type that `file` declares or re-exports.
fn exported(
    index: &Index<'_>,
    file: usize,
    name: &str,
    depth: usize,
    seen: &mut HashSet<usize>,
) -> Option<Resolution> {
    if let Some(found) = declared(index, file, name) {
        return Some(found);
    }
    if depth == 0 || !seen.insert(file) {
        return None;
    }
    for export in directives(index, file).filter(|d| d.kind == Kind::Export && d.exposes(name)) {
        if let Some(target) = target_file(index, file, export) {
            if let Some(found) = exported(index, target, name, depth - 1, seen) {
                return Some(found);
            }
        }
    }
    None
}

fn resolve_name(index: &Index<'_>, from: usize, written: &str) -> Resolution {
    let (prefix, name) = match written.split_once('.') {
        Some((prefix, name)) => (Some(prefix), name),
        None => (None, written),
    };
    let files = library(index, from);
    if prefix.is_none() {
        for &file in &files {
            if let Some(found) = declared(index, file, name) {
                return found;
            }
        }
    }
    let mut packages: Vec<String> = Vec::new();
    let mut sdk: Vec<String> = Vec::new();
    for &file in &files {
        for import in directives(index, file)
            .filter(|d| d.kind == Kind::Import && d.prefix.as_deref() == prefix && d.exposes(name))
        {
            match &import.source {
                Source::File(_) | Source::Package(..) => match target_file(index, file, import) {
                    Some(target) => {
                        if let Some(found) =
                            exported(index, target, name, EXPORT_DEPTH, &mut HashSet::new())
                        {
                            return found;
                        }
                    }
                    None => {
                        if let Source::Package(package, _) = &import.source {
                            if index.pubspec(file, package).is_none() && !packages.contains(package)
                            {
                                packages.push(package.clone());
                            }
                        }
                    }
                },
                Source::Sdk(library) => {
                    if !sdk.contains(library) {
                        sdk.push(library.clone());
                    }
                }
                Source::Opaque => {}
            }
        }
    }
    if prefix.is_none() && CORE.contains(&name) {
        return Resolution::External("dart:core".to_string());
    }
    if prefix.is_none() && FLUTTER.contains(&name) && packages.iter().any(|p| p == "flutter") {
        return Resolution::External("flutter".to_string());
    }
    match (packages.as_slice(), sdk.as_slice()) {
        ([package], _) => Resolution::External(package.clone()),
        ([], [library]) => Resolution::External(library.clone()),
        _ => Resolution::Unresolved,
    }
}
