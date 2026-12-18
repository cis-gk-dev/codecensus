//! SQL files: DDL counts and routine definitions by dialect.
//!
//! A light tokenizer, not a parser. It skips comments, string literals,
//! quoted names and dollar-quoted bodies, so a keyword inside one is never a
//! hit, and it keeps only the keywords, symbols and the *kind* of every other
//! token. Object names are never kept, not even in memory past the token.

use std::collections::BTreeMap;

use crate::report::{DdlKind, RoutineKind, SqlDialect, SqlFacts};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    /// An unquoted word, uppercased. Keywords and names alike; only keywords
    /// are ever compared.
    Word(String),
    /// A `"..."` name.
    Quoted,
    /// A `` `...` `` name (MySQL).
    Backtick,
    /// A `[...]` name (T-SQL).
    Bracket,
    /// A `'...'` literal.
    Str,
    /// A `$$...$$` or `$tag$...$tag$` body (PostgreSQL).
    Dollar,
    /// `@name`, `@@name`.
    Var,
    Sym(char),
}

struct Token {
    tok: Tok,
    line_start: bool,
}

fn is_word_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_word_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'#')
}

fn tokenize(text: &str) -> Vec<Token> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line_start = true;
    let mut executable_depth = 0usize;
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line_start = true;
            i += 1;
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let prev_word = i > 0 && (is_word_char(b[i - 1]) || matches!(b[i - 1], b']' | b')'));
        let start = i;
        let tok = if c == b'-' && b.get(i + 1) == Some(&b'-') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            if let Some(opener) = executable_comment_opener(&b[i..]) {
                // MySQL and MariaDB run the body of `/*!NNNNN ... */`; so
                // does mysqldump's output for triggers and views.
                i += opener;
                executable_depth += 1;
            } else {
                i = text[i + 2..]
                    .find("*/")
                    .map_or(b.len(), |close| i + 2 + close + 2);
            }
            continue;
        } else if c == b'*' && executable_depth > 0 && b.get(i + 1) == Some(&b'/') {
            executable_depth -= 1;
            i += 2;
            continue;
        } else if c == b'#' && !prev_word && is_hash_comment(&out, line_start, b.get(i + 1)) {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        } else if c == b'\'' {
            i = skip_quoted(b, i, b'\'');
            Tok::Str
        } else if c == b'"' {
            i = skip_quoted(b, i, b'"');
            Tok::Quoted
        } else if c == b'`' {
            i = skip_quoted(b, i, b'`');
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
        } else if c == b'@'
            && !prev_word
            && b.get(i + 1).is_some_and(|&n| is_word_start(n) || n == b'@')
        {
            i += 1;
            while i < b.len() && (is_word_char(b[i]) || b[i] == b'@') {
                i += 1;
            }
            Tok::Var
        } else if is_word_start(c) || c.is_ascii_digit() {
            while i < b.len() && is_word_char(b[i]) {
                i += 1;
            }
            Tok::Word(text[start..i].to_ascii_uppercase())
        } else {
            // One whole character, so multi-byte text never splits.
            let ch = text[i..].chars().next().unwrap_or(' ');
            i += ch.len_utf8();
            Tok::Sym(ch)
        };
        out.push(Token { tok, line_start });
        line_start = false;
    }
    out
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

/// A `#` outside a word is a MySQL line comment, except where it begins a
/// T-SQL temporary name: right after one of the words that take a name,
/// on the same line, and followed by a name character.
fn is_hash_comment(out: &[Token], line_start: bool, next: Option<&u8>) -> bool {
    let name_follows = next.is_some_and(|&n| is_word_char(n));
    let after_name_keyword = !line_start
        && matches!(out.last().map(|t| &t.tok),
            Some(Tok::Word(w)) if BEFORE_TEMP_NAME.contains(&w.as_str()));
    !(name_follows && after_name_keyword)
}

