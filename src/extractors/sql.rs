//! SQL as tokens, as statements, and as what the statements do to tables: the
//! one reader for SQL files and for SQL in a string of code.
//!
//! A light reader, not a parser of one dialect. Comments, strings, quoted names
//! and dollar-quoted bodies are one token each, so nothing inside them ends a
//! statement or starts one. The body of a trigger, function or procedure runs
//! later and does nothing here; the body of a `DO` block runs now. Where the
//! text cannot tell, the statement does nothing.

use std::borrow::Cow;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Tok {
    /// An unquoted word, uppercased. Keywords and names alike.
    Word(String),
    /// A `"..."` name.
    Quoted,
    /// A `` `...` `` name (MySQL).
    Backtick,
    /// A `[...]` name (T-SQL).
    Bracket,
    /// A `'...'` literal, with its `E` or `N`.
    Str,
    /// A `$$...$$` or `$tag$...$tag$` body (PostgreSQL).
    Dollar,
    /// `@name`, `@@name`.
    Var,
    Comment,
    Sym(char),
}

pub(super) struct Token {
    pub tok: Tok,
    pub line_start: bool,
    start: usize,
    end: usize,
}

fn is_word_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_word_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'#')
}

/// What the tokens so far say about how to read the next ones.
#[derive(Default)]
struct Lexer {
    out: Vec<Token>,
    /// The last token that is not a comment.
    last: Option<usize>,
    line_start: bool,
    executable_depth: usize,
    /// The text is MySQL, so a backslash in a string escapes: a name was
    /// quoted, a table has an engine, or a string only reads that way.
    mysql: bool,
    /// `mysql` was given and does not change.
    fixed: bool,
    /// A string or a quoted name runs to the end of the text.
    unclosed: bool,
    /// The end of a statement that `DELIMITER` set.
    delimiter: Option<String>,
    /// Inside `COPY ... FROM stdin`, whose rows follow the statement.
    copy: Rows,
    /// A comment in a comment did not balance: comments of this file do not
    /// nest. Kept, so that no file is read twice.
    flat_comments: bool,
}

#[derive(Default, PartialEq, Eq)]
enum Rows {
    #[default]
    No,
    Started,
    FromInput,
}

impl Lexer {
    fn push(&mut self, tok: Tok, start: usize, end: usize) {
        let line_start = self.line_start;
        if tok != Tok::Comment {
            self.last = Some(self.out.len());
            self.line_start = false;
        }
        self.out.push(Token {
            tok,
            line_start,
            start,
            end,
        });
    }

    fn after_word(&self, words: &[&str]) -> bool {
        self.last
            .and_then(|at| word(&self.out[at]))
            .is_some_and(|last| words.contains(&last))
    }

    /// A `#` outside a word is a MySQL line comment, except where it begins a
    /// T-SQL temporary name: right after one of the words that take a name, on
    /// the same line, and followed by a name character. `#>` and `#>>` are
    /// operators of PostgreSQL.
    fn is_hash_comment(&self, next: Option<&u8>) -> bool {
        let name_follows = next.is_some_and(|&n| is_word_char(n));
        let takes_name = !self.line_start && self.after_word(BEFORE_TEMP_NAME);
        !(name_follows && takes_name) && next != Some(&b'>')
    }

    /// The end of the comment that opens at `open`. Only some dialects nest
    /// comments: one that does not balance ends at the first `*/`.
    fn comment_end(&mut self, text: &str, open: usize) -> usize {
        let b = text.as_bytes();
        if !self.flat_comments {
            let mut depth = 1;
            let mut i = open + 2;
            while i + 1 < b.len() {
                match &b[i..i + 2] {
                    b"*/" => depth -= 1,
                    b"/*" => depth += 1,
                    _ => {
                        i += 1;
                        continue;
                    }
                }
                i += 2;
                if depth == 0 {
                    return i;
                }
            }
            self.flat_comments = true;
        }
        text[open + 2..]
            .find("*/")
            .map_or(b.len(), |close| open + 2 + close + 2)
    }

    /// The end of the string or name that opens at `open`.
    fn quote_end(&mut self, b: &[u8], open: usize, escapes: bool) -> usize {
        let quoted = quote_end(b, open, self.mysql || escapes);
        self.unclosed |= !quoted.closed;
        if quoted.escaped && !escapes {
            self.is_mysql();
        }
        quoted.end
    }

