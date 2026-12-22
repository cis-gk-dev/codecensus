//! The JavaScript and TypeScript inside component files: Vue SFCs, Svelte and
//! Astro components and HTML documents. The one place that finds it, for every
//! extractor that reads the JavaScript family.
//!
//! The scanner is a small, linear markup reader, not an HTML parser. It skips
//! comments and raw-text elements and records code regions only. Each region
//! is a byte range in the original text, with its original start and end
//! points, so the ECMAScript grammars parse the range with tree-sitter's
//! included ranges: no text is copied, trimmed or rewritten, and every node
//! keeps its line and offset in the source file.
//!
//! What is a region:
//!
//! - Vue and Svelte: a top-level `<script>`.
//! - HTML: a `<script>` outside a `<template>` (one inside is inert).
//! - Astro: the frontmatter between the leading `---` lines, every `<script>`,
//!   and every `{...}` expression in the markup and its attributes. Astro
//!   compiles the frontmatter and a script as TypeScript; a script with
//!   `is:inline` or `define:vars` is sent as written, so it is JavaScript. An
//!   expression is read with the TSX grammar.
//!
//! What is not read: external scripts (`src`), data blocks
//! (`application/json`, import maps, templates and unknown MIME types),
//! unsupported `lang` values, the template expressions and directives of Vue
//! and Svelte, and an Astro expression that is only a comment, a spread or an
//! object literal, or that the TSX grammar rejects (HTML comments and unclosed
//! tags are legal there and not in TSX). `inventory.components` counts what is
//! left out. `<noscript>` and other raw-text elements are not searched.

use tokei::LanguageType;
use tree_sitter::{Point, Range, Tree};

use super::parse::{parse_ranges, syntax_tree, ParseSession};
use crate::extract::{Failure, FileInput};
use crate::report::SourceLanguage;

/// The markup formats whose script blocks we read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ComponentKind {
    Vue,
    Svelte,
    Astro,
    Html,
}

impl ComponentKind {
    pub(super) fn of(language: LanguageType) -> Option<Self> {
        match language {
            LanguageType::Vue => Some(Self::Vue),
            LanguageType::Svelte => Some(Self::Svelte),
            LanguageType::Astro => Some(Self::Astro),
            LanguageType::Html => Some(Self::Html),
            _ => None,
        }
    }

    /// Whether `{` in the markup opens an expression that can hold a `<` or a
    /// `>` of its own.
    fn has_expressions(self) -> bool {
        matches!(self, Self::Svelte | Self::Astro)
    }
}

/// The ECMAScript grammar a file or a region is read with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScriptLanguage {
    JavaScript,
    TypeScript,
    Tsx,
}

impl ScriptLanguage {
    pub(super) fn grammar(self) -> tree_sitter::Language {
        match self {
            Self::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
        }
    }

    pub(super) fn source_language(self) -> SourceLanguage {
        match self {
            Self::JavaScript => SourceLanguage::Javascript,
            Self::TypeScript | Self::Tsx => SourceLanguage::Typescript,
        }
    }

    /// The language of a source file, by extension. `None` for a file that is
    /// not JavaScript or TypeScript source of its own.
    pub(super) fn of_file(file: &FileInput) -> Option<Self> {
        let any = |extensions: &[&str]| extensions.iter().any(|e| file.has_extension(e));
        if file.has_extension("tsx") {
            Some(Self::Tsx)
        } else if any(&["ts", "mts", "cts"]) {
            Some(Self::TypeScript)
        } else if any(&["js", "jsx", "mjs", "cjs"]) {
            Some(Self::JavaScript)
        } else {
            None
        }
    }
}

/// What a region of a component file is, which also says where it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RegionKind {
    /// Astro frontmatter, which runs on the server only.
    Frontmatter,
    /// A `<script>`, which runs in the page. A framework can render a Vue or
    /// Svelte component on the server as well; its script is still page code.
    Script,
    /// One `{...}` of Astro markup, run on the server to build the page.
    Expression,
}

/// One executable script body or expression in its source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScriptBlock {
    pub kind: RegionKind,
    pub language: ScriptLanguage,
    pub range: Range,
}

/// One region of a file, parsed.
pub(super) struct ScriptTree {
    pub kind: RegionKind,
    pub language: ScriptLanguage,
    pub tree: Tree,
}

