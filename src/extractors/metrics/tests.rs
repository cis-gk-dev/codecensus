//! Unit tests of the Java measurements. Cognitive complexity expectations
//! follow the SonarSource white paper.

use super::java::Java;
use super::measure::{measure, FunctionMeasure, Measured};
use crate::extract::{Extractor, FileInput};
use crate::report::{FunctionKind, TypeKind};

fn parse(source: &str) -> Measured {
    measure(&Java, source).expect("parses")
}

/// The single function in a class wrapping `body` in `void m(boolean a, boolean b, boolean c)`.
fn body(body: &str) -> FunctionMeasure {
    let source = format!(
        "class T {{ void m(boolean a, boolean b, boolean c, int n, java.util.List<String> list) {{ {body} }} }}"
    );
    let mut measured = parse(&source);
    assert!(!measured.syntax_errors, "{source}");
    assert_eq!(measured.functions.len(), 1, "{source}");
    measured.functions.remove(0)
}

fn cognitive(source: &str) -> u64 {
    body(source).cognitive
}

#[test]
fn an_empty_method_is_the_baseline() {
    let f = body("");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 0));
}

#[test]
fn nested_ifs_pay_for_nesting() {
    let f = body("if (a) { if (b) { if (c) { n++; } } }");
    assert_eq!(f.cognitive, 1 + 2 + 3);
    assert_eq!(f.cyclomatic, 4);
    assert_eq!(f.max_nesting, 3);
}

#[test]
fn an_else_if_chain_is_flat() {
    let f = body("if (a) { n++; } else if (b) { n--; } else if (c) { n = 0; } else { n = 1; }");
    // if, else if, else if, else: one each.
    assert_eq!(f.cognitive, 4);
    assert_eq!(f.cyclomatic, 4);
    assert_eq!(f.max_nesting, 1);
}

#[test]
fn an_if_inside_an_else_if_is_nested_once() {
    let f = body("if (a) { n++; } else if (b) { if (c) { n--; } }");
    assert_eq!(f.cognitive, 1 + 1 + 2);
    assert_eq!(f.max_nesting, 2);
}

#[test]
fn an_if_inside_an_else_block_is_nested() {
    // `else { if }` is not an `else if`: the inner if pays for its nesting.
    assert_eq!(
        cognitive("if (a) { n++; } else { if (b) { n--; } }"),
        1 + 1 + 2
    );
}

#[test]
fn a_run_of_like_boolean_operators_counts_once() {
    assert_eq!(cognitive("boolean x = a && b && c;"), 1);
    assert_eq!(cognitive("boolean x = a || b || c;"), 1);
}

#[test]
fn each_change_of_boolean_operator_counts() {
    assert_eq!(cognitive("boolean x = a && b || c;"), 2);
    assert_eq!(cognitive("boolean x = a || b && c && a;"), 2);
    assert_eq!(cognitive("boolean x = a && b || c && a;"), 3);
}

#[test]
fn parentheses_keep_a_run_but_a_group_of_another_operator_counts() {
    assert_eq!(cognitive("boolean x = a && (b && c);"), 1);
    assert_eq!(cognitive("boolean x = a && (b || c) && a;"), 2);
    assert_eq!(cognitive("boolean x = !(a && b) && c;"), 2);
}

#[test]
fn boolean_operators_add_to_cyclomatic_each() {
    assert_eq!(body("boolean x = a && b && c;").cyclomatic, 3);
}

#[test]
fn other_binary_operators_add_nothing() {
    let f = body("n = n + 1 * 2 - 3 & 4 | 5;");
    assert_eq!((f.cognitive, f.cyclomatic), (0, 1));
}

#[test]
fn recursion_adds_one() {
    let source =
        "class T { int fact(int n) { if (n <= 1) { return 1; } return n * fact(n - 1); } }";
    let f = parse(source).functions.remove(0);
    assert_eq!(f.cognitive, 1 + 1);
}

#[test]
fn recursion_through_this_counts_and_a_call_on_another_object_does_not() {
    let this = "class T { void m() { this.m(); } }";
    assert_eq!(parse(this).functions[0].cognitive, 1);
    let other = "class T { void m(T t) { t.m(t); } }";
    assert_eq!(parse(other).functions[0].cognitive, 0);
    let different = "class T { void m() { n(); } void n() {} }";
    assert_eq!(parse(different).functions[0].cognitive, 0);
}

