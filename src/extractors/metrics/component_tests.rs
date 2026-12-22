//! Unit tests for framework script extraction and component metrics.

use tokei::LanguageType;

use super::{MetricsExtractor, Parsed};
use crate::extract::{Extractor, FileInput};
use crate::extractors::component::{self, ComponentKind, RegionKind, ScriptLanguage};
use crate::report::LanguageKey;

fn blocks(kind: ComponentKind, source: &str) -> Vec<(ScriptLanguage, &str)> {
    component::scripts(kind, source)
        .into_iter()
        .map(|block| {
            let text = source
                .get(block.range.start_byte..block.range.end_byte)
                .expect("range is on char boundaries");
            (block.language, text)
        })
        .collect()
}

fn extract(path: &str, source: &str) -> Parsed {
    let file = FileInput::for_test(path, source);
    MetricsExtractor.extract(&file).expect("component parses")
}

fn function_names(parsed: &Parsed) -> Vec<&str> {
    parsed
        .functions
        .iter()
        .map(|(_, function)| function.name.as_str())
        .collect()
}

fn type_names(parsed: &Parsed) -> Vec<&str> {
    parsed
        .types
        .iter()
        .map(|(_, type_)| type_.name.as_str())
        .collect()
}

#[test]
fn vue_extracts_only_top_level_supported_script_blocks() {
    let source = r#"<template>
  <script>function templateFake() {}</script>
  <div>{{ "<script>function expressionFake() {}</script>" }}</div>
</template>

<!-- <script>function commentFake() {}</script> -->
<script>
  function setup() {
    if (ready) return 1;
  }
</script>

<script setup lang="ts">
const handler = (value: number): number => value > 0 ? value : 0;
</script>

<script lang="coffee">square = (x) -> x * x</script>
<script src="./external.js"></script>
<script type="application/json">{"code":"function dataFake() {}"}</script>
<style scoped>
  .x::before { content: "<script>function styleFake() {}</script>"; }
</style>
"#;
    let found = blocks(ComponentKind::Vue, source);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].0, ScriptLanguage::JavaScript);
    assert!(found[0].1.contains("function setup()"));
    assert_eq!(found[1].0, ScriptLanguage::TypeScript);
    assert!(found[1].1.contains("const handler"));
    assert!(component::has_script(ComponentKind::Vue, source));
}

#[test]
fn svelte_extracts_module_and_instance_scripts_and_ignores_markup() {
    let source = r#"<script context="module" lang="ts">
export function load() {
  return { props: {} };
}
</script>

<div title="<script>function attributeFake() {}</script>">
  {condition ? "<script>function expressionFake() {}</script>" : ""}
  <script>function nestedFake() {}</script>
</div>

<script>
export let count = 0;
function bump() {
  count += 1;
}
</script>

<style>
  p::before { content: "<script>function styleFake() {}</script>"; }
</style>
"#;
    let found = blocks(ComponentKind::Svelte, source);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].0, ScriptLanguage::TypeScript);
    assert!(found[0].1.contains("export function load()"));
    assert_eq!(found[1].0, ScriptLanguage::JavaScript);
    assert!(found[1].1.contains("function bump()"));
}

