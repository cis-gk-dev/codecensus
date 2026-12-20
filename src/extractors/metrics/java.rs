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

use super::common::{
    self, boolean_operator, count_kinds, is, leaf_token, named, strip_spaces, structural, text,
    text_of_field,
};
use super::measure::{Context, Effects, Entity, Syntax, Token};
use crate::report::{FunctionKind, TypeKind};

pub(super) struct Java;

/// The declared type of a parameter with spaces removed, `int...` for varargs.
fn parameter_type(parameter: Node<'_>, source: &[u8]) -> String {
    let strip = strip_spaces;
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

impl Syntax for Java {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_java::LANGUAGE.into()
    }

    fn entity<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Option<Entity> {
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
                if at.parent().is_some_and(|p| {
                    matches!(p.kind(), "object_creation_expression" | "enum_constant")
                }) =>
            {
                Entity::Anonymous
            }
            _ => return None,
        })
    }

    fn effects<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Effects {
        match node.kind() {
            "if_statement" => {
                let alternative = node.child_by_field_name("alternative");
                let final_else = alternative.is_some_and(|a| a.kind() != "if_statement");
                let else_if = at.parent().is_some_and(|p| {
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
            "catch_clause" => common::catch(),
            "try_statement" | "try_with_resources_statement" | "synchronized_statement" => {
                Effects {
                    deepens: true,
                    ..Effects::default()
                }
            }
            "ternary_expression" => common::ternary(),
            "lambda_expression" => Effects {
                nests: true,
                ..Effects::default()
            },
            "binary_expression" => boolean_operator(node, source, at),
            "break_statement" | "continue_statement" => Effects {
                cognitive: u32::from(node.named_child_count() > 0),
                ..Effects::default()
            },
            "method_invocation" => {
                let own_call = at.function.is_some_and(|f| {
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
        leaf_token(
            node,
            &["string_literal", "character_literal", "text_block"],
            &[";", ",", ")", "]", "}"],
        )
    }
}
