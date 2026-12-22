//! Clones extractor: duplicated code measured without code.
//!
//! Per file: parse with the same tree-sitter grammars as `metrics`, flatten
//! the tree into normalized tokens (`normalize.rs`), hash every window of
//! `window` tokens with a rolling hash and keep a winnowed subset of the
//! hashes (`winnow.rs`). The partial holds only those 64-bit fingerprints, the
//! token count and the functions the windows start in; the source is dropped
//! when `extract` returns.
//!
//! Across files, in `finish`: a fingerprint seen at two or more positions is
//! shared. Every token inside a window of a shared fingerprint is duplicated.
//! Fingerprints that occur in exactly the same locations (a file and, when
//! there is one, a function, with how many times) are one bucket, so a long
//! duplicated block is one bucket, not one per window.
//!
//! # Why a bucket cannot be turned back into code
//!
//! - The hash input is a sequence of token classes. An identifier is `ID`, a
//!   literal is its kind, a comment is gone. No name, string or number reaches
//!   the hash, so there is nothing of that kind to recover. What is left is
//!   syntax shape, which a reader of the language could already guess.
//! - The raw fingerprint stays in memory. A bucket key is
//!   [`Scan::entity_id`] of the fingerprint: the engine's HMAC-SHA256 under
//!   the per-scan salt, truncated to 64 bits. Without the salt nobody can
//!   confirm a guess ("does this bucket hold shape X?") by hashing it, and the
//!   same code in two clients' scans gets unrelated keys.
//! - Locations are the file and function identifiers other sections use.
//!   No line, offset, token count of a block or name is written.
//! - In `aggregate` the engine mints nothing: the section keeps its counts
//!   and shares and drops buckets and per-file records.
//! - In `plain` the engine writes the name it was given, so a bucket key is
//!   the unsalted fingerprint in hex. `plain` already prints paths; the
//!   fingerprint is still a hash of token classes only.
//!
//! Counts are in normalized tokens, not `o200k_base` tokens.

use std::collections::{BTreeMap, HashMap};

use tokei::LanguageType;

use crate::extract::{
    Depth, EntityKind, Extractor, Failure, FileInput, Ident, Scan, ScanEntityKind,
};
use crate::report::{
    CloneBucket, CloneLocation, CloneParameters, CloneStats, Distribution, FileClones, LanguageKey,
    Sections,
};

use super::component::ScriptLanguage;
use super::metrics::{is_parsed, parse_file};

mod normalize;
mod winnow;

/// Tokens per hashed window.
pub const DEFAULT_WINDOW: usize = 50;
/// Window hashes per winnowing run. Duplicates of at least
/// `DEFAULT_WINDOW + DEFAULT_WINNOW - 1` tokens are always found.
pub const DEFAULT_WINNOW: usize = 8;
/// Buckets listed in the Report, largest first.
const MAX_BUCKETS: usize = 2000;
/// Locations listed per bucket.
const MAX_LOCATIONS: usize = 25;

const NO_FUNCTION: u32 = u32::MAX;

/// A fingerprint: the language pool and the hash.
type Key = (u8, u64);
/// Where a fingerprint sits: file index, window start, function index.
type Occurrence = (u32, u32, u32);
/// A bucket's locations: file index, function index, copies there.
type Locations = Vec<(u32, u32, u32)>;

pub struct ClonesExtractor {
    window: usize,
    winnow: usize,
}

impl Default for ClonesExtractor {
    fn default() -> Self {
        Self::new(DEFAULT_WINDOW, DEFAULT_WINNOW)
    }
}

impl ClonesExtractor {
    /// `window` tokens per hash, `winnow` hashes per winnowing run. Both are
    /// at least 1.
    pub fn new(window: usize, winnow: usize) -> Self {
        Self {
            window: window.max(1),
            winnow: winnow.max(1),
        }
    }
}

/// Languages that may match each other: JS and JSX share a grammar, as do TS
/// and TSX. Code in different pools never shares a fingerprint.
fn pool(language: LanguageType) -> u8 {
    match language {
        LanguageType::Java => 1,
        LanguageType::CSharp => 2,
        LanguageType::JavaScript | LanguageType::Jsx => 3,
        LanguageType::TypeScript | LanguageType::Tsx => 4,
        LanguageType::Php => 5,
        LanguageType::Dart => 6,
        LanguageType::Python => 7,
        LanguageType::Rust => 8,
        LanguageType::Kotlin => 9,
        LanguageType::Swift => 10,
        _ => 0,
    }
}

/// The pool of a component's code, so a block copied between a component and
/// a source file matches.
fn script_pool(language: ScriptLanguage) -> u8 {
    match language {
        ScriptLanguage::JavaScript => pool(LanguageType::JavaScript),
        ScriptLanguage::TypeScript | ScriptLanguage::Tsx => pool(LanguageType::TypeScript),
    }
}

/// One selected window of one file.
struct Selected {
    hash: u64,
    /// Index of the first token of the window.
    start: u32,
    /// Index into `Fingerprinted::functions`, or `NO_FUNCTION`.
    function: u32,
}

