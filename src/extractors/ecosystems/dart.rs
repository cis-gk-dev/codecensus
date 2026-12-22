//! Dart and Flutter: framework and library packages, platform folders, widget
//! classes and a few Dart-specific constructs.
//!
//! Source is read with `tree-sitter-dart`, so a name in a comment or a string
//! is not a hit (only the comments `// ignore` and `// @dart` are read, as
//! comments, for their prefix). A package is decided by [`indicator_for`] on
//! the exact package name of a `package:` import and of a `pubspec.yaml`
//! dependency, never by prefix. A widget is a class whose `extends` clause
//! names `StatelessWidget`, `StatefulWidget` or `State`. The platform folders
//! of a Flutter app are told by a file name inside them: `AndroidManifest.xml`
//! under `android`, `Info.plist` under `ios` or `macos`, `CMakeLists.txt`
//! under `linux` or `windows`, and `index.html` under `web` that loads the
//! Flutter bootstrap.

use tree_sitter::Node;

use super::ml;
use crate::extract::{Failure, FileInput};
use crate::extractors::parse::syntax_tree;
use crate::extractors::yaml;
use crate::report::{DartCount, DartFacts, DartIndicator};

pub(super) type Found = super::Found<DartIndicator, (), (), DartCount>;

pub(super) fn fold(found: Found, facts: &mut DartFacts) {
    super::fold(
        found,
        &mut facts.source_files,
        &mut facts.indicators,
        &mut std::collections::BTreeMap::new(),
        &mut std::collections::BTreeMap::new(),
        &mut facts.counts,
    );
}

/// React Native, Capacitor and native apps have the same `android`, `ios`
/// and desktop folders, so a platform folder counts only when the scan also
/// has Dart source or a Flutter `pubspec.yaml`.
pub(super) fn drop_platforms_without_dart(facts: &mut DartFacts) {
    if facts.source_files == 0 && !facts.indicators.contains_key(&DartIndicator::Flutter) {
        facts
            .indicators
            .retain(|indicator, _| !indicator.is_platform());
    }
}

fn is_source(file: &FileInput) -> bool {
    file.has_extension("dart")
}

fn platform(file: &FileInput) -> Option<DartIndicator> {
    use DartIndicator as I;
    if file.has_name("AndroidManifest.xml") && file.in_dir("android") {
        Some(I::PlatformAndroid)
    } else if file.has_name("Info.plist") && file.in_dir("ios") {
        Some(I::PlatformIos)
    } else if file.has_name("Info.plist") && file.in_dir("macos") {
        Some(I::PlatformMacos)
    } else if file.has_name("CMakeLists.txt") && file.in_dir("linux") {
        Some(I::PlatformLinux)
    } else if file.has_name("CMakeLists.txt") && file.in_dir("windows") {
        Some(I::PlatformWindows)
    } else {
        None
    }
}

fn is_web_index(file: &FileInput, text: &str) -> bool {
    file.has_name("index.html")
        && file.in_dir("web")
        && (text.contains("flutter_bootstrap.js") || text.contains("flutter.js"))
}

pub(super) fn wants(file: &FileInput) -> bool {
    is_source(file)
        || file.has_name("pubspec.yaml")
        || platform(file).is_some()
        || (file.has_name("index.html") && file.in_dir("web"))
}

pub(super) fn read(file: &FileInput, text: &str) -> Result<Found, Failure> {
    let mut found = Found::new(is_source(file));
    if is_source(file) {
        read_source(file, text, &mut found)?;
    } else if file.has_name("pubspec.yaml") {
        read_pubspec(text, &mut found);
    } else if let Some(indicator) = platform(file) {
        found.present(indicator);
    } else if is_web_index(file, text) {
        found.present(DartIndicator::PlatformWeb);
    }
    Ok(found)
}

/// The indicator an exact package name gives.
fn indicator_for(package: &str) -> Option<DartIndicator> {
    use DartIndicator as I;
    Some(match package {
        "flutter" => I::Flutter,
        "riverpod" | "flutter_riverpod" | "hooks_riverpod" => I::Riverpod,
        "provider" => I::Provider,
        "bloc" | "flutter_bloc" => I::Bloc,
        "get" => I::Getx,
        "mobx" | "flutter_mobx" => I::Mobx,
        "redux" | "flutter_redux" => I::Redux,
        "go_router" => I::GoRouter,
        "auto_route" => I::AutoRoute,
        "get_it" => I::GetIt,
        "freezed" | "freezed_annotation" => I::Freezed,
        "json_serializable" | "json_annotation" => I::JsonSerializable,
        "build_runner" => I::BuildRunner,
        "cloud_firestore" => I::Firebase,
        name if name.starts_with("firebase_") => I::Firebase,
        "hive" | "hive_flutter" | "isar" | "objectbox" | "drift" | "floor" | "sqflite" => {
            I::LocalDatabase
        }
        "ffi" => I::Ffi,
        _ => return None,
    })
}

