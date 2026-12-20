//! Kotlin: node classification for the shared measuring walk, on
//! `tree-sitter-kotlin-ng`. Counts raw numbers only; see `measure.rs` for the
//! definitions every language shares. What is specific to Kotlin:
//!
//! - Functions are `fun` declarations (top-level, local, member, extension and
//!   interface members without a body), secondary constructors, `init`
//!   blocks (a `constructor` named `init`) and property getters and setters
//!   that have a body (an `accessor` named `prop.get` or `prop.set`). Kinds: a
//!   `fun` in a class, object or interface body is a `method`; any other `fun`
//!   is a `function`. A primary constructor is not a function.
//! - A lambda (`{ x -> ... }`) or anonymous function inside a function is not
//!   a function, as with Java lambdas: its body counts toward the function
//!   around it and adds one cognitive nesting level. A lambda with no
//!   function around it (a property initializer, a top-level call in a `.kts`
//!   script) is a function named `<anonymous>`.
//! - Overloads are told apart by the parameter types, written without spaces.
//! - Types are classes (`data`, `sealed`, `value`, `inner` and `abstract`
//!   classes included), interfaces (`fun interface` too), enum classes,
//!   annotation classes (kind `annotation`), and `object` and `companion
//!   object` declarations (kind `object`; an unnamed companion is
//!   `Companion`). An object expression (`object : T { ... }`) is an
//!   anonymous body with no type record. A type's method count is its `fun`
//!   declarations. Its field count is its declared properties plus the `val`
//!   and `var` parameters of its primary constructor. Enum entries are not
//!   counted as fields.
//! - Cyclomatic adds one for `if` and `else if`, each loop, each `when`
//!   entry that is not `else`, each `catch`, each `?:`, and each `&&` and
//!   `||`. `?.`, `!!` and `as?` add nothing.
//! - Cognitive follows the shared rules, plus 1 for a labeled `break` or
//!   `continue`. A `when` counts once however many entries it has. A run of the same boolean operator counts once.
//! - Recursion is a call to the enclosing function's own name, written
//!   plainly or through `this`.
//! - Nesting depth counts `if` (not `else if`), loops, `when` and `try`. A
//!   `catch` body sits at the depth of its `try` body, and lambdas and `?:` do
//!   not add depth.

use tree_sitter::Node;

use super::common::{self, strip_spaces, structural, text, text_of_field};
use super::measure::{Context, Effects, Entity, Syntax, Token, FIRST_NAMED_CHILD};
use crate::report::{FunctionKind, TypeKind};

pub(super) struct Kotlin;

/// The `type` of each `parameter` of a parameter list, spaces removed.
fn parameter_types(list: Node<'_>, source: &[u8]) -> Vec<String> {
    let mut cursor = list.walk();
    list.children(&mut cursor)
        .filter(|c| c.kind() == "parameter")
        .map(|p| {
            p.named_child(p.named_child_count().saturating_sub(1) as u32)
                .map(|ty| strip_spaces(text(ty, source)))
                .unwrap_or_default()
        })
        .collect()
}

fn child_of_kind<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    let mut cursor = node.walk();
    let found = node.children(&mut cursor).find(|c| c.kind() == kind);
    found
}

fn function(node: Node<'_>, source: &[u8], kind: FunctionKind, name: String) -> Entity {
    let types = child_of_kind(node, "function_value_parameters")
        .map(|list| parameter_types(list, source))
        .unwrap_or_default();
    Entity::Function {
        kind,
        signature: format!("{name}({})", types.join(",")),
        name,
        parameters: types.len() as u64,
    }
}

/// The name of the property a getter or setter belongs to.
fn property_name(property: Node<'_>, source: &[u8]) -> String {
    child_of_kind(property, "variable_declaration")
        .and_then(|v| v.named_child(0))
        .map_or(String::new(), |n| text(n, source).to_string())
}

fn accessor(
    node: Node<'_>,
    source: &[u8],
    at: &Context<'_, '_>,
    suffix: &str,
    parameters: u64,
) -> Option<Entity> {
    child_of_kind(node, "function_body")?;
    let property = at.parent().filter(|p| p.kind() == "property_declaration")?;
    let name = format!("{}.{suffix}", property_name(property, source));
    Some(Entity::Function {
        kind: FunctionKind::Accessor,
        signature: name.clone(),
        name,
        parameters,
    })
}

