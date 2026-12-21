//! PHP: PHPUnit, Prophecy, Mockery, the PHPUnit mock builders, and the Selenium
//! WebDriver. A test method is `test*` in a class that extends `*TestCase` or
//! `*Test`, or any method with `#[Test]` or an `@test` doc tag.

use tree_sitter::Node;

use super::{text, visit, Found};
use crate::report::{Assertion, E2eFramework, MockLibrary, TestFramework};

pub(super) fn read(root: Node<'_>, source: &str, found: &mut Found) {
    visit(root, |node| match node.kind() {
        "namespace_use_declaration" => use_declaration(node, source, found),
        "class_declaration" => class(node, source, found),
        "member_call_expression" => {
            let receiver = node
                .child_by_field_name("object")
                .map(|o| text(o, source))
                .unwrap_or("");
            if receiver == "$this" {
                if let Some(name) = node.child_by_field_name("name") {
                    this_call(text(name, source), found, node.start_byte());
                }
            }
        }
        "scoped_call_expression" => {
            let scope = node
                .child_by_field_name("scope")
                .map(|s| text(s, source).trim_start_matches('\\'))
                .unwrap_or("");
            let name = node
                .child_by_field_name("name")
                .map(|n| text(n, source))
                .unwrap_or("");
            match scope {
                "self" | "static" | "parent" | "Assert" | "PHPUnit\\Framework\\Assert" => {
                    if let Some(assertion) = assertion(name) {
                        found.assertion_at(assertion, node.start_byte());
                    }
                }
                "Mockery" => {
                    if matches!(name, "mock" | "spy" | "namedMock") {
                        found.mock(MockLibrary::Mockery, 1);
                    }
                }
                _ => {}
            }
        }
        _ => {}
    });
}

fn use_declaration(node: Node<'_>, source: &str, found: &mut Found) {
    let raw = text(node, source);
    let name = raw
        .trim()
        .trim_start_matches("use")
        .trim()
        .trim_start_matches('\\')
        .to_ascii_lowercase();
    let starts = |prefix: &str| {
        name.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['\\', ';', ' ', '{']))
    };
    if starts("phpunit") {
        found.framework(TestFramework::Phpunit, 1);
    } else if starts("prophecy") || starts("phpspec\\prophecy") {
        found.mock(MockLibrary::Prophecy, 1);
    } else if starts("mockery") {
        found.mock(MockLibrary::Mockery, 1);
    } else if starts("facebook\\webdriver") {
        found.e2e(E2eFramework::Selenium, 1);
    }
}

/// A class that extends `*TestCase` or `*Test` holds test methods.
fn class(class: Node<'_>, source: &str, found: &mut Found) {
    let mut cursor = class.walk();
    let children: Vec<Node<'_>> = class.children(&mut cursor).collect();
    let is_test_class = children
        .iter()
        .filter(|c| c.kind() == "base_clause")
        .any(|clause| {
            let mut inner = clause.walk();
            let extends = clause.children(&mut inner).any(|base| {
                matches!(base.kind(), "name" | "qualified_name") && {
                    let base = text(base, source);
                    base.ends_with("TestCase") || base.ends_with("Test")
                }
            });
            extends
        });
    if is_test_class {
        found.framework(TestFramework::Phpunit, 1);
    }
    let Some(body) = children.iter().find(|c| c.kind() == "declaration_list") else {
        return;
    };
    let mut members = body.walk();
    let mut previous = None;
    for method in body.children(&mut members) {
        let before = previous.replace(method);
        if method.kind() != "method_declaration" {
            continue;
        }
        let named_test = method
            .child_by_field_name("name")
            .is_some_and(|n| text(n, source).starts_with("test"));
        if (is_test_class && named_test)
            || has_test_attribute(method, source)
            || has_test_tag(before, source)
        {
            let body = method
                .child_by_field_name("body")
                .map_or_else(|| method.byte_range(), |b| b.byte_range());
            let raw = text(method, source);
            let skipped = raw.contains("markTestSkipped")
                || raw.contains("Attributes\\Ignore")
                || raw.contains("#[Ignore]");
            if skipped {
                found.skipped_function(TestFramework::Phpunit, body);
            } else {
                found.function_at(TestFramework::Phpunit, body);
            }
        }
    }
}

/// `#[Test]` or `#[PHPUnit\Framework\Attributes\Test]`.
fn has_test_attribute(method: Node<'_>, source: &str) -> bool {
    let mut found = false;
    visit_attributes(method, |attribute| {
        let mut cursor = attribute.walk();
        let name = attribute
            .children(&mut cursor)
            .find(|c| matches!(c.kind(), "name" | "qualified_name"));
        if let Some(name) = name {
            let name = text(name, source);
            found |= name.rsplit('\\').next() == Some("Test");
        }
    });
    found
}

fn visit_attributes<'t>(method: Node<'t>, mut f: impl FnMut(Node<'t>)) {
    let mut cursor = method.walk();
    for list in method
        .children(&mut cursor)
        .filter(|c| c.kind() == "attribute_list")
    {
        visit(list, |n| {
            if n.kind() == "attribute" {
                f(n);
            }
        });
    }
}

/// `previous`, the node right before a method, is a doc comment with an
/// `@test` tag.
fn has_test_tag(previous: Option<Node<'_>>, source: &str) -> bool {
    let Some(previous) = previous.filter(|p| p.kind() == "comment") else {
        return false;
    };
    let comment = text(previous, source);
    comment.match_indices("@test").any(|(at, tag)| {
        !comment[at + tag.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// A call on `$this` in a test case: `assert*`, the `expectException*` family,
/// `fail`, and the mock builders.
fn this_call(name: &str, found: &mut Found, offset: usize) {
    if let Some(assertion) = assertion(name) {
        found.assertion_at(assertion, offset);
    } else if name.starts_with("expectException") {
        found.assertion_at(Assertion::Throws, offset);
    } else if matches!(
        name,
        "createMock" | "createStub" | "createConfiguredMock" | "getMockBuilder"
    ) {
        found.mock(MockLibrary::PhpunitMock, 1);
    } else if name == "prophesize" {
        found.mock(MockLibrary::Prophecy, 1);
    }
}

/// The PHPUnit `assert*` methods by name. Any other `assert*` is `other`.
fn assertion(name: &str) -> Option<Assertion> {
    Some(match name {
        "assertEquals"
        | "assertEqualsCanonicalizing"
        | "assertEqualsIgnoringCase"
        | "assertEqualsWithDelta" => Assertion::Equal,
        "assertNotEquals" => Assertion::NotEqual,
        "assertSame" => Assertion::Same,
        "assertNotSame" => Assertion::NotSame,
        "assertTrue" => Assertion::True,
        "assertFalse" => Assertion::False,
        "assertNull" => Assertion::Null,
        "assertNotNull" => Assertion::NotNull,
        "assertContains"
        | "assertStringContainsString"
        | "assertStringContainsStringIgnoringCase"
        | "assertArrayHasKey" => Assertion::Contains,
        "assertThat" => Assertion::Fluent,
        "fail" => Assertion::Fail,
        n if n.starts_with("assert") => Assertion::Other,
        _ => return None,
    })
}
