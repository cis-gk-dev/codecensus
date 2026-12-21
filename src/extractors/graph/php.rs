//! PHP: what the graph reads from a file, and how it resolves a name.
//!
//! # What is read
//!
//! - The file's unit is its namespace (`App\Models`), the first one the file
//!   declares, in either the statement form or the braced form. A file that
//!   declares several namespaces is placed in the first; that is a known gap.
//!   No namespace is the global namespace, the empty unit.
//! - Every `use` is an `import` edge from the file: a class
//!   (`use A\B\C;`, `use A\B\C as D;`), a function or a constant
//!   (`use function A\f;`, `use const A\K;`, named by their namespace) or a
//!   group (`use A\{B, C as D, function f}`).
//! - Classes, interfaces, traits and enums are types, named as the metrics
//!   extractor names them. `extends` and `implements` give edges from the
//!   type; an interface's `extends` list is `extends`. A trait pulled in with
//!   `use T;` inside a class body is an `extends` edge.
//! - `include`, `include_once`, `require` and `require_once` are `import`
//!   edges from the file. A string literal names a path relative to the
//!   including file's directory, and so does `__DIR__ . 'literal'` or
//!   `dirname(__FILE__) . 'literal'`. Any other argument (a variable, a call,
//!   an interpolated string, a concatenation of other things) is never
//!   evaluated: the edge is `unresolved`. So is a literal that names no file
//!   of the scan, an absolute path, or one that leaves the scan root.
//!   PHP's `include_path` is not read.
//!
//! Autoload configuration (`composer.json` PSR-4) is not read. Classes are
//! matched by the namespace and name the scan declares, which gives the same
//! answer for code that follows PSR-4 and needs no path rules.
//!
//! # How a name resolves
//!
//! A fully qualified name (`\A\B\C`, or the target of a `use`) is split at the
//! last backslash into a namespace and a class. If some declared type matches,
//! the target is `internal`. If none matches but a prefix of the namespace is
//! declared, the class is missing: `unresolved`. Otherwise the scan does not
//! hold it: `external`, in the namespace as written.
//!
//! A qualified name (`Sub\C`) is read under the file's namespace, or through
//! the `use` alias its first segment names. A simple name tries, in order: a
//! type declared in the same file; a `use` of a class with that name or alias;
//! the file's namespace. In the global namespace a built-in class
//! (`Exception`, `Countable`, ...) is `external`. As in PHP, a simple name in a
//! namespace does not fall back to the global namespace: it is `unresolved`.
//!
//! The same class can be declared in several files. A type declared in the
//! referencing file wins; then the declaration in its own root; then the
//! smallest path within its root, then the lowest root index.
//!
//! A `use function` or `use const` of a namespace the scan declares is
//! `internal` and targets the namespace; of any other, `external`.

use tree_sitter::Node;

use super::{Facts, FileInput, Index, Language, Reference, Resolution, Target, Use};
use crate::extractors::parse::syntax_tree;
use crate::report::EdgeKind;

pub(super) struct Php;

/// Classes PHP provides, named without a namespace.
const BUILTINS: &[&str] = &[
    "Exception",
    "ErrorException",
    "Error",
    "Throwable",
    "RuntimeException",
    "LogicException",
    "InvalidArgumentException",
    "DomainException",
    "LengthException",
    "OutOfRangeException",
    "OutOfBoundsException",
    "RangeException",
    "OverflowException",
    "UnderflowException",
    "UnexpectedValueException",
    "BadFunctionCallException",
    "BadMethodCallException",
    "TypeError",
    "ValueError",
    "ArgumentCountError",
    "ArrayAccess",
    "ArrayObject",
    "ArrayIterator",
    "Countable",
    "Iterator",
    "IteratorAggregate",
    "Traversable",
    "Generator",
    "Closure",
    "JsonSerializable",
    "Serializable",
    "Stringable",
    "stdClass",
    "DateTime",
    "DateTimeImmutable",
    "DateTimeInterface",
    "DateInterval",
    "PDO",
    "SplObjectStorage",
    "WeakMap",
    "UnitEnum",
    "BackedEnum",
];

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// A name without whitespace. A leading backslash stays: it makes the name
/// fully qualified.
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

fn is_name(node: Node<'_>) -> bool {
    matches!(node.kind(), "name" | "qualified_name" | "relative_name")
}

fn is_type_declaration(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration" | "interface_declaration" | "trait_declaration" | "enum_declaration"
    )
}

pub(in crate::extractors) fn is_include(kind: &str) -> bool {
    matches!(
        kind,
        "include_expression"
            | "include_once_expression"
            | "require_expression"
            | "require_once_expression"
    )
}

