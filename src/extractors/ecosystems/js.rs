//! JavaScript and TypeScript: React (components, hooks), state libraries,
//! jQuery and other legacy markers, module systems, `any`, and the build tool
//! a `package.json` or a config file names.
//!
//! Source is read with tree-sitter, so a name in a comment or a string is not a
//! hit. A module specifier is decided by one function, [`indicator_for_module`],
//! on its package name (`react-dom/client` is `react-dom`), never by prefix.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use tree_sitter::Node;

use super::ml;
use crate::extract::{Failure, FileInput};
use crate::extractors::component::{self, ScriptLanguage};
use crate::report::{JsCount, JsFacts, JsHook, JsIndicator, JsModule, MlFramework};

type Base = super::Found<JsIndicator, JsHook, JsModule, JsCount>;

/// What one file shows: the shared maps, and the React major version a
/// `package.json` declares.
pub(super) struct Found {
    pub(super) base: Base,
    pub(super) react_major: Option<u16>,
}

impl Found {
    pub(super) fn syntax_errors(&self) -> bool {
        self.base.syntax_errors
    }

    pub(super) fn take_ml(&mut self) -> BTreeMap<MlFramework, u64> {
        std::mem::take(&mut self.base.ml)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.base.is_empty() && self.react_major.is_none()
    }
}

pub(super) fn fold(found: Found, facts: &mut JsFacts) {
    if let Some(major) = found.react_major {
        *facts.react_majors.entry(major).or_default() += 1;
    }
    super::fold(
        found.base,
        &mut facts.source_files,
        &mut facts.indicators,
        &mut facts.hooks,
        &mut facts.modules,
        &mut facts.counts,
    );
}

pub(super) fn wants(file: &FileInput) -> bool {
    is_source(file)
        || component::holds_code(file)
        || file.has_name("package.json")
        || file.has_name(".parcelrc")
        || file.has_extension("html")
        || file.has_extension("htm")
}

fn is_source(file: &FileInput) -> bool {
    ScriptLanguage::of_file(file).is_some()
}

pub(super) fn read(file: &FileInput, text: &str) -> Result<Found, Failure> {
    let mut found = Found {
        base: Base::new(is_source(file)),
        react_major: None,
    };
    if let Some(language) = ScriptLanguage::of_file(file) {
        found.base.count(
            if language == ScriptLanguage::JavaScript {
                JsCount::JsFiles
            } else {
                JsCount::TsFiles
            },
            1,
        );
        if let Some(tool) = build_tool_for_file_name(&file.name_lowercase()) {
            found.base.present(tool);
        }
        read_source(file, text, &mut found.base)?;
    } else if file.has_name("package.json") {
        read_package(text, &mut found);
    } else if file.has_name(".parcelrc") {
        found.base.present(JsIndicator::Parcel);
    } else {
        if component::holds_code(file) {
            found.base.count(JsCount::ComponentFiles, 1);
            read_source(file, text, &mut found.base)?;
        }
        let scripts = jquery_scripts(text);
        if scripts > 0 {
            found.base.evidence(JsIndicator::Jquery, scripts);
        }
    }
    Ok(found)
}

/// The package a module specifier names: `react-dom/client` is `react-dom`,
/// `@tanstack/react-query/x` is `@tanstack/react-query`.
fn package_of(specifier: &str) -> &str {
    let mut parts = specifier.splitn(3, '/');
    let first = parts.next().unwrap_or("");
    if first.starts_with('@') {
        let end = first.len() + 1 + parts.next().map_or(0, str::len);
        &specifier[..end.min(specifier.len())]
    } else {
        first
    }
}

/// The one rule that turns an imported or required module into an indicator.
fn indicator_for_module(specifier: &str) -> Option<JsIndicator> {
    use JsIndicator as I;
    Some(match package_of(specifier) {
        "react" | "react-dom" => I::React,
        "redux" | "react-redux" => I::Redux,
        "@reduxjs/toolkit" => I::ReduxToolkit,
        "mobx" | "mobx-react" | "mobx-react-lite" => I::Mobx,
        "zustand" => I::Zustand,
        "recoil" => I::Recoil,
        "jotai" => I::Jotai,
        "react-query" | "@tanstack/react-query" => I::ReactQuery,
        "@apollo/client" | "apollo-client" | "react-apollo" | "@apollo/react-hooks" => I::Apollo,
        "jquery" => I::Jquery,
        "angular" => I::Angularjs,
        "backbone" => I::Backbone,
        "vue" => I::Vue,
        _ => return None,
    })
}

