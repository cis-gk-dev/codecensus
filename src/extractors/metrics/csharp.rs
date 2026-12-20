//! C#: node classification for the shared measuring walk, on
//! `tree-sitter-c-sharp`.
//!
//! Counts raw numbers only; see `measure.rs` for the definitions every
//! language shares. What is specific to C#:
//!
//! - Functions are methods (abstract and interface methods included),
//!   operators, conversion operators, destructors, constructors, local
//!   functions and accessors. An accessor is a `get`, `set`, `init`, `add` or
//!   `remove` with a body, or an expression-bodied property or indexer (read
//!   as its `get`). An auto-property accessor (`get;`) has no body and is not
//!   a function. Local functions are functions of their own, like the methods
//!   of a Java local class: their numbers are not added to the method around
//!   them.
//! - Lambdas and anonymous methods are not functions, as in Java. Their bodies
//!   count toward the function around them, and a lambda adds one cognitive
//!   nesting level. Code outside any function (top-level statements, field
//!   initializers, lambdas in them) is not measured.
//! - Types are classes, structs, interfaces, enums and records (`record struct`
//!   included, as a record). A type's method count is its methods, operators
//!   and conversion operators (constructors, destructors and accessors
//!   excluded). Its field count is its declared field and event-field
//!   variables (`int a, b;` is two), its properties (auto-properties are
//!   C#'s fields) and the components of a record. Enum members are not
//!   counted as fields. Namespaces are not types.
//! - Cyclomatic adds one for `if`, each loop, each `catch`, each `case`
//!   label, each switch expression arm other than the `_` discard, each `?:`
//!   and each `&&` or `||`. `??` and `?.` add nothing.
//! - Cognitive follows the shared rules, plus 1 for `goto`. A `switch`
//!   statement or expression counts once, however many arms it has.
//! - Recursion is a call to the enclosing function's own name with no
//!   receiver or with `this`, matched by name.
//! - Nesting depth counts `if` (not `else if`), loops, `switch`
//!   statements and expressions, `try` and `lock`.

use tree_sitter::Node;

use super::common::{
    self, boolean_operator, count_kinds, is, leaf_token, named, strip_spaces, structural, text,
    text_of_field,
};
use super::measure::{Context, Effects, Entity, Syntax, Token, FIRST_NAMED_CHILD};
use crate::report::{FunctionKind, TypeKind};

pub(super) struct CSharp;

/// Parameter types with spaces removed. A `params` array parameter has no
/// `parameter` node: its `type` and `name` sit on the list itself.
fn parameters(list: Option<Node<'_>>, source: &[u8]) -> Vec<String> {
    let Some(list) = list else {
        return Vec::new();
    };
    let mut cursor = list.walk();
    let mut types: Vec<String> = list
        .children(&mut cursor)
        .filter(|c| c.kind() == "parameter")
        .map(|p| strip_spaces(text_of_field(p, "type", source)))
        .collect();
    if list.child_by_field_name("name").is_some() {
        types.push(strip_spaces(text_of_field(list, "type", source)));
    }
    types
}

fn function(node: Node<'_>, source: &[u8], kind: FunctionKind, name: String) -> Entity {
    let types = parameters(node.child_by_field_name("parameters"), source);
    Entity::Function {
        kind,
        signature: format!("{name}({})", types.join(",")),
        name,
        parameters: types.len() as u64,
    }
}

/// An accessor of `owner`, a property, indexer or event: `Name.get`. The
/// indexer's parameters are the accessor's.
fn accessor(owner: Node<'_>, accessor_name: &str, source: &[u8]) -> Entity {
    let owner_name = if owner.kind() == "indexer_declaration" {
        "this".to_string()
    } else {
        named(owner, "name", source)
    };
    let name = format!("{owner_name}.{accessor_name}");
    let types = parameters(owner.child_by_field_name("parameters"), source);
    Entity::Function {
        kind: FunctionKind::Accessor,
        signature: format!("{name}({})", types.join(",")),
        name,
        parameters: types.len() as u64,
    }
}

fn type_entity(node: Node<'_>, source: &[u8], kind: TypeKind) -> Entity {
    let (mut methods, mut fields) = (0, 0);
    if let Some(body) = node
        .child_by_field_name("body")
        .filter(|b| b.kind() == "declaration_list")
    {
        methods = count_kinds(
            body,
            &[
                "method_declaration",
                "operator_declaration",
                "conversion_operator_declaration",
            ],
        );
        let mut cursor = body.walk();
        for member in body.children(&mut cursor) {
            match member.kind() {
                "property_declaration" => fields += 1,
                "field_declaration" | "event_field_declaration" => {
                    let mut inner = member.walk();
                    fields += member
                        .children(&mut inner)
                        .filter(|c| c.kind() == "variable_declaration")
                        .map(|declaration| count_kinds(declaration, &["variable_declarator"]))
                        .sum::<u64>();
                }
                _ => {}
            }
        }
    }
    if kind == TypeKind::Record {
        let mut cursor = node.walk();
        let list = node
            .children(&mut cursor)
            .find(|c| c.kind() == "parameter_list");
        fields += parameters(list, source).len() as u64;
    }
    Entity::Type {
        kind,
        name: named(node, "name", source),
        methods,
        fields,
    }
}

