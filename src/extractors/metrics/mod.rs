//! Metrics extractor: per-function and per-type measurements from a parsed
//! syntax tree.
//!
//! This is the tree-sitter pipeline every language reuses. `measure.rs` holds
//! the walk and the definitions; each language is a [`measure::Syntax`] in its
//! own file, listed in [`syntax_for`]. Output is raw numbers: no thresholds,
//! scores or labels.
//!
//! Languages: Java (`java.rs`), C# (`csharp.rs`), JavaScript, JSX, TypeScript
//! TSX (`ecma.rs`), PHP (`php.rs`), Dart (`dart.rs`), Rust (`rust.rs`) and Python
//! (`python.rs`) and Swift (`swift.rs`). Each file documents its own
//! counting policy. The one policy that spans them: an anonymous callback (a
//! Java or C# lambda, a JS/TS anonymous arrow or function expression, a PHP
//! closure or `fn` inside a function, a Dart or Rust closure inside a function, a
//! Python `lambda` or Swift closure inside a function)
//! is not a function. Its body counts toward the function around it and adds
//! one cognitive nesting level. A named function (a C# local function, a JS/TS
//! declaration or a function bound to a name, which covers React function
//! components) is a function of its own and is not added to the one around it.
//!
//! Why it is our own code and not the `rust-code-analysis` crate: that crate
//! pins `tree-sitter` 0.20 and its own old copies of the Java and
//! TypeScript grammars, has no C#, PHP, Dart or Python grammar, and pulls in `walkdir`,
//! `globset` and `crossbeam`. We need current grammars for C#, TypeScript,
//! PHP and Dart in one tree-sitter version, so we reuse its published definitions
//! (Halstead operators and operands, McCabe cyclomatic) and write the walk
//! against `tree-sitter` directly. No source from it is copied, so no MPL-2.0
//! file enters the tree.
//!
//! Vue SFCs, Svelte components and HTML files are measured only in their
//! supported JavaScript or TypeScript `<script>` blocks. Markup, templates,
//! inert data scripts, external scripts and unsupported script languages are
//! not parsed. Each script block is read in the original file's coordinates,
//! so function records keep the component file and its lines.

use std::collections::{BTreeMap, HashSet};

use tokei::LanguageType;

use crate::extract::{Depth, EntityKind, Extractor, Failure, FileInput, Ident, Scan};
use crate::report::{
    Distribution, FunctionRecord, FunctionStats, HalsteadStats, LanguageKey, LanguageMetrics,
    Sections, TypeRecord, TypeStats,
};

mod common;
mod component;
mod csharp;
pub(in crate::extractors) mod dart;
mod ecma;
mod java;
mod kotlin;
mod measure;
mod php;
pub(in crate::extractors) mod python;
mod rust;
pub(in crate::extractors) mod swift;

use crate::extractors::parse::{syntax_tree, ParseSession};
use measure::{FunctionMeasure, Syntax, TypeMeasure};

pub struct MetricsExtractor;

const JAVASCRIPT: ecma::Ecma = ecma::Ecma(ecma::Dialect::JavaScript);
const TYPESCRIPT: ecma::Ecma = ecma::Ecma(ecma::Dialect::TypeScript);
const TSX: ecma::Ecma = ecma::Ecma(ecma::Dialect::Tsx);

/// The syntax for a language, if we measure it.
fn syntax_for(language: LanguageType) -> Option<&'static dyn Syntax> {
    match language {
        LanguageType::Java => Some(&java::Java),
        LanguageType::CSharp => Some(&csharp::CSharp),
        LanguageType::JavaScript | LanguageType::Jsx => Some(&JAVASCRIPT),
        LanguageType::TypeScript => Some(&TYPESCRIPT),
        LanguageType::Tsx => Some(&TSX),
        LanguageType::Php => Some(&php::Php),
        LanguageType::Dart => Some(&dart::Dart),
        LanguageType::Kotlin => Some(&kotlin::Kotlin),
        LanguageType::Rust => Some(&rust::Rust),
        LanguageType::Python => Some(&python::Python),
        LanguageType::Swift => Some(&swift::Swift),
        _ => None,
    }
}

/// The component format for a file language, if it embedded scripts.
fn component_kind(language: LanguageType) -> Option<component::ComponentKind> {
    match language {
        LanguageType::Vue => Some(component::ComponentKind::Vue),
        LanguageType::Svelte => Some(component::ComponentKind::Svelte),
        LanguageType::Html => Some(component::ComponentKind::Html),
        _ => None,
    }
}