/// The JavaScript-family code of one file.
pub(super) struct Scripts {
    /// In source order. One for a source file.
    pub trees: Vec<ScriptTree>,
    /// A script or a source file has error nodes. An expression with errors
    /// is left out instead.
    pub syntax_errors: bool,
    /// Expressions left out because the grammar rejects them.
    pub unread_expressions: u64,
}

/// True when the file is a component that holds code to read.
pub(super) fn holds_code(file: &FileInput) -> bool {
    match (file.language().and_then(ComponentKind::of), file.text()) {
        (Some(kind), Some(text)) => has_script(kind, text),
        _ => false,
    }
}

/// The language a component's code counts under: that of its first script,
/// else of its first expression.
pub(super) fn main_language(trees: &[ScriptTree]) -> Option<ScriptLanguage> {
    trees
        .iter()
        .find(|t| t.kind != RegionKind::Expression)
        .or_else(|| trees.first())
        .map(|t| t.language)
}

/// The JavaScript-family code of `file`: the whole of a source file, or the
/// regions of a component. A file that is neither has no trees.
pub(super) fn scripts_of(file: &FileInput) -> Result<Scripts, Failure> {
    if let Some(kind) = file.language().and_then(ComponentKind::of) {
        return component_scripts(file, kind);
    }
    let mut scripts = Scripts {
        trees: Vec::new(),
        syntax_errors: false,
        unread_expressions: 0,
    };
    if let Some(language) = ScriptLanguage::of_file(file) {
        let tree = syntax_tree(file, &language.grammar()).ok_or_else(Failure::parse)?;
        scripts.syntax_errors = tree.root_node().has_error();
        scripts.trees.push(ScriptTree {
            kind: RegionKind::Script,
            language,
            tree,
        });
    }
    Ok(scripts)
}

fn component_scripts(file: &FileInput, kind: ComponentKind) -> Result<Scripts, Failure> {
    let text = file.text().ok_or_else(Failure::internal)?;
    let blocks: Vec<ScriptBlock> = scripts(kind, text)
        .into_iter()
        .filter(|b| !text[b.range.start_byte..b.range.end_byte].trim().is_empty())
        .collect();
    let session = ParseSession::new();
    let only = blocks.len() == 1;
    let mut found = Scripts {
        trees: Vec::new(),
        syntax_errors: false,
        unread_expressions: 0,
    };
    for block in blocks {
        let grammar = block.language.grammar();
        // Most components have one script, so the file's own cache holds it.
        let tree = if only {
            file.syntax_tree(&grammar, |g, source| {
                parse_ranges(g, source, &[block.range])
            })
        } else {
            session.parse_range(&grammar, text, block.range)
        }
        .ok_or_else(Failure::parse)?;
        let errors = tree.root_node().has_error();
        if errors && block.kind == RegionKind::Expression {
            found.unread_expressions += 1;
            continue;
        }
        found.syntax_errors |= errors;
        found.trees.push(ScriptTree {
            kind: block.kind,
            language: block.language,
            tree,
        });
    }
    Ok(found)
}

/// True when `source` holds at least one supported script block.
pub(super) fn has_script(kind: ComponentKind, source: &str) -> bool {
    let mut found = false;
    scan(kind, source, |_| {
        found = true;
        true
    });
    found
}

/// All supported script blocks of `source`, in source order.
pub(super) fn scripts(kind: ComponentKind, source: &str) -> Vec<ScriptBlock> {
    let mut raw = Vec::new();
    scan(kind, source, |block| {
        raw.push(block);
        false
    });
    if raw.is_empty() {
        return Vec::new();
    }
    let lines = LineStarts::new(source.as_bytes());
    raw.into_iter()
        .map(|block| ScriptBlock {
            kind: block.kind,
            language: block.language,
            range: Range {
                start_byte: block.start_byte,
                end_byte: block.end_byte,
                start_point: lines.point(block.start_byte),
                end_point: lines.point(block.end_byte),
            },
        })
        .collect()
}

#[derive(Clone, Copy)]
struct RawBlock {
    kind: RegionKind,
    language: ScriptLanguage,
    start_byte: usize,
    end_byte: usize,
}

