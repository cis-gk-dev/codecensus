//! Java: what the graph reads from a file, and how it resolves a name.
//!
//! # What is read
//!
//! - The `package` declaration is the file's unit. No declaration is the
//!   default package, the empty unit.
//! - Every import is an `import` edge from the file: single-type
//!   (`a.b.C`), on-demand (`a.b.*`) or static (`import static a.b.C.m`,
//!   `import static a.b.C.*`).
//! - Every class, interface, enum, record and annotation type declared as a
//!   top-level or member type is a type, named by its path within the file
//!   (`Outer.Inner`), as the metrics extractor names it. Types declared inside
//!   method bodies and anonymous classes are not graph nodes.
//! - `extends` and `implements` clauses give `extends` and `implements`
//!   edges from the type. An interface that extends interfaces gives
//!   `extends` edges.
//! - Dependency injection is read only where an annotation declares it: a
//!   field, constructor or method annotated `@Autowired`, `@Inject`,
//!   `@Resource` or `@EJB` gives an `injects` edge from the declaring type to
//!   the field's type, or to each parameter's type. Type arguments are
//!   targets too (`@Autowired List<Handler>` reaches `List` and `Handler`).
//!   Implicit constructor injection, with no annotation, and wiring in XML or
//!   configuration classes are not read.
//!
//! # How a name resolves
//!
//! Resolution is by package and type name against what the scan declared.
//!
//! A fully qualified name (an import, or a qualified name in type position)
//! is split at every dot into a package and a type path. If some declared type
//! matches, the target is `internal`. If none matches but a prefix of the name
//! is a declared package, the type is missing from it: `unresolved`.
//! Otherwise no package of the scan holds it: `external`, in the package made
//! of the leading lowercase segments.
//!
//! A simple name in type position (`extends Base`) tries, in order, the
//! Java scoping rules: a type declared in the same file; a single-type import
//! whose last segment is the name; a type in the same package; a type in a
//! package imported on demand; a `java.lang` type (`external`). A simple name
//! nothing explains is `unresolved`, even when an on-demand import of a
//! package outside the scan could hold it.
//!
//! The same fully qualified name can be declared in several files, such as a
//! package copied into two roots, or `src/main` and `src/test` holding the
//! same class. A type declared in the referencing file always wins. Otherwise
//! the declaration in the referencing file's own root wins; failing that, the
//! one with the smallest path relative to its root, then the lowest root
//! index. The choice does not depend on the order the roots were given in,
//! except between declarations whose relative paths are equal.
//!
//! An on-demand import of a declared package is `internal` and targets the
//! package; of a package the scan does not declare, `external`.

use tree_sitter::Node;

use super::{Facts, FileInput, Index, Language, Reference, Resolution, Target, Use};
use crate::extractors::parse::syntax_tree;
use crate::report::EdgeKind;

pub(super) struct Java;

/// Simple names of annotations that declare injection.
const INJECTION_ANNOTATIONS: &[&str] = &["Autowired", "Inject", "Resource", "EJB"];

/// Types of `java.lang` that source commonly names without an import.
const JAVA_LANG: &[&str] = &[
    "Object",
    "String",
    "Exception",
    "RuntimeException",
    "Error",
    "Throwable",
    "IllegalArgumentException",
    "IllegalStateException",
    "UnsupportedOperationException",
    "Thread",
    "Runnable",
    "Comparable",
    "Iterable",
    "CharSequence",
    "Number",
    "Enum",
    "Record",
    "AutoCloseable",
    "Cloneable",
    "Void",
    "Integer",
    "Long",
    "Double",
    "Boolean",
];

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn compact(node: Node<'_>, source: &[u8]) -> String {
    text(node, source)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

fn children<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

fn child_of_kind<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    children(node).into_iter().find(|c| c.kind() == kind)
}

