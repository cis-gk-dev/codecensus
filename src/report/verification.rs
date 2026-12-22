//! The `tests`, `text` and `secrets` sections: whether a verification oracle
//! exists, how much of the text is Japanese or other non-ASCII, and how many
//! likely secrets sit in the tree.
//!
//! Every key is a variant of a closed enum and every value is a count. No test
//! name, comment, identifier or secret value can be held by these types.

use std::collections::{BTreeMap, HashSet};

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems::Tally;
use crate::extract::FileKey;
use crate::privacy::Ident;

/// A source language the `tests` and `text` sections read with a parser: Java,
/// C#, JavaScript, TypeScript, PHP, Dart, Rust, Python, Kotlin and Swift. Used as a map key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceLanguage {
    Java,
    Csharp,
    Javascript,
    Typescript,
    Php,
    Dart,
    Kotlin,
    Rust,
    Python,
    Swift,
}

/// The `tests` section: whether first-party code has tests, as counts. Test
/// code is found by file-name and directory convention; a first-party source
/// file outside the convention is production code. Files that `coverage` lists
/// as skipped (minified or oversized, for example) are not read and are in no
/// count here. Test functions and assertions are read in test files, so a name
/// that merely looks like a test elsewhere is not a hit. Frameworks, mocks and
/// end-to-end tools are read in test files too, and also from first-party
/// `package.json` files and first-party Cypress and Playwright config files, so
/// a library that a manifest lists counts even when no test file shows it. A
/// `package.json` under `node_modules/` is not read. No test name is recorded.
/// The section is the same at every privacy level.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Tests {
    /// Count of first-party source files that are test files by file-name or
    /// directory convention, by the same rule as the `test` role of
    /// `inventory.roles`.
    pub test_files: u64,
    /// Of `test_files`, those in which no test function is recognized: helpers,
    /// fixtures and setup files, scripts kept in a test folder, and tests of a
    /// framework the extractor does not know.
    pub test_files_without_tests: u64,
    /// Count of test functions in test files: methods with a test attribute
    /// or annotation (such as JUnit `@Test`, xUnit `[Fact]`, NUnit `[Test]`,
    /// MSTest `[TestMethod]`), PHPUnit methods (a `test*` method of a class that
    /// extends `*TestCase` or `*Test`, or any method with `#[Test]` or an
    /// `@test` doc tag), and JS `it` and `test` calls with a string title and
    /// a second argument (a title-only `it('todo')` is not counted), and Rust
    /// functions with `#[test]` or a runtime's `::test` attribute (`#[tokio::test]`,
    /// `#[rstest]`). The sum of `functions`.
    pub test_functions: u64,
    /// Count of test functions marked skipped or disabled: JUnit `@Disabled`
    /// or `@Ignore`, TestNG `@Test(enabled = false)`, xUnit `Fact`/`Theory`
    /// with `Skip = ...`, NUnit or MSTest `[Ignore]`, JS `it.skip`,
    /// `test.skip`, `xit` or `xtest`, Dart `skip:`, PHPUnit `markTestSkipped`
    /// or `#[Ignore]`, Python `@pytest.mark.skip`, `@unittest.skip`
    /// or `skipTest(...)`, Rust `#[ignore]`, Kotlin `@Disabled` or `@Ignore`,
    /// Swift `XCTSkip` or `.disabled(...)`. A JS test inside `describe.skip` or
    /// `xdescribe` counts. A test skipped only under a condition does not: see
    /// `conditionally_skipped_tests`.
    pub skipped_tests: u64,
    /// Count of places in JS and Python test files where a condition decides
    /// whether tests run: JS `skipIf(...)` and `runIf(...)`, `cond ? it :
    /// it.skip`, `test.skip(cond, 'reason')`, a `skip` option that is an
    /// expression and a skipped test or suite inside an `if`; Python `skipif`,
    /// `skipIf` and `skipUnless` decorators and a module's `pytestmark` with
    /// `skipif`. Test files include helpers, so a guard written once in a
    /// helper counts once.
    pub conditional_skips: u64,
    /// Count of test functions under a condition that `conditional_skips`
    /// counts in the same file. They are not in `skipped_tests`: whether they
    /// run is known only where they run. Tests declared through a helper of
    /// another file are not counted.
    pub conditionally_skipped_tests: u64,
    /// Count of focused test functions: JS `it.only`, `test.only`, `fit`
    /// and `ftest`.
    pub focused_tests: u64,
    /// Count of test functions whose body holds no assertion call the
    /// extractor classifies, not counting skipped tests.
    pub tests_without_assertions: u64,
    /// Count of assertion calls in test files. The sum of `assertions`.
    pub assertions_total: u64,
    /// Count of lines with code (not blank, not only a comment) in test files.
    pub test_lines: u64,
    /// Count of lines with code in first-party source files that are not test
    /// files.
    pub production_lines: u64,
    /// `test_lines` per thousand `production_lines`, rounded down, in parts
    /// per thousand. Null when `production_lines` is zero.
    pub test_to_production_permille: Option<u64>,
    /// Test and production file and line counts, keyed by language (`java`,
    /// `csharp`, `javascript`, `typescript`, `php`, `dart`, `rust`, `python`, `kotlin`). A language with no source
    /// files is absent.
    pub languages: BTreeMap<SourceLanguage, LanguageTests>,
    /// Count of test functions, keyed by the framework (`junit4`, `junit5`,
    /// `testng`, `xunit`, `nunit`, `mstest`, `jest`, `vitest`, `mocha`,
    /// `phpunit`, `dart_test`, `flutter_test`, `rust_test`, `tokio_test`, `rstest`, `pytest`, `unittest`, `kotlin_test`, `kotest`, `spek`, `xctest`, `swift_testing`, `quick`). Java reads it from the imports, or from an annotation that
    /// only one JUnit version has. JS reads it from the imports and from `jest.`
    /// and `vi.` calls. C# reads it from the test attribute, and for
    /// `[Theory]` also from the `using` directives. PHP is `phpunit`. Dart reads
    /// `test`, `testWidgets` and `blocTest` calls that have a string title and
    /// a `package:test` or `package:flutter_test` import. Rust reads the test attribute: `#[test]` is
    /// `rust_test`, `#[tokio::test]` `tokio_test` and `#[rstest]` `rstest`; a
    /// `#[cfg(test)]` module is test lines of a production file. Python reads `def test*`
    /// functions, as `pytest` or, in a class with a `*TestCase` base, `unittest`.
    /// Kotlin reads JUnit annotations like Java, and `kotest` and `spek` spec
    /// calls (`test`, `it`, `should` and a string-titled `"name" { }`) from the
    /// import. `other`
    /// is a Java or JS test function whose file shows no framework by those
    /// rules. See `src/extractors/testing/`.
    pub functions: BTreeMap<TestFramework, u64>,
    /// Count of assertion calls in test files, keyed by what the call checks
    /// (`equal`, `not_equal`, `true`, `false`, `null`, `not_null`, `same`,
    /// `not_same`, `throws`, `contains`, `fluent`, `fail`, `other`), the same
    /// across frameworks.
    pub assertions: BTreeMap<Assertion, u64>,
    /// Test frameworks seen, keyed like `functions` except that `other` is
    /// not a key. Evidence is imports, attributes, PHP base classes and
    /// `jest.` and `vi.` calls in test files, and the `dependencies`,
    /// `devDependencies` and `peerDependencies` of first-party `package.json`
    /// files. Each value counts files and pieces of evidence.
    pub frameworks: BTreeMap<TestFramework, Tally>,
    /// Mocking libraries seen, keyed by library (`mockito`, `easymock`,
    /// `powermock`, `moq`, `nsubstitute`, `fakeiteasy`, `jest_mock`,
    /// `vitest_mock`, `sinon`, `prophecy`, `mockery`, `phpunit_mock`, `mocktail`, `mockall`, `unittest_mock`, `pytest_mock`, `mockk`). They are
    /// read from imports and calls in test files, and `sinon` also from the
    /// dependencies of first-party `package.json` files, so it can count in a
    /// repository with no test that uses it. Each value counts files and pieces of evidence.
    pub mocking: BTreeMap<MockLibrary, Tally>,
    /// End-to-end test frameworks seen, keyed by `selenium`, `cypress`,
    /// `playwright`, `flutter_integration_test` or `xcuitest`. They are read from imports in test files (and `cy.` calls
    /// for Cypress), from the dependencies of first-party `package.json` files,
    /// and from the first-party config files `cypress.config.*`, `cypress.json`
    /// and `playwright.config.*`.
    /// Each value counts files and pieces of evidence.
    pub e2e: BTreeMap<E2eFramework, Tally>,
}