    fn is_mysql(&mut self) {
        self.mysql |= !self.fixed;
    }

    /// True when the next token is the first of a statement.
    fn between_statements(&self) -> bool {
        self.last
            .is_none_or(|at| matches!(self.out[at].tok, Tok::Sym(';' | '/')))
    }

    fn ends_statement(&self, rest: &str) -> Option<usize> {
        match &self.delimiter {
            Some(delimiter) if rest.starts_with(delimiter.as_str()) => Some(delimiter.len()),
            _ => None,
        }
    }
}

/// Words after which a `#` starts a T-SQL temporary name (`#tmp`), not a
/// MySQL line comment.
const BEFORE_TEMP_NAME: &[&str] = &[
    "TABLE",
    "INTO",
    "FROM",
    "JOIN",
    "UPDATE",
    "EXISTS",
    "PROC",
    "PROCEDURE",
    "FUNCTION",
    "VIEW",
    "EXEC",
    "EXECUTE",
    "ON",
    "TRUNCATE",
    "DELETE",
    "INDEX",
    "TRIGGER",
];

/// A backslash before a quote has two readings. When the first one leaves a
/// string open to the end of the text, the reading that closes it is right.
pub(super) fn tokens(text: &str) -> Vec<Token> {
    let first = lex(text, None);
    if !first.unclosed || !text.contains('\\') {
        return first.out;
    }
    [true, false]
        .into_iter()
        .map(|mysql| lex(text, Some(mysql)))
        .find(|other| !other.unclosed)
        .unwrap_or(first)
        .out
}

