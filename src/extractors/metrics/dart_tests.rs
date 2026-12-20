//! Unit tests of the Dart measurements. Cognitive complexity expectations
//! follow the SonarSource white paper.

use super::dart::Dart;
use super::measure::{measure, FunctionMeasure, Measured};
use crate::report::{FunctionKind, TypeKind};

fn parse(source: &str) -> Measured {
    let measured = measure(&Dart, source).expect("parses");
    assert!(!measured.syntax_errors, "{source}");
    measured
}

/// The single function of a class wrapping `body` in a method.
fn body(body: &str) -> FunctionMeasure {
    let source =
        format!("class T {{ void m(int a, int b, int c, int n, List<int> list) {{ {body} }} }}");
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
fn an_empty_method_is_the_baseline() {
    let f = body("");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 0));
}

#[test]
fn nested_ifs_pay_for_nesting() {
    let f = body("if (a > 0) { if (b > 0) { if (c > 0) { n++; } } }");
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 2 + 3, 4, 3)
    );
}

#[test]
fn else_if_and_else_chains_are_flat() {
    let f = body(
        "if (a > 0) { n++; } else if (b > 0) { n--; } else if (c > 0) { n = 0; } else { n = 1; }",
    );
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (4, 4, 1));
}

#[test]
fn a_condition_is_not_nested_inside_its_own_statement() {
    assert_eq!(cognitive("if (a > 0 ? true : false) { n++; }"), 2);
    assert_eq!(cognitive("while (a > 0 ? true : false) { n++; }"), 2);
    assert_eq!(
        cognitive("for (var i = 0; a > 0 ? true : false; i++) { n++; }"),
        2
    );
    assert_eq!(cognitive("for (var x in a > 0 ? list : list) { n++; }"), 2);
    assert_eq!(cognitive("do { n++; } while (a > 0 ? true : false);"), 2);
    assert_eq!(cognitive("switch (a > 0 ? n : 0) { default: n++; }"), 2);
    assert_eq!(
        cognitive("var r = switch (a > 0 ? n : 0) { 1 => 10, _ => 0 };"),
        2
    );
}

#[test]
fn an_else_if_condition_is_scored_at_the_outer_level() {
    assert_eq!(
        cognitive("if (a > 0) { n++; } else if (b > 0 ? true : false) { n--; }"),
        3
    );
    assert_eq!(
        cognitive(
            "if (a > 0) { if (b > 0) { n++; } else if (c > 0) { n--; } else if (a > 0 ? true : false) { n = 0; } }"
        ),
        1 + 2 + 1 + 1 + 2
    );
}

#[test]
fn boolean_runs_count_once_and_changes_of_operator_count() {
    assert_eq!(cognitive("var x = a > 0 && b > 0 && c > 0;"), 1);
    assert_eq!(cognitive("var x = a > 0 && b > 0 || c > 0;"), 2);
    assert_eq!(cognitive("var x = a > 0 && (b > 0 || c > 0) && a > 0;"), 2);
    assert_eq!(body("var x = a > 0 && b > 0 && c > 0;").cyclomatic, 3);
}

#[test]
fn null_aware_operators_add_nothing() {
    let f = body("int? x; var y = x ?? 1; x ??= 2; var z = x?.abs(); var w = x!;");
    assert_eq!((f.cognitive, f.cyclomatic), (0, 1));
}

#[test]
fn a_ternary_pays_for_nesting_but_adds_no_depth() {
    let f = body("if (a > 0) { var x = b > 0 ? 1 : 2; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (3, 3, 1));
}

#[test]
fn a_switch_counts_once_and_each_case_adds_cyclomatic() {
    let f = body("switch (n) { case 1: case 2: n++; break; case 3: break; default: break; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 4, 1));
}

#[test]
fn a_switch_expression_counts_once_and_each_arm_but_the_wildcard_adds_cyclomatic() {
    let f = body("var r = switch (n) { 1 || 2 => 'a', 3 when a > 0 => 'b', _ => 'c' };");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 3, 1));
}

#[test]
fn loops_and_handlers_follow_the_shared_rules() {
    let f = body(
        "for (var x in list) { while (a > 0) { n++; } } \
         try { n++; } on FormatException catch (e) { if (a > 0) { n--; } } finally { n = 0; }",
    );
    // for-in 1, while 2, handler 1, if 1 + 1 in the handler.
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 2 + 1 + 2, 5, 2)
    );
}

