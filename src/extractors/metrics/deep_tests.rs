//! Deeply nested input, one shape per test: a generated file must be measured
//! in time linear in its syntax tree. A classifier that asks tree-sitter for a
//! node's parent pays the node's depth, so on these inputs it took minutes
//! (a Dart `if` nested 16,000 deep took 48 s); linear, each takes well under a
//! second. The numbers are checked too, so a shortcut that skips the deep
//! part cannot pass.

use std::time::{Duration, Instant};

use super::csharp::CSharp;
use super::dart::Dart;
use super::ecma::{Dialect, Ecma};
use super::java::Java;
use super::kotlin::Kotlin;
use super::measure::{measure, Syntax};
use super::php::Php;
use super::python::Python;
use super::rust::Rust;
use super::swift::Swift;

/// Terms, nesting levels or chain links in each input.
const N: u64 = 30_000;

/// Generous for a linear walk on a loaded machine, far below the quadratic one.
const BUDGET: Duration = Duration::from_secs(5);

/// `n` copies of `line`, one per line, so no line comes near 80 columns.
fn lines(line: &str) -> String {
    format!("{line}\n").repeat(N as usize)
}

/// Measures `source`, which holds one function, and checks its
/// `(cyclomatic, cognitive, max nesting)` and the time it took.
fn assert_measured(syntax: &dyn Syntax, source: &str, expected: (u64, u64, u64)) {
    let started = Instant::now();
    let measured = measure(syntax, source).expect("parses");
    let took = started.elapsed();
    assert!(!measured.syntax_errors);
    assert_eq!(measured.functions.len(), 1);
    let f = &measured.functions[0];
    assert_eq!((f.cyclomatic, f.cognitive, f.max_nesting), expected);
    assert!(took < BUDGET, "took {took:?}");
}

/// `1 + 2 + ... + N`: the cognitive cost of `if`s nested `N` deep.
const NESTED_IFS: u64 = N * (N + 1) / 2;

const JS: Ecma = Ecma(Dialect::JavaScript);

#[test]
fn a_long_dart_boolean_chain() {
    let source = format!("bool f(bool a) {{\nreturn a\n{};\n}}\n", lines("&& a"));
    assert_measured(&Dart, &source, (N + 1, 1, 0));
}

#[test]
fn deeply_nested_dart_ifs() {
    let source = format!("void f(bool a) {{\n{}{}}}\n", lines("if (a) {"), lines("}"));
    assert_measured(&Dart, &source, (N + 1, NESTED_IFS, N));
}

#[test]
fn a_long_dart_else_if_chain() {
    let source = format!(
        "void f(bool a) {{\nif (a) {{\n}}{}}}\n",
        lines(" else if (a) {\n}")
    );
    assert_measured(&Dart, &source, (N + 2, N + 1, 1));
}

#[test]
fn deeply_nested_dart_blocks() {
    let source = format!(
        "void f(bool a) {{\n{}a ? 1 : 0;\n{}}}\n",
        lines("{"),
        lines("}")
    );
    assert_measured(&Dart, &source, (2, 1, 0));
}

#[test]
fn deeply_nested_dart_closures() {
    // Each closure nests its body one cognitive level deeper.
    let source = format!(
        "void f(bool a) {{\nvar g =\n{}a ? 1 : 0;\n}}\n",
        lines("() =>")
    );
    assert_measured(&Dart, &source, (2, N + 1, 0));
}

#[test]
fn deeply_nested_dart_handlers() {
    // Every `on` handler of a `try` is a decision, and its body nests.
    let source = format!(
        "void f() {{\n{}{}}}\n",
        lines("try {"),
        lines("} on E {\n}")
    );
    assert_measured(&Dart, &source, (N + 1, N, N));
}

#[test]
fn a_long_swift_boolean_chain() {
    let source = format!(
        "func f(_ a: Bool) -> Bool {{\nreturn a\n{}}}\n",
        lines("&& a")
    );
    assert_measured(&Swift, &source, (N + 1, 1, 0));
}