fn lex(text: &str, mysql: Option<bool>) -> Lexer {
    let b = text.as_bytes();
    let mut lexer = Lexer {
        line_start: true,
        mysql: mysql.unwrap_or(false),
        fixed: mysql.is_some(),
        ..Lexer::default()
    };
    let line_end = |from: usize| {
        let rest = b[from..].iter().position(|c| *c == b'\n');
        rest.map_or(b.len(), |n| from + n)
    };
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            lexer.line_start = true;
            i += 1;
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        if let Some(length) = lexer.ends_statement(&text[i..]) {
            i += length;
            lexer.push(Tok::Sym(';'), start, i);
            continue;
        }
        let prev_word = i > 0 && (is_word_char(b[i - 1]) || matches!(b[i - 1], b']' | b')'));
        let next = b.get(i + 1);
        let tok = if c == b'-' && next == Some(&b'-') {
            i = line_end(i);
            Tok::Comment
        } else if c == b'/' && next == Some(&b'*') {
            if let Some(opener) = executable_comment_opener(&b[i..]) {
                // MySQL and MariaDB run the body of `/*!NNNNN ... */`; so
                // does mysqldump's output for triggers and views.
                i += opener;
                lexer.executable_depth += 1;
                continue;
            }
            i = lexer.comment_end(text, i);
            Tok::Comment
        } else if c == b'*' && lexer.executable_depth > 0 && next == Some(&b'/') {
            lexer.executable_depth -= 1;
            i += 2;
            continue;
        } else if c == b'#' && !prev_word && lexer.is_hash_comment(next) {
            i = line_end(i);
            Tok::Comment
        } else if c == b'\'' {
            i = lexer.quote_end(b, i, false);
            Tok::Str
        } else if !prev_word && matches!(c, b'E' | b'e' | b'N' | b'n') && next == Some(&b'\'') {
            i = lexer.quote_end(b, i + 1, c.eq_ignore_ascii_case(&b'E'));
            Tok::Str
        } else if c == b'"' {
            i = lexer.quote_end(b, i, false);
            Tok::Quoted
        } else if c == b'`' {
            let quoted = quote_end(b, i, false);
            i = quoted.end;
            lexer.unclosed |= !quoted.closed;
            lexer.is_mysql();
            Tok::Backtick
        } else if c == b'[' && !prev_word {
            match b[i..].iter().take(130).position(|&x| x == b']') {
                Some(close) if !b[i..i + close].contains(&b'\n') => {
                    i += close + 1;
                    Tok::Bracket
                }
                _ => {
                    i += 1;
                    Tok::Sym('[')
                }
            }
        } else if c == b'$' && !prev_word {
            match dollar_tag_len(&b[i..]) {
                Some(tag) => {
                    let delimiter = &text[i..i + tag];
                    i = text[i + tag..]
                        .find(delimiter)
                        .map_or(b.len(), |close| i + tag + close + tag);
                    Tok::Dollar
                }
                None => {
                    i += 1;
                    Tok::Sym('$')
                }
            }
        } else if c == b'@' && !prev_word && next.is_some_and(|&n| is_word_start(n) || n == b'@') {
            i += 1;
            while i < b.len() && (is_word_char(b[i]) || b[i] == b'@') {
                i += 1;
            }
            Tok::Var
        } else {
            let first = text[i..].chars().next().unwrap_or(' ');
            if first.is_alphanumeric() || first == '_' {
                for c in text[i..].chars() {
                    let of_word = c.is_alphanumeric() || matches!(c, '_' | '$' | '#');
                    if !of_word || lexer.ends_statement(&text[i..]).is_some() {
                        break;
                    }
                    i += c.len_utf8();
                }
                Tok::Word(text[start..i].to_ascii_uppercase())
            } else {
                // One whole character, so multi-byte text never splits.
                i += first.len_utf8();
                Tok::Sym(first)
            }
        };
        match &tok {
            Tok::Word(word) if word == "DELIMITER" && lexer.line_start => {
                let end = line_end(i);
                // The client takes the first word and leaves the rest.
                let set = text[i..end].split_whitespace().next().unwrap_or("");
                let custom = !matches!(set, "" | ";") && set.len() <= 16;
                lexer.delimiter = custom.then(|| set.to_string());
                lexer.push(tok, start, i);
                lexer.push(Tok::Sym(';'), end, end);
                i = end;
                continue;
            }
            // A remark of SQL*Plus.
            Tok::Word(word)
                if matches!(word.as_str(), "REM" | "REMARK")
                    && lexer.line_start
                    && lexer.between_statements() =>
            {
                i = line_end(i);
                lexer.push(Tok::Comment, start, i);
                continue;
            }
            Tok::Word(word) if word == "AUTO_INCREMENT" => lexer.is_mysql(),
            // A column can be named `engine` too.
            Tok::Word(word)
                if matches!(word.as_str(), "INNODB" | "MYISAM")
                    && lexer
                        .last
                        .is_some_and(|at| lexer.out[at].tok == Tok::Sym('=')) =>
            {
                lexer.is_mysql();
            }
            Tok::Word(word) if word == "COPY" => lexer.copy = Rows::Started,
            Tok::Word(word) if word == "STDIN" && lexer.copy == Rows::Started => {
                lexer.copy = Rows::FromInput;
            }
            Tok::Sym(';') if std::mem::take(&mut lexer.copy) == Rows::FromInput => {
                lexer.push(tok, start, i);
                i = text[i..].find("\n\\.").map_or(b.len(), |rows| i + rows + 3);
                continue;
            }
            _ => {}
        }
        lexer.push(tok, start, i);
    }
    lexer
}

/// The length of the `/*!`, `/*!NNNNN` or `/*M!NNNNN` opener at the start of
/// `b`, if it is one. A `/*+` hint and a plain comment are not.
fn executable_comment_opener(b: &[u8]) -> Option<usize> {
    let mut i = 2;
    if b.get(i) == Some(&b'M') {
        i += 1;
    }
    if b.get(i) != Some(&b'!') {
        return None;
    }
    i += 1;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    Some(i)
}

struct QuoteEnd {
    /// The index after the closing quote, or the end of the text.
    end: usize,
    closed: bool,
    /// A backslash escaped a quote.
    escaped: bool,
}

/// Finds the closing quote. A doubled quote is an escaped one. After a backslash
/// it is one in MySQL and in an `E'...'`; elsewhere a backslash is itself, unless
/// the string would then end inside a word (`'it\'s'`). That word shows how the
/// rest is written.
fn quote_end(b: &[u8], open: usize, mut backslash: bool) -> QuoteEnd {
    let quote = b[open];
    let mut i = open + 1;
    let mut escaped = false;
    while i < b.len() {
        if b[i] == b'\\' && quote != b'`' {
            if b.get(i + 1) == Some(&quote) {
                let in_word = b.get(i + 2).is_some_and(u8::is_ascii_alphanumeric);
                backslash |= in_word;
                escaped |= in_word;
                let doubled = b.get(i + 2) == Some(&quote);
                i += if backslash || doubled { 2 } else { 1 };
            } else {
                i += 2;
            }
        } else if b[i] == quote {
            if b.get(i + 1) == Some(&quote) {
                i += 2;
                continue;
            }
            return QuoteEnd {
                end: i + 1,
                closed: true,
                escaped,
            };
        } else {
            i += 1;
        }
    }
    QuoteEnd {
        end: b.len(),
        closed: false,
        escaped,
    }
}

