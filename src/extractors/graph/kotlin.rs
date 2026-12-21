//! Kotlin: what the graph reads from a file, and how it resolves a name.
//! Kotlin and Java share the JVM's packages, so the two are indexed together:
//! a Kotlin file resolves against Java files of the scan and a Java file
//! against Kotlin ones. Each language still has its own graph, nodes and
//! summary.
//!
//! # What is read
//!
//! - The `package` header is the file's unit. No header is the default
//!   package, the empty unit.
//! - Every `import` is an `import` edge from the file: `a.b.C`, `a.b.*` and
//!   `a.b.C as D`. An import of a top-level function or property
//!   (`a.b.helper`) or of a member of a type (`a.b.C.member`) is an edge to
//!   the package or to the type.
//! - Every class, interface, enum class, annotation class, `object` and
//!   `companion object` declared at the top level or as a member of another
//!   type is a type, named by its path within the file (`Outer.Inner`,
//!   `Outer.Companion`), as the metrics extractor names it. Types declared in
//!   function bodies and object expressions are not graph nodes. A type alias
//!   is not a type.
//! - The supertype list gives `extends` edges for a supertype written with
//!   constructor arguments (`Base()`) and for every supertype of an
//!   interface, and `implements` edges for the others. Delegation (`: I by
//!   impl`) counts as `implements`. Type arguments are not read.
//! - Dependency injection is read where an annotation declares it: a property
//!   annotated `@Inject`, `@Autowired` or `@Resource`, and a primary or
//!   secondary constructor annotated `@Inject` or `@Autowired`, give
//!   `injects` edges from the declaring type to the property's type or to
//!   each parameter's type, type arguments included.
//!
//! # How a name resolves
//!
//! The rules are Java's, on packages and type names (see `java.rs`), with
//! Kotlin's differences: an alias (`import a.B as C`) names the type it
//! imports, an import whose last segment is not a type but whose owner is one
//! reaches that type, an import whose last segment starts in lowercase and
//! whose package the scan declares reaches the package, and a type of
//! `kotlin` that source names without an import (`String`, `List`, `Unit`) is
//! `external` in `kotlin`. The scan's Java types resolve as Kotlin ones do,
//! because a file's package is the same in both. A Kotlin file's top-level
//! functions are not a type, so a Java reference to `FileKt` is `unresolved`.

use tree_sitter::Node;

use super::java::{resolve_on_demand, resolve_qualified, resolve_simple, resolve_written};
use super::{Facts, FileInput, Index, Language, Reference, Resolution, Target, Use};
use crate::extractors::parse::syntax_tree;
use crate::report::EdgeKind;

pub(super) struct Kotlin;

/// Simple names of annotations that declare injection.
const INJECTION_ANNOTATIONS: &[&str] = &["Inject", "Autowired", "Resource"];

/// Types of `kotlin` and `kotlin.collections` that source names without an
/// import.
const KOTLIN_BUILTINS: &[&str] = &[
    "Any",
    "Unit",
    "Nothing",
    "String",
    "Int",
    "Long",
    "Short",
    "Byte",
    "Double",
    "Float",
    "Boolean",
    "Char",
    "Number",
    "Array",
    "List",
    "MutableList",
    "Map",
    "MutableMap",
    "Set",
    "MutableSet",
    "Collection",
    "Iterable",
    "Sequence",
    "Pair",
    "Triple",
    "Comparable",
    "Throwable",
    "Exception",
    "RuntimeException",
    "Error",
    "IllegalArgumentException",
    "IllegalStateException",
    "Enum",
    "Annotation",
    "Function",
    "Result",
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
        Name(String),
    }
    let mut stack = vec![Item::Node(root, arguments)];
    while let Some(item) = stack.pop() {
        let (node, arguments) = match item {
            Item::Name(name) => {
                out.push(name);
                continue;
            }
            Item::Node(node, arguments) => (node, arguments),
        };
        match node.kind() {
            "user_type" => {
                let parts = children(node);
                let name: Vec<&str> = parts
                    .iter()
                    .filter(|c| c.kind() == "identifier")
                    .map(|c| text(*c, source))
                    .collect();
                if arguments {
                    for list in parts.iter().filter(|c| c.kind() == "type_arguments").rev() {
                        stack.push(Item::Node(*list, true));
                    }
                }
                if !name.is_empty() {
                    stack.push(Item::Name(name.join(".")));
                }
            }
            "type_arguments" | "type_projection" | "nullable_type" | "parenthesized_type"
            | "non_nullable_type" => {
                for child in children(node).into_iter().filter(Node::is_named).rev() {
                    stack.push(Item::Node(child, arguments));
                }
            }
            _ => {}
        }
    }
}

