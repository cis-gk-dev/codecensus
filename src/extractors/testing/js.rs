//! JavaScript and TypeScript: Jest, Vitest and Mocha (`it` and `test` calls,
//! `expect` and `assert`), Jest, Vitest and Sinon mocks, Cypress, Playwright
//! and Selenium. A runner is named by an import or by a `jest.` or `vi.`
//! call; a file with neither keeps its tests under `other`.
//!
//! A test inside a skipped suite is skipped. A test is conditionally skipped
//! when its call, its suite or the name it is declared with is decided by a
//! condition: `skipIf`, `runIf`, `cond ? it : it.skip`, a `skip` option that is
//! an expression, or a skip that stands in an `if`. A suite helper of another
//! file is not followed: its guard counts where it is written, its tests do not.

use std::collections::HashMap;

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
    read_tests(root, source, runner.framework(), found);
}

/// Counts tests, assertions and conditional skips. A test takes the marks of
/// the suites around it.
fn read_tests(root: Node<'_>, source: &str, framework: TestFramework, found: &mut Found) {
    let mut aliases = Aliases::new();
    visit(root, |node| {
        if node.kind() == "variable_declarator" {
            let name = node.child_by_field_name("name");
            let value = node.child_by_field_name("value");
            if let (Some(name), Some(value)) = (name, value) {
                if let Some(runner) = test_runner(value, source, &aliases) {
                    aliases.insert(text(name, source).to_string(), runner);
                }
            }
        }
    });
    let mut stack = vec![(root, Marks::default(), false)];
    while let Some((node, around, in_branch)) = stack.pop() {
        let mut inside = around;
        if is_guard(node, source, &aliases) {
            found.conditional_skips += 1;
        }
        if node.kind() == "call_expression" {
            let title = first_argument_is_title(node);
            let runner = node
                .child_by_field_name("function")
                .and_then(|function| test_runner(function, source, &aliases))
                .filter(|_| title);
            if let Some(runner) = runner {
                let mut marks = runner.marks;
                match skip_option(node, source) {
                    Some(SkipOption::Always) => marks.skipped = true,
                    Some(SkipOption::Conditional) => {
                        found.conditional_skips += 1;
                        marks.conditional = true;
                    }
                    None => {}
                }
                if in_branch && marks.skipped {
                    found.conditional_skips += 1;
                    marks.skipped = false;
                    marks.conditional = true;
                }
                inside = around.and(marks);
                if !runner.suite {
                    let body = node.byte_range();
                    if inside.skipped {
                        found.skipped_function(framework, body);
                    } else if inside.focused {
                        found.focused_function(framework, body);
                    } else {
                        found.function_at(framework, body);
                    }
                    found.conditionally_skipped += u64::from(inside.conditional && !inside.skipped);
                }
            }
            if let Some(assertion) = assertion(node, source) {
                found.assertion_at(assertion, node.start_byte());
            }
        }
        let in_branch = in_branch || node.kind() == "if_statement";
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev().map(|c| (c, inside, in_branch)));
    }
}

/// How a test or a suite is marked.
#[derive(Clone, Copy, Default)]
struct Marks {
    skipped: bool,
    focused: bool,
    /// Skipped or run by a condition.
    conditional: bool,
}

impl Marks {
    fn and(self, other: Self) -> Self {
        Self {
            skipped: self.skipped || other.skipped,
            // A focused suite is not a focused test.
            focused: other.focused,
            conditional: self.conditional || other.conditional,
        }
    }
}

/// What an expression that is called to declare a test or a suite is.
#[derive(Clone, Copy)]
struct TestRunner {
    suite: bool,
    marks: Marks,
}

/// Names a file binds to a runner: `const dbTest = hasDb ? test : test.skip`.
type Aliases = HashMap<String, TestRunner>;

/// Links read in one runner expression: `test.describe.concurrent.each(t)`
/// has four. A longer chain is not a test declaration.
const MAX_CHAIN: usize = 16;

/// The runner an expression names: `it`, `test.only`, `describe.skip`,
/// `it.skipIf(cond)`, `it.each(table)`, or one of two by a condition,
/// `cond ? describe : describe.skip`.
fn test_runner(node: Node<'_>, source: &str, aliases: &Aliases) -> Option<TestRunner> {
    let node = if node.kind() == "parenthesized_expression" {
        node.named_child(0)?
    } else {
        node
    };
    if node.kind() != "ternary_expression" {
        return named_runner(node, source, aliases);
    }
    let branch = |field| named_runner(node.child_by_field_name(field)?, source, aliases);
    let (yes, no) = (branch("consequence")?, branch("alternative")?);
    let mut runner = yes;
    runner.marks.skipped = yes.marks.skipped && no.marks.skipped;
    runner.marks.conditional =
        yes.marks.conditional || no.marks.conditional || yes.marks.skipped != no.marks.skipped;
    Some(runner)
}

