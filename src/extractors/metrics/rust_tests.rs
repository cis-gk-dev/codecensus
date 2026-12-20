//! Unit tests of the Rust measurements. Cognitive complexity expectations
//! follow the SonarSource white paper.

use super::measure::{measure, FunctionMeasure, Measured};
use super::rust::Rust;
use crate::report::{FunctionKind, TypeKind};

fn parse(source: &str) -> Measured {
    let measured = measure(&Rust, source).expect("parses");
    assert!(!measured.syntax_errors, "{source}");
    measured
}

/// The single function that wraps `body`.
fn body(body: &str) -> FunctionMeasure {
    let source = format!("fn m(a: i32, b: i32, c: i32, mut n: i32, list: &[i32]) {{ {body} }}");
    let mut measured = parse(&source);
    assert_eq!(measured.functions.len(), 1, "{source}");
    measured.functions.remove(0)
}

fn cognitive(source: &str) -> u64 {
    body(source).cognitive
}

fn function<'a>(measured: &'a Measured, name: &str) -> &'a FunctionMeasure {
    measured
        .functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no function {name}"))
}

#[test]
fn an_empty_function_is_the_baseline() {
    let f = body("");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 0));
}

#[test]
fn nested_ifs_pay_for_nesting() {
    let f = body("if a > 0 { if b > 0 { if c > 0 { n += 1; } } }");
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 2 + 3, 4, 3)
    );
}

#[test]
fn else_if_and_else_chains_are_flat() {
    let f = body(
        "if a > 0 { n += 1; } else if b > 0 { n -= 1; } else if c > 0 { n = 0; } else { n = 1; }",
    );
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (4, 4, 1));
}

#[test]
fn a_condition_is_not_nested_inside_its_own_statement() {
    // The inner `if` is scored at the outer level: 1 for the `if`, 1 for its
    // `else`, plus 1 for the `match`.
    assert_eq!(cognitive("match if a > 0 { 1 } else { 2 } { _ => {} }"), 3);
    assert_eq!(
        cognitive("while if a > 0 { true } else { false } { n += 1; }"),
        3
    );
}

#[test]
fn an_else_if_condition_is_scored_at_the_outer_level() {
    assert_eq!(
        cognitive("if a > 0 { n += 1; } else if if b > 0 { true } else { false } { n -= 1; }"),
        4
    );
}

#[test]
fn if_let_and_while_let_are_decisions() {
    let f = body("if let Some(x) = list.first() { n += x; }");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 2));
    let f = body("let mut it = list.iter(); while let Some(x) = it.next() { n += x; }");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 2));
}

#[test]
fn a_let_chain_counts_each_and() {
    let f = body("if let Some(x) = list.first() && *x > 0 && a > 0 { n += 1; }");
    assert_eq!((f.cognitive, f.cyclomatic), (2, 4));
}

#[test]
fn match_arms_count_except_an_unguarded_wildcard() {
    let f = body("match a { 1 => n += 1, 2 => n += 2, _ => n = 0 }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 3, 1));
    let f = body("match a { 1 => n += 1, 2 => n += 2 }");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 3));
    let f = body("match a { 1 => n += 1, _ if b > 0 => n += 2, _ => n = 0 }");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 3));
}

#[test]
fn a_match_arm_body_nests() {
    let f = body("match a { 1 => { if b > 0 { n += 1; } } _ => {} }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1 + 2, 3, 2));
}

#[test]
fn loops_nest_and_a_bare_loop_adds_no_branch() {
    let f = body("for i in 0..n { while a > 0 { loop { break; } } }");
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 2 + 3, 3, 3)
    );
}

#[test]
fn the_question_mark_is_a_branch_but_costs_no_cognitive_point() {
    let f = body("n = f(a)?.g(b)?;");
    assert_eq!((f.cognitive, f.cyclomatic), (0, 3));
}

#[test]
fn boolean_operators_count_one_per_run() {
    let f = body("if a > 0 && b > 0 && c > 0 { n += 1; }");
    assert_eq!((f.cognitive, f.cyclomatic), (2, 4));
    let f = body("if a > 0 && b > 0 || c > 0 && n > 0 { n += 1; }");
    assert_eq!((f.cognitive, f.cyclomatic), (4, 5));
    let f = body("if a > 0 && (b > 0 && c > 0) { n += 1; }");
    assert_eq!((f.cognitive, f.cyclomatic), (2, 4));
}

#[test]
fn a_labeled_jump_costs_one_more() {
    let f = body("'o: for i in 0..n { for j in 0..n { if i == j { break 'o; } } }");
    assert_eq!(f.cognitive, 1 + 2 + 3 + 1);
    assert_eq!(cognitive("for i in 0..n { if i == 1 { break; } }"), 3);
}

#[test]
fn a_closure_in_a_function_nests_but_is_not_a_function() {
    let f = body("let f = |x: i32| { if x > 0 { 1 } else { 2 } }; n = f(a);");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (2 + 1, 2, 1));
}

#[test]
fn a_closure_outside_any_function_is_an_anonymous_function() {
    let measured = parse("const F: fn(i32) -> i32 = |x| if x > 0 { x } else { 0 };");
    assert_eq!(measured.functions.len(), 1);
    let f = &measured.functions[0];
    assert_eq!(f.name, "<anonymous>");
    assert_eq!((f.parameters, f.cyclomatic, f.cognitive), (1, 2, 2));
}