#[test]
fn every_handler_form_is_a_decision() {
    let f = body("try { n++; } on A { n--; } on B catch (e) { n = 1; } catch (e, s) { n = 2; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (3, 4, 1));
}

#[test]
fn a_try_with_only_a_finally_adds_depth_and_no_decision() {
    let f = body("try { n++; } finally { n = 0; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 1));
}

#[test]
fn collection_if_and_for_are_decisions_that_nest() {
    let f = body("var l = [if (a > 0) 1 else 2, for (var x in list) x];");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (2 + 1, 3, 1));
}

#[test]
fn a_labeled_break_adds_cognitive_only() {
    let f = body("outer: for (;;) { break outer; }");
    assert_eq!((f.cognitive, f.cyclomatic), (1 + 1, 2));
    let f = body("for (;;) { break; }");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 2));
}

#[test]
fn a_closure_counts_toward_its_function_and_nests() {
    let f = body("var f = (q) { if (q > 0) { return 1; } return 0; };");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (2, 2, 1));
    let f = body("var g = (q) => q > 0 && a > 0;");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 2, 0));
}

#[test]
fn recursion_is_a_call_to_the_own_name_plainly_or_through_this() {
    let source =
        "class T { int m(int n) { return m(n - 1) + this.m(n - 2) + other.m(3) + n.m(4); } }";
    let measured = parse(source);
    assert_eq!(function(&measured, "T.m").cognitive, 2);
    let measured = parse("int fact(int n) => n < 2 ? 1 : n * fact(n - 1);");
    let f = function(&measured, "fact");
    assert_eq!((f.cognitive, f.cyclomatic), (2, 2));
}

#[test]
fn a_top_level_closure_is_an_anonymous_function() {
    let measured = parse(
        "final h = (int a, int b) { if (a > 0) { return 1; } return b; };\nfinal g = (x) => x ?? 1;",
    );
    assert_eq!(measured.functions.len(), 2);
    let h = function(&measured, "<anonymous>");
    assert_eq!(
        (
            h.cyclomatic,
            h.cognitive,
            h.max_nesting,
            h.parameters,
            h.kind
        ),
        (2, 1, 1, 2, FunctionKind::Function)
    );
    let g = function(&measured, "<anonymous>#2");
    assert_eq!(
        (g.cyclomatic, g.cognitive, g.max_nesting, g.parameters),
        (1, 0, 0, 1)
    );
}

#[test]
fn a_local_function_is_a_function_of_its_own() {
    let measured = parse(
        "int outer(int a) { int inner(int q) { if (q > 0) { return 1; } return 0; } return inner(a) + 1; }",
    );
    assert_eq!(measured.functions.len(), 2);
    assert_eq!(function(&measured, "outer").cyclomatic, 1);
    let inner = function(&measured, "outer.inner");
    assert_eq!((inner.cyclomatic, inner.kind), (2, FunctionKind::Function));
}

#[test]
fn members_are_classified_and_named() {
    let measured = parse(
        "class Foo {
  Foo(this.a, {required this.b});
  Foo.named(int x) : a = x, b = 0 { print(x); }
  const Foo.k() : a = 0, b = 1;
  factory Foo.make() => Foo(1, b: 2);
  factory Foo.r() = Foo.k;
  final int a;
  final int b;
  int get g => a;
  set g(int v) {}
  Foo operator +(Foo o) => this;
  bool operator ==(Object o) => true;
  int operator [](int i) => i;
  static void s(int x, [int y = 1, int z = 2]) {}
  void abs();
}
void top(int a, {int b = 1}) {}
int get tg => 1;
set ts(int v) {}",
    );
    let shape = |name: &str| {
        let f = function(&measured, name);
        (f.kind, f.parameters)
    };
    assert_eq!(shape("Foo.new"), (FunctionKind::Constructor, 2));
    assert_eq!(shape("Foo.named"), (FunctionKind::Constructor, 1));
    assert_eq!(shape("Foo.k"), (FunctionKind::Constructor, 0));
    assert_eq!(shape("Foo.make"), (FunctionKind::Constructor, 0));
    assert_eq!(shape("Foo.r"), (FunctionKind::Constructor, 0));
    assert_eq!(shape("Foo.g"), (FunctionKind::Accessor, 0));
    assert_eq!(shape("Foo.g="), (FunctionKind::Accessor, 1));
    assert_eq!(shape("Foo.operator+"), (FunctionKind::Method, 1));
    assert_eq!(shape("Foo.operator=="), (FunctionKind::Method, 1));
    assert_eq!(shape("Foo.operator[]"), (FunctionKind::Method, 1));
    assert_eq!(shape("Foo.s"), (FunctionKind::Method, 3));
    assert_eq!(shape("Foo.abs"), (FunctionKind::Method, 0));
    assert_eq!(shape("top"), (FunctionKind::Function, 2));
    assert_eq!(shape("tg"), (FunctionKind::Accessor, 0));
    assert_eq!(shape("ts="), (FunctionKind::Accessor, 1));
    assert_eq!(measured.functions.len(), 15);
    // A constructor that has a body spans it; one without spans its signature.
    assert_eq!(function(&measured, "Foo.named").length_lines, 1);
}

