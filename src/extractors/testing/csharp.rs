//! C#: xUnit, NUnit and MSTest, Moq, NSubstitute and FakeItEasy, Selenium and
//! Playwright.

use tree_sitter::Node;

use super::{in_namespace, text, visit, Found};
use crate::report::{Assertion, E2eFramework, MockLibrary, TestFramework};

#[derive(Default)]
struct Usings {
    xunit: bool,
    nunit: bool,
}

pub(super) fn read(root: Node<'_>, source: &str, found: &mut Found) {
    let usings = read_usings(root, source, found);
    visit(root, |node| match node.kind() {
        "method_declaration" => {
            if let Some(framework) = test_method(node, source, &usings) {
                let body = node
                    .child_by_field_name("body")
                    .map_or_else(|| node.byte_range(), |b| b.byte_range());
                if is_disabled(node, source) {
                    found.skipped_function(framework, body);
                } else {
                    found.function_at(framework, body);
                }
            }
        }
        "invocation_expression" => {
            if let Some(assertion) = invocation(node, source) {
                found.assertion_at(assertion, node.start_byte());
            }
        }
        _ => {}
    });
}

fn read_usings(root: Node<'_>, source: &str, found: &mut Found) -> Usings {
    let mut usings = Usings::default();
    visit(root, |node| {
        if node.kind() != "using_directive" {
            return;
        }
        let raw = text(node, source);
        let name = raw
            .trim()
            .trim_start_matches("global")
            .trim()
            .trim_start_matches("using")
            .trim()
            .trim_start_matches("static")
            .trim()
            .trim_end_matches(';')
            .trim();
        if in_namespace(name, "Xunit") {
            usings.xunit = true;
            found.framework(TestFramework::Xunit, 1);
        } else if in_namespace(name, "NUnit.Framework") {
            usings.nunit = true;
            found.framework(TestFramework::Nunit, 1);
        } else if in_namespace(name, "Microsoft.VisualStudio.TestTools.UnitTesting") {
            found.framework(TestFramework::Mstest, 1);
        } else if in_namespace(name, "Moq") {
            found.mock(MockLibrary::Moq, 1);
        } else if in_namespace(name, "NSubstitute") {
            found.mock(MockLibrary::Nsubstitute, 1);
        } else if in_namespace(name, "FakeItEasy") {
            found.mock(MockLibrary::Fakeiteasy, 1);
        } else if in_namespace(name, "OpenQA.Selenium") {
            found.e2e(E2eFramework::Selenium, 1);
        } else if in_namespace(name, "Microsoft.Playwright") {
            found.e2e(E2eFramework::Playwright, 1);
        }
    });
    usings
}

/// The attribute names of a method, without `Attribute` and any qualifier.
fn attributes<'a>(method: Node<'_>, source: &'a str) -> Vec<&'a str> {
    let mut names = Vec::new();
    let mut cursor = method.walk();
    for list in method
        .children(&mut cursor)
        .filter(|c| c.kind() == "attribute_list")
    {
        let mut inner = list.walk();
        for attribute in list
            .children(&mut inner)
            .filter(|c| c.kind() == "attribute")
        {
            if let Some(name) = attribute.child_by_field_name("name") {
                let name = text(name, source);
                let name = name.rsplit('.').next().unwrap_or(name);
                names.push(name.strip_suffix("Attribute").unwrap_or(name));
            }
        }
    }
    names
}

/// Whether a test attribute disables the method: xUnit `Skip = ...`, NUnit
/// or MSTest `[Ignore]`.
fn is_disabled(method: Node<'_>, source: &str) -> bool {
    let mut cursor = method.walk();
    let lists: Vec<Node<'_>> = method
        .children(&mut cursor)
        .filter(|c| c.kind() == "attribute_list")
        .collect();
    lists.iter().any(|list| {
        let raw = text(*list, source);
        raw.to_ascii_lowercase().contains("skip") || raw.contains("Ignore")
    })
}

/// The framework of a method with a test attribute, once however many it has.
fn test_method(method: Node<'_>, source: &str, usings: &Usings) -> Option<TestFramework> {
    let mut framework = None;
    for name in attributes(method, source) {
        let found = match name {
            "Fact" => TestFramework::Xunit,
            "Theory" if usings.nunit && !usings.xunit => TestFramework::Nunit,
            "Theory" => TestFramework::Xunit,
            "Test" | "TestCase" | "TestCaseSource" => TestFramework::Nunit,
            "TestMethod" | "DataTestMethod" => TestFramework::Mstest,
            _ => continue,
        };
        framework.get_or_insert(found);
    }
    framework
}

/// An assertion call: `Assert.X(...)`, `CollectionAssert.X(...)` and the like,
/// or a FluentAssertions `.Should()`.
fn invocation(call: Node<'_>, source: &str) -> Option<Assertion> {
    let function = call.child_by_field_name("function")?;
    if function.kind() != "member_access_expression" {
        return None;
    }
    let name = text(function.child_by_field_name("name")?, source);
    let name = name.split('<').next().unwrap_or(name);
    let receiver = text(function.child_by_field_name("expression")?, source);
    if name == "Should" {
        return Some(Assertion::Fluent);
    }
    if !matches!(
        receiver,
        "Assert" | "CollectionAssert" | "StringAssert" | "FileAssert" | "DirectoryAssert"
    ) {
        return None;
    }
    Some(match name {
        "Equal" | "AreEqual" | "StrictEqual" | "Equivalent" | "AreEquivalent" => Assertion::Equal,
        "NotEqual" | "AreNotEqual" => Assertion::NotEqual,
        "True" | "IsTrue" => Assertion::True,
        "False" | "IsFalse" => Assertion::False,
        "Null" | "IsNull" => Assertion::Null,
        "NotNull" | "IsNotNull" => Assertion::NotNull,
        "Same" | "AreSame" => Assertion::Same,
        "NotSame" | "AreNotSame" => Assertion::NotSame,
        "Throws" | "ThrowsAsync" | "ThrowsAny" | "ThrowsAnyAsync" | "ThrowsExactly"
        | "ThrowsExactlyAsync" | "ThrowsException" | "Catch" | "CatchAsync" => Assertion::Throws,
        "Contains" | "DoesNotContain" => Assertion::Contains,
        "That" | "ThatAsync" => Assertion::Fluent,
        "Fail" | "Inconclusive" => Assertion::Fail,
        _ => Assertion::Other,
    })
}
