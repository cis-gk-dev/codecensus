//! Dart: node classification for the shared measuring walk, on
//! `tree-sitter-dart`. Counts raw numbers only; see `measure.rs` for the
//! definitions every language shares. What is specific to Dart (and so to
//! Flutter code, which is Dart):
//!
//! - Functions are every declared callable: top-level functions and
//!   top-level getters and setters, local functions, methods, getters,
//!   setters, operators and constructors (default, named, `const`, `factory`
//!   and redirecting). A callable with no body (an abstract or `external`
//!   member, a `const Widget({super.key});` constructor) is still a function,
//!   as an abstract PHP method is. Kinds: a getter or setter is an `accessor`;
//!   a constructor of any form is a `constructor`; a member function or
//!   operator is a `method`; a top-level or local function is a `function`.
//! - Names are unique within the file. A method keeps its plain name, a
//!   getter is its name, a setter is its name followed by `=` (as Dart
//!   writes it), an operator is `operator` and its symbol (`operator==`,
//!   `operator[]=`), the unnamed constructor is `new` and a named or factory
//!   constructor is its name after the dot (`Foo.new`, `Foo.fromJson`). Dart
//!   has no overloads, so a repeated name (a conditional-import stub) is
//!   numbered `#2`.
//! - A closure (`(x) => ...`, `() { ... }`) inside a function is not a
//!   function, as with Java lambdas: its body counts toward the function
//!   around it and adds one cognitive nesting level. This is what makes a
//!   Flutter `build` method with a deep widget tree and `onPressed` handlers
//!   score high on cognitive complexity. A closure with no function around
//!   it (a top-level or field initializer) is a function named
//!   `<anonymous>`. A local named function is a function of its own and is
//!   not added to the one around it.
//! - Code outside any function (field and top-level variable initializers
//!   that are not closures) is not measured.
//! - Types are classes (abstract, sealed, base, final, interface and mixin
//!   classes, and class aliases such as `class A = B with C;`), mixins,
//!   enums, extensions (kind `extension`, named `<extension>` when unnamed)
//!   and extension types (kind `class`). A type's method count is its
//!   methods, getters, setters and operators, abstract ones included and
//!   constructors excluded. Its field count is its declared variables
//!   (`int a, b;` is two, `static const c = 1;` is one) plus the one
//!   representation field of an extension type. Enum values and
//!   initializing formals (`this.x`) are not counted as fields.
//! - Cyclomatic adds one for `if` and `else if`, each loop (`for`,
//!   `for-in`, `await for`, `while`, `do`), each `catch` or `on` handler,
//!   each `case` of a `switch` statement and each arm of a `switch`
//!   expression (`default` and the `_` arm excluded), each `?:`, each `&&`
//!   and `||`, and each collection `if` and `for` element. `??`, `??=`, `?.`
//!   and `when` guards add nothing.
//! - Cognitive follows the shared rules, plus 1 for a labeled `break` or
//!   `continue`. A `switch` counts once however many cases it has. A run of
//!   the same boolean operator counts once. The body of a collection `if`
//!   or `for` element nests as the body of a statement does.
//! - Recursion is a call to the enclosing function's own name, written
//!   plainly or through `this`.
//! - Nesting depth counts `if`, loops, `switch` (statement and expression),
//!   `try` and collection `if` and `for`. `else if` adds no depth, a handler
//!   body sits at the depth of its `try` body, and closures and ternaries do
//!   not add depth.

use tree_sitter::Node;

use super::common::{self, count_kinds, is, leaf_token, structural, text, text_of_field};
use super::measure::{Effects, Entity, Syntax, Token};
use crate::report::{FunctionKind, TypeKind};

pub(super) struct Dart;

/// Signatures that make a declaration a callable.
const SIGNATURES: &[&str] = &[
    "function_signature",
    "getter_signature",
    "setter_signature",
    "operator_signature",
    "constructor_signature",
    "constant_constructor_signature",
    "factory_constructor_signature",
    "redirecting_factory_constructor_signature",
];

