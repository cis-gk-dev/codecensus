//! JavaScript and TypeScript: Jest, Vitest and Mocha (`it` and `test` calls,
//! `expect` and `assert`), Jest, Vitest and Sinon mocks, Cypress, Playwright
//! and Selenium. A runner is named by an import or by a `jest.` or `vi.`
//! call; a file with neither keeps its tests under `other`.

use serde_json::Value;
use tree_sitter::Node;

use super::{text, visit, Found};
use crate::report::{Assertion, E2eFramework, MockLibrary, TestFramework};

#[derive(Default)]
struct Runner {
    vitest: bool,
    jest: bool,
    mocha: bool,
}

impl Runner {
    fn framework(&self) -> TestFramework {
        if self.vitest {
            TestFramework::Vitest
        } else if self.jest {
            TestFramework::Jest
        } else if self.mocha {
            TestFramework::Mocha
        } else {
            TestFramework::Other
        }
    }
}

/// The package a module specifier names: `@jest/globals/x` is `@jest/globals`.
fn package_of(specifier: &str) -> &str {
    let mut parts = specifier.splitn(3, '/');
    let first = parts.next().unwrap_or("");
    if first.starts_with('@') {
        let end = first.len() + 1 + parts.next().map_or(0, str::len);
        &specifier[..end.min(specifier.len())]
    } else {
        first
    }
}

pub(super) fn read(root: Node<'_>, source: &str, found: &mut Found) {
    let mut runner = Runner::default();
    let mut specifiers = Vec::new();
    visit(root, |node| match node.kind() {
        "import_statement" => {
            if let Some(from) = node.child_by_field_name("source") {
                specifiers.push(string_value(text(from, source)).to_string());
            }
        }
        "call_expression" => {
            if let Some(specifier) = require_specifier(node, source) {
                specifiers.push(specifier.to_string());
            }
            match object_call(node, source) {
                Some(("jest", member)) => {
                    runner.jest = true;
                    found.framework(TestFramework::Jest, 1);
                    if matches!(member, "mock" | "doMock" | "fn" | "spyOn") {
                        found.mock(MockLibrary::JestMock, 1);
                    }
                }
                Some(("vi", member)) => {
                    runner.vitest = true;
                    found.framework(TestFramework::Vitest, 1);
                    if matches!(member, "mock" | "doMock" | "fn" | "spyOn") {
                        found.mock(MockLibrary::VitestMock, 1);
                    }
                }
                Some(("cy", _)) => found.e2e(E2eFramework::Cypress, 1),
                _ => {}
            }
        }
        _ => {}
    });
    for specifier in &specifiers {
        let package = package_of(specifier);
        match package {
            "vitest" => {
                runner.vitest = true;
                found.framework(TestFramework::Vitest, 1);
            }
            "mocha" => {
                runner.mocha = true;
                found.framework(TestFramework::Mocha, 1);
            }
            "@testing-library/jest-dom" => {
                runner.jest = true;
                found.framework(TestFramework::Jest, 1);
            }
            p if p.starts_with("@jest/") => {
                runner.jest = true;
                found.framework(TestFramework::Jest, 1);
            }
            "sinon" => found.mock(MockLibrary::Sinon, 1),
            "cypress" => found.e2e(E2eFramework::Cypress, 1),
            "@playwright/test" | "playwright" | "playwright-core" => {
                found.e2e(E2eFramework::Playwright, 1);
            }
            "selenium-webdriver" => found.e2e(E2eFramework::Selenium, 1),
            _ => {}
        }
    }
    let framework = runner.framework();
    visit(root, |node| {
        if node.kind() != "call_expression" {
            return;
        }
        if let Some(kind) = test_call_kind(node, source) {
            let body = node.byte_range();
            match kind {
                TestCall::Normal => found.function_at(framework, body),
                TestCall::Skipped => found.skipped_function(framework, body),
                TestCall::Focused => found.focused_function(framework, body),
            }
        }
        if let Some(assertion) = assertion(node, source) {
            found.assertion_at(assertion, node.start_byte());
        }
    });
}

/// How a JS/TS test call is marked.
#[derive(Clone, Copy)]
enum TestCall {
    Normal,
    Skipped,
    Focused,
}

/// The text of a string literal without its quotes.
fn string_value(literal: &str) -> &str {
    literal.trim_matches(['"', '\'', '`'])
}

/// `require('x')`: the specifier.
fn require_specifier<'a>(call: Node<'_>, source: &'a str) -> Option<&'a str> {
    let function = call.child_by_field_name("function")?;
    if function.kind() != "identifier" || text(function, source) != "require" {
        return None;
    }
    let arguments = call.child_by_field_name("arguments")?;
    let first = arguments.named_child(0)?;
    (first.kind() == "string").then(|| string_value(text(first, source)))
}

