//! Parsing shared by the extractors that read syntax trees.

use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use tree_sitter::{Node, ParseOptions, Parser, Range, Tree};

use super::component::{self, RegionKind, ScriptLanguage};
use crate::extract::{Failure, FileInput};
use crate::report::SourceLanguage;

const KOTLIN_EXTENSIONS: &[&str] = &["kt", "kts"];
const PYTHON_EXTENSIONS: &[&str] = &["py", "pyw", "pyi"];
const PHP_EXTENSIONS: &[&str] = &["php", "phtml", "php3", "php4", "php5", "php7"];

/// The source language of a file by extension, and the grammar that reads it.
/// The one place the `tests` and `text` extractors decide what a source file
/// is.
pub(super) fn source_language(file: &FileInput) -> Option<(SourceLanguage, tree_sitter::Language)> {
    let any = |extensions: &[&str]| extensions.iter().any(|e| file.has_extension(e));
    if file.has_extension("java") {
        Some((SourceLanguage::Java, tree_sitter_java::LANGUAGE.into()))
    } else if file.has_extension("cs") {
        Some((SourceLanguage::Csharp, tree_sitter_c_sharp::LANGUAGE.into()))
    } else if let Some(script) = ScriptLanguage::of_file(file) {
        Some((script.source_language(), script.grammar()))
    } else if any(PHP_EXTENSIONS) {
        Some((SourceLanguage::Php, tree_sitter_php::LANGUAGE_PHP.into()))
    } else if file.has_extension("dart") {
        Some((SourceLanguage::Dart, tree_sitter_dart::LANGUAGE.into()))
    } else if any(KOTLIN_EXTENSIONS) {
        Some((
            SourceLanguage::Kotlin,
            tree_sitter_kotlin_ng::LANGUAGE.into(),
        ))
    } else if file.has_extension("rs") {
        Some((SourceLanguage::Rust, tree_sitter_rust::LANGUAGE.into()))
    } else if any(PYTHON_EXTENSIONS) {
        Some((SourceLanguage::Python, tree_sitter_python::LANGUAGE.into()))
    } else if file.has_extension("swift") {
        Some((SourceLanguage::Swift, tree_sitter_swift::LANGUAGE.into()))
    } else {
        None
    }
}

/// True when [`source_trees`] has something to read in the file.
pub(super) fn is_source(file: &FileInput) -> bool {
    source_language(file).is_some() || component::holds_code(file)
}

/// A file's code: its language, its trees and whether any has error nodes.
pub(super) struct SourceTrees {
    pub language: SourceLanguage,
    pub trees: Vec<Tree>,
    pub syntax_errors: bool,
}

/// The syntax trees of a source file, or of the scripts of a component file.
/// A component counts under the language of its first script. The expressions
/// of its markup are not here: their lines are markup lines. `None` when the
/// file holds no source.
pub(super) fn source_trees(file: &FileInput) -> Result<Option<SourceTrees>, Failure> {
    if let Some((language, grammar)) = source_language(file) {
        let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
        let syntax_errors = tree.root_node().has_error();
        return Ok(Some(SourceTrees {
            language,
            trees: vec![tree],
            syntax_errors,
        }));
    }
    if !component::holds_code(file) {
        return Ok(None);
    }
    let mut scripts = component::scripts_of(file)?;
    scripts.trees.retain(|t| t.kind != RegionKind::Expression);
    let Some(language) = component::main_language(&scripts.trees) else {
        return Ok(None);
    };
    Ok(Some(SourceTrees {
        language: language.source_language(),
        trees: scripts.trees.into_iter().map(|t| t.tree).collect(),
        syntax_errors: scripts.syntax_errors,
    }))
}

/// The rows (0-based lines) that hold a token of `root` outside a comment.
pub(super) fn code_rows(root: Node<'_>) -> std::collections::BTreeSet<usize> {
    let mut rows = std::collections::BTreeSet::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind().ends_with("comment") {
            continue;
        }
        if node.child_count() == 0 {
            if node.end_byte() > node.start_byte() {
                rows.extend(node.start_position().row..=node.end_position().row);
            }
            continue;
        }
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    rows
}

/// Upper bound on parsing one file. Files are capped by `--max-file-size`;
/// this stops a pathological one from stalling the scan.
const PARSE_BUDGET: Duration = Duration::from_secs(10);

/// The file's text parsed with `grammar`, parsed once per file and grammar
/// however many extractors ask. `None` when there is no text or the parser
/// gives up.
pub(crate) fn syntax_tree(file: &FileInput, grammar: &tree_sitter::Language) -> Option<Tree> {
    file.syntax_tree(grammar, parse)
}

/// A shared time budget for parsing several regions of one file. Component
/// extractors parse each script block on its own, and the budget keeps the
/// total for the file under the same bound as one parse.
pub(super) struct ParseSession {
    started: Instant,
}

impl ParseSession {
    pub(super) fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }

    /// Parses only `range` of `source` with `grammar`. Node byte offsets and
    /// points stay in `source` coordinates, so the script's original lines
    /// and whitespace are kept without copying or rewriting its text.
    pub(super) fn parse_range(
        &self,
        grammar: &tree_sitter::Language,
        source: &str,
        range: Range,
    ) -> Option<Tree> {
        parse_with_budget(grammar, source, &[range], self.started)
    }
}

/// Parses only `ranges` of `source`, under a budget of its own.
pub(super) fn parse_ranges(
    grammar: &tree_sitter::Language,
    source: &str,
    ranges: &[Range],
) -> Option<Tree> {
    parse_with_budget(grammar, source, ranges, Instant::now())
}

/// Parses `source` with `grammar`. Extractors call [`syntax_tree`], which
/// parses a file once; only tests reach this directly. `None` when the parser gives up (budget
/// exhausted), which the caller records as a parse failure.
fn parse(grammar: &tree_sitter::Language, source: &str) -> Option<Tree> {
    parse_with_budget(grammar, source, &[], Instant::now())
}

fn parse_with_budget(
    grammar: &tree_sitter::Language,
    source: &str,
    ranges: &[Range],
    started: Instant,
) -> Option<Tree> {
    if started.elapsed() > PARSE_BUDGET {
        return None;
    }
    let mut parser = Parser::new();
    parser.set_language(grammar).ok()?;
    if !ranges.is_empty() {
        parser.set_included_ranges(ranges).ok()?;
    }
    let bytes = source.as_bytes();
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

/// The uncached parse, for tests that measure a string.
#[cfg(test)]
pub(super) fn parse_for_test(grammar: &tree_sitter::Language, source: &str) -> Option<Tree> {
    parse(grammar, source)
}
