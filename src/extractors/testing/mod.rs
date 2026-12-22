//! Tests extractor: whether a verification oracle exists.
//!
//! One decision function, `role::role_of`, says which first-party source file
//! is test code. For a source language it asks [`is_test_file`], which goes by
//! file name and directory convention, and adds the directories of test data:
//!
//! - Java: a `test` directory (and no `main` one), or a class named `*Test`,
//!   `*Tests` or `*TestCase`.
//! - C#: a `test`, `tests`, `Tests` or `UnitTests` directory, or a class named
//!   `*Test` or `*Tests`.
//! - JavaScript and TypeScript, and component files: `*.test.*`, `*.spec.*`,
//!   `*.cy.*`, `*.e2e.*`, `*.e2e-spec.*`; a `__tests__`, `__mocks__` or
//!   `__fixtures__` directory; a `test`, `tests`, `e2e` or `cypress` directory
//!   that is not below a directory of pages, screens or features (an exam
//!   site's `app/tests/page.tsx` is product); or a test runner's helper by name
//!   (`test-utils`, `test-helpers`, `test-setup`, `setupTests`, `jest.setup`,
//!   `vitest.setup`).
//! - PHP: a `tests` or `Tests` directory, or a class named `*Test`.
//! - Dart and Flutter: a file named `*_test.dart`, or one under a `test`
//!   (outside `lib`), `integration_test` or `test_driver` directory.
//! - Swift: a file under a directory named `Tests` or ending in `Tests` or
//!   `Spec`, or named `*Tests`, `*Test` or `*Spec`.
//! - Python: `test_*.py`, `*_test.py`, `conftest.py`, or a file under a `tests`
//!   or `test` directory.
//!
//! - Rust: a file under a `tests` directory, or named `tests.rs`, `test.rs`,
//!   `*_tests.rs` or `*_test.rs`. Inline `#[cfg(test)]` modules and
//!   `#[test]` functions in other files are read too, and their lines count
//!   as test lines; see `rust.rs`.
//!
//! - Kotlin: a `test` directory (and no `main` one), an `androidTest`,
//!   `commonTest`, `jvmTest`, `iosTest` or `jsTest` source set directory, or
//!   a file named `*Test`, `*Tests` or `*Spec`.
//!
//! Test functions, assertions, frameworks, mocks and end-to-end tools are read
//! in test files only, from the syntax tree, so a name in a comment or a
//! string is not a hit. Every other first-party source file is production
//! code and contributes lines to the ratio. Frameworks and end-to-end tools
//! are also read from `package.json`, `pubspec.yaml`, `Cargo.toml` and from the config
//! files of Cypress and Playwright.
//!
//! Facts only: closed enums and counts. A test name is never read into the
//! Report.

use std::collections::BTreeMap;

use tree_sitter::Node;

use super::parse::{code_rows, is_source, source_language, source_trees};
use super::{component, role};
use crate::extract::{Extractor, Failure, FileInput, Scan};
use crate::report::{
    Assertion, CodeRole, E2eFramework, MockLibrary, Origin, Sections, SourceLanguage, TestFramework,
};

mod csharp;
mod dart;
mod java;
mod js;
mod kotlin;
mod php;
mod python;
mod rust;
mod swift;

pub struct TestingExtractor;

/// What one test file shows: counts by closed key.
#[derive(Default)]
pub(super) struct Found {
    frameworks: BTreeMap<TestFramework, u64>,
    functions: BTreeMap<TestFramework, u64>,
    skipped: u64,
    focused: u64,
    /// Places where a condition decides whether tests run.
    conditional_skips: u64,
    /// Tests under such a condition, not counting `skipped` ones.
    conditionally_skipped: u64,
    without_assertions: u64,
    /// Byte ranges of the current file's test bodies (with a skipped flag)
    /// and the offsets of its assertions; drained by `finish_file`.
    test_bodies: Vec<(std::ops::Range<usize>, bool)>,
    assertion_sites: Vec<usize>,
    assertions: BTreeMap<Assertion, u64>,
    mocking: BTreeMap<MockLibrary, u64>,
    e2e: BTreeMap<E2eFramework, u64>,
}

