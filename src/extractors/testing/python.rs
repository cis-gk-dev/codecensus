//! Python: pytest and unittest, `unittest.mock` and pytest-mock, Selenium and
//! Playwright.
//!
//! A test function is a `def` whose name starts with `test`, directly in the
//! module or in a class and not inside another function (a helper defined in a
//! test is not a test). It belongs to `unittest` when its class has a base
//! named `*TestCase` (`unittest.TestCase`, `IsolatedAsyncioTestCase`, Django's
//! `TestCase`), and to `pytest` otherwise, which is how pytest collects module
//! functions and `Test*` classes.
//!
//! An assertion is a bare `assert`, read by its expression (`assert a == b` is
//! `equal`, `assert x is None` is `null`, `assert not x` is `false`, any other
//! expression is `true`), a `self.assert*` call of `unittest`, `self.fail`,
//! and `pytest.raises`, `pytest.warns` and `pytest.fail`.
//!
//! A mock is an import of `unittest.mock` (or the `mock` backport), an import
//! of `pytest_mock`, or a parameter named `mocker`.

use tree_sitter::Node;

use super::{text, Found};
use crate::report::{Assertion, E2eFramework, MockLibrary, TestFramework};

/// Where a node sits: inside a `unittest` class, or inside a function.
#[derive(Clone, Copy, Default)]
struct Context {
    unittest_class: bool,
    in_function: bool,
    /// Inside a class or module that a condition skips.
    conditional: bool,
}

