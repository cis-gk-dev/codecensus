//! C#: what the graph reads from a file, and how it resolves a name.
//!
//! # What is read
//!
//! - The file's unit is its namespace: a file-scoped `namespace A.B;`, a block
//!   `namespace A.B { }` or nested blocks (`A { B { } }` is `A.B`). The unit
//!   is the namespace of the first type the file declares, or of its first
//!   namespace when it declares no type. A file that declares types in
//!   several namespaces is placed in the first one; that is a known gap. No
//!   namespace is the global namespace, the empty unit.
//! - Every `using` is an `import` edge from the file: a namespace
//!   (`using A.B;`), a static import (`using static A.B.C;`, named as a type),
//!   an alias (`using X = A.B.C;`) or a `global using`, which also applies to
//!   every other file under the same scan root. A `using` inside a namespace
//!   block is read as if it were at the top of the file.
//! - Classes, structs, interfaces, enums and records are types, named by their
//!   path within the file (`Outer.Inner`), as the metrics extractor names
//!   them. Types declared inside method bodies are not graph nodes. A partial
//!   class declared in several files is one type node per declaration, as it
//!   is in the metrics; a reference from another file resolves to one of the
//!   declarations (see below).
//! - A base list gives edges from the type. The syntax does not say whether a
//!   base is a class or an interface, so the first base of a class or record
//!   is `extends` unless its name looks like an interface (`I` and an upper
//!   case letter: `IRepository`); every other base is `implements`. A struct
//!   and an interface never extend a class: a struct's bases are `implements`
//!   and an interface's are `extends`.
//! - Dependency injection is read where it is statically obvious: a
//!   constructor parameter (including a primary constructor's) whose type is
//!   an interface the scan declares gives an `injects` edge from the declaring
//!   type. Type arguments are targets too (`IEnumerable<IHandler>`). A
//!   parameter of any other type (a class, a framework interface, a primitive)
//!   gives no edge, and neither does registration code: `AddScoped<I, T>()`
//!   and attributes are not read.
//!
//! # How a name resolves
//!
//! Resolution is by namespace and type name against what the scan declared.
//!
//! A qualified name (`A.B.C`) is tried first under each enclosing namespace of
//! the file and each `using` namespace (C# reads `Bar.Baz` inside
//! `namespace A` as `A.Bar.Baz`), then as written, split at every dot into a
//! namespace and a type path. If some declared type matches, the target is
//! `internal`. If none matches but a prefix of the name is a declared
//! namespace, the type is missing from it: `unresolved`. Otherwise no
//! namespace of the scan holds it: `external`, in the namespace before the
//! last segment.
//!
//! A simple name tries, in order: a type declared in the same file; a
//! `using` alias; the file's namespace, then each enclosing namespace out to
//! the global one; a type in a namespace imported by `using` (the file's own
//! and the root's `global using`s). A name nothing explains is `unresolved`,
//! even when a namespace outside the scan is imported and could hold it.
//!
//! The same namespace and type can be declared in several files (partial
//! classes, copied projects). A type declared in the referencing file wins;
//! then the declaration in the referencing file's own root; then the smallest
//! path within its root, then the lowest root index. The choice does not depend
//! on the order the roots were given in, except between declarations whose
//! relative paths are equal.
//!
//! A `using` of a namespace the scan declares is `internal` and targets the
//! namespace; of any other, `external`.

use tree_sitter::Node;

use super::{Facts, FileInput, Index, Language, Reference, Resolution, Target, Use};
use crate::extractors::parse::syntax_tree;
use crate::report::EdgeKind;

pub(super) struct CSharp;

/// Nesting followed in a name, a type or a namespace; deeper is ignored.
const MAX_DEPTH: usize = 128;

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn children<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

fn is_type_declaration(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "struct_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
    )
}

/// The name a type reference spells: `A.B.C` for a qualified name, the base
/// name for a generic, the name without `global::` for an aliased one.
fn type_name(node: Node<'_>, source: &[u8]) -> Option<String> {
    type_name_at(node, source, 0)
}

fn type_name_at(node: Node<'_>, source: &[u8], depth: usize) -> Option<String> {
    if depth > MAX_DEPTH {
        return None;
    }
    match node.kind() {
        "identifier" => Some(text(node, source).to_string()),
        "generic_name" => children(node)
            .into_iter()
            .find(|c| c.kind() == "identifier")
            .map(|c| text(c, source).to_string()),
        "qualified_name" => {
            let qualifier =
                type_name_at(node.child_by_field_name("qualifier")?, source, depth + 1)?;
            let name = type_name_at(node.child_by_field_name("name")?, source, depth + 1)?;
            Some(format!("{qualifier}.{name}"))
        }
        "alias_qualified_name" => {
            type_name_at(node.child_by_field_name("name")?, source, depth + 1)
        }
        _ => None,
    }
}

