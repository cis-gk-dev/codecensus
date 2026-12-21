//! Rust: tests live in the source files they test, so the rules differ from
//! the other languages. A file is a test file when it sits under a `tests`
//! directory or is named `tests.rs`, `test.rs`, `*_tests.rs` or `*_test.rs`
//! (the out-of-line form of `#[cfg(test)] mod tests;`). Any other file is
//! production code, and so is its inline `#[cfg(test)] mod tests { ... }`,
//! except that the lines of that module (and of any `#[test]` function or
//! `#[cfg(test)]` item outside a module) count as test lines, not production
//! lines. The file still counts once, as a production file.
//!
//! In test context (a test file, or inside a `#[cfg(test)]` item or a
//! `#[test]` function) the extractor counts:
//!
//! - test functions: a `function_item` with `#[test]` (`rust_test`),
//!   `#[tokio::test]` (`tokio_test`), `#[rstest]` (`rstest`), or another test
//!   attribute (`test_case`, `wasm_bindgen_test`, any path ending in
//!   `::test`), counted as `rust_test`;
//! - assertions: the macros `assert!` and `debug_assert!` (`true`),
//!   `assert_eq!` and `debug_assert_eq!` (`equal`), `assert_ne!` and
//!   `debug_assert_ne!` (`not_equal`), `assert_matches!` and the `insta`
//!   `assert_*_snapshot!` macros (`other`), and `#[should_panic]` (`throws`).
//!   A macro written inside another macro's arguments (`proptest! { ... }`) is
//!   found by its name and `!`, as the grammar leaves those arguments as
//!   tokens.
//!
//! Library evidence (frameworks and mocks) is read anywhere in the file: a
//! `use` of `mockall`, `mockito`, `insta`, `rstest` or `tokio_test`, an
//! `insta::` macro path, `#[automock]` (also under `cfg_attr`) and `mock!`.
//! A `Cargo.toml` adds the same names from its dependencies.

use tree_sitter::Node;

use super::{text, Found};
use crate::report::{Assertion, MockLibrary, TestFramework};

/// Whether `file` is test code by name and place.
pub(super) fn is_test_file(stem: &str, in_tests_dir: bool) -> bool {
    in_tests_dir
        || matches!(stem, "tests" | "test")
        || stem.ends_with("_tests")
        || stem.ends_with("_test")
}

/// What the attributes in front of an item say.
#[derive(Default)]
struct Attributes {
    cfg_test: bool,
    test: Option<TestFramework>,
    ignore: bool,
    should_panic: bool,
}

fn is_comment(node: Node<'_>) -> bool {
    matches!(node.kind(), "line_comment" | "block_comment")
}

