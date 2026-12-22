//! The detection rules: every kind of likely secret, by pattern and entropy.
//!
//! [`scan`] takes the text of one file and returns counts by kind. A value is
//! looked at and dropped inside this module: nothing it finds is stored,
//! returned, logged or put in a panic message. To keep that last promise the
//! code never slices a line by a computed byte index; it uses offsets that the
//! regex engine or `str::find` returned, which are always char boundaries.
//!
//! Rules run per line in a fixed order, and a stretch of a line is a hit of
//! the first rule that claims it: specific token formats, then connection
//! strings, then password assignments (which claim the key through the
//! value), then (in config files) high-entropy values. A private key block
//! spans lines and is read from the whole text. It claims nothing from the
//! per-line rules, except that the entropy rule skips the lines between its
//! `BEGIN` line and an `END` line.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, RandomState};
use std::ops::Range;
use std::sync::OnceLock;

use regex::Regex;

use crate::report::{EntropyBucket, SecretKind};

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

/// Counts of one file's findings: by kind, rule id and entropy bucket, plus
/// how many values look like placeholders. No value is kept.
pub(super) struct Hits {
    pub kinds: BTreeMap<SecretKind, u64>,
    pub rules: BTreeMap<String, u64>,
    pub entropy: BTreeMap<EntropyBucket, u64>,
    pub placeholders: u64,
    /// One record per finding for plain output, with its line range.
    pub details: Vec<DetailedFinding>,
    /// Line the per-line detector is reading, counting from 1.
    line: u64,
}

/// One finding with its line range, before the file path is attached.
pub(super) struct DetailedFinding {
    pub line_start: u64,
    pub line_end: u64,
    pub kind: SecretKind,
    pub rule: String,
    pub placeholder: bool,
    /// Says whether two findings hold the same value. See [`fingerprint`].
    pub fingerprint: u64,
}

/// A hash of a value under a random key that lives as long as the process, so
/// equal values can be counted once without keeping them. It means nothing
/// outside this run and is never written.
fn fingerprint(value: &str) -> u64 {
    static KEY: OnceLock<RandomState> = OnceLock::new();
    KEY.get_or_init(RandomState::new).hash_one(value)
}

impl Hits {
    pub(super) fn new() -> Self {
        Self {
            kinds: BTreeMap::new(),
            rules: BTreeMap::new(),
            entropy: BTreeMap::new(),
            placeholders: 0,
            details: Vec::new(),
            line: 1,
        }
    }

    pub(super) fn total(&self) -> u64 {
        self.kinds.values().sum()
    }

    /// Records one finding of `kind` from `rule`, with the candidate `value`
    /// read only for its entropy bucket and placeholder flag.
    pub(super) fn find(&mut self, kind: SecretKind, rule: &str, value: &str, placeholder: bool) {
        let line = self.line;
        self.find_span(kind, rule, value, placeholder, line, line);
    }

    /// Records a finding that spans `line_start` to `line_end`.
    pub(super) fn find_span(
        &mut self,
        kind: SecretKind,
        rule: &str,
        value: &str,
        placeholder: bool,
        line_start: u64,
        line_end: u64,
    ) {
        *self.kinds.entry(kind).or_default() += 1;
        *self.rules.entry(rule.to_string()).or_default() += 1;
        *self
            .entropy
            .entry(bucket_for(entropy_bits(value)))
            .or_default() += 1;
        if placeholder {
            self.placeholders += 1;
        }
        self.details.push(DetailedFinding {
            line_start,
            line_end,
            kind,
            rule: rule.to_string(),
            placeholder,
            fingerprint: fingerprint(value),
        });
    }
}

fn bucket_for(bits: f64) -> EntropyBucket {
    if bits < 3.0 {
        EntropyBucket::Low
    } else if bits < 4.0 {
        EntropyBucket::Medium
    } else {
        EntropyBucket::High
    }
}

/// The rule id of a built-in detector: `builtin_<kind>`.
fn builtin_rule(kind: SecretKind) -> &'static str {
    match kind {
        SecretKind::AwsAccessKey => "builtin_aws_access_key",
        SecretKind::PrivateKeyPem => "builtin_private_key_pem",
        SecretKind::Jwt => "builtin_jwt",
        SecretKind::GithubToken => "builtin_github_token",
        SecretKind::SlackToken => "builtin_slack_token",
        SecretKind::StripeKey => "builtin_stripe_key",
        SecretKind::GoogleApiKey => "builtin_google_api_key",
        SecretKind::WebhookUrl => "builtin_webhook_url",
        SecretKind::ConnectionStringPassword => "builtin_connection_string_password",
        SecretKind::PasswordAssignment => "builtin_password_assignment",
        SecretKind::HighEntropyValue => "builtin_high_entropy_value",
        SecretKind::Gitleaks => "gitleaks",
    }
}

