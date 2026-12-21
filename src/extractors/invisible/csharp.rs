//! C#: embedded SQL, Dapper, EF raw SQL and ADO.NET commands, reflection,
//! `dynamic` and container registrations.
//!
//! Source is read with `tree-sitter-c-sharp`. A call is matched on its member
//! name with no type information, so the names that are common elsewhere are
//! gated: Dapper's `Query` and `Execute` count only in a file that imports
//! `Dapper`, and `Invoke` only in a file that shows reflection (a
//! `System.Reflection` import, or a type or member lookup). `dynamic` counts
//! where a type goes: a declaration, a parameter, a return, a cast.

use tree_sitter::Node;

use super::literal::looks_like_sql_node;
use super::Counts;
use crate::extract::{Failure, FileInput};
use crate::extractors::parse::syntax_tree;
use crate::report::{CodeLanguage, DynamicKind, InvisibleLogic, QueryApi, WiringKind};

const LANGUAGE: CodeLanguage = CodeLanguage::Csharp;

#[derive(Default)]
struct State {
    dapper_import: bool,
    reflection_import: bool,
    lookups: u64,
    dapper_calls: u64,
    invokes: u64,
}

pub(super) fn read(
    file: &FileInput,
    text: &str,
    out: &mut InvisibleLogic,
) -> Result<bool, Failure> {
    let grammar = tree_sitter_c_sharp::LANGUAGE.into();
    let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
    let mut state = State::default();
    walk(tree.root_node(), text.as_bytes(), &mut state, out);
    if state.dapper_import {
        out.query_api(LANGUAGE, QueryApi::Dapper, state.dapper_calls);
    }
    if state.reflection_import || state.lookups > 0 {
        out.dynamic(LANGUAGE, DynamicKind::MemberInvoke, state.invokes);
    }
    Ok(tree.root_node().has_error())
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// `parent` is carried on the stack because `Node::parent` costs the node's depth.
fn walk(root: Node<'_>, source: &[u8], state: &mut State, out: &mut InvisibleLogic) {
    let mut stack = vec![(root, None)];
    while let Some((node, parent)) = stack.pop() {
        let descend = match node.kind() {
            "string_literal" | "verbatim_string_literal" | "raw_string_literal" => {
                if looks_like_sql_node(node, source) {
                    out.literal(LANGUAGE);
                }
                false
            }
            "interpolated_string_expression" => {
                if looks_like_sql_node(node, source) {
                    out.literal(LANGUAGE);
                }
                // The holes can hold calls; the text is not read again.
                true
            }
            "using_directive" => {
                let name = text(node, source);
                if name.contains("Dapper") {
                    state.dapper_import = true;
                }
                if name.contains("System.Reflection") {
                    state.reflection_import = true;
                }
                false
            }
            "invocation_expression" => {
                invocation(node, source, state, out);
                true
            }
            "object_creation_expression" => {
                if let Some(ty) = node.child_by_field_name("type") {
                    if is_command_type(text(ty, source)) {
                        out.query_api(LANGUAGE, QueryApi::AdoNetCommand, 1);
                    }
                }
                true
            }
            "identifier" if text(node, source) == "dynamic" && is_type_position(node, parent) => {
                out.dynamic(LANGUAGE, DynamicKind::DynamicTyping, 1);
                true
            }
            _ => true,
        };
        if descend {
            let mut cursor = node.walk();
            let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev().map(|child| (child, Some(node))));
        }
    }
}

fn is_type_position(node: Node<'_>, parent: Option<Node<'_>>) -> bool {
    let Some(parent) = parent else {
        return false;
    };
    ["type", "returns"].iter().any(|field| {
        parent
            .child_by_field_name(field)
            .is_some_and(|t| t.id() == node.id())
    })
}

fn is_command_type(name: &str) -> bool {
    matches!(
        name.rsplit('.').next().unwrap_or(name),
        "SqlCommand"
            | "OleDbCommand"
            | "OdbcCommand"
            | "OracleCommand"
            | "NpgsqlCommand"
            | "MySqlCommand"
            | "SqliteCommand"
    )
}