#[test]
fn a_lambda_adds_a_nesting_level_but_no_increment() {
    assert_eq!(cognitive("list.forEach(x -> { n++; });"), 0);
    let f = body("list.forEach(x -> { if (a) { n++; } });");
    assert_eq!(f.cognitive, 2);
    assert_eq!(f.cyclomatic, 2);
    // Lambdas are not structural blocks for nesting depth.
    assert_eq!(f.max_nesting, 1);
}

#[test]
fn a_lambda_in_a_lambda_nests_twice() {
    assert_eq!(
        cognitive("list.forEach(x -> list.forEach(y -> { if (a) { n++; } }));"),
        3
    );
}

#[test]
fn switch_counts_once_whatever_the_number_of_cases() {
    let old = body("switch (n) { case 1: n++; break; case 2: n--; break; default: n = 0; }");
    assert_eq!(old.cognitive, 1);
    // Two `case` labels, the default adds nothing.
    assert_eq!(old.cyclomatic, 3);
    assert_eq!(old.max_nesting, 1);

    let arrows = body("switch (n) { case 1 -> n++; case 2 -> n--; default -> n = 0; }");
    assert_eq!((arrows.cognitive, arrows.cyclomatic), (1, 3));
}

#[test]
fn a_switch_expression_counts_like_a_statement() {
    let f = body("int r = switch (n) { case 1 -> 10; case 2 -> 20; default -> 0; };");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 3, 1));
}

#[test]
fn an_if_inside_a_switch_is_nested() {
    assert_eq!(
        cognitive("switch (n) { case 1: if (a) { n++; } break; default: n = 0; }"),
        1 + 2
    );
}

#[test]
fn try_catch_counts_the_catch_and_nests_inside_it() {
    let f = body(
        "try { if (a) { n++; } } catch (RuntimeException e) { if (b) { n--; } } finally { n = 0; }",
    );
    // if in try (1) + catch (1) + if in catch (nesting 1: 2).
    assert_eq!(f.cognitive, 1 + 1 + 2);
    assert_eq!(f.cyclomatic, 4);
    // try deepens once; a catch body sits at the try body's depth.
    assert_eq!(f.max_nesting, 2);
}

#[test]
fn multiple_catch_clauses_each_count() {
    let f = body("try { n++; } catch (IllegalStateException e) { n--; } catch (RuntimeException e) { n = 0; }");
    assert_eq!((f.cognitive, f.cyclomatic), (2, 3));
}

#[test]
fn labeled_break_and_continue_count_but_plain_ones_do_not() {
    let labeled = body(
        "outer: for (int i = 0; i < n; i++) { for (int j = 0; j < n; j++) { if (a) { break outer; } } }",
    );
    // for 1, for 2, if 3, labeled break 1.
    assert_eq!(labeled.cognitive, 1 + 2 + 3 + 1);
    let plain =
        body("for (int i = 0; i < n; i++) { for (int j = 0; j < n; j++) { if (a) { break; } } }");
    assert_eq!(plain.cognitive, 1 + 2 + 3);
    let cont = body("outer: while (a) { while (b) { continue outer; } }");
    assert_eq!(cont.cognitive, 1 + 2 + 1);
}

#[test]
fn ternaries_nest() {
    assert_eq!(cognitive("n = a ? 1 : 2;"), 1);
    assert_eq!(cognitive("n = a ? (b ? 1 : 2) : 3;"), 1 + 2);
    assert_eq!(cognitive("if (a) { n = b ? 1 : 2; }"), 1 + 2);
}

#[test]
fn every_loop_form_counts() {
    assert_eq!(cognitive("for (int i = 0; i < n; i++) { n--; }"), 1);
    assert_eq!(cognitive("for (String s : list) { n--; }"), 1);
    assert_eq!(cognitive("while (a) { n--; }"), 1);
    assert_eq!(cognitive("do { n--; } while (a);"), 1);
}

