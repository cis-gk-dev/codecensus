//! The language-independent half of the metrics pipeline.
//!
//! A language supplies a [`Syntax`]: its tree-sitter grammar and three small
//! classifiers (which nodes are functions or types, what a node adds to the
//! complexity counts, which leaves are Halstead operators or operands).
//! [`measure`] does the rest: it parses, walks the tree once without
//! recursion, keeps the per-function accumulators apart, and returns raw
//! numbers. Adding a language is one new `Syntax` and one line in
//! `metrics::syntax_for`.
//!
//! Definitions, shared by every language:
//!
//! - Length: lines from the first line of the declaration (modifiers and
//!   annotations included) to its last.
//! - Cyclomatic: 1 plus one for each decision point the language reports.
//! - Cognitive: the SonarSource rules. A structural node adds 1 plus the
//!   current nesting level; `else if`, `else`, labeled jumps, runs of like
//!   boolean operators and direct recursion add 1 with no nesting penalty.
//! - Condition nesting: the condition (or loop header) of a structural
//!   statement is scored at the nesting level outside that statement, as
//!   SonarSource does. `if (a ? x : y)` costs 1 for the `if` and 1 for the
//!   ternary; `else if (a ? x : y)` is scored like an `if` at the outer level.
//!   Languages list these fields in [`Effects::headers`].
//! - Max nesting depth: the deepest stack of nested structural blocks (the
//!   nodes a language marks `deepens`) inside the function. A function body
//!   with no such block has depth 0.
//! - Halstead: token counts over the function's own tokens, nested functions
//!   and types excluded. Comments never count.
//!
//! A function nested in another function or type (a method of an anonymous
//! class, a local class) is a separate function: its tokens and decision
//! points are not added to the outer one.

use std::collections::{HashMap, HashSet};
use tree_sitter::Node;

#[cfg(test)]
use crate::extractors::parse::parse_for_test as parse;
use crate::report::{FunctionKind, Halstead, TypeKind};

/// A named thing in the source that gets its own record.
pub(super) enum Entity {
    Function {
        kind: FunctionKind,
        /// The name alone, for recursion checks.
        name: String,
        /// The name with the parameter types, unique among overloads.
        signature: String,
        parameters: u64,
    },
    Type {
        kind: TypeKind,
        name: String,
        methods: u64,
        fields: u64,
    },
    /// A named scope that is no type and gets no record: a Rust module, or an
    /// `impl` block. Its functions are named under `name`, which may equal
    /// the name of another scope. With a `target`, its `methods` are added to
    /// the type of that name in the same scope, if the file declares one.
    Scope {
        name: String,
        target: Option<String>,
        methods: u64,
    },
    /// A class body with no name (anonymous class, enum constant body). Gets
    /// no type record; its methods are functions of their own.
    Anonymous,
}

/// What one node adds to the counts of the function around it.
#[derive(Default)]
pub(super) struct Effects {
    pub cyclomatic: u32,
    /// Cognitive increment with no nesting penalty.
    pub cognitive: u32,
    /// Cognitive increment of 1 plus the current nesting level.
    pub structural: bool,
    /// Children sit one cognitive nesting level deeper.
    pub nests: bool,
    /// Children sit one max-nesting-depth level deeper.
    pub deepens: bool,
    /// Fields of this node that are scored outside its own structure: the
    /// condition of an `if` or loop is not nested inside that statement.
    /// [`FIRST_NAMED_CHILD`] stands for a subject a grammar leaves unnamed.
    pub headers: &'static [&'static str],
    /// This node is an `else if`: it sits one level deeper than the `if` it
    /// continues, and its headers belong to that outer level.
    pub continues_chain: bool,
}

/// A `headers` entry naming the node's first named, non-extra child, for
/// grammars that give a construct's subject no field.
pub(super) const FIRST_NAMED_CHILD: &str = "<first named child>";

pub(super) enum Token {
    /// Not a token: keep walking into the children.
    None,
    /// Not a token, and nothing below it is one either: the children are not
    /// walked. For a node whose leaves look like operators outside it (the
    /// `/` of a Rust doc comment marker).
    Skip,
    /// A leaf operator or keyword. Identified by its node kind.
    Operator,
    /// An operand, identified by its text. The children are not walked.
    Operand,
}

/// Where a node sits, as the walk knows it. tree-sitter's `Node::parent`
/// and sibling lookups walk down from the root and cost the node's depth, so
/// a classifier that called them for every node would make the walk
/// quadratic in the nesting. Classifiers read this instead.
pub(super) struct Context<'a, 't> {
    /// The node's ancestors, the root first and the parent last.
    pub ancestors: &'a [Node<'t>],
    /// The named sibling right before the node, comments included.
    pub previous_named: Option<Node<'t>>,
    /// Some function record encloses the node, even with a type between
    /// them.
    pub in_function: bool,
    /// The simple name of the innermost function whose counts the node adds
    /// to.
    pub function: Option<&'a str>,
}

