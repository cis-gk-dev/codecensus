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
            if let Some(framework) = test_method(node, source, &imports) {
                found.function(framework);
            }
        }
        "method_invocation" => {
            if let Some(name) = node.child_by_field_name("name") {
                if let Some(assertion) = assertion(text(name, source)) {
                    found.assertion(assertion);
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

/// The framework of a method that carries a test annotation, once however many
/// it carries.
fn test_method(method: Node<'_>, source: &str, imports: &Imports) -> Option<TestFramework> {
    let mut cursor = method.walk();
    let modifiers = method
        .children(&mut cursor)
        .find(|c| c.kind() == "modifiers")?;
    let mut inner = modifiers.walk();
    let names: Vec<&str> = modifiers
        .children(&mut inner)
        .filter(|c| matches!(c.kind(), "marker_annotation" | "annotation"))
        .filter_map(|a| a.child_by_field_name("name"))
        .map(|n| {
            let name = text(n, source);
            name.rsplit('.').next().unwrap_or(name).trim()
        })
        .collect();
    let annotation = names.iter().find(|n| TEST_ANNOTATIONS.contains(n))?;
    Some(if imports.testng {
        TestFramework::Testng
    } else if imports.junit5 || JUNIT5_ANNOTATIONS.contains(annotation) {
        TestFramework::Junit5
    } else if imports.junit4 || *annotation == "Theory" {
        TestFramework::Junit4
    } else {
        TestFramework::Other
    })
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