/// Declarations that carry a signature, and so may be functions.
const CALLABLES: &[&str] = &[
    "function_declaration",
    "getter_declaration",
    "setter_declaration",
    "local_function_declaration",
    "method_declaration",
    "declaration",
];

/// The signature a callable declaration holds: directly, or inside the
/// `method_signature` of a method.
fn signature(node: Node<'_>) -> Option<Node<'_>> {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if SIGNATURES.contains(&child.kind()) {
            return Some(child);
        }
        if child.kind() == "method_signature" {
            return signature(child);
        }
    }
    None
}

/// A function declaration, or a member `declaration` that holds a signature
/// (and not a variable).
fn is_callable(node: Node<'_>) -> bool {
    CALLABLES.contains(&node.kind()) && signature(node).is_some()
}

/// `node` is, or sits inside, a function whose body it contributes to.
fn inside_a_function(node: Node<'_>) -> bool {
    let mut ancestor = node.parent();
    while let Some(a) = ancestor {
        if is_callable(a) || a.kind() == "function_expression" {
            return true;
        }
        ancestor = a.parent();
    }
    false
}

fn parameter_count(signature: Node<'_>) -> u64 {
    let Some(list) = signature.child_by_field_name("parameters") else {
        return 0;
    };
    let mut cursor = list.walk();
    list.children(&mut cursor)
        .map(|child| match child.kind() {
            "formal_parameter" => 1,
            "optional_formal_parameters" => count_kinds(child, &["formal_parameter"]),
            _ => 0,
        })
        .sum()
}

/// The last `name` field of a signature: `named` of `Foo.named`.
fn last_name<'a>(signature: Node<'_>, source: &'a [u8]) -> Option<&'a str> {
    let mut cursor = signature.walk();
    let last = signature
        .children_by_field_name("name", &mut cursor)
        .last()?;
    Some(text(last, source))
}

/// The symbol of an operator signature: `==` of `bool operator ==(Object o)`.
fn operator_symbol(signature: Node<'_>, source: &[u8]) -> String {
    let full = text(signature, source);
    let after = full.split_once("operator").map_or("", |(_, rest)| rest);
    let symbol = after.split('(').next().unwrap_or("");
    symbol.chars().filter(|c| !c.is_whitespace()).collect()
}

fn function(node: Node<'_>, source: &[u8]) -> Entity {
    let sig = signature(node).expect("callables hold a signature");
    let member = matches!(node.kind(), "method_declaration" | "declaration");
    let (kind, name) = match sig.kind() {
        "getter_signature" => (
            FunctionKind::Accessor,
            text_of_field(sig, "name", source).to_string(),
        ),
        "setter_signature" => (
            FunctionKind::Accessor,
            format!("{}=", text_of_field(sig, "name", source)),
        ),
        "operator_signature" => (
            FunctionKind::Method,
            format!("operator{}", operator_symbol(sig, source)),
        ),
        "function_signature" => (
            if member {
                FunctionKind::Method
            } else {
                FunctionKind::Function
            },
            text_of_field(sig, "name", source).to_string(),
        ),
        _ => {
            let mut cursor = sig.walk();
            let named = sig.children_by_field_name("name", &mut cursor).count() > 1;
            let name = if named {
                last_name(sig, source).unwrap_or("new")
            } else {
                "new"
            };
            (FunctionKind::Constructor, name.to_string())
        }
    };
    Entity::Function {
        kind,
        name: name.clone(),
        signature: name,
        parameters: parameter_count(sig),
    }
}

/// The members of a type body: the `declaration` or `method_declaration`
/// inside each `member_declaration`.
fn members<'t>(body: Node<'t>) -> impl Iterator<Item = Node<'t>> {
    let mut cursor = body.walk();
    let wrappers: Vec<Node<'t>> = body
        .children(&mut cursor)
        .filter(|c| c.kind() == "member_declaration")
        .collect();
    wrappers.into_iter().filter_map(|m| m.named_child(0))
}

