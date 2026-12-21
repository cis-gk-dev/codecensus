//! Dart and Flutter: `package:test`, `flutter_test` and `integration_test`,
//! Mockito and Mocktail. A test function is a `test`, `testWidgets` or
//! `blocTest` call with a string title. `expect`, `expectLater` and
//! `expectSync` are fluent assertions and `fail` is a failure. A `test` call
//! belongs to `flutter_test` when the file imports it, else to `test` when
//! the file imports that, else to `other`; `testWidgets` is always
//! `flutter_test`.

use tree_sitter::Node;

use super::{text, visit, Found};
use crate::extractors::yaml;
use crate::report::{Assertion, E2eFramework, MockLibrary, TestFramework};

/// The package a `package:` URI names, or `None` for any other URI.
fn package_of(uri: &str) -> Option<&str> {
    let rest = uri.strip_prefix("package:")?;
    Some(rest.split('/').next().unwrap_or(rest))
}

fn unquote(literal: &str) -> &str {
    literal
        .trim()
        .trim_start_matches(['r', 'R'])
        .trim_matches(['\'', '"'])
}

/// The arguments of a call that are not named: `test('x', () {})` has two.
fn positional<'t>(call: Node<'t>) -> Vec<Node<'t>> {
    let Some(arguments) = call.child_by_field_name("arguments") else {
        return Vec::new();
    };
    let mut cursor = arguments.walk();
    arguments
        .children(&mut cursor)
        .filter(|c| c.is_named() && c.kind() != "named_argument" && !c.kind().ends_with("comment"))
        .collect()
}

/// A test is `name(title, ...)` with a string title and, except for
/// `blocTest`, a body as second argument.
fn is_test_call(call: Node<'_>, name: &str) -> bool {
    let arguments = positional(call);
    let titled = arguments
        .first()
        .is_some_and(|title| title.kind() == "string_literal");
    titled && (name == "blocTest" || arguments.len() >= 2)
}

/// The test frameworks a package makes a file's `test` calls belong to.
pub(super) fn framework_of_package(package: &str) -> Option<TestFramework> {
    match package {
        "test" | "test_api" | "test_core" => Some(TestFramework::DartTest),
        "flutter_test" => Some(TestFramework::FlutterTest),
        _ => None,
    }
}

pub(super) fn read(root: Node<'_>, source: &str, found: &mut Found) {
    let mut packages = Vec::new();
    visit(root, |node| {
        if node.kind() == "import_specification" {
            if let Some(uri) = node.child_by_field_name("uri") {
                packages.push(text(uri, source).to_string());
            }
        }
    });
    let (mut flutter, mut dart) = (false, false);
    for uri in &packages {
        let uri = unquote(uri);
        let Some(package) = package_of(uri) else {
            continue;
        };
        match package {
            "mockito" => found.mock(MockLibrary::Mockito, 1),
            "mocktail" => found.mock(MockLibrary::Mocktail, 1),
            "integration_test" => found.e2e(E2eFramework::FlutterIntegrationTest, 1),
            other => {
                if let Some(framework) = framework_of_package(other) {
                    found.framework(framework, 1);
                    flutter |= framework == TestFramework::FlutterTest;
                    dart |= framework == TestFramework::DartTest;
                }
            }
        }
    }
    let runner = if flutter {
        TestFramework::FlutterTest
    } else if dart {
        TestFramework::DartTest
    } else {
        TestFramework::Other
    };
    visit(root, |node| {
        if node.kind() != "call_expression" {
            return;
        }
        let Some(function) = node.child_by_field_name("function") else {
            return;
        };
        if function.kind() != "identifier" {
            return;
        }
        let name = text(function, source);
        match name {
            "test" | "blocTest" if is_test_call(node, name) => {
                record(&mut *found, runner, node, source);
            }
            "testWidgets" if is_test_call(node, "testWidgets") => {
                record(&mut *found, TestFramework::FlutterTest, node, source);
            }
            "expect" | "expectLater" | "expectSync" => {
                found.assertion_at(Assertion::Fluent, node.start_byte());
            }
            "fail" => found.assertion_at(Assertion::Fail, node.start_byte()),
            _ => {}
        }
    });
}

/// Records one Dart test call; a `skip:` named argument marks it skipped.
fn record(found: &mut Found, framework: TestFramework, call: Node<'_>, source: &str) {
    let body = call.byte_range();
    let skipped = call
        .child_by_field_name("arguments")
        .is_some_and(|arguments| {
            let raw: String = text(arguments, source)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            raw.contains("skip:")
        });
    if skipped {
        found.skipped_function(framework, body);
    } else {
        found.function_at(framework, body);
    }
}

/// What a `pubspec.yaml` declares: the test and mocking packages under
/// `dependencies` and `dev_dependencies`.
pub(super) fn read_pubspec(text: &str, found: &mut Found) {
    for entry in yaml::entries(text) {
        let top_level_dependency = entry.parents.len() == 1
            && matches!(
                entry.parents[0].as_str(),
                "dependencies" | "dev_dependencies"
            );
        if !top_level_dependency || entry.key.is_empty() {
            continue;
        }
        match entry.key.as_str() {
            "mockito" => found.mock(MockLibrary::Mockito, 1),
            "mocktail" => found.mock(MockLibrary::Mocktail, 1),
            "integration_test" => found.e2e(E2eFramework::FlutterIntegrationTest, 1),
            other => {
                if let Some(framework) = framework_of_package(other) {
                    found.framework(framework, 1);
                }
            }
        }
    }
}