#[test]
fn html_extracts_executable_inline_scripts_and_ignores_inert_data() {
    let source = r#"<!doctype html>
<html>
<head>
  <script>function boot() { if (ready) start(); }</script>
  <script src="/app.js"></script>
  <script type="application/json">{"x":"function dataFake(){}"}</script>
  <script type="text/typescript">const typed = (value: number) => value + 1;</script>
</head>
<body>
  <!-- <script>function commentFake() {}</script> -->
  <template>
    <template><script>function nestedTemplateFake() {}</script></template>
    <script>function templateFake() {}</script>
  </template>
  <textarea><script>function textareaFake() {}</script></textarea>
  <script type="module">function main() { return 1; }</script>
  <script type="importmap">{"imports":{}}</script>
  <script type="text/template">function templateScriptFake() {}</script>
  <script type="text/babel">function babelFake() {}</script>
  <script type="text/javascript">function classic() { return 1; }</script>
</body>
</html>
"#;
    let found = blocks(ComponentKind::Html, source);
    assert_eq!(found.len(), 4);
    assert_eq!(found[0].0, ScriptLanguage::JavaScript);
    assert!(found[0].1.contains("function boot()"));
    assert_eq!(found[1].0, ScriptLanguage::TypeScript);
    assert!(found[1].1.contains("const typed"));
    assert_eq!(found[2].0, ScriptLanguage::JavaScript);
    assert!(found[2].1.contains("function main()"));
    assert_eq!(found[3].0, ScriptLanguage::JavaScript);
    assert!(found[3].1.contains("function classic()"));
}

#[test]
fn script_attribute_parsing_handles_quotes_case_and_source_files() {
    let source = r#"<SCRIPT LANG="TS" data-note="a > b">
function upper(): number { return 1; }
</SCRIPT>
<script src="one.js" />
<script setup lang='tsx' data-expression="<script>">
const Widget = () => <div />;
</script>
<script lang="jsx">const Card = () => <section />;</script>
<script language="javascript">function legacy() { return 1; }</script>
<script language="vbscript">MsgBox "not javascript"</script>
<script type="text/javascript; charset=utf-8">function mime() { return 1; }</script>
"#;
    let found = blocks(ComponentKind::Vue, source);
    assert_eq!(found.len(), 5);
    assert_eq!(found[0].0, ScriptLanguage::TypeScript);
    assert!(found[0].1.contains("function upper()"));
    assert_eq!(found[1].0, ScriptLanguage::Tsx);
    assert!(found[1].1.contains("const Widget"));
    assert_eq!(found[2].0, ScriptLanguage::JavaScript);
    assert!(found[2].1.contains("const Card"));
    assert_eq!(found[3].0, ScriptLanguage::JavaScript);
    assert!(found[3].1.contains("function legacy()"));
    assert_eq!(found[4].0, ScriptLanguage::JavaScript);
    assert!(found[4].1.contains("function mime()"));
}

#[test]
fn unclosed_script_and_unmatched_braces_do_not_parse_markup() {
    let unclosed = "<template><p>hi</p></template>\n<script>function open() { return 1; }\n";
    assert!(blocks(ComponentKind::Vue, unclosed).is_empty());
    assert!(!component::has_script(ComponentKind::Vue, unclosed));

    let unmatched_brace = r#"<p>{ "unclosed string</p>
<script>function real() { return 1; }</script>"#;
    let found = blocks(ComponentKind::Svelte, unmatched_brace);
    assert_eq!(found.len(), 1);
    assert!(found[0].1.contains("function real()"));
}

#[test]
fn script_ranges_preserve_original_bytes_lines_and_utf8() {
    let source = "<template>日本語</template>\n<script>\nfunction greet() {\n  return 'こんにちは';\n}\n</script>\n";
    let blocks = component::scripts(ComponentKind::Vue, source);
    assert_eq!(blocks.len(), 1);
    let block = blocks[0];
    assert_eq!(block.range.start_point.row, 1);
    assert_eq!(block.range.start_point.column, 8);
    assert_eq!(block.range.end_point.row, 5);
    assert_eq!(block.range.end_point.column, 0);
    assert_eq!(
        &source[block.range.start_byte..block.range.end_byte],
        "\nfunction greet() {\n  return 'こんにちは';\n}\n"
    );
}

