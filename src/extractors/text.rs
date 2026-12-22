//! Text extractor: how much of the comment and identifier text is Japanese or
//! other non-ASCII. Numbers only.
//!
//! The syntax tree tells a comment from a string and an identifier from a
//! keyword, so a `//` inside a string is not a comment and a Japanese string
//! literal is neither. Java, C#, JavaScript, TypeScript, PHP, Dart, Rust, Python, Kotlin and Swift are read, and
//! the scripts of component files. The
//! engine has already decoded Shift-JIS and EUC-JP files to UTF-8, so the text
//! seen here does not depend on the file's encoding.
//!
//! The text itself never leaves this module: it is classified per character
//! and only the counts survive.

use tree_sitter::Node;

use super::parse::{is_source, source_trees};
use crate::extract::{Extractor, Failure, FileInput, Scan};
use crate::report::{permille, Sections, SourceLanguage, TextCounts, TextShares};

pub struct TextExtractor;

pub struct Read {
    language: SourceLanguage,
    counts: TextCounts,
    syntax_errors: bool,
}

/// A character of Hiragana, Katakana (half-width and extensions included) or
/// the CJK ideograph blocks.
fn is_japanese(c: char) -> bool {
    matches!(
        u32::from(c),
        0x3005 | 0x3040..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF | 0xFF66..=0xFF9F | 0x20000..=0x2A6DF
    )
}

/// `(characters, non-ASCII characters, Japanese characters)` of `text`.
fn classify(text: &str) -> (u64, u64, u64) {
    let mut chars = 0;
    let mut non_ascii = 0;
    let mut japanese = 0;
    for c in text.chars() {
        chars += 1;
        if !c.is_ascii() {
            non_ascii += 1;
            if is_japanese(c) {
                japanese += 1;
            }
        }
    }
    (chars, non_ascii, japanese)
}

/// The leaf kinds that are identifiers, per language.
fn is_identifier(language: SourceLanguage, kind: &str) -> bool {
    match language {
        SourceLanguage::Java | SourceLanguage::Csharp => {
            matches!(kind, "identifier" | "type_identifier")
        }
        SourceLanguage::Javascript | SourceLanguage::Typescript => matches!(
            kind,
            "identifier"
                | "property_identifier"
                | "shorthand_property_identifier"
                | "shorthand_property_identifier_pattern"
                | "private_property_identifier"
                | "type_identifier"
        ),
        SourceLanguage::Php => kind == "name",
        SourceLanguage::Dart => matches!(kind, "identifier" | "type_identifier"),
        SourceLanguage::Kotlin => kind == "identifier",
        SourceLanguage::Rust => matches!(
            kind,
            "identifier" | "type_identifier" | "field_identifier" | "shorthand_field_identifier"
        ),
        SourceLanguage::Python => kind == "identifier",
        SourceLanguage::Swift => matches!(kind, "simple_identifier" | "type_identifier"),
    }
}

