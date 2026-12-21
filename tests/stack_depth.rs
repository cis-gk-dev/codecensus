//! Deep input cannot overflow the stack, checked in source.
//!
//! A syntax tree is as deep as the file is nested, and a 2 MiB chain of
//! `!!!...a` or `a + b + ...` nests hundreds of thousands of levels, so tree
//! walks are iterative. This test parses every Rust file under
//! `src/extractors` and builds the call graph of its functions. Any cycle
//! involving a function that takes a `Node` (tree-sitter's or roxmltree's) or
//! a `TreeCursor` is a recursive tree walk that can overflow the stack and
//! abort a scan on a deeply nested file. A cycle is allowed only when it goes
//! through a function whose `depth` parameter guards an early exit.
//!
//! Calls are followed through multi-segment paths (`super::m::walk`), function
//! values (`for_each(walk)`, `map(Self::visit)`), closures, free functions and
//! methods, and through helpers whose parameters wrap a node or whose type
//! does not name `Node` at all. `unguarded_sources` covers recursion across
//! files.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use syn::visit::Visit;

/// A function as calls name it: the module and type it lives in, and its name.
type Key = (String, String);

#[derive(Default)]
struct Function {
    takes_node: bool,
    /// A `depth` parameter guards an early exit, so recursion stops at a cap.
    capped: bool,
    /// Callees reached from the body.
    calls: BTreeSet<Key>,
}

/// Collects every function in a file, with its scope.
#[derive(Default)]
struct Functions {
    /// `mod` path inside the file, then the `impl`/`trait` type if any.
    modules: Vec<String>,
    owner: Option<String>,
    found: BTreeMap<Key, Function>,
}

impl Functions {
    fn scope(&self) -> String {
        self.modules.join("::")
    }

    fn method_scope(&self) -> String {
        match &self.owner {
            Some(owner) => format!("{}#{owner}", self.scope()),
            None => self.scope(),
        }
    }

    fn record(&mut self, scope: String, sig: &syn::Signature, block: &syn::Block) {
        let mut calls = Calls {
            free: self.scope(),
            methods: self.method_scope(),
            locals: local_names(sig, block),
            calls: BTreeSet::new(),
        };
        calls.visit_block(block);
        let entry = self
            .found
            .entry((scope, sig.ident.to_string()))
            .or_default();
        entry.takes_node |= sig.inputs.iter().any(|input| match input {
            syn::FnArg::Typed(typed) => mentions_node(&typed.ty),
            syn::FnArg::Receiver(_) => false,
        });
        entry.capped |= compares_depth(sig, block);
        entry.calls.extend(calls.calls);
    }
}

impl<'ast> Visit<'ast> for Functions {
    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        self.modules.push(item.ident.to_string());
        let owner = self.owner.take();
        syn::visit::visit_item_mod(self, item);
        self.owner = owner;
        self.modules.pop();
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        // A nested `fn` is a free function, whatever surrounds it.
        let owner = self.owner.take();
        self.record(self.scope(), &item.sig, &item.block);
        syn::visit::visit_item_fn(self, item);
        self.owner = owner;
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        let owner = self.owner.replace(type_name(&item.self_ty));
        syn::visit::visit_item_impl(self, item);
        self.owner = owner;
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        let owner = self.owner.replace(item.ident.to_string());
        syn::visit::visit_item_trait(self, item);
        self.owner = owner;
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        self.record(self.method_scope(), &item.sig, &item.block);
        syn::visit::visit_impl_item_fn(self, item);
    }

    fn visit_trait_item_fn(&mut self, item: &'ast syn::TraitItemFn) {
        if let Some(block) = &item.default {
            self.record(self.method_scope(), &item.sig, block);
        }
        syn::visit::visit_trait_item_fn(self, item);
    }
}

/// The calls one function body makes.
struct Calls {
    /// Module path of the function, segments joined with `::`.
    free: String,
    /// Where `self.name(..)` and `Self::name(..)` resolve.
    methods: String,
    /// Local bindings (parameters, `let`, closure and match patterns) shadow
    /// function names in value position.
    locals: BTreeSet<String>,
    calls: BTreeSet<Key>,
}

