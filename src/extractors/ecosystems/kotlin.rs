//! Kotlin: frameworks and libraries (Android, Jetpack Compose, Ktor, Spring
//! Boot, coroutines, Multiplatform and a few more), and Kotlin-specific
//! constructs.
//!
//! Source is read with `tree-sitter-kotlin-ng`, so a name in a comment or a
//! string is not a hit. A library is decided by [`indicator_for_import`] on
//! the package of an `import`, by a prefix that ends at a package boundary; a
//! build setup by [`indicator_for_plugin`] on the plugin ids a `build.gradle`
//! or `build.gradle.kts` applies. Indicators are kept only when the scan also
//! has Kotlin source, since the same plugins build Java projects.

use tree_sitter::Node;

use super::ml;
use crate::extract::{Failure, FileInput};
use crate::extractors::manifests::gradle;
use crate::extractors::parse::syntax_tree;
use crate::report::{KotlinCount, KotlinFacts, KotlinIndicator};

pub(super) type Found = super::Found<KotlinIndicator, (), (), KotlinCount>;

pub(super) fn fold(found: Found, facts: &mut KotlinFacts) {
    super::fold(
        found,
        &mut facts.source_files,
        &mut facts.indicators,
        &mut std::collections::BTreeMap::new(),
        &mut std::collections::BTreeMap::new(),
        &mut facts.counts,
    );
}

/// A Gradle plugin names a Kotlin setup in any Gradle project, so its
/// indicators stay only when there is Kotlin source.
pub(super) fn drop_without_kotlin(facts: &mut KotlinFacts) {
    if facts.source_files == 0 {
        facts.indicators.clear();
    }
}

fn is_source(file: &FileInput) -> bool {
    !is_build_file(file) && (file.has_extension("kt") || file.has_extension("kts"))
}

/// Gradle scripts (`build.gradle.kts`, `settings.gradle.kts`, convention
/// plugins) and `*.main.kts` scripts configure a build; they are not the
/// project's Kotlin source.
fn is_build_file(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    name.ends_with(".gradle") || name.ends_with(".gradle.kts") || name.ends_with(".main.kts")
}

pub(super) fn wants(file: &FileInput) -> bool {
    is_source(file) || is_build_file(file)
}

pub(super) fn read(file: &FileInput, text: &str) -> Result<Found, Failure> {
    let mut found = Found::new(is_source(file));
    if is_source(file) {
        let tree = syntax_tree(file, &tree_sitter_kotlin_ng::LANGUAGE.into())
            .ok_or_else(Failure::parse)?;
        let root = tree.root_node();
        found.syntax_errors = root.has_error();
        walk(root, text.as_bytes(), &mut found);
    } else {
        for plugin in gradle::applied_plugins(text) {
            if let Some(indicator) = indicator_for_plugin(&plugin) {
                found.evidence(indicator, 1);
            }
        }
    }
    Ok(found)
}

/// True when `name` is `prefix` or continues it after a dot.
fn in_package(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The indicators an imported name gives. Jetpack Compose and Room are
/// Android libraries and give both.
fn indicators_for_import(name: &str) -> Vec<KotlinIndicator> {
    use KotlinIndicator as I;
    let mut found = Vec::new();
    if in_package(name, "androidx.compose") {
        found.push(I::JetpackCompose);
    }
    if in_package(name, "androidx.room") {
        found.push(I::Room);
    }
    if in_package(name, "android") || in_package(name, "androidx") {
        found.push(I::Android);
    }
    let single = if in_package(name, "io.ktor") {
        Some(I::Ktor)
    } else if in_package(name, "org.springframework") {
        Some(I::SpringBoot)
    } else if in_package(name, "kotlinx.coroutines") {
        Some(I::Coroutines)
    } else if in_package(name, "kotlinx.serialization") {
        Some(I::Serialization)
    } else if in_package(name, "dagger.hilt") {
        Some(I::Hilt)
    } else if in_package(name, "dagger") {
        Some(I::Dagger)
    } else if in_package(name, "org.koin") {
        Some(I::Koin)
    } else if in_package(name, "org.jetbrains.exposed") {
        Some(I::Exposed)
    } else {
        None
    };
    found.extend(single);
    found
}

fn indicator_for_plugin(plugin: &str) -> Option<KotlinIndicator> {
    use KotlinIndicator as I;
    Some(match plugin {
        "org.jetbrains.kotlin.android" => I::Android,
        name if name.starts_with("com.android.") => I::Android,
        "org.jetbrains.kotlin.multiplatform" | "org.jetbrains.kotlin.native.cocoapods" => {
            I::Multiplatform
        }
        "org.jetbrains.kotlin.plugin.compose" | "org.jetbrains.compose" => I::JetpackCompose,
        "io.ktor.plugin" => I::Ktor,
        "org.springframework.boot" | "org.jetbrains.kotlin.plugin.spring" => I::SpringBoot,
        "org.jetbrains.kotlin.plugin.serialization" => I::Serialization,
        "com.google.dagger.hilt.android" => I::Hilt,
        _ => return None,
    })
}

fn text<'a>(node: Node<'a>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// The counts a `modifiers` node gives.
fn modifiers(node: Node<'_>, source: &[u8], found: &mut Found) {
    let mut cursor = node.walk();
    for modifier in node.children(&mut cursor) {
        let count = match modifier.kind() {
            "class_modifier" => match text(modifier, source) {
                "data" => Some(KotlinCount::DataClasses),
                "sealed" => Some(KotlinCount::SealedTypes),
                _ => None,
            },
            "function_modifier" if text(modifier, source) == "suspend" => {
                Some(KotlinCount::SuspendFunctions)
            }
            "member_modifier" if text(modifier, source) == "lateinit" => {
                Some(KotlinCount::Lateinit)
            }
            "platform_modifier" => match text(modifier, source) {
                "expect" => Some(KotlinCount::ExpectDeclarations),
                "actual" => Some(KotlinCount::ActualDeclarations),
                _ => None,
            },
            "annotation" => {
                let name = text(modifier, source).trim_start_matches('@');
                let name = name.split(['(', ' ', '\n']).next().unwrap_or("");
                (name.rsplit('.').next() == Some("Composable")
                    && node
                        .parent()
                        .is_some_and(|p| p.kind() == "function_declaration"))
                .then_some(KotlinCount::Composables)
            }
            _ => None,
        };
        if let Some(count) = count {
            found.count(count, 1);
        }
    }
}

fn has_receiver(function: Node<'_>) -> bool {
    let mut cursor = function.walk();
    let found = function.children(&mut cursor).any(|c| c.kind() == ".");
    found
}

fn walk(root: Node<'_>, source: &[u8], found: &mut Found) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "import" => {
                let raw = text(node, source)
                    .trim()
                    .trim_start_matches("import")
                    .trim()
                    .trim_end_matches(';');
                let name = raw.split(" as ").next().unwrap_or(raw).trim();
                let name: String = name.chars().filter(|c| !c.is_whitespace()).collect();
                found.ml(ml::jvm(&name));
                for indicator in indicators_for_import(name.trim_end_matches(".*")) {
                    found.evidence(indicator, 1);
                }
                continue;
            }
            "class_declaration" | "object_declaration" => found.count(KotlinCount::Types, 1),
            "function_declaration" if has_receiver(node) => {
                found.count(KotlinCount::ExtensionFunctions, 1);
            }
            "modifiers" => modifiers(node, source, found),
            "unary_expression"
                if node
                    .child_by_field_name("operator")
                    .is_some_and(|op| text(op, source) == "!!") =>
            {
                found.count(KotlinCount::NotNullAssertions, 1);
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