/// Test and production source counts for one language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LanguageTests {
    /// Count of test files in this language.
    pub test_files: u64,
    /// Of `test_files`, those in which no test function is recognized.
    pub test_files_without_tests: u64,
    /// Count of lines with code in this language's test files.
    pub test_lines: u64,
    /// Count of first-party source files in this language that are not test
    /// files.
    pub production_files: u64,
    /// Count of lines with code in this language's non-test first-party source
    /// files.
    pub production_lines: u64,
}

/// A unit test framework. Recognized from imports, attributes, PHP base classes
/// and calls in test files and from first-party `package.json` dependencies. `other` marks a Java or JS test
/// function whose file shows no listed framework (by an import, an annotation
/// that names a JUnit version, or for JS a `jest.` or `vi.` call). It is a key
/// of `functions` only, never of `frameworks`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TestFramework {
    /// `org.junit` imports other than `org.junit.jupiter`.
    Junit4,
    /// `org.junit.jupiter` imports.
    Junit5,
    Testng,
    /// `using Xunit`.
    Xunit,
    /// `using NUnit.Framework`.
    Nunit,
    /// `using Microsoft.VisualStudio.TestTools.UnitTesting`.
    Mstest,
    /// A `jest.` call, an import of `@jest/*` or `@testing-library/jest-dom`,
    /// or `jest`, `ts-jest`, `babel-jest` or an `@jest/*` package in a
    /// `package.json`.
    Jest,
    /// An import of `vitest`, a `vi.` call, or `vitest` in a `package.json`.
    Vitest,
    /// An import of `mocha`, or `mocha` in a `package.json`.
    Mocha,
    /// PHPUnit imports, a base class named `*TestCase`, `#[Test]` or `@test`.
    Phpunit,
    /// A Dart import of `package:test` (or `test_api`, `test_core`), or
    /// `test` in a `pubspec.yaml`.
    DartTest,
    /// A Flutter or Dart import of `package:flutter_test`, a `testWidgets`
    /// call, or `flutter_test` in a `pubspec.yaml`.
    FlutterTest,
    /// A Kotlin import of `kotlin.test`, with no JUnit import that names the
    /// annotation's framework.
    KotlinTest,
    /// A Kotlin import of `io.kotest`: spec styles such as `FunSpec` and
    /// `StringSpec`.
    Kotest,
    /// A Kotlin import of `org.spekframework`.
    Spek,
    /// A Rust `#[test]` function, or one with another test attribute that
    /// has no key of its own (`#[test_case]`, `#[wasm_bindgen_test]`, a path
    /// ending in `::test` such as `#[sqlx::test]`).
    RustTest,
    /// A Rust `#[tokio::test]` function, or `tokio` test utilities in a
    /// `Cargo.toml`.
    TokioTest,
    /// A Rust `#[rstest]` function, a `use rstest`, or `rstest` in a
    /// `Cargo.toml`.
    Rstest,
    /// Snapshot testing with `insta`: a `use insta`, an `insta::` path or
    /// `insta` in a `Cargo.toml`. A key of `frameworks` only, since a
    /// snapshot is checked inside an ordinary test function.
    Insta,
    /// An import of `pytest`, a module `test*` function or a `test*` method of
    /// a class that is not a `unittest` case, or `pytest` in a manifest.
    Pytest,
    /// An import of `unittest`, or a `test*` method of a class whose base is
    /// named `*TestCase`.
    Unittest,
    /// An import of `XCTest`, or a `test*` method with no parameters in a class
    /// of a Swift test file.
    Xctest,
    /// An import of `Testing`, or a function with the `@Test` attribute.
    SwiftTesting,
    /// An import of `Quick` or `Nimble`, or an `it` call with a string title.
    Quick,
    /// A Java or JS test function in a file that shows no listed framework.
    /// Only a key of `functions`.
    Other,
}

