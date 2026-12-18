//! Parsing shared by the extractors that read syntax trees.

use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use tree_sitter::{ParseOptions, Parser, Tree};

/// Upper bound on parsing one file. Files are capped by `--max-file-size`;
/// this stops a pathological one from stalling the scan.
const PARSE_BUDGET: Duration = Duration::from_secs(10);

/// Parses `source` with `grammar`. `None` when the parser gives up (budget
/// exhausted), which the caller records as a parse failure.
pub(super) fn parse(grammar: &tree_sitter::Language, source: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(grammar).ok()?;
    let bytes = source.as_bytes();
    let started = Instant::now();
    let mut over_budget = |_: &tree_sitter::ParseState| {
        if started.elapsed() > PARSE_BUDGET {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    parser.parse_with_options(
        &mut |offset, _| &bytes[offset.min(bytes.len())..],
        None,
        Some(ParseOptions::new().progress_callback(&mut over_budget)),
    )
}
