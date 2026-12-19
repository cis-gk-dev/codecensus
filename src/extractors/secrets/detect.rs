//! The detection rules: every kind of likely secret, by pattern and entropy.
//!
//! [`scan`] takes the text of one file and returns counts by kind. A value is
//! looked at and dropped inside this module: nothing it finds is stored,
//! returned, logged or put in a panic message. To keep that last promise the
//! code never slices a line by a computed byte index; it uses offsets that the
//! regex engine or `str::find` returned, which are always char boundaries.
//!
//! Each occurrence counts under one kind: the first rule that claims its text.
//! A private key block spans lines and is read from the whole text first; it
//! claims its `BEGIN` marker and its body, through its `END` marker when it
//! has one. Then rules
//! run per line in a fixed order: specific token formats, then connection
//! strings, then password assignments (which claim the key through the
//! value), then (in config files) high-entropy values. A rule skips text that
//! an earlier rule claimed.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::OnceLock;

use regex::Regex;

use crate::report::SecretKind;

/// Lines longer than this (minified code, data blobs) are searched for token
/// formats only.
pub(super) const MAX_LINE: usize = 4096;
const MAX_VALUE: usize = 128;
const MIN_ENTROPY_LEN: usize = 20;
const MIN_ENTROPY_BITS: f64 = 3.5;
/// A token with fewer distinct characters than this is a placeholder.
const MIN_DISTINCT: usize = 10;

/// How a file is read: config files also take bare values and the entropy rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    Code,
    Config,
}

pub(super) type Hits = BTreeMap<SecretKind, u64>;

struct Rules {
    tokens: Vec<(SecretKind, Regex)>,
    conn_marker: Regex,
    conn_password: Regex,
    conn_url: Regex,
    xml_password: Regex,
}

fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| {
        let re = |pattern: &str| Regex::new(pattern).expect("pattern is valid");
        Rules {
            tokens: vec![
                (
                    SecretKind::AwsAccessKey,
                    re(r"(?:AKIA|ASIA|ABIA|ACCA|AGPA|AIDA|AIPA|ANPA|ANVA|AROA|APKA)[A-Z2-7]{16}"),
                ),
                (
                    SecretKind::Jwt,
                    re(r"eyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}"),
                ),
                (
                    SecretKind::GithubToken,
                    re(r"(?:gh[pousr]_[A-Za-z0-9]{36,255}|github_pat_[A-Za-z0-9_]{22,255})"),
                ),
                (
                    SecretKind::SlackToken,
                    re(r"(?:xox[abposr]-[A-Za-z0-9-]{10,}|https://hooks\.slack\.com/services/T[A-Za-z0-9]+/B[A-Za-z0-9]+/[A-Za-z0-9]+)"),
                ),
                (
                    SecretKind::StripeKey,
                    re(r"[sr]k_(?:live|test)_[A-Za-z0-9]{16,}"),
                ),
                (
                    SecretKind::GoogleApiKey,
                    re(r"AIza[0-9A-Za-z_-]{35}"),
                ),
            ],
            conn_marker: re(
                r"(?i)(?:\b(?:server|data source|host|uid|user id|userid|initial catalog|database|dsn)\s*=|jdbc:)",
            ),
            conn_password: re(r#"(?i)\b(?:password|pwd)\s*=\s*([^;"'\s&]{3,})"#),
            conn_url: re(
                r#"(?i)\b(?:postgres(?:ql)?|mysql|mariadb|mongodb(?:\+srv)?|rediss?|amqps?|mssql|sqlserver|oracle|ftps?|sftp|smtps?|ldaps?)://[^/\s:@"'<>]+:([^/\s@"'<>]{3,})@"#,
            ),
            xml_password: re(
                r"(?i)<[A-Za-z0-9_.:-]*(?:password|passwd|passphrase)>([^<>\s]{4,})</",
            ),
        }
    })
}

/// Counts the likely secrets in one file's text, by kind.
pub(super) fn scan(text: &str, style: Style) -> Hits {
    let mut hits = Hits::new();
    let blocks = private_keys(text, &mut hits);
    for line in text.lines() {
        let mut taken = claimed_by_blocks(&blocks, span(text, line));
        tokens(line, &mut taken, &mut hits);
        if line.len() > MAX_LINE {
            continue;
        }
        connection(line, &mut taken, &mut hits);
        password(line, style, &mut taken, &mut hits);
        if style == Style::Config {
            entropy(line, &taken, &mut hits);
        }
    }
    hits
}