/// What an assertion call checks, the same across frameworks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Assertion {
    Equal,
    NotEqual,
    True,
    False,
    Null,
    NotNull,
    Same,
    NotSame,
    /// `assertThrows`, `Assert.Throws`, `expectException`, `assert.throws`.
    Throws,
    Contains,
    /// A fluent entry point: `assertThat`, `Assert.That`, `.Should()`,
    /// `expect(...)`.
    Fluent,
    Fail,
    /// Any other call of a listed assertion family (`assertCount`,
    /// `Assert.Empty`, `assert.match`).
    Other,
}

/// A mocking library, recognized from imports and calls in test files, and
/// `sinon` in a first-party `package.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MockLibrary {
    Mockito,
    Easymock,
    Powermock,
    Moq,
    Nsubstitute,
    Fakeiteasy,
    /// `jest.mock`, `jest.fn`, `jest.spyOn`.
    JestMock,
    /// `vi.mock`, `vi.fn`, `vi.spyOn`.
    VitestMock,
    Sinon,
    Prophecy,
    Mockery,
    /// `createMock`, `createStub` and `getMockBuilder` on a PHPUnit test case.
    PhpunitMock,
    /// An import of `package:mocktail`, or `mocktail` in a `pubspec.yaml`. An
    /// import of `package:mockito`, or `mockito` in a `pubspec.yaml`, is
    /// `mockito`.
    Mocktail,
    /// An import of `io.mockk`.
    Mockk,
    /// A Rust `use mockall`, `#[automock]` or `mock!`, or `mockall` in a
    /// `Cargo.toml`. The Rust `mockito` crate is `mockito`.
    Mockall,
    /// An import of `unittest.mock` or of the `mock` backport, or `mock` in a
    /// manifest.
    UnittestMock,
    /// An import of `pytest_mock`, a `mocker` parameter, or `pytest-mock` in a
    /// manifest.
    PytestMock,
}