impl<'t> Context<'_, 't> {
    pub fn parent(&self) -> Option<Node<'t>> {
        self.ancestors.last().copied()
    }

    pub fn grandparent(&self) -> Option<Node<'t>> {
        self.ancestors.iter().rev().nth(1).copied()
    }

    /// The nearest ancestor of `node` whose kind is not one of `wrappers`,
    /// and the node or wrapper right below it.
    pub fn unwrapped_parent(
        &self,
        node: Node<'t>,
        wrappers: &[&str],
    ) -> Option<(Node<'t>, Node<'t>)> {
        let mut child = node;
        for &ancestor in self.ancestors.iter().rev() {
            if !wrappers.contains(&ancestor.kind()) {
                return Some((child, ancestor));
            }
            child = ancestor;
        }
        None
    }
}

pub(super) trait Syntax: Sync {
    fn grammar(&self) -> tree_sitter::Language;
    fn entity<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Option<Entity>;
    fn effects<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Effects;
    fn token(&self, node: Node<'_>) -> Token;
}

pub(super) struct FunctionMeasure {
    /// Name qualified within the file, with the parameter types.
    pub name: String,
    /// Byte range of the function's node in the source.
    pub span: (usize, usize),
    pub kind: FunctionKind,
    pub length_lines: u64,
    pub parameters: u64,
    pub cyclomatic: u64,
    pub cognitive: u64,
    pub max_nesting: u64,
    pub halstead: Halstead,
}

pub(super) struct TypeMeasure {
    pub name: String,
    pub kind: TypeKind,
    pub length_lines: u64,
    pub methods: u64,
    pub fields: u64,
}

/// What [`Walk`] remembers to attach an [`Entity::Scope`] to its type once the
/// whole file is seen: an impl may come before its type.
struct TypeKey {
    scope: usize,
    simple_name: String,
}

pub(super) struct Measured {
    pub functions: Vec<FunctionMeasure>,
    pub types: Vec<TypeMeasure>,
    /// The tree holds error nodes; the numbers cover what parsed.
    pub syntax_errors: bool,
}

/// One function being measured.
struct Open<'s> {
    measure: FunctionMeasure,
    simple_name: String,
    operators: HashSet<u16>,
    operands: HashSet<&'s str>,
}

struct Scope {
    qualified: String,
    /// Scopes above this one, the file's root scope being 0.
    depth: usize,
    /// The scope this one's name extends when it nests: itself, or below
    /// [`MAX_NAMED_DEPTH`] the anchor of its parent.
    anchor: usize,
}

/// Nesting beyond which a scope's name stops growing. A qualified name holds
/// every enclosing name, so names of nested scopes cost memory quadratic in
/// the depth: a file of a few hundred KB of nested functions needed GBs.
/// Deeper scopes extend the name of their ancestor at this depth instead and
/// stay unique through the `#n` suffix. Real code never nests this deep.
const MAX_NAMED_DEPTH: usize = 32;

struct Frame<'t> {
    node: Node<'t>,
    /// How many ancestors the node has: its place on the walk's path.
    generation: usize,
    previous_named: Option<Node<'t>>,
    nest: u32,
    depth: u32,
    function: Option<usize>,
    in_function: bool,
    scope: usize,
}

/// What a node hands down to its children.
#[derive(Clone, Copy)]
struct Inherited {
    nest: u32,
    depth: u32,
    function: Option<usize>,
    in_function: bool,
    scope: usize,
}

/// Parses `source` and measures every function and type in it, for tests.
/// `None` when the parser gives up.
#[cfg(test)]
pub(super) fn measure(syntax: &dyn Syntax, source: &str) -> Option<Measured> {
    let tree = parse(&syntax.grammar(), source)?;
    Some(measure_tree(syntax, &tree, source))
}

/// Measures an already parsed `source`.
pub(super) fn measure_tree(
    syntax: &dyn Syntax,
    tree: &tree_sitter::Tree,
    source: &str,
) -> Measured {
    let bytes = source.as_bytes();
    let root = tree.root_node();

    let mut walk = Walk {
        syntax,
        bytes,
        scopes: vec![Scope {
            qualified: String::new(),
            depth: 0,
            anchor: 0,
        }],
        names: HashMap::new(),
        anonymous: HashMap::new(),
        open: Vec::new(),
        types: Vec::new(),
        type_keys: Vec::new(),
        impls: Vec::new(),
    };
    walk.run(root);
    walk.attach_impls();
    Measured {
        functions: walk.open.into_iter().map(finish).collect(),
        types: walk.types,
        syntax_errors: root.has_error(),
    }
}