/// Every name a type mentions, type arguments included.
fn type_names(node: Node<'_>, source: &[u8], out: &mut Vec<String>) {
    type_names_at(node, source, out, 0);
}

fn type_names_at(node: Node<'_>, source: &[u8], out: &mut Vec<String>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    match node.kind() {
        "identifier" | "alias_qualified_name" => {
            out.extend(type_name(node, source));
        }
        "qualified_name" => {
            out.extend(type_name(node, source));
            if let Some(name) = node.child_by_field_name("name") {
                type_arguments(name, source, out, depth + 1);
            }
        }
        "generic_name" => {
            out.extend(type_name(node, source));
            type_arguments(node, source, out, depth);
        }
        "array_type" | "nullable_type" => {
            for child in children(node).into_iter().filter(Node::is_named) {
                type_names_at(child, source, out, depth + 1);
            }
        }
        _ => {}
    }
}

/// The names in the type arguments of a `generic_name`; nothing for any other node.
fn type_arguments(node: Node<'_>, source: &[u8], out: &mut Vec<String>, depth: usize) {
    if node.kind() != "generic_name" {
        return;
    }
    for child in children(node) {
        if child.kind() == "type_argument_list" {
            for argument in children(child).into_iter().filter(Node::is_named) {
                type_names_at(argument, source, out, depth + 1);
            }
        }
    }
}

/// `IRepository`: an `I` and an upper case letter.
fn looks_like_interface(name: &str) -> bool {
    let simple = name.rsplit('.').next().unwrap_or(name);
    let mut chars = simple.chars();
    chars.next() == Some('I') && chars.next().is_some_and(char::is_uppercase)
}

struct Reader<'s> {
    source: &'s [u8],
    facts: Facts,
    /// The namespace of the first type, and of the first namespace.
    first_type_unit: Option<String>,
    first_unit: Option<String>,
    /// How often a qualified type name was used, to keep names unique like
    /// the metrics extractor does.
    used: std::collections::HashMap<String, u32>,
}

