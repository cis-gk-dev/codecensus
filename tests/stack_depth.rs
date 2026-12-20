//! Deep input cannot overflow the stack, checked in source.
//!
//! A syntax tree is as deep as the file is nested, and a 2 MiB chain of
//! `!!!...a` or `a + b + ...` nests hundreds of thousands of levels. A
//! function that walks such a tree by calling itself must do so inside
//! `extractors::deeper`, which moves the walk to a fresh heap stack segment
//! before the thread's own stack runs out.
//!
//! This test parses every Rust file under `src/extractors` and builds, per
//! file, the call graph of functions that take a parameter whose type names
//! `Node` (tree-sitter's or roxmltree's). A call made inside the closure
//! handed to `deeper` is not an edge, and a function that compares a `depth`
//! parameter is capped, so it leaves the graph with its edges. Any cycle left
//! is a walk that can overflow: self-recursion (`walk(child)`,
//! `self.visit(child)`, `Self::visit(child)`) and mutual recursion within a
//! file alike.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use syn::visit::Visit;

/// A function as calls name it: the module and type it lives in, and its name.
type Key = (String, String);

#[derive(Default)]
struct Function {
    takes_node: bool,
    /// Compares a `depth` parameter, so its recursion stops at a cap.
    capped: bool,
    /// Callees reached outside a `deeper` closure.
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
            inside_deeper: 0,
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

/// The calls one function body makes, outside `deeper` closures.
struct Calls {
    /// Where a bare `name(..)` resolves.
    free: String,
    /// Where `self.name(..)` and `Self::name(..)` resolve.
    methods: String,
    inside_deeper: usize,
    calls: BTreeSet<Key>,
}

impl Calls {
    fn call(&mut self, scope: &str, name: &syn::Ident) {
        if self.inside_deeper == 0 {
            self.calls.insert((scope.to_string(), name.to_string()));
        }
    }
}

impl<'ast> Visit<'ast> for Calls {
    // Nested items are functions of their own; `Functions` records them.
    fn visit_item(&mut self, _: &'ast syn::Item) {}

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*call.func {
            let segments: Vec<&syn::Ident> = path.path.segments.iter().map(|s| &s.ident).collect();
            match segments[..] {
                [.., name] if name == "deeper" => {
                    self.inside_deeper += 1;
                    syn::visit::visit_expr_call(self, call);
                    self.inside_deeper -= 1;
                    return;
                }
                [name] => {
                    let scope = self.free.clone();
                    self.call(&scope, name);
                }
                [ty, name] if ty == "Self" => {
                    let scope = self.methods.clone();
                    self.call(&scope, name);
                }
                _ => {}
            }
        }
        syn::visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if let syn::Expr::Path(receiver) = &*call.receiver {
            if receiver.path.is_ident("self") {
                let scope = self.methods.clone();
                self.call(&scope, &call.method);
            }
        }
        syn::visit::visit_expr_method_call(self, call);
    }
}

/// True when any path in the type names `Node`: `Node<'a>`, `&[Node]`,
/// `Option<tree_sitter::Node>`, `roxmltree::Node<'_, '_>`.
fn mentions_node(ty: &syn::Type) -> bool {
    struct Finder(bool);
    impl<'ast> Visit<'ast> for Finder {
        fn visit_path_segment(&mut self, segment: &'ast syn::PathSegment) {
            self.0 |= segment.ident == "Node";
            syn::visit::visit_path_segment(self, segment);
        }
    }
    let mut finder = Finder(false);
    finder.visit_type(ty);
    finder.0
}

/// True when the function takes a `depth` parameter and compares it, as
/// `if depth > MAX_DEPTH { return; }` does.
fn compares_depth(sig: &syn::Signature, block: &syn::Block) -> bool {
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
    let takes_depth = sig.inputs.iter().any(|input| {
        matches!(input, syn::FnArg::Typed(typed)
            if matches!(&*typed.pat, syn::Pat::Ident(p) if p.ident == "depth"))
    });
    let mut finder = Finder(false);
    finder.visit_block(block);
    takes_depth && finder.0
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

/// Every function that takes a `Node` and can reach itself through calls
/// made outside `deeper`, as `scope::name`.
fn unguarded(source: &str) -> Vec<String> {
    let file = match syn::parse_file(source) {
        Ok(file) => file,
        Err(e) => return vec![format!("does not parse: {e}")],
    };
    let mut functions = Functions::default();
    functions.visit_file(&file);
    let walkers: BTreeMap<&Key, &Function> = functions
        .found
        .iter()
        .filter(|(_, f)| f.takes_node && !f.capped)
        .collect();
    let reaches_itself = |start: &Key| {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<&Key> = walkers[start].calls.iter().collect();
        while let Some(key) = stack.pop() {
            if key == start {
                return true;
            }
            if let Some(f) = walkers.get(key) {
                if seen.insert(key) {
                    stack.extend(f.calls.iter());
                }
            }
        }
        false
    };
    walkers
        .keys()
        .filter(|key| reaches_itself(key))
        .map(|(scope, name)| match scope.as_str() {
            "" => name.clone(),
            scope => format!("{scope}::{name}"),
        })
        .collect()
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
fn every_recursive_tree_walk_in_the_extractors_grows_its_stack() {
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
        "these functions recurse along a syntax tree outside `deeper(|| ..)`, so a \
         deeply nested file overflows the stack and aborts the scan:\n{}",
        found.join("\n")
    );
}

/// Each source recurses along a `Node` outside `deeper`. All must be caught.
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
        "deeper elsewhere in the body",
        "fn walk(n: Node) { deeper(|| other(n)); walk(n); }",
    ),
    (
        "a depth parameter that is never compared",
        "fn walk(n: Node, depth: usize) { walk(n, depth + 1); }",
    ),
    (
        "trait default method",
        "trait T { fn visit(&self, n: Node) { self.visit(n); } }",
    ),
];

/// Sources the check must accept, so it does not flag everything.
const GUARDED: &[&str] = &[
    "fn walk(node: Node) { deeper(|| for c in kids(node) { walk(c); }) }",
    "impl W { fn visit(&mut self, n: Node) { deeper(|| self.visit(n)) } }",
    "fn a(n: Node) { deeper(|| b(n)) }\nfn b(n: Node) { a(n); }",
    "fn walk(n: Node) { crate::extractors::deeper(|| walk(n)) }",
    // Capped by a depth parameter, alone or within a cycle.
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