struct Rules {
    /// A pattern with a group names the part that is secret: the rest of the
    /// match (the host and id of a webhook URL) says nothing about whether the
    /// value is a placeholder.
    tokens: Vec<(SecretKind, Regex)>,
    conn_marker: Regex,
    conn_password: Regex,
    conn_url: Regex,
    xml_password: Regex,
}

fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| {
        // ASCII word boundaries: a Unicode one makes every line of Japanese
        // text take the slow engine.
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
                    re(r"(?:xox[abposr]-[A-Za-z0-9-]{10,}|https://hooks\.slack\.com/services/T[A-Za-z0-9]+/B[A-Za-z0-9]+/([A-Za-z0-9]+))"),
                ),
                (
                    SecretKind::StripeKey,
                    re(r"[sr]k_(?:live|test)_[A-Za-z0-9]{16,}"),
                ),
                (
                    SecretKind::GoogleApiKey,
                    re(r"AIza[0-9A-Za-z_-]{35}"),
                ),
                (
                    SecretKind::WebhookUrl,
                    re(r"https://(?:(?:ptb|canary)\.)?discord(?:app)?\.com/api/(?:v[0-9]{1,2}/)?webhooks/[0-9]{17,20}/([A-Za-z0-9_-]{60,100})"),
                ),
                (
                    SecretKind::WebhookUrl,
                    re(r#"https://[A-Za-z0-9.-]+\.(?:logic\.azure\.com|api\.powerplatform\.com)(?::[0-9]{1,5})?/[^\s"'<>`]{0,400}?[?&;]sig=([A-Za-z0-9_-]{40,60})"#),
                ),
            ],
            conn_marker: re(
                r"(?i)(?:(?-u:\b)(?:server|data source|host|uid|user id|userid|initial catalog|database|dsn)\s*=|jdbc:)",
            ),
            conn_password: re(r#"(?i)(?-u:\b)(?:password|pwd)\s*=\s*([^;"'\s&]{3,})"#),
            conn_url: re(
                r#"(?i)(?-u:\b)(?:postgres(?:ql)?|mysql|mariadb|mongodb(?:\+srv)?|rediss?|amqps?|mssql|sqlserver|oracle|ftps?|sftp|smtps?|ldaps?)://[^/\s:@"'<>]+:([^/\s@"'<>]{3,})@"#,
            ),
            xml_password: re(
                r"(?i)<[A-Za-z0-9_.:-]*(?:password|passwd|passphrase)>([^<>\s]{4,})</",
            ),
        }
    })
}

/// Counts the likely secrets in one file's text, by kind.
#[cfg(test)]
pub(super) fn scan(text: &str, style: Style) -> Hits {
    scan_file(text, style, "")
}

/// Like `scan`, with the lower-case file name for path-restricted rules.
pub(super) fn scan_file(text: &str, style: Style, file_name: &str) -> Hits {
    scan_new_lines(text, style, file_name, |_| true)
}

/// Like [`scan_file`], over the lines that `is_new` accepts and every private
/// key block.
pub(super) fn scan_new_lines(
    text: &str,
    style: Style,
    file_name: &str,
    mut is_new: impl FnMut(&str) -> bool,
) -> Hits {
    let mut hits = Hits::new();
    let inside_blocks = private_keys(text, &mut hits);
    for (index, line) in text.lines().enumerate() {
        if !is_new(line) {
            continue;
        }
        hits.line = index as u64 + 1;
        let mut taken = Vec::new();
        tokens(line, &mut taken, &mut hits);
        if line.len() > MAX_LINE {
            continue;
        }
        connection(line, &mut taken, &mut hits);
        password(line, style, &mut taken, &mut hits);
        if style == Style::Config && !in_block(&inside_blocks, &span(text, line)) {
            entropy(line, &taken, &mut hits);
        }
        if !line.contains("-----BEGIN ") && !in_block(&inside_blocks, &span(text, line)) {
            super::gitleaks::scan_line(line, file_name, &mut taken, &mut hits);
        }
    }
    hits
}

fn hit(hits: &mut Hits, kind: SecretKind, value: &str, placeholder: bool) {
    hits.find(kind, builtin_rule(kind), value, placeholder);
}

/// Where `part`, a subslice of `whole`, sits in it. Used to compare stretches,
/// never to slice.
fn span(whole: &str, part: &str) -> Range<usize> {
    let start = part.as_ptr() as usize - whole.as_ptr() as usize;
    debug_assert!(start + part.len() <= whole.len());
    start..start + part.len()
}

