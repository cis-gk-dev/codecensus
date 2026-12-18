//! Does a string literal look like SQL? The text is read and dropped: only the
//! yes or no leaves this module.

/// How much of a literal is read. A statement shows in its first words.
const READ_LIMIT: usize = 600;

/// True when the literal starts the way a SQL statement starts. A heuristic:
/// English that begins "Select ... from" or "Update ... set" is a hit too.
pub(super) fn looks_like_sql(raw: &str) -> bool {
    let body = raw.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '@' | '$' | '(')
    });
    let end = body
        .char_indices()
        .nth(READ_LIMIT)
        .map_or(body.len(), |(at, _)| at);
    let body = &body[..end];
    let words: Vec<&str> = body.split_whitespace().collect();
    let Some(first) = words.first() else {
        return false;
    };
    if first.starts_with('{') {
        let lower = body.to_ascii_lowercase();
        return lower.starts_with("{call ") || lower.starts_with("{?") && lower.contains("call ");
    }
    let head = first
        .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_ascii_uppercase();
    let second = words.get(1).map(|w| w.to_ascii_uppercase());
    let has = |w: &str| {
        words.iter().skip(1).any(|x| {
            x.trim_matches(|c: char| !c.is_ascii_alphanumeric())
                .eq_ignore_ascii_case(w)
        })
    };
    match head.as_str() {
        "SELECT" => {
            has("FROM")
                || words
                    .get(1)
                    .is_some_and(|w| w.starts_with('*') || w.contains('('))
                || body.contains(',')
        }
        "INSERT" => second.as_deref() == Some("INTO"),
        "UPDATE" => words.len() >= 4 && has("SET"),
        "DELETE" => second.as_deref() == Some("FROM"),
        "MERGE" => second.as_deref() == Some("INTO"),
        "CALL" => words.get(1).is_some_and(|w| {
            w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && w.contains(['(', '.', '_'])
        }),
        "EXEC" | "EXECUTE" => words.get(1).is_some_and(|w| {
            let lower = w.to_ascii_lowercase();
            lower == "immediate"
                || lower.starts_with("sp_")
                || lower.starts_with("xp_")
                || lower.starts_with("usp_")
                || w.contains(['.', '[', '@'])
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::looks_like_sql;

    #[test]
    fn statements_are_hits() {
        for sql in [
            "SELECT * FROM t",
            "  select a, b from t where x = ?",
            "\"INSERT INTO t (a) VALUES (?)\"",
            "UPDATE t SET a = 1",
            "DELETE FROM t",
            "MERGE INTO t USING u",
            "CALL do_it(?)",
            "{call do_it(?)}",
            "EXEC sp_who",
            "EXECUTE dbo.Proc @a = 1",
            "SELECT COUNT(*)",
        ] {
            assert!(looks_like_sql(sql), "{sql}");
        }
    }

    #[test]
    fn prose_and_other_words_are_not() {
        for text in [
            "Select an option",
            "Update available",
            "Delete the file",
            "Insert coin",
            "Call me",
            "Execute order",
            "",
            "hello world",
            "selected FROM",
        ] {
            assert!(!looks_like_sql(text), "{text}");
        }
    }
}
