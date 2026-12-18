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
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use tree_sitter::{Node, ParseOptions, Parser};

use crate::report::{FunctionKind, Halstead, TypeKind};

/// Upper bound on parsing one file. Files are capped by `--max-file-size`;
/// this stops a pathological one from stalling the scan.
const PARSE_BUDGET: Duration = Duration::from_secs(10);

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
    /// A leaf operator or keyword. Identified by its node kind.
    Operator,
    /// An operand, identified by its text. The children are not walked.
    Operand,
}

pub(super) trait Syntax: Sync {
    fn grammar(&self) -> tree_sitter::Language;
    fn entity(&self, node: Node<'_>, source: &[u8]) -> Option<Entity>;
    /// `function` is the simple name of the innermost enclosing function.
    fn effects(&self, node: Node<'_>, source: &[u8], function: Option<&str>) -> Effects;
    fn token(&self, node: Node<'_>) -> Token;
}

pub(super) struct FunctionMeasure {
    /// Name qualified within the file, with the parameter types.
    pub name: String,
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
}

struct Frame<'t> {
    node: Node<'t>,
    nest: u32,
    depth: u32,
    function: Option<usize>,
    scope: usize,
}

/// Parses `source` and measures every function and type in it. `None` when
/// the parser gives up (budget exhausted), which the caller records as a parse
/// failure.
pub(super) fn measure(syntax: &dyn Syntax, source: &str) -> Option<Measured> {
    let mut parser = Parser::new();
    parser.set_language(&syntax.grammar()).ok()?;
    let bytes = source.as_bytes();
    let started = Instant::now();
    let mut over_budget = |_: &tree_sitter::ParseState| {
        if started.elapsed() > PARSE_BUDGET {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let tree = parser.parse_with_options(
        &mut |offset, _| &bytes[offset.min(bytes.len())..],
        None,
        Some(ParseOptions::new().progress_callback(&mut over_budget)),
    )?;
    let root = tree.root_node();

    let mut walk = Walk {
        syntax,
        bytes,
        scopes: vec![Scope {
            qualified: String::new(),
        }],
        names: HashMap::new(),
        anonymous: HashMap::new(),
        open: Vec::new(),
        types: Vec::new(),
    };
    walk.run(root);
    Some(Measured {
        functions: walk.open.into_iter().map(finish).collect(),
        types: walk.types,
        syntax_errors: root.has_error(),
    })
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
}

fn lines(node: Node<'_>) -> u64 {
    (node.end_position().row - node.start_position().row + 1) as u64
}

impl<'s> Walk<'s> {
    fn run(&mut self, root: Node<'_>) {
        let mut stack = vec![Frame {
            node: root,
            nest: 0,
            depth: 0,
            function: None,
            scope: 0,
        }];
        while let Some(frame) = stack.pop() {
            let at = stack.len();
            self.visit(&frame, &mut stack);
            // Children were pushed in source order; reverse so they pop in it.
            stack[at..].reverse();
        }
    }

    /// A scope under `parent` named `name`, made unique within the file.
    fn enter(&mut self, parent: usize, name: &str) -> usize {
        let mut qualified = if parent == 0 {
            name.to_string()
        } else {
            format!("{}.{}", self.scopes[parent].qualified, name)
        };
        let used = self.names.entry(qualified.clone()).or_insert(0);
        *used += 1;
        if *used > 1 {
            qualified = format!("{qualified}#{used}");
        }
        self.scopes.push(Scope { qualified });
        self.scopes.len() - 1
    }

    fn visit<'t>(&mut self, frame: &Frame<'t>, stack: &mut Vec<Frame<'t>>) {
        let node = frame.node;
        let children = |stack: &mut Vec<Frame<'t>>, nest, depth, function, scope| {
            push_children(node, stack, (nest, depth), None, function, scope);
        };

        match self.syntax.entity(node, self.bytes) {
            Some(Entity::Function {
                kind,
                name,
                signature,
                parameters,
            }) => {
                let scope = self.enter(frame.scope, &signature);
                self.open.push(Open {
                    measure: FunctionMeasure {
                        name: self.scopes[scope].qualified.clone(),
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
                children(stack, 0, 0, Some(self.open.len() - 1), scope);
            }
            Some(Entity::Type {
                kind,
                name,
                methods,
                fields,
            }) => {
                let scope = self.enter(frame.scope, &name);
                self.types.push(TypeMeasure {
                    name: self.scopes[scope].qualified.clone(),
                    kind,
                    length_lines: lines(node),
                    methods,
                    fields,
                });
                children(stack, 0, 0, None, scope);
            }
            Some(Entity::Anonymous) => {
                let n = self.anonymous.entry(frame.scope).or_insert(0);
                *n += 1;
                let name = format!("<anonymous{n}>");
                let scope = self.enter(frame.scope, &name);
                children(stack, 0, 0, None, scope);
            }
            None => {
                let (mut nest, mut depth) = (frame.nest, frame.depth);
                let (mut effects_headers, mut continues_chain): (&'static [&'static str], bool) =
                    (&[], false);
                if let Some(index) = frame.function {
                    let open = &mut self.open[index];
                    let effects =
                        self.syntax
                            .effects(node, self.bytes, Some(open.simple_name.as_str()));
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
                push_children(
                    node,
                    stack,
                    (nest, depth),
                    outer,
                    frame.function,
                    frame.scope,
                );
            }
        }
    }
}

/// Pushes the children of `node`. A child in a `headers` field, or the first
/// named child when `headers` has [`FIRST_NAMED_CHILD`], takes the `outer`
/// nesting and depth instead of `inner`.
fn push_children<'t>(
    node: Node<'t>,
    stack: &mut Vec<Frame<'t>>,
    inner: (u32, u32),
    outer: Option<((u32, u32), &'static [&'static str])>,
    function: Option<usize>,
    scope: usize,
) {
    let mut cursor = node.walk();
    if !cursor.goto_first_child() {
        return;
    }
    let mut awaiting_subject = outer.is_some_and(|(_, h)| h.contains(&FIRST_NAMED_CHILD));
    loop {
        let child = cursor.node();
        let is_subject = awaiting_subject && child.is_named() && !child.is_extra();
        awaiting_subject &= !is_subject;
        let (nest, depth) = match (outer, cursor.field_name()) {
            (Some((outer, _)), _) if is_subject => outer,
            (Some((outer, headers)), Some(field)) if headers.contains(&field) => outer,
            _ => inner,
        };
        stack.push(Frame {
            node: cursor.node(),
            nest,
            depth,
            function,
            scope,
        });
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}