/// How many unbalanced `{` a file may have before expressions are no longer
/// looked for. Each one is searched for its end to the end of the file, so
/// without a bound a file of open braces would cost quadratic time.
const MAX_UNBALANCED: u32 = 32;

/// Skips `{...}` expressions until a file has shown too many unbalanced ones.
#[derive(Default)]
struct Braces {
    unbalanced: u32,
}

impl Braces {
    /// The byte after the `}` that closes the `{` at `open`.
    fn skip(&mut self, bytes: &[u8], open: usize) -> Option<usize> {
        if self.unbalanced >= MAX_UNBALANCED {
            return None;
        }
        let end = skip_expression(bytes, open);
        self.unbalanced += u32::from(end.is_none());
        end
    }
}

fn scan(kind: ComponentKind, source: &str, mut visit: impl FnMut(RawBlock) -> bool) {
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut depth = 0usize;
    let mut templates = 0usize;
    let mut braces = Braces::default();

    if kind == ComponentKind::Astro {
        if let Some((start, end, after)) = frontmatter(source) {
            let block = RawBlock {
                kind: RegionKind::Frontmatter,
                language: ScriptLanguage::TypeScript,
                start_byte: start,
                end_byte: end,
            };
            if visit(block) {
                return;
            }
            i = after;
        }
    }

    while i < bytes.len() {
        let byte = bytes[i];
        if byte == b'{' && kind != ComponentKind::Html {
            if let Some(end) = braces.skip(bytes, i) {
                if kind == ComponentKind::Astro {
                    if let Some(block) = expression(source, i, end) {
                        if visit(block) {
                            return;
                        }
                    }
                }
                i = end;
                continue;
            }
            i += 1;
            continue;
        }
        if byte != b'<' {
            i += 1;
            continue;
        }
        if starts_with_ci(bytes, i, b"<!--") {
            i = find_subslice(bytes, i + 4, b"-->").map_or(bytes.len(), |at| at + 3);
            continue;
        }
        if starts_with_ci(bytes, i, b"<![CDATA[") {
            i = find_subslice(bytes, i + 9, b"]]>").map_or(bytes.len(), |at| at + 3);
            continue;
        }
        let Some(&next) = bytes.get(i + 1) else {
            break;
        };
        if next == b'!' || next == b'?' {
            i = find_tag_end(bytes, i + 2, None).map_or(bytes.len(), |end| end + 1);
            continue;
        }
        if next == b'/' {
            let Some((name_start, name_end)) = tag_name(bytes, i + 2) else {
                i += 2;
                continue;
            };
            let tag_end = find_tag_end(bytes, name_end, None).map_or(bytes.len(), |end| end + 1);
            let name = &bytes[name_start..name_end];
            match kind {
                ComponentKind::Html => {
                    if eq_ci(name, b"template") {
                        templates = templates.saturating_sub(1);
                    }
                }
                ComponentKind::Astro => {}
                ComponentKind::Vue | ComponentKind::Svelte => depth = depth.saturating_sub(1),
            }
            i = tag_end;
            continue;
        }
        if !next.is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        let Some((name_start, name_end)) = tag_name(bytes, i + 1) else {
            i += 1;
            continue;
        };
        let expressions = kind.has_expressions().then_some(&mut braces);
        let Some(gt) = find_tag_end(bytes, name_end, expressions) else {
            break;
        };
        let name = &bytes[name_start..name_end];
        let attrs = parse_attrs(source, name_end, gt);
        let self_closing = attrs.self_closing;
        if kind == ComponentKind::Astro && !eq_ci(name, b"script") && !eq_ci(name, b"style") {
            for block in attribute_expressions(source, name_end, gt, &mut braces) {
                if visit(block) {
                    return;
                }
            }
        }
        if eq_ci(name, b"script") {
            if self_closing {
                i = gt + 1;
                continue;
            }
            let Some((close_start, after_close)) = closing_tag(bytes, gt + 1, b"script") else {
                // An unclosed script has no safe end: ignore the rest rather
                // than feed markup or another language into the JS grammar.
                break;
            };
            let active = match kind {
                ComponentKind::Html => templates == 0,
                ComponentKind::Astro => true,
                ComponentKind::Vue | ComponentKind::Svelte => depth == 0,
            };
            if active {
                if let Some(language) = classify(kind, &attrs) {
                    let block = RawBlock {
                        kind: RegionKind::Script,
                        language,
                        start_byte: gt + 1,
                        end_byte: close_start,
                    };
                    if visit(block) {
                        return;
                    }
                }
            }
            i = after_close;
            continue;
        }
        if is_raw_text(kind, name) {
            if self_closing {
                i = gt + 1;
                continue;
            }
            let Some((_, after_close)) = closing_tag(bytes, gt + 1, name) else {
                break;
            };
            i = after_close;
            continue;
        }
        match kind {
            ComponentKind::Html => {
                if eq_ci(name, b"template") && !self_closing {
                    templates += 1;
                }
            }
            ComponentKind::Astro => {}
            ComponentKind::Vue | ComponentKind::Svelte => {
                if !self_closing && !is_void(name) {
                    depth += 1;
                }
            }
        }
        i = gt + 1;
    }
}