pub struct Fingerprinted {
    file: Option<Ident>,
    language: LanguageKey,
    pool: u8,
    tokens: u32,
    syntax_errors: bool,
    selected: Vec<Selected>,
    functions: Vec<Option<Ident>>,
}

/// For each byte, the index of the smallest span `[start, end)` that holds
/// it (the lowest index on a tie), or `NO_FUNCTION`. Spans come from one
/// syntax tree, so any two are nested or disjoint: a sweep in byte order with
/// a stack of open spans finds each answer without testing every span, which
/// was quadratic on a file with many functions.
fn innermost(spans: &[(usize, usize)], bytes: &[usize]) -> Vec<u32> {
    let mut opening: Vec<usize> = (0..spans.len()).collect();
    // Outer before inner; among equal spans the lowest index ends on top.
    opening.sort_by_key(|&i| {
        (
            spans[i].0,
            std::cmp::Reverse(spans[i].1),
            std::cmp::Reverse(i),
        )
    });
    let mut order: Vec<usize> = (0..bytes.len()).collect();
    order.sort_by_key(|&i| bytes[i]);
    let mut answer = vec![NO_FUNCTION; bytes.len()];
    let mut open: Vec<usize> = Vec::new();
    let mut next = 0;
    for i in order {
        let byte = bytes[i];
        while next < opening.len() && spans[opening[next]].0 <= byte {
            let span = opening[next];
            while open
                .last()
                .is_some_and(|&top| spans[top].1 <= spans[span].0)
            {
                open.pop();
            }
            open.push(span);
            next += 1;
        }
        while open.last().is_some_and(|&top| spans[top].1 <= byte) {
            open.pop();
        }
        if let Some(&top) = open.last() {
            answer[i] = top as u32;
        }
    }
    answer
}

impl Extractor for ClonesExtractor {
    type Partial = Fingerprinted;

