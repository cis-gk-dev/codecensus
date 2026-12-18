//! Java: node classification for the shared measuring walk, on
//! `tree-sitter-java`.
//!
//! Counts raw numbers only; see `measure.rs` for the definitions every
//! language shares. What is specific to Java:
//!
//! - Functions are `method_declaration` (abstract and interface methods
//!   included), `constructor_declaration` and the compact constructor of a
//!   record. Lambdas are not functions: their bodies count toward the method
//!   around them, and a lambda adds one cognitive nesting level.
//! - Types are classes, interfaces, enums, records and annotation types. A
//!   type's method count is its method declarations (constructors excluded).
//!   Its field count is its declared variables (`int a, b;` is two), the
//!   components of a record and the constants of an interface. Enum constants
//!   are not counted as fields.
//! - Cyclomatic adds one for `if`, each loop, each `catch`, each non-default
//!   `case` label, each `?:` and each `&&` or `||`.
//! - Recursion is a call to the enclosing method's own name with no receiver
//!   or with `this`. It is matched by name, not by argument types.
//! - Nesting depth counts `if` (not `else if`), loops, `switch`, `try` and
//!   `synchronized`. A `catch` body sits at the depth of its `try` body.
//!   Lambdas and ternaries do not add depth.

use tree_sitter::Node;

use super::measure::{Effects, Entity, Syntax, Token};
use crate::report::{FunctionKind, TypeKind};

pub(super) struct Java;

/// Punctuation that carries no operator meaning of its own. Opening brackets
/// stay: each pair counts once, as its opener.
const SKIPPED_PUNCTUATION: &[&str] = &[";", ",", ")", "]", "}"];

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn named(node: Node<'_>, field: &str, source: &[u8]) -> String {
    node.child_by_field_name(field)
        .map(|n| text(n, source).to_string())
        .unwrap_or_default()
}

fn count_kinds(node: Node<'_>, kinds: &[&str]) -> u64 {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .filter(|c| kinds.contains(&c.kind()))
        .count() as u64
}

/// The declared type of a parameter with spaces removed, `int...` for varargs.
fn parameter_type(parameter: Node<'_>, source: &[u8]) -> String {
    let strip = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    match parameter.kind() {
        "formal_parameter" => strip(&named(parameter, "type", source)),
        _ => {
            let mut cursor = parameter.walk();
            let ty = parameter.children(&mut cursor).find(|c| {
                c.is_named()
                    && !matches!(
                        c.kind(),
                        "modifiers" | "annotation" | "marker_annotation" | "variable_declarator"
                    )
            });
            format!(
                "{}...",
                ty.map(|t| strip(text(t, source))).unwrap_or_default()
            )
        }
    }
}

fn parameters(list: Option<Node<'_>>, source: &[u8]) -> Vec<String> {
    let Some(list) = list else {
        return Vec::new();
    };
    let mut cursor = list.walk();
    list.children(&mut cursor)
        .filter(|c| matches!(c.kind(), "formal_parameter" | "spread_parameter"))
        .map(|c| parameter_type(c, source))
        .collect()
}

fn function(node: Node<'_>, source: &[u8], kind: FunctionKind) -> Entity {
    let name = named(node, "name", source);
    let types = parameters(node.child_by_field_name("parameters"), source);
    Entity::Function {
        kind,
        signature: format!("{name}({})", types.join(",")),
        name,
        parameters: types.len() as u64,
    }
}

fn type_entity(node: Node<'_>, source: &[u8], kind: TypeKind) -> Entity {
    let mut body = node.child_by_field_name("body");
    if let Some(b) = body.filter(|b| b.kind() == "enum_body") {
        let mut cursor = b.walk();
        body = b
            .children(&mut cursor)
            .find(|c| c.kind() == "enum_body_declarations");
    }
    let (mut methods, mut fields) = (0, 0);
    if let Some(body) = body {
        methods = count_kinds(
            body,
            &["method_declaration", "annotation_type_element_declaration"],
        );
        let mut cursor = body.walk();
        for member in body.children(&mut cursor) {
            if matches!(member.kind(), "field_declaration" | "constant_declaration") {
                let mut inner = member.walk();
                fields += member
                    .children_by_field_name("declarator", &mut inner)
                    .count() as u64;
            }
        }
    }
    if kind == TypeKind::Record {
        fields += parameters(node.child_by_field_name("parameters"), source).len() as u64;
    }
    Entity::Type {
        kind,
        name: named(node, "name", source),
        methods,
        fields,
    }
}

/// `node` is the same node as `other`.
fn is(node: Node<'_>, other: Option<Node<'_>>) -> bool {
    other.is_some_and(|o| o.id() == node.id())
}