impl Found {
    fn framework(&mut self, framework: TestFramework, n: u64) {
        *self.frameworks.entry(framework).or_default() += n;
    }

    /// Records a test function whose body is `body`.
    fn function_at(&mut self, framework: TestFramework, body: std::ops::Range<usize>) {
        *self.functions.entry(framework).or_default() += 1;
        self.test_bodies.push((body, false));
    }

    /// Records a test function marked skipped or disabled.
    fn skipped_function(&mut self, framework: TestFramework, body: std::ops::Range<usize>) {
        *self.functions.entry(framework).or_default() += 1;
        self.skipped += 1;
        self.test_bodies.push((body, true));
    }

    /// Records a test function marked focused (`only`).
    fn focused_function(&mut self, framework: TestFramework, body: std::ops::Range<usize>) {
        *self.functions.entry(framework).or_default() += 1;
        self.focused += 1;
        self.test_bodies.push((body, false));
    }

    fn assertion_at(&mut self, assertion: Assertion, offset: usize) {
        *self.assertions.entry(assertion).or_default() += 1;
        self.assertion_sites.push(offset);
    }

    /// Counts the test bodies of the current file that hold no assertion.
    /// Call once per file after its language reader returns.
    fn finish_file(&mut self) {
        for (body, skipped) in self.test_bodies.drain(..) {
            if skipped {
                continue;
            }
            if !self
                .assertion_sites
                .iter()
                .any(|&at| body.start <= at && at < body.end)
            {
                self.without_assertions += 1;
            }
        }
        self.assertion_sites.clear();
    }

    fn mock(&mut self, library: MockLibrary, n: u64) {
        *self.mocking.entry(library).or_default() += n;
    }

    fn e2e(&mut self, framework: E2eFramework, n: u64) {
        *self.e2e.entry(framework).or_default() += n;
    }

    /// A framework a function names is a framework the file shows, even when
    /// no import said so.
    fn close(&mut self) {
        for framework in self.functions.keys() {
            if *framework != TestFramework::Other {
                self.frameworks.entry(*framework).or_insert(1);
            }
        }
    }
}

pub struct Read {
    source: Option<Source>,
    /// What a `package.json` or an e2e config file declares.
    declared: Found,
    syntax_errors: bool,
}

struct Source {
    language: SourceLanguage,
    is_test: bool,
    /// Lines with code in the file.
    lines: u64,
    /// Of `lines`, those in test code inside a production file (a Rust
    /// `#[cfg(test)]` module).
    inline_test_lines: u64,
    found: Found,
}

/// Lower-case stems of the files a JavaScript test runner is set up with.
const JS_TEST_HELPERS: &[&str] = &[
    "test-utils",
    "test-helpers",
    "test-setup",
    "setuptests",
    "jest.setup",
    "vitest.setup",
];

/// Whether the convention makes a source file test code. `None` when the file
/// is not in a language the extractor reads.
pub(in crate::extractors) fn is_test_source(file: &FileInput) -> Option<bool> {
    let language = source_language(file)
        .map(|(language, _)| language)
        .or_else(|| component::holds_code(file).then_some(SourceLanguage::Typescript))?;
    Some(is_test_file(language, file))
}