fn read_pubspec(text: &str, found: &mut Found) {
    for entry in yaml::entries(text) {
        match (entry.depth(), entry.parents.first().map(String::as_str)) {
            (0, _) if entry.key == "flutter" => found.present(DartIndicator::Flutter),
            (1, Some("dependencies" | "dev_dependencies")) if !entry.key.is_empty() => {
                found.ml(ml::dart(&entry.key));
                if let Some(indicator) = indicator_for(&entry.key) {
                    found.evidence(indicator, 1);
                }
            }
            _ => {}
        }
    }
}

fn read_source(file: &FileInput, text: &str, found: &mut Found) -> Result<(), Failure> {
    let grammar = tree_sitter_dart::LANGUAGE.into();
    let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
    let root = tree.root_node();
    found.syntax_errors = root.has_error();
    walk(root, text.as_bytes(), found);
    Ok(())
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

fn unquote(literal: &str) -> &str {
    literal
        .trim()
        .trim_start_matches(['r', 'R'])
        .trim_matches(['\'', '"'])
}

fn import(uri: &str, found: &mut Found) {
    use DartIndicator as I;
    if let Some(library) = uri.strip_prefix("dart:") {
        match library {
            "ffi" => found.evidence(I::Ffi, 1),
            "mirrors" => found.evidence(I::Mirrors, 1),
            "html" | "js" | "js_util" => found.evidence(I::LegacyWeb, 1),
            _ => {}
        }
        return;
    }
    let Some(rest) = uri.strip_prefix("package:") else {
        return;
    };
    let (package, path) = rest.split_once('/').unwrap_or((rest, ""));
    found.ml(ml::dart(package));
    if let Some(indicator) = indicator_for(package) {
        found.evidence(indicator, 1);
    }
    if package == "flutter" {
        match path {
            "material.dart" => found.evidence(I::FlutterMaterial, 1),
            "cupertino.dart" => found.evidence(I::FlutterCupertino, 1),
            _ => {}
        }
    }
}

fn superclass_name<'t>(class: Node<'t>, source: &'t [u8]) -> Option<&'t str> {
    let superclass = class.child_by_field_name("superclass")?;
    let mut cursor = superclass.walk();
    let ty = superclass
        .children(&mut cursor)
        .find(|c| c.kind() == "type")?;
    let mut inner = ty.walk();
    let name = ty
        .children(&mut inner)
        .find(|c| c.kind() == "type_identifier")?;
    Some(text(name, source))
}

fn walk(root: Node<'_>, source: &[u8], found: &mut Found) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "import_specification" | "library_export" => {
                if let Some(uri) = node.child_by_field_name("uri") {
                    import(unquote(text(uri, source)), found);
                }
                continue;
            }
            "part_directive" | "part_of_directive" => found.count(DartCount::Parts, 1),
            "class_declaration" => {
                found.count(DartCount::Types, 1);
                match superclass_name(node, source) {
                    Some("StatelessWidget") => found.count(DartCount::StatelessWidgets, 1),
                    Some("StatefulWidget") => found.count(DartCount::StatefulWidgets, 1),
                    Some("State") => found.count(DartCount::States, 1),
                    _ => {}
                }
            }
            "mixin_declaration"
            | "enum_declaration"
            | "extension_declaration"
            | "extension_type_declaration" => found.count(DartCount::Types, 1),
            "await_expression" => found.count(DartCount::Awaits, 1),
            "type_identifier" if text(node, source) == "dynamic" => {
                found.count(DartCount::DynamicTypes, 1);
            }
            "comment" => {
                let body = text(node, source).trim_start_matches('/').trim_start();
                if body.starts_with("ignore:") || body.starts_with("ignore_for_file:") {
                    found.count(DartCount::IgnoreComments, 1);
                }
                let compact: String = body.split_whitespace().collect();
                if compact.starts_with("@dart=2.") {
                    found.count(DartCount::NullSafetyOptOuts, 1);
                }
                continue;
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

#[cfg(test)]
pub(super) fn read_for_test(path: &str, text: &str) -> Found {
    let file = FileInput::for_test(path, text);
    read(&file, text).expect("reads")
}
