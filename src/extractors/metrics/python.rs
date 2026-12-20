//! Python: node classification for the shared measuring walk, on
//! `tree-sitter-python`. Counts raw numbers only; see `measure.rs` for the
//! definitions every language shares. What is specific to Python:
//!
//! - Functions are every `def`: module functions, methods, nested functions
//!   and `async def`. A function nested in another function is a function of
//!   its own and is not added to the one around it, as a C# local function
//!   is. Kinds: `__init__` directly in a class body is a `constructor`; a
//!   function directly in a class body (a decorated one included) is a
//!   `method`; a function decorated with `@property`, `@cached_property`,
//!   `@abstractproperty` or `@name.setter`, `.getter` or `.deleter` is an
//!   `accessor`, in a class or not; any other `def` is a `function`.
//!   Length starts at the `def` line, so decorator lines are not counted.
//! - Names are unique within the file. A function keeps its plain name,
//!   qualified by the class or function it sits in (`Order.total`,
//!   `main.helper`). Python has no overloads, so a repeated name (the setter
//!   of a property, a function defined in both branches of an `if`) is
//!   numbered `#2`.
//! - A `lambda` inside a function is not a function, as with Java lambdas:
//!   its body counts toward the function around it and adds one cognitive
//!   nesting level. A `lambda` with no function around it (a module-level or
//!   class-level callback) is a function named `<anonymous>`.
//! - Code outside any function (the body of a script, class-level statements)
//!   is not measured.
//! - Types are classes, nested ones included. A class's method count is its
//!   `def`s directly in the body, decorated and `async` ones included. Its
//!   field count is the names assigned or annotated directly in the body
//!   (`a = 1`, `b: int`, `c: int = 2`, `d, e = 1, 2` is two). Attributes
//!   assigned through `self` in methods are not counted.
//! - Cyclomatic adds one for `if` and `elif`, `for` and `while` (their `else`
//!   adds nothing), each `except` and `except*` handler, each `case` of a
//!   `match` except the wildcard `case _:`, each `and` and `or`, each
//!   `a if c else b`, and each `for` and `if` clause of a comprehension or
//!   generator expression. A `case` guard, `assert`, `with`, `try`, `finally`
//!   and `async` add nothing.
//! - Cognitive follows the shared rules. `elif` and an `else` of an `if` add
//!   one with no nesting penalty. A `match` counts once however many cases it
//!   has. A run of the same boolean operator counts once. Python has no
//!   labeled jumps. A comprehension adds no cognitive cost beyond its
//!   conditional expressions and boolean operators.
//! - Recursion is a call to the enclosing function's own name, written
//!   plainly or through `self` or `cls`.
//! - Nesting depth counts `if`, `for`, `while`, `match` and `try`. `elif`
//!   adds no depth, a handler body sits at the depth of its `try` body, and
//!   lambdas, comprehensions and conditional expressions add no depth.
//! - Halstead: a string (an f-string included, with what it interpolates) is
//!   one operand. A docstring is a string like any other. Keywords and
//!   operators are operators; the closing brackets, `,` and `:` are not
//!   counted.

use tree_sitter::Node;

use super::common::{self, count_kinds, leaf_token, parent_skipping_parentheses, structural};
use super::measure::{Context, Effects, Entity, Syntax, Token};
use crate::report::{FunctionKind, TypeKind};

pub(super) struct Python;

/// Children of a parameter list that are parameters. `*` and `/` separators
/// are not.
const PARAMETERS: &[&str] = &[
    "identifier",
    "typed_parameter",
    "default_parameter",
    "typed_default_parameter",
    "list_splat_pattern",
    "dictionary_splat_pattern",
    "tuple_pattern",
];

fn parameter_count(node: Node<'_>) -> u64 {
    node.child_by_field_name("parameters")
        .map_or(0, |list| count_kinds(list, PARAMETERS))
}

