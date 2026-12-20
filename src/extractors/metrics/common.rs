//! Helpers shared by the language files: node text, boolean-operator runs and
//! the leaf-token classification every grammar uses.

use tree_sitter::Node;

use super::measure::{Context, Effects, Token};

pub(super) fn text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or("")
}

pub(super) fn named(node: Node<'_>, field: &str, source: &[u8]) -> String {
    text_of_field(node, field, source).to_string()
}

pub(super) fn text_of_field<'a>(node: Node<'_>, field: &str, source: &'a [u8]) -> &'a str {
    node.child_by_field_name(field)
        .map(|n| text(n, source))
        .unwrap_or("")
}

pub(super) fn strip_spaces(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

pub(super) fn count_kinds(node: Node<'_>, kinds: &[&str]) -> u64 {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .filter(|c| kinds.contains(&c.kind()))
        .count() as u64
}

/// `node` is the same node as `other`.
pub(super) fn is(node: Node<'_>, other: Option<Node<'_>>) -> bool {
    other.is_some_and(|o| o.id() == node.id())
}

/// The parent of `node`, looking through parentheses.
pub(super) fn parent_skipping_parentheses<'t>(
    node: Node<'t>,
    at: &Context<'_, 't>,
) -> Option<Node<'t>> {
    at.unwrapped_parent(node, &["parenthesized_expression"])
        .map(|(_, parent)| parent)
}

/// A statement that costs 1 plus the nesting level, nests its body and
/// deepens the depth. `headers` are the fields scored outside it.
pub(super) fn structural(cyclomatic: u32, headers: &'static [&'static str]) -> Effects {
    Effects {
        cyclomatic,
        structural: true,
        nests: true,
        deepens: true,
        headers,
        ..Effects::default()
    }
}

/// `a ? b : c`: a decision that costs 1 plus the nesting level and nests its
/// operands, but adds no depth.
pub(super) fn ternary() -> Effects {
    Effects {
        cyclomatic: 1,
        structural: true,
        nests: true,
        ..Effects::default()
    }
}

/// A `catch`: a decision that costs 1 plus the nesting level and nests its
/// body. It sits at the depth of its `try`.
pub(super) fn catch() -> Effects {
    Effects {
        cyclomatic: 1,
        structural: true,
        nests: true,
        ..Effects::default()
    }
}

/// A `binary_expression` (the `operator` field) that is `&&` or `||`: one
/// cyclomatic point each, and one cognitive point per run of the same operator.
pub(super) fn boolean_operator<'t>(node: Node<'t>, source: &[u8], at: &Context<'_, 't>) -> Effects {
    let operator = text_of_field(node, "operator", source);
    if operator != "&&" && operator != "||" {
        return Effects::default();
    }
    let continues_run = parent_skipping_parentheses(node, at).is_some_and(|p| {
        p.kind() == "binary_expression" && text_of_field(p, "operator", source) == operator
    });
    Effects {
        cyclomatic: 1,
        cognitive: u32::from(!continues_run),
        ..Effects::default()
    }
}

/// Halstead classification for a tree-sitter leaf. Nodes of a `whole` kind are
/// one operand and are not walked. `skipped` kinds count for nothing. Other
/// named leaves are operands and other unnamed leaves are operators. Opening brackets
/// stay in: each pair counts once, as its opener.
pub(super) fn leaf_token(node: Node<'_>, whole: &[&str], skipped: &[&str]) -> Token {
    if node.is_extra() || node.is_error() || node.is_missing() {
        return Token::None;
    }
    let kind = node.kind();
    if whole.contains(&kind) {
        return Token::Operand;
    }
    if node.child_count() != 0 {
        return Token::None;
    }
    if skipped.contains(&kind) {
        Token::None
    } else if node.is_named() {
        Token::Operand
    } else {
        Token::Operator
    }
}