/// An end-to-end test framework: Selenium, Cypress, Playwright or Flutter's
/// `integration_test`. Recognized from imports in test files (and `cy.` calls
/// for Cypress), first-party `package.json` and `pubspec.yaml` dependencies,
/// and the first-party config files `cypress.config.*`, `cypress.json` and
/// `playwright.config.*`. `flutter_integration_test` is a Flutter import of
/// `package:integration_test`, or `integration_test` in a `pubspec.yaml`.
/// `xcuitest` is a Swift UI test that drives `XCUIApplication`.
///
/// Variants carry no doc comments: one would make the schema describe this
/// enum as `oneOf`, and the `tests.e2e` map keyed by it would lose its closed
/// key list (`schema.rs` tests guard this).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum E2eFramework {
    Selenium,
    Cypress,
    Playwright,
    FlutterIntegrationTest,
    Xcuitest,
}

/// The `text` section: how much of the comment and identifier text of
/// first-party source files is non-ASCII or Japanese. Counts, plus shares per
/// thousand of the totals. Files that `coverage` lists as skipped are not read.
/// Only counts are kept, never comment or identifier text. The section is the
/// same at every privacy level.
///
/// Japanese means a character in Hiragana, Katakana (half-width included), the
/// mark `々`, or the main CJK ideograph blocks (Kanji, which Chinese text
/// shares). Ideographs in CJK Extension C and later count as non-ASCII but not
/// Japanese; see `is_japanese` in `src/extractors/text.rs`. Non-ASCII
/// means any character above U+007F, Japanese included. Comments are comment
/// nodes of the syntax tree; a string that looks like a comment is not one.
/// Identifiers are identifier tokens, each occurrence once, so library names
/// that the code calls count in the denominator.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Text {
    /// Counts over all first-party source files read.
    pub totals: TextCounts,
    /// Shares derived from `totals`, in parts per thousand.
    pub shares: TextShares,
    /// The same counts as `totals`, split by `SourceLanguage`.
    pub languages: BTreeMap<SourceLanguage, TextCounts>,
}

/// Counts of files, comments, comment characters and identifiers, with how
/// many of each are non-ASCII or Japanese.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TextCounts {
    /// Count of first-party source files read.
    pub files: u64,
    /// Count of files with at least one comment that has a Japanese character.
    pub files_with_japanese_comments: u64,
    /// Count of files with at least one comment that has a non-ASCII
    /// character.
    pub files_with_non_ascii_comments: u64,
    /// Count of files with at least one identifier that has a non-ASCII
    /// character.
    pub files_with_non_ascii_identifiers: u64,
    /// Count of comments.
    pub comments: u64,
    /// Count of comments with at least one non-ASCII character.
    pub comments_non_ascii: u64,
    /// Count of comments with at least one Japanese character.
    pub comments_japanese: u64,
    /// Count of characters in all comments, comment markers included.
    pub comment_chars: u64,
    /// Count of non-ASCII characters in all comments.
    pub comment_chars_non_ascii: u64,
    /// Count of Japanese characters in all comments.
    pub comment_chars_japanese: u64,
    /// Count of identifier occurrences, each occurrence once.
    pub identifiers: u64,
    /// Count of identifier occurrences with at least one non-ASCII character.
    pub identifiers_non_ascii: u64,
    /// Count of identifier occurrences with at least one Japanese character.
    pub identifiers_japanese: u64,
}

