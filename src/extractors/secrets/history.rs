//! The secret rules over file versions from git history.
//!
//! Versions of one file share most of their lines, so a line is searched the
//! first time it is seen and skipped after: the cost follows the text that
//! history added, not the number of versions. A value counts once however many
//! versions, files or commits hold it. Only a hash of it under a key of this
//! process is kept, to tell equal values apart from different ones.

use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};

use crate::report::{PathClass, SecretHistory, SecretKind};

use super::{detect, path_class, style_of};

/// Searches the versions of one file.
pub(crate) struct HistorySearch {
    class: PathClass,
    style: detect::Style,
    /// Lower case.
    name: String,
    key: RandomState,
    lines: HashSet<u64>,
}

/// A value that a version held.
pub(crate) struct HistoryValue {
    fingerprint: u64,
    kind: SecretKind,
    class: PathClass,
    placeholder: bool,
}

impl HistorySearch {
    /// For the file `name` in the directories `dirs`.
    pub(crate) fn new(dirs: &[String], name: &str) -> Self {
        let name = name.to_lowercase();
        Self {
            class: path_class(dirs, &name),
            style: style_of(&name),
            name,
            key: RandomState::new(),
            lines: HashSet::new(),
        }
    }

    pub(crate) fn search(&mut self, text: &str) -> Vec<HistoryValue> {
        let (key, lines) = (&self.key, &mut self.lines);
        let hits = detect::scan_new_lines(text, self.style, &self.name, |line| {
            lines.insert(key.hash_one(line))
        });
        hits.details
            .into_iter()
            .map(|found| HistoryValue {
                fingerprint: found.fingerprint,
                kind: found.kind,
                class: self.class,
                placeholder: found.placeholder,
            })
            .collect()
    }
}

/// Counts the values that are not in the scanned files, whose fingerprints are
/// `in_tree`. The first of equal values says the kind and class.
pub(crate) fn count_history(
    values: impl IntoIterator<Item = HistoryValue>,
    in_tree: &HashSet<u64>,
    history: &mut SecretHistory,
) {
    let mut seen = HashSet::new();
    for value in values {
        if in_tree.contains(&value.fingerprint) || !seen.insert(value.fingerprint) {
            continue;
        }
        if value.placeholder {
            history.placeholders += 1;
            continue;
        }
        history.total += 1;
        *history.kinds.entry(value.kind).or_default() += 1;
        *history.path_classes.entry(value.class).or_default() += 1;
    }
}
