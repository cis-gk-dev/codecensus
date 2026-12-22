//! JSON with comments and trailing commas (`tsconfig.json`, `bun.lock`,
//! `wrangler.jsonc`), the one reader every extractor uses.

/// JSON with comments and trailing commas, as JSON of the same line count.
pub(super) fn strip_jsonc(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}');
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                while chars.peek().is_some_and(|next| *next != '\n') {
                    chars.next();
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for next in chars.by_ref() {
                    if next == '\n' {
                        out.push('\n');
                    }
                    if last == '*' && next == '/' {
                        break;
                    }
                    last = next;
                }
            }
            ('}' | ']', _) => {
                let kept = out.trim_end().len();
                if out[..kept].ends_with(',') {
                    out.replace_range(kept - 1..kept, " ");
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::strip_jsonc;

    #[test]
    fn comments_and_trailing_commas_go_and_strings_and_lines_stay() {
        let text = "\u{feff}{\n// one\n\"a\": \"// not, ] a \\\" comment\", /* two\n */\n\"b\": [1, 2, /* x */ ],\n}";
        let plain = strip_jsonc(text);
        let value: serde_json::Value = serde_json::from_str(&plain).unwrap();
        assert_eq!(value["a"], "// not, ] a \" comment");
        assert_eq!(value["b"][1], 2);
        assert_eq!(plain.lines().count(), text.lines().count());
    }
}
