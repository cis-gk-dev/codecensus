//! Touchpoints in source: Java, C#, JS/TS, PHP, Dart, Rust, Python, Kotlin and Swift, read
//! with tree-sitter.
//!
//! A walk collects raw signals (imports, type and annotation names, calls,
//! string literals) and [`decide`] is the one place they become hits, through
//! the tables in `names`. Comments are skipped by the grammar, and a string is
//! read only for the shape of a connection string or URL.

use std::cell::RefCell;
use std::collections::BTreeSet;

use tree_sitter::Node;

use crate::extract::{Failure, FileInput};
use crate::extractors::component;
use crate::extractors::parse::syntax_tree;
use crate::extractors::rust_use;
use crate::report::{DatabaseKind, HttpClientKind, ScheduleKind};

use super::names::{
    driver_hit, function_hits, member_hit, name_hits, names_a_server, type_hits, value_hits, Hit,
    Lang,
};
use super::{hosts, scope, surface, Seen};

const JAVA: &[&str] = &["java"];
const CSHARP: &[&str] = &["cs"];
const JS: &[&str] = &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];
const PHP: &[&str] = &["php", "phtml", "php3", "php4", "php5", "php7"];
const DART: &[&str] = &["dart"];
const KOTLIN: &[&str] = &["kt", "kts"];
const RUST: &[&str] = &["rs"];
const PYTHON: &[&str] = &["py", "pyw"];
const SWIFT: &[&str] = &["swift"];

pub(super) fn lang(file: &FileInput) -> Option<Lang> {
    let any = |list: &[&str]| list.iter().any(|e| file.has_extension(e));
    if any(JAVA) {
        Some(Lang::Java)
    } else if any(CSHARP) {
        Some(Lang::Csharp)
    } else if any(JS) {
        Some(Lang::Js)
    } else if any(PHP) && !file.name_lowercase().ends_with(".blade.php") {
        Some(Lang::Php)
    } else if any(DART) {
        Some(Lang::Dart)
    } else if any(KOTLIN) {
        Some(Lang::Kotlin)
    } else if any(RUST) {
        Some(Lang::Rust)
    } else if any(PYTHON) {
        Some(Lang::Python)
    } else if any(SWIFT) {
        Some(Lang::Swift)
    } else {
        None
    }
}

/// Keys of a PHP config array whose string values may name a driver.
const PHP_DRIVER_KEYS: &[&str] = &[
    "driver",
    "default",
    "connection",
    "db_connection",
    "dbdriver",
    "transport",
    "mailer",
];

#[derive(Default)]
struct Signals {
    imports: Vec<(String, u64)>,
    /// Rust path heads (`Agenda` in `Agenda::new()`), kept apart from
    /// `imports` until they are matched against the file's `use` roots.
    rust_path_heads: Vec<(String, u64)>,
    /// Crates a Rust file names in `use` or `extern crate`, matched in
    /// `finish` together with the scan's `Cargo.toml` crates.
    rust_use_roots: BTreeSet<String>,
    /// Types, annotations and static call objects, by simple name.
    types: Vec<(String, u64)>,
    /// Calls of a global function.
    calls: Vec<(String, u64)>,
    /// `object.method(...)` with a plain identifier object.
    members: Vec<(String, String, u64)>,
    strings: Vec<(String, u64)>,
    /// Names bound in the file. Calls to them are excluded from global calls.
    declared: BTreeSet<String>,
    /// String values under a PHP config key that names a driver.
    driver_values: Vec<(String, u64)>,
    /// Uses decided in the walk itself.
    direct: Vec<(Hit, u64)>,
}

thread_local! {
    /// Byte offsets of the line starts of the file being walked on this thread.
    static LINE_STARTS: RefCell<(usize, Vec<usize>)> = const { RefCell::new((0, Vec::new())) };
}

/// Records the line starts of one file before its tree is walked.
fn prepare_lines(source: &[u8]) {
    let mut starts = vec![0usize];
    for (index, &byte) in source.iter().enumerate() {
        if byte == b'\n' {
            starts.push(index + 1);
        }
    }
    LINE_STARTS.with(|cache| *cache.borrow_mut() = (source.as_ptr() as usize, starts));
}