/// The convention that makes a first-party source file test code.
fn is_test_file(language: SourceLanguage, file: &FileInput) -> bool {
    let stem = file.file_stem();
    match language {
        SourceLanguage::Java => {
            (file.in_dir("test") && !file.in_dir("main"))
                || ["Test", "Tests", "TestCase"]
                    .iter()
                    .any(|s| stem.ends_with(s))
        }
        SourceLanguage::Csharp => {
            ["test", "tests", "Tests", "UnitTests"]
                .iter()
                .any(|d| file.in_dir(d))
                || stem.ends_with("Test")
                || stem.ends_with("Tests")
        }
        SourceLanguage::Javascript | SourceLanguage::Typescript => {
            let stem = stem.to_ascii_lowercase();
            [".test", ".spec", ".cy", ".e2e", ".e2e-spec"]
                .iter()
                .any(|s| stem.ends_with(s))
                || JS_TEST_HELPERS.contains(&stem.as_str())
                || ["__tests__", "__mocks__", "__fixtures__"]
                    .iter()
                    .any(|d| file.in_dir(d))
                || role::below_test_dir(file, &["test", "tests", "e2e", "cypress"])
        }
        SourceLanguage::Php => {
            file.in_dir("tests") || file.in_dir("Tests") || stem.ends_with("Test")
        }
        SourceLanguage::Dart => {
            stem.ends_with("_test")
                || (file.in_dir("test") && !file.in_dir("lib"))
                || file.in_dir("integration_test")
                || file.in_dir("test_driver")
        }
        SourceLanguage::Rust => rust::is_test_file(stem, file.in_dir("tests")),
        SourceLanguage::Python => {
            stem.starts_with("test_")
                || stem.ends_with("_test")
                || stem == "conftest"
                || file.in_dir("tests")
                || file.in_dir("test")
        }
        SourceLanguage::Swift => {
            ["Tests", "Test", "Spec"].iter().any(|s| stem.ends_with(s))
                || file
                    .dir_names()
                    .iter()
                    .any(|d| ["Tests", "Spec"].iter().any(|s| d.ends_with(s)))
        }
        SourceLanguage::Kotlin => {
            (file.in_dir("test") && !file.in_dir("main"))
                || ["androidTest", "commonTest", "jvmTest", "iosTest", "jsTest"]
                    .iter()
                    .any(|d| file.in_dir(d))
                || ["Test", "Tests", "Spec"].iter().any(|s| stem.ends_with(s))
        }
    }
}

/// Visits every node of the tree, children after their parent, without
/// recursion.
fn visit<'t>(root: Node<'t>, mut f: impl FnMut(Node<'t>)) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        f(node);
        let mut cursor = node.walk();
        let children: Vec<Node<'t>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    node.utf8_text(source.as_bytes()).unwrap_or("")
}

/// True when `name` is `prefix` or starts with `prefix` and a dot or
/// backslash, so `Moq` matches `Moq` and `Moq.Language` but not `Moquette`.
fn in_namespace(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '\\']))
}

/// The cheap config-file facts: what `package.json` declares and the e2e
/// tools whose config files are named for them.
fn read_declared(file: &FileInput, text: &str, found: &mut Found) {
    let name = file.name_lowercase();
    if name.starts_with("cypress.config.") || name == "cypress.json" {
        found.e2e(E2eFramework::Cypress, 1);
    } else if name.starts_with("playwright.config.") {
        found.e2e(E2eFramework::Playwright, 1);
    } else if name == "package.json" {
        js::read_package(text, found);
    } else if name == "pubspec.yaml" {
        dart::read_pubspec(text, found);
    } else if name == "cargo.toml" {
        rust::read_cargo(text, found);
    } else if is_python_manifest(file) {
        for dependency in crate::extractors::manifests::python::dependency_names(file, text) {
            python::read_dependency(&dependency, found);
        }
    } else if name == "pytest.ini" {
        found.framework(TestFramework::Pytest, 1);
    }
}

/// `pyproject.toml`, `setup.cfg`, `Pipfile` and requirements files:
/// `requirements*.txt`, `requirements*.in`, and `.txt` or `.in` files in a
/// `requirements` directory.
fn is_python_manifest(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    matches!(name.as_str(), "pyproject.toml" | "setup.cfg" | "pipfile")
        || crate::extractors::manifests::python::is_manifest(file)
}

impl Extractor for TestingExtractor {
    type Partial = Read;