fn finish(open: Open<'_>) -> FunctionMeasure {
    let mut measure = open.measure;
    measure.halstead.distinct_operators = open.operators.len() as u64;
    measure.halstead.distinct_operands = open.operands.len() as u64;
    measure
}

struct Walk<'s> {
    syntax: &'s dyn Syntax,
    bytes: &'s [u8],
    scopes: Vec<Scope>,
    /// How many times a qualified name was used, to keep names unique.
    names: HashMap<String, u32>,
    /// Anonymous bodies seen per scope, to number them.
    anonymous: HashMap<usize, u32>,
    open: Vec<Open<'s>>,
    types: Vec<TypeMeasure>,
    /// Parallel to `types`.
    type_keys: Vec<TypeKey>,
    /// `(scope, target type, methods)` of each [`Entity::Scope`].
    impls: Vec<(usize, String, u64)>,
}

fn lines(node: Node<'_>) -> u64 {
    (node.end_position().row - node.start_position().row + 1) as u64
}

impl<'s> Walk<'s> {
    fn run(&mut self, root: Node<'_>) {
        let mut stack = vec![Frame {
            node: root,
            generation: 0,
            previous_named: None,
            nest: 0,
            depth: 0,
            function: None,
            in_function: false,
            scope: 0,
        }];
        // The ancestors of the node being visited, root first.
        let mut path = Vec::new();
        while let Some(frame) = stack.pop() {
            path.truncate(frame.generation);
            let at = stack.len();
            self.visit(&frame, &path, &mut stack);
            path.push(frame.node);
            // Children were pushed in source order; reverse so they pop in it.
            stack[at..].reverse();
        }
    }

    /// Adds each impl's methods to the type of the same name in its scope.
    fn attach_impls(&mut self) {
        if self.impls.is_empty() {
            return;
        }
        let mut by_key: HashMap<(usize, &str), Vec<usize>> = HashMap::new();
        for (index, key) in self.type_keys.iter().enumerate() {
            by_key
                .entry((key.scope, key.simple_name.as_str()))
                .or_default()
                .push(index);
        }
        for (scope, target, methods) in &self.impls {
            for &index in by_key.get(&(*scope, target.as_str())).into_iter().flatten() {
                self.types[index].methods += methods;
            }
        }
    }

    /// A scope under `parent` named `name`. With `unique` the name is made
    /// unique within the file; without it, scopes may share a name (a Rust
    /// type and the `impl` blocks of that type), and the functions inside
    /// are made unique on their own.
    fn enter(&mut self, parent: usize, name: &str, unique: bool) -> usize {
        let depth = self.scopes[parent].depth + 1;
        let base = if depth > MAX_NAMED_DEPTH {
            self.scopes[parent].anchor
        } else {
            parent
        };
        let mut qualified = if base == 0 {
            name.to_string()
        } else {
            format!("{}.{}", self.scopes[base].qualified, name)
        };
        if unique {
            let used = self.names.entry(qualified.clone()).or_insert(0);
            *used += 1;
            if *used > 1 {
                qualified = format!("{qualified}#{used}");
            }
        }
        let index = self.scopes.len();
        let anchor = if depth > MAX_NAMED_DEPTH {
            self.scopes[parent].anchor
        } else {
            index
        };
        self.scopes.push(Scope {
            qualified,
            depth,
            anchor,
        });
        self.scopes.len() - 1
    }

    fn visit<'t>(&mut self, frame: &Frame<'t>, path: &[Node<'t>], stack: &mut Vec<Frame<'t>>) {
        let node = frame.node;
        let generation = frame.generation + 1;
        let children = |stack: &mut Vec<Frame<'t>>, function, in_function, scope| {
            let inherited = Inherited {
                nest: 0,
                depth: 0,
                function,
                in_function,
                scope,
            };
            push_children(node, generation, stack, inherited, None);
        };
        let mut at = Context {
            ancestors: path,
            previous_named: frame.previous_named,
            in_function: frame.in_function,
            function: None,
        };