#[test]
fn vue_metrics_parse_typescript_and_javascript_in_original_coordinates() {
    let source = r#"<template>
  <div v-if="visible">日本語</div>
</template>

<script setup lang="ts">
function decide(value: number): number {
  if (value > 10) {
    return value;
  }
  return 0;
}
const fail = (text: string) => {
  if (text) return 1;
  return 0;
};
</script>
"#;
    let parsed = extract("Widget.vue", source);
    assert_eq!(parsed.language, LanguageKey::from(LanguageType::Vue));
    assert!(!parsed.syntax_errors);
    assert_eq!(function_names(&parsed), ["decide", "fail"]);

    let decide = &parsed.functions[0].1;
    assert_eq!(decide.length_lines, 6);
    assert_eq!(
        (
            decide.parameters,
            decide.cyclomatic,
            decide.cognitive,
            decide.max_nesting
        ),
        (1, 2, 1, 1)
    );
    assert_eq!(
        &source[decide.span.0..decide.span.1],
        "function decide(value: number): number {\n  if (value > 10) {\n    return value;\n  }\n  return 0;\n}"
    );

    let fail = &parsed.functions[1].1;
    assert_eq!(fail.length_lines, 4);
    assert_eq!(
        &source[fail.span.0..fail.span.1],
        "(text: string) => {\n  if (text) return 1;\n  return 0;\n}"
    );
}

#[test]
fn component_metrics_ignore_template_data_and_unsupported_scripts() {
    let source = r#"<template>
  <script>function templateFake() {}</script>
  <div>{{ "<script>function expressionFake() {}</script>" }}</div>
</template>
<script setup lang="ts">
function real(): number {
  return 1;
}
</script>
<script type="application/json">{"code":"function dataFake() {}"}</script>
<script lang="coffee">square = (x) -> x * x</script>
"#;
    let parsed = extract("Widget.vue", source);
    assert_eq!(function_names(&parsed), ["real"]);
    assert!(!parsed.syntax_errors);
}

#[test]
fn duplicate_names_across_component_blocks_get_unique_suffixes() {
    let source = r#"<script>
function helper() {}
class Box {}
</script>
<script lang="ts">
function helper(): number { return 1; }
class Box { value: number = 1; }
</script>
"#;
    let parsed = extract("Widget.vue", source);
    assert_eq!(function_names(&parsed), ["helper", "helper#2"]);
    assert_eq!(type_names(&parsed), ["Box", "Box#2"]);
    assert!(!parsed.syntax_errors);

    let anonymous = extract(
        "Callbacks.vue",
        "<script>describe('a', () => {}); describe('b', () => {});</script>\n<script lang=\"ts\">describe('c', () => {}); describe('d', () => {});</script>\n",
    );
    assert_eq!(
        function_names(&anonymous),
        [
            "<anonymous>",
            "<anonymous>#2",
            "<anonymous>#3",
            "<anonymous>#4"
        ]
    );
}

#[test]
fn svelte_and_html_metrics_use_their_primary_language_keys() {
    let svelte = extract(
        "Counter.svelte",
        "<script context=\"module\" lang=\"ts\">\nexport function load() { return {}; }\n</script>\n<p>{count}</p>\n<script>\nfunction bump() {\n  count += 1;\n}\n</script>\n",
    );
    assert_eq!(svelte.language, LanguageKey::from(LanguageType::Svelte));
    assert_eq!(function_names(&svelte), ["load", "bump"]);

    let html = extract(
        "index.html",
        "<script>function boot() {}</script>\n<template><script>function fake() {}</script></template>\n<script type=\"text/typescript\">const typed = (x: number) => x + 1;</script>\n",
    );
    assert_eq!(html.language, LanguageKey::from(LanguageType::Html));
    assert_eq!(function_names(&html), ["boot", "typed"]);
}

#[test]
fn files_without_supported_scripts_are_not_wanted() {
    for (path, source) in [
        (
            "TemplateOnly.vue",
            "<template><div>hello</div></template><style>div {}</style>",
        ),
        (
            "External.vue",
            "<script src=\"./app.js\"></script><script lang=\"coffee\">x = 1</script>",
        ),
        (
            "Counter.svelte",
            "<p>{count}</p><script lang=\"coffee\">x = 1</script>",
        ),
        (
            "page.html",
            "<script src=\"app.js\"></script><script type=\"application/json\">{}</script><template><script>function fake() {}</script></template>",
        ),
    ] {
        let file = FileInput::for_test(path, source);
        assert!(
            !MetricsExtractor.wants(&file),
            "{path} should not be parsed for metrics"
        );
    }
}