impl TextCounts {
    pub fn add(&mut self, other: &Self) {
        self.files += other.files;
        self.files_with_japanese_comments += other.files_with_japanese_comments;
        self.files_with_non_ascii_comments += other.files_with_non_ascii_comments;
        self.files_with_non_ascii_identifiers += other.files_with_non_ascii_identifiers;
        self.comments += other.comments;
        self.comments_non_ascii += other.comments_non_ascii;
        self.comments_japanese += other.comments_japanese;
        self.comment_chars += other.comment_chars;
        self.comment_chars_non_ascii += other.comment_chars_non_ascii;
        self.comment_chars_japanese += other.comment_chars_japanese;
        self.identifiers += other.identifiers;
        self.identifiers_non_ascii += other.identifiers_non_ascii;
        self.identifiers_japanese += other.identifiers_japanese;
    }
}

/// Shares of the totals in parts per thousand, rounded down. Each is null
/// when its denominator is zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TextShares {
    /// `comments_non_ascii` per thousand `comments`. Null when there are no
    /// comments.
    pub comments_non_ascii_permille: Option<u64>,
    /// `comments_japanese` per thousand `comments`. Null when there are no
    /// comments.
    pub comments_japanese_permille: Option<u64>,
    /// `comment_chars_non_ascii` per thousand `comment_chars`. Null when there
    /// are no comment characters.
    pub comment_chars_non_ascii_permille: Option<u64>,
    /// `comment_chars_japanese` per thousand `comment_chars`. Null when there
    /// are no comment characters.
    pub comment_chars_japanese_permille: Option<u64>,
    /// `identifiers_non_ascii` per thousand `identifiers`. Null when there are
    /// no identifiers.
    pub identifiers_non_ascii_permille: Option<u64>,
    /// `identifiers_japanese` per thousand `identifiers`. Null when there are
    /// no identifiers.
    pub identifiers_japanese_permille: Option<u64>,
}

/// The `secrets` section: likely secrets counted by kind. Only counts: no
/// value, no part of one, no file name and no location is kept. Detection is
/// by patterns and entropy over readable first-party text files, comments
/// included. A minified file is searched for token formats, and line by line
/// where its lines are short enough; other files that `coverage` lists as
/// skipped are not read. The section is the same at every privacy level,
/// except for `findings`. A count of zero means that no known pattern matched,
/// not that there is no secret.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Secrets {
    /// Readable first-party text files scanned.
    pub files_scanned: u64,
    /// Count of scanned files with at least one likely secret.
    pub files_with_secrets: u64,
    /// Count of likely secrets of all kinds. The sum of
    /// `kinds[..].occurrences`.
    pub total: u64,
    /// Findings by whether the file that holds them has a file at its
    /// relative path in the `HEAD` tree, with fixed keys `present_at_head`,
    /// `absent_at_head` and `unknown`. `present_at_head` means `HEAD`'s tree
    /// holds a blob or symlink at the path; the working file may differ from
    /// `HEAD`. `absent_at_head` means `HEAD` was read and has no file at the
    /// path, so the file is untracked or staged only. `unknown` means
    /// `--no-git`, no repository at the scan root, or `HEAD` or its tree
    /// could not be read. A key with no finding is absent. The sums of
    /// `files` and `occurrences` equal `files_with_secrets` and `total`. Only
    /// counts; no path is kept. The same at every privacy level.
    pub tracking: BTreeMap<String, SecretCount>,
    /// Files and occurrences by secret kind: `aws_access_key`,
    /// `private_key_pem`, `jwt`, `github_token`, `slack_token`, `stripe_key`,
    /// `google_api_key`, `webhook_url`, `connection_string_password`,
    /// `password_assignment` and `high_entropy_value`. A kind with no hit is absent. Values are
    /// never recorded. The per-line rules run in the order listed above, from
    /// `aws_access_key` to `high_entropy_value` (config files only), and a
    /// later rule skips text an earlier one took. A token or connection URL
    /// under a `password` key counts under the token's kind or
    /// `connection_string_password` only. A key block counts as
    /// `private_key_pem`, and the lines between its `BEGIN` line and its `END`
    /// line are not counted as `high_entropy_value`. A token or password
    /// inside a block still counts under its own kind. Distinct secrets on one
    /// line count separately. A finding of an imported gitleaks rule that no
    /// built-in kind covers counts under `gitleaks`; its rule id is in
    /// `rules`.
    pub kinds: BTreeMap<SecretKind, SecretCount>,
    /// Findings by the kind of path that holds them: `test`, `fixture`,
    /// `example`, `config` or `source`. A kind with no finding is absent.
    pub path_classes: BTreeMap<PathClass, SecretCount>,
    /// Findings by the Shannon entropy of the secret value, in bits per
    /// character: `low` below 3.0, `medium` from 3.0 to below 4.0, `high` at
    /// 4.0 or more. A bucket with no finding is absent.
    pub entropy: BTreeMap<EntropyBucket, SecretCount>,
    /// Findings whose value looks like a placeholder (`changeme`, `xxx`,
    /// `<token>`, `${VAR}`, `example`, `password`, a reference to an
    /// environment variable, ...). Files and occurrences; absent when no
    /// finding is a placeholder.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub placeholders: Option<SecretCount>,
    /// Findings by rule id: `builtin_<kind>` for each built-in detector and
    /// the gitleaks rule id (pinned to v8.30.1) for an imported rule. A rule
    /// with no finding is absent.
    pub rules: BTreeMap<String, SecretCount>,
    /// One record per finding with its file and 1-based line range, in
    /// `plain` privacy only. Absent in `hashed` and `aggregate`, and absent
    /// when no finding exists.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(default)]
    pub findings: Vec<SecretFinding>,
    /// Per-file hit counts for the engine's Git membership join. Never
    /// serialized or described in the schema.
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) file_hits: BTreeMap<FileKey, u64>,
    /// Likely secrets that git history holds and the scanned files do not.
    pub history: SecretHistory,
    /// Hashes of the values found, under a key of this process, for telling
    /// which history values are still in the tree. Never serialized or
    /// described in the schema.
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) fingerprints: HashSet<u64>,
}

