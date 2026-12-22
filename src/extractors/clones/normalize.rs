//! Normalized token stream of a syntax tree.
//!
//! Every leaf of the tree becomes one `u64`, and the value says what class the
//! leaf is, never what it says:
//!
//! - identifiers (any named leaf whose kind names an identifier, a name or a
//!   variable) are one class, `ID`;
//! - literals are one class per kind: `LIT_STR`, `LIT_NUM`, `LIT_BOOL`,
//!   `LIT_NULL`. A string with children (quotes, fragments, interpolations) is
//!   one token and is not entered;
//! - keywords, operators and punctuation are the grammar's own token kind, so
//!   `if` and `+` stay distinct;
//! - comments (tree-sitter extras) and whitespace (never a node) are dropped.
//!
//! The source text is never read. Only `Node::kind()`, a constant of the
//! grammar, feeds the hash.

use tree_sitter::{Node, Tree};

/// One normalized token and where it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Token {
    pub class: u64,
    pub byte: usize,
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a over a grammar constant. Fixed, so a class has the same value in
/// every scan.
fn class_of(label: &str) -> u64 {
    label.bytes().fold(FNV_OFFSET, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(FNV_PRIME)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Literal {
    Str,
    Num,
    Bool,
    Null,
}

impl Literal {
    fn label(self) -> &'static str {
        match self {
            Self::Str => "\u{0}LIT_STR",
            Self::Num => "\u{0}LIT_NUM",
            Self::Bool => "\u{0}LIT_BOOL",
            Self::Null => "\u{0}LIT_NULL",
        }
    }
}

const IDENTIFIER: &str = "\u{0}ID";

/// The literal kind of a named node, from its grammar kind.
fn literal(kind: &str) -> Option<Literal> {
    if kind.contains("type") || kind.contains("identifier") {
        return None;
    }
    if matches!(
        kind,
        "true" | "false" | "boolean" | "boolean_literal" | "bool_literal"
    ) {
        return Some(Literal::Bool);
    }
    if matches!(
        kind,
        "null" | "null_literal" | "nil" | "nil_literal" | "none"
    ) {
        return Some(Literal::Null);
    }
    const STRINGS: &[&str] = &["string", "char", "text_block", "heredoc", "nowdoc", "regex"];
    if STRINGS.iter().any(|s| kind.contains(s)) {
        return Some(Literal::Str);
    }
    const NUMBERS: &[&str] = &[
        "integer",
        "float",
        "number",
        "real_literal",
        "decimal",
        "hex_literal",
        "oct_literal",
        "bin_literal",
    ];
    if NUMBERS.iter().any(|s| kind.contains(s)) {
        return Some(Literal::Num);
    }
    None
}

fn is_identifier(kind: &str) -> bool {
    kind.contains("identifier") || kind.contains("name") || kind.contains("variable")
}

/// The class of a leaf, or `None` for a node to skip.
fn leaf(node: Node<'_>) -> u64 {
    let kind = node.kind();
    if node.is_named() && is_identifier(kind) {
        class_of(IDENTIFIER)
    } else {
        class_of(kind)
    }
}

/// The normalized tokens of `trees`, in source order: a component file has a
/// tree per script region.
pub(super) fn normalize(trees: &[Tree]) -> Vec<Token> {
    let mut tokens = Vec::new();
    for tree in trees {
        push_tokens(tree, &mut tokens);
    }
    tokens
}

fn push_tokens(tree: &Tree, tokens: &mut Vec<Token>) {
    let mut cursor = tree.walk();
    'walk: loop {
        let node = cursor.node();
        let mut descend = false;
        if !node.is_extra() && !node.is_missing() {
            match node.is_named().then(|| literal(node.kind())).flatten() {
                Some(lit) => tokens.push(Token {
                    class: class_of(lit.label()),
                    byte: node.start_byte(),
                }),
                None if node.child_count() == 0 => tokens.push(Token {
                    class: leaf(node),
                    byte: node.start_byte(),
                }),
                None => descend = true,
            }
        }
        if descend && cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                continue 'walk;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;
    use crate::extract::FileInput;
    use crate::extractors::metrics::parse_file;
    use tokei::LanguageType;

    fn classes(language: LanguageType, source: &str) -> Vec<u64> {
        let path = match language {
            LanguageType::CSharp => "A.cs",
            LanguageType::Dart => "a.dart",
            LanguageType::Kotlin => "a.kt",
            LanguageType::Java => "A.java",
            LanguageType::JavaScript => "a.js",
            LanguageType::Php => "a.php",
            LanguageType::Rust => "a.rs",
            LanguageType::Python => "a.py",
            LanguageType::Swift => "a.swift",
            LanguageType::TypeScript => "a.ts",
            other => panic!("no test path for {other:?}"),
        };
        let parsed = parse_file(&FileInput::for_test(path, source)).expect("parses");
        normalize(&parsed.trees).iter().map(|t| t.class).collect()
    }

    #[test]
    fn renamed_identifiers_and_changed_literals_normalize_the_same() {
        let a = classes(
            LanguageType::Java,
            "class A { int f(int x) { return x * 7 + g(\"hello\"); } }",
        );
        let b = classes(
            LanguageType::Java,
            "class Other { int total(int count) { return count * 9 + helper(\"bye\"); } }",
        );
        assert_eq!(a, b);
    }

    #[test]
    fn keywords_and_operators_stay_distinct() {
        let plus = classes(
            LanguageType::Java,
            "class A { int f(int x) { return x + 1; } }",
        );
        let minus = classes(
            LanguageType::Java,
            "class A { int f(int x) { return x - 1; } }",
        );
        let keyword = classes(
            LanguageType::Java,
            "class A { int f(int x) { throw x + 1; } }",
        );
        assert_ne!(plus, minus);
        assert_ne!(plus, keyword);
        assert_eq!(plus.len(), minus.len());
    }

    #[test]
    fn literal_kinds_stay_distinct() {
        let string = classes(LanguageType::JavaScript, "f(\"a\");");
        let number = classes(LanguageType::JavaScript, "f(1);");
        let boolean = classes(LanguageType::JavaScript, "f(true);");
        let null = classes(LanguageType::JavaScript, "f(null);");
        let all = [&string, &number, &boolean, &null];
        for (i, x) in all.iter().enumerate() {
            for y in &all[i + 1..] {
                assert_ne!(x, y);
            }
        }
        assert_eq!(classes(LanguageType::JavaScript, "f('a');"), string);
        assert_eq!(classes(LanguageType::JavaScript, "f(2.5);"), number);
    }

    #[test]
    fn a_string_with_interpolation_is_one_token() {
        let plain = classes(LanguageType::Php, "<?php f(\"a\");");
        let interpolated = classes(LanguageType::Php, "<?php f(\"a $b {$c}\");");
        assert_eq!(plain, interpolated);
        let template = classes(LanguageType::JavaScript, "f(`a ${b} c`);");
        assert_eq!(template, classes(LanguageType::JavaScript, "f('a');"));
        let dart = classes(LanguageType::Dart, "void f() { g('a $b ${c + 1}'); }");
        assert_eq!(dart, classes(LanguageType::Dart, "void f() { g('a'); }"));
    }

    #[test]
    fn rust_identifiers_and_literals_normalize_and_strings_stay_whole() {
        let a = classes(
            LanguageType::Rust,
            "fn f(x: &str) -> u8 { g(\"a\", 'c', 1, 2.5, true); x.len() as u8 }",
        );
        let b = classes(
            LanguageType::Rust,
            "fn h(y: &str) -> u8 { k(\"b\\n\", 'd', 7, 9.5, false); y.size() as u8 }",
        );
        assert_eq!(a, b);
    }

    #[test]
    fn python_literals_and_comments_are_normalized() {
        let a = classes(
            LanguageType::Python,
            "def f():\n    return g('a', 1, None, True)  # one\n",
        );
        let b = classes(
            LanguageType::Python,
            "def f():\n    return g(\"b\", 2.5, None, False)\n",
        );
        assert_eq!(a, b);
        let c = classes(
            LanguageType::Python,
            "def f():\n    return g('a', 1, 1, True)\n",
        );
        assert_ne!(a, c);
    }

    #[test]
    fn swift_literals_and_comments_are_normalized() {
        let a = classes(
            LanguageType::Swift,
            "func f() { g(\"a\", 1, nil, true) } // one\n",
        );
        let b = classes(
            LanguageType::Swift,
            "func f() { g(\"b\\(x)\", 0xFF, nil, false) }\n",
        );
        assert_eq!(a, b);
        let c = classes(LanguageType::Swift, "func f() { g(\"a\", 1, 1, true) }\n");
        assert_ne!(a, c);
    }

    #[test]
    fn comments_and_whitespace_are_dropped() {
        for (language, bare, noisy) in [
            (
                LanguageType::CSharp,
                "class A { void F() { G(1); } }",
                "class A {\n // note\n void F() { /* gone */ G( 1 ); }\n}",
            ),
            (
                LanguageType::TypeScript,
                "const a: number = f(1);",
                "const a: number = // why\n  f(1); /* x */",
            ),
            (
                LanguageType::Php,
                "<?php function f() { return 1; }",
                "<?php\n// c\n# d\nfunction f() { /** doc */ return 1; }",
            ),
            (
                LanguageType::Dart,
                "int f() { return g(1); }",
                "/// Docs.\nint f() {\n  // why\n  return g( 1 ); /* x */\n}",
            ),
            (
                LanguageType::Rust,
                "fn f() -> u8 { g(1) }",
                "/// Docs.\nfn f() -> u8 {\n  // why\n  g( 1 ) /* x */\n}",
            ),
        ] {
            assert_eq!(classes(language, bare), classes(language, noisy));
        }
    }
}