/// The member name and the text before it (`Activator`, `Type`) of a call.
fn callee<'a>(node: Node<'_>, source: &'a [u8]) -> Option<(&'a str, &'a str)> {
    let function = node.child_by_field_name("function")?;
    let name_node = match function.kind() {
        "member_access_expression" => function.child_by_field_name("name")?,
        _ => function,
    };
    let name = text(name_node, source);
    let name = name.split('<').next().unwrap_or(name).trim();
    let owner = if function.kind() == "member_access_expression" {
        function
            .child_by_field_name("expression")
            .map_or("", |e| text(e, source))
    } else {
        ""
    };
    Some((owner.rsplit('.').next().unwrap_or(owner).trim(), name))
}

fn first_argument(node: Node<'_>) -> Option<Node<'_>> {
    let arguments = node.child_by_field_name("arguments")?;
    let argument = arguments.named_child(0)?;
    Some(argument.named_child(0).unwrap_or(argument))
}

fn has_arguments(node: Node<'_>) -> bool {
    node.child_by_field_name("arguments")
        .is_some_and(|a| a.named_child_count() > 0)
}

/// A `GetProperty` call that sits on a `Type`: `System.Reflection` is
/// imported, the receiver is `typeof(..)` or `.GetType()`, or the call passes
/// `BindingFlags`.
fn shows_reflection(node: Node<'_>, source: &[u8], state: &State) -> bool {
    let receiver = node
        .child_by_field_name("function")
        .and_then(|f| f.child_by_field_name("expression"))
        .map_or("", |e| text(e, source));
    state.reflection_import
        || receiver.contains("typeof(")
        || receiver.ends_with("GetType()")
        || text(node, source).contains("BindingFlags")
}

fn invocation(node: Node<'_>, source: &[u8], state: &mut State, out: &mut InvisibleLogic) {
    let Some((owner, name)) = callee(node, source) else {
        return;
    };
    match (owner, name) {
        ("Activator", "CreateInstance" | "CreateInstanceFrom") => {
            out.dynamic(LANGUAGE, DynamicKind::Instantiate, 1);
        }
        // `asm.GetType("X")` on any receiver; `obj.GetType()` has no argument.
        (_, "GetType") if has_arguments(node) => {
            state.lookups += 1;
            out.dynamic(LANGUAGE, DynamicKind::ClassLookup, 1);
            if first_argument(node).is_some_and(|a| a.kind() != "string_literal") {
                out.dynamic(LANGUAGE, DynamicKind::StringBuiltClassName, 1);
            }
        }
        ("Assembly", "Load" | "LoadFrom" | "LoadFile" | "LoadWithPartialName") => {
            out.dynamic(LANGUAGE, DynamicKind::ModuleLoad, 1);
        }
        // `JsonElement.GetProperty("x")` reads JSON, not types: it needs
        // reflection evidence beside it.
        (_, "GetProperty") if !shows_reflection(node, source, state) => {}
        (
            _,
            "GetMethod" | "GetProperty" | "GetField" | "GetConstructor" | "GetMethods"
            | "GetProperties" | "GetFields",
        ) if has_arguments(node) || name.ends_with('s') => {
            state.lookups += 1;
            out.dynamic(LANGUAGE, DynamicKind::MemberLookup, 1);
        }
        (_, "Invoke" | "DynamicInvoke") if has_arguments(node) => state.invokes += 1,
        (
            _,
            "FromSqlRaw"
            | "FromSqlInterpolated"
            | "FromSql"
            | "ExecuteSqlRaw"
            | "ExecuteSqlInterpolated"
            | "ExecuteSqlCommand"
            | "SqlQuery"
            | "SqlQueryRaw"
            | "ExecuteSqlRawAsync"
            | "ExecuteSqlInterpolatedAsync",
        ) => out.query_api(LANGUAGE, QueryApi::EfRawSql, 1),
        (
            _,
            "Query"
            | "QueryAsync"
            | "QueryFirst"
            | "QueryFirstAsync"
            | "QueryFirstOrDefault"
            | "QueryFirstOrDefaultAsync"
            | "QuerySingle"
            | "QuerySingleAsync"
            | "QuerySingleOrDefault"
            | "QuerySingleOrDefaultAsync"
            | "QueryMultiple"
            | "QueryMultipleAsync"
            | "Execute"
            | "ExecuteAsync"
            | "ExecuteScalar"
            | "ExecuteScalarAsync",
        ) => state.dapper_calls += 1,
        (
            _,
            "AddScoped" | "AddTransient" | "AddSingleton" | "RegisterType" | "RegisterInstance"
            | "RegisterGeneric",
        ) => {
            out.wiring(WiringKind::CsharpDiRegistrations, 1);
        }
        _ => {}
    }
}
