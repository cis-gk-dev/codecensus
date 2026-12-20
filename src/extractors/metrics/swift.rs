//! Swift: node classification for the shared measuring walk, on
//! `tree-sitter-swift`. Counts raw numbers only; see `measure.rs` for the
//! definitions every language shares. What is specific to Swift:
//!
//! - Functions are every `func` (also a protocol requirement with no body, as
//!   an abstract Java method is), `init`, `deinit`, `subscript` accessors,
//!   and the accessors of a property: a computed property's shorthand getter
//!   (`var x: Int { 1 }`), each `get`, `set` and `_modify`, and each `willSet`
//!   and `didSet`. Kinds: `init` is a `constructor`; a `func` or `deinit` in a
//!   type, extension or protocol is a `method`; a top-level or local `func` is
//!   a `function`; a property or subscript accessor is an `accessor`.
//! - Names are unique within the file. A `func` or `init` is its name with its
//!   argument labels (`add(_:to:)`, `init(a:)`), so overloads stay apart; a
//!   repeated signature is numbered `#2`. A getter is the property name, a
//!   setter is the name followed by `=`, an observer is the name followed by
//!   `.willSet` or `.didSet`, and a subscript is `subscript`.
//! - A closure (`{ x in ... }`) inside a function is not a function: its body
//!   counts toward the function around it and adds one cognitive nesting
//!   level. This is what makes a SwiftUI `body` with `onTapGesture` handlers
//!   score high. A closure with no function around it (a stored property
//!   initializer) is a function named `<anonymous>`. A local `func` is a
//!   function of its own and is not added to the one around it.
//! - Code outside any function (stored property initializers that are not
//!   closures) is not measured.
//! - Types are classes and actors (kind `class`), structs, enums, protocols
//!   (kind `interface`) and extensions (kind `extension`, named for the
//!   extended type). A type's method count is its `func`s and `subscript`s,
//!   protocol requirements included, and constructors excluded. Its field
//!   count is its `var` and `let` declarations, stored or computed. Enum cases
//!   are not fields.
//! - Cyclomatic adds one for `if` and `else if` (an `if let` chain is one),
//!   `guard`, `for`, `while` and `repeat`, each `catch`, each `case` of a
//!   `switch` (`default` excluded), each `?:`, each `??`, and each `&&` and
//!   `||`. `?.` and `try` add nothing.
//! - Cognitive follows the shared rules. A `switch` counts once however many
//!   cases it has. A run of the same boolean operator counts once. `guard`
//!   is scored as an `if`.
//! - Recursion is a call to the enclosing function's own name, written
//!   plainly or through `self`.
//! - Nesting depth counts `if`, `guard`, loops, `switch` and `do`. `else if`
//!   adds no depth, a `catch` body sits at the depth of its `do` body, and
//!   closures and ternaries do not add depth.
//! - Halstead: a string literal (interpolations included) is one operand.
//!   Keywords and operators are operators; the closing brackets, `,` and `;`
//!   are not counted.

use tree_sitter::Node;

use super::common::{
    self, count_kinds, leaf_token, parent_skipping_parentheses, structural, text, text_of_field,
};
use super::measure::{Context, Effects, Entity, Syntax, Token};
use crate::report::{FunctionKind, TypeKind};

pub(super) struct Swift;

/// Accessor nodes of a property or subscript with explicit `get`, `set` or
/// `_modify` blocks.
const EXPLICIT_ACCESSORS: &[&str] = &["computed_getter", "computed_setter", "computed_modify"];

/// The label a parameter is called by: `to` of `to cart: Int`, `_` of
/// `_ item: Int`, the plain name otherwise.
fn label<'a>(parameter: Node<'_>, source: &'a [u8]) -> &'a str {
    let external = parameter.child_by_field_name("external_name");
    external
        .or_else(|| parameter.child_by_field_name("name"))
        .map_or("", |n| text(n, source))
}

/// `(labels)` of a declaration: `(_:to:)`. Empty parameters give `()`.
fn labels(node: Node<'_>, source: &[u8]) -> String {
    let mut out = String::from("(");
    let mut cursor = node.walk();
    for parameter in node
        .children(&mut cursor)
        .filter(|c| c.kind() == "parameter")
    {
        out.push_str(label(parameter, source));
        out.push(':');
    }
    out.push(')');
    out
}

fn parameter_count(node: Node<'_>) -> u64 {
    count_kinds(node, &["parameter"])
}