/// The one rule that turns a `package.json` dependency name into a build tool.
fn build_tool_for_dependency(name: &str) -> Option<JsIndicator> {
    use JsIndicator as I;
    Some(match name {
        "react-scripts" => I::Cra,
        "webpack" => I::Webpack,
        "vite" => I::Vite,
        "next" => I::Next,
        "parcel" | "parcel-bundler" => I::Parcel,
        "rollup" => I::Rollup,
        "gulp" => I::Gulp,
        "grunt" => I::Grunt,
        _ => return None,
    })
}

/// `vite.config.ts`, `webpack.config.prod.js`, `gulpfile.js`, `Gruntfile.js`:
/// the stem is the name or the name followed by a dot.
fn build_tool_for_file_name(name: &str) -> Option<JsIndicator> {
    use JsIndicator as I;
    let (stem, _) = name.rsplit_once('.')?;
    let is = |p: &str| stem == p || stem.strip_prefix(p).is_some_and(|r| r.starts_with('.'));
    [
        ("vite.config", I::Vite),
        ("webpack.config", I::Webpack),
        ("next.config", I::Next),
        ("rollup.config", I::Rollup),
        ("gulpfile", I::Gulp),
        ("gruntfile", I::Grunt),
    ]
    .into_iter()
    .find(|(p, _)| is(p))
    .map(|(_, tool)| tool)
}

/// What a file says about its own `$`. A page's `const $ = (s) =>
/// document.querySelector(s)`, a `$` imported from a shell library and a parsed
/// HTML document called `$` are not jQuery.
#[derive(Default)]
struct DollarNames {
    /// `$` is declared, imported or destructured from something that does not
    /// name jQuery.
    rebound: bool,
    /// `$` is a function parameter, as in jQuery's own plugin idiom
    /// `(function ($) { ... })(jQuery)`.
    parameter: bool,
    /// The file names `jQuery` or imports `jquery`.
    jquery: bool,
}

impl DollarNames {
    fn collect(&mut self, root: Node<'_>, source: &[u8]) {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            match node.kind() {
                "import_statement" => {
                    if import_source(node, source).map(package_of) == Some("jquery") {
                        self.jquery = true;
                        continue;
                    }
                }
                "identifier" | "property_identifier" if text(node, source) == "jQuery" => {
                    self.jquery = true;
                }
                "identifier" | "shorthand_property_identifier_pattern"
                    if text(node, source) == "$" =>
                {
                    self.binding(node, source);
                }
                _ => {}
            }
            let mut cursor = node.walk();
            stack.extend(node.children(&mut cursor));
        }
    }

    /// Reads what binds a `$`, when the node is a binding and not a use.
    fn binding(&mut self, node: Node<'_>, source: &[u8]) {
        let Some(parent) = node.parent() else {
            return;
        };
        let is_field = |name: &str| parent.child_by_field_name(name).is_some_and(|n| n == node);
        match parent.kind() {
            "variable_declarator" if is_field("name") => {
                let from_jquery = parent.child_by_field_name("value").is_some_and(|value| {
                    text(value, source).to_ascii_lowercase().contains("jquery")
                });
                self.rebound |= !from_jquery;
            }
            "function_declaration" => self.rebound |= is_field("name"),
            "import_clause"
            | "namespace_import"
            | "object_pattern"
            | "object_assignment_pattern" => self.rebound = true,
            "import_specifier" => {
                self.rebound |= is_field("alias") || parent.child_by_field_name("alias").is_none();
            }
            "pair_pattern" => self.rebound |= is_field("value"),
            "formal_parameters" | "required_parameter" => self.parameter = true,
            "arrow_function" => self.parameter |= is_field("parameter"),
            _ => {}
        }
    }

    /// True when a call of `name` is a call of jQuery.
    fn is_jquery(&self, name: &str) -> bool {
        name == "jQuery" || (name == "$" && !self.rebound && (self.jquery || !self.parameter))
    }
}