#[test]
fn deeply_nested_swift_ifs() {
    let source = format!(
        "func f(_ a: Bool) {{\n{}{}}}\n",
        lines("if a {"),
        lines("}")
    );
    assert_measured(&Swift, &source, (N + 1, NESTED_IFS, N));
}

#[test]
fn deeply_nested_swift_closures() {
    // Each closure nests its body one cognitive level deeper.
    let source = format!(
        "func f(_ a: Bool) {{\nlet g =\n{}a ? 1 : 0\n{}}}\n",
        lines("{ () in"),
        lines("}")
    );
    assert_measured(&Swift, &source, (2, N + 1, 0));
}

#[test]
fn a_long_swift_optional_chain() {
    let source = format!("func f(_ a: Foo?) {{\nlet x = a?\n{}}}\n", lines(".b()?"));
    assert_measured(&Swift, &source, (1, 0, 0));
}

#[test]
fn a_long_javascript_boolean_chain() {
    let source = format!("function f(a) {{\nreturn a\n{};\n}}\n", lines("&& a"));
    assert_measured(&JS, &source, (N + 1, 1, 0));
}

#[test]
fn deeply_nested_javascript_ifs() {
    let source = format!("function f(a) {{\n{}{}}}\n", lines("if (a) {"), lines("}"));
    assert_measured(&JS, &source, (N + 1, NESTED_IFS, N));
}

#[test]
fn deeply_nested_javascript_arrows() {
    let source = format!(
        "function f(a) {{\nreturn (\n{}a ? 1 : 0);\n}}\n",
        lines("() =>")
    );
    assert_measured(&JS, &source, (2, N + 1, 0));
}

#[test]
fn a_long_java_boolean_chain() {
    let source = format!(
        "class A {{\nboolean f(boolean a) {{\nreturn a\n{};\n}}\n}}\n",
        lines("&& a")
    );
    assert_measured(&Java, &source, (N + 1, 1, 0));
}

#[test]
fn deeply_nested_java_ifs() {
    let source = format!(
        "class A {{\nvoid f(boolean a) {{\n{}{}}}\n}}\n",
        lines("if (a) {"),
        lines("}")
    );
    assert_measured(&Java, &source, (N + 1, NESTED_IFS, N));
}

#[test]
fn a_long_java_else_if_chain() {
    let source = format!(
        "class A {{\nvoid f(boolean a) {{\nif (a) {{\n}}{}}}\n}}\n",
        lines(" else if (a) {\n}")
    );
    assert_measured(&Java, &source, (N + 2, N + 1, 1));
}

#[test]
fn deeply_nested_csharp_ifs() {
    let source = format!(
        "class A {{\nvoid F(bool a) {{\n{}{}}}\n}}\n",
        lines("if (a) {"),
        lines("}")
    );
    assert_measured(&CSharp, &source, (N + 1, NESTED_IFS, N));
}

#[test]
fn a_long_php_boolean_chain() {
    let source = format!(
        "<?php\nfunction f($a) {{\nreturn $a\n{};\n}}\n",
        lines("&& $a")
    );
    assert_measured(&Php, &source, (N + 1, 1, 0));
}

#[test]
fn deeply_nested_php_arrow_functions() {
    let source = format!(
        "<?php\nfunction f($a) {{\nreturn\n{}$a ? 1 : 0;\n}}\n",
        lines("fn() =>")
    );
    assert_measured(&Php, &source, (2, N + 1, 0));
}

#[test]
fn a_long_dart_method_chain() {
    // Each call's receiver is the whole chain before it: reading its text
    // to look for `this` was quadratic.
    let source = format!("void f() {{\nvar x = a\n{};\n}}\n", lines(".m()"));
    assert_measured(&Dart, &source, (1, 0, 0));
}

#[test]
fn a_long_dart_cascade() {
    // A cascade is one node with `N` children in a flat list.
    let source = format!("void f() {{\na\n{};\n}}\n", lines("..m()"));
    assert_measured(&Dart, &source, (1, 0, 0));
}