        match self.syntax.entity(node, self.bytes, &at) {
            Some(Entity::Function {
                kind,
                name,
                signature,
                parameters,
            }) => {
                let scope = self.enter(frame.scope, &signature, true);
                self.open.push(Open {
                    measure: FunctionMeasure {
                        name: self.scopes[scope].qualified.clone(),
                        span: (node.start_byte(), node.end_byte()),
                        kind,
                        length_lines: lines(node),
                        parameters,
                        cyclomatic: 1,
                        cognitive: 0,
                        max_nesting: 0,
                        halstead: Halstead::default(),
                    },
                    simple_name: name,
                    operators: HashSet::new(),
                    operands: HashSet::new(),
                });
                children(stack, Some(self.open.len() - 1), true, scope);
            }
            Some(Entity::Type {
                kind,
                name,
                methods,
                fields,
            }) => {
                let scope = self.enter(frame.scope, &name, true);
                self.type_keys.push(TypeKey {
                    scope: frame.scope,
                    simple_name: name,
                });
                self.types.push(TypeMeasure {
                    name: self.scopes[scope].qualified.clone(),
                    kind,
                    length_lines: lines(node),
                    methods,
                    fields,
                });
                children(stack, None, frame.in_function, scope);
            }
            Some(Entity::Scope {
                name,
                target,
                methods,
            }) => {
                if let Some(target) = target {
                    self.impls.push((frame.scope, target, methods));
                }
                let scope = self.enter(frame.scope, &name, false);
                children(stack, None, frame.in_function, scope);
            }
            Some(Entity::Anonymous) => {
                let n = self.anonymous.entry(frame.scope).or_insert(0);
                *n += 1;
                let name = format!("<anonymous{n}>");
                let scope = self.enter(frame.scope, &name, true);
                children(stack, None, frame.in_function, scope);
            }
            None => {
                let (mut nest, mut depth) = (frame.nest, frame.depth);
                let (mut effects_headers, mut continues_chain): (&'static [&'static str], bool) =
                    (&[], false);
                if let Some(index) = frame.function {
                    let open = &mut self.open[index];
                    at.function = Some(open.simple_name.as_str());
                    let effects = self.syntax.effects(node, self.bytes, &at);
                    let m = &mut open.measure;
                    m.cyclomatic += u64::from(effects.cyclomatic);
                    m.cognitive += u64::from(effects.cognitive);
                    if effects.structural {
                        m.cognitive += 1 + u64::from(frame.nest);
                    }
                    effects_headers = effects.headers;
                    continues_chain = effects.continues_chain;
                    nest += u32::from(effects.nests);
                    depth += u32::from(effects.deepens);
                    m.max_nesting = m.max_nesting.max(u64::from(depth));
                    match self.syntax.token(node) {
                        Token::None => {}
                        Token::Skip => return,
                        Token::Operator => {
                            m.halstead.total_operators += 1;
                            open.operators.insert(node.kind_id());
                        }
                        Token::Operand => {
                            m.halstead.total_operands += 1;
                            if let Ok(text) = node.utf8_text(self.bytes) {
                                open.operands.insert(text);
                            }
                            return;
                        }
                    }
                }
                let outer = if effects_headers.is_empty() {
                    None
                } else {
                    let up = u32::from(continues_chain);
                    Some((
                        (
                            frame.nest.saturating_sub(up),
                            frame.depth.saturating_sub(up),
                        ),
                        effects_headers,
                    ))
                };
                let inherited = Inherited {
                    nest,
                    depth,
                    function: frame.function,
                    in_function: frame.in_function,
                    scope: frame.scope,
                };
                push_children(node, generation, stack, inherited, outer);
            }
        }
    }
}

/// Pushes the children of `node`, which sit at `generation`. A child in a
/// `headers` field, or the first named child when `headers` has
/// [`FIRST_NAMED_CHILD`], takes the `outer` nesting and depth instead of the
/// inherited ones.
fn push_children<'t>(
    node: Node<'t>,
    generation: usize,
    stack: &mut Vec<Frame<'t>>,
    inherited: Inherited,
    outer: Option<((u32, u32), &'static [&'static str])>,
) {
    let mut cursor = node.walk();
    if !cursor.goto_first_child() {
        return;
    }
    let mut awaiting_subject = outer.is_some_and(|(_, h)| h.contains(&FIRST_NAMED_CHILD));
    let inner = (inherited.nest, inherited.depth);
    let mut previous_named = None;
    loop {
        let child = cursor.node();
        let is_subject = awaiting_subject && child.is_named() && !child.is_extra();
        awaiting_subject &= !is_subject;
        // `field_name` costs more on a long flat child list (a Dart
        // cascade), so it is asked only when a header could match.
        let (nest, depth) = match outer {
            Some((outer, _)) if is_subject => outer,
            Some((outer, headers)) if cursor.field_name().is_some_and(|f| headers.contains(&f)) => {
                outer
            }
            _ => inner,
        };
        stack.push(Frame {
            node: child,
            generation,
            previous_named,
            nest,
            depth,
            function: inherited.function,
            in_function: inherited.in_function,
            scope: inherited.scope,
        });
        if child.is_named() {
            previous_named = Some(child);
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}