impl Reader<'_> {
    fn using(&mut self, node: Node<'_>) {
        let parts = children(node);
        let global = parts.iter().any(|c| c.kind() == "global");
        let is_static = parts.iter().any(|c| c.kind() == "static");
        let alias = node.child_by_field_name("name");
        let target = parts
            .iter()
            .rev()
            .find(|c| matches!(c.kind(), "qualified_name" | "identifier" | "generic_name"))
            .filter(|c| alias.is_none_or(|a| a.id() != c.id()));
        let Some(target) = target.and_then(|t| type_name(*t, self.source)) else {
            return;
        };
        let reference = match (alias, is_static) {
            (Some(alias), _) => Reference::Alias(text(alias, self.source).to_string(), target),
            (None, true) => Reference::Path(target),
            (None, false) => Reference::Wildcard(target),
        };
        let reference = if global {
            Reference::Global(Box::new(reference))
        } else {
            reference
        };
        self.facts.uses.push(Use {
            from: None,
            kind: EdgeKind::Import,
            reference,
        });
    }

    /// Declares one type and visits its member types.
    fn declare(&mut self, node: Node<'_>, parent: &str, unit: &str, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let mut qualified = if parent.is_empty() {
            text(name, self.source).to_string()
        } else {
            format!("{parent}.{}", text(name, self.source))
        };
        let used = self.used.entry(qualified.clone()).or_insert(0);
        *used += 1;
        if *used > 1 {
            qualified = format!("{qualified}#{used}");
        }
        let this = self.facts.types.len();
        self.facts.types.push(qualified.clone());
        let interface = node.kind() == "interface_declaration";
        self.facts.interfaces.resize(this, false);
        self.facts.interfaces.push(interface);
        if self.first_type_unit.is_none() {
            self.first_type_unit = Some(unit.to_string());
        }

        let parts = children(node);
        if let Some(bases) = parts.iter().find(|c| c.kind() == "base_list") {
            let class_like = matches!(node.kind(), "class_declaration" | "record_declaration");
            let mut first = true;
            for base in children(*bases).into_iter().filter(Node::is_named) {
                let Some(name) = type_name(base, self.source) else {
                    continue;
                };
                let extends = interface || (first && class_like && !looks_like_interface(&name));
                let kind = if extends {
                    EdgeKind::Extends
                } else {
                    EdgeKind::Implements
                };
                first = false;
                self.facts.uses.push(Use {
                    from: Some(this),
                    kind,
                    reference: Reference::Name(name),
                });
            }
        }

        // Primary constructor parameters, then each constructor's.
        let mut lists: Vec<Node<'_>> = parts
            .iter()
            .filter(|c| c.kind() == "parameter_list")
            .copied()
            .collect();
        let body = node.child_by_field_name("body");
        let members = body.map(children).unwrap_or_default();
        lists.extend(
            members
                .iter()
                .filter(|m| m.kind() == "constructor_declaration")
                .filter_map(|m| m.child_by_field_name("parameters")),
        );
        for list in lists {
            for parameter in children(list)
                .into_iter()
                .filter(|p| p.kind() == "parameter")
            {
                let mut names = Vec::new();
                if let Some(ty) = parameter.child_by_field_name("type") {
                    type_names(ty, self.source, &mut names);
                }
                self.facts.uses.extend(names.into_iter().map(|name| Use {
                    from: Some(this),
                    kind: EdgeKind::Injects,
                    reference: Reference::Injected(name),
                }));
            }
        }

        for member in members {
            if is_type_declaration(member.kind()) {
                self.declare(member, &qualified, unit, depth + 1);
            }
        }
    }

    /// Visits a namespace body or the compilation unit.
    fn visit(&mut self, container: Node<'_>, unit: &str, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for node in children(container) {
            match node.kind() {
                "using_directive" => self.using(node),
                kind if is_type_declaration(kind) => self.declare(node, "", unit, depth),
                "namespace_declaration" | "file_scoped_namespace_declaration" => {
                    let Some(name) = node.child_by_field_name("name") else {
                        continue;
                    };
                    let name = text(name, self.source).replace(char::is_whitespace, "");
                    let nested = if unit.is_empty() {
                        name
                    } else {
                        format!("{unit}.{name}")
                    };
                    if self.first_unit.is_none() {
                        self.first_unit = Some(nested.clone());
                    }
                    match node.child_by_field_name("body") {
                        Some(body) => self.visit(body, &nested, depth + 1),
                        None => self.visit(node, &nested, depth + 1),
                    }
                }
                _ => {}
            }
        }
    }
}

impl Language for CSharp {
    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let tree = syntax_tree(file, &tree_sitter_c_sharp::LANGUAGE.into())?;
        let root = tree.root_node();
        let mut reader = Reader {
            source: text.as_bytes(),
            facts: Facts {
                syntax_errors: root.has_error(),
                ..Facts::default()
            },
            first_type_unit: None,
            first_unit: None,
            used: std::collections::HashMap::new(),
        };
        reader.visit(root, "", 0);
        let mut facts = reader.facts;
        facts.unit = reader
            .first_type_unit
            .or(reader.first_unit)
            .unwrap_or_default();
        Some(facts)
    }

    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution {
        resolve_reference(index, from, &usage.reference)
    }
}

fn resolve_reference(index: &Index<'_>, from: usize, reference: &Reference) -> Resolution {
    match reference {
        Reference::Global(inner) => resolve_reference(index, from, inner),
        Reference::Path(path) => resolve_qualified(index, from, path),
        Reference::Wildcard(namespace) => resolve_namespace(index, from, namespace),
        Reference::Alias(_, target) => match resolve_namespace(index, from, target) {
            Resolution::Internal(unit) => Resolution::Internal(unit),
            _ => resolve_qualified(index, from, target),
        },
        Reference::Name(name) if name.contains('.') => resolve_written(index, from, name),
        Reference::Name(name) => resolve_simple(index, from, name),
        Reference::Injected(name) => {
            match resolve_reference(index, from, &Reference::Name(name.clone())) {
                Resolution::Internal(Target::Type(f, t)) if index.is_interface(f, t) => {
                    Resolution::Internal(Target::Type(f, t))
                }
                _ => Resolution::Skip,
            }
        }
        _ => Resolution::Unresolved,
    }
}

/// The namespace itself when the scan declares it, else a type whose members
/// are imported, else outside the scan.
fn resolve_namespace(index: &Index<'_>, from: usize, namespace: &str) -> Resolution {
    if index.has_unit(namespace) {
        return Resolution::Internal(Target::Unit(namespace.to_string()));
    }
    match resolve_qualified(index, from, namespace) {
        Resolution::External(_) => Resolution::External(namespace.to_string()),
        other => other,
    }
}