#[test]
fn malformed_script_reports_syntax_errors_without_mixing_markup() {
    let source = "<template><p>not javascript</p></template>\n<script>\nfunction broken( {\n  return 1;\n}\n</script>\n";
    let parsed = extract("Broken.vue", source);
    assert!(parsed.syntax_errors);
    assert!(MetricsExtractor.has_syntax_errors(&parsed));
    assert!(
        parsed
            .functions
            .iter()
            .all(|(_, function)| function.name != "broken"),
        "the invalid declaration is not silently measured as a valid function"
    );
}

#[test]
fn an_astro_file_gives_frontmatter_scripts_and_expressions() {
    let source = "---\nimport Card from './Card.astro';\nconst items: string[] = [];\n---\n\
        <style>a { color: red }</style>\n<p title=\"{no}\">Don't {items.length} http://a</p>\n\
        <ul class={items.map((i) => i > 'a')}>{items.map((i) => <li>{i}</li>)}</ul>\n\
        <Card {...items} style={{ a: 1 }} />{/* note */}\n\
        <script>const a: number = 1;</script>\n<script is:inline>var b;</script>\n\
        <script type=\"application/ld+json\">{\"a\": 1}</script>\n";
    use {RegionKind::*, ScriptLanguage::*};
    let found: Vec<_> = component::scripts(ComponentKind::Astro, source)
        .into_iter()
        .map(|b| {
            (
                b.kind,
                b.language,
                source[b.range.start_byte..b.range.end_byte].trim(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                Frontmatter,
                TypeScript,
                "import Card from './Card.astro';\nconst items: string[] = [];"
            ),
            (Expression, Tsx, "items.length"),
            (Expression, Tsx, "items.map((i) => i > 'a')"),
            (Expression, Tsx, "items.map((i) => <li>{i}</li>)"),
            (Script, TypeScript, "const a: number = 1;"),
            (Script, JavaScript, "var b;"),
        ]
    );
}

#[test]
fn an_astro_file_without_frontmatter_or_with_an_open_one_has_no_frontmatter() {
    assert!(component::scripts(ComponentKind::Astro, "<h1>a</h1>\n---\nb\n---\n").is_empty());
    assert!(component::scripts(ComponentKind::Astro, "---\nconst a = 1;\n").is_empty());
}

#[test]
fn an_expression_the_grammar_rejects_is_counted_and_not_an_error() {
    let source = "---\nconst a = 1;\n---\n{a && <!-- note --> <p>x</p>}\n{a}\n";
    let file = FileInput::for_test("a.astro", source);
    let scripts = component::scripts_of(&file).expect("parses");
    assert_eq!(scripts.unread_expressions, 1);
    assert_eq!(scripts.trees.len(), 2);
    assert!(!scripts.syntax_errors);
}

#[test]
fn many_open_braces_in_an_astro_file_scan_in_linear_time() {
    let source = "{ a ".repeat(200_000);
    let started = std::time::Instant::now();
    component::scripts(ComponentKind::Astro, &source);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn a_name_inside_an_attribute_expression_is_not_an_attribute() {
    let source = "<script define:vars={{ src, lang }}>var a = src;</script>\n";
    assert_eq!(
        blocks(ComponentKind::Astro, source),
        [(ScriptLanguage::JavaScript, "var a = src;")]
    );
}

#[test]
fn an_arrow_in_a_svelte_attribute_does_not_end_the_tag() {
    let source = "<button on:click={() => go('</b>')}>x</button>\n<script>const a = 1;</script>\n";
    assert_eq!(
        blocks(ComponentKind::Svelte, source),
        [(ScriptLanguage::JavaScript, "const a = 1;")]
    );
}