fn closure_parameters(node: Node<'_>) -> u64 {
    let mut cursor = node.walk();
    let Some(kind) = node
        .children(&mut cursor)
        .find(|c| c.kind() == "lambda_function_type")
    else {
        return 0;
    };
    let mut cursor = kind.walk();
    let list = kind
        .children(&mut cursor)
        .find(|c| c.kind() == "lambda_function_type_parameters");
    list.map_or(0, |list| count_kinds(list, &["lambda_parameter"]))
}

/// The name a property declaration binds.
fn property_name<'a>(declaration: Node<'_>, source: &'a [u8]) -> &'a str {
    let Some(pattern) = declaration.child_by_field_name("name") else {
        return "";
    };
    text_of_field(pattern, "bound_identifier", source)
}

/// The property or subscript an accessor node belongs to, and its name.
fn owner_name<'t>(at: &Context<'_, 't>, source: &[u8]) -> String {
    for &ancestor in at.ancestors.iter().rev() {
        match ancestor.kind() {
            "property_declaration" => return property_name(ancestor, source).to_string(),
            "subscript_declaration" => return "subscript".to_string(),
            "computed_property" | "willset_didset_block" => {}
            _ => break,
        }
    }
    String::new()
}

/// A computed property or subscript body that is a bare getter.
fn is_shorthand_getter(node: Node<'_>) -> bool {
    node.kind() == "computed_property" && count_kinds(node, EXPLICIT_ACCESSORS) == 0
}

fn accessor(name: String) -> Entity {
    Entity::Function {
        kind: FunctionKind::Accessor,
        signature: name.clone(),
        name,
        parameters: 0,
    }
}

fn in_type_body(at: &Context<'_, '_>) -> bool {
    at.parent()
        .is_some_and(|p| matches!(p.kind(), "class_body" | "enum_class_body" | "protocol_body"))
}

fn function(node: Node<'_>, source: &[u8], at: &Context<'_, '_>) -> Entity {
    let name = common::text_of_field(node, "name", source).to_string();
    Entity::Function {
        kind: if in_type_body(at) {
            FunctionKind::Method
        } else {
            FunctionKind::Function
        },
        signature: format!("{name}{}", labels(node, source)),
        name,
        parameters: parameter_count(node),
    }
}

/// `class`, `struct`, `enum`, `extension` or `actor`, as the keyword reads.
fn declaration_kind<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    text_of_field(node, "declaration_kind", source)
}

/// The name the metrics and the graph give a type declaration: a type's own
/// name, an extension's extended type without its generic arguments.
pub(in crate::extractors) fn type_name(node: Node<'_>, source: &[u8]) -> Option<String> {
    if !matches!(node.kind(), "class_declaration" | "protocol_declaration") {
        return None;
    }
    let full = text_of_field(node, "name", source);
    let bare = full.split('<').next().unwrap_or(full).trim();
    Some(if bare.is_empty() { "<type>" } else { bare }.to_string())
}

/// `(methods, fields)` declared directly in a body.
fn count_members(body: Node<'_>) -> (u64, u64) {
    let mut methods = 0;
    let mut fields = 0;
    let mut cursor = body.walk();
    for member in body.children(&mut cursor) {
        match member.kind() {
            "function_declaration" | "protocol_function_declaration" | "subscript_declaration" => {
                methods += 1;
            }
            "property_declaration" | "protocol_property_declaration" => fields += 1,
            _ => {}
        }
    }
    (methods, fields)
}

fn type_entity(node: Node<'_>, source: &[u8]) -> Entity {
    let kind = match node.kind() {
        "protocol_declaration" => TypeKind::Interface,
        _ => match declaration_kind(node, source) {
            "struct" => TypeKind::Struct,
            "enum" => TypeKind::Enum,
            "extension" => TypeKind::Extension,
            _ => TypeKind::Class,
        },
    };
    let (methods, fields) = node
        .child_by_field_name("body")
        .map_or((0, 0), count_members);
    Entity::Type {
        kind,
        name: type_name(node, source).unwrap_or_default(),
        methods,
        fields,
    }
}

/// An `if` or `guard`. The grammar nests an `else if` in the `if` before it,
/// right after its `else`; a plain `else` costs one more.
fn if_effects<'t>(node: Node<'t>, at: &Context<'_, 't>) -> Effects {
    let mut cursor = node.walk();
    let mut after_else = false;
    let mut has_else = false;
    let mut else_if = false;
    for child in node.children(&mut cursor) {
        match child.kind() {
            "else" => {
                has_else = true;
                after_else = true;
            }
            "if_statement" if after_else => else_if = true,
            _ => {}
        }
    }
    let plain_else = u32::from(has_else && !else_if);
    let headers: &[&str] = &["condition"];
    if at.previous_named.is_some_and(|s| s.kind() == "else") {
        Effects {
            cyclomatic: 1,
            cognitive: 1 + plain_else,
            headers,
            continues_chain: true,
            ..Effects::default()
        }
    } else {
        let mut effects = structural(1, headers);
        effects.cognitive = plain_else;
        effects
    }
}

