//! The imported gitleaks rules (MIT, pinned to release v8.30.1), read from the
//! vendored `third_party/gitleaks/v8.30.1/gitleaks.toml`.
//!
//! Rules run per line after the built-in detectors and only on text those
//! detectors did not take. Each rule uses its own id, regular expressions,
//! entropy threshold, secret capture group and keywords; an Aho-Corasick
//! prefilter on the lowercased keywords lets a line without a keyword skip
//! the rule regexes, and a rule's regexes are compiled only the first time
//! the prefilter sends a line to it. The global allowlist's regexes and
//! stopwords and each rule's allowlists (regexes, stopwords, `condition`,
//! `regexTarget`) filter matches. Path allowlists are not applied: the scan
//! already leaves out vendored, generated and ignored files, and the
//! extractor cannot read a full path. Only counts and the rule id leave this
//! module; a value is never stored.

use std::sync::OnceLock;

use aho_corasick::AhoCorasick;
use regex::Regex;

use crate::report::SecretKind;

struct Allowlist {
    and: bool,
    target_line: bool,
    regex_patterns: Vec<String>,
    regexes: OnceLock<Vec<Regex>>,
    stopwords: Vec<String>,
}

impl Allowlist {
    fn regexes(&self) -> &[Regex] {
        self.regexes.get_or_init(|| {
            self.regex_patterns
                .iter()
                .filter_map(|pattern| Regex::new(pattern).ok())
                .collect()
        })
    }
}

struct Rule {
    id: String,
    regex_patterns: Vec<String>,
    regexes: OnceLock<Vec<Regex>>,
    entropy: Option<f64>,
    group: usize,
    has_keywords: bool,
    /// A file-name pattern the rule requires, when it names one.
    path_pattern: Option<String>,
    path: OnceLock<Option<Regex>>,
    allowlists: Vec<Allowlist>,
}

impl Rule {
    fn regexes(&self) -> &[Regex] {
        self.regexes.get_or_init(|| {
            self.regex_patterns
                .iter()
                .filter_map(|pattern| Regex::new(pattern).ok())
                .collect()
        })
    }

    fn path_allows(&self, file_name: &str) -> bool {
        let Some(pattern) = &self.path_pattern else {
            return true;
        };
        let compiled = self.path.get_or_init(|| Regex::new(pattern).ok()).as_ref();
        compiled.is_none_or(|regex| regex.is_match(file_name))
    }
}

struct Config {
    rules: Vec<Rule>,
    global_regex_patterns: Vec<String>,
    global_regexes: OnceLock<Vec<Regex>>,
    global_stopwords: Vec<String>,
    keywords: AhoCorasick,
    /// For each keyword pattern index, the rule it belongs to.
    keyword_rule: Vec<usize>,
}

impl Config {
    fn global_regexes(&self) -> &[Regex] {
        self.global_regexes.get_or_init(|| {
            self.global_regex_patterns
                .iter()
                .filter_map(|pattern| Regex::new(pattern).ok())
                .collect()
        })
    }
}

fn string_list(value: Option<&toml::Value>) -> Vec<String> {
    value
        .and_then(toml::Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn parse_allowlist(value: &toml::Value) -> Option<Allowlist> {
    let table = value.as_table()?;
    let and = table
        .get("condition")
        .and_then(toml::Value::as_str)
        .is_some_and(|condition| condition.eq_ignore_ascii_case("AND"));
    let target_line = table
        .get("regexTarget")
        .and_then(toml::Value::as_str)
        .is_some_and(|target| target == "line");
    let regex_patterns = string_list(table.get("regexes"));
    let stopwords: Vec<String> = string_list(table.get("stopwords"))
        .into_iter()
        .map(|word| word.to_ascii_lowercase())
        .collect();
    if regex_patterns.is_empty() && stopwords.is_empty() {
        return None;
    }
    Some(Allowlist {
        and,
        target_line,
        regex_patterns,
        regexes: OnceLock::new(),
        stopwords,
    })
}

fn load() -> Config {
    let table: toml::Table = crate::gitleaks_config::toml()
        .parse()
        .expect("gitleaks config parses");
    let global = table.get("allowlist").and_then(toml::Value::as_table);
    let global_regex_patterns = string_list(global.and_then(|g| g.get("regexes")));
    let global_stopwords: Vec<String> = string_list(global.and_then(|g| g.get("stopwords")))
        .into_iter()
        .map(|word| word.to_ascii_lowercase())
        .collect();

    let mut rules = Vec::new();
    let mut keyword_patterns: Vec<String> = Vec::new();
    let mut keyword_rule: Vec<usize> = Vec::new();
    for value in table
        .get("rules")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(rule) = value.as_table() else {
            continue;
        };
        let Some(id) = rule.get("id").and_then(toml::Value::as_str) else {
            continue;
        };
        let mut regex_patterns = Vec::new();
        if let Some(pattern) = rule.get("regex").and_then(toml::Value::as_str) {
            regex_patterns.push(pattern.to_string());
        }
        regex_patterns.extend(string_list(rule.get("regexes")));
        if regex_patterns.is_empty() {
            continue;
        }
        let entropy = rule.get("entropy").and_then(|value| {
            value
                .as_float()
                .or_else(|| value.as_integer().map(|n| n as f64))
        });
        let group = rule
            .get("secretGroup")
            .and_then(toml::Value::as_integer)
            .unwrap_or(0)
            .max(0) as usize;
        let keywords: Vec<String> = string_list(rule.get("keywords"))
            .into_iter()
            .map(|word| word.to_ascii_lowercase())
            .filter(|word| !word.is_empty())
            .collect();
        let path_pattern = rule
            .get("path")
            .and_then(toml::Value::as_str)
            .map(str::to_string);
        let mut allowlists = Vec::new();
        match rule.get("allowlists") {
            Some(toml::Value::Array(list)) => {
                allowlists.extend(list.iter().filter_map(parse_allowlist));
            }
            Some(single @ toml::Value::Table(_)) => {
                allowlists.extend(parse_allowlist(single));
            }
            _ => {}
        }
        if let Some(single) = rule.get("allowlist") {
            allowlists.extend(parse_allowlist(single));
        }
        let has_keywords = !keywords.is_empty();
        let index = rules.len();
        for keyword in keywords {
            keyword_patterns.push(keyword);
            keyword_rule.push(index);
        }
        rules.push(Rule {
            id: id.to_string(),
            regex_patterns,
            regexes: OnceLock::new(),
            entropy,
            group,
            has_keywords,
            path_pattern,
            path: OnceLock::new(),
            allowlists,
        });
    }
    let keywords = AhoCorasick::builder()
        .ascii_case_insensitive(true)
        .build(&keyword_patterns)
        .unwrap_or_else(|_| {
            AhoCorasick::new(std::iter::empty::<&str>()).expect("empty automaton builds")
        });
    Config {
        rules,
        global_regex_patterns,
        global_regexes: OnceLock::new(),
        global_stopwords,
        keywords,
        keyword_rule,
    }
}

fn config() -> &'static Config {
    static CONFIG: OnceLock<Config> = OnceLock::new();
    CONFIG.get_or_init(load)
}

