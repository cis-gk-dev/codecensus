//! PHP: node classification for the shared measuring walk, on
//! `tree-sitter-php` (the `php` dialect, which parses a file as HTML text with
//! `<?php ... ?>` islands, so PHP 5 templates and modern classes both parse).
//! Counts raw numbers only; see `measure.rs` for the definitions every
//! language shares. What is specific to PHP:
//!
//! - Functions are `function` declarations, methods (abstract and interface
//!   methods included) and anonymous functions and arrow functions that have no
//!   function around them. A method is a constructor when it is `__construct`
//!   or, as in PHP 4 and 5, has the name of its class (compared without case).
//!   Methods keep the plain name: PHP has no overloads, so a duplicate (a
//!   function declared in both branches of an `if`) is numbered `#2`.
//! - A closure (`function () use (...) {}`) or arrow function (`fn`) inside a
//!   function is not a function, as with Java lambdas: its body counts toward
//!   the function around it and adds one cognitive nesting level. One with no
//!   function around it (a callback at the top of a script) is a function named
//!   `<anonymous>`. An anonymous class has no record and its methods are
//!   functions of their own.
//! - Code outside any function (the body of a procedural script, class
//!   constant and property initializers) is not measured, so the loops and
//!   branches of a PHP 5 page that never uses a function are not counted.
//! - Text outside `<?php ... ?>` is HTML, not code. It adds nothing to the
//!   complexity counts or to Halstead, and its lines count toward the length
//!   of a function it sits in. The `<?php`, `<?=` and `?>` tags are not tokens.
//!   `if`, `foreach` and the other control structures are counted the same in
//!   their `endif;` colon form, with HTML between the tags.
//! - Types are classes (abstract, final and readonly included), interfaces,
//!   traits and enums. A type's method count is its method declarations
//!   (constructors excluded). Its field count is its declared properties (`public $a, $b;`
//!   is two), its constants, and the constructor parameters that carry a
//!   visibility or `readonly` modifier. Enum cases and `use` of traits are not
//!   counted as fields.
//! - Cyclomatic adds one for `if` and `elseif` (`else if` is an `if`), each
//!   loop, each `catch`, each `case` (not `default`), each `match` arm other
//!   than `default`, each `?:` in either form, and each `&&`, `||`, `and`, `or`
//!   and `xor`. `??`, `??=` and `?->` add nothing, as with C#.
//! - Cognitive follows the shared rules, plus 1 for `goto`. A `switch` or
//!   `match` counts once, however many cases it has. A run of the same boolean
//!   operator counts once, and `&&` and `and` are the same operator, as are
//!   `||` and `or`.
//! - Recursion is a call to the enclosing function's own name (without case),
//!   written plainly or with a leading backslash (`\fact()`), or a call
//!   through `$this`, `self` or `static`, with `->` or `?->`.
//! - Nesting depth counts `if` (not `elseif` or `else if`), loops, `switch`,
//!   `match` and `try`. A `catch` body sits at the depth of its `try` body.
//!   Closures and ternaries do not add depth.

use tree_sitter::Node;

use super::common::{self, count_kinds, is, leaf_token, structural, text, text_of_field};
use super::measure::{Effects, Entity, Syntax, Token, FIRST_NAMED_CHILD};
use crate::report::{FunctionKind, TypeKind};

pub(super) struct Php;

const PARAMETERS: &[&str] = &[
    "simple_parameter",
    "property_promotion_parameter",
    "variadic_parameter",
];

/// Ancestors that make an anonymous function a callback.
const FUNCTION_LIKE: &[&str] = &[
    "function_definition",
    "method_declaration",
    "anonymous_function",
    "arrow_function",
];

fn parameter_count(node: Node<'_>) -> u64 {
    node.child_by_field_name("parameters")
        .map_or(0, |list| count_kinds(list, PARAMETERS))
}

fn function(node: Node<'_>, kind: FunctionKind, name: &str) -> Entity {
    Entity::Function {
        kind,
        name: name.to_string(),
        signature: name.to_string(),
        parameters: parameter_count(node),
    }
}