/// `namespace` and each namespace around it, innermost first, then the global
/// namespace.
fn enclosing(namespace: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut current = namespace;
    while !current.is_empty() {
        out.push(current);
        current = current.rsplit_once('.').map_or("", |(outer, _)| outer);
    }
    out.push("");
    out
}

/// The type `path` names, splitting it into namespace and type path at every
/// dot. `None` when no declared type matches.
fn find_type(index: &Index<'_>, from: usize, path: &str) -> Option<(usize, usize)> {
    let segments: Vec<&str> = path.split('.').collect();
    (0..segments.len()).rev().find_map(|split| {
        let (unit, name) = (segments[..split].join("."), segments[split..].join("."));
        index.find(from, &unit, &name)
    })
}

/// A fully qualified name, as an import or a base written out in full.
fn resolve_qualified(index: &Index<'_>, from: usize, path: &str) -> Resolution {
    if let Some((file, ty)) = find_type(index, from, path) {
        return Resolution::Internal(Target::Type(file, ty));
    }
    let segments: Vec<&str> = path.split('.').collect();
    if (1..segments.len()).any(|split| index.has_unit(&segments[..split].join("."))) {
        return Resolution::Unresolved;
    }
    Resolution::External(segments[..segments.len() - 1].join("."))
}

/// The usings that apply to `from`: its own and its root's global ones.
fn imported_namespaces<'a>(index: &Index<'a>, from: usize) -> Vec<&'a str> {
    let own = index.facts(from).uses.iter().map(|u| &u.reference);
    let global = index.globals(index.root_of(from));
    own.chain(global.iter().copied())
        .filter_map(|reference| match reference {
            Reference::Wildcard(namespace) => Some(namespace.as_str()),
            Reference::Global(inner) => match inner.as_ref() {
                Reference::Wildcard(namespace) => Some(namespace.as_str()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn aliases<'a>(index: &Index<'a>, from: usize) -> Vec<(&'a str, &'a str)> {
    let own = index.facts(from).uses.iter().map(|u| &u.reference);
    let global = index.globals(index.root_of(from));
    own.chain(global.iter().copied())
        .filter_map(|reference| match reference {
            Reference::Alias(alias, target) => Some((alias.as_str(), target.as_str())),
            Reference::Global(inner) => match inner.as_ref() {
                Reference::Alias(alias, target) => Some((alias.as_str(), target.as_str())),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// A qualified name in type position: `Outer.Inner`, `Ns.Type` relative to an
/// enclosing namespace or a using, or a full name.
fn resolve_written(index: &Index<'_>, from: usize, name: &str) -> Resolution {
    let (head, rest) = name.split_once('.').expect("caller checked for a dot");
    let file = index.facts(from);
    // A nested type of a type the file can name.
    if !index.has_unit(head) {
        if let Resolution::Internal(Target::Type(f, t)) = resolve_simple(index, from, head) {
            let (unit, outer) = index.type_at(f, t);
            if let Some((f, t)) = index.find_in(f, from, unit, &format!("{outer}.{rest}")) {
                return Resolution::Internal(Target::Type(f, t));
            }
        }
    }
    for (alias, target) in aliases(index, from) {
        if alias == head {
            return resolve_qualified(index, from, &format!("{target}.{rest}"));
        }
    }
    let mut prefixes = enclosing(&file.unit);
    prefixes.extend(imported_namespaces(index, from));
    for prefix in prefixes.into_iter().filter(|p| !p.is_empty()) {
        if let Some((f, t)) = find_type(index, from, &format!("{prefix}.{name}")) {
            return Resolution::Internal(Target::Type(f, t));
        }
    }
    resolve_qualified(index, from, name)
}

fn resolve_simple(index: &Index<'_>, from: usize, name: &str) -> Resolution {
    let file = index.facts(from);
    let nested = format!(".{name}");
    if let Some(t) = file
        .types
        .iter()
        .position(|t| t == name || t.ends_with(&nested))
    {
        return Resolution::Internal(Target::Type(from, t));
    }
    for (alias, target) in aliases(index, from) {
        if alias == name {
            return resolve_qualified(index, from, target);
        }
    }
    for namespace in enclosing(&file.unit) {
        if let Some((f, t)) = index.find(from, namespace, name) {
            return Resolution::Internal(Target::Type(f, t));
        }
    }
    for namespace in imported_namespaces(index, from) {
        if let Some((f, t)) = index.find(from, namespace, name) {
            return Resolution::Internal(Target::Type(f, t));
        }
    }
    Resolution::Unresolved
}