/// The 1-based line of a byte offset in the source text being walked.
fn line_at(source: &[u8], offset: usize) -> u64 {
    LINE_STARTS.with(|cache| {
        let cache = cache.borrow();
        if cache.0 != source.as_ptr() as usize || cache.1.is_empty() {
            return 1;
        }
        cache
            .1
            .partition_point(|&start| start <= offset.min(source.len()))
            .max(1) as u64
    })
}

/// What a Rust file contributes that needs scan-wide knowledge: the scoped
/// path heads (`Agenda` in `Agenda::new()`). `finish` matches them against
/// the crates the scan's `Cargo.toml` files declare; a head the file itself
/// `use`s is already resolved in `read`.
#[derive(Default)]
pub(super) struct RustSignals {
    pub(super) heads: Vec<(String, u64)>,
}

/// Reads one source file. True when the tree has error nodes.
pub(super) fn read(
    lang: Lang,
    file: &FileInput,
    text: &str,
    seen: &mut Seen,
    facts: &mut surface::Facts,
) -> Result<(bool, RustSignals), Failure> {
    let grammar = match lang {
        Lang::Java => tree_sitter_java::LANGUAGE.into(),
        Lang::Csharp => tree_sitter_c_sharp::LANGUAGE.into(),
        Lang::Js if file.has_extension("tsx") => tree_sitter_typescript::LANGUAGE_TSX.into(),
        Lang::Js if ["ts", "mts", "cts"].iter().any(|e| file.has_extension(e)) => {
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
        }
        Lang::Js => tree_sitter_javascript::LANGUAGE.into(),
        Lang::Php => tree_sitter_php::LANGUAGE_PHP.into(),
        Lang::Dart => tree_sitter_dart::LANGUAGE.into(),
        Lang::Kotlin => tree_sitter_kotlin_ng::LANGUAGE.into(),
        Lang::Rust => tree_sitter_rust::LANGUAGE.into(),
        Lang::Python => tree_sitter_python::LANGUAGE.into(),
        Lang::Swift => tree_sitter_swift::LANGUAGE.into(),
    };
    let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
    let root = tree.root_node();
    let mut signals = Signals::default();
    prepare_lines(text.as_bytes());
    walk(lang, root, text.as_bytes(), &mut signals);
    if file.name_lowercase().ends_with(".d.ts") {
        // Generated Worker types declare every binding type there is.
        signals
            .types
            .retain(|(ty, _)| !matches!(ty.as_str(), "D1Database" | "R2Bucket" | "KVNamespace"));
    }
    decide(lang, &signals, seen);
    if scope::is_test(file) {
        providers_of_urls(&signals, seen);
    } else {
        surface::read(
            lang,
            &[(root, None)],
            text.as_bytes(),
            file,
            &signals.imports,
            seen,
            facts,
        );
    }
    let rust = if lang == Lang::Rust {
        // A head the file also `use`s counts at once. The rest wait for
        // `finish`, which knows the crates the scan's Cargo.toml files declare.
        let mut head_lines: std::collections::BTreeMap<String, u64> =
            std::collections::BTreeMap::new();
        for (head, line) in &signals.rust_path_heads {
            if signals.rust_use_roots.contains(head) {
                seen.line = *line;
                for hit in name_hits(Lang::Rust, head) {
                    seen.import_of(hit);
                }
            }
            head_lines.entry(head.clone()).or_insert(*line);
        }
        RustSignals {
            heads: head_lines.into_iter().collect(),
        }
    } else {
        RustSignals::default()
    };
    Ok((root.has_error(), rust))
}

/// The providers whose API host a test names. The host itself is not kept: what
/// a test calls is not a system the product talks to.
fn providers_of_urls(signals: &Signals, seen: &mut Seen) {
    for (string, line) in &signals.strings {
        let hits = hosts::external(string).map_or(Vec::new(), |found| found.hits);
        for hit in hits
            .into_iter()
            .filter(|hit| matches!(hit, Hit::Provider(_)))
        {
            seen.line = *line;
            seen.use_of(hit);
        }
    }
}