    fn name(&self) -> &'static str {
        "tests"
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.text().is_some()
            && file.origin() == Origin::FirstParty
            && (is_source(file) || is_declaring_file(file))
    }

    fn extract(&self, file: &FileInput) -> Result<Read, Failure> {
        let text = file.text().ok_or_else(Failure::internal)?;
        let mut read = Read {
            source: None,
            declared: Found::default(),
            syntax_errors: false,
        };
        read_declared(file, text, &mut read.declared);
        let Some(source) = source_trees(file)? else {
            return Ok(read);
        };
        let language = source.language;
        read.syntax_errors = source.syntax_errors;
        let is_test = role::role_of(file) == CodeRole::Test;
        let mut found = Found::default();
        let mut inline_test_lines = 0;
        let mut rows = std::collections::BTreeSet::new();
        for tree in &source.trees {
            rows.append(&mut code_rows(tree.root_node()));
        }
        let root = source.trees[0].root_node();
        if language == SourceLanguage::Rust {
            let inline = rust::read(root, text, is_test, &mut found);
            if !inline.is_empty() {
                let test_rows: std::collections::BTreeSet<usize> =
                    inline.iter().flat_map(|n| code_rows(*n)).collect();
                inline_test_lines = rows.intersection(&test_rows).count() as u64;
            }
            found.close();
        } else if is_test {
            match language {
                SourceLanguage::Java => java::read(root, text, &mut found),
                SourceLanguage::Csharp => csharp::read(root, text, &mut found),
                SourceLanguage::Javascript | SourceLanguage::Typescript => {
                    for tree in &source.trees {
                        js::read(tree.root_node(), text, &mut found);
                    }
                }
                SourceLanguage::Php => php::read(root, text, &mut found),
                SourceLanguage::Dart => dart::read(root, text, &mut found),
                SourceLanguage::Rust => unreachable!("read above"),
                SourceLanguage::Python => python::read(root, text, &mut found),
                SourceLanguage::Swift => swift::read(root, text, &mut found),
                SourceLanguage::Kotlin => kotlin::read(root, text, &mut found),
            }
            found.close();
        }
        found.finish_file();
        read.source = Some(Source {
            language,
            is_test,
            lines: rows.len() as u64,
            inline_test_lines,
            found,
        });
        Ok(read)
    }

    fn has_syntax_errors(&self, partial: &Read) -> bool {
        partial.syntax_errors
    }

    fn finish(&self, partials: Vec<Read>, _: &Scan, report: &mut Sections) {
        fold(partials, report.tests);
    }
}

fn fold(partials: Vec<Read>, tests: &mut crate::report::Tests) {
    {
        for read in partials {
            fold_found(&read.declared, tests);
            let Some(source) = read.source else {
                continue;
            };
            let language = tests.languages.entry(source.language).or_default();
            let (test_lines, production_lines) = if source.is_test {
                language.test_files += 1;
                tests.test_files += 1;
                (source.lines, 0)
            } else {
                language.production_files += 1;
                (
                    source.inline_test_lines,
                    source.lines - source.inline_test_lines,
                )
            };
            if source.is_test && source.found.functions.is_empty() {
                language.test_files_without_tests += 1;
                tests.test_files_without_tests += 1;
            }
            language.test_lines += test_lines;
            language.production_lines += production_lines;
            tests.test_lines += test_lines;
            tests.production_lines += production_lines;
            // A production file holds evidence only when it has test code of
            // its own (a Rust `#[cfg(test)]` module).
            fold_found(&source.found, tests);
            tests.skipped_tests += source.found.skipped;
            tests.focused_tests += source.found.focused;
            tests.conditional_skips += source.found.conditional_skips;
            tests.conditionally_skipped_tests += source.found.conditionally_skipped;
            tests.tests_without_assertions += source.found.without_assertions;
            for (framework, n) in source.found.functions {
                *tests.functions.entry(framework).or_default() += n;
                tests.test_functions += n;
            }
            for (assertion, n) in source.found.assertions {
                *tests.assertions.entry(assertion).or_default() += n;
                tests.assertions_total += n;
            }
        }
        tests.test_to_production_permille =
            crate::report::permille(tests.test_lines, tests.production_lines);
    }
}

fn is_declaring_file(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    name == "package.json"
        || name == "pubspec.yaml"
        || name == "cargo.toml"
        || name == "pytest.ini"
        || is_python_manifest(file)
        || name == "cypress.json"
        || name.starts_with("cypress.config.")
        || name.starts_with("playwright.config.")
}

/// Adds the file's frameworks, mocks and end-to-end tools to the section: one
/// file each, and the evidence they had.
fn fold_found(found: &Found, tests: &mut crate::report::Tests) {
    for (key, n) in &found.frameworks {
        tests.frameworks.entry(*key).or_default().add_file(*n);
    }
    for (key, n) in &found.mocking {
        tests.mocking.entry(*key).or_default().add_file(*n);
    }
    for (key, n) in &found.e2e {
        tests.e2e.entry(*key).or_default().add_file(*n);
    }
}

#[cfg(test)]
mod tests;
