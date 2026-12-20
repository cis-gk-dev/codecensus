//! Python: what the graph reads from a file, and how it resolves a module.
//!
//! # What is read
//!
//! - Every `import a.b`, `import a.b as c` and `from a.b import c` is an
//!   `import` edge from the file, wherever it is written: at the top, in a
//!   function, under `if TYPE_CHECKING:` or in a `try`. A lazy import is a
//!   dependency of the file that writes it. `from __future__ import x` is a
//!   directive to the compiler and gives no edge. `__import__(...)` and
//!   `importlib.import_module(...)` are never evaluated.
//! - A `from a import b` makes one edge to `a`, and one more to `a.b` when the
//!   scan holds a module of that name (`a/b.py` or `a/b/__init__.py`), because
//!   then `b` may be that module. A `from . import b` with no `__init__.py`
//!   makes only the edge to `b`. `from a import *` makes the edge to `a`.
//! - A class is a type, named as the metrics extractor names it: `Outer`,
//!   `Outer.Inner`, and `Name#2` for a second class of the same name. A class
//!   inside a function is not a graph node, nor are the classes under it. A
//!   class under `if`, `try` or `with` at the top of a file is read.
//! - The bases of a class give `extends` edges. A base is a name (`Base`), a
//!   dotted name (`models.Model`) or a subscripted one (`Generic[T]`,
//!   `Base[int]`, read as `Generic`, `Base`). Keyword arguments
//!   (`metaclass=M`) and calls are not bases the graph reads. Python has no
//!   interface keyword, so there are no `implements` edges, and dependency
//!   injection is not read.
//! - The unit of a file is its package: the dotted names of the directories
//!   that hold an `__init__.py`, from the file's directory outward, so
//!   `src/app/db/models.py` with `__init__.py` in `app` and `db` is in the
//!   package `app.db`. A file in a directory that is not a package is in the
//!   unit named by its directory path with dots (`scripts`, `tools.dev`); a
//!   file at the root is in the unit with the empty name.
//!
//! # How a module resolves
//!
//! A relative import (`from . import x`, `from ..a import b`) looks up `a` in
//! the directory the dots name: one dot is the importing file's own directory,
//! each more dot is one directory up. An absolute import `a.b.c` looks for
//! `a/b/c.py`, then `a/b/c/__init__.py`, under each of these roots in turn,
//! the first that holds a file winning:
//!
//! 1. For a file inside a package, the directory above the package's
//!    outermost directory, then each directory above that. A file outside any
//!    package starts at its own directory.
//! 2. At each root, the root itself, then its `src` directory, so the
//!    `pyproject.toml` `src` layout resolves from `tests/` and from scripts.
//!
//! That is where Python's `sys.path` finds a module when a project is run or
//! tested from its checkout. A module that is found is `internal`. One that is
//! not found is `external` in its top-level name (`import requests.auth` is
//! `requests`), unless the scan holds a module of that top-level name, in
//! which case it is declared by the scan but not found: `unresolved`. The
//! standard library is external like any other package. A relative import
//! that finds nothing is `unresolved`. A file that exists but is not read as
//! Python code is not a dependency the graph records.
//!
//! # How a base resolves
//!
//! A name bound by an import is a member of that module: `from m import Base`
//! then `class A(Base)` is `Base` in `m`, an `internal` type when `m` declares
//! a class of that name, else the module's file. A class re-exported by a
//! package's `__init__.py` resolves to that `__init__.py`, not through it. A
//! module bound by `import a.b as m` makes `m.Base` the same. An unbound name
//! is a class of the same file, or a builtin (`object`, `Exception`, `dict`,
//! ...), `external` in `builtins`, or `unresolved`.

use std::collections::HashMap;

use tree_sitter::Node;

use super::{Facts, FileInput, FileKey, Index, Language, Reference, Resolution, Target, Use};
use crate::extractors::metrics::python::type_name;
use crate::extractors::parse::syntax_tree;
use crate::report::EdgeKind;

pub(super) struct Python;

/// How many directories above its package a file searches for a module.
const MAX_LEVELS: usize = 24;

/// Builtins that a class commonly extends, with no import.
const BUILTINS: &[&str] = &[
    "object",
    "type",
    "dict",
    "list",
    "set",
    "frozenset",
    "tuple",
    "str",
    "int",
    "float",
    "complex",
    "bool",
    "bytes",
    "bytearray",
    "BaseException",
    "Exception",
    "ArithmeticError",
    "AssertionError",
    "AttributeError",
    "ImportError",
    "IndexError",
    "KeyError",
    "LookupError",
    "NotImplementedError",
    "OSError",
    "IOError",
    "RuntimeError",
    "StopIteration",
    "TypeError",
    "ValueError",
    "Warning",
    "UserWarning",
    "DeprecationWarning",
];