/// Reads the JavaScript and TypeScript inside a component file as one module.
/// True when a script has error nodes.
pub(super) fn read_component(
    file: &FileInput,
    text: &str,
    seen: &mut Seen,
    facts: &mut surface::Facts,
) -> Result<bool, Failure> {
    let scripts = component::scripts_of(file)?;
    let mut signals = Signals::default();
    prepare_lines(text.as_bytes());
    for script in &scripts.trees {
        walk(
            Lang::Js,
            script.tree.root_node(),
            text.as_bytes(),
            &mut signals,
        );
    }
    decide(Lang::Js, &signals, seen);
    if !scope::is_test(file) {
        let trees: Vec<_> = scripts
            .trees
            .iter()
            .map(|script| (script.tree.root_node(), Some(script.kind)))
            .collect();
        surface::read(
            Lang::Js,
            &trees,
            text.as_bytes(),
            file,
            &signals.imports,
            seen,
            facts,
        );
    }
    Ok(scripts.syntax_errors)
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// A string literal's content with its quotes and prefixes removed.
fn unquote(raw: &str) -> String {
    raw.trim_start_matches(['@', '$', 'b', 'B'])
        .trim_matches(['"', '\'', '`'])
        .to_string()
}

/// `java.io.File`, `List<File>`, `Foo\Bar` and `File[]` as `File`, `List`,
/// `Bar` and `File`.
fn simple_type(raw: &str) -> String {
    let head = raw.split(['<', '[', '?']).next().unwrap_or("");
    let last = head.rsplit(['.', '\\', ':']).next().unwrap_or("");
    last.trim().to_string()
}

fn walk(lang: Lang, root: Node<'_>, source: &[u8], sig: &mut Signals) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let kind = node.kind();
        if matches!(kind, "comment" | "line_comment" | "block_comment") {
            continue;
        }
        let done = match lang {
            Lang::Java => java_node(node, source, sig),
            Lang::Csharp => csharp_node(node, source, sig),
            Lang::Js => js_node(node, source, sig),
            Lang::Php => php_node(node, source, sig),
            Lang::Dart => dart_node(node, source, sig),
            Lang::Kotlin => kotlin_node(node, source, sig),
            Lang::Rust => rust_node(node, source, sig),
            Lang::Python => python_node(node, source, sig),
            Lang::Swift => swift_node(node, source, sig),
        };
        if done {
            continue;
        }
        if !matches!(lang, Lang::Php | Lang::Rust) {
            if let Some(ty) = node.child_by_field_name("type") {
                sig.types.push((
                    simple_type(text(ty, source)),
                    line_at(source, node.start_byte()),
                ));
            }
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

/// Handles the nodes with a meaning of their own. True when the node's
/// children need no walk.
fn java_node(node: Node<'_>, source: &[u8], sig: &mut Signals) -> bool {
    match node.kind() {
        "import_declaration" => {
            let raw = text(node, source);
            let name = raw
                .trim_start_matches("import")
                .trim()
                .trim_start_matches("static")
                .trim()
                .trim_end_matches(';')
                .trim()
                .trim_end_matches('*')
                .trim_end_matches('.');
            sig.imports.push((
                name.replace(char::is_whitespace, ""),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "package_declaration" => true,
        "string_literal" => {
            sig.strings.push((
                unquote(text(node, source)),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "method_invocation" => {
            if let Some(object) = node.child_by_field_name("object") {
                if object.kind() == "identifier" {
                    sig.types.push((
                        text(object, source).to_string(),
                        line_at(source, node.start_byte()),
                    ));
                }
            }
            false
        }
        "marker_annotation" | "annotation" => {
            if let Some(name) = node.child_by_field_name("name") {
                sig.types.push((
                    simple_type(text(name, source)),
                    line_at(source, node.start_byte()),
                ));
            }
            false
        }
        _ => false,
    }
}

fn csharp_node(node: Node<'_>, source: &[u8], sig: &mut Signals) -> bool {
    match node.kind() {
        "using_directive" => {
            let raw = text(node, source);
            let body = raw.trim_start_matches("global").trim();
            let body = body.trim_start_matches("using").trim();
            let body = body.trim_start_matches("static").trim();
            let body = body.trim_end_matches(';').trim();
            let body = body.rsplit('=').next().unwrap_or(body).trim();
            sig.imports.push((
                body.replace(char::is_whitespace, ""),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "string_literal"
        | "verbatim_string_literal"
        | "raw_string_literal"
        | "interpolated_string_expression" => {
            sig.strings.push((
                unquote(text(node, source)),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "attribute" => {
            if let Some(name) = node.child_by_field_name("name") {
                sig.types.push((
                    simple_type(text(name, source)),
                    line_at(source, node.start_byte()),
                ));
            }
            false
        }
        "member_access_expression" => {
            if let Some(object) = node.child_by_field_name("expression") {
                let name = text(object, source);
                if object.kind() == "identifier" {
                    sig.types
                        .push((name.to_string(), line_at(source, node.start_byte())));
                } else if matches!(
                    object.kind(),
                    "member_access_expression" | "alias_qualified_name"
                ) {
                    let path = name.replace(char::is_whitespace, "");
                    if matches!(path.as_str(), "System.IO.File" | "global::System.IO.File") {
                        sig.direct
                            .push((Hit::FileIo, line_at(source, node.start_byte())));
                    }
                }
            }
            false
        }
        _ => false,
    }
}

fn dart_node(node: Node<'_>, source: &[u8], sig: &mut Signals) -> bool {
    match node.kind() {
        "import_specification" | "library_export" => {
            if let Some(uri) = node.child_by_field_name("uri") {
                let uri = unquote(text(uri, source));
                if let Some(package) = uri.strip_prefix("package:") {
                    sig.imports
                        .push((package.to_string(), line_at(source, node.start_byte())));
                }
            }
            true
        }
        "string_literal" => {
            sig.strings.push((
                unquote(text(node, source)),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "call_expression" => {
            if let Some(function) = node.child_by_field_name("function") {
                if function.kind() == "identifier" {
                    let name = text(function, source);
                    sig.calls
                        .push((name.to_string(), line_at(source, node.start_byte())));
                    sig.types
                        .push((name.to_string(), line_at(source, node.start_byte())));
                }
            }
            false
        }
        _ => false,
    }
}

fn kotlin_node(node: Node<'_>, source: &[u8], sig: &mut Signals) -> bool {
    match node.kind() {
        "import" => {
            let raw = text(node, source);
            let name = raw
                .trim_start_matches("import")
                .trim()
                .trim_end_matches(';')
                .trim()
                .trim_end_matches('*')
                .trim_end_matches('.');
            let name = name.split(" as ").next().unwrap_or(name);
            sig.imports.push((
                name.replace(char::is_whitespace, ""),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "package_header" => true,
        "string_literal" | "multiline_string_literal" => {
            sig.strings.push((
                unquote(text(node, source)),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "user_type" => {
            sig.types.push((
                simple_type(text(node, source)),
                line_at(source, node.start_byte()),
            ));
            false
        }
        "call_expression" => {
            if let Some(callee) = node.named_child(0) {
                match callee.kind() {
                    "identifier" => {
                        let name = text(callee, source);
                        sig.calls
                            .push((name.to_string(), line_at(source, node.start_byte())));
                        sig.types
                            .push((name.to_string(), line_at(source, node.start_byte())));
                    }
                    "navigation_expression" => {
                        if let Some(object) = callee.named_child(0) {
                            if object.kind() == "identifier" {
                                sig.types.push((
                                    text(object, source).to_string(),
                                    line_at(source, node.start_byte()),
                                ));
                            }
                        }
                    }
                    _ => {}
                }
            }
            false
        }
        _ => false,
    }
}

/// The text of a Rust string literal without its `r#"`...`"#` or quotes.
fn rust_unquote(raw: &str) -> String {
    raw.trim_start_matches(['b', 'r', '#'])
        .trim_matches(['#', '"'])
        .to_string()
}

/// The leftmost segment of a path of `a::b::c`, when it is a plain name.
fn rust_crate_of(node: Node<'_>, source: &[u8]) -> Option<String> {
    let mut current = node;
    while matches!(
        current.kind(),
        "scoped_identifier" | "scoped_type_identifier"
    ) {
        current = current.child_by_field_name("path")?;
    }
    (current.kind() == "identifier").then(|| text(current, source).to_string())
}

/// A call of a file system function by path: `fs::read(..)`,
/// `std::fs::write(..)`, `File::open(..)`, `OpenOptions::new()`.
fn rust_file_call(function: Node<'_>, source: &[u8]) -> bool {
    let (Some(path), Some(name)) = (
        function.child_by_field_name("path"),
        function.child_by_field_name("name"),
    ) else {
        return false;
    };
    if path.end_byte() - path.start_byte() > 32 {
        return false;
    }
    let path = text(path, source);
    let name = text(name, source);
    matches!(path, "fs" | "std::fs" | "tokio::fs" | "async_std::fs")
        || (matches!(
            path,
            "File" | "fs::File" | "std::fs::File" | "tokio::fs::File" | "async_std::fs::File"
        ) && matches!(name, "open" | "create" | "create_new" | "options"))
        || (matches!(
            path,
            "OpenOptions" | "fs::OpenOptions" | "std::fs::OpenOptions" | "tokio::fs::OpenOptions"
        ) && name == "new")
}

fn rust_node(node: Node<'_>, source: &[u8], sig: &mut Signals) -> bool {
    match node.kind() {
        "use_declaration" => {
            if let Some(argument) = node.child_by_field_name("argument") {
                for leaf in rust_use::leaves(argument, source) {
                    let mut segments = leaf.segments.iter();
                    let (Some(first), second) = (segments.next(), segments.next()) else {
                        continue;
                    };
                    if matches!(first.as_str(), "crate" | "self" | "super") {
                        continue;
                    }
                    sig.rust_use_roots.insert(first.clone());
                    sig.imports
                        .push((first.clone(), line_at(source, node.start_byte())));
                    if let Some(second) = second {
                        sig.imports.push((
                            format!("{first}::{second}"),
                            line_at(source, node.start_byte()),
                        ));
                    }
                }
            }
            true
        }
        "extern_crate_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                let name = text(name, source).to_string();
                sig.rust_use_roots.insert(name.clone());
                sig.imports.push((name, line_at(source, node.start_byte())));
            }
            true
        }
        "scoped_identifier" | "scoped_type_identifier" => {
            if let Some(name) = rust_crate_of(node, source) {
                sig.rust_path_heads
                    .push((name, line_at(source, node.start_byte())));
            }
            true
        }
        "string_literal" | "raw_string_literal" => {
            sig.strings.push((
                rust_unquote(text(node, source)),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "call_expression" => {
            if let Some(function) = node.child_by_field_name("function") {
                if function.kind() == "scoped_identifier" && rust_file_call(function, source) {
                    sig.direct
                        .push((Hit::FileIo, line_at(source, node.start_byte())));
                }
            }
            false
        }
        _ => false,
    }
}

/// The text of a Python string without its prefix letters and quotes.
fn python_string(raw: &str) -> String {
    raw.trim_start_matches(|c: char| c.is_ascii_alphabetic())
        .trim_matches(['"', '\''])
        .to_string()
}

/// A dotted name written with no spaces.
fn dotted_text(node: Node<'_>, source: &[u8]) -> String {
    text(node, source)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Strings longer than this are prose (a docstring), never a connection
/// string or a URL.
const MAX_PYTHON_STRING: usize = 1024;

fn python_node(node: Node<'_>, source: &[u8], sig: &mut Signals) -> bool {
    match node.kind() {
        "import_statement" => {
            let mut cursor = node.walk();
            for name in node.children_by_field_name("name", &mut cursor) {
                let dotted = if name.kind() == "aliased_import" {
                    name.child_by_field_name("name")
                } else {
                    Some(name)
                };
                if let Some(dotted) = dotted {
                    sig.imports.push((
                        dotted_text(dotted, source),
                        line_at(source, node.start_byte()),
                    ));
                }
            }
            true
        }
        "import_from_statement" => {
            let Some(module) = node.child_by_field_name("module_name") else {
                return true;
            };
            if module.kind() == "relative_import" {
                return true;
            }
            let module = dotted_text(module, source);
            let mut cursor = node.walk();
            for name in node.children_by_field_name("name", &mut cursor) {
                let dotted = if name.kind() == "aliased_import" {
                    name.child_by_field_name("name")
                } else {
                    Some(name)
                };
                if let Some(dotted) = dotted {
                    sig.imports.push((
                        format!("{module}.{}", dotted_text(dotted, source)),
                        line_at(source, node.start_byte()),
                    ));
                }
            }
            sig.imports
                .push((module, line_at(source, node.start_byte())));
            true
        }
        "function_definition" | "class_definition" => {
            if let Some(name) = node.child_by_field_name("name") {
                sig.declared.insert(text(name, source).to_string());
            }
            false
        }
        "call" => {
            if let Some(function) = node.child_by_field_name("function") {
                if function.kind() == "identifier" {
                    sig.calls.push((
                        text(function, source).to_string(),
                        line_at(source, node.start_byte()),
                    ));
                }
            }
            false
        }
        "string" => {
            if node.byte_range().len() <= MAX_PYTHON_STRING {
                sig.strings.push((
                    python_string(text(node, source)),
                    line_at(source, node.start_byte()),
                ));
            }
            true
        }
        _ => false,
    }
}

/// The text of a Swift string literal without its quotes.
fn swift_string(raw: &str) -> String {
    raw.trim_matches(['"', '#']).to_string()
}

fn swift_node(node: Node<'_>, source: &[u8], sig: &mut Signals) -> bool {
    match node.kind() {
        "import_declaration" => {
            let mut cursor = node.walk();
            let module = node
                .children(&mut cursor)
                .find(|c| c.kind() == "identifier");
            if let Some(module) = module {
                sig.imports.push((
                    dotted_text(module, source),
                    line_at(source, node.start_byte()),
                ));
            }
            true
        }
        "type_identifier" => {
            sig.types.push((
                text(node, source).to_string(),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "navigation_expression" => {
            if let Some(target) = node.child_by_field_name("target") {
                if target.kind() == "simple_identifier" {
                    sig.types.push((
                        text(target, source).to_string(),
                        line_at(source, node.start_byte()),
                    ));
                }
            }
            false
        }
        "call_expression" => {
            if let Some(callee) = node.named_child(0) {
                if callee.kind() == "simple_identifier" {
                    sig.types.push((
                        text(callee, source).to_string(),
                        line_at(source, node.start_byte()),
                    ));
                }
            }
            false
        }
        "line_string_literal" | "raw_string_literal" => {
            if node.byte_range().len() <= MAX_PYTHON_STRING {
                sig.strings.push((
                    swift_string(text(node, source)),
                    line_at(source, node.start_byte()),
                ));
            }
            true
        }
        _ => false,
    }
}

fn js_node(node: Node<'_>, source: &[u8], sig: &mut Signals) -> bool {
    match node.kind() {
        "import_statement" | "export_statement" => {
            if let Some(from) = node.child_by_field_name("source") {
                let module = unquote(text(from, source));
                if node.kind() == "import_statement"
                    && !has_type_keyword(node)
                    && !is_fetch_module(&module)
                    && js_binds_fetch(node, source)
                {
                    sig.declared.insert("fetch".into());
                }
                sig.imports
                    .push((module, line_at(source, node.start_byte())));
            }
            false
        }
        "variable_declarator" => {
            if node
                .child_by_field_name("name")
                .is_some_and(|name| js_binds_fetch(name, source))
                && !node
                    .child_by_field_name("value")
                    .is_some_and(|value| js_requires_fetch(value, source))
            {
                sig.declared.insert("fetch".into());
            }
            false
        }
        "function_declaration" | "generator_function_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                sig.declared.insert(text(name, source).to_string());
            }
            false
        }
        "call_expression" => {
            if let Some(function) = node.child_by_field_name("function") {
                match function.kind() {
                    "import" => {
                        if let Some(module) = js_literal_argument(node, source) {
                            sig.imports
                                .push((module, line_at(source, node.start_byte())));
                        }
                    }
                    "identifier" => {
                        let name = text(function, source);
                        if name == "require" {
                            if let Some(module) = js_required_module(node, source) {
                                sig.imports
                                    .push((module, line_at(source, node.start_byte())));
                            }
                        } else {
                            sig.calls
                                .push((name.to_string(), line_at(source, node.start_byte())));
                        }
                    }
                    "member_expression" => {
                        let object = function.child_by_field_name("object");
                        let property = function.child_by_field_name("property");
                        if let (Some(object), Some(property)) = (object, property) {
                            if object.kind() == "identifier" {
                                let object = text(object, source).to_string();
                                sig.members.push((
                                    object.clone(),
                                    text(property, source).to_string(),
                                    line_at(source, node.start_byte()),
                                ));
                                sig.types.push((object, line_at(source, node.start_byte())));
                            }
                        }
                    }
                    _ => {}
                }
            }
            false
        }
        "new_expression" => {
            if let Some(constructor) = node.child_by_field_name("constructor") {
                sig.types.push((
                    simple_type(text(constructor, source)),
                    line_at(source, node.start_byte()),
                ));
            }
            false
        }
        "string" | "template_string" => {
            sig.strings.push((
                unquote(text(node, source)),
                line_at(source, node.start_byte()),
            ));
            true
        }
        _ => false,
    }
}

/// Only visit names introduced by a binding. A destructured property name,
/// a default expression and the original name of an aliased import do not bind.
fn js_binds_fetch(root: Node<'_>, source: &[u8]) -> bool {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "identifier" | "shorthand_property_identifier_pattern" => {
                if text(node, source) == "fetch" {
                    return true;
                }
            }
            "pair_pattern" | "assignment_pattern" | "object_assignment_pattern" => {
                let field = if node.kind() == "pair_pattern" {
                    "value"
                } else {
                    "left"
                };
                if let Some(name) = node.child_by_field_name(field) {
                    stack.push(name);
                }
            }
            "import_specifier" => {
                if !has_type_keyword(node) {
                    if let Some(name) = node
                        .child_by_field_name("alias")
                        .or_else(|| node.child_by_field_name("name"))
                    {
                        stack.push(name);
                    }
                }
            }
            "array_pattern" | "object_pattern" | "rest_pattern" | "import_statement"
            | "import_clause" | "named_imports" | "namespace_import" => {
                let mut cursor = node.walk();
                let children: Vec<Node<'_>> = node.named_children(&mut cursor).collect();
                stack.extend(children.into_iter().rev());
            }
            _ => {}
        }
    }
    false
}

fn has_type_keyword(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let found = node
        .children(&mut cursor)
        .any(|child| child.kind() == "type");
    found
}

fn is_fetch_module(module: &str) -> bool {
    name_hits(Lang::Js, module).contains(&Hit::Http(HttpClientKind::Fetch))
}

fn js_requires_fetch(value: Node<'_>, source: &[u8]) -> bool {
    let required = if value.kind() == "member_expression"
        && value
            .child_by_field_name("property")
            .is_some_and(|property| matches!(text(property, source), "fetch" | "default"))
    {
        value.child_by_field_name("object")
    } else {
        Some(value)
    };
    required
        .and_then(|call| js_required_module(call, source))
        .is_some_and(|module| is_fetch_module(&module))
}

fn js_required_module(call: Node<'_>, source: &[u8]) -> Option<String> {
    let function = call.child_by_field_name("function")?;
    if call.kind() != "call_expression" || text(function, source) != "require" {
        return None;
    }
    js_literal_argument(call, source)
}

/// The module name of `require("x")` or `import("x")`.
fn js_literal_argument(call: Node<'_>, source: &[u8]) -> Option<String> {
    let arg = first_argument(call)?;
    matches!(arg.kind(), "string" | "template_string").then(|| unquote(text(arg, source)))
}

fn first_argument(call: Node<'_>) -> Option<Node<'_>> {
    let arguments = call.child_by_field_name("arguments")?;
    let mut cursor = arguments.walk();
    let first = arguments.children(&mut cursor).find(Node::is_named);
    first
}

fn php_node(node: Node<'_>, source: &[u8], sig: &mut Signals) -> bool {
    match node.kind() {
        "namespace_use_declaration" => {
            for root in use_roots(text(node, source)) {
                sig.imports.push((root, line_at(source, node.start_byte())));
            }
            true
        }
        "function_definition" => {
            if let Some(name) = node.child_by_field_name("name") {
                sig.declared.insert(text(name, source).to_ascii_lowercase());
            }
            false
        }
        "function_call_expression" => {
            if let Some(function) = node.child_by_field_name("function") {
                if matches!(function.kind(), "name" | "qualified_name") {
                    let name = text(function, source);
                    let name = name.strip_prefix('\\').unwrap_or(name);
                    if !name.contains('\\') {
                        sig.calls.push((
                            name.to_ascii_lowercase(),
                            line_at(source, node.start_byte()),
                        ));
                    }
                }
            }
            false
        }
        "object_creation_expression" => {
            let mut cursor = node.walk();
            let name = node
                .children(&mut cursor)
                .find(|c| matches!(c.kind(), "name" | "qualified_name"));
            if let Some(name) = name {
                let simple = simple_type(text(name, source));
                if simple == "PDO" {
                    if !first_argument_is_string(node) {
                        sig.direct.push((
                            Hit::Db(DatabaseKind::Other),
                            line_at(source, node.start_byte()),
                        ));
                    }
                } else {
                    sig.types.push((simple, line_at(source, node.start_byte())));
                }
            }
            false
        }
        "scoped_call_expression" => {
            if let Some(scope) = node.child_by_field_name("scope") {
                if scope.kind() == "name" {
                    sig.types.push((
                        text(scope, source).to_string(),
                        line_at(source, node.start_byte()),
                    ));
                }
            }
            false
        }
        "member_call_expression" => {
            let object = node.child_by_field_name("object");
            let name = node.child_by_field_name("name");
            if let (Some(object), Some(name)) = (object, name) {
                if text(object, source) == "$schedule"
                    && matches!(text(name, source), "command" | "call" | "job" | "exec")
                {
                    sig.direct.push((
                        Hit::Sched(ScheduleKind::LaravelSchedule),
                        line_at(source, node.start_byte()),
                    ));
                }
            }
            false
        }
        "string" | "encapsed_string" => {
            sig.strings.push((
                unquote(text(node, source)),
                line_at(source, node.start_byte()),
            ));
            true
        }
        "array_element_initializer" => {
            php_config_pair(node, source, sig);
            false
        }
        _ => false,
    }
}

/// `'driver' => 'mysql'` and `'default' => env('X', 'sqs')`: the strings of
/// the value, when the key is one of [`PHP_DRIVER_KEYS`].
fn php_config_pair(node: Node<'_>, source: &[u8], sig: &mut Signals) {
    let mut cursor = node.walk();
    let parts: Vec<Node<'_>> = node.children(&mut cursor).filter(Node::is_named).collect();
    let [key, value] = parts.as_slice() else {
        return;
    };
    if !matches!(key.kind(), "string" | "encapsed_string") {
        return;
    }
    let key = unquote(text(*key, source)).to_ascii_lowercase();
    if PHP_DRIVER_KEYS.contains(&key.as_str()) {
        collect_strings(*value, source, &mut sig.driver_values);
    }
}

fn collect_strings(root: Node<'_>, source: &[u8], out: &mut Vec<(String, u64)>) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if matches!(node.kind(), "string" | "encapsed_string") {
            out.push((
                unquote(text(node, source)),
                line_at(source, node.start_byte()),
            ));
            continue;
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

fn first_argument_is_string(creation: Node<'_>) -> bool {
    let mut cursor = creation.walk();
    let arguments = creation
        .children(&mut cursor)
        .find(|c| c.kind() == "arguments");
    let Some(arguments) = arguments else {
        return false;
    };
    let mut args = arguments.walk();
    let first = arguments.children(&mut args).find(Node::is_named);
    let Some(first) = first else {
        return false;
    };
    let mut inner = first.walk();
    let value = if first.kind() == "argument" {
        first.children(&mut inner).find(Node::is_named)
    } else {
        Some(first)
    };
    value.is_some_and(|v| matches!(v.kind(), "string" | "encapsed_string"))
}

/// The namespaces a PHP `use` declaration imports, without aliases:
/// `use A\B, C\D as E;` gives `A\B` and `C\D`; `use A\{B, C};` gives `A`.
fn use_roots(declaration: &str) -> Vec<String> {
    let body = declaration
        .trim()
        .trim_start_matches("use")
        .trim()
        .trim_end_matches(';');
    let body = body
        .strip_prefix("function ")
        .or_else(|| body.strip_prefix("const "))
        .unwrap_or(body);
    if let Some((prefix, _)) = body.split_once('{') {
        return vec![prefix.trim().trim_end_matches('\\').to_string()];
    }
    body.split(',')
        .filter_map(|part| part.split_whitespace().next())
        .map(|name| name.trim_start_matches('\\').to_string())
        .collect()
}

/// The one place raw signals become hits.
fn decide(lang: Lang, sig: &Signals, seen: &mut Seen) {
    for (import, line) in &sig.imports {
        seen.line = *line;
        for hit in name_hits(lang, import) {
            seen.import_of(hit);
        }
    }
    for (ty, line) in &sig.types {
        if let Some(hit) = type_hits(lang, ty) {
            seen.line = *line;
            seen.use_of(hit);
        }
    }
    for (call, line) in &sig.calls {
        if sig.declared.contains(call) {
            continue;
        }
        if let Some(hit) = function_hits(lang, call) {
            seen.line = *line;
            seen.use_of(hit);
        }
    }
    for (object, method, line) in &sig.members {
        if let Some(hit) = member_hit(lang, object, method) {
            seen.line = *line;
            seen.use_of(hit);
        }
    }
    for (string, line) in &sig.strings {
        if !names_a_server(string) {
            continue;
        }
        for hit in value_hits(string) {
            seen.line = *line;
            seen.use_of(hit);
        }
    }
    for (value, line) in &sig.driver_values {
        if let Some(hit) = driver_hit(value) {
            seen.line = *line;
            seen.use_of(hit);
        }
    }
    for (hit, line) in &sig.direct {
        seen.line = *line;
        seen.use_of(*hit);
    }
}
