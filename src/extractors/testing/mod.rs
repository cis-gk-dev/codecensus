//! Tests extractor: whether a verification oracle exists.
//!
//! One decision function, [`is_test_file`], says which first-party source file
//! is test code, by file name and directory convention per language:
//!
//! - Java: a `test` directory (and no `main` one), or a class named `*Test`,
//!   `*Tests` or `*TestCase`.
//! - C#: a `test`, `tests`, `Tests` or `UnitTests` directory, or a class named
//!   `*Test` or `*Tests`.
//! - JavaScript and TypeScript: `*.test.*`, `*.spec.*`, `*.cy.*`, or a
//!   `__tests__` directory.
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

use super::parse::{code_rows, source_language, syntax_tree};
use crate::extract::{Extractor, Failure, FileInput, Scan};
use crate::report::{
    Assertion, E2eFramework, MockLibrary, Origin, Sections, SourceLanguage, TestFramework,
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
            [".test", ".spec", ".cy"].iter().any(|s| stem.ends_with(s)) || file.in_dir("__tests__")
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
            && (source_language(file).is_some() || is_declaring_file(file))
    }

    fn extract(&self, file: &FileInput) -> Result<Read, Failure> {
        let text = file.text().ok_or_else(Failure::internal)?;
        let mut read = Read {
            source: None,
            declared: Found::default(),
            syntax_errors: false,
        };
        read_declared(file, text, &mut read.declared);
        let Some((language, grammar)) = source_language(file) else {
            return Ok(read);
        };
        let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
        let root = tree.root_node();
        read.syntax_errors = root.has_error();
        let is_test = is_test_file(language, file);
        let mut found = Found::default();
        let mut inline_test_lines = 0;
        let mut rows = code_rows(root);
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
                    js::read(root, text, &mut found);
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
            lines: std::mem::take(&mut rows).len() as u64,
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
            language.test_lines += test_lines;
            language.production_lines += production_lines;
            tests.test_lines += test_lines;
            tests.production_lines += production_lines;
            // A production file holds evidence only when it has test code of
            // its own (a Rust `#[cfg(test)]` module).
            fold_found(&source.found, tests);
            tests.skipped_tests += source.found.skipped;
            tests.focused_tests += source.found.focused;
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