/// The body of the leading `---` block as `(start, end, after)`: its bytes,
/// and where the markup starts.
fn frontmatter(source: &str) -> Option<(usize, usize, usize)> {
    let body = source.trim_start_matches('\u{feff}').trim_start();
    let start = source.len() - body.len() + 3;
    let rest = body.strip_prefix("---")?;
    let mut at = start;
    for line in rest.split_inclusive('\n') {
        if at > start && line.trim_start().starts_with("---") {
            let end = at + (line.len() - line.trim_start().len());
            return Some((start, end, end + 3));
        }
        at += line.len();
    }
    None
}

/// The code inside the braces at `open..end`. `None` when there is none to
/// read: a comment, a spread, or an object literal, which a grammar reads as
/// a block when it stands alone.
fn expression(source: &str, open: usize, end: usize) -> Option<RawBlock> {
    let inner = source.get(open + 1..end - 1)?;
    let mut code = inner.trim_start();
    while let Some(comment) = code.strip_prefix("/*") {
        code = comment
            .find("*/")
            .map_or("", |close| &comment[close + 2..])
            .trim_start();
    }
    if code.is_empty() || code.starts_with(['{', '.']) || code.starts_with("//") {
        return None;
    }
    Some(RawBlock {
        kind: RegionKind::Expression,
        language: ScriptLanguage::Tsx,
        start_byte: open + 1,
        end_byte: end - 1,
    })
}