/// The parent, looking through parentheses.
fn parent_skipping_parentheses(node: Node<'_>) -> Option<Node<'_>> {
    let mut parent = node.parent();
    while let Some(p) = parent.filter(|p| p.kind() == "parenthesized_expression") {
        parent = p.parent();
    }
    parent
}

fn structural(cyclomatic: u32, headers: &'static [&'static str]) -> Effects {
    Effects {
        cyclomatic,
        structural: true,
        nests: true,
        deepens: true,
        headers,
        ..Effects::default()
    }
}

impl Syntax for Java {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_java::LANGUAGE.into()
    }

    fn entity(&self, node: Node<'_>, source: &[u8]) -> Option<Entity> {
        Some(match node.kind() {
            "method_declaration" => function(node, source, FunctionKind::Method),
            "constructor_declaration" => function(node, source, FunctionKind::Constructor),
            "compact_constructor_declaration" => Entity::Function {
                kind: FunctionKind::Constructor,
                signature: format!("{}()", named(node, "name", source)),
                name: named(node, "name", source),
                parameters: 0,
            },
            "class_declaration" => type_entity(node, source, TypeKind::Class),
            "interface_declaration" => type_entity(node, source, TypeKind::Interface),
            "enum_declaration" => type_entity(node, source, TypeKind::Enum),
            "record_declaration" => type_entity(node, source, TypeKind::Record),
            "annotation_type_declaration" => type_entity(node, source, TypeKind::Annotation),
            "class_body"
                if node.parent().is_some_and(|p| {
                    matches!(p.kind(), "object_creation_expression" | "enum_constant")
                }) =>
            {
                Entity::Anonymous
            }
            _ => return None,
        })
    }

    fn effects(&self, node: Node<'_>, source: &[u8], function: Option<&str>) -> Effects {
        match node.kind() {
            "if_statement" => {
                let alternative = node.child_by_field_name("alternative");
                let final_else = alternative.is_some_and(|a| a.kind() != "if_statement");
                let else_if = node.parent().is_some_and(|p| {
                    p.kind() == "if_statement" && is(node, p.child_by_field_name("alternative"))
                });
                if else_if {
                    Effects {
                        cyclomatic: 1,
                        cognitive: 1 + u32::from(final_else),
                        headers: &["condition"],
                        continues_chain: true,
                        ..Effects::default()
                    }
                } else {
                    Effects {
                        cognitive: u32::from(final_else),
                        ..structural(1, &["condition"])
                    }
                }
            }
            "for_statement" => structural(1, &["init", "condition", "update"]),
            "enhanced_for_statement" => structural(1, &["value"]),
            "while_statement" | "do_statement" => structural(1, &["condition"]),
            "switch_expression" | "switch_statement" => structural(0, &["condition"]),
            "switch_label" => Effects {
                cyclomatic: u32::from(node.child(0).is_some_and(|c| c.kind() == "case")),
                ..Effects::default()
            },
            "catch_clause" => Effects {
                cyclomatic: 1,
                structural: true,
                nests: true,
                ..Effects::default()
            },
            "try_statement" | "try_with_resources_statement" | "synchronized_statement" => {
                Effects {
                    deepens: true,
                    ..Effects::default()
                }
            }
            "ternary_expression" => Effects {
                cyclomatic: 1,
                structural: true,
                nests: true,
                ..Effects::default()
            },
            "lambda_expression" => Effects {
                nests: true,
                ..Effects::default()
            },
            "binary_expression" => {
                let operator = named(node, "operator", source);
                if operator != "&&" && operator != "||" {
                    return Effects::default();
                }
                let continues_run = parent_skipping_parentheses(node).is_some_and(|p| {
                    p.kind() == "binary_expression" && named(p, "operator", source) == operator
                });
                Effects {
                    cyclomatic: 1,
                    cognitive: u32::from(!continues_run),
                    ..Effects::default()
                }
            }
            "break_statement" | "continue_statement" => Effects {
                cognitive: u32::from(node.named_child_count() > 0),
                ..Effects::default()
            },
            "method_invocation" => {
                let own_call = function.is_some_and(|f| {
                    text_of_field(node, "name", source) == f
                        && node
                            .child_by_field_name("object")
                            .is_none_or(|o| o.kind() == "this")
                });
                Effects {
                    cognitive: u32::from(own_call),
                    ..Effects::default()
                }
            }
            _ => Effects::default(),
        }
    }

    fn token(&self, node: Node<'_>) -> Token {
        if node.is_extra() || node.is_error() || node.is_missing() {
            return Token::None;
        }
        match node.kind() {
            "string_literal" | "character_literal" | "text_block" => Token::Operand,
            kind if node.child_count() == 0 => {
                if node.is_named() {
                    Token::Operand
                } else if SKIPPED_PUNCTUATION.contains(&kind) {
                    Token::None
                } else {
                    Token::Operator
                }
            }
            _ => Token::None,
        }
    }
}

fn text_of_field<'a>(node: Node<'_>, field: &str, source: &'a [u8]) -> &'a str {
    node.child_by_field_name(field)
        .map(|n| text(n, source))
        .unwrap_or("")
}