/// The length of a `$tag$` opener at the start of `b`, if it is one. A tag is a
/// name, so it is short, and a long run of `$` and letters is not searched over
/// and over.
fn dollar_tag_len(b: &[u8]) -> Option<usize> {
    let tag = b[1..]
        .iter()
        .take(64)
        .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_')
        .count();
    (b.get(tag + 1) == Some(&b'$') && (tag == 0 || is_word_start(b[1]))).then_some(tag + 2)
}

fn word(token: &Token) -> Option<&str> {
    match &token.tok {
        Tok::Word(word) => Some(word),
        _ => None,
    }
}

/// Where a text of SQL stands. A string of code can be a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    File,
    Code,
}

/// What a statement does to a table. A name is the last part of the one
/// written, in lower case, and empty when it cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Act {
    Create {
        table: String,
        temporary: bool,
    },
    Rename {
        from: String,
        to: String,
    },
    /// Changes the columns, keys or settings of a table.
    Alter(String),
    AlterType,
    DropColumn(String),
    DropTable(String),
    /// Writes, changes or deletes rows.
    Write(String),
}

/// What a text does, in order, without the part that takes it back
/// (`-- +goose Down`).
pub(super) fn acts(text: &str, place: Place) -> Vec<Act> {
    let mut reader = Reader {
        place,
        out: Vec::new(),
    };
    match place {
        Place::File => reader.read(text, false),
        Place::Code => reader.read(&unescaped(text), false),
    }
    reader.out
}

/// The distinct tables a text creates for good. A table that the same text
/// renames or drops after it creates it was made for a copy, and a name built at
/// run time is unknown.
pub(super) fn created(text: &str, place: Place) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut words = text.as_bytes().windows(6);
    if !words.any(|word| word.eq_ignore_ascii_case(b"create")) {
        return found;
    }
    for act in acts(text, place) {
        match act {
            Act::Create {
                table,
                temporary: false,
            } if !table.is_empty() && !table.contains(['$', '{', '}', '%', '#', '?']) => {
                found.insert(table);
            }
            Act::Rename { from: table, .. } | Act::DropTable(table) => {
                found.remove(&table);
            }
            _ => {}
        }
    }
    found
}

/// The text a literal of source code stands for, as far as SQL needs it.
fn unescaped(literal: &str) -> Cow<'_, str> {
    if !literal.contains('\\') {
        return Cow::Borrowed(literal);
    }
    let mut out = String::with_capacity(literal.len());
    let mut chars = literal.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | '\n') => out.push('\n'),
            Some('r' | 't') => out.push(' '),
            Some(escaped) => out.push(escaped),
            None => {}
        }
    }
    Cow::Owned(out)
}

/// The direction a comment sets, in the marks of goose, sql-migrate, dbmate and
/// the tools that write the word alone.
fn direction(comment: &str) -> Option<bool> {
    // `-- ROLLBACK;` is a statement that is commented out, and `--rollback` in
    // Liquibase says that one change has no way back.
    if comment.contains(';') || comment.trim_end().eq_ignore_ascii_case("--rollback") {
        return None;
    }
    // A mark is a line of its own, not the end of a long text.
    let comment = comment.get(..200).unwrap_or(comment).to_ascii_lowercase();
    let any = |marks: &[&str]| marks.iter().any(|mark| comment.contains(mark));
    let word = comment.trim_matches(|c: char| !c.is_alphanumeric());
    if any(&[
        "+goose down",
        "+migrate down",
        "migrate:down",
        "@undo",
        "!downs",
    ]) || matches!(word, "down" | "down migration" | "rollback")
    {
        Some(true)
    } else if any(&["+goose up", "+migrate up", "migrate:up", "!ups"])
        || matches!(word, "up" | "up migration")
    {
        Some(false)
    } else {
        None
    }
}

