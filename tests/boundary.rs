//! The privacy boundary, checked in source.
//!
//! Rust module privacy already hides the engine, `Identifiers` and
//! `FileInput`'s fields from extractors. This test is the second lock: it
//! fails when extractor code even asks for a file system, a path type, the
//! engine or the privacy constructors, so a raw path has no way in.

use std::fs;
use std::path::Path;

/// Tokens that must not appear in extractor code.
const FORBIDDEN: &[&str] = &[
    "std::fs",
    "std::path",
    "std::env",
    "std::process",
    "std::net",
    "PathBuf",
    "OsStr",
    "crate::engine",
    "Identifiers",
    "Privacy::new",
    "tokei::Languages",
    "ignore::",
    "walkdir",
];

fn extractor_sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/extractors");
    let mut sources: Vec<(String, String)> = fs::read_dir(&dir)
        .expect("src/extractors exists")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                fs::read_to_string(&path).unwrap(),
            )
        })
        .collect();
    sources.sort();
    assert!(sources.len() >= 2, "expected mod.rs and extractor files");
    sources
}

#[test]
fn extractor_code_reaches_no_file_system_path_or_engine_internals() {
    for (name, source) in extractor_sources() {
        for token in FORBIDDEN {
            // Doc comments may name a forbidden token to explain the rule.
            let uses = source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .any(|line| line.contains(token));
            assert!(!uses, "src/extractors/{name} uses `{token}`");
        }
    }
}

#[test]
fn the_check_itself_catches_a_violation() {
    let violating = "use std::fs;\nfn f() { let _ = fs::read(\"x\"); }\n";
    assert!(FORBIDDEN.iter().any(|token| violating.contains(token)));
}