#[test]
fn synchronized_deepens_but_adds_no_cognitive() {
    let f = body("synchronized (this) { if (a) { n++; } }");
    assert_eq!((f.cognitive, f.max_nesting), (1, 2));
}

#[test]
fn comments_and_string_contents_are_not_counted() {
    let plain = body("n++;");
    let noisy = body("/* if (a) { } */ n++; // && ||\n");
    assert_eq!(plain.cognitive, noisy.cognitive);
    assert_eq!(plain.halstead, noisy.halstead);
    let strings = body("String s = \"if (a) { b && c }\";");
    assert_eq!((strings.cognitive, strings.cyclomatic), (0, 1));
}

#[test]
fn halstead_counts_operators_and_operands_of_the_function_alone() {
    let f = parse("class T { int f(int a) { return a + 1; } }")
        .functions
        .remove(0);
    // Operators: int, int, (, {, return, +. Operands: f, a, a, 1.
    assert_eq!(f.halstead.total_operators, 6);
    assert_eq!(f.halstead.distinct_operators, 5);
    assert_eq!(f.halstead.total_operands, 4);
    assert_eq!(f.halstead.distinct_operands, 3);
}

#[test]
fn a_string_literal_is_one_operand() {
    let f = parse("class T { String f() { return \"a b c\"; } }")
        .functions
        .remove(0);
    let g = parse("class T { String f() { return \"x\"; } }")
        .functions
        .remove(0);
    assert_eq!(f.halstead, g.halstead);
}

#[test]
fn length_and_parameters_are_counted() {
    let source = "class T {\n  @Override\n  public int f(\n      int a,\n      final String... rest) {\n    return a;\n  }\n}";
    let f = parse(source).functions.remove(0);
    assert_eq!(f.length_lines, 6);
    assert_eq!(f.parameters, 2);
    assert_eq!(f.name, "T.f(int,String...)");
    assert_eq!(f.kind, FunctionKind::Method);
}

#[test]
fn overloads_get_distinct_names_and_constructors_are_functions() {
    let source = "class T { T() {} T(int a) {} void m(int a) {} void m(String a) {} }";
    let names: Vec<String> = parse(source)
        .functions
        .into_iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(names, ["T.T()", "T.T(int)", "T.m(int)", "T.m(String)"]);
}

#[test]
fn identical_names_in_one_file_are_made_unique() {
    let source = "class T { void m() { class L {} } void n() { class L {} } void k() { class L {} class L {} } }";
    let types: Vec<String> = parse(source).types.into_iter().map(|t| t.name).collect();
    assert_eq!(types, ["T", "T.m().L", "T.n().L", "T.k().L", "T.k().L#2"]);
}

#[test]
fn an_anonymous_class_method_is_its_own_function() {
    let source = "class T { void m(boolean a) { if (a) { } Runnable r = new Runnable() { public void run() { if (a) { if (a) { } } } }; } }";
    let measured = parse(source);
    let names: Vec<&str> = measured.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["T.m(boolean)", "T.m(boolean).<anonymous1>.run()"]);
    // The anonymous body's ifs are not added to the outer method.
    assert_eq!(measured.functions[0].cognitive, 1);
    assert_eq!(measured.functions[1].cognitive, 1 + 2);
    assert_eq!(measured.types.len(), 1);
}

#[test]
fn type_records_count_methods_and_fields() {
    let source = "class T { int a, b; static final String C = \"\"; T() {} void m() {} int n() { return 0; } class Inner { int x; } }";
    let measured = parse(source);
    let t = &measured.types[0];
    assert_eq!((t.name.as_str(), t.kind), ("T", TypeKind::Class));
    assert_eq!((t.methods, t.fields), (2, 3));
    let inner = &measured.types[1];
    assert_eq!((inner.name.as_str(), inner.fields), ("T.Inner", 1));
}

#[test]
fn interfaces_enums_records_and_annotations_are_types() {
    let source = "interface I { int K = 1; void a(); default void b() {} }\n\
                  enum E { X, Y; int f; void m() {} }\n\
                  record R(int p, String q) { static int z; void m() {} }\n\
                  @interface A { String v(); }";
    let measured = parse(source);
    let got: Vec<(&str, TypeKind, u64, u64)> = measured
        .types
        .iter()
        .map(|t| (t.name.as_str(), t.kind, t.methods, t.fields))
        .collect();
    assert_eq!(
        got,
        [
            ("I", TypeKind::Interface, 2, 1),
            ("E", TypeKind::Enum, 1, 1),
            ("R", TypeKind::Record, 1, 3),
            ("A", TypeKind::Annotation, 1, 0),
        ]
    );
}