/// `object.member(...)` with an identifier object: `(object, member)`.
fn object_call<'a>(call: Node<'_>, source: &'a str) -> Option<(&'a str, &'a str)> {
    let function = call.child_by_field_name("function")?;
    if function.kind() != "member_expression" {
        return None;
    }
    let object = function.child_by_field_name("object")?;
    let property = function.child_by_field_name("property")?;
    (object.kind() == "identifier").then(|| (text(object, source), text(property, source)))
}

fn first_argument_is_title(call: Node<'_>) -> bool {
    call.child_by_field_name("arguments").is_some_and(|args| {
        args.named_child_count() >= 2
            && args
                .named_child(0)
                .is_some_and(|a| matches!(a.kind(), "string" | "template_string"))
    })
}

/// `it('...', fn)`, `test('...', fn)`, `xit(...)`, `it.only(...)`,
/// `test.skip(...)`, `it.concurrent(...)` and `it.each(table)('...', fn)`.
fn test_call_kind(call: Node<'_>, source: &str) -> Option<TestCall> {
    let function = call.child_by_field_name("function")?;
    let is_runner = |name: &str| matches!(name, "it" | "test");
    if !first_argument_is_title(call) {
        return None;
    }
    match function.kind() {
        "identifier" => match text(function, source) {
            "it" | "test" => Some(TestCall::Normal),
            "xit" | "xtest" => Some(TestCall::Skipped),
            "fit" | "ftest" => Some(TestCall::Focused),
            _ => None,
        },
        "member_expression" => {
            let object = function.child_by_field_name("object")?;
            let property = function.child_by_field_name("property")?;
            if object.kind() != "identifier" || !is_runner(text(object, source)) {
                return None;
            }
            match text(property, source) {
                "skip" => Some(TestCall::Skipped),
                "only" => Some(TestCall::Focused),
                "concurrent" | "failing" => Some(TestCall::Normal),
                _ => None,
            }
        }
        "call_expression" => {
            matches!(object_call(function, source), Some((o, "each")) if is_runner(o))
                .then_some(TestCall::Normal)
        }
        _ => None,
    }
}

/// `expect(...)` and `assert.x(...)`, `assert(...)`.
fn assertion(call: Node<'_>, source: &str) -> Option<Assertion> {
    let function = call.child_by_field_name("function")?;
    if function.kind() == "identifier" {
        return match text(function, source) {
            "expect" => Some(Assertion::Fluent),
            "assert" => Some(Assertion::True),
            _ => None,
        };
    }
    let (object, member) = object_call(call, source)?;
    if object != "assert" {
        return None;
    }
    Some(match member {
        "equal" | "strictEqual" | "deepEqual" | "deepStrictEqual" | "isEqual" => Assertion::Equal,
        "notEqual" | "notStrictEqual" | "notDeepEqual" | "notDeepStrictEqual" => {
            Assertion::NotEqual
        }
        "ok" | "isTrue" => Assertion::True,
        "isFalse" | "notOk" => Assertion::False,
        "isNull" => Assertion::Null,
        "isNotNull" => Assertion::NotNull,
        "throws" | "doesNotThrow" | "rejects" | "doesNotReject" | "Throw" => Assertion::Throws,
        "include" | "includes" => Assertion::Contains,
        "fail" => Assertion::Fail,
        _ => Assertion::Other,
    })
}

/// The test tools a `package.json` declares, as one piece of evidence each.
pub(super) fn read_package(text: &str, found: &mut Found) {
    let Ok(Value::Object(package)) = serde_json::from_str::<Value>(text) else {
        return;
    };
    for section in ["dependencies", "devDependencies", "peerDependencies"] {
        let Some(Value::Object(dependencies)) = package.get(section) else {
            continue;
        };
        for name in dependencies.keys() {
            match name.as_str() {
                "jest" | "ts-jest" | "babel-jest" => found.framework(TestFramework::Jest, 1),
                n if n.starts_with("@jest/") => found.framework(TestFramework::Jest, 1),
                "vitest" => found.framework(TestFramework::Vitest, 1),
                "mocha" => found.framework(TestFramework::Mocha, 1),
                "sinon" => found.mock(MockLibrary::Sinon, 1),
                "cypress" => found.e2e(E2eFramework::Cypress, 1),
                "playwright" | "playwright-core" | "@playwright/test" => {
                    found.e2e(E2eFramework::Playwright, 1);
                }
                "selenium-webdriver" => found.e2e(E2eFramework::Selenium, 1),
                _ => {}
            }
        }
    }
}