fn lambda_parameters(node: Node<'_>) -> u64 {
    child_of_kind(node, "lambda_parameters").map_or(0, |list| list.named_child_count() as u64)
}

fn anonymous(parameters: u64) -> Entity {
    Entity::Function {
        kind: FunctionKind::Function,
        name: "<anonymous>".to_string(),
        signature: "<anonymous>".to_string(),
        parameters,
    }
}

/// The members of a body: its `fun` and property declarations.
fn count_members(body: Node<'_>) -> (u64, u64) {
    let (mut methods, mut fields) = (0, 0);
    let mut cursor = body.walk();
    for member in body.children(&mut cursor) {
        match member.kind() {
            "function_declaration" => methods += 1,
            "property_declaration" => fields += 1,
            _ => {}
        }
    }
    (methods, fields)
}

/// Whether a `class_parameter` declares a property: it has `val` or `var`.
fn declares_property(parameter: Node<'_>) -> bool {
    let mut cursor = parameter.walk();
    let found = parameter
        .children(&mut cursor)
        .any(|t| matches!(t.kind(), "val" | "var"));
    found
}

fn type_entity(node: Node<'_>, source: &[u8]) -> Entity {
    let mut kind = TypeKind::Class;
    let (mut methods, mut fields) = (0, 0);
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "interface" => kind = TypeKind::Interface,
            "modifiers" => {
                let mut inner = child.walk();
                for modifier in child.children(&mut inner) {
                    if modifier.kind() == "class_modifier" {
                        match text(modifier, source) {
                            "enum" => kind = TypeKind::Enum,
                            "annotation" => kind = TypeKind::Annotation,
                            _ => {}
                        }
                    }
                }
            }
            "primary_constructor" => {
                if let Some(parameters) = child_of_kind(child, "class_parameters") {
                    let mut inner = parameters.walk();
                    fields += parameters
                        .children(&mut inner)
                        .filter(|p| p.kind() == "class_parameter" && declares_property(*p))
                        .count() as u64;
                }
            }
            "class_body" | "enum_class_body" => {
                let (m, f) = count_members(child);
                methods += m;
                fields += f;
            }
            _ => {}
        }
    }
    Entity::Type {
        kind,
        name: text_of_field(node, "name", source).to_string(),
        methods,
        fields,
    }
}

fn object_entity(node: Node<'_>, source: &[u8], fallback: &str) -> Entity {
    let (mut methods, mut fields) = (0, 0);
    if let Some(body) = child_of_kind(node, "class_body") {
        (methods, fields) = count_members(body);
    }
    let name = node
        .child_by_field_name("name")
        .map_or(fallback, |n| text(n, source));
    Entity::Type {
        kind: TypeKind::Object,
        name: name.to_string(),
        methods,
        fields,
    }
}

/// The `if` in `else if`: it is the expression right after the `else` of the
/// `if` above it.
fn is_else_if<'t>(node: Node<'t>, at: &Context<'_, 't>) -> bool {
    let Some(parent) = at.parent().filter(|p| p.kind() == "if_expression") else {
        return false;
    };
    let mut cursor = parent.walk();
    let mut after_else = false;
    for child in parent.children(&mut cursor) {
        if after_else {
            return child.id() == node.id();
        }
        after_else = child.kind() == "else";
    }
    false
}

/// An `if` with an `else` that does not continue into another `if`.
fn has_plain_else(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let mut after_else = false;
    for child in node.children(&mut cursor) {
        if after_else {
            return child.kind() != "if_expression";
        }
        after_else = child.kind() == "else";
    }
    false
}

fn if_effects<'t>(node: Node<'t>, at: &Context<'_, 't>) -> Effects {
    let plain_else = has_plain_else(node);
    if is_else_if(node, at) {
        Effects {
            cyclomatic: 1,
            cognitive: 1 + u32::from(plain_else),
            headers: &["condition"],
            continues_chain: true,
            ..Effects::default()
        }
    } else {
        Effects {
            cognitive: u32::from(plain_else),
            ..structural(1, &["condition"])
        }
    }
}