/// The runner a chain of members and calls on a name gives.
fn named_runner(node: Node<'_>, source: &str, aliases: &Aliases) -> Option<TestRunner> {
    let mut suite = false;
    let mut marks = Marks::default();
    let mut current = node;
    for _ in 0..MAX_CHAIN {
        let (link, is_call) = match current.kind() {
            "member_expression" => (current, false),
            "call_expression" => (current.child_by_field_name("function")?, true),
            "identifier" => {
                let mut runner = base_runner(text(current, source), aliases)?;
                runner.suite |= suite;
                runner.marks.skipped |= marks.skipped;
                runner.marks.focused |= marks.focused;
                runner.marks.conditional |= marks.conditional;
                return Some(runner);
            }
            _ => return None,
        };
        match (text(link.child_by_field_name("property")?, source), is_call) {
            ("skipIf" | "runIf", true) => marks.conditional = true,
            ("each" | "for", true) => {}
            ("skip" | "fixme", false) => marks.skipped = true,
            ("only", false) => marks.focused = true,
            ("describe", false) => suite = true,
            ("concurrent" | "sequential" | "parallel" | "serial" | "failing" | "fails", false) => {}
            _ => return None,
        }
        current = link.child_by_field_name("object")?;
    }
    None
}

fn base_runner(name: &str, aliases: &Aliases) -> Option<TestRunner> {
    if let Some(alias) = aliases.get(name) {
        return Some(*alias);
    }
    let (suite, skipped, focused) = match name {
        "it" | "test" => (false, false, false),
        "xit" | "xtest" => (false, true, false),
        "fit" | "ftest" => (false, false, true),
        "describe" | "suite" => (true, false, false),
        "xdescribe" => (true, true, false),
        "fdescribe" => (true, false, true),
        _ => return None,
    };
    Some(TestRunner {
        suite,
        marks: Marks {
            skipped,
            focused,
            conditional: false,
        },
    })
}

/// A place where the code decides whether tests run: `it.skipIf(...)`,
/// `it.runIf(...)`, `cond ? it : it.skip`, and Playwright's
/// `test.skip(cond, 'reason')`.
fn is_guard(node: Node<'_>, source: &str, aliases: &Aliases) -> bool {
    match node.kind() {
        "ternary_expression" => {
            test_runner(node, source, aliases).is_some_and(|r| r.marks.conditional)
        }
        "call_expression" => {
            let Some(function) = node.child_by_field_name("function") else {
                return false;
            };
            let field = |name| function.child_by_field_name(name);
            let (Some(object), Some(property)) = (field("object"), field("property")) else {
                return false;
            };
            let declares = || test_runner(object, source, aliases).is_some();
            match text(property, source) {
                "skipIf" | "runIf" => declares(),
                "skip" | "fixme" => {
                    let first = node
                        .child_by_field_name("arguments")
                        .and_then(|args| args.named_child(0));
                    let is_condition = first.is_some_and(|a| {
                        !matches!(a.kind(), "string" | "template_string" | "true" | "comment")
                    });
                    // `describe.skip(name, fn)` in a helper has a title too.
                    let has_body = node
                        .child_by_field_name("arguments")
                        .and_then(|args| args.named_child(1))
                        .is_some_and(|a| !matches!(a.kind(), "string" | "template_string"));
                    is_condition && !has_body && declares()
                }
                _ => false,
            }
        }
        _ => false,
    }
}

enum SkipOption {
    Always,
    Conditional,
}

/// The `skip` of an options object: `test('...', { skip: !ready }, fn)`.
fn skip_option(call: Node<'_>, source: &str) -> Option<SkipOption> {
    let arguments = call.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let options = arguments
        .named_children(&mut cursor)
        .find(|a| a.kind() == "object")?;
    let mut cursor = options.walk();
    let pair = options.named_children(&mut cursor).find(|p| {
        p.child_by_field_name("key")
            .is_some_and(|key| text(key, source) == "skip")
    })?;
    match pair.child_by_field_name("value")?.kind() {
        "true" | "string" | "template_string" => Some(SkipOption::Always),
        "false" | "undefined" | "null" => None,
        _ => Some(SkipOption::Conditional),
    }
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