/// The name of an attribute, spaces removed: `tokio::test` of
/// `#[tokio::test(flavor = "x")]`.
fn attribute_name(item: Node<'_>, source: &str) -> String {
    item.named_child(0)
        .and_then(|attribute| attribute.named_child(0))
        .map(|name| {
            text(name, source)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a `cfg(...)` attribute holds a `test` predicate that no `not(...)`
/// negates: `cfg(test)` and `cfg(all(test, unix))` do, `cfg(not(test))` does
/// not.
fn is_cfg_test(attribute: &str) -> bool {
    let compact: String = attribute.chars().filter(|c| !c.is_whitespace()).collect();
    let Some(start) = compact.find("cfg(") else {
        return false;
    };
    // One flag per open parenthesis: this level is under a `not`.
    let mut negated = vec![false];
    let mut word = String::new();
    for c in compact[start + 3..].chars() {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        let top = *negated.last().unwrap_or(&false);
        match c {
            '(' => negated.push(top ^ (word == "not")),
            ')' | ',' => {
                if word == "test" && !top {
                    return true;
                }
                if c == ')' && negated.len() > 1 {
                    negated.pop();
                }
            }
            _ => {}
        }
        word.clear();
    }
    false
}

fn classify(attributes: &[Node<'_>], source: &str) -> Attributes {
    let mut found = Attributes::default();
    for item in attributes {
        let name = attribute_name(*item, source);
        match name.as_str() {
            "cfg" => found.cfg_test |= is_cfg_test(text(*item, source)),
            "test" => found.test = Some(TestFramework::RustTest),
            "tokio::test" => found.test = Some(TestFramework::TokioTest),
            "rstest" => found.test = Some(TestFramework::Rstest),
            "test_case" | "wasm_bindgen_test" => found.test = Some(TestFramework::RustTest),
            "ignore" => found.ignore = true,
            "should_panic" => found.should_panic = true,
            other if other.ends_with("::test") => found.test = Some(TestFramework::RustTest),
            _ => {}
        }
    }
    found
}

/// The first segment of every path a `use` declaration names: `mockall` of
/// `use mockall::{automock, predicate::*};`.
fn use_roots<'a>(declaration: Node<'_>, source: &'a str, roots: &mut Vec<&'a str>) {
    let mut stack: Vec<Node<'_>> = declaration
        .child_by_field_name("argument")
        .into_iter()
        .collect();
    while let Some(node) = stack.pop() {
        match node.kind() {
            "identifier" | "crate" | "self" | "super" => roots.push(text(node, source)),
            "scoped_identifier" | "scoped_use_list" | "use_as_clause" => {
                stack.extend(node.child_by_field_name("path"));
            }
            "use_list" | "use_wildcard" => {
                let mut cursor = node.walk();
                stack.extend(node.children(&mut cursor).filter(|c| c.is_named()));
            }
            _ => {}
        }
    }
}

fn library_evidence(root: &str, found: &mut Found) {
    match root {
        "mockall" => found.mock(MockLibrary::Mockall, 1),
        "mockito" => found.mock(MockLibrary::Mockito, 1),
        "insta" => found.framework(TestFramework::Insta, 1),
        "rstest" => found.framework(TestFramework::Rstest, 1),
        "tokio_test" => found.framework(TestFramework::TokioTest, 1),
        _ => {}
    }
}

/// The assertion a macro name makes, if it is one.
fn assertion_of(name: &str) -> Option<Assertion> {
    Some(match name {
        "assert" | "debug_assert" => Assertion::True,
        "assert_eq" | "debug_assert_eq" => Assertion::Equal,
        "assert_ne" | "debug_assert_ne" => Assertion::NotEqual,
        "assert_matches" | "debug_assert_matches" => Assertion::Other,
        _ if name.starts_with("assert_") && name.ends_with("_snapshot") => Assertion::Other,
        _ => return None,
    })
}

/// A macro call: its assertion when in test context, and the library its
/// path or name shows.
fn macro_call(path: &str, in_test: bool, found: &mut Found, offset: usize) {
    let name = path.rsplit("::").next().unwrap_or(path);
    if in_test {
        if let Some(assertion) = assertion_of(name) {
            found.assertion_at(assertion, offset);
        }
    }
    if let Some((root, _)) = path.split_once("::") {
        library_evidence(root, found);
    }
    if name == "mock" {
        found.mock(MockLibrary::Mockall, 1);
    } else if name.starts_with("assert_") && name.ends_with("_snapshot") {
        found.framework(TestFramework::Insta, 1);
    }
}

/// Reads one Rust file. `whole_file` says the file is test code. Returns the
/// nodes that are test code inside a production file, so the caller can move
/// their lines from production to test.
pub(super) fn read<'t>(
    root: Node<'t>,
    source: &str,
    whole_file: bool,
    found: &mut Found,
) -> Vec<Node<'t>> {
    let mut inline = Vec::new();
    let mut roots = Vec::new();
    let mut stack = vec![(root, whole_file)];
    while let Some((node, in_test)) = stack.pop() {
        match node.kind() {
            "use_declaration" => {
                roots.clear();
                use_roots(node, source, &mut roots);
                for root in &roots {
                    library_evidence(root, found);
                }
            }
            "macro_invocation" => {
                if let Some(path) = node.child_by_field_name("macro") {
                    let path: String = text(path, source).split_whitespace().collect();
                    macro_call(&path, in_test, found, node.start_byte());
                }
            }
            "attribute_item" if text(node, source).contains("automock") => {
                found.mock(MockLibrary::Mockall, 1);
            }
            "token_tree" => {
                let mut cursor = node.walk();
                let children: Vec<Node<'t>> = node.children(&mut cursor).collect();
                for window in children.windows(3) {
                    if window[0].kind() == "identifier"
                        && window[1].kind() == "!"
                        && window[2].kind() == "token_tree"
                    {
                        macro_call(
                            text(window[0], source),
                            in_test,
                            found,
                            window[0].start_byte(),
                        );
                    }
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'t>> = node.children(&mut cursor).collect();
        let mut attributes: Vec<Node<'t>> = Vec::new();
        let mut next = Vec::with_capacity(children.len());
        for child in children {
            if child.kind() == "attribute_item" {
                attributes.push(child);
                next.push((child, in_test));
                continue;
            }
            if is_comment(child) {
                next.push((child, in_test));
                continue;
            }
            let mut child_test = in_test;
            if !attributes.is_empty() {
                let found_attributes = classify(&attributes, source);
                child_test |= found_attributes.cfg_test;
                if child.kind() == "function_item" {
                    if let Some(framework) = found_attributes.test {
                        let body = child
                            .child_by_field_name("body")
                            .map_or_else(|| child.byte_range(), |b| b.byte_range());
                        if found_attributes.ignore {
                            found.skipped_function(framework, body);
                        } else {
                            found.function_at(framework, body);
                        }
                        child_test = true;
                    }
                }
                if found_attributes.should_panic && (child_test || in_test) {
                    let at = child
                        .child_by_field_name("body")
                        .map_or(child.start_byte(), |b| b.start_byte());
                    found.assertion_at(Assertion::Throws, at);
                }
            }
            if child_test && !in_test {
                inline.extend(attributes.iter().copied());
                inline.push(child);
            }
            attributes.clear();
            next.push((child, child_test));
        }
        stack.extend(next.into_iter().rev());
    }
    if whole_file {
        inline.clear();
    }
    inline
}

/// What a `Cargo.toml` declares: the test and mocking crates under
/// `dependencies`, `dev-dependencies`, `build-dependencies` and the
/// workspace's `[workspace.dependencies]`.
pub(super) fn read_cargo(text: &str, found: &mut Found) {
    let Ok(manifest) = text.parse::<toml::Table>() else {
        return;
    };
    let mut names = Vec::new();
    let mut tables = vec![&manifest];
    if let Some(workspace) = manifest.get("workspace").and_then(toml::Value::as_table) {
        tables.push(workspace);
    }
    if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
        tables.extend(targets.values().filter_map(toml::Value::as_table));
    }
    for table in tables {
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            if let Some(deps) = table.get(section).and_then(toml::Value::as_table) {
                names.extend(deps.keys().map(String::as_str));
            }
        }
    }
    for name in names {
        library_evidence(&name.replace('-', "_"), found);
    }
}