/// The number of imported rules and how many regexes compile; for tests.
#[cfg(test)]
pub(super) fn rule_count() -> (usize, usize) {
    let table: toml::Table = crate::gitleaks_config::toml()
        .parse()
        .expect("gitleaks config parses");
    let total = table
        .get("rules")
        .and_then(toml::Value::as_array)
        .map_or(0, Vec::len);
    let config = config();
    let compiled = config
        .rules
        .iter()
        .filter(|rule| !rule.regexes().is_empty())
        .count();
    (total, compiled)
}

fn allowlisted(entry: &Allowlist, secret: &str, matched: &str, line: &str) -> bool {
    let target = if entry.target_line { line } else { matched };
    let lower_secret = secret.to_ascii_lowercase();
    let regex_match = entry.regexes().iter().any(|re| re.is_match(target));
    let stopword_match = entry
        .stopwords
        .iter()
        .any(|word| lower_secret.contains(word.as_str()));
    if entry.and {
        let mut any_constraint = false;
        if !entry.regex_patterns.is_empty() {
            any_constraint = true;
            if !regex_match {
                return false;
            }
        }
        if !entry.stopwords.is_empty() {
            any_constraint = true;
            if !stopword_match {
                return false;
            }
        }
        any_constraint
    } else {
        regex_match || stopword_match
    }
}

/// Runs the gitleaks rules on one line, skipping matches that overlap `taken`
/// or a global allowlist. New matches are recorded in `hits` and added to
/// `taken`.
pub(super) fn scan_line(
    line: &str,
    file_name: &str,
    taken: &mut Vec<std::ops::Range<usize>>,
    hits: &mut super::detect::Hits,
) {
    let config = config();
    // Query the keyword automaton on the line with its ASCII case folded.
    let lowered = line.to_ascii_lowercase();
    let matched: Vec<usize> = config
        .keywords
        .find_overlapping_iter(&lowered)
        .map(|found| config.keyword_rule[found.pattern().as_usize()])
        .collect();
    // A rule without keywords runs on every line; rules with keywords only
    // when the prefilter matched one of them.
    for rule in &config.rules {
        if !rule.has_keywords && rule.path_allows(file_name) {
            scan_rule(rule, line, taken, hits, config);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for index in matched {
        if seen.insert(index) && config.rules[index].path_allows(file_name) {
            scan_rule(&config.rules[index], line, taken, hits, config);
        }
    }
}

fn scan_rule(
    rule: &Rule,
    line: &str,
    taken: &mut Vec<std::ops::Range<usize>>,
    hits: &mut super::detect::Hits,
    config: &Config,
) {
    for regex in rule.regexes() {
        for caps in regex.captures_iter(line) {
            let Some(whole) = caps.get(0) else {
                continue;
            };
            let range = whole.range();
            if taken
                .iter()
                .any(|t| t.start < range.end && range.start < t.end)
            {
                continue;
            }
            // `secretGroup` names the capture; without one the first group
            // is the secret when the pattern has one, else the whole match.
            let group = if rule.group > 0 {
                rule.group
            } else if caps.len() > 1 {
                1
            } else {
                0
            };
            let candidate = caps.get(group).unwrap_or(whole);
            let value = candidate.as_str();
            let secret = value;
            if rule
                .entropy
                .is_some_and(|threshold| super::detect::entropy_bits(secret) < threshold)
            {
                continue;
            }
            if config.global_regexes().iter().any(|re| re.is_match(secret))
                || config
                    .global_stopwords
                    .iter()
                    .any(|word| secret.to_ascii_lowercase().contains(word.as_str()))
            {
                continue;
            }
            if rule
                .allowlists
                .iter()
                .any(|allow| allowlisted(allow, secret, whole.as_str(), line))
            {
                continue;
            }
            taken.push(range);
            let placeholder = super::detect::is_placeholder(value.trim_matches(['"', '\'', '`']));
            hits.find(SecretKind::Gitleaks, &rule.id, value, placeholder);
        }
    }
}