/// The names a type reference mentions. With `arguments`, type arguments
/// count too; without, only the base type.
fn type_names(root: Node<'_>, source: &[u8], arguments: bool, out: &mut Vec<String>) {
    enum Item<'t> {
        Node(Node<'t>, bool),
        Name(Node<'t>),
    }
    let mut stack = vec![Item::Node(root, arguments)];
    while let Some(item) = stack.pop() {
        let (node, arguments) = match item {
            Item::Name(node) => {
                out.push(compact(node, source));
                continue;
            }
            Item::Node(node, arguments) => (node, arguments),
        };
        match node.kind() {
            "type_identifier" | "scoped_type_identifier" => out.push(compact(node, source)),
            "generic_type" => {
                let kids = children(node);
                for child in kids.into_iter().rev() {
                    match child.kind() {
                        "type_identifier" | "scoped_type_identifier" => {
                            stack.push(Item::Name(child));
                        }
                        "type_arguments" if arguments => stack.push(Item::Node(child, true)),
                        _ => {}
                    }
                }
            }
            "array_type" => {
                if let Some(element) = node.child_by_field_name("element") {
                    stack.push(Item::Node(element, arguments));
                }
            }
            "type_arguments" | "wildcard" if arguments => {
                for child in children(node).into_iter().filter(Node::is_named).rev() {
                    stack.push(Item::Node(child, true));
                }
            }
            _ => {}
        }
    }
}

fn is_injection_marked(member: Node<'_>, source: &[u8]) -> bool {
    let Some(modifiers) = child_of_kind(member, "modifiers") else {
        return false;
    };
    children(modifiers).into_iter().any(|m| {
        matches!(m.kind(), "marker_annotation" | "annotation")
            && m.child_by_field_name("name").is_some_and(|name| {
                let name = compact(name, source);
                INJECTION_ANNOTATIONS.contains(&name.rsplit('.').next().unwrap_or(""))
            })
    })
}

/// The type nodes of a `super_interfaces`, `extends_interfaces` or `superclass`.
fn supertypes<'t>(clause: Node<'t>) -> Vec<Node<'t>> {
    match child_of_kind(clause, "type_list") {
        Some(list) => children(list).into_iter().filter(Node::is_named).collect(),
        None => children(clause)
            .into_iter()
            .filter(|c| c.is_named() && c.kind() != "comment")
            .collect(),
    }
}

fn is_type_declaration(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration"
    )
}

impl Java {
    fn imports(root: Node<'_>, source: &[u8], facts: &mut Facts) {
        for node in children(root) {
            match node.kind() {
                "package_declaration" if facts.unit.is_empty() => {
                    if let Some(name) = children(node)
                        .into_iter()
                        .find(|c| matches!(c.kind(), "scoped_identifier" | "identifier"))
                    {
                        facts.unit = compact(name, source);
                    }
                }
                "import_declaration" => {
                    let parts = children(node);
                    let Some(name) = parts
                        .iter()
                        .find(|c| matches!(c.kind(), "scoped_identifier" | "identifier"))
                    else {
                        continue;
                    };
                    let name = compact(*name, source);
                    let wildcard = parts.iter().any(|c| c.kind() == "asterisk");
                    let is_static = parts.iter().any(|c| c.kind() == "static");
                    let reference = match (wildcard, is_static) {
                        (true, _) => Reference::Wildcard(name),
                        (false, true) => Reference::StaticMember(name),
                        (false, false) => Reference::Path(name),
                    };
                    facts.uses.push(Use {
                        from: None,
                        kind: EdgeKind::Import,
                        reference,
                    });
                }
                _ => {}
            }
        }
    }