/// First words of a block, in which a statement can start on the same line.
const BLOCKS: &[&str] = &[
    "BEGIN",
    "DECLARE",
    "ELSE",
    "ELSIF",
    "EXCEPTION",
    "FOR",
    "IF",
    "LOOP",
    "WHEN",
    "WHILE",
];

/// Objects a statement creates or alters that hold no code.
const NO_ROUTINES: &[&str] = &[
    "DATABASE",
    "DOMAIN",
    "EXTENSION",
    "INDEX",
    "POLICY",
    "ROLE",
    "RULE",
    "SCHEMA",
    "SEQUENCE",
    "TABLE",
    "TYPE",
    "USER",
    "VIEW",
];

fn starts_routine(tokens: &[Token]) -> bool {
    if !matches!(tokens.first().and_then(word), Some("CREATE" | "ALTER")) {
        return false;
    }
    let mut words = tokens.iter().skip(1).take(14).filter_map(word);
    let object = words.find(|word| {
        NO_ROUTINES.contains(word)
            || matches!(
                *word,
                "TRIGGER" | "FUNCTION" | "PROCEDURE" | "PROC" | "PACKAGE" | "EVENT"
            )
    });
    object.is_some_and(|word| !NO_ROUTINES.contains(&word))
}

/// How far the body of a trigger, function or procedure goes.
#[derive(Default)]
struct Routine {
    /// `AS` with no quoted body: in T-SQL and Oracle the rest of the batch is
    /// the body, up to a `GO` or `/`.
    batch: bool,
    referencing: bool,
    began: bool,
    blocks: usize,
    parens: usize,
}

impl Routine {
    /// Takes one token, and says whether the routine ends with it.
    fn ends(&mut self, tokens: &[Token], at: usize, last_separator: Option<usize>) -> bool {
        let next = tokens.get(at + 1);
        let next_word = next.filter(|next| !next.line_start).and_then(word);
        let previous = at.checked_sub(1).and_then(|at| word(&tokens[at]));
        match &tokens[at].tok {
            Tok::Sym('(') => self.parens += 1,
            Tok::Sym(')') => self.parens = self.parens.saturating_sub(1),
            Tok::Sym(';') if self.batch => {
                let last = last_separator.is_none_or(|separator| separator < at);
                return last && self.began && self.blocks == 0;
            }
            Tok::Sym(';') => return self.blocks == 0,
            Tok::Word(word) => match word.as_str() {
                "REFERENCING" => self.referencing = true,
                // Who runs it (`EXECUTE AS CALLER`), and a test for a value.
                "AS" if matches!(previous, Some("EXECUTE" | "EXEC")) => {}
                "IS" if matches!(next_word, Some("NULL" | "NOT" | "TRUE" | "FALSE")) => {}
                "AS" | "IS" if self.parens == 0 && !self.began && !self.referencing => {
                    self.batch |= next.and_then(|next| self::word(next)).is_some();
                }
                "BEGIN" if !matches!(next_word, Some("TRAN" | "TRANSACTION")) => {
                    self.began = true;
                    self.blocks += 1;
                }
                "CASE" if at == 0 || self::word(&tokens[at - 1]) != Some("END") => self.blocks += 1,
                "END" if !matches!(next_word, Some("IF" | "LOOP" | "WHILE" | "REPEAT" | "FOR")) => {
                    self.blocks = self.blocks.saturating_sub(1);
                }
                _ => {}
            },
            _ => {}
        }
        false
    }
}

/// `GO` or `/` alone on a line: the end of a batch in T-SQL and in Oracle. `GO`
/// can have a count or a `;`.
fn is_separator(tokens: &[Token], at: usize) -> bool {
    let token = &tokens[at];
    let mark = token.tok == Tok::Sym('/') || word(token) == Some("GO");
    let ends_line = |at: usize| tokens.get(at).is_none_or(|next| next.line_start);
    let counted = word(token) == Some("GO")
        && tokens.get(at + 1).is_some_and(|next| {
            next.tok == Tok::Sym(';')
                || word(next).is_some_and(|n| n.bytes().all(|c| c.is_ascii_digit()))
        })
        && ends_line(at + 2);
    mark && token.line_start && (ends_line(at + 1) || counted)
}