fn is_anonymous_function(kind: &str) -> bool {
    matches!(kind, "anonymous_function" | "arrow_function")
}

fn inside_a_function(node: Node<'_>) -> bool {
    let mut ancestor = node.parent();
    while let Some(a) = ancestor {
        if FUNCTION_LIKE.contains(&a.kind()) {
            return true;
        }
        ancestor = a.parent();
    }
    false
}

/// `__construct`, or in a class a method named like it (PHP 4 and 5).
fn is_constructor(method: Node<'_>, source: &[u8]) -> bool {
    let name = text_of_field(method, "name", source);
    let class = method
        .parent()
        .and_then(|body| body.parent())
        .filter(|owner| owner.kind() == "class_declaration");
    name.eq_ignore_ascii_case("__construct")
        || class.is_some_and(|c| text_of_field(c, "name", source).eq_ignore_ascii_case(name))
}

fn method(node: Node<'_>, source: &[u8]) -> Entity {
    let name = text_of_field(node, "name", source);
    let kind = if is_constructor(node, source) {
        FunctionKind::Constructor
    } else {
        FunctionKind::Method
    };
    function(node, kind, name)
}

fn type_entity(node: Node<'_>, source: &[u8], kind: TypeKind) -> Entity {
    let (mut methods, mut fields) = (0, 0);
    if let Some(body) = node.child_by_field_name("body") {
        let mut cursor = body.walk();
        for member in body.children(&mut cursor) {
            match member.kind() {
                "method_declaration" => {
                    if is_constructor(member, source) {
                        fields += promoted_properties(member);
                    } else {
                        methods += 1;
                    }
                }
                "property_declaration" => fields += count_kinds(member, &["property_element"]),
                "const_declaration" => fields += count_kinds(member, &["const_element"]),
                _ => {}
            }
        }
    }
    Entity::Type {
        kind,
        name: text_of_field(node, "name", source).to_string(),
        methods,
        fields,
    }
}

/// Constructor parameters with a visibility or `readonly` modifier, which PHP 8
/// declares as properties.
fn promoted_properties(constructor: Node<'_>) -> u64 {
    constructor
        .child_by_field_name("parameters")
        .map_or(0, |list| {
            count_kinds(list, &["property_promotion_parameter"])
        })
}

/// A boolean operator with `&&` and `and`, `||` and `or` folded together.
fn logical(operator: &str) -> Option<&'static str> {
    match operator.to_ascii_lowercase().as_str() {
        "&&" | "and" => Some("and"),
        "||" | "or" => Some("or"),
        "xor" => Some("xor"),
        _ => None,
    }
}

/// One cyclomatic point for each boolean operator, and one cognitive point for
/// each run of the same one.
fn boolean_operator(node: Node<'_>, source: &[u8]) -> Effects {
    let Some(operator) = logical(text_of_field(node, "operator", source)) else {
        return Effects::default();
    };
    let mut parent = node.parent();
    while let Some(p) = parent.filter(|p| p.kind() == "parenthesized_expression") {
        parent = p.parent();
    }
    let continues_run = parent.is_some_and(|p| {
        p.kind() == "binary_expression"
            && logical(text_of_field(p, "operator", source)) == Some(operator)
    });
    Effects {
        cyclomatic: 1,
        cognitive: u32::from(!continues_run),
        ..Effects::default()
    }
}

/// Whether a call reaches the function `name` again: a plain call, or one
/// through `$this`, `self` or `static`.
fn calls_itself(call: Node<'_>, name: &str, source: &[u8]) -> bool {
    let (receiver, callee) = match call.kind() {
        "function_call_expression" => (None, call.child_by_field_name("function")),
        "member_call_expression" | "nullsafe_member_call_expression" => (
            call.child_by_field_name("object"),
            call.child_by_field_name("name"),
        ),
        "scoped_call_expression" => (
            call.child_by_field_name("scope"),
            call.child_by_field_name("name"),
        ),
        _ => return false,
    };
    let Some(callee) = callee.filter(|c| is_own_name_candidate(*c, source)) else {
        return false;
    };
    let through_self = receiver.is_none_or(|r| {
        let receiver = text(r, source);
        matches!(r.kind(), "variable_name" | "relative_scope" | "name")
            && ["$this", "self", "static"]
                .iter()
                .any(|own| receiver.eq_ignore_ascii_case(own))
    });
    through_self
        && text(callee, source)
            .trim_start_matches('\\')
            .eq_ignore_ascii_case(name)
}