/// The last name a decorator writes: `property` of `@property`, `setter` of
/// `@x.setter`, `cached_property` of `@functools.cached_property`, and the
/// name of the callee of `@name(...)`.
fn decorator_name<'a>(decorator: Node<'_>, source: &'a [u8]) -> Option<&'a str> {
    let expression = decorator.named_child(0)?;
    let named = if expression.kind() == "call" {
        expression.child_by_field_name("function")?
    } else {
        expression
    };
    let last = if named.kind() == "attribute" {
        named.child_by_field_name("attribute")?
    } else {
        named
    };
    last.utf8_text(source).ok()
}

/// A decorator that makes a function an accessor.
fn is_accessor_decorator(name: &str) -> bool {
    matches!(
        name,
        "property" | "cached_property" | "abstractproperty" | "setter" | "getter" | "deleter"
    )
}

fn has_accessor_decorator(decorated: Node<'_>, source: &[u8]) -> bool {
    let mut cursor = decorated.walk();
    let found = decorated
        .children(&mut cursor)
        .filter(|c| c.kind() == "decorator")
        .filter_map(|d| decorator_name(d, source))
        .any(is_accessor_decorator);
    found
}

/// The function sits directly in a class body, with at most a decorator
/// wrapper between.
fn in_class_body(at: &Context<'_, '_>) -> bool {
    let mut up = at.ancestors.iter().rev();
    let mut next = up.next();
    if next.is_some_and(|n| n.kind() == "decorated_definition") {
        next = up.next();
    }
    let block = next.filter(|n| n.kind() == "block");
    block.is_some() && up.next().is_some_and(|n| n.kind() == "class_definition")
}

fn function<'t>(node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Entity {
    let name = common::text_of_field(node, "name", source).to_string();
    let accessor = at
        .parent()
        .filter(|p| p.kind() == "decorated_definition")
        .is_some_and(|p| has_accessor_decorator(p, source));
    let kind = if accessor {
        FunctionKind::Accessor
    } else if in_class_body(at) {
        if name == "__init__" {
            FunctionKind::Constructor
        } else {
            FunctionKind::Method
        }
    } else {
        FunctionKind::Function
    };
    Entity::Function {
        kind,
        signature: name.clone(),
        name,
        parameters: parameter_count(node),
    }
}

/// The names an assignment binds: `a`, `a, b` and `a = b = 1` (each target).
fn assigned_names(assignment: Node<'_>) -> u64 {
    let mut names = 0;
    let mut current = Some(assignment);
    while let Some(node) = current.filter(|n| n.kind() == "assignment") {
        names += match node.child_by_field_name("left") {
            Some(left) if left.kind() == "identifier" => 1,
            Some(left) if matches!(left.kind(), "pattern_list" | "tuple_pattern") => {
                count_kinds(left, &["identifier"])
            }
            _ => 0,
        };
        current = node.child_by_field_name("right");
    }
    names
}

/// `(methods, fields)` declared directly in a class body.
fn count_members(body: Node<'_>) -> (u64, u64) {
    let (mut methods, mut fields) = (0, 0);
    let mut cursor = body.walk();
    for statement in body.children(&mut cursor) {
        match statement.kind() {
            "function_definition" => methods += 1,
            "decorated_definition" => {
                methods += u64::from(
                    statement
                        .child_by_field_name("definition")
                        .is_some_and(|d| d.kind() == "function_definition"),
                );
            }
            "expression_statement" => {
                let mut inner = statement.walk();
                for part in statement.children(&mut inner) {
                    fields += assigned_names(part);
                }
            }
            _ => {}
        }
    }
    (methods, fields)
}

/// The name the metrics and the graph give a class.
pub(in crate::extractors) fn type_name(node: Node<'_>, source: &[u8]) -> Option<String> {
    (node.kind() == "class_definition").then(|| common::named(node, "name", source))
}

fn class_entity(node: Node<'_>, source: &[u8]) -> Entity {
    let (methods, fields) = node
        .child_by_field_name("body")
        .map_or((0, 0), count_members);
    Entity::Type {
        kind: TypeKind::Class,
        name: type_name(node, source).unwrap_or_default(),
        methods,
        fields,
    }
}

