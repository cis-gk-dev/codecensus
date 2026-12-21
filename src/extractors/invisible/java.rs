//! Java: embedded SQL, query annotations and calls, reflection, `@Bean`
//! methods and annotation processors.
//!
//! Source is read with `tree-sitter-java`, so a name inside a comment is not a
//! hit. A call is matched on its name, with no type information: `invoke` and
//! `newInstance` are counted only in a file that shows reflection (an import of
//! `java.lang.reflect`, or a class or member lookup), and `getMethod` and its
//! kin only with an argument, because a getter named `getMethod()` is not a
//! lookup. A literal passed to a lookup is not a string-built name.

use tree_sitter::Node;

use super::literal::looks_like_sql_node;
use super::Counts;
use crate::extract::{Failure, FileInput};
use crate::extractors::parse::syntax_tree;
use crate::report::{
    CodeLanguage, DynamicKind, GeneratorKind, InvisibleLogic, QueryApi, WiringKind,
};

const LANGUAGE: CodeLanguage = CodeLanguage::Java;

#[derive(Default)]
struct State {
    reflection_import: bool,
    lookups: u64,
    invokes: u64,
    instantiations: u64,
}

pub(super) fn read(
    file: &FileInput,
    text: &str,
    out: &mut InvisibleLogic,
) -> Result<bool, Failure> {
    let grammar = tree_sitter_java::LANGUAGE.into();
    let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
    let mut state = State::default();
    walk(tree.root_node(), text.as_bytes(), &mut state, out);
    if state.reflection_import || state.lookups > 0 {
        out.dynamic(LANGUAGE, DynamicKind::MemberInvoke, state.invokes);
        out.dynamic(LANGUAGE, DynamicKind::Instantiate, state.instantiations);
    }
    Ok(tree.root_node().has_error())
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn last_segment(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name).trim()
}

fn argument_count(node: Node<'_>) -> usize {
    node.child_by_field_name("arguments")
        .map_or(0, |a| a.named_child_count())
}

fn first_argument(node: Node<'_>) -> Option<Node<'_>> {
    node.child_by_field_name("arguments")?.named_child(0)
}

fn walk(root: Node<'_>, source: &[u8], state: &mut State, out: &mut InvisibleLogic) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "string_literal" => {
                if looks_like_sql_node(node, source) {
                    out.literal(LANGUAGE);
                }
                continue;
            }
            "import_declaration" => {
                if text(node, source).contains("java.lang.reflect") {
                    state.reflection_import = true;
                }
                continue;
            }
            "marker_annotation" | "annotation" => {
                if let Some(name) = node.child_by_field_name("name") {
                    annotation(last_segment(text(name, source)), out);
                }
            }
            "class_declaration" => {
                if let Some(superclass) = node.child_by_field_name("superclass") {
                    if last_segment(
                        text(superclass, source)
                            .trim_start_matches("extends")
                            .trim(),
                    ) == "AbstractProcessor"
                    {
                        out.generator(GeneratorKind::AnnotationProcessorClasses, 1);
                    }
                }
            }
            "method_invocation" => invocation(node, source, state, out),
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

fn annotation(name: &str, out: &mut InvisibleLogic) {
    match name {
        "Query" | "NamedQuery" | "NamedNativeQuery" => {
            out.query_api(LANGUAGE, QueryApi::JpaQueryAnnotation, 1);
        }
        "Select" | "Insert" | "Update" | "Delete" | "SelectProvider" | "InsertProvider"
        | "UpdateProvider" | "DeleteProvider" => {
            out.query_api(LANGUAGE, QueryApi::MybatisAnnotation, 1);
        }
        "Bean" => out.wiring(WiringKind::JavaBeanMethods, 1),
        _ => {}
    }
}

fn invocation(node: Node<'_>, source: &[u8], state: &mut State, out: &mut InvisibleLogic) {
    let Some(name) = node.child_by_field_name("name") else {
        return;
    };
    let name = text(name, source);
    // A receiver longer than this cannot be one of the plain class names
    // matched below; skipping it avoids decoding a whole method chain.
    let object = node.child_by_field_name("object").map_or("", |o| {
        if o.end_byte().saturating_sub(o.start_byte()) <= 64 {
            last_segment(text(o, source))
        } else {
            ""
        }
    });
    match name {
        "forName" if object == "Class" => {
            class_lookup(node, state, out);
        }
        "loadClass" if argument_count(node) > 0 => class_lookup(node, state, out),
        "getMethod"
        | "getDeclaredMethod"
        | "getField"
        | "getDeclaredField"
        | "getConstructor"
        | "getDeclaredConstructor"
            if argument_count(node) > 0 =>
        {
            state.lookups += 1;
            out.dynamic(LANGUAGE, DynamicKind::MemberLookup, 1);
        }
        "invoke" if argument_count(node) > 0 => state.invokes += 1,
        "newInstance" => state.instantiations += 1,
        "load" if object == "ServiceLoader" => out.dynamic(LANGUAGE, DynamicKind::ModuleLoad, 1),
        "newProxyInstance" if object == "Proxy" => {
            out.dynamic(LANGUAGE, DynamicKind::ModuleLoad, 1);
        }
        "prepareStatement" | "prepareCall" | "createStatement" => {
            out.query_api(LANGUAGE, QueryApi::JdbcStatement, 1);
        }
        _ => {}
    }
}

fn class_lookup(node: Node<'_>, state: &mut State, out: &mut InvisibleLogic) {
    state.lookups += 1;
    out.dynamic(LANGUAGE, DynamicKind::ClassLookup, 1);
    if first_argument(node).is_some_and(|a| a.kind() != "string_literal") {
        out.dynamic(LANGUAGE, DynamicKind::StringBuiltClassName, 1);
    }
}
