//! Addresses in JSON. A JSON file is data until something shows that the
//! software reads it, so its addresses wait for `finish`: they count when the
//! file is configuration by its place or name, or when code names it.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::extract::FileInput;

use super::lines::QuotedLines;
use super::wrangler::strings;
use super::{commands, scope, Partial, Seen};

/// The largest JSON file that is parsed for addresses.
const CAP: usize = 8 << 20;

/// What a JSON file names, and the end of its path to match with a string of
/// the code.
pub(super) struct Pending {
    seen: Seen,
    configures: bool,
    /// Directories and name, the name last. Compared and dropped.
    path: Vec<String>,
}

/// Files that other readers know, or that only tools read.
fn is_known(name: &str) -> bool {
    matches!(
        name,
        "package.json"
            | "package-lock.json"
            | "npm-shrinkwrap.json"
            | "composer.json"
            | "composer.lock"
            | "local.settings.json"
            | "manifest.json"
            | "components.json"
            | "biome.json"
            | "turbo.json"
            | "renovate.json"
    ) || ["tsconfig", "jsconfig", "appsettings", "wrangler."]
        .iter()
        .any(|start| name.starts_with(start))
}

pub(super) fn read(file: &FileInput, text: &str) -> Option<Pending> {
    let name = file.name_lowercase();
    if !file.has_extension("json") || is_known(&name) || text.len() > CAP {
        return None;
    }
    let configures = scope::is_config_data(file);
    if !(text.contains("://") || (configures && text.contains('_'))) {
        return None;
    }
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let mut seen = Seen::default();
    let lines = QuotedLines::new(text);
    strings(&value, &mut |value| {
        if value.contains("://") {
            seen.line = lines.of(value).unwrap_or(1);
            seen.url(value);
        }
        if value.len() <= 200 {
            commands::tokens(value, &mut seen);
        }
    });
    let mut path = file.dir_names().to_vec();
    path.push(file.file_stem().to_string() + ".json");
    Some(Pending {
        seen,
        configures,
        path,
    })
}

/// The path a string of the code ends in, without what only the code knows:
/// `@/data/a.json`, `../data/a.json` and `/app/data/a.json` end in `data/a.json`.
fn tail(reference: &str) -> Vec<&str> {
    let parts: Vec<&str> = reference
        .split(['/', '\\'])
        .filter(|part| !matches!(*part, "" | "." | ".."))
        .collect();
    let known = parts
        .iter()
        .rposition(|part| part.contains(['$', '{', '@', '~', '#']))
        .map_or(0, |at| at + 1);
    parts[known..].to_vec()
}

/// Adds what the JSON files that code reads name to their own files, and drops
/// the rest.
pub(super) fn resolve(partials: &mut [Partial]) {
    let references: BTreeSet<Vec<String>> = partials
        .iter()
        .flat_map(|partial| &partial.seen.json_refs)
        .map(|reference| tail(reference).into_iter().map(String::from).collect())
        .filter(|tail: &Vec<String>| !tail.is_empty())
        .collect();
    for partial in partials {
        let Some(json) = partial.json.take() else {
            continue;
        };
        let read =
            json.configures || (0..json.path.len()).any(|at| references.contains(&json.path[at..]));
        if read {
            partial.seen.absorb(json.seen);
            partial.only_json = true;
        }
    }
}