/// Likely secrets in git history: values that a commit reachable from `HEAD`
/// added and that no scanned file holds any more. The same rules as for the
/// files read each version of a first-party text file that a non-merge commit
/// added, changed or removed and that the working tree no longer has, deleted
/// files included. Paths left out by `--include` / `--exclude` and vendored or
/// generated files are not read. Counts only: no value, path or commit is
/// kept. The same at every privacy level.
///
/// The cost is bounded: text over 1 MiB in one version is not searched, and the
/// search ends after 512 MiB of file versions or a quarter of
/// `--git-timeout`. `blobs_skipped` and `stopped` say when that left something
/// out, and `commits_unreadable` when the repository itself lacks a part. History outside `HEAD` (other branches, a shallow clone's missing
/// part) is not searched.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SecretHistory {
    /// Whether the history of at least one repository was searched. False with
    /// `--no-git`, with no repository at a scan root, and when none could be
    /// read; the counts are then 0 and say nothing.
    pub scanned: bool,
    /// Non-merge commits whose changes were given to the search.
    pub commits: u64,
    /// Commits whose changes are unknown because the commit, its parent or one
    /// of their trees could not be read: a damaged repository or a partial
    /// clone without trees. Their file versions are in no other count here, and
    /// what comes before an unreadable commit is not known at all. The boundary
    /// of a shallow clone is not counted; `coverage.git.shallow_repositories`
    /// says that there is one.
    pub commits_unreadable: u64,
    /// Distinct file versions read as text and searched.
    pub blobs: u64,
    /// Bytes of those versions.
    pub bytes: u64,
    /// Distinct file versions not searched: text over 1 MiB, any content over
    /// 32 MiB, an object that could not be read (a partial clone), or what was
    /// left when the time ran out. Binary versions are not counted.
    pub blobs_skipped: u64,
    /// Present when a limit ended the search early.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub stopped: Option<SecretHistoryLimit>,
    /// Distinct values, placeholders left out. A value counts once, however
    /// many commits or files hold it. The sum of `kinds`, and of
    /// `path_classes`.
    pub total: u64,
    /// Those values by kind. A kind with no value is absent.
    pub kinds: BTreeMap<SecretKind, u64>,
    /// Those values by the kind of path that held them, as in
    /// `secrets.path_classes`; the first one the search met, newest commits
    /// first. A class with no value is absent.
    pub path_classes: BTreeMap<PathClass, u64>,
    /// Distinct values that look like a placeholder. In no other count.
    pub placeholders: u64,
}

/// The limit that ended the search of git history for secrets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SecretHistoryLimit {
    /// `--git-timeout` ran out, or the search used its quarter of it.
    Timeout,
    /// `--git-max-commits` was reached.
    MaxCommits,
    /// 512 MiB of file versions were read.
    MaxBytes,
}