/// Whether a call reaches the function `name` again: a plain call or one
/// through `this`.
fn calls_itself(call: Node<'_>, name: &str, source: &[u8]) -> bool {
    let Some(callee) = call.named_child(0) else {
        return false;
    };
    match callee.kind() {
        "identifier" => text(callee, source) == name,
        "navigation_expression" => {
            callee
                .named_child(0)
                .is_some_and(|o| o.kind() == "this_expression")
                && callee
                    .named_child(1)
                    .is_some_and(|n| text(n, source) == name)
        }
        _ => false,
    }
}

impl Syntax for Kotlin {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_kotlin_ng::LANGUAGE.into()
    }

    fn entity<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Option<Entity> {
        Some(match node.kind() {
            "function_declaration" => {
                let member = at
                    .parent()
                    .is_some_and(|p| matches!(p.kind(), "class_body" | "enum_class_body"));
                let kind = if member {
                    FunctionKind::Method
                } else {
                    FunctionKind::Function
                };
                let name = text_of_field(node, "name", source).to_string();
                function(node, source, kind, name)
            }
            "secondary_constructor" => function(
                node,
                source,
                FunctionKind::Constructor,
                "constructor".to_string(),
            ),
            "anonymous_initializer" => Entity::Function {
                kind: FunctionKind::Constructor,
                name: "init".to_string(),
                signature: "init".to_string(),
                parameters: 0,
            },
            "getter" => return accessor(node, source, at, "get", 0),
            "setter" => return accessor(node, source, at, "set", 1),
            "lambda_literal" if !at.in_function => anonymous(lambda_parameters(node)),
            "anonymous_function" if !at.in_function => anonymous(
                child_of_kind(node, "function_value_parameters")
                    .map_or(0, |l| parameter_types(l, source).len() as u64),
            ),
            "class_declaration" => type_entity(node, source),
            "object_declaration" => object_entity(node, source, "<object>"),
            "companion_object" => object_entity(node, source, "Companion"),
            "object_literal" => Entity::Anonymous,
            _ => return None,
        })
    }

    fn effects<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Effects {
        match node.kind() {
            "if_expression" => if_effects(node, at),
            "for_statement" => structural(1, &[]),
            "while_statement" | "do_while_statement" => structural(1, &["condition"]),
            "when_expression" => {
                let subject = node
                    .named_child(0)
                    .is_some_and(|c| c.kind() == "when_subject");
                structural(0, if subject { &[FIRST_NAMED_CHILD] } else { &[] })
            }
            "when_entry" => Effects {
                cyclomatic: u32::from(node.child(0).is_some_and(|c| c.kind() != "else")),
                ..Effects::default()
            },
            "catch_block" => common::catch(),
            "try_expression" => Effects {
                deepens: true,
                ..Effects::default()
            },
            "lambda_literal" | "anonymous_function" => Effects {
                nests: true,
                ..Effects::default()
            },
            "binary_expression" => match text_of_field(node, "operator", source) {
                "&&" | "||" => common::boolean_operator(node, source, at),
                "?:" => Effects {
                    cyclomatic: 1,
                    ..Effects::default()
                },
                _ => Effects::default(),
            },
            // The grammar reads `break@outer` as a labeled expression.
            "labeled_expression" => Effects {
                cognitive: u32::from(node.child(0).is_some_and(|label| {
                    let label = text(label, source);
                    label.starts_with("break@") || label.starts_with("continue@")
                })),
                ..Effects::default()
            },
            "call_expression" => Effects {
                cognitive: u32::from(at.function.is_some_and(|f| calls_itself(node, f, source))),
                ..Effects::default()
            },
            _ => Effects::default(),
        }
    }

    fn token(&self, node: Node<'_>) -> Token {
        common::leaf_token(
            node,
            &[
                "string_literal",
                "multiline_string_literal",
                "character_literal",
            ],
            &[";", ",", ")", "]", "}"],
        )
    }
}