/// The names bound by parameters and patterns in a function body.
fn local_names(sig: &syn::Signature, block: &syn::Block) -> BTreeSet<String> {
    struct Finder(BTreeSet<String>);
    impl<'ast> Visit<'ast> for Finder {
        fn visit_pat_ident(&mut self, pat: &'ast syn::PatIdent) {
            self.0.insert(pat.ident.to_string());
            syn::visit::visit_pat_ident(self, pat);
        }
        fn visit_item(&mut self, _: &'ast syn::Item) {}
    }
    let mut finder = Finder(BTreeSet::new());
    for input in &sig.inputs {
        if let syn::FnArg::Typed(typed) = input {
            finder.visit_pat(&typed.pat);
        }
    }
    finder.visit_block(block);
    finder.0
}

impl Calls {
    fn insert(&mut self, scope: &str, name: &str) {
        self.calls.insert((scope.to_string(), name.to_string()));
    }

    /// Resolves a path expression against the current module: a bare `walk`
    /// and `m::walk` are relative to it, `super::..` walks up, `crate::..`
    /// starts at the root and `Self::visit` names the method.
    fn resolve(&mut self, segments: &[&str]) {
        let Some((name, prefix)) = segments.split_last() else {
            return;
        };
        if prefix.first() == Some(&"Self") {
            let methods = self.methods.clone();
            self.insert(&methods, name);
            return;
        }
        let mut base: Vec<String> = self
            .free
            .split("::")
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect();
        let mut rest = prefix;
        match rest.first().copied() {
            Some("crate") => {
                base.clear();
                rest = &rest[1..];
            }
            Some("self") => rest = &rest[1..],
            Some("super") => {
                while rest.first() == Some(&"super") {
                    base.pop();
                    rest = &rest[1..];
                }
            }
            _ => {}
        }
        base.extend(rest.iter().map(|part| (*part).to_string()));
        self.insert(&base.join("::"), name);
    }
}

impl<'ast> Visit<'ast> for Calls {
    // Nested items are functions of their own; `Functions` records them.
    fn visit_item(&mut self, _: &'ast syn::Item) {}

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*call.func {
            let names: Vec<String> = path
                .path
                .segments
                .iter()
                .map(|segment| segment.ident.to_string())
                .collect();
            if names.len() >= 2 && names.first().is_some_and(|first| first == "Self") {
                let methods = self.methods.clone();
                self.insert(&methods, names.last().map(String::as_str).unwrap_or(""));
            } else if !names.is_empty() {
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                self.resolve(&refs);
            }
        }
        syn::visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if let syn::Expr::Path(receiver) = &*call.receiver {
            if receiver.path.is_ident("self") {
                let methods = self.methods.clone();
                self.insert(&methods, &call.method.to_string());
            }
        }
        syn::visit::visit_expr_method_call(self, call);
    }

    /// A function passed as a value, such as `for_each(walk)` or
    /// `map(Self::visit)`, still reaches the function it names.
    fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
        if path.qself.is_none() {
            let names: Vec<String> = path
                .path
                .segments
                .iter()
                .map(|segment| segment.ident.to_string())
                .collect();
            if let Some(first) = names.first() {
                let local_shadow = self.locals.contains(first);
                if names.len() == 1 && (first == "self" || first == "Self" || local_shadow) {
                    // A value or local variable, not a function name.
                } else if first == "self" && names.len() == 1 {
                    // Plain receiver.
                } else if !local_shadow || first == "super" || first == "crate" {
                    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                    self.resolve(&refs);
                }
            }
        }
        syn::visit::visit_expr_path(self, path);
    }
}

/// True when any path segment in the type names a node or a cursor:
/// `Node<'a>`, `&[Node]`, `Option<tree_sitter::Node>`, `WrappedNode`,
/// `TreeCursor`.
fn mentions_node(ty: &syn::Type) -> bool {
    struct Finder(bool);
    impl<'ast> Visit<'ast> for Finder {
        fn visit_path_segment(&mut self, segment: &'ast syn::PathSegment) {
            let name = segment.ident.to_string();
            self.0 |= name.contains("Node") || name == "TreeCursor";
            syn::visit::visit_path_segment(self, segment);
        }
    }
    let mut finder = Finder(false);
    finder.visit_type(ty);
    finder.0
}