impl Secrets {
    /// Records one file's likely-secret count for the engine's Git `HEAD`
    /// membership join. Never serialized.
    pub(crate) fn record_file_hits(&mut self, file: FileKey, occurrences: u64) {
        if occurrences > 0 {
            self.file_hits.insert(file, occurrences);
        }
    }

    /// Folds the recorded per-file hit counts into `tracking`.
    /// `in_head(file)` is `Some(true)` when the file is present in the `HEAD`
    /// tree, `Some(false)` when `HEAD` was read and the file is absent, and
    /// `None` when membership is unknown.
    pub(crate) fn track_file_hits(&mut self, in_head: impl Fn(FileKey) -> Option<bool>) {
        let hits = std::mem::take(&mut self.file_hits);
        for (file, occurrences) in hits {
            self.add_tracking(in_head(file), occurrences);
        }
    }

    /// Adds one file with `occurrences` findings to the fixed tracking key
    /// for `in_head`: `Some(true)` is `present_at_head`, `Some(false)` is
    /// `absent_at_head`, and `None` is `unknown`.
    pub(crate) fn add_tracking(&mut self, in_head: Option<bool>, occurrences: u64) {
        if occurrences == 0 {
            return;
        }
        let key = match in_head {
            Some(true) => "present_at_head",
            Some(false) => "absent_at_head",
            None => "unknown",
        };
        self.tracking
            .entry(key.to_string())
            .or_default()
            .add_file(occurrences);
    }
}

/// One likely secret finding at a location, written in `plain` privacy only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SecretFinding {
    /// Identifier of the file: the path relative to the scan root in `plain`.
    pub file: Ident,
    /// First line of the finding, counting from 1.
    pub line_start: u64,
    /// Last line of the finding, counting from 1. Equal to `line_start` for a
    /// one-line finding; a private key block spans its lines.
    pub line_end: u64,
    /// Kind of likely secret.
    pub kind: SecretKind,
    /// Rule id that found it: `builtin_<kind>` or a gitleaks rule id.
    pub rule: String,
}

/// The kind of path a finding sits in, from the path only. Checked in order:
/// test, fixture, example, config, source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PathClass {
    /// Test code or test data: a `test`, `tests`, `__tests__` or `spec`
    /// directory, or a file name containing `test` or `spec`.
    Test,
    /// Fixture data: a `fixture`, `fixtures`, `testdata` or `__fixtures__`
    /// directory, or a file name containing `fixture`.
    Fixture,
    /// Example or sample material: an `example`, `examples`, `sample`,
    /// `samples` or `demo` directory, or a file name containing `example`,
    /// `sample` or `demo`.
    Example,
    /// Configuration: `.env*`, `.dev.vars*`, `.properties`, `.ini`, `.yml`, `.yaml`,
    /// `.toml`, `.conf`, `.cfg`, `.json`, `.jsonc`, `.xml`, `.plist` or key files.
    Config,
    /// Any other first-party source or data file.
    Source,
}

/// The Shannon entropy of a finding's secret value, in bits per character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntropyBucket {
    /// Below 3.0 bits per character.
    Low,
    /// From 3.0 to below 4.0 bits per character.
    Medium,
    /// 4.0 bits per character or more.
    High,
}

/// Counts of the likely secrets of one kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SecretCount {
    /// Count of files with at least one likely secret of this kind.
    pub files: u64,
    /// Count of likely secrets of this kind across all files.
    pub occurrences: u64,
}

impl SecretCount {
    pub fn add_file(&mut self, occurrences: u64) {
        self.files += 1;
        self.occurrences += occurrences;
    }
}