pub(super) fn read(root: Node<'_>, source: &str, found: &mut Found) {
    let mut context = Context::default();
    if module_guard(root, source) {
        found.conditional_skips += 1;
        context.conditional = true;
    }
    let mut stack = vec![(root, context)];
    while let Some((node, context)) = stack.pop() {
        let mut inner = context;
        match node.kind() {
            "import_statement" => import(node, source, found),
            "import_from_statement" => import_from(node, source, found),
            "decorator" if decorator_skip(node, source) == Some(Skip::Conditional) => {
                found.conditional_skips += 1;
            }
            "class_definition" => {
                inner = Context {
                    unittest_class: has_test_case_base(node, source),
                    in_function: false,
                    conditional: context.conditional || decorated(node, source, Skip::Conditional),
                };
            }
            "function_definition" => {
                if !context.in_function
                    && node
                        .child_by_field_name("name")
                        .is_some_and(|n| text(n, source).starts_with("test"))
                {
                    let framework = if context.unittest_class {
                        TestFramework::Unittest
                    } else {
                        TestFramework::Pytest
                    };
                    let body = node
                        .child_by_field_name("body")
                        .map_or_else(|| node.byte_range(), |b| b.byte_range());
                    if python_skipped(node, source) {
                        found.skipped_function(framework, body);
                    } else {
                        found.function_at(framework, body);
                        found.conditionally_skipped += u64::from(
                            context.conditional || decorated(node, source, Skip::Conditional),
                        );
                    }
                }
                if has_mocker_parameter(node, source) {
                    found.mock(MockLibrary::PytestMock, 1);
                }
                inner.in_function = true;
            }
            "assert_statement" => {
                if let Some(assertion) = bare_assert(node) {
                    found.assertion_at(assertion, node.start_byte());
                }
            }
            "call" => {
                if let Some(assertion) = call_assertion(node, source) {
                    found.assertion_at(assertion, node.start_byte());
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev().map(|c| (c, inner)));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Skip {
    Always,
    Conditional,
}

/// `skipif` (pytest), `skipIf` and `skipUnless` (unittest) are conditions.
fn is_condition(marker: &str) -> bool {
    ["skipif", "skipIf", "skipUnless"]
        .iter()
        .any(|name| marker.contains(name))
}

fn decorator_skip(decorator: Node<'_>, source: &str) -> Option<Skip> {
    let marker = text(decorator, source);
    if is_condition(marker) {
        Some(Skip::Conditional)
    } else {
        marker.contains("skip").then_some(Skip::Always)
    }
}

/// Whether a decorator of the function or class skips it that way.
fn decorated(definition: Node<'_>, source: &str, skip: Skip) -> bool {
    let Some(parent) = definition
        .parent()
        .filter(|p| p.kind() == "decorated_definition")
    else {
        return false;
    };
    let mut cursor = parent.walk();
    let found = parent
        .children(&mut cursor)
        .any(|c| c.kind() == "decorator" && decorator_skip(c, source) == Some(skip));
    found
}

/// A module's `pytestmark = pytest.mark.skipif(...)`.
fn module_guard(root: Node<'_>, source: &str) -> bool {
    let mut cursor = root.walk();
    let found = root.children(&mut cursor).any(|statement| {
        let statement = text(statement, source);
        statement.starts_with("pytestmark") && is_condition(statement)
    });
    found
}

/// Whether a decorator or the body skips a test: `@pytest.mark.skip`,
/// `@unittest.skip`, or `skipTest(`/`pytest.skip(`.
fn python_skipped(function: Node<'_>, source: &str) -> bool {
    if decorated(function, source, Skip::Always) {
        return true;
    }
    let body = function
        .child_by_field_name("body")
        .map_or("", |b| text(b, source));
    body.contains("skipTest(") || body.contains("pytest.skip(")
}

/// `module.name` of a `dotted_name` or the name an `aliased_import` imports.
fn imported_name<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    match node.kind() {
        "aliased_import" => node
            .child_by_field_name("name")
            .map_or("", |n| text(n, source)),
        _ => text(node, source),
    }
}

fn is_module(name: &str, module: &str) -> bool {
    name == module
        || name
            .strip_prefix(module)
            .is_some_and(|rest| rest.starts_with('.'))
}

/// What importing the module `name` shows. `names` are the members a `from`
/// import brings in (empty for a plain `import`).
fn module_evidence(name: &str, names: &[&str], found: &mut Found) {
    if is_module(name, "pytest") {
        found.framework(TestFramework::Pytest, 1);
    } else if is_module(name, "unittest.mock")
        || is_module(name, "mock")
        || (name == "unittest" && !names.is_empty() && names.iter().all(|n| *n == "mock"))
    {
        found.mock(MockLibrary::UnittestMock, 1);
    } else if is_module(name, "unittest") {
        found.framework(TestFramework::Unittest, 1);
    } else if is_module(name, "pytest_mock") {
        found.mock(MockLibrary::PytestMock, 1);
    } else if is_module(name, "selenium") {
        found.e2e(E2eFramework::Selenium, 1);
    } else if is_module(name, "playwright") || is_module(name, "pytest_playwright") {
        found.e2e(E2eFramework::Playwright, 1);
    }
}

fn import(node: Node<'_>, source: &str, found: &mut Found) {
    let mut cursor = node.walk();
    for name in node.children_by_field_name("name", &mut cursor) {
        module_evidence(imported_name(name, source), &[], found);
    }
}

fn import_from(node: Node<'_>, source: &str, found: &mut Found) {
    let Some(module) = node.child_by_field_name("module_name") else {
        return;
    };
    let mut cursor = node.walk();
    let names: Vec<&str> = node
        .children_by_field_name("name", &mut cursor)
        .map(|n| imported_name(n, source))
        .collect();
    module_evidence(text(module, source), &names, found);
}

/// A base class named `*TestCase`: `TestCase`, `unittest.TestCase`,
/// `django.test.TestCase`, `IsolatedAsyncioTestCase`.
fn has_test_case_base(class: Node<'_>, source: &str) -> bool {
    let Some(bases) = class.child_by_field_name("superclasses") else {
        return false;
    };
    let mut cursor = bases.walk();
    let found = bases
        .children(&mut cursor)
        .filter(|b| matches!(b.kind(), "identifier" | "attribute"))
        .any(|b| {
            let last = if b.kind() == "attribute" {
                b.child_by_field_name("attribute")
            } else {
                Some(b)
            };
            last.is_some_and(|l| text(l, source).ends_with("TestCase"))
        });
    found
}

/// A parameter called `mocker`: the pytest-mock fixture.
fn has_mocker_parameter(function: Node<'_>, source: &str) -> bool {
    let Some(parameters) = function.child_by_field_name("parameters") else {
        return false;
    };
    let mut cursor = parameters.walk();
    let found = parameters.children(&mut cursor).any(|p| {
        let name = match p.kind() {
            "identifier" => Some(p),
            "typed_parameter" => p.named_child(0),
            "default_parameter" | "typed_default_parameter" => p.child_by_field_name("name"),
            _ => None,
        };
        name.is_some_and(|n| n.kind() == "identifier" && text(n, source) == "mocker")
    });
    found
}

/// A bare `assert`, by the kind of check its expression makes.
fn bare_assert(statement: Node<'_>) -> Option<Assertion> {
    let expression = statement.named_child(0)?;
    Some(match expression.kind() {
        "not_operator" => Assertion::False,
        "comparison_operator" => {
            let operator = expression.child_by_field_name("operators")?;
            let against_none = expression
                .named_child(1)
                .is_some_and(|right| right.kind() == "none");
            match operator.kind() {
                "==" => Assertion::Equal,
                "!=" | "<>" => Assertion::NotEqual,
                "is" if against_none => Assertion::Null,
                "is" => Assertion::Same,
                "is not" if against_none => Assertion::NotNull,
                "is not" => Assertion::NotSame,
                "in" => Assertion::Contains,
                "not in" => Assertion::Other,
                _ => Assertion::True,
            }
        }
        _ => Assertion::True,
    })
}

/// The assertion a call makes, by the method it calls.
fn call_assertion(call: Node<'_>, source: &str) -> Option<Assertion> {
    let callee = call.child_by_field_name("function")?;
    if callee.kind() != "attribute" {
        return None;
    }
    let object = callee.child_by_field_name("object")?;
    let name = text(callee.child_by_field_name("attribute")?, source);
    let receiver = if object.kind() == "identifier" {
        text(object, source)
    } else {
        ""
    };
    match receiver {
        "pytest" => match name {
            "raises" | "warns" | "deprecated_call" => Some(Assertion::Throws),
            "fail" => Some(Assertion::Fail),
            _ => None,
        },
        "self" | "cls" if name == "fail" => Some(Assertion::Fail),
        _ => unittest_assertion(name),
    }
}

/// The `unittest.TestCase` assertion methods, by name.
fn unittest_assertion(name: &str) -> Option<Assertion> {
    Some(match name {
        "assertEqual"
        | "assertEquals"
        | "assertListEqual"
        | "assertDictEqual"
        | "assertSetEqual"
        | "assertTupleEqual"
        | "assertSequenceEqual"
        | "assertMultiLineEqual"
        | "assertCountEqual"
        | "assertAlmostEqual"
        | "assertAlmostEquals" => Assertion::Equal,
        "assertNotEqual" | "assertNotEquals" | "assertNotAlmostEqual" => Assertion::NotEqual,
        "assertTrue" => Assertion::True,
        "assertFalse" => Assertion::False,
        "assertIsNone" => Assertion::Null,
        "assertIsNotNone" => Assertion::NotNull,
        "assertIs" => Assertion::Same,
        "assertIsNot" => Assertion::NotSame,
        "assertRaises"
        | "assertRaisesRegex"
        | "assertRaisesMessage"
        | "assertWarns"
        | "assertWarnsRegex" => Assertion::Throws,
        "assertIn" => Assertion::Contains,
        "assertNotIn"
        | "assertIsInstance"
        | "assertNotIsInstance"
        | "assertRegex"
        | "assertNotRegex"
        | "assertGreater"
        | "assertGreaterEqual"
        | "assertLess"
        | "assertLessEqual"
        | "assertLogs"
        | "assertNoLogs" => Assertion::Other,
        _ => return None,
    })
}

/// What a dependency name in a manifest shows about testing: `pytest` and its
/// plugins, `mock`, `pytest-mock`, `selenium` and `playwright`. Names are
/// compared normalized: lower case, with `-`, `_` and `.` the same.
pub(super) fn read_dependency(name: &str, found: &mut Found) {
    let normal = name.to_ascii_lowercase().replace(['_', '.'], "-");
    match normal.as_str() {
        "pytest" => found.framework(TestFramework::Pytest, 1),
        "pytest-mock" => found.mock(MockLibrary::PytestMock, 1),
        "mock" => found.mock(MockLibrary::UnittestMock, 1),
        "selenium" => found.e2e(E2eFramework::Selenium, 1),
        "playwright" | "pytest-playwright" => found.e2e(E2eFramework::Playwright, 1),
        _ => {}
    }
}