fn up(levels: usize) -> String {
    "../".repeat(levels)
}

/// Where a file sits: its package, and the roots absolute imports try.
struct Layout {
    unit: String,
    /// Path prefixes, relative to the file, of the roots to search.
    roots: Vec<String>,
}

impl Layout {
    fn of(file: &FileInput) -> Self {
        let dirs = file.dir_names();
        let mut package = 0;
        while package < dirs.len()
            && file
                .resolve_relative(&format!("{}__init__.py", up(package)))
                .is_some()
        {
            package += 1;
        }
        let unit = if package > 0 {
            dirs[dirs.len() - package..].join(".")
        } else {
            dirs.join(".")
        };
        let mut roots = Vec::new();
        for level in package..=dirs.len().min(package + MAX_LEVELS) {
            roots.push(up(level));
            roots.push(format!("{}src/", up(level)));
        }
        Self { unit, roots }
    }
}

struct Reader<'s> {
    source: &'s [u8],
    file: &'s FileInput,
    layout: Layout,
    facts: Facts,
    names: HashMap<String, u32>,
    /// What each name an import binds refers to, as written (`np`,
    /// `os.path`, `Base`).
    bindings: HashMap<String, Reference>,
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn children<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

fn named_children<'t>(node: Node<'t>, field: &str) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.children_by_field_name(field, &mut cursor).collect()
}

/// The identifiers of a `dotted_name`.
fn dotted<'a>(node: Node<'_>, source: &'a [u8]) -> Vec<&'a str> {
    children(node)
        .into_iter()
        .filter(|c| c.kind() == "identifier")
        .map(|c| text(c, source))
        .collect()
}

/// The segments of `a.b.C`, outermost first, when every one is a plain name.
fn chain<'a>(node: Node<'_>, source: &'a [u8]) -> Option<Vec<&'a str>> {
    let mut parts = Vec::new();
    let mut at = node;
    while at.kind() == "attribute" {
        parts.push(text(at.child_by_field_name("attribute")?, source));
        at = at.child_by_field_name("object")?;
    }
    if at.kind() != "identifier" {
        return None;
    }
    parts.push(text(at, source));
    parts.reverse();
    Some(parts)
}