/// `elif` continues the chain its `if` began: one more cyclomatic and
/// cognitive point, scored with no nesting penalty, its condition at the
/// level of the `if`.
fn elif() -> Effects {
    Effects {
        cyclomatic: 1,
        cognitive: 1,
        headers: &["condition"],
        continues_chain: true,
        ..Effects::default()
    }
}

/// A boolean operator: one cyclomatic point, and one cognitive point per run
/// of the same operator. `and` and `or` are one node kind, told apart by the
/// operator token (a leaf of two or three bytes).
fn boolean_operator<'t>(node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Effects {
    let operator = common::text_of_field(node, "operator", source);
    let continues_run = parent_skipping_parentheses(node, at).is_some_and(|p| {
        p.kind() == "boolean_operator" && common::text_of_field(p, "operator", source) == operator
    });
    Effects {
        cyclomatic: 1,
        cognitive: u32::from(!continues_run),
        ..Effects::default()
    }
}

/// `case _:` and `case _ if g:` are not: the arm that matches everything.
fn is_wildcard_case(case: Node<'_>, source: &[u8]) -> bool {
    case.child_by_field_name("guard").is_none()
        && case
            .named_child(0)
            .is_some_and(|pattern| common::text(pattern, source) == "_")
}

/// Whether a call reaches the function `name` again: a plain call or one
/// through `self` or `cls`. Compares node kinds and short names, never the
/// text of a long receiver.
fn calls_itself(call: Node<'_>, name: &str, source: &[u8]) -> bool {
    let Some(callee) = call.child_by_field_name("function") else {
        return false;
    };
    match callee.kind() {
        "identifier" => common::text(callee, source) == name,
        "attribute" => {
            callee
                .child_by_field_name("object")
                .is_some_and(|o| o.kind() == "identifier" && matches!(common::text(o, source), "self" | "cls"))
                && common::text_of_field(callee, "attribute", source) == name
        }
        _ => false,
    }
}

impl Syntax for Python {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_python::LANGUAGE.into()
    }

    fn entity<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Option<Entity> {
        Some(match node.kind() {
            "function_definition" => function(node, source, at),
            "lambda" if !at.in_function => Entity::Function {
                kind: FunctionKind::Function,
                name: "<anonymous>".to_string(),
                signature: "<anonymous>".to_string(),
                parameters: parameter_count(node),
            },
            "class_definition" => class_entity(node, source),
            _ => return None,
        })
    }

    fn effects<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Effects {
        match node.kind() {
            "if_statement" => structural(1, &["condition"]),
            "elif_clause" => elif(),
            "else_clause" => Effects {
                cognitive: u32::from(at.parent().is_some_and(|p| p.kind() == "if_statement")),
                ..Effects::default()
            },
            "for_statement" => structural(1, &["left", "right"]),
            "while_statement" => structural(1, &["condition"]),
            "match_statement" => structural(0, &["subject"]),
            "case_clause" => Effects {
                cyclomatic: u32::from(!is_wildcard_case(node, source)),
                ..Effects::default()
            },
            "try_statement" => Effects {
                deepens: true,
                ..Effects::default()
            },
            "except_clause" | "except_group_clause" => common::catch(),
            "conditional_expression" => common::ternary(),
            "lambda" => Effects {
                nests: true,
                ..Effects::default()
            },
            "boolean_operator" => boolean_operator(node, source, at),
            "for_in_clause" => Effects {
                cyclomatic: 1,
                ..Effects::default()
            },
            // The guard of a `case` is an `if_clause` too, and adds nothing.
            "if_clause" => Effects {
                cyclomatic: u32::from(at.parent().is_none_or(|p| p.kind() != "case_clause")),
                ..Effects::default()
            },
            "call" => Effects {
                cognitive: u32::from(at.function.is_some_and(|f| calls_itself(node, f, source))),
                ..Effects::default()
            },
            _ => Effects::default(),
        }
    }

    fn token(&self, node: Node<'_>) -> Token {
        // A comment is an extra, which `leaf_token` skips; the kind check
        // keeps a comment out without asking for the parent, which costs the
        // node's depth.
        if node.kind() == "comment" {
            return Token::None;
        }
        leaf_token(node, &["string"], &[",", ")", "]", "}", ":"])
    }
}