#[test]
fn deeply_nested_dart_functions_keep_names_short() {
    // Each scope's name held every enclosing name, so memory grew with the
    // square of the depth.
    let source = format!("{}{}", lines("void g() {"), lines("}"));
    let started = Instant::now();
    let measured = measure(&Dart, &source).expect("parses");
    assert!(started.elapsed() < BUDGET);
    assert_eq!(measured.functions.len(), N as usize);
    let longest = measured
        .functions
        .iter()
        .map(|f| f.name.len())
        .max()
        .unwrap();
    assert!(longest < 200, "longest name {longest} bytes");
    let mut names: Vec<&str> = measured.functions.iter().map(|f| f.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), N as usize, "names stay unique");
}

#[test]
fn a_long_kotlin_boolean_chain() {
    let source = format!(
        "fun f(a: Boolean): Boolean {{\nreturn a\n{}\n}}\n",
        lines("&& a")
    );
    assert_measured(&Kotlin, &source, (N + 1, 1, 0));
}

#[test]
fn deeply_nested_kotlin_ifs() {
    let source = format!(
        "fun f(a: Boolean) {{\n{}{}}}\n",
        lines("if (a) {"),
        lines("}")
    );
    assert_measured(&Kotlin, &source, (N + 1, NESTED_IFS, N));
}

#[test]
fn a_long_kotlin_else_if_chain() {
    let source = format!(
        "fun f(a: Boolean) {{\nif (a) {{\n}}{}}}\n",
        lines(" else if (a) {\n}")
    );
    assert_measured(&Kotlin, &source, (N + 2, N + 1, 1));
}

#[test]
fn deeply_nested_kotlin_lambdas() {
    // Each lambda nests its body one cognitive level deeper.
    let source = format!(
        "fun f(a: Boolean) {{\n{}if (a) 1 else 2\n{}}}\n",
        lines("g {"),
        lines("}")
    );
    assert_measured(&Kotlin, &source, (2, N + 2, 1));
}

#[test]
fn a_long_kotlin_call_chain() {
    // Each call's receiver is the whole chain before it.
    let source = format!("fun f() {{\nval x = a\n{}\n}}\n", lines(".m()"));
    assert_measured(&Kotlin, &source, (1, 0, 0));
}

#[test]
fn a_long_rust_boolean_chain() {
    let source = format!("fn f(a: bool) -> bool {{\na\n{}}}\n", lines("&& a"));
    assert_measured(&Rust, &source, (N + 1, 1, 0));
}

#[test]
fn deeply_nested_rust_ifs() {
    let source = format!("fn f(a: bool) {{\n{}{}}}\n", lines("if a {"), lines("}"));
    assert_measured(&Rust, &source, (N + 1, NESTED_IFS, N));
}

#[test]
fn a_long_rust_else_if_chain() {
    let source = format!(
        "fn f(a: bool) {{\nif a {{\n}}{}}}\n",
        lines(" else if a {\n}")
    );
    assert_measured(&Rust, &source, (N + 2, N + 1, 1));
}

#[test]
fn deeply_nested_rust_blocks() {
    let source = format!(
        "fn f(a: bool) {{\n{}if a {{ 1 }} else {{ 0 }};\n{}}}\n",
        lines("{"),
        lines("}")
    );
    assert_measured(&Rust, &source, (2, 2, 1));
}

#[test]
fn deeply_nested_rust_closures() {
    // Each closure nests its body one cognitive level deeper.
    let source = format!(
        "fn f(a: bool) {{\nlet g =\n{}if a {{ 1 }} else {{ 0 }};\n}}\n",
        lines("||")
    );
    assert_measured(&Rust, &source, (2, N + 2, 1));
}

#[test]
fn deeply_nested_rust_matches() {
    let source = format!(
        "fn f(a: i32) {{\n{}{}}}\n",
        lines("match a { 1 => {"),
        lines("} _ => {} }")
    );
    assert_measured(&Rust, &source, (N + 1, NESTED_IFS, N));
}

