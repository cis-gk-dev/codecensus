//! Token extractor: `o200k_base` token, character and byte counts for every
//! readable text file.
//!
//! The byte-pair table is compiled into the `tiktoken-rs` crate and decoded in
//! memory on first use. Nothing is downloaded and no cache file is written, so
//! the count works offline. It is an approximation of any one model's count:
//! other models tokenize differently.
//!
//! Text is counted as plain text (`count_ordinary`), so a string such as
//! `<|endoftext|>` in source is split like any other characters, never read as
//! a special token.

use tiktoken_rs::o200k_base_singleton;

use crate::extract::{Extractor, Failure, FileInput, Ident, Scan};
use crate::report::{FileTokens, LanguageKey, Origin, Sections, TokenCounts};

pub struct TokensExtractor;

pub struct Counted {
    id: Option<Ident>,
    language: Option<LanguageKey>,
    origin: Origin,
    counts: TokenCounts,
}

impl Extractor for TokensExtractor {
    type Partial = Counted;

    fn name(&self) -> &'static str {
        "tokens"
    }

    /// Every readable text file, whatever its language or origin.
    fn wants(&self, file: &FileInput) -> bool {
        file.text().is_some()
    }

    fn extract(&self, file: &FileInput) -> Result<Counted, Failure> {
        let text = file.text().ok_or_else(Failure::internal)?;
        Ok(Counted {
            id: file.id().cloned(),
            language: file.language().map(LanguageKey::from),
            origin: file.origin(),
            counts: TokenCounts {
                files: 1,
                tokens: o200k_base_singleton().count_ordinary(text) as u64,
                chars: text.chars().count() as u64,
                bytes: file.size_bytes(),
            },
        })
    }

    fn finish(&self, partials: Vec<Counted>, _: &Scan, report: &mut Sections) {
        let tokens = &mut report.tokens;
        for file in partials {
            match file.origin {
                Origin::FirstParty => {
                    tokens.totals.add(&file.counts);
                    if let Some(language) = file.language {
                        tokens
                            .languages
                            .entry(language)
                            .or_default()
                            .add(&file.counts);
                    }
                }
                Origin::Generated => tokens.generated.add(&file.counts),
                Origin::Vendored => tokens.vendored.add(&file.counts),
            }
            if let Some(id) = file.id {
                tokens.files.push(FileTokens {
                    id,
                    tokens: file.counts.tokens,
                    chars: file.counts.chars,
                    bytes: file.counts.bytes,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TokenCounts, TokensExtractor};
    use crate::extract::{Extractor, FileInput};

    fn counts(text: &str) -> TokenCounts {
        let file = FileInput::for_test("a.txt", text);
        TokensExtractor.extract(&file).unwrap().counts
    }

    #[test]
    fn counts_known_o200k_tokens() {
        // "hello world" is two tokens in o200k_base: "hello", " world".
        assert_eq!(counts("hello world").tokens, 2);
        assert_eq!(counts("").tokens, 0);
    }

    #[test]
    fn counts_characters_not_bytes_for_chars() {
        let c = counts("héllo 日本");
        assert_eq!(c.chars, 8);
        assert_eq!(c.bytes, "héllo 日本".len() as u64);
        assert!(c.bytes > c.chars);
    }

    #[test]
    fn special_token_text_is_ordinary_text() {
        assert!(counts("<|endoftext|>").tokens > 1);
    }
}