fn boolean_operator<'t>(node: Node<'t>, at: &Context<'_, 't>) -> Effects {
    let continues_run =
        parent_skipping_parentheses(node, at).is_some_and(|p| p.kind() == node.kind());
    Effects {
        cyclomatic: 1,
        cognitive: u32::from(!continues_run),
        ..Effects::default()
    }
}

/// Whether a call reaches the function `name` again: a plain call or one
/// through `self`.
fn calls_itself(call: Node<'_>, name: &str, source: &[u8]) -> bool {
    let Some(callee) = call.named_child(0) else {
        return false;
    };
    match callee.kind() {
        "simple_identifier" => text(callee, source) == name,
        "navigation_expression" => {
            callee
                .child_by_field_name("target")
                .is_some_and(|t| t.kind() == "self_expression")
                && callee
                    .child_by_field_name("suffix")
                    .is_some_and(|s| text_of_field(s, "suffix", source) == name)
        }
        _ => false,
    }
}

fn switch_entry_is_default(entry: Node<'_>) -> bool {
    entry
        .child(0)
        .is_some_and(|first| first.kind() == "default_keyword")
}

impl Syntax for Swift {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_swift::LANGUAGE.into()
    }

    fn entity<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Option<Entity> {
        Some(match node.kind() {
            "function_declaration" | "protocol_function_declaration" => function(node, source, at),
            "init_declaration" => {
                let name = "init".to_string();
                Entity::Function {
                    kind: FunctionKind::Constructor,
                    signature: format!("{name}{}", labels(node, source)),
                    name,
                    parameters: parameter_count(node),
                }
            }
            "deinit_declaration" => Entity::Function {
                kind: FunctionKind::Method,
                name: "deinit".to_string(),
                signature: "deinit".to_string(),
                parameters: 0,
            },
            "computed_property" if is_shorthand_getter(node) => accessor(owner_name(at, source)),
            "computed_getter" => accessor(owner_name(at, source)),
            "computed_setter" => accessor(format!("{}=", owner_name(at, source))),
            "computed_modify" => accessor(format!("{}.modify", owner_name(at, source))),
            "willset_clause" => accessor(format!("{}.willSet", owner_name(at, source))),
            "didset_clause" => accessor(format!("{}.didSet", owner_name(at, source))),
            "lambda_literal" if !at.in_function => Entity::Function {
                kind: FunctionKind::Function,
                name: "<anonymous>".to_string(),
                signature: "<anonymous>".to_string(),
                parameters: closure_parameters(node),
            },
            "class_declaration" | "protocol_declaration" => type_entity(node, source),
            _ => return None,
        })
    }

    fn effects<'t>(&self, node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Effects {
        match node.kind() {
            "if_statement" => if_effects(node, at),
            "guard_statement" => structural(1, &["condition"]),
            "for_statement" => structural(1, &["collection"]),
            "while_statement" | "repeat_while_statement" => structural(1, &["condition"]),
            "switch_statement" => structural(0, &["expr"]),
            "switch_entry" => Effects {
                cyclomatic: u32::from(!switch_entry_is_default(node)),
                ..Effects::default()
            },
            "do_statement" => Effects {
                deepens: true,
                ..Effects::default()
            },
            "catch_block" => common::catch(),
            "ternary_expression" => common::ternary(),
            "nil_coalescing_expression" => Effects {
                cyclomatic: 1,
                ..Effects::default()
            },
            "lambda_literal" => Effects {
                nests: true,
                ..Effects::default()
            },
            "conjunction_expression" | "disjunction_expression" => boolean_operator(node, at),
            "call_expression" => Effects {
                cognitive: u32::from(at.function.is_some_and(|f| calls_itself(node, f, source))),
                ..Effects::default()
            },
            _ => Effects::default(),
        }
    }

    fn token(&self, node: Node<'_>) -> Token {
        let kind = node.kind();
        if kind == "bang" {
            return Token::Operator;
        }
        leaf_token(
            node,
            &[
                "line_string_literal",
                "multi_line_string_literal",
                "raw_string_literal",
            ],
            &[";", ",", ")", "]", "}"],
        )
    }
}