/// True when a statement that needs no `;` before it starts at a token. The
/// same words inside a statement (`ON CONFLICT DO UPDATE SET`, `ALTER COLUMN`,
/// `DROP COLUMN`) have another word before or after them.
fn starts_statement(tokens: &[Token], at: usize) -> bool {
    let at_word = |at: usize| tokens.get(at).and_then(word).unwrap_or("");
    let before = at.checked_sub(1).map_or("", at_word);
    let next = at_word(at + 1);
    match at_word(at) {
        "CREATE" => !matches!(before, "GRANT" | "REVOKE" | "DENY"),
        "ALTER" | "DROP" => {
            before != "OR"
                && matches!(
                    next,
                    "TABLE"
                        | "TYPE"
                        | "VIEW"
                        | "SCHEMA"
                        | "DATABASE"
                        | "SEQUENCE"
                        | "FUNCTION"
                        | "PROCEDURE"
                        | "PROC"
                        | "TRIGGER"
                )
        }
        "INSERT" => matches!(next, "INTO" | "IGNORE" | "OR"),
        "MERGE" => next == "INTO",
        "DELETE" => next == "FROM",
        "TRUNCATE" => next == "TABLE",
        "UPDATE" => {
            tokens
                .get(at + 1)
                .is_some_and(|next| word(next) != Some("SET"))
                && !matches!(
                    before,
                    "ON" | "KEY" | "DO" | "FOR" | "AFTER" | "BEFORE" | "OF" | "OR" | "GRANT"
                )
        }
        "EXEC" | "EXECUTE" => next == "SP_RENAME",
        _ => false,
    }
}

/// True when an `UPDATE` says what it sets. In code the `SET` can end the
/// string, and a sentence with the word sets nothing.
fn sets(tokens: &[Token], code: bool) -> bool {
    let set = tokens.iter().position(|token| word(token) == Some("SET"));
    set.is_some_and(|set| {
        let values = &tokens[set + 1..];
        !code
            || values.is_empty()
            || values
                .iter()
                .any(|token| matches!(token.tok, Tok::Sym('=' | '$' | '{' | '%' | '?')))
    })
}

struct Reader {
    place: Place,
    out: Vec<Act>,
}

impl Reader {
    fn read(&mut self, text: &str, in_block: bool) {
        let mut tokens = tokens(text);
        let mut turns: Vec<(usize, bool)> = Vec::new();
        let mut kept = 0;
        tokens.retain(|token| {
            let keep = token.tok != Tok::Comment;
            if keep {
                kept += 1;
            } else if let Some(back) = direction(&text[token.start..token.end]) {
                turns.push((kept, back));
            }
            keep
        });
        let last_separator = (0..tokens.len())
            .rev()
            .find(|at| is_separator(&tokens, *at));
        let mut turns = turns.into_iter().peekable();
        let mut back = false;
        let mut from = 0;
        let mut parens = 0usize;
        let mut routine: Option<Routine> = None;
        for at in 0..tokens.len() {
            let mut ends = is_separator(&tokens, at);
            while let Some((_, turn)) = turns.next_if(|(turn, _)| *turn == at) {
                self.statement(text, &tokens[from..at], back);
                (from, back) = (at, turn);
                routine = None;
            }
            if let Some(body) = &mut routine {
                if ends || body.ends(&tokens, at, last_separator) {
                    routine = None;
                }
                from = at + 1;
                parens = 0;
                continue;
            }
            let first = tokens.get(from).and_then(word).unwrap_or("");
            match &tokens[at].tok {
                Tok::Sym(';') => ends = true,
                Tok::Sym('(') => parens += 1,
                Tok::Sym(')') => parens = parens.saturating_sub(1),
                Tok::Dollar if first == "DO" && !in_block => {
                    if !back {
                        let body = &text[tokens[at].start..tokens[at].end];
                        let tag = dollar_tag_len(body.as_bytes()).unwrap_or(0);
                        let body = body.get(tag..body.len().saturating_sub(tag));
                        self.read(body.unwrap_or(""), true);
                    }
                }
                Tok::Word(_)
                    if at > from
                        && parens == 0
                        && (tokens[at].line_start || BLOCKS.contains(&first))
                        && starts_statement(&tokens, at) =>
                {
                    self.statement(text, &tokens[from..at], back);
                    from = at;
                }
                _ => {}
            }
            if ends {
                self.statement(text, &tokens[from..at], back);
                from = at + 1;
                parens = 0;
            } else if from == at && starts_routine(&tokens[at..]) {
                routine = Some(Routine::default());
            }
        }
        self.statement(text, &tokens[from.min(tokens.len())..], back);
    }