/// The `{...}` attribute values between a tag's name and its `>`.
fn attribute_expressions(
    source: &str,
    from: usize,
    to: usize,
    braces: &mut Braces,
) -> Vec<RawBlock> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut quote = None;
    let mut i = from;
    while i < to {
        match (quote, bytes[i]) {
            (Some(q), byte) if byte == q => quote = None,
            (Some(_), _) => {}
            (None, byte @ (b'"' | b'\'' | b'`')) => quote = Some(byte),
            (None, b'{') => {
                if let Some(end) = braces.skip(bytes, i).filter(|end| *end <= to) {
                    found.extend(expression(source, i, end));
                    i = end;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    found
}

fn starts_with_ci(bytes: &[u8], at: usize, needle: &[u8]) -> bool {
    bytes
        .get(at..at + needle.len())
        .is_some_and(|candidate| candidate.eq_ignore_ascii_case(needle))
}

fn eq_ci(bytes: &[u8], lower: &[u8]) -> bool {
    bytes.eq_ignore_ascii_case(lower)
}

fn find_subslice(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| from + at)
}

fn tag_name(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let first = *bytes.get(start)?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    let mut end = start + 1;
    while let Some(&byte) = bytes.get(end) {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':' | b'.') {
            end += 1;
        } else {
            break;
        }
    }
    Some((start, end))
}

/// Index of the `>` that closes the tag starting at `from`, skipping quoted
/// attribute values and, with `expressions`, `{...}` ones (`{() => x}`).
fn find_tag_end(bytes: &[u8], from: usize, mut expressions: Option<&mut Braces>) -> Option<usize> {
    let mut quote = None;
    let mut i = from;
    while i < bytes.len() {
        let byte = bytes[i];
        if let Some(q) = quote {
            if byte == q {
                quote = None;
            }
        } else {
            match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'>' => return Some(i),
                b'{' => {
                    let end = expressions.as_mut().and_then(|b| b.skip(bytes, i));
                    if let Some(end) = end {
                        i = end;
                        continue;
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

#[derive(Default)]
struct Attrs<'a> {
    lang: Option<&'a str>,
    legacy_language: Option<&'a str>,
    media_type: Option<&'a str>,
    has_src: bool,
    /// `is:inline` or `define:vars`: Astro sends the script as written.
    inline: bool,
    self_closing: bool,
}

fn parse_attrs(source: &str, start: usize, end: usize) -> Attrs<'_> {
    let bytes = source.as_bytes();
    let mut attrs = Attrs {
        self_closing: trim_end(bytes, start, end).last() == Some(&b'/'),
        ..Attrs::default()
    };
    let mut i = start;
    let mut braces = Braces::default();
    while i < end {
        while i < end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end {
            break;
        }
        if bytes[i] == b'{' {
            // `{...}`, alone or as a value: nothing in it is an attribute.
            i = braces.skip(&bytes[..end], i).unwrap_or(i + 1);
            continue;
        }
        if matches!(bytes[i], b'/' | b'=' | b'>') {
            i += 1;
            continue;
        }
        let name_start = i;
        while i < end && !bytes[i].is_ascii_whitespace() && !matches!(bytes[i], b'=' | b'/' | b'>')
        {
            i += 1;
        }
        let name = &bytes[name_start..i];
        while i < end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let value = if bytes.get(i) == Some(&b'=') {
            i += 1;
            while i < end && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            match bytes.get(i).copied() {
                Some(quote @ (b'"' | b'\'')) => {
                    i += 1;
                    let value_start = i;
                    while i < end && bytes[i] != quote {
                        i += 1;
                    }
                    let value = source.get(value_start..i);
                    if i < end {
                        i += 1;
                    }
                    value
                }
                Some(b'{') => None,
                Some(_) => {
                    let value_start = i;
                    while i < end && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                        i += 1;
                    }
                    source.get(value_start..i)
                }
                None => None,
            }
        } else {
            None
        };
        if eq_ci(name, b"lang") {
            if attrs.lang.is_none() {
                attrs.lang = value;
            }
        } else if eq_ci(name, b"language") {
            if attrs.legacy_language.is_none() {
                attrs.legacy_language = value;
            }
        } else if eq_ci(name, b"type") {
            if attrs.media_type.is_none() {
                attrs.media_type = value;
            }
        } else if eq_ci(name, b"src") {
            attrs.has_src = true;
        } else if eq_ci(name, b"is:inline") || eq_ci(name, b"define:vars") {
            attrs.inline = true;
        }
    }
    attrs
}

fn trim_end(bytes: &[u8], start: usize, end: usize) -> &[u8] {
    let mut stop = end;
    while stop > start && bytes[stop - 1].is_ascii_whitespace() {
        stop -= 1;
    }
    &bytes[start..stop]
}

/// Finds `</name ...>` at or after `from`, with HTML's boundary after the tag
/// name. Returns the start of the closing tag and the byte after its `>`.
fn closing_tag(bytes: &[u8], from: usize, name: &[u8]) -> Option<(usize, usize)> {
    let mut i = from;
    while let Some(relative) = bytes.get(i..)?.iter().position(|&byte| byte == b'<') {
        let at = i + relative;
        if bytes.get(at + 1) == Some(&b'/') && starts_with_ci(bytes, at + 2, name) {
            let after_name = at + 2 + name.len();
            if bytes
                .get(after_name)
                .is_some_and(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
            {
                let end = bytes
                    .get(after_name..)
                    .and_then(|rest| rest.iter().position(|&byte| byte == b'>'))
                    .map_or(bytes.len(), |relative| after_name + relative + 1);
                return Some((at, end));
            }
        }
        i = at + 1;
    }
    None
}

fn is_raw_text(kind: ComponentKind, name: &[u8]) -> bool {
    if kind == ComponentKind::Astro {
        return eq_ci(name, b"style");
    }
    [
        b"style".as_slice(),
        b"textarea",
        b"title",
        b"xmp",
        b"iframe",
        b"noembed",
        b"noframes",
        b"plaintext",
        b"noscript",
    ]
    .iter()
    .any(|raw| eq_ci(name, raw))
}

fn is_void(name: &[u8]) -> bool {
    [
        b"area".as_slice(),
        b"base",
        b"br",
        b"col",
        b"embed",
        b"hr",
        b"img",
        b"input",
        b"link",
        b"meta",
        b"param",
        b"source",
        b"track",
        b"wbr",
    ]
    .iter()
    .any(|void| eq_ci(name, void))
}

fn classify(kind: ComponentKind, attrs: &Attrs<'_>) -> Option<ScriptLanguage> {
    if attrs.has_src {
        return None;
    }
    let declared_lang = attrs
        .lang
        .or(attrs.legacy_language)
        .map(str::trim)
        .filter(|lang| !lang.is_empty());
    let from_lang = match declared_lang {
        Some(lang) => Some(language_from_lang(lang)?),
        None => None,
    };
    let from_type = match attrs
        .media_type
        .map(str::trim)
        .filter(|media| !media.is_empty())
    {
        None => None,
        Some(raw) => {
            let media = raw.split(';').next().unwrap_or("").trim();
            if media.eq_ignore_ascii_case("module") {
                None
            } else {
                Some(language_from_mime(media)?)
            }
        }
    };
    match (from_lang, from_type) {
        (Some(language), _) => Some(language),
        (None, Some(language)) => Some(language),
        (None, None) if kind == ComponentKind::Astro && !attrs.inline => {
            Some(ScriptLanguage::TypeScript)
        }
        (None, None) => Some(ScriptLanguage::JavaScript),
    }
}

fn matches_any(value: &str, names: &[&str]) -> bool {
    names.iter().any(|name| value.eq_ignore_ascii_case(name))
}

fn language_from_lang(value: &str) -> Option<ScriptLanguage> {
    if matches_any(
        value,
        &["js", "javascript", "ecmascript", "mjs", "cjs", "jsx"],
    ) {
        Some(ScriptLanguage::JavaScript)
    } else if matches_any(value, &["ts", "typescript", "mts", "cts"]) {
        Some(ScriptLanguage::TypeScript)
    } else if value.eq_ignore_ascii_case("tsx") {
        Some(ScriptLanguage::Tsx)
    } else {
        None
    }
}

fn language_from_mime(value: &str) -> Option<ScriptLanguage> {
    if matches_any(
        value,
        &[
            "text/javascript",
            "application/javascript",
            "application/ecmascript",
            "text/ecmascript",
            "application/x-javascript",
            "text/x-javascript",
            "text/jscript",
            "text/livescript",
        ],
    ) {
        Some(ScriptLanguage::JavaScript)
    } else if matches_any(
        value,
        &[
            "text/typescript",
            "application/typescript",
            "text/x-typescript",
            "application/x-typescript",
        ],
    ) {
        Some(ScriptLanguage::TypeScript)
    } else {
        None
    }
}

/// Skips a balanced `{...}` expression. Returns `None` when no closing brace
/// is found, so an unmatched literal brace does not hide later markup.
fn skip_expression(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            // An apostrophe in the text of an element (`don't`), not a string.
            b'\''
                if bytes[i - 1].is_ascii_alphanumeric()
                    && bytes.get(i + 1).is_some_and(u8::is_ascii_alphabetic) =>
            {
                i += 1;
            }
            // `https://` in the text of an element, not a comment.
            b'/' if bytes[i - 1] == b':' => i += 2,
            quote @ (b'\'' | b'"' | b'`') => {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        break;
                    }
                    if quote != b'`' && bytes[i] == b'\n' {
                        break;
                    }
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// Where each line of a text starts.
pub(super) struct LineStarts(Vec<usize>);

impl LineStarts {
    pub(super) fn new(bytes: &[u8]) -> Self {
        let mut starts = vec![0];
        for (at, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' {
                starts.push(at + 1);
            }
        }
        Self(starts)
    }

    pub(super) fn point(&self, offset: usize) -> Point {
        let row = self
            .0
            .partition_point(|&start| start <= offset)
            .saturating_sub(1);
        let start = self.0.get(row).copied().unwrap_or(0);
        Point {
            row,
            column: offset.saturating_sub(start),
        }
    }
}