    /// The member and nested type declarations of a type, in source order.
    fn members<'t>(declaration: Node<'t>) -> Vec<Node<'t>> {
        let Some(body) = declaration.child_by_field_name("body") else {
            return Vec::new();
        };
        let body = if body.kind() == "enum_body" {
            match child_of_kind(body, "enum_body_declarations") {
                Some(declarations) => declarations,
                None => return Vec::new(),
            }
        } else {
            body
        };
        children(body)
    }

    /// Adds one type's facts, and returns its member types to visit.
    fn declare<'t>(
        declaration: Node<'t>,
        qualified: String,
        source: &[u8],
        facts: &mut Facts,
    ) -> Vec<(Node<'t>, String)> {
        let this = facts.types.len();
        facts.types.push(qualified.clone());
        let mut uses = |kind, nodes: Vec<Node<'_>>, arguments: bool| {
            for node in nodes {
                let mut names = Vec::new();
                type_names(node, source, arguments, &mut names);
                facts.uses.extend(names.into_iter().map(|name| Use {
                    from: Some(this),
                    kind,
                    reference: Reference::Name(name),
                }));
            }
        };

        let is_interface = declaration.kind() == "interface_declaration";
        if let Some(superclass) = declaration.child_by_field_name("superclass") {
            uses(EdgeKind::Extends, supertypes(superclass), false);
        }
        if let Some(interfaces) = declaration.child_by_field_name("interfaces") {
            uses(EdgeKind::Implements, supertypes(interfaces), false);
        }
        if is_interface {
            if let Some(extended) = child_of_kind(declaration, "extends_interfaces") {
                uses(EdgeKind::Extends, supertypes(extended), false);
            }
        }

        let mut nested = Vec::new();
        for member in Self::members(declaration) {
            match member.kind() {
                kind if is_type_declaration(kind) => {
                    if let Some(name) = member.child_by_field_name("name") {
                        nested.push((member, format!("{qualified}.{}", text(name, source))));
                    }
                }
                "field_declaration" if is_injection_marked(member, source) => {
                    let ty = member.child_by_field_name("type");
                    uses(EdgeKind::Injects, ty.into_iter().collect(), true);
                }
                "method_declaration" | "constructor_declaration"
                    if is_injection_marked(member, source) =>
                {
                    let parameters = member
                        .child_by_field_name("parameters")
                        .map(children)
                        .unwrap_or_default();
                    let types = parameters
                        .into_iter()
                        .filter_map(|p| match p.kind() {
                            "formal_parameter" => p.child_by_field_name("type"),
                            "spread_parameter" => children(p).into_iter().find(|c| {
                                c.is_named()
                                    && !matches!(
                                        c.kind(),
                                        "modifiers" | "variable_declarator" | "annotation"
                                    )
                            }),
                            _ => None,
                        })
                        .collect();
                    uses(EdgeKind::Injects, types, true);
                }
                _ => {}
            }
        }
        nested
    }
}

impl Language for Java {
    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let tree = syntax_tree(file, &tree_sitter_java::LANGUAGE.into())?;
        let root = tree.root_node();
        let source = text.as_bytes();
        let mut facts = Facts {
            syntax_errors: root.has_error(),
            ..Facts::default()
        };
        Self::imports(root, source, &mut facts);

        let mut pending: Vec<(Node<'_>, String)> = children(root)
            .into_iter()
            .rev()
            .filter(|n| is_type_declaration(n.kind()))
            .filter_map(|n| {
                let name = text_of(n.child_by_field_name("name")?, source);
                Some((n, name))
            })
            .collect();
        while let Some((declaration, qualified)) = pending.pop() {
            let nested = Self::declare(declaration, qualified, source, &mut facts);
            pending.extend(nested.into_iter().rev());
        }
        Some(facts)
    }

    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution {
        match &usage.reference {
            Reference::Path(path) => resolve_qualified(index, from, path, true),
            Reference::StaticMember(path) => {
                // The last segment is a member; the rest names the type.
                match path.rsplit_once('.') {
                    Some((owner, _)) => resolve_qualified(index, from, owner, true),
                    None => Resolution::Unresolved,
                }
            }
            Reference::Wildcard(path) => resolve_on_demand(index, from, path),
            Reference::Name(name) if name.contains('.') => resolve_written(index, from, name),
            Reference::Name(name) => resolve_simple(index, from, name),
            _ => Resolution::Unresolved,
        }
    }
}