#[test]
fn types_count_methods_and_fields() {
    let measured = parse(
        "abstract class C extends B with M implements I {
  var v;
  static int s = 1, t = 2;
  static const k = 3;
  late final String l;
  C(this.v);
  C.named() : v = 1;
  void m() {}
  int get g => 1;
  void z();
}
mixin Mx on C { int f = 0; void x() {} }
enum E { a, b; const E(); final int code = 1; void q() {} }
extension X on int { int dbl() => this * 2; }
extension on String { int get l => length; }
extension type Id(int value) { int get v => value; void p() {} }
class Alias = C with Mx;
sealed class Sealed {}
mixin class Both {}",
    );
    let shape = |name: &str| {
        let t = measured.types.iter().find(|t| t.name == name).unwrap();
        (t.kind, t.methods, t.fields)
    };
    assert_eq!(shape("C"), (TypeKind::Class, 3, 5));
    assert_eq!(shape("Mx"), (TypeKind::Mixin, 1, 1));
    assert_eq!(shape("E"), (TypeKind::Enum, 1, 1));
    assert_eq!(shape("X"), (TypeKind::Extension, 1, 0));
    assert_eq!(shape("<extension>"), (TypeKind::Extension, 1, 0));
    assert_eq!(shape("Id"), (TypeKind::Class, 2, 1));
    assert_eq!(shape("Alias"), (TypeKind::Class, 0, 0));
    assert_eq!(shape("Sealed"), (TypeKind::Class, 0, 0));
    assert_eq!(shape("Both"), (TypeKind::Class, 0, 0));
    assert_eq!(measured.types.len(), 9);
}

#[test]
fn halstead_counts_tokens_of_the_function_only() {
    let measured = parse("int f(int a) { return a + a; }");
    let h = measured.functions[0].halstead;
    // Operators: `(`, `{`, `return`, `+`. The closing brackets and `;` are
    // not counted. Operands: int f int a a a.
    assert_eq!(h.distinct_operators, 4);
    assert_eq!(h.distinct_operands, 3);
    assert_eq!(h.total_operands, 6);
}

#[test]
fn comments_and_doc_comments_do_not_count() {
    let plain = parse("int f(int a) { return a; }");
    let noted = parse("/// Docs.\nint f(int a) {\n  // inside\n  return a; /* here */\n}\n");
    assert_eq!(noted.functions[0].halstead, plain.functions[0].halstead);
}

#[test]
fn a_flutter_widget_parses_without_syntax_errors() {
    let measured = parse(
        "import 'package:flutter/material.dart';

class Counter extends StatefulWidget {
  const Counter({super.key, required this.start});
  final int start;
  @override
  State<Counter> createState() => _CounterState();
}

class _CounterState extends State<Counter> {
  late int _n = widget.start;
  void _inc() => setState(() => _n++);
  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Column(children: [
        if (_n > 0) Text('$_n') else const SizedBox(),
        for (var i = 0; i < 2; i++) Text('row $i'),
        ElevatedButton(onPressed: () { if (_n < 10) { _inc(); } }, child: const Text('+')),
      ]),
    );
  }
}",
    );
    let build = function(&measured, "_CounterState.build");
    // Cognitive: the collection `if` 1 and its `else` 1, the `for` element 1,
    // and the `if` in the `onPressed` closure 1 plus 1 for the closure's nesting.
    // Cyclomatic: 1, the `if` element, the `for` element and the closure's `if`.
    assert_eq!(build.cyclomatic, 1 + 1 + 1 + 1);
    assert_eq!(build.cognitive, 2 + 1 + 2);
    assert_eq!(build.kind, FunctionKind::Method);
    let counter = function(&measured, "Counter.new");
    assert_eq!(
        (counter.kind, counter.parameters),
        (FunctionKind::Constructor, 2)
    );
}