fn read(language: SourceLanguage, roots: Vec<Node<'_>>, source: &str) -> TextCounts {
    let mut counts = TextCounts {
        files: 1,
        ..TextCounts::default()
    };
    let mut stack = roots;
    while let Some(node) = stack.pop() {
        let kind = node.kind();
        if kind.ends_with("comment") {
            let text = node.utf8_text(source.as_bytes()).unwrap_or("");
            let (chars, non_ascii, japanese) = classify(text);
            counts.comments += 1;
            counts.comment_chars += chars;
            counts.comment_chars_non_ascii += non_ascii;
            counts.comment_chars_japanese += japanese;
            counts.comments_non_ascii += u64::from(non_ascii > 0);
            counts.comments_japanese += u64::from(japanese > 0);
        } else if node.child_count() == 0 {
            if is_identifier(language, kind) {
                let text = node.utf8_text(source.as_bytes()).unwrap_or("");
                let (_, non_ascii, japanese) = classify(text);
                counts.identifiers += 1;
                counts.identifiers_non_ascii += u64::from(non_ascii > 0);
                counts.identifiers_japanese += u64::from(japanese > 0);
            }
        } else {
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
    }
    counts.files_with_japanese_comments = u64::from(counts.comments_japanese > 0);
    counts.files_with_non_ascii_comments = u64::from(counts.comments_non_ascii > 0);
    counts.files_with_non_ascii_identifiers = u64::from(counts.identifiers_non_ascii > 0);
    counts
}

impl Extractor for TextExtractor {
    /// `None` for a component whose only code is in its markup.
    type Partial = Option<Read>;

    fn name(&self) -> &'static str {
        "text"
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.text().is_some()
            && file.origin() == crate::report::Origin::FirstParty
            && is_source(file)
    }

    fn extract(&self, file: &FileInput) -> Result<Option<Read>, Failure> {
        let text = file.text().ok_or_else(Failure::internal)?;
        let Some(source) = source_trees(file)? else {
            return Ok(None);
        };
        let roots = source.trees.iter().map(|t| t.root_node()).collect();
        Ok(Some(Read {
            language: source.language,
            counts: read(source.language, roots, text),
            syntax_errors: source.syntax_errors,
        }))
    }

    fn has_syntax_errors(&self, partial: &Option<Read>) -> bool {
        partial.as_ref().is_some_and(|read| read.syntax_errors)
    }

    fn finish(&self, partials: Vec<Option<Read>>, _: &Scan, report: &mut Sections) {
        let section = &mut *report.text;
        for read in partials.into_iter().flatten() {
            section.totals.add(&read.counts);
            section
                .languages
                .entry(read.language)
                .or_default()
                .add(&read.counts);
        }
        let t = &section.totals;
        section.shares = TextShares {
            comments_non_ascii_permille: permille(t.comments_non_ascii, t.comments),
            comments_japanese_permille: permille(t.comments_japanese, t.comments),
            comment_chars_non_ascii_permille: permille(t.comment_chars_non_ascii, t.comment_chars),
            comment_chars_japanese_permille: permille(t.comment_chars_japanese, t.comment_chars),
            identifiers_non_ascii_permille: permille(t.identifiers_non_ascii, t.identifiers),
            identifiers_japanese_permille: permille(t.identifiers_japanese, t.identifiers),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{classify, is_japanese, TextExtractor};
    use crate::extract::{Extractor, FileInput};
    use crate::report::{permille, TextCounts};

    fn counts(path: &str, text: &str) -> TextCounts {
        let file = FileInput::for_test(path, text);
        TextExtractor.extract(&file).unwrap().unwrap().counts
    }

    #[test]
    fn japanese_scripts_are_told_from_other_non_ascii() {
        for c in ['あ', 'カ', 'ｶ', '漢', '々'] {
            assert!(is_japanese(c), "{c}");
        }
        for c in ['é', 'ß', 'Ж', '€', '。', 'a'] {
            assert!(!is_japanese(c), "{c}");
        }
        assert_eq!(classify("aé日"), (3, 2, 1));
    }

    #[test]
    fn java_comments_and_identifiers_are_classified() {
        let c = counts(
            "A.java",
            "// 日本語のコメント\n/* café */\n/** plain */\n\
             class A { int 顧客数 = 1; int count = 2; String s = \"// 日本語\"; }\n",
        );
        assert_eq!(c.comments, 3);
        assert_eq!(c.comments_japanese, 1);
        assert_eq!(c.comments_non_ascii, 2);
        assert_eq!(c.identifiers_japanese, 1);
        assert_eq!(c.identifiers_non_ascii, 1);
        assert_eq!(c.identifiers, 5);
        assert_eq!(c.files_with_japanese_comments, 1);
    }

    #[test]
    fn a_japanese_string_is_neither_a_comment_nor_an_identifier() {
        let c = counts(
            "a.js",
            "const s = '日本語 // x'; const t = \"/* 日本 */\";\n",
        );
        assert_eq!(c.comments, 0);
        assert_eq!(c.identifiers_non_ascii, 0);
        assert_eq!(c.comment_chars, 0);
    }

    #[test]
    fn every_language_reads_comments_and_identifiers() {
        let cases = [
            ("a.cs", "// 説明\nclass A { int 値; }\n"),
            ("a.ts", "// 説明\nconst 値: number = 1;\n"),
            ("a.tsx", "// 説明\nconst 値 = <b/>;\n"),
            ("a.php", "<?php\n// 説明\n$値 = 1;\n"),
        ];
        for (path, text) in cases {
            let c = counts(path, text);
            assert_eq!(c.comments_japanese, 1, "{path}");
            assert_eq!(c.identifiers_japanese, 1, "{path}");
        }
    }

    #[test]
    fn shares_are_permille_and_none_without_a_denominator() {
        assert_eq!(permille(1, 3), Some(333));
        assert_eq!(permille(0, 0), None);
    }
}
