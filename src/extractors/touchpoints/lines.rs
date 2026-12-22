//! On which line a quoted text first stands, for a parsed JSON or TOML file
//! whose parser gives no positions.

use std::collections::HashMap;

/// The first line of every quoted text. Built in one pass: a search of the
/// file for each name is quadratic in a file of names.
pub(super) struct QuotedLines<'a>(HashMap<&'a str, u64>);

impl<'a> QuotedLines<'a> {
    pub fn new(text: &'a str) -> Self {
        let mut lines = HashMap::new();
        for (index, line) in text.lines().enumerate() {
            for quote in ['"', '\''] {
                // The text before the first quote and after the last is not
                // quoted.
                let mut parts = line.split(quote).skip(1).peekable();
                while let Some(part) = parts.next() {
                    if parts.peek().is_some() {
                        lines.entry(part).or_insert(index as u64 + 1);
                    }
                }
            }
        }
        Self(lines)
    }

    /// The 1-based line, or `None` for a text the file writes another way, with
    /// an escape for example.
    pub fn of(&self, quoted: &str) -> Option<u64> {
        self.0.get(quoted).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::QuotedLines;

    #[test]
    fn a_text_is_found_whole_and_where_it_first_stands() {
        let lines =
            QuotedLines::new("{\r\n\"MYDB\": 1,\r\n\"a\": \"DB\",\r\n\"b\": \"DB\"}\nc = 'K'\n");
        assert_eq!(lines.of("DB"), Some(3));
        assert_eq!(lines.of("K"), Some(5));
        assert_eq!(lines.of("c"), None);
    }
}
