//! JavaScript, JSX, TypeScript and TSX: node classification for the shared
//! measuring walk, on `tree-sitter-javascript` and `tree-sitter-typescript`.
//!
//! The four languages share one classifier; [`Dialect`] only picks the
//! grammar (`tree-sitter-javascript` parses JSX, so `.js` and `.jsx` use the
//! same one). Counts raw numbers only; see `measure.rs` for the definitions
//! every language shares. What is specific to JS and TS:
//!
//! - Functions are function declarations (generators included), methods,
//!   constructors, `get` and `set` methods (kind `accessor`), and function
//!   expressions or arrow functions that have a name. A function has a name
//!   when it is a declaration, a function expression with its own name, or the
//!   value of a variable, an assignment (`exports.handler = ...`), an object
//!   property or a class field. React function components in their usual forms
//!   (`function App() {}`, `const App = () => ...`) are therefore functions of
//!   their own. A function bound to a class field (`handle = () => ...`) is a
//!   method. A named function inside another function is also a function of
//!   its own, like a local function in C#: a handler declared in a component
//!   is not added to the component.
//! - Anonymous function expressions and arrow functions follow Java's lambda
//!   policy: they are not functions. Their bodies count toward the function
//!   around them and each adds one cognitive nesting level, so the callback of
//!   `useEffect(() => ...)` or `items.map(x => ...)` counts toward its
//!   component. The one exception is an anonymous function with no function
//!   around it (a route callback or an IIFE at module level, or the argument
//!   of `React.memo(...)` there): it would otherwise go unmeasured, so it is
//!   a function named `<anonymous>`.
//! - TypeScript signatures without a body (overloads, `declare function`,
//!   abstract and interface methods) are not functions. Abstract and interface
//!   method signatures still count in the type's method count.
//! - Types are classes (abstract ones, and class expressions with a name),
//!   interfaces and enums. A class expression with no name gets no record and
//!   its methods are functions of their own. A type alias is not a type.
//!   A type's method count is its methods (the constructor excluded), the
//!   class fields whose value is a function, abstract signatures and interface
//!   method signatures. Its field count is its other class fields and
//!   interface property signatures, plus the constructor parameters that carry
//!   an accessibility or `readonly` modifier. Enum members are not counted as
//!   fields.
//! - Cyclomatic adds one for `if`, each loop, each `catch`, each `case`
//!   (not `default`), each `?:` and each `&&` or `||`. `??` and `?.` add
//!   nothing.
//! - Recursion is a call to the enclosing function's own name or to
//!   `this.name`, matched by name.
//! - A labeled `break` or `continue` adds 1 to cognitive.
//! - Nesting depth counts `if` (not `else if`), loops, `switch` and `try`.
//!   Callbacks and ternaries do not add depth.
//! - Code outside any function that is not an anonymous function (top-level
//!   statements, class field initializers that are not functions) is not
//!   measured.

use tree_sitter::Node;

use super::common::{self, boolean_operator, is, leaf_token, structural, text, text_of_field};
use super::measure::{Effects, Entity, Syntax, Token};
use crate::report::{FunctionKind, TypeKind};

pub(super) enum Dialect {
    JavaScript,
    TypeScript,
    Tsx,
}

pub(super) struct Ecma(pub Dialect);

/// Nodes that are a function body of their own when named.
const FUNCTION_VALUES: &[&str] = &[
    "arrow_function",
    "function_expression",
    "generator_function",
];

/// Nodes a function value can be wrapped in without changing what it names.
const TRANSPARENT: &[&str] = &[
    "parenthesized_expression",
    "as_expression",
    "satisfies_expression",
    "non_null_expression",
];

/// Ancestors that make an anonymous function a callback.
const FUNCTION_LIKE: &[&str] = &[
    "function_declaration",
    "generator_function_declaration",
    "method_definition",
    "arrow_function",
    "function_expression",
    "generator_function",
];

