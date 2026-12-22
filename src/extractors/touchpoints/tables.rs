//! The tables that `CREATE TABLE` statements name, in a SQL file or in a string
//! of the code. Names are compared and counted, and dropped.

use std::collections::BTreeSet;

/// The next word of a statement, and what follows it. A quoted name is one word.
pub(super) fn word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let close = match text.chars().next() {
        Some('"') => '"',
        Some('`') => '`',
        Some('[') => ']',
        _ => {
            let end = text
                .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$' | '{' | '}' | '%')))
                .unwrap_or(text.len());
            return text.split_at(end);
        }
    };
    // A name is short, so an open quote is not searched to the end.
    match text
        .char_indices()
        .skip(1)
        .take(130)
        .find(|(_, c)| *c == close)
    {
        Some((end, _)) => (&text[1..end], &text[end + 1..]),
        None => ("", ""),
    }
}

/// A name with its schema: the last part, in lower case.
pub(super) fn name(mut text: &str) -> (String, &str) {
    // A template literal in source escapes the quotes of its SQL.
    loop {
        let (part, rest) = word(text.trim_start().trim_start_matches('\\'));
        let rest = rest.strip_prefix('\\').unwrap_or(rest);
        match rest.strip_prefix('.') {
            Some(next) if !part.is_empty() => text = next,
            _ => return (part.trim_end_matches('\\').to_lowercase(), rest),
        }
    }
}

pub(super) fn is(word: &str, expected: &[&str]) -> bool {
    expected.iter().any(|e| word.eq_ignore_ascii_case(e))
}

/// The table that a statement creates, from the text after `CREATE`.
fn creates(mut text: &str) -> Option<String> {
    loop {
        let (next, rest) = word(text);
        text = rest;
        if is(next, &["table"]) {
            break;
        }
        if !is(
            next,
            &[
                "global", "unlogged", "virtual", "external", "foreign", "or", "replace",
            ],
        ) {
            return None;
        }
    }
    if is(word(text).0, &["if"]) {
        for expected in ["if", "not", "exists"] {
            let (next, rest) = word(text);
            if !is(next, &[expected]) {
                return None;
            }
            text = rest;
        }
    }
    let (name, rest) = name(text);
    let follows = rest.trim_start().starts_with('(')
        || is(word(rest).0, &["as", "using", "like", "partition"]);
    let fixed = !name.is_empty() && !name.contains(['$', '{', '}', '%', '#']);
    (follows && fixed).then_some(name)
}

/// The distinct tables a text creates. One that it renames was made for that.
pub(super) fn created(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    if !text
        .as_bytes()
        .windows(6)
        .any(|word| word.eq_ignore_ascii_case(b"create"))
    {
        return found;
    }
    let mut renamed = BTreeSet::new();
    let mut statement = String::new();
    let mut read = |statement: &str| {
        for (at, _) in statement.match_indices(['c', 'C', 'a', 'A']) {
            let before = statement[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let (verb, rest) = word(&statement[at..]);
            if is(verb, &["create"]) {
                found.extend(creates(rest));
            } else if is(verb, &["alter"]) && is(word(rest).0, &["table"]) {
                let (from, rest) = name(word(rest).1);
                if is(word(rest).0, &["rename"]) && is(word(word(rest).1).0, &["to"]) {
                    renamed.insert(from);
                }
            }
        }
    };
    for line in text.lines() {
        if !line.trim_start().starts_with("--") {
            statement.push_str(line);
            statement.push('\n');
        }
    }
    read(&statement);
    found.retain(|name| !renamed.contains(name));
    found
}

#[cfg(test)]
mod tests {
    use super::created;

    fn names(text: &str) -> Vec<String> {
        created(text).into_iter().collect()
    }

    #[test]
    fn names_are_read_in_every_quoting() {
        assert_eq!(
            names(
                "create table a (x int); CREATE TABLE IF NOT EXISTS \"s\".\"B\" (x int);\n\
                 CREATE UNLOGGED TABLE `c`(x int); CREATE TABLE [dbo].[d] (x int);\n\
                 CREATE VIRTUAL TABLE e USING fts5(x); CREATE TABLE \\`f\\` (x int);"
            ),
            ["a", "b", "c", "d", "e", "f"]
        );
    }

    #[test]
    fn prose_temporary_and_built_names_are_not_tables() {
        for text in [
            "Create table view for users",
            "CREATE TEMP TABLE a (x int)",
            "CREATE TABLE ${name} (x int)",
            "CREATE TABLE %s (x int)",
            "-- CREATE TABLE a (x int)",
            "recreate table a (x int)",
            "CREATE TABLE \"a",
            "CREATE TABLE new_a (x int); ALTER TABLE new_a RENAME TO a;",
        ] {
            assert!(names(text).is_empty(), "{text}");
        }
    }
}