/// The path a string literal holds, or `None` when it is not a plain literal.
/// A single-quoted literal is a `string`; a double-quoted one is an
/// `encapsed_string`, which is plain when it holds only text. An escape
/// sequence or an interpolation makes it not plain.
fn literal(node: Node<'_>, source: &[u8]) -> Option<String> {
    if !matches!(node.kind(), "string" | "string_value" | "encapsed_string") {
        return None;
    }
    let mut value = String::new();
    for part in children(node) {
        match part.kind() {
            "string_content" | "string_value" => value.push_str(text(part, source)),
            "'" | "\"" => {}
            _ => return None,
        }
    }
    Some(value)
}

/// The relative path an include argument names, when it is static.
pub(in crate::extractors) fn include_path(argument: Node<'_>, source: &[u8]) -> Option<String> {
    let argument = if argument.kind() == "parenthesized_expression" {
        argument.named_child(0)?
    } else {
        argument
    };
    if let Some(path) = literal(argument, source) {
        return Some(path);
    }
    if argument.kind() != "binary_expression" {
        return None;
    }
    let operator = argument.child_by_field_name("operator")?;
    if text(operator, source) != "." {
        return None;
    }
    let left = argument.child_by_field_name("left")?;
    let right = literal(argument.child_by_field_name("right")?, source)?;
    let here = match left.kind() {
        "name" => text(left, source) == "__DIR__",
        "function_call_expression" => {
            let function = left
                .child_by_field_name("function")
                .map(|f| text(f, source));
            let argument = left
                .child_by_field_name("arguments")
                .map(|a| text(a, source).replace(char::is_whitespace, ""));
            function == Some("dirname") && argument.as_deref() == Some("(__FILE__)")
        }
        _ => false,
    };
    here.then(|| right.trim_start_matches(['/', '\\']).to_string())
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

    /// One clause of a `use`, with `prefix` the group's namespace.
    fn use_clause(&mut self, clause: Node<'_>, prefix: &str, declared: Option<&str>) {
        let parts = children(clause);
        let kind = declared.or_else(|| {
            parts
                .iter()
                .find(|c| matches!(c.kind(), "function" | "const"))
                .map(|c| c.kind())
        });
        let Some(name) = parts.iter().find(|c| is_name(**c)) else {
            return;
        };
        let name = compact(*name, self.source)
            .trim_start_matches('\\')
            .to_string();
        let full = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}\\{name}")
        };
        let alias = clause
            .child_by_field_name("alias")
            .map(|a| text(a, self.source).to_string());
        let reference = match (kind, alias) {
            (Some(_), _) => {
                let namespace = full.rsplit_once('\\').map_or("", |(ns, _)| ns);
                Reference::Wildcard(namespace.to_string())
            }
            (None, Some(alias)) => Reference::Alias(alias, full),
            (None, None) => Reference::Path(full),
        };
        self.push(None, EdgeKind::Import, reference);
    }

    fn use_declaration(&mut self, node: Node<'_>) {
        let parts = children(node);
        let declared = parts
            .iter()
            .find(|c| matches!(c.kind(), "function" | "const"))
            .map(|c| c.kind());
        let prefix = parts
            .iter()
            .find(|c| c.kind() == "namespace_name")
            .map(|c| {
                compact(*c, self.source)
                    .trim_start_matches('\\')
                    .to_string()
            })
            .unwrap_or_default();
        for part in &parts {
            match part.kind() {
                "namespace_use_clause" => self.use_clause(*part, &prefix, declared),
                "namespace_use_group" => {
                    for clause in children(*part)
                        .into_iter()
                        .filter(|c| c.kind() == "namespace_use_clause")
                    {
                        self.use_clause(clause, &prefix, declared);
                    }
                }
                _ => {}
            }
        }
    }

    fn declare(&mut self, node: Node<'_>) {
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let mut qualified = text(name, self.source).to_string();
        let used = self.used.entry(qualified.clone()).or_insert(0);
        *used += 1;
        if *used > 1 {
            qualified = format!("{qualified}#{used}");
        }
        let this = self.facts.types.len();
        self.facts.types.push(qualified);
        self.facts.interfaces.resize(this, false);
        self.facts
            .interfaces
            .push(node.kind() == "interface_declaration");

        for part in children(node) {
            match part.kind() {
                "base_clause" => {
                    for base in children(part).into_iter().filter(|c| is_name(*c)) {
                        let name = compact(base, self.source);
                        self.push(Some(this), EdgeKind::Extends, Reference::Name(name));
                    }
                }
                "class_interface_clause" => {
                    for base in children(part).into_iter().filter(|c| is_name(*c)) {
                        let name = compact(base, self.source);
                        self.push(Some(this), EdgeKind::Implements, Reference::Name(name));
                    }
                }
                _ => {}
            }
        }
        if let Some(body) = node.child_by_field_name("body") {
            for member in children(body) {
                if member.kind() == "use_declaration" {
                    for used in children(member).into_iter().filter(|c| is_name(*c)) {
                        let name = compact(used, self.source);
                        self.push(Some(this), EdgeKind::Extends, Reference::Name(name));
                    }
                }
            }
        }
    }

    fn include(&mut self, node: Node<'_>) {
        let Some(argument) = children(node).into_iter().find(Node::is_named) else {
            return;
        };
        let reference = include_path(argument, self.source)
            .and_then(|path| self.file.resolve_relative(&path))
            .map_or(Reference::Opaque, Reference::File);
        self.push(None, EdgeKind::Import, reference);
    }

    /// Declarations and `use`s directly under `container`.
    fn visit(&mut self, container: Node<'_>) {
        let mut stack: Vec<Node<'_>> = children(container).into_iter().rev().collect();
        while let Some(node) = stack.pop() {
            match node.kind() {
                "namespace_definition" => {
                    if self.facts.unit.is_empty() {
                        if let Some(name) = node.child_by_field_name("name") {
                            self.facts.unit = compact(name, self.source);
                        }
                    }
                    if let Some(body) = node.child_by_field_name("body") {
                        let kids = children(body);
                        stack.extend(kids.into_iter().rev());
                    }
                }
                "namespace_use_declaration" => self.use_declaration(node),
                kind if is_type_declaration(kind) => self.declare(node),
                _ => {}
            }
        }
    }
}