impl Reader<'_> {
    fn push(&mut self, from: Option<usize>, kind: EdgeKind, reference: Reference) {
        self.facts.uses.push(Use {
            from,
            kind,
            reference,
        });
    }

    fn bind(&mut self, name: &str, reference: Reference) {
        self.bindings.insert(name.to_string(), reference);
    }

    /// The file for the module `parts` under the root `prefix`.
    fn find_at(&self, prefix: &str, parts: &[&str]) -> Option<FileKey> {
        if parts.is_empty() {
            return self.file.resolve_relative(&format!("{prefix}__init__.py"));
        }
        let path = parts.join("/");
        self.file
            .resolve_relative(&format!("{prefix}{path}.py"))
            .or_else(|| {
                self.file
                    .resolve_relative(&format!("{prefix}{path}/__init__.py"))
            })
    }

    /// The file for the module `parts`, written with `level` leading dots.
    fn find(&self, level: usize, parts: &[&str]) -> Option<FileKey> {
        if level > 0 {
            return self.find_at(&up(level - 1), parts);
        }
        self.layout
            .roots
            .iter()
            .find_map(|root| self.find_at(root, parts))
    }

    /// What a module that no file of the scan holds is.
    fn unfound(&self, level: usize, parts: &[&str]) -> Reference {
        if level > 0 || parts.is_empty() || self.find(0, &parts[..1]).is_some() {
            Reference::Opaque
        } else {
            Reference::Specifier(parts[0].to_string())
        }
    }

    fn module(&self, level: usize, parts: &[&str]) -> Reference {
        match self.find(level, parts) {
            Some(key) => Reference::File(key),
            None => self.unfound(level, parts),
        }
    }

    fn import(&mut self, node: Node<'_>) {
        for name in named_children(node, "name") {
            let (path, alias) = match name.kind() {
                "aliased_import" => (
                    name.child_by_field_name("name"),
                    name.child_by_field_name("alias")
                        .map(|a| text(a, self.source)),
                ),
                _ => (Some(name), None),
            };
            let Some(path) = path else { continue };
            let parts = dotted(path, self.source);
            if parts.is_empty() {
                continue;
            }
            let reference = self.module(0, &parts);
            self.push(None, EdgeKind::Import, reference.clone());
            match alias {
                Some(alias) => self.bind(alias, reference),
                None => {
                    if parts.len() > 1 {
                        let top = self.module(0, &parts[..1]);
                        self.bind(parts[0], top);
                    }
                    self.bind(&parts.join("."), reference);
                }
            }
        }
    }

    fn import_from(&mut self, node: Node<'_>) {
        let Some(module) = node.child_by_field_name("module_name") else {
            return;
        };
        let (level, parts) = if module.kind() == "relative_import" {
            let level = children(module)
                .into_iter()
                .find(|c| c.kind() == "import_prefix")
                .map_or(1, |p| text(p, self.source).matches('.').count().max(1));
            let parts = children(module)
                .into_iter()
                .find(|c| c.kind() == "dotted_name")
                .map(|d| dotted(d, self.source))
                .unwrap_or_default();
            (level, parts)
        } else {
            (0, dotted(module, self.source))
        };
        let found = self.find(level, &parts);
        let reference = match found {
            Some(key) => Reference::File(key),
            None => self.unfound(level, &parts),
        };
        let mut submodule = false;
        for name in named_children(node, "name") {
            let (path, alias) = match name.kind() {
                "aliased_import" => (
                    name.child_by_field_name("name"),
                    name.child_by_field_name("alias")
                        .map(|a| text(a, self.source)),
                ),
                _ => (Some(name), None),
            };
            let Some(first) = path
                .map(|p| dotted(p, self.source))
                .and_then(|p| p.first().copied())
            else {
                continue;
            };
            let mut inner = parts.clone();
            inner.push(first);
            let local = alias.unwrap_or(first);
            match self.find(level, &inner) {
                Some(key) => {
                    submodule = true;
                    self.push(None, EdgeKind::Import, Reference::File(key));
                    self.bind(local, Reference::File(key));
                }
                None => self.bind(
                    local,
                    Reference::Member(Box::new(reference.clone()), Some(first.to_string())),
                ),
            }
        }
        if found.is_some() || !submodule {
            self.push(None, EdgeKind::Import, reference);
        }
    }

    fn declare(&mut self, node: Node<'_>, parent: Option<usize>) -> usize {
        let name = type_name(node, self.source).unwrap_or_default();
        let mut qualified = match parent {
            Some(p) => format!("{}.{name}", self.facts.types[p]),
            None => name,
        };
        let used = self.names.entry(qualified.clone()).or_insert(0);
        *used += 1;
        if *used > 1 {
            qualified = format!("{qualified}#{used}");
        }
        let this = self.facts.types.len();
        self.facts.types.push(qualified);
        if let Some(bases) = node.child_by_field_name("superclasses") {
            for base in children(bases) {
                let expression = if base.kind() == "subscript" {
                    base.child_by_field_name("value")
                } else {
                    Some(base)
                };
                let Some(parts) = expression.and_then(|e| chain(e, self.source)) else {
                    continue;
                };
                let reference = self.base(&parts);
                self.push(Some(this), EdgeKind::Extends, reference);
            }
        }
        this
    }

    /// The reference a base written as `parts` makes.
    fn base(&self, parts: &[&str]) -> Reference {
        for module in (1..parts.len()).rev() {
            if let Some(bound) = self.bindings.get(&parts[..module].join(".")) {
                let member = (module == parts.len() - 1).then(|| parts[module].to_string());
                return Reference::Member(Box::new(bound.clone()), member);
            }
        }
        match (parts, self.bindings.get(parts[0])) {
            ([_], Some(bound)) => bound.clone(),
            _ => Reference::Name(parts.join(".")),
        }
    }
}

impl Language for Python {
    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts> {
        let tree = syntax_tree(file, &tree_sitter_python::LANGUAGE.into())?;
        let root = tree.root_node();
        let layout = Layout::of(file);
        let mut reader = Reader {
            source: text.as_bytes(),
            file,
            facts: Facts {
                unit: layout.unit.clone(),
                syntax_errors: root.has_error(),
                ..Facts::default()
            },
            layout,
            names: HashMap::new(),
            bindings: HashMap::new(),
        };
        let mut stack = vec![(root, None, false)];
        while let Some((node, class, in_function)) = stack.pop() {
            let (mut inner, mut inside) = (class, in_function);
            match node.kind() {
                "import_statement" => reader.import(node),
                "import_from_statement" => reader.import_from(node),
                "class_definition" if !in_function => {
                    inner = Some(reader.declare(node, class));
                }
                "function_definition" | "lambda" => inside = true,
                _ => {}
            }
            for child in children(node).into_iter().rev() {
                stack.push((child, inner, inside));
            }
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
        Reference::Specifier(package) => Resolution::External(package.clone()),
        Reference::Name(name) => {
            if let Some(t) = index.facts(from).types.iter().position(|t| t == name) {
                Resolution::Internal(Target::Type(from, t))
            } else if BUILTINS.contains(&name.as_str()) {
                Resolution::External("builtins".to_string())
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
