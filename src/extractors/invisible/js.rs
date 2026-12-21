//! JavaScript and TypeScript: embedded SQL and string-evaluated code.
//!
//! Source is read with the tree-sitter grammar for the file's extension.
//! `eval(...)`, `new Function(...)`, `Function(...)`, a string passed as the
//! first argument of `setTimeout` or `setInterval`, and the `with` statement
//! are counted. A member call named `eval` (`page.eval`) is not `eval`.

use tree_sitter::Node;

use super::literal::looks_like_sql_node;
use super::Counts;
use crate::extract::{Failure, FileInput};
use crate::extractors::parse::syntax_tree;
use crate::report::{CodeLanguage, DynamicKind, InvisibleLogic};

const LANGUAGE: CodeLanguage = CodeLanguage::Js;

pub(super) fn wants(file: &FileInput) -> bool {
    ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"]
        .iter()
        .any(|e| file.has_extension(e))
}

pub(super) fn read(
    file: &FileInput,
    text: &str,
    out: &mut InvisibleLogic,
) -> Result<bool, Failure> {
    let grammar = if file.has_extension("tsx") {
        tree_sitter_typescript::LANGUAGE_TSX.into()
    } else if ["ts", "mts", "cts"].iter().any(|e| file.has_extension(e)) {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    } else {
        tree_sitter_javascript::LANGUAGE.into()
    };
    let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
    walk(tree.root_node(), text.as_bytes(), out);
    Ok(tree.root_node().has_error())
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn walk(root: Node<'_>, source: &[u8], out: &mut InvisibleLogic) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let descend = match node.kind() {
            "string" | "template_string" => {
                if looks_like_sql_node(node, source) {
                    out.literal(LANGUAGE);
                }
                // A template's holes can hold calls.
                node.kind() != "string"
            }
            "with_statement" => {
                out.dynamic(LANGUAGE, DynamicKind::ScopeInjection, 1);
                true
            }
            "new_expression" => {
                if node
                    .child_by_field_name("constructor")
                    .is_some_and(|c| text(c, source) == "Function")
                {
                    out.dynamic(LANGUAGE, DynamicKind::CodeEval, 1);
                }
                true
            }
            "call_expression" => {
                call(node, source, out);
                true
            }
            _ => true,
        };
        if descend {
            let mut cursor = node.walk();
            let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev());
        }
    }
}

fn call(node: Node<'_>, source: &[u8], out: &mut InvisibleLogic) {
    let Some(function) = node.child_by_field_name("function") else {
        return;
    };
    if function.kind() != "identifier" {
        return;
    }
    match text(function, source) {
        "eval" | "Function" => out.dynamic(LANGUAGE, DynamicKind::CodeEval, 1),
        "setTimeout" | "setInterval" => {
            let first = node
                .child_by_field_name("arguments")
                .and_then(|a| a.named_child(0));
            if first.is_some_and(|a| matches!(a.kind(), "string" | "template_string")) {
                out.dynamic(LANGUAGE, DynamicKind::CodeEval, 1);
            }
        }
        _ => {}
    }
}
