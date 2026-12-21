//! PHP: embedded SQL, PDO and `mysqli` calls, variable functions and classes,
//! `call_user_func` and `create_function`.
//!
//! Source is read with `tree-sitter-php`. `eval` and dynamic includes are
//! counted by `ecosystems` and not here. `query`, `prepare` and `exec` method
//! calls count only in a file that shows the library: a `PDO` name for PDO, a
//! `mysqli` name for `mysqli` (PDO wins when a file shows both). `new static` and `new self` are not variable
//! classes.

use tree_sitter::Node;

use super::literal::looks_like_sql_node;
use super::Counts;
use crate::extract::{Failure, FileInput};
use crate::extractors::parse::syntax_tree;
use crate::report::{CodeLanguage, DynamicKind, InvisibleLogic, QueryApi};

const LANGUAGE: CodeLanguage = CodeLanguage::Php;

pub(super) const EXTENSIONS: &[&str] = &["php", "phtml", "php3", "php4", "php5", "php7"];

#[derive(Default)]
struct State {
    pdo: bool,
    mysqli: bool,
    method_calls: u64,
    mysqli_calls: u64,
}

pub(super) fn read(
    file: &FileInput,
    text: &str,
    out: &mut InvisibleLogic,
) -> Result<bool, Failure> {
    let grammar = tree_sitter_php::LANGUAGE_PHP.into();
    let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
    let mut state = State::default();
    walk(tree.root_node(), text.as_bytes(), &mut state, out);
    if state.pdo {
        out.query_api(LANGUAGE, QueryApi::Pdo, state.method_calls);
    } else if state.mysqli {
        out.query_api(LANGUAGE, QueryApi::PhpDbFunction, state.mysqli_calls);
    }
    Ok(tree.root_node().has_error())
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn walk(root: Node<'_>, source: &[u8], state: &mut State, out: &mut InvisibleLogic) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "string" | "encapsed_string" => {
                if looks_like_sql_node(node, source) {
                    out.literal(LANGUAGE);
                }
                if node.kind() == "string" {
                    continue;
                }
            }
            "heredoc" | "nowdoc" => {
                if node
                    .child_by_field_name("value")
                    .is_some_and(|v| looks_like_sql_node(v, source))
                {
                    out.literal(LANGUAGE);
                }
            }
            "name" => match text(node, source) {
                "PDO" => state.pdo = true,
                "mysqli" => state.mysqli = true,
                _ => {}
            },
            "dynamic_variable_name" => out.dynamic(LANGUAGE, DynamicKind::VariableVariable, 1),
            "function_call_expression" => function_call(node, source, out),
            "member_call_expression" => {
                member_call(node, source, state, out);
            }
            "scoped_call_expression" => {
                if node
                    .child_by_field_name("name")
                    .is_some_and(|n| n.kind() != "name")
                {
                    out.dynamic(LANGUAGE, DynamicKind::VariableCall, 1);
                }
            }
            "object_creation_expression" => {
                let class = {
                    let mut cursor = node.walk();
                    let first = node
                        .named_children(&mut cursor)
                        .find(|c| !matches!(c.kind(), "arguments" | "attribute_list"));
                    first
                };
                if class.is_some_and(|c| {
                    !matches!(
                        c.kind(),
                        "name"
                            | "qualified_name"
                            | "relative_name"
                            | "relative_scope"
                            | "anonymous_class"
                            | "namespace_name"
                    )
                }) {
                    out.dynamic(LANGUAGE, DynamicKind::Instantiate, 1);
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

fn function_call(node: Node<'_>, source: &[u8], out: &mut InvisibleLogic) {
    let Some(function) = node.child_by_field_name("function") else {
        return;
    };
    if !matches!(function.kind(), "name" | "qualified_name") {
        out.dynamic(LANGUAGE, DynamicKind::VariableCall, 1);
        return;
    }
    let name = text(function, source)
        .trim_start_matches('\\')
        .to_ascii_lowercase();
    match name.as_str() {
        "call_user_func"
        | "call_user_func_array"
        | "forward_static_call"
        | "forward_static_call_array" => out.dynamic(LANGUAGE, DynamicKind::CallbackByName, 1),
        "create_function" => out.dynamic(LANGUAGE, DynamicKind::CreateFunction, 1),
        "mysqli_query"
        | "mysqli_real_query"
        | "mysqli_multi_query"
        | "mysqli_prepare"
        | "mysqli_stmt_prepare"
        | "mysql_query"
        | "mysql_unbuffered_query"
        | "mysql_db_query"
        | "pg_query"
        | "pg_query_params"
        | "pg_prepare"
        | "pg_send_query"
        | "sqlsrv_query"
        | "sqlsrv_prepare"
        | "oci_parse"
        | "odbc_exec"
        | "odbc_prepare"
        | "sqlite_query"
        | "sqlite_exec" => out.query_api(LANGUAGE, QueryApi::PhpDbFunction, 1),
        _ => {}
    }
}

fn member_call(node: Node<'_>, source: &[u8], state: &mut State, out: &mut InvisibleLogic) {
    let Some(name) = node.child_by_field_name("name") else {
        return;
    };
    if name.kind() != "name" {
        out.dynamic(LANGUAGE, DynamicKind::VariableCall, 1);
        return;
    }
    match text(name, source) {
        "query" | "prepare" | "exec" => {
            state.method_calls += 1;
            state.mysqli_calls += 1;
        }
        "multi_query" | "real_query" => state.mysqli_calls += 1,
        _ => {}
    }
}