fn hit(hits: &mut Hits, kind: SecretKind) {
    *hits.entry(kind).or_default() += 1;
}

/// Where `part`, a subslice of `whole`, sits in it. Used to compare stretches,
/// never to slice.
fn span(whole: &str, part: &str) -> Range<usize> {
    let start = part.as_ptr() as usize - whole.as_ptr() as usize;
    debug_assert!(start + part.len() <= whole.len());
    start..start + part.len()
}

/// The parts of `line` (a stretch of the text) that key blocks claim, in the
/// line's own offsets.
fn claimed_by_blocks(blocks: &[Range<usize>], line: Range<usize>) -> Vec<Range<usize>> {
    blocks
        .iter()
        .filter(|b| b.start < line.end && line.start < b.end)
        .map(|b| b.start.max(line.start) - line.start..b.end.min(line.end) - line.start)
        .collect()
}

fn overlaps(taken: &[Range<usize>], range: &Range<usize>) -> bool {
    taken
        .iter()
        .any(|t| t.start < range.end && range.start < t.end)
}

fn distinct(text: &str) -> usize {
    text.chars().collect::<BTreeSet<_>>().len()
}

/// The match is not part of a longer word: no letter or digit before it and no
/// token character after it.
fn bounded(line: &str, range: &Range<usize>) -> bool {
    let before = line[..range.start].chars().next_back();
    let after = line[range.end..].chars().next();
    !before.is_some_and(|c| c.is_ascii_alphanumeric())
        && !after.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn tokens(line: &str, taken: &mut Vec<Range<usize>>, hits: &mut Hits) {
    for (kind, re) in &rules().tokens {
        for m in re.find_iter(line) {
            let range = m.range();
            let value = m.as_str();
            if !bounded(line, &range) || overlaps(taken, &range) {
                continue;
            }
            if *kind == SecretKind::AwsAccessKey && value.ends_with("EXAMPLE") {
                taken.push(range);
                continue;
            }
            if distinct(value) >= MIN_DISTINCT {
                taken.push(range);
                hit(hits, *kind);
            }
        }
    }
}

fn is_base64_line(line: &str) -> bool {
    let line = line.trim();
    line.len() >= 20
        && line
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
}

/// A key's lines: split on line breaks and on `\n` escapes, as a key inlined
/// in a JSON or code string has them.
fn key_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').flat_map(|line| line.split("\\n"))
}

/// A line of a key body: base64 with `=` only as trailing padding.
fn is_body_line(line: &str) -> bool {
    let line = line.trim().trim_end_matches("\\r");
    is_base64_line(line) && !line.trim_end_matches('=').contains('=')
}

/// A `-----BEGIN [RSA |EC |...]PRIVATE KEY[ BLOCK]-----` marker followed,
/// within a few lines (or `\n` escapes), by a base64 body. Returns the
/// stretches of text the counted blocks claim. A block claims its `BEGIN`
/// marker, and the rest of that line only when it is body. With an `END`
/// marker before the next `-----BEGIN `, it claims the lines after the marker
/// line through the end of the `END` marker. Without one, it claims the body
/// lines that follow, up to the first line that is not body.
fn private_keys(text: &str, hits: &mut Hits) -> Vec<Range<usize>> {
    const MARKER: &str = "-----BEGIN ";
    const END: &str = "-----END ";
    const BODY_CHARS: usize = 600;
    let mut blocks = Vec::new();
    for (at, _) in text.match_indices(MARKER) {
        let rest = &text[at + MARKER.len()..];
        let Some(end) = rest.find("-----") else {
            continue;
        };
        let header = rest[..end].trim_end_matches(" BLOCK");
        let Some(kind) = header.strip_suffix("PRIVATE KEY") else {
            continue;
        };
        if !(kind.is_empty()
            || (kind.ends_with(' ') && kind.trim().chars().all(|c| c.is_ascii_uppercase())))
        {
            continue;
        }
        let after = &rest[end + 5..];
        let body: String = after.chars().take(BODY_CHARS).collect();
        let body = body.replace("\\r", "").replace("\\n", "\n");
        if !body.lines().take(6).any(is_base64_line) {
            continue;
        }
        hit(hits, SecretKind::PrivateKeyPem);
        let start = span(text, after).start;
        blocks.push(at..start);
        let own = &after[..after.find(MARKER).unwrap_or(after.len())];
        let mut lines = key_lines(own);
        let first = lines.next().unwrap_or_default();
        if let Some(e) = own.find(END) {
            let closing = key_lines(&own[e + END.len()..]).next().unwrap_or_default();
            let close = closing.find("-----").map_or(closing.len(), |c| c + 5);
            let through = span(text, closing).start + close;
            let from = match lines.next() {
                Some(next) if e >= first.len() && !is_body_line(first) => span(text, next).start,
                _ => start,
            };
            blocks.push(from..through);
            continue;
        }
        if is_body_line(first) {
            blocks.push(span(text, first));
        }
        blocks.extend(
            lines
                .take_while(|line| is_body_line(line))
                .map(|line| span(text, line)),
        );
    }
    blocks
}