/// `(methods, fields)` declared by the members of a body.
fn count_members(body: Node<'_>) -> (u64, u64) {
    let (mut methods, mut fields) = (0, 0);
    for member in members(body) {
        if let Some(sig) = signature(member) {
            if !sig.kind().contains("constructor") {
                methods += 1;
            }
            continue;
        }
        let mut cursor = member.walk();
        for part in member.children(&mut cursor) {
            match part.kind() {
                "initialized_identifier_list" => {
                    fields += count_kinds(part, &["initialized_identifier"]);
                }
                "static_final_declaration_list" => {
                    fields += count_kinds(part, &["static_final_declaration"]);
                }
                _ => {}
            }
        }
    }
    (methods, fields)
}

/// The name the metrics and the graph give a type declaration, or `None` for
/// a node that declares none. An unnamed extension is `<extension>`.
pub(in crate::extractors) fn type_name(node: Node<'_>, source: &[u8]) -> Option<String> {
    let named =
        |n: Option<Node<'_>>, fallback: &str| n.map_or(fallback, |n| text(n, source)).to_string();
    Some(match node.kind() {
        "extension_declaration" => named(node.child_by_field_name("name"), "<extension>"),
        "class_declaration" if node.child_by_field_name("name").is_none() => {
            // `class A = B with C;` names the class in its first child.
            let mut cursor = node.walk();
            let alias = node
                .children(&mut cursor)
                .find(|c| c.kind() == "mixin_application_class");
            named(alias.and_then(|a| a.named_child(0)), "<class>")
        }
        "class_declaration"
        | "mixin_declaration"
        | "enum_declaration"
        | "extension_type_declaration" => named(node.child_by_field_name("name"), "<type>"),
        _ => return None,
    })
}

fn type_entity(node: Node<'_>, source: &[u8], kind: TypeKind) -> Entity {
    let body = node.child_by_field_name("body");
    let (methods, fields) = body.map_or((0, 0), count_members);
    let representation = u64::from(node.kind() == "extension_type_declaration");
    Entity::Type {
        kind,
        name: type_name(node, source).unwrap_or_default(),
        methods,
        fields: fields + representation,
    }
}

/// The `if` in `else if`: it is the `alternative` of an `if` of the same kind.
fn is_else_if(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|p| p.kind() == node.kind() && is(node, p.child_by_field_name("alternative")))
}

fn if_effects(node: Node<'_>) -> Effects {
    // `else` with no `if` after it costs one more.
    let plain_else = node
        .child_by_field_name("alternative")
        .is_some_and(|a| a.kind() != node.kind());
    let headers: &[&str] = &["condition", "guard"];
    if is_else_if(node) {
        Effects {
            cyclomatic: 1,
            cognitive: 1 + u32::from(plain_else),
            headers,
            continues_chain: true,
            ..Effects::default()
        }
    } else {
        let mut effects = structural(1, headers);
        effects.cognitive = u32::from(plain_else);
        effects
    }
}

/// A boolean operator: one cyclomatic point, and one cognitive point per run
/// of the same operator.
fn boolean_operator(node: Node<'_>) -> Effects {
    let mut parent = node.parent();
    while let Some(p) = parent.filter(|p| p.kind() == "parenthesized_expression") {
        parent = p.parent();
    }
    let continues_run = parent.is_some_and(|p| p.kind() == node.kind());
    Effects {
        cyclomatic: 1,
        cognitive: u32::from(!continues_run),
        ..Effects::default()
    }
}

