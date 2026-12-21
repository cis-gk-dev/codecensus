//! Kotlin: JUnit 4, JUnit 5 and `kotlin.test` annotations, Kotest and Spek
//! specs, MockK and Mockito, Selenium and Playwright. A test function is a
//! `fun` with a test annotation, or a `test`, `it`, `should`, `scenario` or
//! `then` call with a string title and a lambda (and a `"title" { ... }`
//! call, Kotest's `StringSpec`) in a file that imports Kotest or Spek.

use tree_sitter::Node;

use super::{in_namespace, text, visit, Found};
use crate::report::{Assertion, E2eFramework, MockLibrary, TestFramework};

/// Annotations that make a function a test.
const TEST_ANNOTATIONS: &[&str] = &[
    "Test",
    "ParameterizedTest",
    "RepeatedTest",
    "TestFactory",
    "TestTemplate",
];

/// The annotations only JUnit 5 has.
const JUNIT5_ANNOTATIONS: &[&str] = &[
    "ParameterizedTest",
    "RepeatedTest",
    "TestFactory",
    "TestTemplate",
];

/// Calls that define one test in a Kotest or Spek spec.
const SPEC_CALLS: &[&str] = &["test", "it", "should", "scenario", "then"];

#[derive(Default)]
struct Imports {
    junit4: bool,
    junit5: bool,
    kotlin_test: bool,
    kotest: bool,
    spek: bool,
}

pub(super) fn read(root: Node<'_>, source: &str, found: &mut Found) {
    let imports = read_imports(root, source, found);
    visit(root, |node| match node.kind() {
        "function_declaration" => {
            if let Some((framework, skipped)) = test_function(node, source, &imports) {
                let body = node
                    .child_by_field_name("body")
                    .map_or_else(|| node.byte_range(), |b| b.byte_range());
                if skipped {
                    found.skipped_function(framework, body);
                } else {
                    found.function_at(framework, body);
                }
            }
        }
        "call_expression" => {
            if let Some(framework) = spec_test(node, source, &imports) {
                let raw: String = text(node, source)
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                if raw.contains("enabled=false") {
                    found.skipped_function(framework, node.byte_range());
                } else {
                    found.function_at(framework, node.byte_range());
                }
            }
            if let Some(name) = callee_name(node, source) {
                if let Some(assertion) = assertion(name) {
                    found.assertion_at(assertion, node.start_byte());
                }
            }
        }
        "binary_expression" => {
            if let Some(name) = generic_lambda_call(node, source) {
                if let Some(assertion) = assertion(name) {
                    found.assertion_at(assertion, node.start_byte());
                }
            }
        }
        "infix_expression" => {
            if let Some(name) = node.named_child(1).filter(|n| n.kind() == "identifier") {
                if let Some(assertion) = infix_assertion(text(name, source)) {
                    found.assertion_at(assertion, node.start_byte());
                }
            }
        }
        _ => {}
    });
}

fn read_imports(root: Node<'_>, source: &str, found: &mut Found) -> Imports {
    let mut imports = Imports::default();
    let mut cursor = root.walk();
    for statement in root.children(&mut cursor) {
        if statement.kind() != "import" {
            continue;
        }
        let path = text(statement, source)
            .trim()
            .trim_start_matches("import")
            .trim()
            .trim_end_matches(';')
            .trim();
        if in_namespace(path, "org.junit.jupiter") {
            imports.junit5 = true;
            found.framework(TestFramework::Junit5, 1);
        } else if in_namespace(path, "org.junit") {
            imports.junit4 = true;
            found.framework(TestFramework::Junit4, 1);
        } else if in_namespace(path, "kotlin.test") {
            imports.kotlin_test = true;
            found.framework(TestFramework::KotlinTest, 1);
        } else if in_namespace(path, "io.kotest") {
            imports.kotest = true;
            found.framework(TestFramework::Kotest, 1);
        } else if in_namespace(path, "org.spekframework") {
            imports.spek = true;
            found.framework(TestFramework::Spek, 1);
        } else if in_namespace(path, "io.mockk") {
            found.mock(MockLibrary::Mockk, 1);
        } else if in_namespace(path, "org.mockito") || in_namespace(path, "com.nhaarman") {
            found.mock(MockLibrary::Mockito, 1);
        } else if in_namespace(path, "org.openqa.selenium") {
            found.e2e(E2eFramework::Selenium, 1);
        } else if in_namespace(path, "com.microsoft.playwright") {
            found.e2e(E2eFramework::Playwright, 1);
        }
    }
    imports
}

/// The simple name of an annotation: `Test` for `@org.junit.Test(x)`.
fn annotation_name(annotation: Node<'_>, source: &str) -> String {
    let raw = text(annotation, source).trim_start_matches('@');
    let raw = raw.split_once(':').map_or(raw, |(_, rest)| rest);
    let name = raw.split(['(', ' ', '\n']).next().unwrap_or("");
    name.rsplit('.').next().unwrap_or(name).trim().to_string()
}