/// A kind of likely secret, from a closed list of detection rules. A key block
/// (`private_key_pem`) is found in the whole file, apart from the per-line
/// rules. Each line is read by the other rules in order: the token formats
/// (`aws_access_key`, `jwt`, `github_token`, `slack_token`, `stripe_key`,
/// `google_api_key`, `webhook_url`), then `connection_string_password`, then
/// `password_assignment`, then, in config files, `high_entropy_value`. A later
/// rule skips text an earlier one took. `password_assignment` takes the key
/// through the value, so a token or a connection URL assigned to a `password`
/// key counts under the token's kind or `connection_string_password` only, and
/// a value it counted is not counted again as `high_entropy_value`. The lines
/// between a key block's `BEGIN` line and a line that starts with its `END`
/// marker (its body and armor headers) are not read as `high_entropy_value`.
/// The token and password rules still read them, so a secret inside a block
/// can count under its own kind as well as `private_key_pem`. Distinct secrets
/// on one line count separately. See `src/extractors/secrets/detect.rs`. Only
/// the kind is counted, never the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SecretKind {
    /// An access key id: a known prefix (`AKIA`, `ASIA`, ...) and 16 base32
    /// characters. Ids ending in `EXAMPLE`, AWS's documentation keys, do not
    /// count.
    AwsAccessKey,
    /// A `-----BEGIN ... PRIVATE KEY-----` line followed by a base64 body.
    PrivateKeyPem,
    /// Three dot-separated base64url parts, the first two starting `eyJ`.
    /// Never decoded.
    Jwt,
    /// `ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_` and `github_pat_` tokens.
    GithubToken,
    /// `xox?-` tokens and Slack incoming-webhook URLs. A webhook URL whose
    /// last part is a run of one character is documentation and does not count.
    SlackToken,
    /// `sk_live_`, `sk_test_`, `rk_live_` and `rk_test_` keys. Publishable
    /// `pk_` keys do not count.
    StripeKey,
    /// `AIza` and 35 key characters.
    GoogleApiKey,
    /// A URL that anyone can post to: a Discord webhook (`discord.com` or
    /// `discordapp.com`, with an id of 17 to 20 digits and a token of 60 or more
    /// characters), or a Power Automate workflow URL with its `sig`, which is
    /// what Microsoft Teams gives as an incoming webhook. A Slack webhook is a
    /// `slack_token`; an older Teams one is found by a gitleaks rule.
    WebhookUrl,
    /// A finding of an imported gitleaks rule (pinned to v8.30.1) that no
    /// other kind covers. The rule id is in `rules`.
    Gitleaks,
    /// A password in a connection string (`Password=` next to `Server=` or
    /// `Host=`, or in a `jdbc:` line) or in the user-info of a database,
    /// queue, mail, FTP or LDAP URL.
    ConnectionStringPassword,
    /// A key named `...password`, `...passwd` or `...passphrase` given a
    /// literal value: quoted in code and config, bare in `.env`,
    /// `.properties`, `.ini`, YAML, TOML and similar files, or an element
    /// `<...password>value</...>`. Placeholders and references do not count.
    PasswordAssignment,
    /// A config value of 20 or more characters and at least 3.5 bits of
    /// entropy per character, under a key that names a secret (`secret`,
    /// `token`, `key`, `credential`, `auth`, `salt`, `signature`).
    HighEntropyValue,
}

/// `numerator * 1000 / denominator`, or `None` for a zero denominator.
pub(crate) fn permille(numerator: u64, denominator: u64) -> Option<u64> {
    (denominator > 0).then(|| numerator.saturating_mul(1000) / denominator)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracking_uses_only_fixed_keys_and_counts() {
        let mut secrets = Secrets::default();
        secrets.add_tracking(Some(true), 2);
        secrets.add_tracking(Some(true), 1);
        secrets.add_tracking(Some(false), 3);
        secrets.add_tracking(None, 4);
        secrets.add_tracking(None, 0);

        let keys: Vec<&str> = secrets.tracking.keys().map(String::as_str).collect();
        assert_eq!(keys, ["absent_at_head", "present_at_head", "unknown"]);
        assert_eq!(
            secrets.tracking["present_at_head"],
            SecretCount {
                files: 2,
                occurrences: 3
            }
        );
        assert_eq!(
            secrets.tracking["absent_at_head"],
            SecretCount {
                files: 1,
                occurrences: 3
            }
        );
        assert_eq!(
            secrets.tracking["unknown"],
            SecretCount {
                files: 1,
                occurrences: 4
            }
        );

        let value = serde_json::to_value(&secrets).unwrap();
        assert!(value.get("file_hits").is_none());
        for entry in value["tracking"].as_object().unwrap().values() {
            let entry = entry.as_object().unwrap();
            assert!(entry
                .keys()
                .all(|key| key == "files" || key == "occurrences"));
        }
    }

    #[test]
    fn tracking_omits_empty_buckets_and_is_serialized_when_empty() {
        let mut secrets = Secrets::default();
        secrets.add_tracking(Some(false), 0);
        assert!(secrets.tracking.is_empty());
        let value = serde_json::to_value(&secrets).unwrap();
        assert_eq!(value["tracking"], serde_json::json!({}));
    }
}