/// The index after the closing quote. A doubled quote is an escaped one.
fn skip_quoted(b: &[u8], open: usize, quote: u8) -> usize {
    let mut i = open + 1;
    while i < b.len() {
        if b[i] == quote {
            if b.get(i + 1) == Some(&quote) {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    b.len()
}

/// The length of a `$tag$` opener at the start of `b`, if it is one.
fn dollar_tag_len(b: &[u8]) -> Option<usize> {
    let mut i = 1;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
        i += 1;
    }
    (b.get(i) == Some(&b'$') && (i == 1 || is_word_start(b[1]))).then_some(i + 1)
}

fn word(t: &Token) -> Option<&str> {
    match &t.tok {
        Tok::Word(w) => Some(w),
        _ => None,
    }
}

fn is_word(tokens: &[Token], at: usize, expected: &str) -> bool {
    tokens.get(at).and_then(word) == Some(expected)
}

/// Words that may sit between `CREATE` and the object kind.
const MODIFIERS: &[&str] = &[
    "OR",
    "REPLACE",
    "ALTER",
    "EDITIONABLE",
    "NONEDITIONABLE",
    "UNIQUE",
    "CLUSTERED",
    "NONCLUSTERED",
    "COLUMNSTORE",
    "MATERIALIZED",
    "TEMP",
    "TEMPORARY",
    "GLOBAL",
    "LOCAL",
    "UNLOGGED",
    "FULLTEXT",
    "SPATIAL",
    "BITMAP",
    "FORCE",
    "NOFORCE",
    "RECURSIVE",
    "ALGORITHM",
    "DEFINER",
    "SQL",
    "SECURITY",
    "INVOKER",
    "EXTERNAL",
    "FOREIGN",
    "VIRTUAL",
    "PUBLIC",
    "PRIVATE",
    "TRANSIENT",
];

/// Words before a `CREATE` that make it a privilege name, not a definition.
const NOT_A_DEFINITION_AFTER: &[&str] = &["GRANT", "REVOKE", "DENY", "TO", "FROM", "ANY", "ON"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Object {
    Ddl(DdlKind),
    Routine(RoutineKind),
}

fn object(word: &str) -> Option<Object> {
    Some(match word {
        "TABLE" => Object::Ddl(DdlKind::CreateTable),
        "VIEW" => Object::Ddl(DdlKind::CreateView),
        "INDEX" => Object::Ddl(DdlKind::CreateIndex),
        "SEQUENCE" => Object::Ddl(DdlKind::CreateSequence),
        "SYNONYM" => Object::Ddl(DdlKind::CreateSynonym),
        "PROCEDURE" | "PROC" => Object::Routine(RoutineKind::Procedure),
        "FUNCTION" => Object::Routine(RoutineKind::Function),
        "PACKAGE" => Object::Routine(RoutineKind::Package),
        "TRIGGER" => Object::Routine(RoutineKind::Trigger),
        _ => return None,
    })
}

/// What sits between `CREATE` and the object kind.
#[derive(Default)]
struct Prefix {
    or_alter: bool,
    editionable: bool,
    definer: bool,
}

/// Reads the words from `CREATE` to the object kind. `None` when the
/// statement is not a definition of an object this section counts.
fn prefix(tokens: &[Token], create: usize) -> Option<(usize, Prefix)> {
    let mut found = Prefix::default();
    let mut j = create + 1;
    while j < tokens.len() && j < create + 14 {
        match &tokens[j].tok {
            Tok::Word(w) if object(w).is_some() => return Some((j, found)),
            Tok::Word(w) if MODIFIERS.contains(&w.as_str()) => {
                match w.as_str() {
                    "ALTER" if is_word(tokens, j - 1, "OR") => found.or_alter = true,
                    "EDITIONABLE" | "NONEDITIONABLE" => found.editionable = true,
                    "DEFINER" => found.definer = true,
                    _ => {}
                }
                j += 1;
            }
            Tok::Sym('=') => {
                // `DEFINER = user@host`, `ALGORITHM = MERGE`: one value, and
                // an `@host` after it.
                j += 2;
                if matches!(tokens.get(j).map(|t| &t.tok), Some(Tok::Sym('@'))) {
                    j += 2;
                }
            }
            _ => return None,
        }
    }
    None
}

/// What a routine's header and body show about its dialect.
#[derive(Default)]
struct Markers {
    tsql: bool,
    pg: bool,
    mysql: bool,
    plsql: bool,
}

const HEADER_LIMIT: usize = 400;
const BODY_WINDOW: usize = 80;

pub(super) fn analyze(text: &str, facts: &mut SqlFacts) {
    facts.files += 1;
    let tokens = tokenize(text);
    let has_delimiter = tokens
        .iter()
        .any(|t| t.line_start && t.tok == Tok::Word("DELIMITER".into()));
    let has_go = tokens.iter().enumerate().any(|(i, t)| {
        t.line_start
            && t.tok == Tok::Word("GO".into())
            && tokens.get(i + 1).is_none_or(|next| next.line_start)
    });
    let mut ddl: BTreeMap<DdlKind, u64> = BTreeMap::new();
    for (i, token) in tokens.iter().enumerate() {
        if token.tok != Tok::Word("CREATE".into()) {
            continue;
        }
        let after_privilege = i > 0
            && match &tokens[i - 1].tok {
                Tok::Word(w) => NOT_A_DEFINITION_AFTER.contains(&w.as_str()),
                Tok::Sym(',') => true,
                _ => false,
            };
        if after_privilege {
            continue;
        }
        let Some((kind_at, prefix)) = prefix(&tokens, i) else {
            continue;
        };
        let Some(Tok::Word(kind_word)) = tokens.get(kind_at).map(|t| t.tok.clone()) else {
            continue;
        };
        match object(&kind_word) {
            Some(Object::Ddl(kind)) => *ddl.entry(kind).or_default() += 1,
            Some(Object::Routine(kind)) => {
                let dialect = dialect(
                    &tokens,
                    kind_at,
                    &kind_word,
                    kind,
                    &prefix,
                    has_go,
                    has_delimiter,
                );
                *facts
                    .routines
                    .entry(dialect)
                    .or_default()
                    .entry(kind)
                    .or_default() += 1;
            }
            None => {}
        }
    }
    for (kind, n) in ddl {
        *facts.ddl.entry(kind).or_default() += n;
    }
}

fn dialect(
    tokens: &[Token],
    kind_at: usize,
    kind_word: &str,
    kind: RoutineKind,
    prefix: &Prefix,
    has_go: bool,
    has_delimiter: bool,
) -> SqlDialect {
    let mut m = Markers::default();
    if kind_word == "PROC" || prefix.or_alter {
        m.tsql = true;
    }
    if prefix.definer {
        m.mysql = true;
    }
    if prefix.editionable || kind == RoutineKind::Package {
        m.plsql = true;
    }
    let mut depth = 0i32;
    let mut on_seen = false;
    let mut referencing = false;
    let mut end = kind_at + 1;
    let mut terminator = None;
    while end < tokens.len() && end < kind_at + HEADER_LIMIT {
        let t = &tokens[end];
        if end > kind_at + 1 && is_word(tokens, end, "CREATE") && depth == 0 {
            break;
        }
        if matches!(word(t), Some("FOR" | "WHEN" | "EXECUTE")) {
            referencing = false;
        }
        match &t.tok {
            Tok::Sym('(') => depth += 1,
            Tok::Sym(')') => depth -= 1,
            Tok::Sym(';') if depth <= 0 => break,
            Tok::Var => m.tsql = true,
            Tok::Bracket => m.tsql = true,
            Tok::Backtick => m.mysql = true,
            Tok::Dollar => m.pg = true,
            Tok::Word(w) => match w.as_str() {
                "AS" if referencing => {}
                "AS" | "IS" | "BEGIN" | "DECLARE" if depth <= 0 => {
                    terminator = Some(w.clone());
                    break;
                }
                "DBO" | "SCHEMABINDING" | "RECOMPILE" | "ENCRYPTION" | "NOCOUNT" => m.tsql = true,
                "LANGUAGE" => m.pg = true,
                "REFERENCING" => {
                    // `REFERENCING NEW TABLE AS n`: those `AS` are aliases,
                    // not the start of the body.
                    referencing = true;
                    m.plsql = true;
                }
                "AUTHID" | "VARCHAR2" | "NUMBER" | "PLS_INTEGER" | "BINARY_INTEGER" => {
                    m.plsql = true;
                }
                "TRIGGER" if is_word(tokens, end - 1, "RETURNS") => m.pg = true,
                "EXECUTE"
                    if is_word(tokens, end + 1, "FUNCTION")
                        || is_word(tokens, end + 1, "PROCEDURE") =>
                {
                    m.pg = true;
                }
                "ON" if depth <= 0 => on_seen = true,
                "AFTER" | "INSTEAD" if on_seen => m.tsql = true,
                "FOR"
                    if on_seen
                        && ["INSERT", "UPDATE", "DELETE"]
                            .iter()
                            .any(|d| is_word(tokens, end + 1, d)) =>
                {
                    m.tsql = true;
                }
                _ => {}
            },
            Tok::Sym('%')
                if is_word(tokens, end + 1, "TYPE") || is_word(tokens, end + 1, "ROWTYPE") =>
            {
                m.plsql = true;
            }
            _ => {}
        }
        end += 1;
    }
    match terminator.as_deref() {
        Some("AS" | "IS") => {
            // `AS $$ ... $$ LANGUAGE plpgsql` and `AS '...' LANGUAGE ...`.
            if matches!(
                tokens.get(end + 1).map(|t| &t.tok),
                Some(Tok::Dollar | Tok::Str)
            ) {
                let mut depth = 0i32;
                for t in tokens.iter().skip(end + 1).take(2000) {
                    match &t.tok {
                        Tok::Dollar => m.pg = true,
                        Tok::Sym('(') => depth += 1,
                        Tok::Sym(')') => depth -= 1,
                        Tok::Sym(';') if depth <= 0 => break,
                        Tok::Word(w) if w == "LANGUAGE" => m.pg = true,
                        Tok::Word(w) if w == "CREATE" => break,
                        _ => {}
                    }
                }
            } else if terminator.as_deref() == Some("IS") {
                m.plsql = true;
            }
        }
        Some("DECLARE") => m.plsql = true,
        _ => {}
    }
    let mut body_colon_new = false;
    for (offset, t) in tokens.iter().enumerate().skip(end + 1).take(BODY_WINDOW) {
        match &t.tok {
            Tok::Sym(':')
                if is_word(tokens, offset + 1, "NEW") || is_word(tokens, offset + 1, "OLD") =>
            {
                body_colon_new = true;
            }
            Tok::Word(w) if matches!(w.as_str(), "NOCOUNT" | "RAISERROR") => m.tsql = true,
            Tok::Word(w)
                if w == "DECLARE"
                    && matches!(tokens.get(offset + 1).map(|n| &n.tok), Some(Tok::Var)) =>
            {
                m.tsql = true;
            }
            Tok::Word(w) if w == "CREATE" => break,
            _ => {}
        }
    }
    if body_colon_new {
        m.plsql = true;
    }
    if has_delimiter {
        m.mysql = true;
    }
    if m.tsql {
        SqlDialect::Tsql
    } else if m.pg {
        SqlDialect::PlPgsql
    } else if m.mysql {
        SqlDialect::Mysql
    } else if m.plsql {
        SqlDialect::PlSql
    } else if has_go {
        SqlDialect::Tsql
    } else if matches!(terminator.as_deref(), Some("AS")) {
        SqlDialect::PlSql
    } else if terminator.as_deref() == Some("BEGIN") {
        SqlDialect::Mysql
    } else {
        SqlDialect::Other
    }
}

#[cfg(test)]
mod tests {
    use super::analyze;
    use crate::report::{DdlKind, RoutineKind, SqlDialect, SqlFacts};

    fn run(text: &str) -> SqlFacts {
        let mut facts = SqlFacts::default();
        analyze(text, &mut facts);
        facts
    }

    fn routines(facts: &SqlFacts, dialect: SqlDialect, kind: RoutineKind) -> u64 {
        facts
            .routines
            .get(&dialect)
            .and_then(|m| m.get(&kind))
            .copied()
            .unwrap_or(0)
    }

    #[test]
    fn comments_and_strings_hide_keywords() {
        let f = run("-- CREATE TABLE a\n/* CREATE VIEW b */\nSELECT 'CREATE INDEX x', \"CREATE TABLE q\";\n\
                      EXEC('CREATE SEQUENCE s');\nCREATE TABLE real_one (id int);\n");
        assert_eq!(f.ddl.len(), 1);
        assert_eq!(f.ddl[&DdlKind::CreateTable], 1);
    }

    #[test]
    fn counts_each_ddl_kind_with_modifiers() {
        let f = run("CREATE TABLE a(x int);\nCREATE OR REPLACE VIEW v AS SELECT 1;\n\
                     CREATE UNIQUE CLUSTERED INDEX i ON a(x);\nCREATE SEQUENCE s;\n\
                     CREATE OR REPLACE PUBLIC SYNONYM y FOR z;\nCREATE GLOBAL TEMPORARY TABLE t(x int);\n\
                     GRANT CREATE TABLE TO u;\nCREATE USER bob;\n");
        assert_eq!(f.ddl[&DdlKind::CreateTable], 2);
        assert_eq!(f.ddl[&DdlKind::CreateView], 1);
        assert_eq!(f.ddl[&DdlKind::CreateIndex], 1);
        assert_eq!(f.ddl[&DdlKind::CreateSequence], 1);
        assert_eq!(f.ddl[&DdlKind::CreateSynonym], 1);
    }

    #[test]
    fn tsql_procedures_and_triggers() {
        let f = run(
            "CREATE PROCEDURE dbo.GetX @id int AS BEGIN SET NOCOUNT ON; SELECT 1; END\nGO\n\
                     CREATE OR ALTER FUNCTION dbo.f() RETURNS int AS BEGIN RETURN 1 END\nGO\n\
                     CREATE TRIGGER trg ON dbo.t AFTER INSERT AS BEGIN SELECT 1 END\nGO\n",
        );
        assert_eq!(routines(&f, SqlDialect::Tsql, RoutineKind::Procedure), 1);
        assert_eq!(routines(&f, SqlDialect::Tsql, RoutineKind::Function), 1);
        assert_eq!(routines(&f, SqlDialect::Tsql, RoutineKind::Trigger), 1);
    }

    #[test]
    fn plsql_packages_procedures_and_triggers() {
        let f = run("CREATE OR REPLACE PACKAGE pkg IS PROCEDURE p; END;\n/\n\
                     CREATE OR REPLACE PACKAGE BODY pkg IS PROCEDURE p IS BEGIN NULL; END; END;\n/\n\
                     CREATE OR REPLACE PROCEDURE p2(a IN NUMBER) AS BEGIN NULL; END;\n/\n\
                     CREATE OR REPLACE TRIGGER t BEFORE INSERT ON x FOR EACH ROW BEGIN :NEW.a := 1; END;\n/\n");
        assert_eq!(routines(&f, SqlDialect::PlSql, RoutineKind::Package), 2);
        assert_eq!(routines(&f, SqlDialect::PlSql, RoutineKind::Procedure), 1);
        assert_eq!(routines(&f, SqlDialect::PlSql, RoutineKind::Trigger), 1);
    }

    #[test]
    fn pgsql_dollar_bodies_and_triggers() {
        let f = run("CREATE OR REPLACE FUNCTION f() RETURNS trigger AS $$ BEGIN RETURN NEW; END; $$ LANGUAGE plpgsql;\n\
                     CREATE FUNCTION g(a int) RETURNS int AS 'select 1' LANGUAGE sql;\n\
                     CREATE TRIGGER t BEFORE INSERT ON x FOR EACH ROW EXECUTE FUNCTION f();\n");
        assert_eq!(routines(&f, SqlDialect::PlPgsql, RoutineKind::Function), 2);
        assert_eq!(routines(&f, SqlDialect::PlPgsql, RoutineKind::Trigger), 1);
    }

    #[test]
    fn mysql_definer_delimiter_and_begin_bodies() {
        let f = run("DELIMITER //\nCREATE DEFINER=`root`@`localhost` PROCEDURE p(IN a INT) BEGIN SELECT a; END//\n\
                     CREATE TRIGGER t BEFORE INSERT ON x FOR EACH ROW BEGIN SET NEW.a = 1; END//\nDELIMITER ;\n");
        assert_eq!(routines(&f, SqlDialect::Mysql, RoutineKind::Procedure), 1);
        assert_eq!(routines(&f, SqlDialect::Mysql, RoutineKind::Trigger), 1);
    }

    #[test]
    fn mysql_hash_comments_are_comments_but_tsql_temp_names_are_not() {
        let f = run("CREATE TABLE a (x int); # CREATE TABLE trailing_comment\n\
                     #CREATE VIEW v AS SELECT 1;\n  # CREATE PROCEDURE p() BEGIN END\n\
                     CREATE TABLE #tmp (x int);\nCREATE TABLE ##g (x int);\n");
        assert_eq!(f.ddl[&DdlKind::CreateTable], 3);
        assert_eq!(f.ddl.len(), 1);
        assert!(f.routines.is_empty());
    }

    #[test]
    fn mysqldump_executable_comments_are_code() {
        let f = run("-- MySQL dump 10.13\n/*!40101 SET @OLD=@@SQL_MODE */;\n\
                     /* plain CREATE TABLE hidden */\nCREATE TABLE `zebra` (`id` int) ENGINE=InnoDB;\n\
                     INSERT INTO `zebra` VALUES (1),(2);\n\
                     /*!50003 SET @saved_cs_client = @@character_set_client */ ;\n\
                     DELIMITER ;;\n\
                     /*!50003 CREATE*/ /*!50017 DEFINER=`root`@`localhost`*/ /*!50003 TRIGGER `t` BEFORE INSERT ON `zebra` FOR EACH ROW BEGIN SET NEW.id = 1; END */;;\n\
                     DELIMITER ;\n\
                     /*!50001 CREATE ALGORITHM=UNDEFINED */\n\
                     /*!50013 DEFINER=`root`@`localhost` SQL SECURITY DEFINER */\n\
                     /*!50001 VIEW `v` AS select 1 */;\n\
                     /*!50003 CREATE*/ /*!50020 DEFINER=`root`@`localhost`*/ /*!50003 PROCEDURE `p`() BEGIN SELECT 1; END */;;\n\
                     /*! CREATE INDEX i ON zebra(id) */;\n");
        assert_eq!(f.ddl[&DdlKind::CreateTable], 1);
        assert_eq!(f.ddl[&DdlKind::CreateView], 1);
        assert_eq!(f.ddl[&DdlKind::CreateIndex], 1);
        assert_eq!(routines(&f, SqlDialect::Mysql, RoutineKind::Trigger), 1);
        assert_eq!(routines(&f, SqlDialect::Mysql, RoutineKind::Procedure), 1);
    }

    #[test]
    fn pgsql_trigger_with_referencing_is_pl_pgsql() {
        let f = run("CREATE TRIGGER t AFTER INSERT ON z REFERENCING NEW TABLE AS newtab FOR EACH STATEMENT EXECUTE FUNCTION f();\n\
                     CREATE TRIGGER u AFTER UPDATE ON z REFERENCING OLD TABLE AS o NEW TABLE AS n FOR EACH STATEMENT EXECUTE PROCEDURE f();\n");
        assert_eq!(routines(&f, SqlDialect::PlPgsql, RoutineKind::Trigger), 2);
        let oracle = run("CREATE OR REPLACE TRIGGER t BEFORE INSERT ON x REFERENCING NEW AS n FOR EACH ROW BEGIN :n.a := 1; END;\n/\n");
        assert_eq!(
            routines(&oracle, SqlDialect::PlSql, RoutineKind::Trigger),
            1
        );
    }

    #[test]
    fn a_create_inside_a_dollar_body_is_not_counted() {
        let f = run("CREATE FUNCTION f() RETURNS void AS $body$ CREATE TABLE inner_t(x int); $body$ LANGUAGE plpgsql;\n");
        assert!(f.ddl.is_empty());
    }
}