fn overlaps(taken: &[Range<usize>], range: &Range<usize>) -> bool {
    taken
        .iter()
        .any(|t| t.start < range.end && range.start < t.end)
}

/// Whether `range` overlaps one of `blocks`. Their starts and their ends
/// both never decrease. Two blocks can nest only when chained markers share
/// dashes, and then they share an end. So the first block that ends after
/// `range` starts has the smallest start of any block that could overlap it.
fn in_block(blocks: &[Range<usize>], range: &Range<usize>) -> bool {
    let next = blocks.partition_point(|b| b.end <= range.start);
    blocks.get(next).is_some_and(|b| b.start < range.end)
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
        for whole in re.find_iter(line) {
            let range = whole.range();
            let part = re
                .captures_at(line, range.start)
                .and_then(|caps| caps.get(1));
            let secret = part.unwrap_or(whole).as_str();
            if !bounded(line, &range) || overlaps(taken, &range) {
                continue;
            }
            if *kind == SecretKind::AwsAccessKey && secret.ends_with("EXAMPLE") {
                taken.push(range);
                continue;
            }
            if distinct(secret) >= MIN_DISTINCT {
                taken.push(range);
                hit(hits, *kind, secret, is_placeholder(secret));
            } else if part.is_some() {
                // `.../services/T000/B000/XXXX`: no later rule takes it either.
                taken.push(range);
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

/// A `-----BEGIN [RSA |EC |...]PRIVATE KEY[ BLOCK]-----` marker followed,
/// within a few lines (or `\n` escapes), by a base64 body. Returns, for each
/// counted block with a line that starts with an `END` marker before the next
/// `-----BEGIN `, the text from the line after the `BEGIN` line up to that
/// `END` line: the body and any armor headers. Starts and ends both never
/// decrease; chained markers that share dashes give nested ranges with one
/// end. A body line never takes the `key=value` shape the entropy rule
/// reads, so a block with no `END` line returns nothing.
fn private_keys(text: &str, hits: &mut Hits) -> Vec<Range<usize>> {
    const MARKER: &str = "-----BEGIN ";
    let mut inside = Vec::new();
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
        let body: String = after.chars().take(600).collect();
        let body = body.replace("\\r", "").replace("\\n", "\n");
        if !body.lines().take(6).any(is_base64_line) {
            continue;
        }
        let begin = 1 + text[..at].bytes().filter(|&byte| byte == b'\n').count() as u64;
        let mut finish = begin;
        let own = &after[..after.find(MARKER).unwrap_or(after.len())];
        let Some(newline) = own.find('\n') else {
            hits.find_span(
                SecretKind::PrivateKeyPem,
                "builtin_private_key_pem",
                &body,
                false,
                begin,
                finish,
            );
            continue;
        };
        let below = &own[newline + 1..];
        let end_line = below
            .lines()
            .find(|line| line.trim_start().starts_with("-----END "));
        if let Some(end_line) = end_line {
            let end_at = span(text, end_line).start;
            finish = 1 + text[..end_at].bytes().filter(|&byte| byte == b'\n').count() as u64;
            inside.push(span(text, below).start..end_at);
        }
        hits.find_span(
            SecretKind::PrivateKeyPem,
            "builtin_private_key_pem",
            &body,
            false,
            begin,
            finish,
        );
    }
    inside
}

/// A password that no one chose: empty, a word that names the field, a
/// template or a reference to a variable.
pub(super) fn is_placeholder(value: &str) -> bool {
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
        "changeme",
        "change_me",
        "change-me",
        "change",
        "xxx",
        "xxxx",
        "testing",
        "test",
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
        || lower.starts_with("xxx")
        || lower.contains("changeme")
        || lower.contains("change_me")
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
                    hit(
                        hits,
                        SecretKind::ConnectionStringPassword,
                        value.as_str(),
                        false,
                    );
                }
            }
        }
    }
    for caps in rules.conn_url.captures_iter(line) {
        if let (Some(whole), Some(value)) = (caps.get(0), caps.get(1)) {
            let range = whole.range();
            if !is_placeholder(value.as_str()) && !overlaps(taken, &range) {
                taken.push(range);
                hit(
                    hits,
                    SecretKind::ConnectionStringPassword,
                    value.as_str(),
                    false,
                );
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
                hit(hits, SecretKind::PasswordAssignment, value.as_str(), false);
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
                let text = &line[value.clone()];
                taken.push(range);
                hit(hits, SecretKind::PasswordAssignment, text, false);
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
        hit(
            hits,
            SecretKind::HighEntropyValue,
            value,
            is_placeholder(value),
        );
    }
}