    fn name(&self) -> &'static str {
        "clones"
    }

    fn depth(&self) -> Depth {
        Depth::Parses
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.in_build_scope()
            && file.text().is_some()
            && file.origin() == crate::report::Origin::FirstParty
            && is_parsed(file)
    }

    fn extract(&self, file: &FileInput) -> Result<Fingerprinted, Failure> {
        let language = file.language().ok_or_else(Failure::internal)?;
        let parsed = parse_file(file).ok_or_else(Failure::parse)?;
        let tokens = normalize::normalize(&parsed.trees);
        let pool = parsed.script.map_or_else(|| pool(language), script_pool);
        let classes: Vec<u64> = tokens.iter().map(|t| t.class).collect();
        let hashes = winnow::window_hashes(&classes, self.window, u64::from(pool));
        let picks = winnow::winnow(&hashes, self.winnow);

        let spans: Vec<(usize, usize)> = parsed
            .functions
            .iter()
            .map(|f| (f.start_byte, f.end_byte))
            .collect();
        let bytes: Vec<usize> = picks
            .iter()
            .map(|&(_, start)| tokens[start as usize].byte)
            .collect();
        let selected = picks
            .into_iter()
            .zip(innermost(&spans, &bytes))
            .map(|((hash, start), function)| Selected {
                hash,
                start,
                function,
            })
            .collect();
        Ok(Fingerprinted {
            file: file.id().cloned(),
            language: language.into(),
            pool,
            tokens: tokens.len() as u32,
            syntax_errors: parsed.syntax_errors,
            selected,
            functions: parsed
                .functions
                .iter()
                .map(|f| file.entity_id(EntityKind::Function, &f.name))
                .collect(),
        })
    }

    fn has_syntax_errors(&self, partial: &Fingerprinted) -> bool {
        partial.syntax_errors
    }

    fn finish(&self, partials: Vec<Fingerprinted>, scan: &Scan, report: &mut Sections) {
        let out = &mut *report.clones;
        out.parameters = CloneParameters {
            window_tokens: self.window as u64,
            winnow_window: self.winnow as u64,
        };

        // Where each fingerprint occurs: (pool, hash) -> (file, start, function).
        let mut seen: HashMap<Key, Vec<Occurrence>> = HashMap::new();
        for (file, partial) in partials.iter().enumerate() {
            for s in &partial.selected {
                seen.entry((partial.pool, s.hash)).or_default().push((
                    file as u32,
                    s.start,
                    s.function,
                ));
            }
        }
        let mut shared: Vec<(Key, Vec<Occurrence>)> =
            seen.into_iter().filter(|(_, o)| o.len() >= 2).collect();
        shared.sort_unstable_by_key(|(key, _)| *key);

        const DUPLICATED: u8 = 1;
        const CROSS_FILE: u8 = 2;
        let mut marks: Vec<Vec<u8>> = vec![Vec::new(); partials.len()];
        // Buckets: the multiset of locations -> the fingerprints that share it.
        let mut groups: HashMap<Locations, (u64, Key)> = HashMap::new();
        for (key, occurrences) in &shared {
            let cross = occurrences.iter().any(|o| o.0 != occurrences[0].0);
            for &(file, start, _) in occurrences {
                let tokens = partials[file as usize].tokens as usize;
                let marks = &mut marks[file as usize];
                if marks.is_empty() {
                    marks.resize(tokens, 0);
                }
                let from = start as usize;
                let to = (from + self.window).min(tokens);
                for m in &mut marks[from..to] {
                    *m |= DUPLICATED | if cross { CROSS_FILE } else { 0 };
                }
            }
            // Count copies per (file, function) by sorting, not by searching
            // the list: a fingerprint in thousands of files would be quadratic.
            let mut places: Vec<(u32, u32)> =
                occurrences.iter().map(|&(file, _, f)| (file, f)).collect();
            places.sort_unstable();
            let mut locations: Locations = Vec::new();
            for (file, function) in places {
                match locations.last_mut() {
                    Some(l) if l.0 == file && l.1 == function => l.2 += 1,
                    _ => locations.push((file, function, 1)),
                }
            }
            let group = groups.entry(locations).or_insert((0, *key));
            group.0 += 1;
            group.1 = group.1.min(*key);
        }

        let mut by_language: BTreeMap<LanguageKey, CloneStats> = BTreeMap::new();
        for (partial, marks) in partials.iter().zip(&marks) {
            let stats = CloneStats {
                files: 1,
                tokens: u64::from(partial.tokens),
                duplicated_tokens: marks.iter().filter(|m| **m & DUPLICATED != 0).count() as u64,
                cross_file_tokens: marks.iter().filter(|m| **m & CROSS_FILE != 0).count() as u64,
            };
            out.totals.add(&stats);
            by_language.entry(partial.language).or_default().add(&stats);
            if let Some(id) = &partial.file {
                out.files.push(FileClones {
                    id: id.clone(),
                    stats,
                });
            }
        }
        out.languages = by_language;

        let mut buckets: Vec<_> = groups.into_iter().collect();
        buckets.sort_unstable_by(|(a, (fa, ka)), (b, (fb, kb))| {
            let copies = |l: &[(u32, u32, u32)]| l.iter().map(|x| u64::from(x.2)).sum::<u64>();
            copies(b)
                .cmp(&copies(a))
                .then(fb.cmp(fa))
                .then(ka.cmp(kb))
                .then(a.cmp(b))
        });
        out.buckets_total = buckets.len() as u64;
        out.bucket_sizes = Distribution::of(
            buckets
                .iter()
                .map(|(l, _)| l.iter().map(|x| u64::from(x.2)).sum())
                .collect(),
        );
        for (locations, (fingerprints, (pool, hash))) in buckets.into_iter().take(MAX_BUCKETS) {
            let Some(id) = scan.entity_id(ScanEntityKind::Clone, &format!("{pool}:{hash:016x}"))
            else {
                break;
            };
            out.buckets.push(CloneBucket {
                id,
                fingerprints,
                occurrences: locations.iter().map(|l| u64::from(l.2)).sum(),
                locations_total: locations.len() as u64,
                locations: locations
                    .iter()
                    .filter_map(|&(file, function, occurrences)| {
                        let partial = &partials[file as usize];
                        Some(CloneLocation {
                            file: partial.file.clone()?,
                            function: partial.functions.get(function as usize).cloned().flatten(),
                            occurrences: u64::from(occurrences),
                        })
                    })
                    .take(MAX_LOCATIONS)
                    .collect(),
            });
        }
    }
}

#[cfg(test)]
mod innermost_tests {
    use super::{innermost, NO_FUNCTION};

    fn brute(spans: &[(usize, usize)], byte: usize) -> u32 {
        spans
            .iter()
            .enumerate()
            .filter(|(_, s)| s.0 <= byte && byte < s.1)
            .min_by_key(|(_, s)| s.1 - s.0)
            .map_or(NO_FUNCTION, |(i, _)| i as u32)
    }

    #[test]
    fn matches_the_smallest_holding_span() {
        // Nested, disjoint, touching and equal spans, in tree order.
        let spans = [
            (0, 100),
            (10, 50),
            (12, 20),
            (20, 30),
            (60, 90),
            (60, 90),
            (95, 99),
        ];
        let bytes: Vec<usize> = (0..110).rev().collect();
        let got = innermost(&spans, &bytes);
        for (i, &byte) in bytes.iter().enumerate() {
            assert_eq!(got[i], brute(&spans, byte), "byte {byte}");
        }
    }

    #[test]
    fn many_nested_spans_are_fast() {
        let n = 200_000;
        let spans: Vec<(usize, usize)> = (0..n).map(|i| (i, 2 * n - i)).collect();
        let bytes: Vec<usize> = (0..2 * n).step_by(7).collect();
        let started = std::time::Instant::now();
        let got = innermost(&spans, &bytes);
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert_eq!(got[0], 0);
        assert_eq!(got[bytes.len() - 1], brute(&spans, bytes[bytes.len() - 1]));
    }
}
