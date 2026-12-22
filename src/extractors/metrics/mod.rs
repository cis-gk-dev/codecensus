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
//! Vue, Svelte and Astro components and HTML files are measured only in the
//! regions `extractors::component` finds: supported `<script>` blocks, and
//! Astro's frontmatter and expressions. Each region is read in the original
//! file's coordinates, so function records keep the component file and its
//! lines.

use std::collections::{BTreeMap, HashSet};

use tokei::LanguageType;

use crate::extract::{Depth, EntityKind, Extractor, Failure, FileInput, Ident, Scan};
use crate::report::{
    CodeRole, Distribution, FunctionRecord, FunctionStats, HalsteadStats, LanguageKey,
    LanguageMetrics, RoleMetrics, Sections, TypeRecord, TypeStats,
};

mod common;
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

use crate::extractors::component::{self, ScriptLanguage, Scripts};
use crate::extractors::parse::syntax_tree;
use crate::extractors::role::role_of;
use measure::{FunctionMeasure, Measured, Syntax, TypeMeasure};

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

/// The syntax for one region of a component file.
fn script_syntax(language: ScriptLanguage) -> &'static dyn Syntax {
    match language {
        ScriptLanguage::JavaScript => &JAVASCRIPT,
        ScriptLanguage::TypeScript => &TYPESCRIPT,
        ScriptLanguage::Tsx => &TSX,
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
    /// One tree for a source file, one per region for a component.
    pub trees: Vec<tree_sitter::Tree>,
    pub functions: Vec<FunctionSpan>,
    /// The JavaScript-family language of a component's code.
    pub(in crate::extractors) script: Option<ScriptLanguage>,
    pub syntax_errors: bool,
}

/// The file's trees and functions. `None` when we do not measure the file's
/// language, it has no text, or the parser gives up.
pub(crate) fn parse_file(file: &FileInput) -> Option<ParsedFile> {
    let source = file.text()?;
    let (trees, measured, script) = match syntax_for(file.language()?) {
        Some(syntax) => {
            let tree = syntax_tree(file, &syntax.grammar())?;
            let measured = measure::measure_tree(syntax, &tree, source);
            (vec![tree], measured, None)
        }
        None => {
            let scripts = component::scripts_of(file).ok()?;
            let measured = measure_scripts(&scripts, source);
            let script = component::main_language(&scripts.trees);
            let trees = scripts.trees.into_iter().map(|t| t.tree).collect();
            (trees, measured, script)
        }
    };
    let functions = measured
        .functions
        .into_iter()
        .map(|f| FunctionSpan {
            name: f.name,
            start_byte: f.span.0,
            end_byte: f.span.1,
        })
        .collect();
    Some(ParsedFile {
        trees,
        functions,
        script,
        syntax_errors: measured.syntax_errors,
    })
}

/// Files we parse, for other extractors that walk the same trees.
pub(crate) fn is_parsed(file: &FileInput) -> bool {
    file.language().and_then(syntax_for).is_some() || component::holds_code(file)
}

/// What one file contributes.
pub struct Parsed {
    file: Option<Ident>,
    role: CodeRole,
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
        is_parsed(file)
    }

    fn extract(&self, file: &FileInput) -> Result<Parsed, Failure> {
        let language = file.language().ok_or_else(Failure::internal)?;
        let text = file.text().ok_or_else(Failure::internal)?;
        let measured = match syntax_for(language) {
            Some(syntax) => {
                let tree = syntax_tree(file, &syntax.grammar()).ok_or_else(Failure::parse)?;
                measure::measure_tree(syntax, &tree, text)
            }
            None => measure_scripts(&component::scripts_of(file)?, text),
        };
        Ok(Parsed {
            file: file.id().cloned(),
            role: role_of(file),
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
        let mut by_language: BTreeMap<LanguageKey, BTreeMap<CodeRole, Values>> = BTreeMap::new();
        for parsed in partials {
            let roles = by_language.entry(parsed.language).or_default();
            let values = roles.entry(parsed.role).or_default();
            values.files += 1;
            for (id, f) in parsed.functions {
                values.function(&f);
                if let (Some(id), Some(file)) = (id, parsed.file.clone()) {
                    report.metrics.functions.push(FunctionRecord {
                        id,
                        file,
                        role: parsed.role,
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
                        role: parsed.role,
                        kind: t.kind,
                        length_lines: t.length_lines,
                        methods: t.methods,
                        fields: t.fields,
                    });
                }
            }
        }
        for (language, mut roles) in by_language {
            for role in [CodeRole::Product, CodeRole::Test] {
                roles.entry(role).or_default();
            }
            let mut all = Values::default();
            let roles = roles
                .into_iter()
                .map(|(role, values)| {
                    all.append(&values);
                    (role, values.stats())
                })
                .collect();
            let RoleMetrics {
                files,
                functions,
                types,
            } = all.stats();
            let metrics = LanguageMetrics {
                files,
                functions,
                types,
                roles,
            };
            report.metrics.languages.insert(language, metrics);
        }
    }
}

/// Measures every region of a component and merges the measurements, which
/// count under the file's primary language.
fn measure_scripts(scripts: &Scripts, text: &str) -> Measured {
    let mut all = Measured {
        functions: Vec::new(),
        types: Vec::new(),
        syntax_errors: scripts.syntax_errors,
    };
    let mut function_names = HashSet::new();
    let mut type_names = HashSet::new();
    for script in &scripts.trees {
        let measured = measure::measure_tree(script_syntax(script.language), &script.tree, text);
        for mut function in measured.functions {
            function.name = unique_name(&mut function_names, function.name);
            all.functions.push(function);
        }
        for mut type_ in measured.types {
            type_.name = unique_name(&mut type_names, type_.name);
            all.types.push(type_);
        }
    }
    all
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

/// Every value of one group of files, kept until the distributions are computed.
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

    fn append(&mut self, other: &Self) {
        self.files += other.files;
        for (all, part) in [
            (&mut self.length, &other.length),
            (&mut self.parameters, &other.parameters),
            (&mut self.cyclomatic, &other.cyclomatic),
            (&mut self.cognitive, &other.cognitive),
            (&mut self.max_nesting, &other.max_nesting),
            (&mut self.operators, &other.operators),
            (&mut self.operands, &other.operands),
            (&mut self.total_operators, &other.total_operators),
            (&mut self.total_operands, &other.total_operands),
            (&mut self.type_length, &other.type_length),
            (&mut self.methods, &other.methods),
            (&mut self.fields, &other.fields),
        ] {
            all.extend(part);
        }
    }

    fn stats(self) -> RoleMetrics {
        RoleMetrics {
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