/// A password that no one chose: empty, a word that names the field, a
/// template or a reference to a variable.
fn is_placeholder(value: &str) -> bool {
    const WORDS: &[&str] = &[
        "password",
        "passwd",
        "pass",
        "secret",
        "placeholder",
        "redacted",
        "example",
        "null",
        "nil",
        "none",
        "true",
        "false",
        "undefined",
        "todo",
        "tbd",
        "string",
        "required",
        "empty",
        "unset",
        "hidden",
        "masked",
        "dummy",
        "sample",
        "fake",
    ];
    const REFERENCES: &[&str] = &["process.env", "env(", "getenv", "os.environ", "system."];
    let lower = value.to_ascii_lowercase();
    value.chars().count() < 4
        || value.starts_with(['$', '{', '<', '%', '@', '*', '!', '&', '|', '['])
        || ["${", "{{", "%(", "<%", "#{"]
            .iter()
            .any(|m| value.contains(m))
        || WORDS.contains(&lower.as_str())
        || lower.starts_with("your")
        || REFERENCES.iter().any(|r| lower.starts_with(r))
        || distinct(value) < 2
        || value
            .chars()
            .all(|c| matches!(c, '*' | 'x' | 'X' | '.' | '-' | '_' | '#'))
}

/// A password in a connection string or in the user-info of a URL.
fn connection(line: &str, taken: &mut Vec<Range<usize>>, hits: &mut Hits) {
    let rules = rules();
    if rules.conn_marker.is_match(line) {
        for caps in rules.conn_password.captures_iter(line) {
            if let (Some(whole), Some(value)) = (caps.get(0), caps.get(1)) {
                let range = whole.range();
                if !is_placeholder(value.as_str()) && !overlaps(taken, &range) {
                    taken.push(range);
                    hit(hits, SecretKind::ConnectionStringPassword);
                }
            }
        }
    }
    for caps in rules.conn_url.captures_iter(line) {
        if let (Some(whole), Some(value)) = (caps.get(0), caps.get(1)) {
            let range = whole.range();
            if !is_placeholder(value.as_str()) && !overlaps(taken, &range) {
                taken.push(range);
                hit(hits, SecretKind::ConnectionStringPassword);
            }
        }
    }
}

/// The value of a quoted literal at the start of `rest`, without the quotes.
fn quoted(rest: &str) -> Option<&str> {
    let quote = rest
        .chars()
        .next()
        .filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let inner = &rest[1..];
    inner.find(quote).map(|end| &inner[..end])
}

/// A bare value: up to a space, comma, semicolon, comment mark or quote.
fn bare(rest: &str) -> &str {
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '#' | '"' | '\''))
        .unwrap_or(rest.len());
    &rest[..end]
}

fn password(line: &str, style: Style, taken: &mut Vec<Range<usize>>, hits: &mut Hits) {
    for caps in rules().xml_password.captures_iter(line) {
        if let (Some(whole), Some(value)) = (caps.get(0), caps.get(1)) {
            let range = whole.range();
            if !is_placeholder(value.as_str()) && !overlaps(taken, &range) {
                taken.push(range);
                hit(hits, SecretKind::PasswordAssignment);
            }
        }
    }
    let lower = line.to_ascii_lowercase();
    for keyword in ["password", "passwd", "passphrase"] {
        for (start, _) in lower.match_indices(keyword) {
            let end = start + keyword.len();
            let Some(value) = assigned_value(line, &lower, start, end, style) else {
                continue;
            };
            let range = start..value.end;
            if !overlaps(taken, &range) {
                taken.push(range);
                hit(hits, SecretKind::PasswordAssignment);
            }
        }
    }
}

