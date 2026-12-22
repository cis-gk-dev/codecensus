//! Extract executable script regions from Vue SFCs, Svelte components and
//! HTML documents.
//!
//! The scanner is a small, linear markup reader, not an HTML parser. It skips
//! comments, raw-text elements and templates, and records only script bodies
//! whose language is JavaScript or TypeScript. Each block is a byte range in
//! the original text, with its original start and end points, so the existing
//! ECMAScript grammars can parse the range with tree-sitter's included ranges:
//! no text is copied, trimmed or rewritten, and positions stay in the source
//! file's coordinates.
//!
//! Scope limits: Vue and Svelte script blocks must be top-level; HTML scripts
//! inside a `<template>` are inert and ignored. External scripts (`src`),
//! data blocks (`application/json`, import maps, templates and unknown MIME
//! types) and unsupported `lang` values are ignored. `<noscript>` and other
//! raw-text elements are not parsed for scripts.

use tree_sitter::{Point, Range};

/// The markup formats whose script blocks we read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ComponentKind {
    Vue,
    Svelte,
    Html,
}

/// The ECMAScript grammar a script block uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScriptLanguage {
    JavaScript,
    TypeScript,
    Tsx,
}

/// One executable script body in its source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScriptBlock {
    pub language: ScriptLanguage,
    pub range: Range,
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
    language: ScriptLanguage,
    start_byte: usize,
    end_byte: usize,
}

fn scan(kind: ComponentKind, source: &str, mut visit: impl FnMut(RawBlock) -> bool) {
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut depth = 0usize;
    let mut templates = 0usize;
    let mut skip_markup_expressions = kind != ComponentKind::Html;

    while i < bytes.len() {
        let byte = bytes[i];
        if byte == b'{' && skip_markup_expressions {
            if let Some(end) = skip_expression(bytes, i) {
                i = end;
                continue;
            }
            // One malformed expression must not cause a rescan from every
            // later brace. Stop skipping expressions and scan tags normally.
            skip_markup_expressions = false;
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
            i = find_tag_end(bytes, i + 2).map_or(bytes.len(), |end| end + 1);
            continue;
        }
        if next == b'/' {
            let Some((name_start, name_end)) = tag_name(bytes, i + 2) else {
                i += 2;
                continue;
            };
            let tag_end = find_tag_end(bytes, name_end).map_or(bytes.len(), |end| end + 1);
            let name = &bytes[name_start..name_end];
            if kind == ComponentKind::Html {
                if eq_ci(name, b"template") {
                    templates = templates.saturating_sub(1);
                }
            } else {
                depth = depth.saturating_sub(1);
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
        let Some(gt) = find_tag_end(bytes, name_end) else {
            break;
        };
        let name = &bytes[name_start..name_end];
        let attrs = parse_attrs(source, name_end, gt);
        let self_closing = attrs.self_closing;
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
                ComponentKind::Vue | ComponentKind::Svelte => depth == 0,
            };
            if active {
                if let Some(language) = classify(&attrs) {
                    let block = RawBlock {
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
        if is_raw_text(name) {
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
        if kind == ComponentKind::Html {
            if eq_ci(name, b"template") && !self_closing {
                templates += 1;
            }
            i = gt + 1;
            continue;
        }
        if !self_closing && !is_void(name) {
            depth += 1;
        }
        i = gt + 1;
    }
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
/// attribute values.
fn find_tag_end(bytes: &[u8], from: usize) -> Option<usize> {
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
    self_closing: bool,
}

fn parse_attrs(source: &str, start: usize, end: usize) -> Attrs<'_> {
    let bytes = source.as_bytes();
    let mut attrs = Attrs {
        self_closing: trim_end(bytes, start, end).last() == Some(&b'/'),
        ..Attrs::default()
    };
    let mut i = start;
    while i < end {
        while i < end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end {
            break;
        }
        if matches!(bytes[i], b'/' | b'=') {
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

fn is_raw_text(name: &[u8]) -> bool {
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

fn classify(attrs: &Attrs<'_>) -> Option<ScriptLanguage> {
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

struct LineStarts(Vec<usize>);

impl LineStarts {
    fn new(bytes: &[u8]) -> Self {
        let mut starts = vec![0];
        for (at, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' {
                starts.push(at + 1);
            }
        }
        Self(starts)
    }

    fn point(&self, offset: usize) -> Point {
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