fn parameter_count(node: Node<'_>) -> u64 {
    if node.child_by_field_name("parameter").is_some() {
        return 1;
    }
    let Some(list) = node.child_by_field_name("parameters") else {
        return 0;
    };
    let mut cursor = list.walk();
    list.named_children(&mut cursor)
        .filter(|p| {
            p.kind() != "comment"
                && p.child_by_field_name("pattern")
                    .is_none_or(|pattern| pattern.kind() != "this")
        })
        .count() as u64
}

fn function(node: Node<'_>, kind: FunctionKind, name: &str, signature: String) -> Entity {
    Entity::Function {
        kind,
        name: name.to_string(),
        signature,
        parameters: parameter_count(node),
    }
}

fn unquoted(s: &str) -> &str {
    s.trim_matches(|c| c == '"' || c == '\'')
}

/// The name a function value is bound to, if its parent gives it one, and
/// what the function is: a method when the binding is a class field.
fn bound_name<'a>(node: Node<'_>, source: &'a [u8]) -> Option<(&'a str, FunctionKind)> {
    let mut child = node;
    let mut parent = node.parent()?;
    while TRANSPARENT.contains(&parent.kind()) {
        child = parent;
        parent = parent.parent()?;
    }
    let value = |field: &str| is(child, parent.child_by_field_name(field));
    let function = |name| (name, FunctionKind::Function);
    let method = |name| (name, FunctionKind::Method);
    match parent.kind() {
        "variable_declarator" if value("value") => {
            let name = parent.child_by_field_name("name")?;
            (name.kind() == "identifier").then(|| function(text(name, source)))
        }
        "assignment_expression" if value("right") => {
            let left = parent.child_by_field_name("left")?;
            match left.kind() {
                "identifier" => Some(function(text(left, source))),
                "member_expression" => Some(function(text_of_field(left, "property", source))),
                _ => None,
            }
        }
        "pair" if value("value") => Some(function(unquoted(text_of_field(parent, "key", source)))),
        "field_definition" if value("value") => {
            Some(method(text_of_field(parent, "property", source)))
        }
        "public_field_definition" if value("value") => {
            Some(method(text_of_field(parent, "name", source)))
        }
        "export_statement" if value("value") => Some(function("default")),
        _ => None,
    }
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

fn is_function_value(node: Node<'_>) -> bool {
    node.child_by_field_name("value")
        .is_some_and(|v| FUNCTION_VALUES.contains(&v.kind()))
}

fn method(node: Node<'_>, source: &[u8]) -> Entity {
    let name = text_of_field(node, "name", source);
    let mut cursor = node.walk();
    let accessor = node
        .children(&mut cursor)
        .map(|c| c.kind())
        .find(|k| *k == "get" || *k == "set");
    match accessor {
        Some(which) => function(
            node,
            FunctionKind::Accessor,
            name,
            format!("{name}.{which}"),
        ),
        None => {
            let in_class = node.parent().is_some_and(|p| p.kind() == "class_body");
            let kind = if in_class && name == "constructor" {
                FunctionKind::Constructor
            } else {
                FunctionKind::Method
            };
            function(node, kind, name, name.to_string())
        }
    }
}

fn type_entity(node: Node<'_>, source: &[u8], kind: TypeKind) -> Entity {
    let name = text_of_field(node, "name", source);
    if name.is_empty() {
        return Entity::Anonymous;
    }
    let (mut methods, mut fields) = (0, 0);
    if let Some(body) = node.child_by_field_name("body") {
        let mut cursor = body.walk();
        for member in body.children(&mut cursor) {
            match member.kind() {
                "method_definition" => {
                    methods += u64::from(text_of_field(member, "name", source) != "constructor");
                }
                "abstract_method_signature" => methods += 1,
                "method_signature" if kind == TypeKind::Interface => methods += 1,
                "field_definition" | "public_field_definition" => {
                    if is_function_value(member) {
                        methods += 1;
                    } else {
                        fields += 1;
                    }
                }
                "property_signature" => fields += 1,
                _ => {}
            }
            if member.kind() == "method_definition"
                && text_of_field(member, "name", source) == "constructor"
            {
                fields += parameter_properties(member);
            }
        }
    }
    Entity::Type {
        kind,
        name: name.to_string(),
        methods,
        fields,
    }
}

/// Constructor parameters with an accessibility or `readonly` modifier, which
/// TypeScript declares as class fields.
fn parameter_properties(constructor: Node<'_>) -> u64 {
    let Some(parameters) = constructor.child_by_field_name("parameters") else {
        return 0;
    };
    let mut cursor = parameters.walk();
    parameters
        .children(&mut cursor)
        .filter(|p| {
            (0..p.child_count())
                .filter_map(|i| p.child(i))
                .any(|c| matches!(c.kind(), "accessibility_modifier" | "readonly"))
        })
        .count() as u64
}

/// The name a call goes through when it has no receiver or `this`.
fn own_call_name<'a>(call: Node<'_>, source: &'a [u8]) -> Option<&'a str> {
    let function = call.child_by_field_name("function")?;
    match function.kind() {
        "identifier" => Some(text(function, source)),
        "member_expression" if function.child_by_field_name("object")?.kind() == "this" => {
            Some(text_of_field(function, "property", source))
        }
        _ => None,
    }
}

impl Syntax for Ecma {
    fn grammar(&self) -> tree_sitter::Language {
        match self.0 {
            Dialect::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Dialect::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Dialect::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        }
    }

    fn entity(&self, node: Node<'_>, source: &[u8]) -> Option<Entity> {
        Some(match node.kind() {
            "function_declaration" | "generator_function_declaration" => {
                let name = match text_of_field(node, "name", source) {
                    "" => "default",
                    name => name,
                };
                function(node, FunctionKind::Function, name, name.to_string())
            }
            "method_definition" => method(node, source),
            kind if FUNCTION_VALUES.contains(&kind) => {
                let own = text_of_field(node, "name", source);
                let name = if own.is_empty() {
                    bound_name(node, source)
                } else {
                    Some((own, FunctionKind::Function))
                };
                match name {
                    Some((name, kind)) => function(node, kind, name, name.to_string()),
                    None if inside_a_function(node) => return None,
                    None => function(
                        node,
                        FunctionKind::Function,
                        "<anonymous>",
                        "<anonymous>".to_string(),
                    ),
                }
            }
            "class_declaration" | "abstract_class_declaration" => {
                type_entity(node, source, TypeKind::Class)
            }
            "class" if node.is_named() => type_entity(node, source, TypeKind::Class),
            "interface_declaration" => type_entity(node, source, TypeKind::Interface),
            "enum_declaration" => type_entity(node, source, TypeKind::Enum),
            _ => return None,
        })
    }

    fn effects(&self, node: Node<'_>, source: &[u8], function: Option<&str>) -> Effects {
        match node.kind() {
            "if_statement" => {
                let alternative = node
                    .child_by_field_name("alternative")
                    .and_then(|a| a.named_child(0));
                let final_else = alternative.is_some_and(|a| a.kind() != "if_statement");
                let else_if = node.parent().is_some_and(|p| p.kind() == "else_clause");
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
            "for_statement" => structural(1, &["initializer", "condition", "increment"]),
            "for_in_statement" => structural(1, &["right"]),
            "while_statement" | "do_statement" => structural(1, &["condition"]),
            "switch_statement" => structural(0, &["value"]),
            "switch_case" => Effects {
                cyclomatic: 1,
                ..Effects::default()
            },
            "catch_clause" => common::catch(),
            "try_statement" => Effects {
                deepens: true,
                ..Effects::default()
            },
            "ternary_expression" => common::ternary(),
            kind if FUNCTION_VALUES.contains(&kind) => Effects {
                nests: true,
                ..Effects::default()
            },
            "binary_expression" => boolean_operator(node, source),
            "break_statement" | "continue_statement" => Effects {
                cognitive: u32::from(node.child_by_field_name("label").is_some()),
                ..Effects::default()
            },
            "call_expression" => Effects {
                cognitive: u32::from(
                    function.is_some_and(|f| own_call_name(node, source) == Some(f)),
                ),
                ..Effects::default()
            },
            _ => Effects::default(),
        }
    }

    fn token(&self, node: Node<'_>) -> Token {
        leaf_token(node, &["string", "regex"], &[";", ",", ")", "]", "}", "`"])
    }
}