/// Whether the `modifiers` of `node` hold an injection annotation.
fn is_injection_marked(node: Node<'_>, source: &[u8]) -> bool {
    let Some(modifiers) = child_of_kind(node, "modifiers") else {
        return false;
    };
    children(modifiers)
        .into_iter()
        .filter(|m| m.kind() == "annotation")
        .any(|annotation| {
            let raw = text(annotation, source).trim_start_matches('@');
            let raw = raw.split_once(':').map_or(raw, |(_, rest)| rest);
            let name = raw.split(['(', ' ', '\n']).next().unwrap_or("");
            INJECTION_ANNOTATIONS.contains(&name.rsplit('.').next().unwrap_or(""))
        })
}

fn is_type_declaration(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration" | "object_declaration" | "companion_object"
    )
}

/// The name a type declaration has in its file: `Companion` for an unnamed
/// companion object.
fn declared_name(node: Node<'_>, source: &[u8]) -> Option<String> {
    match node.child_by_field_name("name") {
        Some(name) => Some(text(name, source).to_string()),
        None => (node.kind() == "companion_object").then(|| "Companion".to_string()),
    }
}

impl Kotlin {
    fn header(root: Node<'_>, source: &[u8], facts: &mut Facts) {
        for node in children(root) {
            match node.kind() {
                "package_header" if facts.unit.is_empty() => {
                    if let Some(name) = child_of_kind(node, "qualified_identifier") {
                        facts.unit = compact(name, source);
                    }
                }
                "import" => {
                    let Some(name) = child_of_kind(node, "qualified_identifier") else {
                        continue;
                    };
                    let name = compact(name, source);
                    let parts = children(node);
                    let alias = parts
                        .iter()
                        .position(|c| c.kind() == "as")
                        .and_then(|i| parts.get(i + 1))
                        .map(|a| text(*a, source).to_string());
                    let reference = if parts.iter().any(|c| c.kind() == "*") {
                        Reference::Wildcard(name)
                    } else if let Some(alias) = alias {
                        Reference::Alias(name, alias)
                    } else {
                        Reference::Path(name)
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

    /// Adds one type's facts, and returns its member types to visit.
    fn declare<'t>(
        declaration: Node<'t>,
        qualified: String,
        source: &[u8],
        facts: &mut Facts,
    ) -> Vec<(Node<'t>, String)> {
        let this = facts.types.len();
        facts.types.push(qualified.clone());
        let is_interface = child_of_kind(declaration, "interface").is_some();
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

        if let Some(specifiers) = child_of_kind(declaration, "delegation_specifiers") {
            for specifier in children(specifiers)
                .into_iter()
                .filter(|c| c.kind() == "delegation_specifier")
            {
                for part in children(specifier) {
                    match part.kind() {
                        "constructor_invocation" => {
                            let ty = children(part).into_iter().take(1).collect();
                            uses(EdgeKind::Extends, ty, false);
                        }
                        "explicit_delegation" => {
                            uses(
                                EdgeKind::Implements,
                                children(part).into_iter().take(1).collect(),
                                false,
                            );
                        }
                        "user_type" => {
                            let kind = if is_interface {
                                EdgeKind::Extends
                            } else {
                                EdgeKind::Implements
                            };
                            uses(kind, vec![part], false);
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some(constructor) = child_of_kind(declaration, "primary_constructor") {
            if is_injection_marked(constructor, source) {
                let parameters = child_of_kind(constructor, "class_parameters")
                    .map(children)
                    .unwrap_or_default();
                let types = parameters
                    .into_iter()
                    .filter(|p| p.kind() == "class_parameter")
                    .filter_map(|p| children(p).into_iter().rfind(|c| c.is_named()))
                    .collect();
                uses(EdgeKind::Injects, types, true);
            }
        }

        let body = children(declaration)
            .into_iter()
            .find(|c| matches!(c.kind(), "class_body" | "enum_class_body"));
        let mut nested = Vec::new();
        for member in body.map(children).unwrap_or_default() {
            match member.kind() {
                kind if is_type_declaration(kind) => {
                    if let Some(name) = declared_name(member, source) {
                        nested.push((member, format!("{qualified}.{name}")));
                    }
                }
                "property_declaration" if is_injection_marked(member, source) => {
                    let ty = child_of_kind(member, "variable_declaration")
                        .and_then(|v| children(v).into_iter().rfind(|c| c.is_named()))
                        .filter(|t| t.kind() != "identifier");
                    uses(EdgeKind::Injects, ty.into_iter().collect(), true);
                }
                "secondary_constructor" if is_injection_marked(member, source) => {
                    let parameters = child_of_kind(member, "function_value_parameters")
                        .map(children)
                        .unwrap_or_default();
                    let types = parameters
                        .into_iter()
                        .filter(|p| p.kind() == "parameter")
                        .filter_map(|p| children(p).into_iter().rfind(|c| c.is_named()))
                        .collect();
                    uses(EdgeKind::Injects, types, true);
                }
                _ => {}
            }
        }
        nested
    }
}

impl Language for Kotlin {
    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let tree = syntax_tree(file, &tree_sitter_kotlin_ng::LANGUAGE.into())?;
        let root = tree.root_node();
        let source = text.as_bytes();
        let mut facts = Facts {
            syntax_errors: root.has_error(),
            ..Facts::default()
        };
        Self::header(root, source, &mut facts);

        let mut pending: Vec<(Node<'_>, String)> = children(root)
            .into_iter()
            .rev()
            .filter(|n| matches!(n.kind(), "class_declaration" | "object_declaration"))
            .filter_map(|n| Some((n, declared_name(n, source)?)))
            .collect();
        while let Some((declaration, qualified)) = pending.pop() {
            let nested = Self::declare(declaration, qualified, source, &mut facts);
            pending.extend(nested.into_iter().rev());
        }
        Some(facts)
    }

    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution {
        match &usage.reference {
            Reference::Path(path) => resolve_import(index, from, path),
            Reference::Alias(path, _) => resolve_import(index, from, path),
            Reference::Wildcard(path) => resolve_on_demand(index, from, path),
            Reference::Name(name) if name.contains('.') => resolve_written(index, from, name),
            Reference::Name(name) => resolve_name(index, from, name),
            _ => Resolution::Unresolved,
        }
    }
}

/// A simple name in type position: through an alias, then by Java's scoping
/// rules, then a built-in of `kotlin`.
fn resolve_name(index: &Index<'_>, from: usize, name: &str) -> Resolution {
    for usage in &index.facts(from).uses {
        if let Reference::Alias(path, alias) = &usage.reference {
            if alias == name {
                return resolve_import(index, from, path);
            }
        }
    }
    match resolve_simple(index, from, name) {
        Resolution::Unresolved if KOTLIN_BUILTINS.contains(&name) => {
            Resolution::External("kotlin".to_string())
        }
        other => other,
    }
}

/// An import path: a type, a member of a type, or a top-level function or
/// property of a package.
fn resolve_import(index: &Index<'_>, from: usize, path: &str) -> Resolution {
    let owner = path.rsplit_once('.');
    match resolve_qualified(index, from, path, true) {
        Resolution::Unresolved => {
            let Some((owner, last)) = owner else {
                return Resolution::Unresolved;
            };
            if let found @ Resolution::Internal(_) = resolve_qualified(index, from, owner, true) {
                return found;
            }
            if last.starts_with(|c: char| c.is_lowercase()) && index.has_unit(owner) {
                return Resolution::Internal(Target::Unit(owner.to_string()));
            }
            Resolution::Unresolved
        }
        other => other,
    }
}
