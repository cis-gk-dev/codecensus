//! Rust: node classification for the shared measuring walk, on
//! `tree-sitter-rust`. Counts raw numbers only; see `measure.rs` for the
//! definitions every language shares. What is specific to Rust:
//!
//! - Functions are every `fn` with a body or without one: free functions,
//!   nested functions, methods of an `impl` or a `trait` (a trait method with
//!   no default body is still a function, as an abstract Java method is) and
//!   foreign `fn` declarations in an `extern` block. A function inside an
//!   `impl` or `trait` is a `method`, any other a `function`. Rust has no
//!   constructors or accessors as syntax, so `new` and getters are methods.
//! - A closure (`|x| ...`) inside a function is not a function, as with Java
//!   lambdas: its body counts toward the function around it and adds one
//!   cognitive nesting level. A closure with no function around it (a `const`
//!   or `static` initializer) is a function named `<anonymous>`. A nested `fn`
//!   is a function of its own and is not added to the one around it.
//! - Names are unique within the file. A free function keeps its name, a
//!   method is `Type.name` (`Type as Trait.name` in a trait impl, so the
//!   `fmt` of `Display` and of `Debug` differ) and a function in an inline
//!   `mod` is `module.name`. A repeated name (two `#[cfg]` variants of one
//!   function) is numbered `#2`. A `self` parameter is not counted as a
//!   parameter, as the implicit `this` of other languages is not.
//! - Types are `struct` and `union` (kind `struct`), `enum` and `trait`
//!   declarations. An `impl` block is no type: its methods are added to the
//!   method count of the type of that name declared in the same file and
//!   module (a type implemented in another file, or a generic `impl<T> Tr for
//!   T`, adds to no record). A trait's method count is its `fn`s. A field
//!   count is the declared fields of a `struct` or `union`, tuple fields
//!   included. Enum variants and associated items are not counted as fields.
//! - Cyclomatic adds one for `if` and `else if` (also `if let` and `let`
//!   chains), each loop (`for`, `while`, `while let`; a bare `loop` adds
//!   nothing, its exits are the `if` and `match` inside), each `match` arm
//!   except an unguarded `_` arm, each `?` operator (a hidden early return),
//!   and each `&&` and `||`. `unsafe` blocks, `async` blocks, `.await` and
//!   `else` add nothing.
//! - Cognitive follows the shared rules, plus 1 for a labeled `break` or
//!   `continue`. A `match` counts once however many arms it has. A run of the
//!   same boolean operator counts once. A `loop` counts as other loops do.
//!   `?` adds nothing: it is shorthand for the early return the shared rules
//!   already treat as free.
//! - Recursion is a call to the enclosing function's own name, written
//!   plainly, through `self.` or through `Self::`.
//! - Nesting depth counts `if` (not `else if`), loops and `match`. Closures,
//!   `unsafe` and `async` blocks do not add depth.
//! - A macro call's arguments are an unparsed token tree. Decisions written
//!   inside one (`assert!(a && b)`, `vec![if x { 1 } else { 2 }]`) add to no
//!   count, and its tokens are counted as Halstead operators and operands.
//!   Macro definitions (`macro_rules!`) are not measured.
//! - A function's length starts at its `fn` line or its `pub` / `async` /
//!   `unsafe` modifiers. Outer attributes and doc comments above it are not
//!   part of the length, because the grammar places them beside the function.

use tree_sitter::Node;

use super::common::{
    self, boolean_operator, count_kinds, leaf_token, structural, text, text_of_field,
};
use super::measure::{Context, Effects, Entity, Syntax, Token};
use crate::report::{FunctionKind, TypeKind};

pub(super) struct Rust;

fn is_function(node: Node<'_>) -> bool {
    matches!(node.kind(), "function_item" | "function_signature_item")
}

/// The parameters of a signature, `self` excluded.
fn parameter_count(node: Node<'_>) -> u64 {
    let Some(list) = node.child_by_field_name("parameters") else {
        return 0;
    };
    match list.kind() {
        "closure_parameters" => {
            let mut cursor = list.walk();
            list.children(&mut cursor)
                .filter(|c| c.is_named() && !c.is_extra())
                .count() as u64
        }
        _ => count_kinds(list, &["parameter", "variadic_parameter"]),
    }
}

/// The type name an `impl` or a path is about, without generics or path:
/// `Foo` of `a::b::Foo<T>`. Other types (`&Foo`, `[T]`) give their text.
pub(in crate::extractors) fn simple_type_name(root: Node<'_>, source: &[u8]) -> String {
    let mut node = root;
    loop {
        match node.kind() {
            "generic_type" => match node.child_by_field_name("type") {
                Some(inner) => node = inner,
                None => return String::new(),
            },
            "scoped_type_identifier" | "scoped_identifier" => {
                return text_of_field(node, "name", source).into();
            }
            _ => return common::strip_spaces(text(node, source)),
        }
    }
}

/// How many functions a declaration list holds directly.
fn count_functions(body: Option<Node<'_>>) -> u64 {
    body.map_or(0, |b| {
        count_kinds(b, &["function_item", "function_signature_item"])
    })
}

fn function(node: Node<'_>, source: &[u8], at: &Context<'_, '_>) -> Entity {
    let in_type_body = at.parent().is_some_and(|p| p.kind() == "declaration_list")
        && at
            .grandparent()
            .is_some_and(|g| matches!(g.kind(), "impl_item" | "trait_item"));
    let name = text_of_field(node, "name", source).to_string();
    Entity::Function {
        kind: if in_type_body {
            FunctionKind::Method
        } else {
            FunctionKind::Function
        },
        signature: name.clone(),
        name,
        parameters: parameter_count(node),
    }
}