    fn statement(&mut self, text: &str, tokens: &[Token], back: bool) {
        if back || tokens.is_empty() {
            return;
        }
        let mut at = Cursor {
            text,
            tokens,
            at: 0,
        };
        let code = self.place == Place::Code;
        let out = &mut self.out;
        match at.next_word() {
            "CREATE" => out.extend(at.create()),
            "ALTER" => match at.next_word() {
                "TABLE" => at.alter_table(out),
                "TYPE" => out.push(Act::AlterType),
                _ => {}
            },
            "RENAME" if at.skip(&["TABLE", "TABLES"]) => {
                while let Some(from) = at.name() {
                    if !at.skip(&["TO"]) {
                        break;
                    }
                    let to = at.name().unwrap_or_default();
                    out.push(Act::Rename { from, to });
                    if !at.comma() {
                        break;
                    }
                }
            }
            "DROP" => match at.next_word() {
                "TABLE" => {
                    at.skip(&["IF", "EXISTS"]);
                    while let Some(table) = at.name() {
                        out.push(Act::DropTable(table));
                        if !at.comma() {
                            break;
                        }
                    }
                }
                "COLUMN" if code => out.push(Act::DropColumn(String::new())),
                _ => {}
            },
            "INSERT" | "REPLACE" | "UPSERT" => {
                let options = &[
                    "LOW_PRIORITY",
                    "DELAYED",
                    "HIGH_PRIORITY",
                    "IGNORE",
                    "OR",
                    "REPLACE",
                    "ABORT",
                    "FAIL",
                    "ROLLBACK",
                    "OVERWRITE",
                ];
                at.skip(options);
                if at.skip(&["INTO", "TABLE"]) || !code {
                    out.extend(at.name().map(Act::Write));
                }
            }
            "MERGE" if at.skip(&["INTO"]) || !code => out.extend(at.name().map(Act::Write)),
            "UPDATE" if sets(tokens, code) => {
                at.skip(&[
                    "ONLY",
                    "LOW_PRIORITY",
                    "OR",
                    "IGNORE",
                    "REPLACE",
                    "ABORT",
                    "FAIL",
                    "ROLLBACK",
                ]);
                out.extend(at.name().map(Act::Write));
            }
            "DELETE" if at.skip(&["FROM", "ONLY"]) || !code => {
                out.extend(at.name().map(Act::Write));
            }
            "TRUNCATE" if at.skip(&["TABLE", "ONLY"]) || !code => {
                out.extend(at.name().map(Act::Write));
            }
            "COPY" => {
                let table = at.name();
                if tokens.iter().any(|token| word(token) == Some("FROM")) {
                    out.extend(table.map(Act::Write));
                }
            }
            "LOAD" => {
                let into = tokens.iter().position(|token| word(token) == Some("INTO"));
                if let Some(into) = into {
                    at.at = into + 1;
                    at.skip(&["TABLE"]);
                    out.extend(at.name().map(Act::Write));
                }
            }
            "EXEC" | "EXECUTE" if at.next_word() == "SP_RENAME" => {
                out.push(Act::Alter(String::new()));
            }
            // A query with names in front can end in a write, or hold one.
            "WITH" => {
                for (index, pair) in tokens.windows(2).enumerate() {
                    let opens = matches!(pair[0].tok, Tok::Sym('(' | ')'));
                    let verb = word(&pair[1]).unwrap_or("");
                    if opens && matches!(verb, "INSERT" | "UPDATE" | "DELETE" | "MERGE") {
                        at.at = index + 2;
                        at.skip(&["INTO", "FROM", "ONLY"]);
                        out.extend(at.name().map(Act::Write));
                    }
                }
            }
            _ => {}
        }
    }
}

/// Words after `DROP` in an `ALTER TABLE` that are not a column.
const NOT_A_COLUMN: &[&str] = &[
    "CHECK",
    "CONSTRAINT",
    "DEFAULT",
    "FOREIGN",
    "INDEX",
    "KEY",
    "PARTITION",
    "PERIOD",
    "PRIMARY",
    "UNIQUE",
];

