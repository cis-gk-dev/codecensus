//! Unit tests of the Kotlin measurements. Cognitive complexity expectations
//! follow the SonarSource white paper.

use super::kotlin::Kotlin;
use super::measure::{measure, FunctionMeasure, Measured};
use crate::report::{FunctionKind, TypeKind};

fn parse(source: &str) -> Measured {
    let measured = measure(&Kotlin, source).expect("parses");
    assert!(!measured.syntax_errors, "{source}");
    measured
}

/// The single function of a class wrapping `body` in a method.
fn body(body: &str) -> FunctionMeasure {
    let source = format!(
        "class T {{\n fun m(a: Boolean, b: Boolean, c: Boolean, n: Int, list: List<Int>) {{\n{body}\n }}\n}}\n"
    );
    let mut measured = parse(&source);
    assert_eq!(measured.functions.len(), 1, "{source}");
    measured.functions.remove(0)
}

fn function<'a>(measured: &'a Measured, name: &str) -> &'a FunctionMeasure {
    measured
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no function {name}"))
}

#[test]
fn an_empty_method_is_the_baseline() {
    let f = body("");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 0));
}

#[test]
fn if_else_if_else_chain() {
    let f = body("if (a) { n } else if (b) { n } else { n }");
    assert_eq!((f.cyclomatic, f.cognitive, f.max_nesting), (3, 3, 1));
}

#[test]
fn nested_if_costs_the_nesting_level() {
    let f = body("if (a) { if (b) { n } }");
    assert_eq!((f.cyclomatic, f.cognitive, f.max_nesting), (3, 3, 2));
}

#[test]
fn when_counts_each_entry_but_else_and_costs_one() {
    let f = body("when (n) { 1 -> n; 2, 3 -> n; else -> n }");
    assert_eq!((f.cyclomatic, f.cognitive, f.max_nesting), (3, 1, 1));
    let f = body("when { a -> n; b -> n }");
    assert_eq!((f.cyclomatic, f.cognitive), (3, 1));
}

#[test]
fn loops_catch_elvis_and_boolean_operators() {
    let f = body("for (x in list) { while (a) { n } }");
    assert_eq!((f.cyclomatic, f.cognitive, f.max_nesting), (3, 3, 2));
    let f = body("try { n } catch (e: Exception) { n } finally { n }");
    assert_eq!((f.cyclomatic, f.cognitive, f.max_nesting), (2, 1, 1));
    let f = body("val x = list.firstOrNull() ?: 0");
    assert_eq!((f.cyclomatic, f.cognitive), (2, 0));
    let f = body("val x = a && b && c || a");
    assert_eq!((f.cyclomatic, f.cognitive), (4, 2));
}

#[test]
fn a_lambda_nests_but_is_not_a_function() {
    let f = body("list.forEach { x -> if (a) { n } }");
    assert_eq!((f.cyclomatic, f.cognitive, f.max_nesting), (2, 2, 1));
}

#[test]
fn a_labeled_jump_adds_one() {
    let f = body("outer@ for (x in list) {\n for (y in list) {\n break@outer\n }\n }");
    assert_eq!((f.cyclomatic, f.cognitive), (3, 4));
}

#[test]
fn recursion_adds_one() {
    let f = body("m(a, b, c, n, list)");
    assert_eq!(f.cognitive, 1);
    let f = body("this.m(a, b, c, n, list)");
    assert_eq!(f.cognitive, 1);
}

#[test]
fn functions_have_kinds_names_and_signatures() {
    let measured = parse(
        "package p\n\
         fun top(a: Int, b: List<String>) { fun local() {} }\n\
         class C(val x: Int, y: Int) {\n\
           var p: Int = 0\n\
             get() = field\n\
             set(v) { field = v }\n\
           val q = 1\n\
           init { println() }\n\
           constructor(s: String) : this(1, 2)\n\
           fun m(): Int = 1\n\
           fun m(s: String): Int = 2\n\
           companion object {\n\
             fun make() = C(1, 2)\n\
           }\n\
         }\n\
         val handler = { n: Int -> n }\n",
    );
    let kinds: Vec<(String, FunctionKind)> = measured
        .functions
        .iter()
        .map(|f| (f.name.clone(), f.kind))
        .collect();
    for (name, kind) in [
        ("top(Int,List<String>)", FunctionKind::Function),
        ("top(Int,List<String>).local()", FunctionKind::Function),
        ("C.p.get", FunctionKind::Accessor),
        ("C.p.set", FunctionKind::Accessor),
        ("C.init", FunctionKind::Constructor),
        ("C.constructor(String)", FunctionKind::Constructor),
        ("C.m()", FunctionKind::Method),
        ("C.m(String)", FunctionKind::Method),
        ("C.Companion.make()", FunctionKind::Method),
        ("<anonymous>", FunctionKind::Function),
    ] {
        assert!(
            kinds.contains(&(name.to_string(), kind)),
            "{name}: {kinds:?}"
        );
    }
    assert_eq!(function(&measured, "top(Int,List<String>)").parameters, 2);
    assert_eq!(function(&measured, "<anonymous>").parameters, 1);
}

#[test]
fn types_have_kinds_methods_and_fields() {
    let measured = parse(
        "interface I {\n fun a()\n fun b() {}\n}\n\
         enum class E {\n A, B;\n fun f() {}\n}\n\
         annotation class An\n\
         data class D(val x: Int, val y: Int, z: Int) {\n val w = 1\n fun g() {}\n}\n\
         object O {\n val k = 1\n}\n\
         class H {\n companion object Named {\n fun n() {}\n }\n}\n",
    );
    let find = |name: &str| {
        measured
            .types
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no type {name}"))
    };
    assert_eq!(
        (find("I").kind, find("I").methods),
        (TypeKind::Interface, 2)
    );
    assert_eq!((find("E").kind, find("E").methods), (TypeKind::Enum, 1));
    assert_eq!(find("An").kind, TypeKind::Annotation);
    assert_eq!(
        (find("D").kind, find("D").methods, find("D").fields),
        (TypeKind::Class, 1, 3)
    );
    assert_eq!((find("O").kind, find("O").fields), (TypeKind::Object, 1));
    assert_eq!(find("H.Named").kind, TypeKind::Object);
}