/// A `catch` or `on` handler body. The grammar lays a `try` out flat, so the
/// handler is the block that follows its `on` type or its `catch` clause.
fn is_handler_body(block: Node<'_>) -> bool {
    block.parent().is_some_and(|p| p.kind() == "try_statement")
        && block
            .prev_named_sibling()
            .is_some_and(|s| matches!(s.kind(), "type" | "catch_clause"))
}

/// The arm that matches everything: `_ => ...`.
fn is_wildcard_arm(arm: Node<'_>, source: &[u8]) -> bool {
    arm.named_child(0)
        .is_some_and(|pattern| text(pattern, source) == "_")
}

/// Whether a call reaches the function `name` again: a plain call or one
/// through `this`.
fn calls_itself(call: Node<'_>, name: &str, source: &[u8]) -> bool {
    let Some(callee) = call.child_by_field_name("function") else {
        return false;
    };
    match callee.kind() {
        "identifier" => text(callee, source) == name,
        "member_expression" => {
            callee
                .child_by_field_name("object")
                .is_none_or(|object| text(object, source) == "this")
                && text_of_field(callee, "property", source) == name
        }
        _ => false,
    }
}

impl Syntax for Dart {
    fn grammar(&self) -> tree_sitter::Language {
        tree_sitter_dart::LANGUAGE.into()
    }

    fn entity(&self, node: Node<'_>, source: &[u8]) -> Option<Entity> {
        Some(match node.kind() {
            _ if is_callable(node) => function(node, source),
            "function_expression" if !inside_a_function(node) => Entity::Function {
                kind: FunctionKind::Function,
                name: "<anonymous>".to_string(),
                signature: "<anonymous>".to_string(),
                parameters: parameter_count(node),
            },
            "class_declaration" => type_entity(node, source, TypeKind::Class),
            "mixin_declaration" => type_entity(node, source, TypeKind::Mixin),
            "enum_declaration" => type_entity(node, source, TypeKind::Enum),
            "extension_declaration" => type_entity(node, source, TypeKind::Extension),
            "extension_type_declaration" => type_entity(node, source, TypeKind::Class),
            _ => return None,
        })
    }

    fn effects(&self, node: Node<'_>, source: &[u8], function: Option<&str>) -> Effects {
        match node.kind() {
            "if_statement" | "if_element" => if_effects(node),
            "for_statement" | "for_element" => {
                structural(1, &["init", "condition", "update", "value"])
            }
            "while_statement" | "do_statement" => structural(1, &["condition"]),
            "switch_statement" | "switch_expression" => structural(0, &["condition"]),
            "switch_statement_case" => Effects {
                cyclomatic: 1,
                ..Effects::default()
            },
            "switch_expression_case" => Effects {
                cyclomatic: u32::from(!is_wildcard_arm(node, source)),
                ..Effects::default()
            },
            "try_statement" => Effects {
                deepens: true,
                ..Effects::default()
            },
            "block" if is_handler_body(node) => common::catch(),
            "conditional_expression" => common::ternary(),
            "function_expression" => Effects {
                nests: true,
                ..Effects::default()
            },
            "logical_and_expression" | "logical_or_expression" => boolean_operator(node),
            "break_statement" | "continue_statement" => Effects {
                cognitive: u32::from(node.named_child(0).is_some()),
                ..Effects::default()
            },
            "call_expression" => Effects {
                cognitive: u32::from(function.is_some_and(|f| calls_itself(node, f, source))),
                ..Effects::default()
            },
            _ => Effects::default(),
        }
    }

    fn token(&self, node: Node<'_>) -> Token {
        // A comment's leaves are a `*comment` kind or its `//` / `///`
        // marker, neither of which is a Dart operator, so the leaf alone
        // decides. Asking for the parent would cost the node's depth for every
        // leaf, quadratic on a long `+` chain.
        let kind = node.kind();
        if kind.ends_with("comment") || kind == "//" || kind == "///" {
            return Token::None;
        }
        leaf_token(node, &["string_literal"], &[";", ",", ")", "]", "}"])
    }
}