/// The name a call goes through when it has no receiver or `this`.
fn own_call_name<'a>(call: Node<'_>, source: &'a [u8]) -> Option<&'a str> {
    let function = call.child_by_field_name("function")?;
    let callee = match function.kind() {
        "member_access_expression" => {
            if function.child_by_field_name("expression")?.kind() != "this" {
                return None;
            }
            function.child_by_field_name("name")?
        }
        _ => function,
    };
    match callee.kind() {
        "identifier" => Some(text(callee, source)),
        "generic_name" => callee.child(0).map(|n| text(n, source)),
        _ => None,
    }
}

impl Syntax for CSharp {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_c_sharp::LANGUAGE.into()
    }

    fn entity<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Option<Entity> {
        Some(match node.kind() {
            "method_declaration" => function(
                node,
                source,
                FunctionKind::Method,
                named(node, "name", source),
            ),
            "constructor_declaration" => function(
                node,
                source,
                FunctionKind::Constructor,
                named(node, "name", source),
            ),
            "destructor_declaration" => function(
                node,
                source,
                FunctionKind::Method,
                format!("~{}", named(node, "name", source)),
            ),
            "operator_declaration" => function(
                node,
                source,
                FunctionKind::Method,
                format!("operator{}", named(node, "operator", source)),
            ),
            "conversion_operator_declaration" => function(
                node,
                source,
                FunctionKind::Method,
                format!(
                    "operator {}",
                    strip_spaces(text_of_field(node, "type", source))
                ),
            ),
            "local_function_statement" => function(
                node,
                source,
                FunctionKind::Function,
                named(node, "name", source),
            ),
            "accessor_declaration" if node.child_by_field_name("body").is_some() => {
                let owner = at.grandparent()?;
                accessor(owner, text_of_field(node, "name", source), source)
            }
            "property_declaration" | "indexer_declaration"
                if node
                    .child_by_field_name("value")
                    .is_some_and(|v| v.kind() == "arrow_expression_clause") =>
            {
                accessor(node, "get", source)
            }
            "class_declaration" => type_entity(node, source, TypeKind::Class),
            "struct_declaration" => type_entity(node, source, TypeKind::Struct),
            "interface_declaration" => type_entity(node, source, TypeKind::Interface),
            "enum_declaration" => type_entity(node, source, TypeKind::Enum),
            "record_declaration" => type_entity(node, source, TypeKind::Record),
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
            "for_statement" => structural(1, &["initializer", "condition", "update"]),
            "foreach_statement" => structural(1, &["right"]),
            "while_statement" | "do_statement" => structural(1, &["condition"]),
            "switch_statement" => structural(0, &["value"]),
            "switch_expression" => structural(0, &[FIRST_NAMED_CHILD]),
            "switch_section" => Effects {
                cyclomatic: count_kinds(node, &["case"]) as u32,
                ..Effects::default()
            },
            "switch_expression_arm" => {
                let discard = node
                    .named_child(0)
                    .is_some_and(|pattern| pattern.kind() == "discard");
                Effects {
                    cyclomatic: u32::from(!discard),
                    ..Effects::default()
                }
            }
            "catch_clause" => common::catch(),
            "try_statement" | "lock_statement" => Effects {
                deepens: true,
                ..Effects::default()
            },
            "conditional_expression" => common::ternary(),
            "lambda_expression" | "anonymous_method_expression" => Effects {
                nests: true,
                ..Effects::default()
            },
            "binary_expression" => boolean_operator(node, source, at),
            "goto_statement" => Effects {
                cognitive: 1,
                ..Effects::default()
            },
            "invocation_expression" => Effects {
                cognitive: u32::from(
                    at.function
                        .is_some_and(|f| own_call_name(node, source) == Some(f)),
                ),
                ..Effects::default()
            },
            _ => Effects::default(),
        }
    }

    fn token(&self, node: Node<'_>) -> Token {
        leaf_token(
            node,
            &[
                "string_literal",
                "verbatim_string_literal",
                "raw_string_literal",
                "character_literal",
            ],
            &[
                ";",
                ",",
                ")",
                "]",
                "}",
                "interpolation_start",
                "interpolation_brace",
                "interpolation_quote",
            ],
        )
    }
}