impl Language for Php {
    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let tree = syntax_tree(file, &tree_sitter_php::LANGUAGE_PHP.into())?;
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
        reader.visit(root);
        // Includes sit anywhere: in a function, a condition, a template.
        let mut stack = vec![root];
        let mut includes = Vec::new();
        while let Some(node) = stack.pop() {
            if is_include(node.kind()) {
                includes.push(node);
            }
            stack.extend(children(node).into_iter().rev());
        }
        for node in includes {
            reader.include(node);
        }
        Some(reader.facts)
    }

    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution {
        match &usage.reference {
            Reference::Path(path) | Reference::Alias(_, path) => resolve_path(index, from, path),
            Reference::Wildcard(namespace) => {
                if index.has_unit(namespace) {
                    Resolution::Internal(Target::Unit(namespace.clone()))
                } else {
                    Resolution::External(namespace.clone())
                }
            }
            Reference::File(key) => match index.file_of(*key) {
                Some(file) => Resolution::Internal(Target::File(file)),
                None => Resolution::Skip,
            },
            Reference::Name(name) => resolve_name(index, from, name),
            _ => Resolution::Unresolved,
        }
    }
}

/// A fully qualified class name.
fn resolve_path(index: &Index<'_>, from: usize, path: &str) -> Resolution {
    let (unit, name) = path.rsplit_once('\\').unwrap_or(("", path));
    if let Some((file, ty)) = index.find(from, unit, name) {
        return Resolution::Internal(Target::Type(file, ty));
    }
    let segments: Vec<&str> = unit.split('\\').filter(|s| !s.is_empty()).collect();
    if (1..=segments.len()).any(|split| index.has_unit(&segments[..split].join("\\"))) {
        return Resolution::Unresolved;
    }
    Resolution::External(unit.to_string())
}

fn resolve_name(index: &Index<'_>, from: usize, name: &str) -> Resolution {
    if let Some(full) = name.strip_prefix('\\') {
        return resolve_path(index, from, full);
    }
    let file = index.facts(from);
    let (head, rest) = match name.split_once('\\') {
        Some((head, rest)) => (head, Some(rest)),
        None => (name, None),
    };
    // A `use` of a class gives its last segment, or its alias, as a name.
    let imported = file.uses.iter().find_map(|usage| match &usage.reference {
        Reference::Path(path) if path.rsplit('\\').next() == Some(head) => Some(path.as_str()),
        Reference::Alias(alias, path) if alias == head => Some(path.as_str()),
        _ => None,
    });
    match (rest, imported) {
        (Some(rest), Some(path)) => resolve_path(index, from, &format!("{path}\\{rest}")),
        (Some(_), None) => {
            let full = if file.unit.is_empty() {
                name.to_string()
            } else {
                format!("{}\\{name}", file.unit)
            };
            resolve_path(index, from, &full)
        }
        (None, Some(path)) => resolve_path(index, from, path),
        (None, None) => {
            if let Some(t) = file.types.iter().position(|t| t == name) {
                return Resolution::Internal(Target::Type(from, t));
            }
            if let Some((f, t)) = index.find(from, &file.unit, name) {
                return Resolution::Internal(Target::Type(f, t));
            }
            if file.unit.is_empty() && BUILTINS.contains(&name) {
                return Resolution::External(String::new());
            }
            Resolution::Unresolved
        }
    }
}
