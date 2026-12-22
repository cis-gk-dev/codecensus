//! The handlers a Cloudflare Worker's entry file exports: what starts it.

use std::collections::BTreeSet;

use tree_sitter::Node;

use crate::extract::FileInput;
use crate::extractors::parse::syntax_tree;
use crate::report::WorkerHandler as H;

const HANDLERS: [(&str, H); 5] = [
    ("fetch", H::Fetch),
    ("email", H::Email),
    ("scheduled", H::Scheduled),
    ("queue", H::Queue),
    ("tail", H::Tail),
];

fn is_script(file: &FileInput) -> bool {
    ["js", "mjs", "ts", "mts"]
        .iter()
        .any(|extension| file.has_extension(extension))
}

pub(super) fn wants(file: &FileInput, text: &str) -> bool {
    is_script(file)
        && text.contains("export default")
        && HANDLERS.iter().any(|(name, _)| text.contains(name))
}

/// The value under `as`, `satisfies` and parentheses.
fn unwrap(mut node: Node<'_>) -> Node<'_> {
    while matches!(
        node.kind(),
        "as_expression" | "satisfies_expression" | "parenthesized_expression"
    ) {
        match node.named_child(0) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// A class that adds no handler to what extends it.
const EMPTY_BASE: &str = "WorkerEntrypoint";

/// The handlers of the default export: an object or a class of this file.
/// `None` when the file has no such export, or when a part of it comes from
/// elsewhere or gets its name at run time, so that a missing `fetch` would
/// prove nothing.
pub(super) fn handlers(file: &FileInput, text: &str) -> Option<BTreeSet<H>> {
    if !wants(file, text) {
        return None;
    }
    let grammar = if file.has_extension("ts") || file.has_extension("mts") {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    } else {
        tree_sitter_javascript::LANGUAGE.into()
    };
    let tree = syntax_tree(file, &grammar)?;
    let root = tree.root_node();
    let of = |node: Node<'_>| &text[node.byte_range()];
    let mut cursor = root.walk();
    let statements: Vec<Node<'_>> = root.named_children(&mut cursor).collect();
    let export = statements.iter().find(|node| {
        node.kind() == "export_statement" && of(**node).starts_with("export default")
    })?;
    let mut value = unwrap(
        export
            .child_by_field_name("value")
            .or_else(|| export.child_by_field_name("declaration"))?,
    );
    if value.kind() == "identifier" {
        let name = of(value);
        // A handler can be added after the object is made.
        if ["fetch", "["].iter().any(|added| {
            let dot = if *added == "[" { "" } else { "." };
            text.contains(&format!("{name}{dot}{added}"))
        }) || text.contains(&format!("assign({name}"))
        {
            return None;
        }
        value = statements
            .iter()
            .filter(|node| node.kind() == "lexical_declaration")
            .find_map(|node| {
                let mut cursor = node.walk();
                let found = node
                    .named_children(&mut cursor)
                    .find(|d| d.child_by_field_name("name").is_some_and(|n| of(n) == name));
                found?.child_by_field_name("value")
            })
            .map(unwrap)?;
    }
    let members = match value.kind() {
        "object" => value,
        "class" | "class_declaration" => {
            let mut cursor = value.walk();
            let base = value
                .named_children(&mut cursor)
                .find(|child| child.kind() == "class_heritage");
            if base.is_some_and(|base| !of(base).contains(EMPTY_BASE)) {
                return None;
            }
            value.child_by_field_name("body")?
        }
        _ => return None,
    };
    let mut found = BTreeSet::new();
    let mut cursor = members.walk();
    for member in members.named_children(&mut cursor) {
        let name = match member.kind() {
            "method_definition" => member.child_by_field_name("name"),
            "pair" => member.child_by_field_name("key"),
            "public_field_definition" => member.child_by_field_name("name"),
            "field_definition" => member.child_by_field_name("property"),
            "shorthand_property_identifier" => Some(member),
            "spread_element" => return None,
            _ => None,
        };
        if name.is_some_and(|name| name.kind() == "computed_property_name") {
            return None;
        }
        let name = name.map_or("", of).trim_matches(['"', '\'']);
        found.extend(HANDLERS.iter().filter(|(row, _)| *row == name).map(|h| h.1));
    }
    (!found.is_empty()).then_some(found)
}