/// True when the function takes a `depth` parameter and an `if` on a
/// comparison of `depth` guards an early exit in its block:
/// `if depth > MAX_DEPTH { return; }`. A comparison that does not stop the
/// recursion is not a cap.
fn compares_depth(sig: &syn::Signature, block: &syn::Block) -> bool {
    fn mentions_depth(expr: &syn::Expr) -> bool {
        struct Finder(bool);
        impl<'ast> Visit<'ast> for Finder {
            fn visit_expr_binary(&mut self, expr: &'ast syn::ExprBinary) {
                let is_depth =
                    |e: &syn::Expr| matches!(e, syn::Expr::Path(p) if p.path.is_ident("depth"));
                self.0 |= matches!(
                    expr.op,
                    syn::BinOp::Lt(_)
                        | syn::BinOp::Le(_)
                        | syn::BinOp::Gt(_)
                        | syn::BinOp::Ge(_)
                        | syn::BinOp::Eq(_)
                ) && (is_depth(&expr.left) || is_depth(&expr.right));
                syn::visit::visit_expr_binary(self, expr);
            }
        }
        let mut finder = Finder(false);
        finder.visit_expr(expr);
        finder.0
    }
    fn exits(block: &syn::Block) -> bool {
        struct Finder(bool);
        impl<'ast> Visit<'ast> for Finder {
            fn visit_expr_return(&mut self, _: &'ast syn::ExprReturn) {
                self.0 = true;
            }
            fn visit_expr_break(&mut self, _: &'ast syn::ExprBreak) {
                self.0 = true;
            }
            fn visit_expr_continue(&mut self, _: &'ast syn::ExprContinue) {
                self.0 = true;
            }
            fn visit_expr_closure(&mut self, _: &'ast syn::ExprClosure) {}
            fn visit_item(&mut self, _: &'ast syn::Item) {}
        }
        let mut finder = Finder(false);
        finder.visit_block(block);
        finder.0
    }
    struct Guard(bool);
    impl<'ast> Visit<'ast> for Guard {
        fn visit_expr_if(&mut self, expr: &'ast syn::ExprIf) {
            if mentions_depth(&expr.cond) && exits(&expr.then_branch) {
                self.0 = true;
            }
            if let Some((_, branch)) = &expr.else_branch {
                if let syn::Expr::Block(block) = &**branch {
                    if mentions_depth(&expr.cond) && exits(&block.block) {
                        self.0 = true;
                    }
                }
            }
            syn::visit::visit_expr_if(self, expr);
        }
    }
    let takes_depth = sig.inputs.iter().any(|input| {
        matches!(input, syn::FnArg::Typed(typed)
            if matches!(&*typed.pat, syn::Pat::Ident(p) if p.ident == "depth"))
    });
    if !takes_depth {
        return false;
    }
    let mut guard = Guard(false);
    guard.visit_block(block);
    guard.0
}

fn type_name(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(path) => path
            .path
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// Every function that can reach itself through calls, starting from a
/// function taking a `Node` or `TreeCursor`, when no function on a cycle is
/// capped by a `depth` guard.
fn unguarded(source: &str) -> Vec<String> {
    let file = match syn::parse_file(source) {
        Ok(file) => file,
        Err(e) => return vec![format!("does not parse: {e}")],
    };
    let mut functions = Functions::default();
    functions.visit_file(&file);
    // A capped function stops recursion before it enters the graph.
    let graph: BTreeMap<&Key, &Function> = functions
        .found
        .iter()
        .filter(|(_, function)| !function.capped)
        .collect();
    let reaches_itself = |start: &Key| {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<&Key> = graph[start].calls.iter().collect();
        while let Some(key) = stack.pop() {
            if key == start {
                return true;
            }
            if let Some(function) = graph.get(key) {
                if seen.insert(key) {
                    stack.extend(function.calls.iter());
                }
            }
        }
        false
    };
    graph
        .keys()
        .filter(|key| graph[*key].takes_node && reaches_itself(key))
        .map(|(scope, name)| match scope.as_str() {
            "" => name.clone(),
            scope => format!("{scope}::{name}"),
        })
        .collect()
}

/// Parses several file sources together, wrapping each in `mod <module>` so
/// calls across files (`super::b::walk`) resolve against one module tree.
fn unguarded_sources(files: &[(&str, &str)]) -> Vec<String> {
    let mut combined = String::new();
    for (module, source) in files {
        if module.is_empty() {
            combined.push_str(source);
        } else {
            combined.push_str(&format!("mod {module} {{\n{source}\n}}\n"));
        }
    }
    unguarded(&combined)
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_recursive_tree_walk_in_the_extractors_is_iterative() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/extractors");
    let mut files = Vec::new();
    rust_files(&dir, &mut files);
    files.sort();
    assert!(files.len() > 10, "expected the extractor sources");
    let mut found = Vec::new();
    for file in &files {
        let name = file.strip_prefix(&dir).unwrap().display().to_string();
        let source = fs::read_to_string(file).unwrap();
        found.extend(
            unguarded(&source)
                .into_iter()
                .map(|f| format!("{name}: {f}")),
        );
    }
    assert!(
        found.is_empty(),
        "these functions recurse along a syntax tree, so a deeply nested file \
         overflows the stack; make the walk iterative:\n{}",
        found.join("\n")
    );
}

/// Each source recurses along a `Node` or `TreeCursor` without a depth cap.
/// All must be caught.
const UNGUARDED: &[(&str, &str)] = &[
    (
        "free function",
        "fn walk(node: Node) { for c in kids(node) { walk(c); } }",
    ),
    (
        "call in a closure",
        "fn walk(node: Node) { kids(node).for_each(|c| walk(c)); }",
    ),
    (
        "method on self",
        "impl W { fn visit(&mut self, node: Node<'_>) { self.visit(node); } }",
    ),
    (
        "Self path",
        "impl W { fn visit(node: &Node) { Self::visit(node); } }",
    ),
    (
        "slice of nodes",
        "fn walk(nodes: &[Node]) { walk(&nodes[1..]); }",
    ),
    (
        "qualified node type",
        "fn walk(n: roxmltree::Node<'_, '_>) { for c in n.children() { walk(c); } }",
    ),
    (
        "mutual recursion",
        "fn a(n: Node) { b(n); }\nfn b(n: Node) { a(n); }",
    ),
    ("nested fn", "fn outer() { fn walk(n: Node) { walk(n); } }"),
    ("in a module", "mod m { fn walk(n: Node) { walk(n); } }"),
    (
        "a depth parameter that is never compared",
        "fn walk(n: Node, depth: usize) { walk(n, depth + 1); }",
    ),
    (
        "trait default method",
        "trait T { fn visit(&self, n: Node) { self.visit(n); } }",
    ),
    (
        "function passed as a value",
        "fn walk(n: Node) { kids(n).for_each(walk); }",
    ),
    (
        "multi-segment super path across modules",
        "mod a { fn walk(n: Node) { super::b::walk(n); } }\nmod b { fn walk(n: Node) { super::a::walk(n); } }",
    ),
    (
        "helper whose parameter does not name Node",
        "type Tree = Node; fn walk(n: Node) { helper(n); } fn helper(t: Tree) { walk(t); }",
    ),
    (
        "tree cursor parameter",
        "fn walk(c: &mut TreeCursor) { walk(c); }",
    ),
    (
        "wrapped node parameter",
        "fn walk(n: WrappedNode) { walk(n); }",
    ),
    (
        "depth compared but never a cap guard",
        "fn walk(n: Node, depth: usize) { let big = depth > 9; walk(n, depth + 1); }",
    ),
    (
        "Self method passed as a value",
        "impl W { fn visit(&self, n: Node) { kids(n).for_each(Self::visit); } }",
    ),
];

/// Sources the check must accept, so it does not flag everything.
const GUARDED: &[&str] = &[
    // Capped by a depth parameter that guards an early exit, alone or in a cycle.
    "fn walk(n: Node, depth: usize) { if depth > 9 { return; } walk(n, depth + 1); }",
    "fn a(n: Node, depth: usize) { if depth >= 9 { return; } b(n, depth); }\n\
     fn b(n: Node, depth: usize) { a(n, depth + 1); }",
    // Not recursive.
    "fn kind(node: Node) -> &str { node.kind() }",
    // Recursive, but not along a tree.
    "fn fib(n: u64) -> u64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }",
    // A method of the same name on another value is not a self-call.
    "impl W { fn visit(&mut self, n: Node) { self.inner.visit(n); } }",
    // A free function and a method share a name, not a call graph.
    "fn walk(n: Node) { w().walk(n); }\nimpl W { fn walk(&self, n: Node) { walk(n); } }",
    // Same name in two modules.
    "mod a { fn walk(n: Node) { super::b::walk(n); } }\nmod b { fn walk(n: Node) {} }",
];

#[test]
fn every_unguarded_recursion_is_caught() {
    for (kind, source) in UNGUARDED {
        assert!(!unguarded(source).is_empty(), "the check missed: {kind}");
    }
}

#[test]
fn guarded_and_non_tree_recursion_passes() {
    for source in GUARDED {
        assert_eq!(unguarded(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn recursion_across_files_is_caught() {
    let found = unguarded_sources(&[
        ("a", "pub(super) fn walk(n: Node) { super::b::walk(n); }"),
        ("b", "pub(super) fn walk(n: Node) { super::a::walk(n); }"),
    ]);
    assert!(!found.is_empty(), "cross-file recursion was missed");
}
