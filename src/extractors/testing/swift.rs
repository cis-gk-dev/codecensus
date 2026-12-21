//! Swift: XCTest, Swift Testing, Quick and Nimble, and XCUITest.
//!
//! A test function is a `func` whose name starts with `test`, takes no
//! parameters and sits directly in a class or other type body of a test file
//! (`xctest`), a function with the `@Test` attribute (`swift_testing`), or an
//! `it` or `specify` call with a string title (`quick`).
//!
//! An assertion is an `XCTAssert*` call, read by its name
//! (`XCTAssertEqual` is `equal`, `XCTAssertNil` is `null`), `XCTFail`,
//! `XCTUnwrap`, a `#expect` or `#require` macro and a Nimble `expect(...)`
//! call. A UI test is a mention of `XCUIApplication`.
//!
//! Frameworks come from the imports: `XCTest`, `Testing`, `Quick` and
//! `Nimble`.

use tree_sitter::Node;

use super::{text, Found};
use crate::report::{Assertion, E2eFramework, TestFramework};

#[derive(Clone, Copy, Default)]
struct Context {
    in_type_body: bool,
    in_function: bool,
}

pub(super) fn read(root: Node<'_>, source: &str, found: &mut Found) {
    let mut stack = vec![(root, Context::default())];
    while let Some((node, context)) = stack.pop() {
        let mut inner = context;
        match node.kind() {
            "import_declaration" => import(node, source, found),
            "class_body" | "enum_class_body" => {
                inner = Context {
                    in_type_body: true,
                    in_function: false,
                };
            }
            "function_declaration" => {
                if !context.in_function {
                    function(node, source, context, found);
                }
                inner = Context {
                    in_type_body: false,
                    in_function: true,
                };
            }
            "call_expression" => call(node, source, found),
            "macro_invocation" => macro_call(node, source, found),
            "simple_identifier" if text(node, source) == "XCUIApplication" => {
                found.e2e(E2eFramework::Xcuitest, 1);
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev().map(|c| (c, inner)));
    }
}

fn import(node: Node<'_>, source: &str, found: &mut Found) {
    let mut cursor = node.walk();
    let module = node
        .children(&mut cursor)
        .find(|c| c.kind() == "identifier")
        .map_or("", |m| text(m, source));
    match module.split('.').next().unwrap_or("") {
        "XCTest" => found.framework(TestFramework::Xctest, 1),
        "Testing" => found.framework(TestFramework::SwiftTesting, 1),
        "Quick" | "Nimble" => found.framework(TestFramework::Quick, 1),
        _ => {}
    }
}

/// Whether a function carries the attribute `@Test`.
fn has_test_attribute(function: Node<'_>, source: &str) -> bool {
    let mut cursor = function.walk();
    let Some(modifiers) = function
        .children(&mut cursor)
        .find(|c| c.kind() == "modifiers")
    else {
        return false;
    };
    let mut cursor = modifiers.walk();
    let found = modifiers
        .children(&mut cursor)
        .filter(|c| c.kind() == "attribute")
        .filter_map(|a| a.named_child(0))
        .any(|name| text(name, source) == "Test");
    found
}

fn function(node: Node<'_>, source: &str, context: Context, found: &mut Found) {
    let body = node
        .child_by_field_name("body")
        .map_or_else(|| node.byte_range(), |b| b.byte_range());
    let raw = text(node, source);
    let skips = raw.contains("XCTSkip");
    if has_test_attribute(node, source) {
        if raw.contains(".disabled(") || skips {
            found.skipped_function(TestFramework::SwiftTesting, body);
        } else {
            found.function_at(TestFramework::SwiftTesting, body);
        }
        return;
    }
    let named_test = node
        .child_by_field_name("name")
        .is_some_and(|n| text(n, source).starts_with("test"));
    let mut cursor = node.walk();
    let parameterless = !node.children(&mut cursor).any(|c| c.kind() == "parameter");
    if context.in_type_body && named_test && parameterless {
        if skips {
            found.skipped_function(TestFramework::Xctest, body);
        } else {
            found.function_at(TestFramework::Xctest, body);
        }
    }
}

fn assertion_of(name: &str) -> Option<Assertion> {
    Some(match name {
        "XCTAssertEqual" => Assertion::Equal,
        "XCTAssertNotEqual" => Assertion::NotEqual,
        "XCTAssertTrue" | "XCTAssert" => Assertion::True,
        "XCTAssertFalse" => Assertion::False,
        "XCTAssertNil" => Assertion::Null,
        "XCTAssertNotNil" | "XCTUnwrap" => Assertion::NotNull,
        "XCTAssertIdentical" => Assertion::Same,
        "XCTAssertNotIdentical" => Assertion::NotSame,
        "XCTAssertThrowsError" => Assertion::Throws,
        "XCTFail" => Assertion::Fail,
        "expect" => Assertion::Fluent,
        other if other.starts_with("XCTAssert") => Assertion::Other,
        _ => return None,
    })
}

fn call(node: Node<'_>, source: &str, found: &mut Found) {
    let Some(callee) = node.named_child(0) else {
        return;
    };
    if callee.kind() != "simple_identifier" {
        return;
    }
    let name = text(callee, source);
    if matches!(name, "it" | "specify") {
        let titled = node
            .named_child(1)
            .and_then(|suffix| suffix.named_child(0))
            .and_then(|arguments| arguments.named_child(0))
            .and_then(|argument| argument.child_by_field_name("value"))
            .is_some_and(|value| value.kind() == "line_string_literal");
        if titled {
            found.function_at(TestFramework::Quick, node.byte_range());
        }
    } else if let Some(assertion) = assertion_of(name) {
        found.assertion_at(assertion, node.start_byte());
    }
}

fn macro_call(node: Node<'_>, source: &str, found: &mut Found) {
    let name = node.named_child(0).map_or("", |n| text(n, source));
    match name {
        "expect" | "require" => found.assertion_at(Assertion::Fluent, node.start_byte()),
        _ => {}
    }
}