fn read_package(text: &str, found: &mut Found) {
    let Ok(Value::Object(package)) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let section = |key: &str| package.get(key).and_then(Value::as_object);
    let mut tools = BTreeSet::new();
    for key in ["dependencies", "devDependencies"] {
        for name in section(key).into_iter().flat_map(|d| d.keys()) {
            tools.extend(build_tool_for_dependency(name));
            found.base.ml(ml::npm(name));
        }
    }
    for tool in tools {
        found.base.present(tool);
    }
    found.react_major = ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .filter_map(|key| section(key)?.get("react")?.as_str())
        .find_map(major_of);
}

/// The leading major number of a version range (`^18.2.0`, `~17`, `>=16.8 <19`,
/// `v18`, `18.x`). A range that does not start with a number (`latest`, `*`,
/// `workspace:*`, a URL) has none.
fn major_of(range: &str) -> Option<u16> {
    let range = range.trim_start_matches(|c: char| "^~<>=v ".contains(c));
    let digits: String = range.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 3 {
        return None;
    }
    digits.parse().ok()
}

/// `<script src="...jquery...">` in an HTML file, outside comments. The file
/// name of the source is `jquery`, `jquery.*` or `jquery-*`.
fn jquery_scripts(text: &str) -> u64 {
    let lower = text.to_ascii_lowercase();
    let mut count = 0;
    let mut rest = lower.as_str();
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        if let Some(body) = rest.strip_prefix("<!--") {
            rest = body.find("-->").map_or("", |end| &body[end + 3..]);
            continue;
        }
        let tag_end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..tag_end];
        if tag.starts_with("<script") && tag[7..].starts_with(|c: char| c.is_whitespace()) {
            if let Some(src) = attribute(tag, "src") {
                count += u64::from(is_jquery_file(src));
            }
        }
        rest = &rest[tag_end.min(rest.len())..];
        rest = rest.get(1..).unwrap_or("");
    }
    count
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!("{name}="))?;
    if !tag[..at].ends_with(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        return None;
    }
    let value = &tag[at + name.len() + 1..];
    let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'');
    match quote {
        Some(q) => value[1..].split(q).next(),
        None => value.split(|c: char| c.is_whitespace()).next(),
    }
}

fn is_jquery_file(src: &str) -> bool {
    let path = src.split(['?', '#']).next().unwrap_or("");
    let file = path.rsplit('/').next().unwrap_or("");
    file.strip_prefix("jquery")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.') || rest.starts_with('-'))
}

fn read_source(file: &FileInput, text: &str, found: &mut Base) -> Result<(), Failure> {
    let scripts = component::scripts_of(file)?;
    found.syntax_errors = scripts.syntax_errors;
    let source = text.as_bytes();
    let mut walk = Walk {
        source,
        react: ReactNames::default(),
        dollar: DollarNames::default(),
        esm: false,
        commonjs: false,
    };
    // The regions of a component share their module scope.
    for script in &scripts.trees {
        walk.react.collect(script.tree.root_node(), source);
        walk.dollar.collect(script.tree.root_node(), source);
    }
    for script in &scripts.trees {
        walk.visit(script.tree.root_node(), found);
    }
    if walk.esm {
        found.namespace(JsModule::Esm);
    }
    if walk.commonjs {
        found.namespace(JsModule::Commonjs);
    }
    Ok(())
}

/// The local names `react` is bound to in a file. Used to tell `Component`
/// from `react` apart from a class of the same name, and never emitted.
#[derive(Default)]
struct ReactNames {
    /// `React` in `import React from 'react'`, `import * as React from 'react'`
    /// and `const React = require('react')`.
    namespaces: Vec<String>,
    /// `(local, imported)` of `import { Component as C } from 'react'`.
    named: Vec<(String, String)>,
}