fn text_of(node: Node<'_>, source: &[u8]) -> String {
    text(node, source).to_string()
}

/// The package a name outside the scan belongs to: its leading lowercase
/// segments. When every segment is lowercase the name is a package already,
/// unless it names a type (`is_type`), whose last segment is dropped.
fn external_unit(path: &str, is_type: bool) -> String {
    let segments: Vec<&str> = path.split('.').collect();
    let leading = segments
        .iter()
        .take_while(|s| !s.starts_with(|c: char| c.is_uppercase()))
        .count();
    let keep = if leading == segments.len() && is_type {
        leading - 1
    } else {
        leading
    };
    segments[..keep].join(".")
}

/// A fully qualified name: a type, or (`is_type` false) a package or type.
pub(super) fn resolve_qualified(
    index: &Index<'_>,
    from: usize,
    path: &str,
    is_type: bool,
) -> Resolution {
    let segments: Vec<&str> = path.split('.').collect();
    for split in (1..segments.len()).rev() {
        let (unit, name) = (segments[..split].join("."), segments[split..].join("."));
        if let Some((file, ty)) = index.find(from, &unit, &name) {
            return Resolution::Internal(Target::Type(file, ty));
        }
    }
    if (1..segments.len()).any(|split| index.has_unit(&segments[..split].join("."))) {
        return Resolution::Unresolved;
    }
    Resolution::External(external_unit(path, is_type))
}

pub(super) fn resolve_on_demand(index: &Index<'_>, from: usize, path: &str) -> Resolution {
    if index.has_unit(path) {
        return Resolution::Internal(Target::Unit(path.to_string()));
    }
    // Not a package of the scan: a type whose members are imported, or outside.
    match resolve_qualified(index, from, path, false) {
        Resolution::External(_) => Resolution::External(external_unit(path, false)),
        other => other,
    }
}

/// A qualified name in type position: `pkg.Type` or `Outer.Inner`.
pub(super) fn resolve_written(index: &Index<'_>, from: usize, name: &str) -> Resolution {
    let (head, rest) = name.split_once('.').expect("caller checked for a dot");
    if head.starts_with(|c: char| c.is_lowercase()) {
        return resolve_qualified(index, from, name, true);
    }
    match resolve_simple(index, from, head) {
        Resolution::Internal(Target::Type(f, t)) => {
            let (unit, outer) = index.type_at(f, t);
            match index.find_in(f, from, unit, &format!("{outer}.{rest}")) {
                Some((f, t)) => Resolution::Internal(Target::Type(f, t)),
                None => Resolution::Unresolved,
            }
        }
        other => other,
    }
}

pub(super) fn resolve_simple(index: &Index<'_>, from: usize, name: &str) -> Resolution {
    let file = index.facts(from);
    let nested = format!(".{name}");
    if let Some(t) = file
        .types
        .iter()
        .position(|t| t == name || t.ends_with(&nested))
    {
        return Resolution::Internal(Target::Type(from, t));
    }
    for usage in &file.uses {
        if let Reference::Path(path) = &usage.reference {
            if path.rsplit('.').next() == Some(name) {
                return resolve_qualified(index, from, path, true);
            }
        }
    }
    if let Some((f, t)) = index.find(from, &file.unit, name) {
        return Resolution::Internal(Target::Type(f, t));
    }
    for usage in &file.uses {
        if let Reference::Wildcard(unit) = &usage.reference {
            if let Some((f, t)) = index.find(from, unit, name) {
                return Resolution::Internal(Target::Type(f, t));
            }
        }
    }
    if JAVA_LANG.contains(&name) {
        return Resolution::External("java.lang".to_string());
    }
    Resolution::Unresolved
}