fn type_entity(node: Node<'_>, source: &[u8], kind: TypeKind) -> Entity {
    let body = node.child_by_field_name("body");
    let (methods, fields) = match node.kind() {
        "trait_item" => (count_functions(body), 0),
        "struct_item" | "union_item" => (
            0,
            body.map_or(0, |b| match b.kind() {
                "field_declaration_list" => count_kinds(b, &["field_declaration"]),
                _ => {
                    let mut cursor = b.walk();
                    b.children_by_field_name("type", &mut cursor).count() as u64
                }
            }),
        ),
        _ => (0, 0),
    };
    Entity::Type {
        kind,
        name: text_of_field(node, "name", source).to_string(),
        methods,
        fields,
    }
}

fn impl_entity(node: Node<'_>, source: &[u8]) -> Entity {
    let target = node
        .child_by_field_name("type")
        .map(|t| simple_type_name(t, source))
        .unwrap_or_default();
    let name = match node.child_by_field_name("trait") {
        Some(t) => format!("{target} as {}", simple_type_name(t, source)),
        None => target.clone(),
    };
    Entity::Scope {
        name,
        target: Some(target),
        methods: count_functions(node.child_by_field_name("body")),
    }
}

/// `if` and `else if`. A plain `else` is scored on its `else_clause`.
fn if_effects<'t>(at: &Context<'_, 't>) -> Effects {
    let headers: &[&str] = &["condition"];
    if at.parent().is_some_and(|p| p.kind() == "else_clause") {
        Effects {
            cyclomatic: 1,
            cognitive: 1,
            headers,
            continues_chain: true,
            ..Effects::default()
        }
    } else {
        structural(1, headers)
    }
}

/// The arm that matches everything and has no guard: `_ => ...`.
fn is_catch_all(arm: Node<'_>, source: &[u8]) -> bool {
    arm.child_by_field_name("pattern").is_some_and(|pattern| {
        pattern.named_child_count() == 0
            && pattern.child_by_field_name("condition").is_none()
            && text(pattern, source) == "_"
    })
}

/// Whether a call reaches the function `name` again: a plain call, one
/// through `self.` or one through `Self::`.
fn calls_itself(call: Node<'_>, name: &str, source: &[u8]) -> bool {
    let Some(callee) = call.child_by_field_name("function") else {
        return false;
    };
    match callee.kind() {
        "identifier" => text(callee, source) == name,
        "field_expression" => {
            callee
                .child_by_field_name("value")
                .is_some_and(|v| v.kind() == "self")
                && text_of_field(callee, "field", source) == name
        }
        "scoped_identifier" => {
            callee
                .child_by_field_name("path")
                .is_some_and(|p| text(p, source) == "Self")
                && text_of_field(callee, "name", source) == name
        }
        _ => false,
    }
}

impl Syntax for Rust {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_rust::LANGUAGE.into()
    }

    fn entity<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Option<Entity> {
        Some(match node.kind() {
            _ if is_function(node) => function(node, source, at),
            "closure_expression" if !at.in_function => Entity::Function {
                kind: FunctionKind::Function,
                name: "<anonymous>".to_string(),
                signature: "<anonymous>".to_string(),
                parameters: parameter_count(node),
            },
            "struct_item" | "union_item" => type_entity(node, source, TypeKind::Struct),
            "enum_item" => type_entity(node, source, TypeKind::Enum),
            "trait_item" => type_entity(node, source, TypeKind::Trait),
            "impl_item" => impl_entity(node, source),
            "mod_item" if node.child_by_field_name("body").is_some() => Entity::Scope {
                name: text_of_field(node, "name", source).to_string(),
                target: None,
                methods: 0,
            },
            _ => return None,
        })
    }

    fn effects<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Effects {
        match node.kind() {
            "if_expression" => if_effects(at),
            "else_clause" => Effects {
                cognitive: u32::from(node.named_child(0).is_some_and(|c| c.kind() == "block")),
                ..Effects::default()
            },
            "let_chain" => Effects {
                cyclomatic: count_kinds(node, &["&&"]) as u32,
                cognitive: 1,
                ..Effects::default()
            },
            "while_expression" => structural(1, &["condition"]),
            "for_expression" => structural(1, &["value"]),
            "loop_expression" => structural(0, &[]),
            "match_expression" => structural(0, &["value"]),
            "match_arm" => Effects {
                cyclomatic: u32::from(!is_catch_all(node, source)),
                ..Effects::default()
            },
            "try_expression" => Effects {
                cyclomatic: 1,
                ..Effects::default()
            },
            "closure_expression" => Effects {
                nests: true,
                ..Effects::default()
            },
            "binary_expression" => boolean_operator(node, source, at),
            "break_expression" | "continue_expression" => Effects {
                cognitive: u32::from(count_kinds(node, &["label"]) > 0),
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
        // A comment's leaves include the `/` and `!` of a doc marker, which
        // look like operators, so the whole comment is skipped.
        if matches!(node.kind(), "line_comment" | "block_comment") {
            return Token::Skip;
        }
        leaf_token(
            node,
            &[
                "string_literal",
                "raw_string_literal",
                "char_literal",
                "lifetime",
            ],
            &[";", ",", ")", "]", "}"],
        )
    }
}