/// A plain name, or a name made global by a leading backslash (`\fact()`). A
/// name in another namespace (`Other\fact()`) is a different function.
fn is_own_name_candidate(callee: Node<'_>, source: &[u8]) -> bool {
    match callee.kind() {
        "name" => true,
        "qualified_name" => text(callee, source)
            .strip_prefix('\\')
            .is_some_and(|rest| !rest.contains('\\')),
        _ => false,
    }
}

impl Syntax for Php {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_php::LANGUAGE_PHP.into()
    }

    fn entity(&self, node: Node<'_>, source: &[u8]) -> Option<Entity> {
        Some(match node.kind() {
            "function_definition" => function(
                node,
                FunctionKind::Function,
                text_of_field(node, "name", source),
            ),
            "method_declaration" => method(node, source),
            kind if is_anonymous_function(kind) && !inside_a_function(node) => {
                function(node, FunctionKind::Function, "<anonymous>")
            }
            "class_declaration" => type_entity(node, source, TypeKind::Class),
            "interface_declaration" => type_entity(node, source, TypeKind::Interface),
            "trait_declaration" => type_entity(node, source, TypeKind::Trait),
            "enum_declaration" => type_entity(node, source, TypeKind::Enum),
            "anonymous_class" => return Some(Entity::Anonymous),
            _ => return None,
        })
    }

    fn effects(&self, node: Node<'_>, source: &[u8], function: Option<&str>) -> Effects {
        match node.kind() {
            "if_statement" => {
                let else_if = node.parent().is_some_and(|p| {
                    p.kind() == "else_clause" && is(node, p.child_by_field_name("body"))
                });
                if else_if {
                    Effects {
                        cyclomatic: 1,
                        cognitive: 1,
                        headers: &["condition"],
                        continues_chain: true,
                        ..Effects::default()
                    }
                } else {
                    structural(1, &["condition"])
                }
            }
            "else_if_clause" => Effects {
                cyclomatic: 1,
                cognitive: 1,
                headers: &["condition"],
                continues_chain: true,
                ..Effects::default()
            },
            "else_clause" => Effects {
                cognitive: u32::from(
                    node.child_by_field_name("body")
                        .is_none_or(|b| b.kind() != "if_statement"),
                ),
                ..Effects::default()
            },
            "for_statement" => structural(1, &["initialize", "condition", "update"]),
            "foreach_statement" => structural(1, &[FIRST_NAMED_CHILD]),
            "while_statement" | "do_statement" => structural(1, &["condition"]),
            "switch_statement" | "match_expression" => structural(0, &["condition"]),
            "case_statement" | "match_conditional_expression" => Effects {
                cyclomatic: 1,
                ..Effects::default()
            },
            "catch_clause" => common::catch(),
            "try_statement" => Effects {
                deepens: true,
                ..Effects::default()
            },
            "conditional_expression" => common::ternary(),
            kind if is_anonymous_function(kind) => Effects {
                nests: true,
                ..Effects::default()
            },
            "binary_expression" => boolean_operator(node, source),
            "goto_statement" => Effects {
                cognitive: 1,
                ..Effects::default()
            },
            "function_call_expression"
            | "member_call_expression"
            | "nullsafe_member_call_expression"
            | "scoped_call_expression" => {
                Effects {
                    cognitive: u32::from(function.is_some_and(|f| calls_itself(node, f, source))),
                    ..Effects::default()
                }
            }
            _ => Effects::default(),
        }
    }

    fn token(&self, node: Node<'_>) -> Token {
        leaf_token(
            node,
            &[
                "string",
                "encapsed_string",
                "heredoc",
                "nowdoc",
                "shell_command_expression",
                "variable_name",
            ],
            &[";", ",", ")", "]", "}", "text", "php_tag", "php_end_tag"],
        )
    }
}
