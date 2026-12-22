//! Python: web, data, task and tooling libraries by import and by declared
//! distribution, plus a few Python-specific constructs.
//!
//! Source is read with `tree-sitter-python`, so a name in a comment or a
//! string is not a hit (only `# type: ignore` is read, as a comment). A
//! library is decided by [`indicator_for`] on the exact top-level module of an
//! import, and on the exact normalized distribution name a manifest declares
//! (read by `manifests::python`), never by prefix.

use std::collections::BTreeMap;

use tree_sitter::Node;

use super::ml;
use crate::extract::{Failure, FileInput};
use crate::extractors::manifests;
use crate::extractors::parse::syntax_tree;
use crate::report::{PythonCount, PythonFacts, PythonIndicator};

pub(super) type Found = super::Found<PythonIndicator, (), (), PythonCount>;

pub(super) fn fold(found: Found, facts: &mut PythonFacts) {
    super::fold(
        found,
        &mut facts.source_files,
        &mut facts.indicators,
        &mut BTreeMap::new(),
        &mut BTreeMap::new(),
        &mut facts.counts,
    );
}

fn is_source(file: &FileInput) -> bool {
    file.has_extension("py") || file.has_extension("pyw") || file.has_extension("pyi")
}

pub(super) fn wants(file: &FileInput) -> bool {
    is_source(file) || manifests::python::is_manifest(file)
}

pub(super) fn read(file: &FileInput, text: &str) -> Result<Found, Failure> {
    let mut found = Found::new(is_source(file));
    if is_source(file) {
        let grammar = tree_sitter_python::LANGUAGE.into();
        let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
        let root = tree.root_node();
        found.syntax_errors = root.has_error();
        walk(root, text.as_bytes(), &mut found);
    } else {
        for name in manifests::python::dependency_names(file, text) {
            found.ml(ml::python(&name));
            if let Some(indicator) = indicator_for(&name) {
                found.evidence(indicator, 1);
            }
        }
    }
    Ok(found)
}

/// The indicator a top-level module or a normalized distribution name gives.
fn indicator_for(name: &str) -> Option<PythonIndicator> {
    use PythonIndicator as I;
    Some(match name {
        "django" => I::Django,
        "rest_framework" | "djangorestframework" => I::DjangoRestFramework,
        "flask" => I::Flask,
        "fastapi" => I::Fastapi,
        "starlette" => I::Starlette,
        "tornado" => I::Tornado,
        "aiohttp" => I::Aiohttp,
        "pyramid" => I::Pyramid,
        "pandas" => I::Pandas,
        "numpy" => I::Numpy,
        "scipy" => I::Scipy,
        "sklearn" | "scikit-learn" => I::ScikitLearn,
        "tensorflow" | "keras" => I::Tensorflow,
        "torch" | "pytorch" => I::Pytorch,
        "matplotlib" => I::Matplotlib,
        "celery" => I::Celery,
        "airflow" | "apache-airflow" => I::Airflow,
        "sqlalchemy" => I::Sqlalchemy,
        "pydantic" => I::Pydantic,
        "requests" => I::Requests,
        "boto3" | "botocore" => I::Boto3,
        "scrapy" => I::Scrapy,
        "click" => I::Click,
        "gevent" => I::Gevent,
        "six" | "future" => I::Python2Compat,
        _ => return None,
    })
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn module(name: &str, found: &mut Found) {
    let top = name.split('.').next().unwrap_or("");
    found.ml(ml::python(top));
    if let Some(indicator) = indicator_for(top) {
        found.evidence(indicator, 1);
    }
}

fn import_statement(node: Node<'_>, source: &[u8], found: &mut Found) {
    let mut cursor = node.walk();
    for child in node.children_by_field_name("name", &mut cursor) {
        let dotted = if child.kind() == "aliased_import" {
            child.child_by_field_name("name")
        } else {
            Some(child)
        };
        if let Some(dotted) = dotted {
            module(text(dotted, source), found);
        }
    }
}

fn import_from(node: Node<'_>, source: &[u8], found: &mut Found) {
    let Some(name) = node.child_by_field_name("module_name") else {
        return;
    };
    if name.kind() == "dotted_name" {
        module(text(name, source), found);
    }
    let mut cursor = node.walk();
    if node
        .children(&mut cursor)
        .any(|c| c.kind() == "wildcard_import")
    {
        found.count(PythonCount::WildcardImports, 1);
    }
}

fn walk(root: Node<'_>, source: &[u8], found: &mut Found) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "import_statement" => import_statement(node, source, found),
            "import_from_statement" => import_from(node, source, found),
            "future_import_statement" => found.count(PythonCount::FutureImports, 1),
            "class_definition" => found.count(PythonCount::Types, 1),
            "function_definition" => {
                let mut cursor = node.walk();
                let is_async = node.children(&mut cursor).any(|c| c.kind() == "async");
                if is_async {
                    found.count(PythonCount::AsyncFunctions, 1);
                }
            }
            "await" if node.is_named() => found.count(PythonCount::Awaits, 1),
            "decorator" => found.count(PythonCount::Decorators, 1),
            "print_statement" | "exec_statement" => found.count(PythonCount::Python2Statements, 1),
            "call" => {
                if let Some(function) = node.child_by_field_name("function") {
                    if function.kind() == "identifier"
                        && matches!(text(function, source), "eval" | "exec")
                    {
                        found.count(PythonCount::DynamicEvals, 1);
                    }
                }
            }
            "comment" => {
                let body = text(node, source).trim_start_matches('#').trim();
                let compact: String = body.split_whitespace().collect();
                if compact.starts_with("type:ignore") {
                    found.count(PythonCount::TypeIgnoreComments, 1);
                }
                continue;
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

#[cfg(test)]
pub(super) fn read_for_test(path: &str, text: &str) -> Found {
    let file = FileInput::for_test(path, text);
    read(&file, text).expect("reads")
}