#[test]
fn recursion_is_a_call_to_the_own_name() {
    let measured = parse(
        "fn fact(n: u64) -> u64 { if n == 0 { 1 } else { n * fact(n - 1) } }
         struct W;
         impl W {
             fn walk(&self, n: u64) { self.walk(n); Self::walk(self, n); other(n); }
         }",
    );
    assert_eq!(function(&measured, "fact").cognitive, 3);
    assert_eq!(function(&measured, "W.walk").cognitive, 2);
}

#[test]
fn macro_arguments_are_not_parsed_so_decisions_in_them_count_nothing() {
    let f = body("assert!(a > 0 && b > 0); println!(\"{}\", if a > 0 { 1 } else { 2 });");
    assert_eq!((f.cognitive, f.cyclomatic), (0, 1));
}

#[test]
fn unsafe_and_async_blocks_add_nothing() {
    let f = body("unsafe { n += 1; } let _ = async { n += 1; };");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 0));
}

#[test]
fn methods_are_named_under_their_type_and_parameters_exclude_self() {
    let measured = parse(
        "struct Foo { a: i32, b: i32 }
         impl Foo {
             pub fn new(a: i32, b: i32) -> Self { Foo { a, b } }
             fn sum(&self, extra: i32) -> i32 { self.a + self.b + extra }
         }
         impl std::fmt::Display for Foo {
             fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { Ok(()) }
         }
         fn free(a: i32) {}",
    );
    let new = function(&measured, "Foo.new");
    assert_eq!((new.kind, new.parameters), (FunctionKind::Method, 2));
    assert_eq!(function(&measured, "Foo.sum").parameters, 1);
    let fmt = function(&measured, "Foo as Display.fmt");
    assert_eq!((fmt.kind, fmt.parameters), (FunctionKind::Method, 1));
    assert_eq!(function(&measured, "free").kind, FunctionKind::Function);
}

#[test]
fn trait_methods_with_and_without_bodies_are_functions() {
    let measured = parse("trait T { fn a(&self); fn b(&self) { if true {} } }");
    assert_eq!(measured.functions.len(), 2);
    assert_eq!(function(&measured, "T.a").kind, FunctionKind::Method);
    assert_eq!(function(&measured, "T.b").cyclomatic, 2);
    assert_eq!(measured.types[0].methods, 2);
}

#[test]
fn nested_functions_and_modules_are_separate_and_named() {
    let measured = parse(
        "mod util { pub fn f() { fn inner() { if true {} } } }
         mod other { pub fn f() {} }
         mod declared_elsewhere;",
    );
    assert_eq!(function(&measured, "util.f").cyclomatic, 1);
    assert_eq!(function(&measured, "util.f.inner").cyclomatic, 2);
    assert_eq!(
        function(&measured, "util.f.inner").kind,
        FunctionKind::Function
    );
    assert_eq!(function(&measured, "other.f").cyclomatic, 1);
}

#[test]
fn cfg_variants_of_one_function_stay_unique() {
    let measured = parse("#[cfg(unix)] fn p() {} #[cfg(windows)] fn p() {}");
    let names: Vec<_> = measured.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["p", "p#2"]);
}

#[test]
fn types_count_fields_and_the_methods_of_their_impls() {
    let measured = parse(
        "impl Early { fn a(&self) {} }
         struct Early;
         pub struct Named<'a, T> { x: &'a T, pub y: u8, z: u8 }
         struct Tuple(u8, pub String);
         union U { i: u32, f: f32 }
         enum E { A, B(u8), C { x: u8 } }
         trait Tr { fn a(&self); fn b(&self) {} const K: u8; }
         impl<T> Named<'_, T> { fn x(&self) {} fn y(&self) {} }
         impl Tr for Named<'_, u8> { fn a(&self) {} }
         mod inner { pub struct Early; impl Early { fn z(&self) {} fn w(&self) {} } }",
    );
    let types: Vec<_> = measured
        .types
        .iter()
        .map(|t| (t.name.as_str(), t.kind, t.methods, t.fields))
        .collect();
    assert_eq!(
        types,
        [
            ("Early", TypeKind::Struct, 1, 0),
            ("Named", TypeKind::Struct, 3, 3),
            ("Tuple", TypeKind::Struct, 0, 2),
            ("U", TypeKind::Struct, 0, 2),
            ("E", TypeKind::Enum, 0, 0),
            ("Tr", TypeKind::Trait, 2, 0),
            ("inner.Early", TypeKind::Struct, 2, 0),
        ]
    );
}

#[test]
fn comments_add_no_tokens() {
    let plain = body("");
    let commented = body("// line\n /* block */ /// doc\n //! inner\n");
    assert_eq!(plain.halstead, commented.halstead);
}

#[test]
fn halstead_counts_tokens_of_the_function_alone() {
    let measured = parse("fn outer(a: i32) { fn inner(b: i32) { let s = \"x y\"; } let t = 'c'; }");
    let outer = function(&measured, "outer");
    let inner = function(&measured, "outer.inner");
    assert!(inner.halstead.total_operands >= 3);
    assert!(outer.halstead.total_operands >= 3);
    assert!(outer.halstead.distinct_operands < 8);
}

#[test]
fn syntax_errors_are_reported() {
    let measured = measure(&Rust, "fn broken( { ").expect("parses");
    assert!(measured.syntax_errors);
}
