//! Java: JUnit 4, JUnit 5 and TestNG, Mockito, EasyMock and PowerMock,
//! Selenium and Playwright.

use tree_sitter::Node;

use super::{in_namespace, text, visit, Found};
use crate::report::{Assertion, E2eFramework, MockLibrary, TestFramework};

/// Annotations that make a method a test.
const TEST_ANNOTATIONS: &[&str] = &[
    "Test",
    "ParameterizedTest",
    "RepeatedTest",
    "TestFactory",
    "TestTemplate",
    "Theory",
];

/// The annotations only JUnit 5 has.
const JUNIT5_ANNOTATIONS: &[&str] = &[
    "ParameterizedTest",
    "RepeatedTest",
    "TestFactory",
    "TestTemplate",
];

#[derive(Default)]
struct Imports {
    junit4: bool,
    junit5: bool,
    testng: bool,
}

pub(super) fn read(root: Node<'_>, source: &str, found: &mut Found) {
    let imports = read_imports(root, source, found);
    visit(root, |node| match node.kind() {
        "method_declaration" => {
            if let Some((framework, skipped)) = test_method(node, source, &imports) {
                let body = body_range(node);
                if skipped {
                    found.skipped_function(framework, body);
                } else {
                    found.function_at(framework, body);
                }
            }
        }
        "method_invocation" => {
            if let Some(name) = node.child_by_field_name("name") {
                if let Some(assertion) = assertion(text(name, source)) {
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
        if statement.kind() != "import_declaration" {
            continue;
        }
        let raw = text(statement, source);
        let path = raw
            .trim()
            .trim_start_matches("import")
            .trim()
            .trim_start_matches("static")
            .trim()
            .trim_end_matches(';')
            .trim();
        if in_namespace(path, "org.junit.jupiter") {
            imports.junit5 = true;
            found.framework(TestFramework::Junit5, 1);
        } else if in_namespace(path, "org.junit") {
            imports.junit4 = true;
            found.framework(TestFramework::Junit4, 1);
        } else if in_namespace(path, "org.testng") {
            imports.testng = true;
            found.framework(TestFramework::Testng, 1);
        } else if in_namespace(path, "org.mockito") {
            found.mock(MockLibrary::Mockito, 1);
        } else if in_namespace(path, "org.easymock") {
            found.mock(MockLibrary::Easymock, 1);
        } else if in_namespace(path, "org.powermock") {
            found.mock(MockLibrary::Powermock, 1);
        } else if in_namespace(path, "org.openqa.selenium") {
            found.e2e(E2eFramework::Selenium, 1);
        } else if in_namespace(path, "com.microsoft.playwright") {
            found.e2e(E2eFramework::Playwright, 1);
        }
    }
    imports
}

fn body_range(node: Node<'_>) -> std::ops::Range<usize> {
    node.child_by_field_name("body")
        .map_or_else(|| node.byte_range(), |body| body.byte_range())
}

/// The framework of a method that carries a test annotation, once however many
/// it carries, and whether the annotations disable it (`@Disabled`, `@Ignore`,
/// `@Test(enabled = false)`).
fn test_method(method: Node<'_>, source: &str, imports: &Imports) -> Option<(TestFramework, bool)> {
    let mut cursor = method.walk();
    let modifiers = method
        .children(&mut cursor)
        .find(|c| c.kind() == "modifiers")?;
    let mut inner = modifiers.walk();
    let annotations: Vec<(&str, String)> = modifiers
        .children(&mut inner)
        .filter(|c| matches!(c.kind(), "marker_annotation" | "annotation"))
        .filter_map(|a| {
            let name = a.child_by_field_name("name")?;
            let name = text(name, source);
            Some((
                name.rsplit('.').next().unwrap_or(name).trim(),
                text(a, source)
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect(),
            ))
        })
        .collect();
    let annotation = annotations
        .iter()
        .find(|(name, _)| TEST_ANNOTATIONS.contains(name))
        .map(|(name, _)| *name)?;
    let skipped = annotations
        .iter()
        .any(|(name, raw)| matches!(*name, "Disabled" | "Ignore") || raw.contains("enabled=false"));
    let framework = if imports.testng {
        TestFramework::Testng
    } else if imports.junit5 || JUNIT5_ANNOTATIONS.contains(&annotation) {
        TestFramework::Junit5
    } else if imports.junit4 || annotation == "Theory" {
        TestFramework::Junit4
    } else {
        TestFramework::Other
    };
    Some((framework, skipped))
}

/// The closed list of JUnit and TestNG assertion calls, by method name. Static
/// imports and `Assert.`/`Assertions.` receivers read the same.
fn assertion(name: &str) -> Option<Assertion> {
    Some(match name {
        "assertEquals" | "assertArrayEquals" | "assertIterableEquals" => Assertion::Equal,
        "assertNotEquals" => Assertion::NotEqual,
        "assertTrue" => Assertion::True,
        "assertFalse" => Assertion::False,
        "assertNull" => Assertion::Null,
        "assertNotNull" => Assertion::NotNull,
        "assertSame" => Assertion::Same,
        "assertNotSame" => Assertion::NotSame,
        "assertThrows" | "assertThrowsExactly" | "expectThrows" => Assertion::Throws,
        "assertThat" => Assertion::Fluent,
        "fail" => Assertion::Fail,
        "assertAll"
        | "assertTimeout"
        | "assertTimeoutPreemptively"
        | "assertDoesNotThrow"
        | "assertInstanceOf"
        | "assertLinesMatch" => Assertion::Other,
        _ => return None,
    })
}