/// A function in a parsed file: the name metrics qualifies it by, and where it
/// sits in the source.
pub(crate) struct FunctionSpan {
    pub name: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// A parsed source file and its functions, named as the metrics extractor
/// names them so identifiers minted from `name` match.
pub(crate) struct ParsedFile {
    pub tree: tree_sitter::Tree,
    pub functions: Vec<FunctionSpan>,
}

/// The file's tree and functions. `None` when we do not measure the file's
/// language, it has no text, or the parser gives up.
pub(crate) fn parse_file(file: &FileInput) -> Option<ParsedFile> {
    let syntax = syntax_for(file.language()?)?;
    let source = file.text()?;
    let tree = syntax_tree(file, &syntax.grammar())?;
    let measured = measure::measure_tree(syntax, &tree, source);
    let functions = measured
        .functions
        .into_iter()
        .map(|f| FunctionSpan {
            name: f.name,
            start_byte: f.span.0,
            end_byte: f.span.1,
        })
        .collect();
    Some(ParsedFile { tree, functions })
}

/// Languages we parse, for other extractors that walk the same trees.
pub(crate) fn is_parsed(language: LanguageType) -> bool {
    syntax_for(language).is_some()
}

/// What one file contributes.
pub struct Parsed {
    file: Option<Ident>,
    language: LanguageKey,
    syntax_errors: bool,
    functions: Vec<(Option<Ident>, FunctionMeasure)>,
    types: Vec<(Option<Ident>, TypeMeasure)>,
}

impl Extractor for MetricsExtractor {
    type Partial = Parsed;

    fn name(&self) -> &'static str {
        "metrics"
    }

    fn depth(&self) -> Depth {
        Depth::Parses
    }

    fn wants(&self, file: &FileInput) -> bool {
        if file.text().is_none()
            || !file.in_build_scope()
            || file.origin() != crate::report::Origin::FirstParty
            // TypeScript declaration files hold no bodies; some TS 5.x
            // syntax in them is newer than the grammar.
            || file.name_lowercase().ends_with(".d.ts")
        {
            return false;
        }
        let Some(language) = file.language() else {
            return false;
        };
        if syntax_for(language).is_some() {
            return true;
        }
        let Some(kind) = component_kind(language) else {
            return false;
        };
        file.text()
            .is_some_and(|text| component::has_script(kind, text))
    }

    fn extract(&self, file: &FileInput) -> Result<Parsed, Failure> {
        let language = file.language().ok_or_else(Failure::internal)?;
        if let Some(kind) = component_kind(language) {
            return extract_component(file, language, kind);
        }
        let syntax = syntax_for(language).ok_or_else(Failure::internal)?;
        let text = file.text().ok_or_else(Failure::internal)?;
        let tree = syntax_tree(file, &syntax.grammar()).ok_or_else(Failure::parse)?;
        let measured = measure::measure_tree(syntax, &tree, text);
        Ok(Parsed {
            file: file.id().cloned(),
            language: language.into(),
            syntax_errors: measured.syntax_errors,
            functions: measured
                .functions
                .into_iter()
                .map(|f| (file.entity_id(EntityKind::Function, &f.name), f))
                .collect(),
            types: measured
                .types
                .into_iter()
                .map(|t| (file.entity_id(EntityKind::Type, &t.name), t))
                .collect(),
        })
    }

    fn has_syntax_errors(&self, partial: &Parsed) -> bool {
        partial.syntax_errors
    }

    fn finish(&self, partials: Vec<Parsed>, _: &Scan, report: &mut Sections) {
        let mut by_language: BTreeMap<LanguageKey, Values> = BTreeMap::new();
        for parsed in partials {
            let values = by_language.entry(parsed.language).or_default();
            values.files += 1;
            for (id, f) in parsed.functions {
                values.function(&f);
                if let (Some(id), Some(file)) = (id, parsed.file.clone()) {
                    report.metrics.functions.push(FunctionRecord {
                        id,
                        file,
                        kind: f.kind,
                        length_lines: f.length_lines,
                        parameters: f.parameters,
                        cyclomatic: f.cyclomatic,
                        cognitive: f.cognitive,
                        max_nesting: f.max_nesting,
                        halstead: f.halstead,
                    });
                }
            }
            for (id, t) in parsed.types {
                values.type_(&t);
                if let (Some(id), Some(file)) = (id, parsed.file.clone()) {
                    report.metrics.types.push(TypeRecord {
                        id,
                        file,
                        kind: t.kind,
                        length_lines: t.length_lines,
                        methods: t.methods,
                        fields: t.fields,
                    });
                }
            }
        }
        for (language, values) in by_language {
            report.metrics.languages.insert(language, values.stats());
        }
    }
}