impl ReactNames {
    fn collect(&mut self, root: Node<'_>, source: &[u8]) {
        let mut cursor = root.walk();
        for statement in root.children(&mut cursor) {
            match statement.kind() {
                "import_statement" if import_source(statement, source) == Some("react") => {
                    self.bind_import(statement, source);
                }
                "lexical_declaration" | "variable_declaration" => {
                    let mut inner = statement.walk();
                    for declarator in statement.children(&mut inner) {
                        self.bind_require(declarator, source);
                    }
                }
                _ => {}
            }
        }
    }

    fn bind_import(&mut self, statement: Node<'_>, source: &[u8]) {
        let mut cursor = statement.walk();
        for clause in statement.children(&mut cursor) {
            if clause.kind() != "import_clause" {
                continue;
            }
            let mut inner = clause.walk();
            for part in clause.children(&mut inner) {
                match part.kind() {
                    "identifier" => self.namespaces.push(text(part, source).to_string()),
                    "namespace_import" => {
                        let id = part.named_child(0);
                        if let Some(id) = id.filter(|i| i.kind() == "identifier") {
                            self.namespaces.push(text(id, source).to_string());
                        }
                    }
                    "named_imports" => {
                        let mut specs = part.walk();
                        for spec in part.children(&mut specs) {
                            let Some(name) = spec.child_by_field_name("name") else {
                                continue;
                            };
                            let local = spec.child_by_field_name("alias").unwrap_or(name);
                            self.named.push((
                                text(local, source).to_string(),
                                text(name, source).to_string(),
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn bind_require(&mut self, declarator: Node<'_>, source: &[u8]) {
        if declarator.kind() != "variable_declarator" {
            return;
        }
        let (Some(target), Some(value)) = (
            declarator.child_by_field_name("name"),
            declarator.child_by_field_name("value"),
        ) else {
            return;
        };
        if required_module(value, source) != Some("react") {
            return;
        }
        match target.kind() {
            "identifier" => self.namespaces.push(text(target, source).to_string()),
            "object_pattern" => {
                let mut cursor = target.walk();
                for member in target.children(&mut cursor) {
                    match member.kind() {
                        "shorthand_property_identifier_pattern" => {
                            let name = text(member, source).to_string();
                            self.named.push((name.clone(), name));
                        }
                        "pair_pattern" => {
                            if let (Some(key), Some(value)) = (
                                member.child_by_field_name("key"),
                                member.child_by_field_name("value"),
                            ) {
                                self.named.push((
                                    text(value, source).to_string(),
                                    text(key, source).to_string(),
                                ));
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn is_namespace(&self, name: &str) -> bool {
        name == "React" || self.namespaces.iter().any(|n| n == name)
    }

    /// The name `react` exports that `local` stands for, if it is bound by an
    /// import or a `require`.
    fn imported(&self, local: &str) -> Option<&str> {
        self.named
            .iter()
            .find(|(l, _)| l == local)
            .map(|(_, i)| i.as_str())
    }
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// The text of a string literal node, without its quotes. A template string is
/// not a literal specifier.
fn string_value<'a>(node: Node<'_>, source: &'a [u8]) -> Option<&'a str> {
    if node.kind() != "string" {
        return None;
    }
    let raw = text(node, source);
    raw.get(1..raw.len().checked_sub(1)?)
}

fn import_source<'a>(statement: Node<'_>, source: &'a [u8]) -> Option<&'a str> {
    string_value(statement.child_by_field_name("source")?, source)
}

/// `'react'` for `require('react')`.
fn required_module<'a>(call: Node<'_>, source: &'a [u8]) -> Option<&'a str> {
    if call.kind() != "call_expression" {
        return None;
    }
    let function = call.child_by_field_name("function")?;
    if function.kind() != "identifier" || text(function, source) != "require" {
        return None;
    }
    let arguments = call.child_by_field_name("arguments")?;
    let first = arguments.named_child(0)?;
    string_value(first, source)
}

struct Walk<'a> {
    source: &'a [u8],
    react: ReactNames,
    dollar: DollarNames,
    esm: bool,
    commonjs: bool,
}

impl Walk<'_> {
    fn visit(&mut self, root: Node<'_>, found: &mut Base) {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            match node.kind() {
                "import_statement" => {
                    self.esm = true;
                    let module = import_source(node, self.source);
                    found.ml(module.map(package_of).and_then(ml::npm));
                    if let Some(indicator) = module.and_then(indicator_for_module) {
                        found.evidence(indicator, 1);
                    }
                    continue;
                }
                "export_statement" => self.esm = true,
                "call_expression" => self.call(node, found),
                "assignment_expression" => {
                    if node
                        .child_by_field_name("left")
                        .is_some_and(|left| self.is_commonjs_export(left))
                    {
                        self.commonjs = true;
                    }
                }
                "class_declaration" | "class" => {
                    if self.extends_react_component(node) {
                        found.count(JsCount::ClassComponents, 1);
                    }
                }
                "function_declaration" => {
                    let name = text_of_field(node, "name", self.source);
                    if is_component_name(name) && returns_jsx(node) {
                        found.count(JsCount::FunctionComponents, 1);
                    }
                }
                "variable_declarator" => {
                    let name = text_of_field(node, "name", self.source);
                    if is_component_name(name)
                        && node
                            .child_by_field_name("value")
                            .and_then(|value| self.component_function(value))
                            .is_some_and(returns_jsx)
                    {
                        found.count(JsCount::FunctionComponents, 1);
                    }
                }
                "predefined_type" if text(node, self.source) == "any" => {
                    found.count(JsCount::AnyTypes, 1);
                }
                _ => {}
            }
            let mut cursor = node.walk();
            let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev());
        }
    }

    fn call(&mut self, node: Node<'_>, found: &mut Base) {
        let Some(function) = node.child_by_field_name("function") else {
            return;
        };
        match function.kind() {
            "identifier" => {
                let name = text(function, self.source);
                if name == "require" {
                    if let Some(module) = required_module(node, self.source) {
                        self.commonjs = true;
                        found.ml(ml::npm(package_of(module)));
                        if let Some(indicator) = indicator_for_module(module) {
                            found.evidence(indicator, 1);
                        }
                    }
                } else if self.dollar.is_jquery(name) {
                    found.evidence(JsIndicator::Jquery, 1);
                } else if let Some(hook) = hook_for(name) {
                    found.annotate(hook);
                }
            }
            "member_expression" => {
                let (Some(object), Some(property)) = (
                    function.child_by_field_name("object"),
                    function.child_by_field_name("property"),
                ) else {
                    return;
                };
                if object.kind() != "identifier" {
                    return;
                }
                let (object, property) = (text(object, self.source), text(property, self.source));
                if self.dollar.is_jquery(object) {
                    found.evidence(JsIndicator::Jquery, 1);
                } else if object == "angular" && property == "module" {
                    found.evidence(JsIndicator::Angularjs, 1);
                } else if self.react.is_namespace(object) {
                    if let Some(hook) = hook_for(property) {
                        found.annotate(hook);
                    }
                }
            }
            _ => {}
        }
    }

    /// `module.exports`, `module.exports.x` and `exports.x` on the left of an
    /// assignment.
    fn is_commonjs_export(&self, left: Node<'_>) -> bool {
        let is_name = |node: Option<Node<'_>>, name: &str| {
            node.is_some_and(|n| {
                matches!(n.kind(), "identifier" | "property_identifier")
                    && text(n, self.source) == name
            })
        };
        if left.kind() != "member_expression" {
            return false;
        }
        let object = left.child_by_field_name("object");
        let property = left.child_by_field_name("property");
        let module_exports = |n: Node<'_>| {
            n.kind() == "member_expression"
                && is_name(n.child_by_field_name("object"), "module")
                && is_name(n.child_by_field_name("property"), "exports")
        };
        is_name(object, "exports")
            || (is_name(object, "module") && is_name(property, "exports"))
            || object.is_some_and(module_exports)
    }

    fn extends_react_component(&self, class: Node<'_>) -> bool {
        let mut cursor = class.walk();
        let Some(heritage) = class
            .children(&mut cursor)
            .find(|c| c.kind() == "class_heritage")
        else {
            return false;
        };
        let base = match heritage.named_child(0) {
            Some(clause) if clause.kind() == "extends_clause" => {
                clause.child_by_field_name("value")
            }
            other => other,
        };
        let Some(base) = base else { return false };
        let is_component = |name: &str| name == "Component" || name == "PureComponent";
        match base.kind() {
            "identifier" => self
                .react
                .imported(text(base, self.source))
                .is_some_and(is_component),
            "member_expression" => {
                let (Some(object), Some(property)) = (
                    base.child_by_field_name("object"),
                    base.child_by_field_name("property"),
                ) else {
                    return false;
                };
                object.kind() == "identifier"
                    && self.react.is_namespace(text(object, self.source))
                    && is_component(text(property, self.source))
            }
            _ => false,
        }
    }

    /// The function a component is declared as: the value itself, or the first
    /// argument of `memo(...)` and `forwardRef(...)` (also `React.memo`).
    fn component_function<'t>(&self, mut value: Node<'t>) -> Option<Node<'t>> {
        loop {
            match value.kind() {
                "arrow_function" | "function_expression" | "function" => return Some(value),
                "call_expression" => {
                    let function = value.child_by_field_name("function")?;
                    let wrapper = match function.kind() {
                        "identifier" => self.react.imported(text(function, self.source)),
                        "member_expression" => {
                            let object = function.child_by_field_name("object")?;
                            (object.kind() == "identifier"
                                && self.react.is_namespace(text(object, self.source)))
                            .then(|| text_of_field(function, "property", self.source))
                        }
                        _ => None,
                    };
                    if !matches!(wrapper, Some("memo" | "forwardRef")) {
                        return None;
                    }
                    value = value.child_by_field_name("arguments")?.named_child(0)?;
                }
                _ => return None,
            }
        }
    }
}

fn text_of_field<'a>(node: Node<'_>, field: &str, source: &'a [u8]) -> &'a str {
    node.child_by_field_name(field)
        .map_or("", |n| text(n, source))
}

fn is_component_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
}

/// A hook by its name: the listed built-ins, or any other `use` followed by an
/// uppercase letter as `Custom`.
fn hook_for(name: &str) -> Option<JsHook> {
    Some(match name {
        "useState" => JsHook::UseState,
        "useEffect" => JsHook::UseEffect,
        "useContext" => JsHook::UseContext,
        "useReducer" => JsHook::UseReducer,
        "useMemo" => JsHook::UseMemo,
        "useCallback" => JsHook::UseCallback,
        "useRef" => JsHook::UseRef,
        _ => {
            let rest = name.strip_prefix("use")?;
            if !rest.starts_with(|c: char| c.is_ascii_uppercase()) {
                return None;
            }
            JsHook::Custom
        }
    })
}

/// Whether a function returns JSX: an expression body that is JSX, or a block
/// with a `return` of JSX that is not inside a nested function.
fn returns_jsx(function: Node<'_>) -> bool {
    let Some(body) = function.child_by_field_name("body") else {
        return false;
    };
    if body.kind() == "statement_block" {
        return block_returns_jsx(body);
    }
    is_jsx_value(body)
}

fn block_returns_jsx(root: Node<'_>) -> bool {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        for child in children {
            match child.kind() {
                "return_statement" => {
                    if child.named_child(0).is_some_and(is_jsx_value) {
                        return true;
                    }
                }
                "function_declaration"
                | "function_expression"
                | "function"
                | "arrow_function"
                | "generator_function"
                | "generator_function_declaration"
                | "class_declaration"
                | "class"
                | "method_definition" => {}
                _ => stack.push(child),
            }
        }
    }
    false
}

fn is_jsx_value(root: Node<'_>) -> bool {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "jsx_element" | "jsx_self_closing_element" | "jsx_fragment" => return true,
            "parenthesized_expression" => {
                if let Some(child) = node.named_child(0) {
                    stack.push(child);
                }
            }
            "ternary_expression" | "binary_expression" => {
                for field in ["consequence", "alternative", "left", "right"] {
                    if let Some(child) = node.child_by_field_name(field) {
                        stack.push(child);
                    }
                }
            }
            _ => {}
        }
    }
    false
}

#[cfg(test)]
pub(super) fn read_for_test(path: &str, text: &str) -> Found {
    let file = FileInput::for_test(path, text);
    read(&file, text).expect("reads")
}
