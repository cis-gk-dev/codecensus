//! The names a Rust `use` declaration brings in, flattened: one leaf per name
//! or glob, whatever the nesting of the braces. The graph resolves each leaf
//! and the touchpoints read its crate.

use tree_sitter::Node;

/// One name a `use` imports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::extractors) struct Leaf {
    /// The path, from its first segment. A trailing `self` (`a::{self}`) is
    /// dropped.
    pub segments: Vec<String>,
    /// The path starts with `::`.
    pub absolute: bool,
    /// The `as` name.
    pub alias: Option<String>,
    /// `path::*`.
    pub glob: bool,
}

fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

/// The segments of a path node and whether it starts with `::`. `None` for
/// anything that is not a plain path.
fn segments(node: Node<'_>, source: &[u8]) -> Option<(Vec<String>, bool)> {
    let mut reversed = Vec::new();
    let mut current = node;
    let mut absolute = false;
    loop {
        match current.kind() {
            "scoped_identifier" => {
                reversed.push(text(current.child_by_field_name("name")?, source));
                match current.child_by_field_name("path") {
                    Some(path) => current = path,
                    None => {
                        absolute = true;
                        break;
                    }
                }
            }
            "identifier" | "crate" | "self" | "super" => {
                reversed.push(text(current, source));
                break;
            }
            _ => return None,
        }
    }
    reversed.reverse();
    Some((reversed.into_iter().map(str::to_string).collect(), absolute))
}

/// The leaves of the `argument` of a `use_declaration`.
pub(in crate::extractors) fn leaves(argument: Node<'_>, source: &[u8]) -> Vec<Leaf> {
    let mut out = Vec::new();
    collect(argument, source, &mut out);
    out
}

fn collect(root: Node<'_>, source: &[u8], out: &mut Vec<Leaf>) {
    enum Task<'t> {
        Node(Node<'t>, bool),
        Truncate(usize),
    }
    let mut prefix: Vec<String> = Vec::new();
    let mut stack = vec![Task::Node(root, false)];
    while let Some(task) = stack.pop() {
        let (node, absolute) = match task {
            Task::Truncate(before) => {
                prefix.truncate(before);
                continue;
            }
            Task::Node(node, absolute) => (node, absolute),
        };
        let mut push = |tail: Vec<String>, abs: bool, alias: Option<String>, glob: bool| {
            let mut path = prefix.clone();
            path.extend(tail);
            if path.len() > 1 && path.last().is_some_and(|s| s == "self") {
                path.pop();
            }
            out.push(Leaf {
                segments: path,
                absolute: absolute || abs,
                alias,
                glob,
            });
        };
        match node.kind() {
            "identifier" | "crate" | "self" | "super" | "scoped_identifier" => {
                if let Some((tail, abs)) = segments(node, source) {
                    push(tail, abs, None, false);
                }
            }
            "use_as_clause" => {
                let path = node
                    .child_by_field_name("path")
                    .and_then(|p| segments(p, source));
                if let Some((tail, abs)) = path {
                    let alias = node
                        .child_by_field_name("alias")
                        .map(|a| text(a, source).to_string());
                    push(tail, abs, alias, false);
                }
            }
            "use_wildcard" => {
                let path = node.named_child(0).and_then(|p| segments(p, source));
                if let Some((tail, abs)) = path {
                    push(tail, abs, None, true);
                }
            }
            "use_list" => {
                let mut cursor = node.walk();
                let children: Vec<Node<'_>> = node.named_children(&mut cursor).collect();
                for item in children.into_iter().rev() {
                    stack.push(Task::Node(item, absolute));
                }
            }
            "scoped_use_list" => {
                let head = node
                    .child_by_field_name("path")
                    .and_then(|p| segments(p, source));
                let (tail, abs) = head.unwrap_or((Vec::new(), true));
                let before = prefix.len();
                prefix.extend(tail);
                stack.push(Task::Truncate(before));
                if let Some(list) = node.child_by_field_name("list") {
                    stack.push(Task::Node(list, absolute || abs));
                }
            }
            _ => {}
        }
    }
}
