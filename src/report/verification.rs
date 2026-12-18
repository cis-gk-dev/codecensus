//! The `tests`, `text` and `secrets` sections: whether a verification oracle
//! exists, how much of the text is Japanese or other non-ASCII, and how many
//! likely secrets sit in the tree.
//!
//! Every key is a variant of a closed enum and every value is a count. No test
//! name, comment, identifier or secret value can be held by these types.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems::Tally;

/// A source language the `tests` and `text` sections read with a parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceLanguage {
    Java,
    Csharp,
    Javascript,
    Typescript,
    Php,
}

/// The `tests` section. Test code is found by file-name and directory
/// convention; a first-party source file outside the convention is production
/// code. Test functions, assertions, mocks and lines are read in test files
/// only, so a name that merely looks like a test elsewhere is not a hit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Tests {
    /// Test files, by convention.
    pub test_files: u64,
    /// Test functions in test files: methods with a test attribute or
    /// annotation, and `it`/`test` calls.
    pub test_functions: u64,
    /// Assertion calls in test files. The sum of `assertions`.
    pub assertions_total: u64,
    /// Lines with code (not blank, not only a comment) in test files.
    pub test_lines: u64,
    /// Lines with code in first-party source files that are not test files.
    pub production_lines: u64,
    /// `test_lines` per thousand `production_lines`, rounded down. `None`
    /// when there is no production code.
    pub test_to_production_permille: Option<u64>,
    pub languages: BTreeMap<SourceLanguage, LanguageTests>,
    /// Test functions by the framework their file names. `other` when the
    /// file's imports do not name one.
    pub functions: BTreeMap<TestFramework, u64>,
    /// Assertion calls by kind. See [`Assertion`].
    pub assertions: BTreeMap<Assertion, u64>,
    /// Test frameworks seen: imports and attributes in test files, and
    /// `package.json` dependencies.
    pub frameworks: BTreeMap<TestFramework, Tally>,
    /// Mocking libraries seen in test files.
    pub mocking: BTreeMap<MockLibrary, Tally>,
    /// End-to-end test frameworks seen in test files, `package.json` files and
    /// their config files.
    pub e2e: BTreeMap<E2eFramework, Tally>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LanguageTests {
    pub test_files: u64,
    pub test_lines: u64,
    pub production_files: u64,
    pub production_lines: u64,
}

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
    /// or `jest` in a `package.json`.
    Jest,
    /// An import of `vitest`, a `vi.` call, or `vitest` in a `package.json`.
    Vitest,
    /// An import of `mocha`, or `mocha` in a `package.json`.
    Mocha,
    /// PHPUnit imports, a base class named `*TestCase`, `#[Test]` or `@test`.
    Phpunit,
    /// A test function in a file whose imports name no listed framework.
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum E2eFramework {
    Selenium,
    Cypress,
    Playwright,
}

/// The `text` section: how much of the comment and identifier text is
/// non-ASCII or Japanese. Counts, plus shares per thousand of the totals.
///
/// Japanese means a character in Hiragana, Katakana (half-width included) or
/// the CJK ideograph blocks (Kanji, which Chinese text shares). Non-ASCII
/// means any character above U+007F, Japanese included. Comments are comment
/// nodes of the syntax tree; a string that looks like a comment is not one.
/// Identifiers are identifier tokens, each occurrence once, so library names
/// that the code calls count in the denominator.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Text {
    pub totals: TextCounts,
    pub shares: TextShares,
    pub languages: BTreeMap<SourceLanguage, TextCounts>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TextCounts {
    /// Source files read.
    pub files: u64,
    pub files_with_japanese_comments: u64,
    pub files_with_non_ascii_comments: u64,
    pub files_with_non_ascii_identifiers: u64,
    pub comments: u64,
    pub comments_non_ascii: u64,
    pub comments_japanese: u64,
    /// Characters in all comments, comment markers included.
    pub comment_chars: u64,
    pub comment_chars_non_ascii: u64,
    pub comment_chars_japanese: u64,
    pub identifiers: u64,
    pub identifiers_non_ascii: u64,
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

/// Shares of the totals in parts per thousand, rounded down. `None` when the
/// denominator is zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TextShares {
    pub comments_non_ascii_permille: Option<u64>,
    pub comments_japanese_permille: Option<u64>,
    pub comment_chars_non_ascii_permille: Option<u64>,
    pub comment_chars_japanese_permille: Option<u64>,
    pub identifiers_non_ascii_permille: Option<u64>,
    pub identifiers_japanese_permille: Option<u64>,
}

/// The `secrets` section: likely secrets counted by kind. Only counts: no
/// value, no part of one and no location is kept.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Secrets {
    /// Readable first-party text files scanned.
    pub files_scanned: u64,
    pub files_with_secrets: u64,
    /// Likely secrets of all kinds. The sum of `kinds[..].occurrences`.
    pub total: u64,
    pub kinds: BTreeMap<SecretKind, SecretCount>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SecretCount {
    pub files: u64,
    pub occurrences: u64,
}

impl SecretCount {
    pub fn add_file(&mut self, occurrences: u64) {
        self.files += 1;
        self.occurrences += occurrences;
    }
}

/// A closed list. A stretch of a line is a hit of the first rule that matches
/// it, in this order.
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
    /// `xox?-` tokens and Slack incoming-webhook URLs.
    SlackToken,
    /// `sk_live_`, `sk_test_`, `rk_live_` and `rk_test_` keys. Publishable
    /// `pk_` keys do not count.
    StripeKey,
    /// `AIza` and 35 key characters.
    GoogleApiKey,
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