struct Cursor<'a> {
    text: &'a str,
    tokens: &'a [Token],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn peek(&self) -> &'a str {
        self.tokens.get(self.at).and_then(word).unwrap_or("")
    }

    /// The next word, or nothing when the next token is not one.
    fn next_word(&mut self) -> &'a str {
        let word = self.peek();
        self.at += usize::from(!word.is_empty());
        word
    }

    /// Passes every next word of the list, and says whether there was one.
    fn skip(&mut self, words: &[&str]) -> bool {
        let from = self.at;
        while words.contains(&self.peek()) {
            self.at += 1;
        }
        self.at > from
    }

    fn comma(&mut self) -> bool {
        let comma = self
            .tokens
            .get(self.at)
            .is_some_and(|token| token.tok == Tok::Sym(','));
        self.at += usize::from(comma);
        comma
    }

    /// The next name: the tokens up to a space, without the parts in front of
    /// the last `.`. None when there is none, and for a temporary table of T-SQL
    /// (`#a`, `@a`).
    fn name(&mut self) -> Option<String> {
        let mut name = String::new();
        let mut end = None;
        while let Some(token) = self.tokens.get(self.at) {
            if end.is_some_and(|end| end != token.start) {
                break;
            }
            let text = &self.text[token.start..token.end];
            match &token.tok {
                Tok::Sym('.') => name.clear(),
                Tok::Quoted | Tok::Backtick | Tok::Bracket | Tok::Str => {
                    name.push_str(text.trim_matches(['"', '`', '[', ']', '\'']));
                }
                Tok::Word(_) | Tok::Var | Tok::Sym('$' | '{' | '}' | '%' | '#' | '?' | ':') => {
                    name.push_str(text);
                }
                _ => break,
            }
            end = Some(token.end);
            self.at += 1;
        }
        (end.is_some() && !name.starts_with(['#', '@'])).then(|| name.to_lowercase())
    }

    /// The table that a statement creates, from the word after `CREATE`.
    fn create(&mut self) -> Option<Act> {
        let mut temporary = false;
        loop {
            match self.next_word() {
                "TABLE" => break,
                "TEMP" | "TEMPORARY" => temporary = true,
                "GLOBAL" | "LOCAL" | "UNLOGGED" | "VIRTUAL" | "EXTERNAL" | "FOREIGN" | "OR"
                | "REPLACE" | "TRANSIENT" | "COLUMN" => {}
                _ => return None,
            }
        }
        self.skip(&["IF", "NOT", "EXISTS"]);
        let table = self.name()?;
        let open = self
            .tokens
            .get(self.at)
            .is_some_and(|t| t.tok == Tok::Sym('('));
        let follows = open || matches!(self.peek(), "AS" | "USING" | "LIKE" | "PARTITION");
        follows.then_some(Act::Create { table, temporary })
    }

    fn alter_table(&mut self, out: &mut Vec<Act>) {
        self.skip(&["IF", "EXISTS", "ONLY"]);
        let Some(table) = self.name() else {
            return;
        };
        let mut parens = 0usize;
        let mut starts = true;
        let mut dropping = false;
        out.push(Act::Alter(table.clone()));
        while let Some(token) = self.tokens.get(self.at) {
            let action = if std::mem::take(&mut starts) {
                self.peek()
            } else {
                ""
            };
            self.at += 1;
            match &token.tok {
                Tok::Sym('(') => parens += 1,
                Tok::Sym(')') => parens = parens.saturating_sub(1),
                Tok::Sym(',') => starts = parens == 0,
                _ => {}
            }
            if action == "RENAME" && self.skip(&["TO", "AS"]) {
                let to = self.name().unwrap_or_default();
                let from = table.clone();
                out.push(Act::Rename { from, to });
            } else if action == "DROP" {
                dropping = true;
                self.skip(&["IF", "EXISTS"]);
                if self.at < self.tokens.len() && !NOT_A_COLUMN.contains(&self.peek()) {
                    out.push(Act::DropColumn(table.clone()));
                }
            } else if dropping && action == "COLUMN" {
                out.push(Act::DropColumn(table.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests;