/// Parses each supported script block of a Vue, Svelte or HTML file in its
/// original source coordinates and merges the measurements under the file's
/// primary language.
fn extract_component(
    file: &FileInput,
    language: LanguageType,
    kind: component::ComponentKind,
) -> Result<Parsed, Failure> {
    let text = file.text().ok_or_else(Failure::internal)?;
    let blocks = component::scripts(kind, text);
    let session = ParseSession::new();
    let mut functions = Vec::new();
    let mut types = Vec::new();
    let mut function_names = HashSet::new();
    let mut type_names = HashSet::new();
    let mut syntax_errors = false;

    for block in blocks {
        let body = text
            .get(block.range.start_byte..block.range.end_byte)
            .ok_or_else(Failure::internal)?;
        if body.trim().is_empty() {
            continue;
        }
        let syntax: &'static dyn Syntax = match block.language {
            component::ScriptLanguage::JavaScript => &JAVASCRIPT,
            component::ScriptLanguage::TypeScript => &TYPESCRIPT,
            component::ScriptLanguage::Tsx => &TSX,
        };
        let grammar = syntax.grammar();
        let tree = session
            .parse_range(&grammar, text, block.range)
            .ok_or_else(Failure::parse)?;
        let measured = measure::measure_tree(syntax, &tree, text);
        syntax_errors |= measured.syntax_errors;
        for mut function in measured.functions {
            function.name = unique_name(&mut function_names, function.name);
            functions.push(function);
        }
        for mut type_ in measured.types {
            type_.name = unique_name(&mut type_names, type_.name);
            types.push(type_);
        }
    }

    Ok(Parsed {
        file: file.id().cloned(),
        language: language.into(),
        syntax_errors,
        functions: functions
            .into_iter()
            .map(|f| (file.entity_id(EntityKind::Function, &f.name), f))
            .collect(),
        types: types
            .into_iter()
            .map(|t| (file.entity_id(EntityKind::Type, &t.name), t))
            .collect(),
    })
}

/// Keeps names unique among the blocks of one component file, using the same
/// `#2`, `#3` suffix convention as the measuring walk uses within one tree.
fn unique_name(seen: &mut HashSet<String>, name: String) -> String {
    if seen.insert(name.clone()) {
        return name;
    }
    let (base, start) = split_suffix(&name).unwrap_or((name.as_str(), 2));
    let mut suffix = start;
    loop {
        let candidate = format!("{base}#{suffix}");
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        suffix += 1;
    }
}

fn split_suffix(name: &str) -> Option<(&str, u64)> {
    let (base, digits) = name.rsplit_once('#')?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((base, digits.parse::<u64>().ok()?.max(2)))
}

/// Every value of one language, kept until the distributions are computed.
#[derive(Default)]
struct Values {
    files: u64,
    length: Vec<u64>,
    parameters: Vec<u64>,
    cyclomatic: Vec<u64>,
    cognitive: Vec<u64>,
    max_nesting: Vec<u64>,
    operators: Vec<u64>,
    operands: Vec<u64>,
    total_operators: Vec<u64>,
    total_operands: Vec<u64>,
    type_length: Vec<u64>,
    methods: Vec<u64>,
    fields: Vec<u64>,
}

impl Values {
    fn function(&mut self, f: &FunctionMeasure) {
        self.length.push(f.length_lines);
        self.parameters.push(f.parameters);
        self.cyclomatic.push(f.cyclomatic);
        self.cognitive.push(f.cognitive);
        self.max_nesting.push(f.max_nesting);
        self.operators.push(f.halstead.distinct_operators);
        self.operands.push(f.halstead.distinct_operands);
        self.total_operators.push(f.halstead.total_operators);
        self.total_operands.push(f.halstead.total_operands);
    }

    fn type_(&mut self, t: &TypeMeasure) {
        self.type_length.push(t.length_lines);
        self.methods.push(t.methods);
        self.fields.push(t.fields);
    }

    fn stats(self) -> LanguageMetrics {
        LanguageMetrics {
            files: self.files,
            functions: FunctionStats {
                count: self.length.len() as u64,
                length_lines: Distribution::of(self.length),
                parameters: Distribution::of(self.parameters),
                cyclomatic: Distribution::of(self.cyclomatic),
                cognitive: Distribution::of(self.cognitive),
                max_nesting: Distribution::of(self.max_nesting),
                halstead: HalsteadStats {
                    distinct_operators: Distribution::of(self.operators),
                    distinct_operands: Distribution::of(self.operands),
                    total_operators: Distribution::of(self.total_operators),
                    total_operands: Distribution::of(self.total_operands),
                },
            },
            types: TypeStats {
                count: self.type_length.len() as u64,
                length_lines: Distribution::of(self.type_length),
                methods: Distribution::of(self.methods),
                fields: Distribution::of(self.fields),
            },
        }
    }
}

#[cfg(test)]
mod component_tests;
#[cfg(test)]
mod csharp_tests;
#[cfg(test)]
mod dart_tests;
#[cfg(test)]
mod deep_tests;
#[cfg(test)]
mod ecma_tests;
#[cfg(test)]
mod kotlin_tests;
#[cfg(test)]
mod php_tests;
#[cfg(test)]
mod python_tests;
#[cfg(test)]
mod rust_tests;
#[cfg(test)]
mod swift_tests;
#[cfg(test)]
mod tests;