/// The framework of a function that carries a test annotation.
fn test_function(
    function: Node<'_>,
    source: &str,
    imports: &Imports,
) -> Option<(TestFramework, bool)> {
    let mut cursor = function.walk();
    let modifiers = function
        .children(&mut cursor)
        .find(|c| c.kind() == "modifiers")?;
    let mut inner = modifiers.walk();
    let names: Vec<String> = modifiers
        .children(&mut inner)
        .filter(|c| c.kind() == "annotation")
        .map(|a| annotation_name(a, source))
        .collect();
    let annotation = names
        .iter()
        .find(|n| TEST_ANNOTATIONS.contains(&n.as_str()))?;
    let skipped = names
        .iter()
        .any(|n| matches!(n.as_str(), "Disabled" | "Ignore"));
    let framework = if imports.junit5 || JUNIT5_ANNOTATIONS.contains(&annotation.as_str()) {
        TestFramework::Junit5
    } else if imports.junit4 {
        TestFramework::Junit4
    } else if imports.kotlin_test {
        TestFramework::KotlinTest
    } else {
        TestFramework::Other
    };
    Some((framework, skipped))
}

/// A `test("title") { ... }` call of a Kotest or Spek spec, or Kotest's
/// `"title" { ... }`.
fn spec_test(call: Node<'_>, source: &str, imports: &Imports) -> Option<TestFramework> {
    let framework = if imports.kotest {
        TestFramework::Kotest
    } else if imports.spek {
        TestFramework::Spek
    } else {
        return None;
    };
    let callee = call.named_child(0)?;
    let mut cursor = call.walk();
    let has_lambda = call
        .children(&mut cursor)
        .any(|c| c.kind() == "annotated_lambda");
    if !has_lambda {
        return None;
    }
    if callee.kind() == "string_literal" {
        return (framework == TestFramework::Kotest).then_some(framework);
    }
    // `test("title") { ... }` is a call of a call: the inner one has the
    // title, the outer one the lambda.
    if callee.kind() != "call_expression" {
        return None;
    }
    let name = callee.named_child(0).filter(|n| n.kind() == "identifier")?;
    if !SPEC_CALLS.contains(&text(name, source)) {
        return None;
    }
    let mut inner = callee.walk();
    let arguments = callee
        .children(&mut inner)
        .find(|c| c.kind() == "value_arguments")?;
    let first = arguments.named_child(0)?.named_child(0)?;
    matches!(first.kind(), "string_literal" | "multiline_string_literal").then_some(framework)
}

/// The grammar reads `assertFailsWith<E> { ... }`, a generic call with only a
/// trailing lambda, as `assertFailsWith < E > { ... }`. This is the callee's
/// name of such a comparison.
fn generic_lambda_call<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    let operator = |n: Node<'_>| n.child_by_field_name("operator").map(|o| text(o, source));
    if operator(node)? != ">" || node.child_by_field_name("right")?.kind() != "lambda_literal" {
        return None;
    }
    let left = node.child_by_field_name("left")?;
    if left.kind() != "binary_expression" || operator(left)? != "<" {
        return None;
    }
    let callee = left.child_by_field_name("left")?;
    (callee.kind() == "identifier").then(|| text(callee, source))
}

/// The name a call goes by: `assertEquals` of `Assertions.assertEquals(..)`.
fn callee_name<'a>(call: Node<'_>, source: &'a str) -> Option<&'a str> {
    let callee = call.named_child(0)?;
    match callee.kind() {
        "identifier" => Some(text(callee, source)),
        "navigation_expression" => {
            let last = callee.named_child(callee.named_child_count().checked_sub(1)? as u32)?;
            (last.kind() == "identifier").then(|| text(last, source))
        }
        _ => None,
    }
}

/// The closed list of JUnit, `kotlin.test` and Kotest call assertions, by name.
fn assertion(name: &str) -> Option<Assertion> {
    Some(match name {
        "assertEquals" | "assertArrayEquals" | "assertIterableEquals" | "assertContentEquals" => {
            Assertion::Equal
        }
        "assertNotEquals" => Assertion::NotEqual,
        "assertTrue" | "shouldBeTrue" => Assertion::True,
        "assertFalse" | "shouldBeFalse" => Assertion::False,
        "assertNull" | "shouldBeNull" => Assertion::Null,
        "assertNotNull" | "shouldNotBeNull" => Assertion::NotNull,
        "assertSame" => Assertion::Same,
        "assertNotSame" => Assertion::NotSame,
        "assertThrows"
        | "assertThrowsExactly"
        | "assertFailsWith"
        | "assertFails"
        | "shouldThrow"
        | "shouldThrowExactly"
        | "shouldThrowAny" => Assertion::Throws,
        "assertContains" => Assertion::Contains,
        "assertThat" | "assertk" => Assertion::Fluent,
        "fail" => Assertion::Fail,
        "assertAll" | "assertTimeout" | "assertDoesNotThrow" | "assertInstanceOf" | "assertIs"
        | "assertIsNot" | "expect" | "shouldBeEmpty" | "shouldNotBeEmpty" => Assertion::Other,
        _ => return None,
    })
}

/// Kotest infix matchers: `x shouldBe y`.
fn infix_assertion(name: &str) -> Option<Assertion> {
    Some(match name {
        "shouldBe" | "shouldBeEqualComparingTo" => Assertion::Equal,
        "shouldNotBe" => Assertion::NotEqual,
        "shouldBeSameInstanceAs" => Assertion::Same,
        "shouldNotBeSameInstanceAs" => Assertion::NotSame,
        "shouldContain" | "shouldContainExactly" | "shouldContainAll" | "shouldNotContain" => {
            Assertion::Contains
        }
        "shouldHaveSize"
        | "shouldStartWith"
        | "shouldEndWith"
        | "shouldMatch"
        | "shouldBeLessThan"
        | "shouldBeGreaterThan"
        | "shouldBeInstanceOf" => Assertion::Other,
        _ => return None,
    })
}