#[test]
fn a_file_with_syntax_errors_is_flagged_and_still_measured() {
    let measured = parse("class T { void ok() { if (true) { } } void bad( { } }");
    assert!(measured.syntax_errors);
    assert!(!measured.functions.is_empty());
    assert!(!parse("class T {}").syntax_errors);
}

#[test]
fn garbage_does_not_panic() {
    for source in [
        "",
        "}}}{{{",
        "\u{0}\u{1}",
        "class",
        "@@@",
        "if (",
        "\"unterminated",
    ] {
        let _ = measure(&Java, source);
    }
}

#[test]
fn a_very_deep_expression_does_not_overflow_the_stack() {
    let terms = vec!["1"; 20_000].join(" + ");
    let source = format!("class T {{ int m() {{ return {terms}; }} }}");
    // Run on a small stack to prove the walk does not recurse.
    let handle = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || measure(&Java, &source).map(|m| m.functions.len()))
        .unwrap();
    assert_eq!(handle.join().unwrap(), Some(1));
}

#[test]
fn the_extractor_records_ids_only_when_the_privacy_level_has_them() {
    use super::MetricsExtractor;
    let file = FileInput::for_test("T.java", "class T { void m() {} }");
    let parsed = MetricsExtractor.extract(&file).unwrap();
    // `for_test` files are aggregate: measured, but with no identifiers.
    assert_eq!(parsed.functions.len(), 1);
    assert!(parsed.functions[0].0.is_none());
    assert!(parsed.types[0].0.is_none());
    assert!(!MetricsExtractor.has_syntax_errors(&parsed));
}

#[test]
fn a_condition_is_not_nested_inside_its_own_statement() {
    // if 1 + ternary 1, not 1 + 2.
    assert_eq!(cognitive("if (a ? b : c) { n++; }"), 2);
    assert_eq!(cognitive("while (a ? b : c) { n++; }"), 2);
    assert_eq!(cognitive("for (int i = 0; a ? b : c; i++) { n++; }"), 2);
    assert_eq!(cognitive("for (String s : a ? list : list) { n++; }"), 2);
    assert_eq!(cognitive("do { n++; } while (a ? b : c);"), 2);
    assert_eq!(cognitive("switch (a ? n : 0) { default: n++; }"), 2);
}

#[test]
fn an_else_if_condition_is_scored_like_an_if_condition_at_the_outer_level() {
    // if 1, else-if 1, ternary 1.
    assert_eq!(cognitive("if (a) { n++; } else if (b ? c : a) { n--; }"), 3);
    // Second else-if in a chain inside an outer if: if 1, if 2, else-if 1, ternary 2.
    assert_eq!(
        cognitive("if (a) { if (b) { n++; } else if (c) { n--; } else if (a ? b : c) { n = 0; } }"),
        1 + 2 + 1 + 1 + 2
    );
}

#[test]
fn a_lambda_in_a_condition_nests_from_the_outer_level() {
    // while 1, lambda nests to 1, ternary inside it 1 + 1.
    assert_eq!(
        cognitive("while (list.stream().anyMatch(x -> x > 0 ? true : false)) { n++; }"),
        1 + 2
    );
}

#[test]
fn the_body_of_a_structure_still_nests() {
    assert_eq!(cognitive("if (a) { n = b ? 1 : 2; }"), 1 + 2);
    assert_eq!(
        cognitive("if (a) { n++; } else if (b) { n = a ? 1 : 2; }"),
        1 + 1 + 2
    );
}

#[test]
fn typescript_declaration_files_are_not_measured() {
    let declaration = FileInput::for_test("types.d.ts", "export type * from './x';\n");
    assert!(!super::MetricsExtractor.wants(&declaration));
    let source = FileInput::for_test("types.ts", "export type * from './x';\n");
    assert!(super::MetricsExtractor.wants(&source));
}