#[test]
fn a_long_rust_method_chain() {
    let source = format!("fn f() {{\nlet x = a\n{};\n}}\n", lines(".m()"));
    assert_measured(&Rust, &source, (1, 0, 0));
}

#[test]
fn a_long_rust_question_mark_chain() {
    let source = format!("fn f() {{\nlet x = a\n{};\n}}\n", lines(".m()?"));
    assert_measured(&Rust, &source, (N + 1, 0, 0));
}

#[test]
fn deeply_nested_rust_functions_keep_names_short() {
    let source = format!("{}{}", lines("fn g() {"), lines("}"));
    let started = Instant::now();
    let measured = measure(&Rust, &source).expect("parses");
    assert!(started.elapsed() < BUDGET);
    assert_eq!(measured.functions.len(), N as usize);
}

/// Levels of nesting that Python writes with indentation. tree-sitter-python
/// keeps indentation in a 1 KiB scanner state, so it stops parsing at about 510
/// levels; deeper input is a syntax error, not a stack problem.
const INDENTED: u64 = 500;

/// `INDENTED` lines, the `i`th indented `base + i` spaces, each `line`.
fn indented(base: usize, line: &str) -> String {
    (0..INDENTED as usize)
        .map(|i| format!("{}{line}\n", " ".repeat(base + i)))
        .collect()
}

#[test]
fn a_long_python_boolean_chain() {
    let source = format!("def f(a):\n return (a\n{})\n", lines("and a"));
    assert_measured(&Python, &source, (N + 1, 1, 0));
}

#[test]
fn deeply_nested_python_ifs() {
    let source = format!(
        "def f(a):\n{}{}pass\n",
        indented(1, "if a:"),
        " ".repeat(INDENTED as usize + 1)
    );
    assert_measured(
        &Python,
        &source,
        (INDENTED + 1, INDENTED * (INDENTED + 1) / 2, INDENTED),
    );
}

#[test]
fn a_long_python_elif_chain() {
    let source = format!("def f(a):\n if a:\n  pass\n{}", lines(" elif a:\n  pass"));
    assert_measured(&Python, &source, (N + 2, N + 1, 1));
}

#[test]
fn a_long_python_except_chain() {
    let source = format!("def f(a):\n try:\n  pass\n{}", lines(" except E:\n  pass"));
    assert_measured(&Python, &source, (N + 1, N, 1));
}

#[test]
fn deeply_nested_python_lambdas() {
    // Each lambda nests its body one cognitive level deeper.
    let source = format!(
        "def f(a):\n return {}(1 if a else 2)\n",
        "lambda: ".repeat(N as usize)
    );
    assert_measured(&Python, &source, (2, N + 1, 0));
}

#[test]
fn deeply_nested_python_conditional_expressions() {
    let source = format!(
        "def f(a):\n return {}a{}\n",
        "a if a else (".repeat(N as usize),
        ")".repeat(N as usize)
    );
    assert_measured(&Python, &source, (N + 1, NESTED_IFS, 0));
}

#[test]
fn a_long_python_method_chain() {
    // Each call's receiver is the whole chain before it.
    let source = format!("def f(a):\n return (a\n{})\n", lines(".m()"));
    assert_measured(&Python, &source, (1, 0, 0));
}

#[test]
fn deeply_nested_python_functions_keep_names_short() {
    let source = format!(
        "{}{}pass\n",
        indented(0, "def g():"),
        " ".repeat(INDENTED as usize)
    );
    let started = Instant::now();
    let measured = measure(&Python, &source).expect("parses");
    assert!(started.elapsed() < BUDGET);
    assert_eq!(measured.functions.len(), INDENTED as usize);
    let longest = measured
        .functions
        .iter()
        .map(|f| f.name.len())
        .max()
        .unwrap();
    assert!(longest < 200, "longest name {longest} bytes");
}