/// Where the literal is, when the key that ends at `end` is given one that is
/// not a placeholder: `key = "v"`, `"key": "v"`, `key => 'v'`, `key=v` (config
/// files only), `setKey("v")`.
fn assigned_value(
    line: &str,
    lower: &str,
    start: usize,
    end: usize,
    style: Style,
) -> Option<Range<usize>> {
    let tail = &line[end..];
    let next = tail.chars().next()?;
    if !matches!(next, '"' | '\'' | '`' | ']' | ' ' | '\t' | '=' | ':' | '(') {
        return None;
    }
    let value = if next == '(' {
        let before = &lower[..start];
        if !(before.ends_with("set") || before.ends_with("with") || before.ends_with('.')) {
            return None;
        }
        quoted(tail[1..].trim_start())
    } else {
        let after_key = tail.trim_start_matches(['"', '\'', '`', ']']).trim_start();
        let rest = if let Some(rest) = after_key.strip_prefix("=>") {
            rest
        } else if after_key.starts_with("==") || after_key.starts_with("::") {
            return None;
        } else {
            after_key
                .strip_prefix(":=")
                .or_else(|| after_key.strip_prefix('='))
                .or_else(|| after_key.strip_prefix(':'))?
        };
        let rest = rest.trim_start();
        match quoted(rest) {
            Some(value) => Some(value),
            None if style == Style::Config => Some(bare(rest)),
            None => None,
        }
    };
    value
        .filter(|v| v.len() <= MAX_VALUE && !v.contains(char::is_whitespace) && !is_placeholder(v))
        .map(|v| span(line, v))
}

/// Words of a key: split on non-alphanumerics and on lower-to-upper camel
/// boundaries, lowercased.
pub(super) fn key_words(key: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;
    for c in key.chars() {
        if !c.is_ascii_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            previous_lower = false;
            continue;
        }
        if c.is_ascii_uppercase() && previous_lower && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        previous_lower = c.is_ascii_lowercase();
        word.push(c.to_ascii_lowercase());
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn names_a_secret(key: &str) -> bool {
    const HINTS: &[&str] = &[
        "secret",
        "token",
        "key",
        "apikey",
        "credential",
        "credentials",
        "auth",
        "salt",
        "signature",
        "bearer",
    ];
    const NOT: &[&str] = &[
        "primary",
        "foreign",
        "public",
        "sort",
        "cache",
        "partition",
        "route",
    ];
    let words = key_words(key);
    words.iter().any(|w| HINTS.contains(&w.as_str()))
        && !words.iter().any(|w| NOT.contains(&w.as_str()))
}

/// Bits of Shannon entropy per character.
pub(super) fn entropy_bits(value: &str) -> f64 {
    let mut counts = BTreeMap::new();
    let mut total = 0.0;
    for c in value.chars() {
        *counts.entry(c).or_insert(0.0_f64) += 1.0;
        total += 1.0;
    }
    -counts
        .values()
        .map(|n| {
            let p = n / total;
            p * p.log2()
        })
        .sum::<f64>()
}

fn looks_like_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12]
            .iter()
            .zip(&parts)
            .all(|(n, p)| p.len() == *n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// In a config file: a long, random-looking value under a key that names a
/// secret.
fn entropy(line: &str, taken: &[Range<usize>], hits: &mut Hits) {
    let trimmed = line.trim_start();
    if trimmed.starts_with(['#', ';']) || trimmed.starts_with("//") {
        return;
    }
    let trimmed = trimmed.trim_start_matches("- ");
    let Some(split) = trimmed.find(['=', ':']) else {
        return;
    };
    let key = trimmed[..split]
        .trim()
        .trim_matches(['"', '\''])
        .trim_start_matches("export ");
    if !names_a_secret(key) {
        return;
    }
    let rest = trimmed[split + 1..].trim_start();
    let value = quoted(rest).unwrap_or_else(|| bare(rest));
    let plausible = (MIN_ENTROPY_LEN..=MAX_VALUE).contains(&value.len())
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-' | '.' | '~')
        })
        && value.chars().any(|c| c.is_ascii_digit())
        && value.chars().any(|c| c.is_ascii_alphabetic())
        && !value.starts_with(['/', '.'])
        && !value.to_ascii_lowercase().starts_with("http")
        && !looks_like_uuid(value)
        && !(value.contains('.') && !value.chars().any(|c| c.is_ascii_uppercase()))
        && !is_placeholder(value)
        && !value.contains("EXAMPLE")
        && entropy_bits(value) >= MIN_ENTROPY_BITS;
    if plausible && !overlaps(taken, &span(line, value)) {
        hit(hits, SecretKind::HighEntropyValue);
    }
}
