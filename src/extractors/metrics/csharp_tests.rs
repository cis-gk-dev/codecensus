//! Unit tests of the C# measurements. Cognitive complexity expectations follow
//! the SonarSource white paper.

use super::csharp::CSharp;
use super::measure::{measure, FunctionMeasure, Measured};
use crate::report::{FunctionKind, TypeKind};

fn parse(source: &str) -> Measured {
    let measured = measure(&CSharp, source).expect("parses");
    assert!(!measured.syntax_errors, "{source}");
    measured
}

/// The single function of a class wrapping `body` in a method.
fn body(body: &str) -> FunctionMeasure {
    let source =
        format!("class T {{ void M(bool a, bool b, bool c, int n, List<int> list) {{ {body} }} }}");
    let mut measured = parse(&source);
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
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 2 + 3, 4, 3)
    );
}

#[test]
fn an_else_if_chain_is_flat() {
    let f = body("if (a) { n++; } else if (b) { n--; } else if (c) { n = 0; } else { n = 1; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (4, 4, 1));
}

#[test]
fn a_condition_is_not_nested_inside_its_own_statement() {
    assert_eq!(cognitive("if (a ? b : c) { n++; }"), 2);
    assert_eq!(cognitive("while (a ? b : c) { n++; }"), 2);
    assert_eq!(cognitive("for (var i = 0; a ? b : c; i++) { n++; }"), 2);
    assert_eq!(cognitive("foreach (var x in a ? list : list) { n++; }"), 2);
    assert_eq!(cognitive("do { n++; } while (a ? b : c);"), 2);
    assert_eq!(cognitive("switch (a ? n : 0) { default: n++; break; }"), 2);
    assert_eq!(
        cognitive("var r = (a ? n : 0) switch { 1 => 10, _ => 0 };"),
        2
    );
}

#[test]
fn a_switch_expression_subject_is_scored_at_the_outer_level() {
    assert_eq!(
        cognitive("if (a) { var r = (b ? n : 0) switch { 1 => 10, _ => 0 }; }"),
        1 + 2 + 2
    );
    // The arms stay inside the switch.
    assert_eq!(
        cognitive("var r = n switch { 1 => (a ? 1 : 2), _ => 0 };"),
        1 + 2
    );
}

#[test]
fn an_else_if_condition_is_scored_at_the_outer_level() {
    assert_eq!(cognitive("if (a) { n++; } else if (b ? c : a) { n--; }"), 3);
    assert_eq!(
        cognitive("if (a) { if (b) { n++; } else if (c) { n--; } else if (a ? b : c) { n = 0; } }"),
        1 + 2 + 1 + 1 + 2
    );
}

#[test]
fn a_lambda_in_a_condition_nests_from_the_outer_level() {
    assert_eq!(
        cognitive("while (list.Any(x => x > 0 ? true : false)) { n++; }"),
        1 + 2
    );
}

#[test]
fn boolean_runs_count_once_and_changes_of_operator_count() {
    assert_eq!(cognitive("var x = a && b && c;"), 1);
    assert_eq!(cognitive("var x = a && b || c;"), 2);
    assert_eq!(cognitive("var x = a && (b || c) && a;"), 2);
    assert_eq!(body("var x = a && b && c;").cyclomatic, 3);
}

#[test]
fn null_coalescing_and_conditional_access_add_nothing() {
    let f = body("var x = list?.Count ?? 0;");
    assert_eq!((f.cognitive, f.cyclomatic), (0, 1));
}

#[test]
fn a_lambda_adds_a_nesting_level_but_no_increment_and_is_not_a_function() {
    assert_eq!(cognitive("list.ForEach(x => { n++; });"), 0);
    let f = body("list.ForEach(x => { if (a) { n++; } });");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (2, 2, 1));
    let delegate = body("list.ForEach(delegate (int x) { if (a) { n++; } });");
    assert_eq!(delegate.cognitive, 2);
}

#[test]
fn switch_counts_once_and_each_case_label_adds_cyclomatic() {
    let f = body("switch (n) { case 1: n++; break; case 2: n--; break; default: n = 0; break; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 3, 1));
    let stacked = body("switch (n) { case 1: case 2: n++; break; default: break; }");
    assert_eq!(stacked.cyclomatic, 3);
}

#[test]
fn a_switch_expression_counts_each_arm_but_the_discard() {
    let f = body("var r = n switch { 1 => 10, 2 => 20, > 5 => 30, _ => 0 };");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 4, 1));
}

#[test]
fn try_catch_counts_the_catch_and_nests_inside_it() {
    let f =
        body("try { if (a) { n++; } } catch (Exception e) { if (b) { n--; } } finally { n = 0; }");
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 1 + 2, 4, 2)
    );
}

#[test]
fn lock_deepens_and_goto_counts() {
    let f = body("lock (this) { n++; }");
    assert_eq!((f.cognitive, f.max_nesting), (0, 1));
    assert_eq!(cognitive("if (a) { goto done; } done: n++;"), 2);
}

#[test]
fn recursion_adds_one() {
    let source = "class T { int Fact(int n) { return n <= 1 ? 1 : n * Fact(n - 1); } }";
    assert_eq!(parse(source).functions[0].cognitive, 1 + 1);
    let this = "class T { void M() { this.M(); } }";
    assert_eq!(parse(this).functions[0].cognitive, 1);
    let other = "class T { void M(T t) { t.M(t); } }";
    assert_eq!(parse(other).functions[0].cognitive, 0);
    let generic = "class T { void M() { M<int>(); } }";
    assert_eq!(parse(generic).functions[0].cognitive, 1);
}

#[test]
fn a_local_function_is_its_own_function() {
    let source = "class T { void M(bool a) { if (a) { } int Local(int z) { if (z > 0) { return 1; } return 0; } } }";
    let measured = parse(source);
    assert_eq!(measured.functions.len(), 2);
    let (outer, local) = (&measured.functions[0], &measured.functions[1]);
    assert_eq!((outer.kind, outer.cognitive), (FunctionKind::Method, 1));
    assert_eq!((local.kind, local.cognitive), (FunctionKind::Function, 1));
    assert_eq!(local.name, "T.M(bool).Local(int)");
}

#[test]
fn accessors_with_a_body_are_functions_and_auto_accessors_are_not() {
    let source = "class T { bool a;
        public int X { get; set; }
        public int Y { get { if (a) { return 1; } return 0; } set => a = value > 0; }
        public int Z => a ? 1 : 0;
        public int this[int i] => i;
    }";
    let measured = parse(source);
    let names: Vec<_> = measured.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["T.Y.get()", "T.Y.set()", "T.Z.get()", "T.this.get(int)"],
        "{names:?}"
    );
    assert!(measured
        .functions
        .iter()
        .all(|f| f.kind == FunctionKind::Accessor));
    assert_eq!(measured.functions[0].cognitive, 1);
    assert_eq!(measured.functions[2].cognitive, 1);
    assert_eq!(measured.functions[3].parameters, 1);
    // One field and three properties; the indexer is not a field.
    assert_eq!(measured.types[0].fields, 1 + 3);
    assert_eq!(measured.types[0].methods, 0);
}

#[test]
fn constructors_operators_destructors_and_parameters() {
    let source = "struct S {
        public S(int q) { }
        public static S operator +(S a, S b) => a;
        public static implicit operator int(S s) => 0;
        ~S() { }
        void M(int a, ref string b, List<int> d = null, params int[] c) { }
    }";
    let measured = parse(source);
    let kinds: Vec<_> = measured.functions.iter().map(|f| f.kind).collect();
    assert_eq!(
        kinds,
        [
            FunctionKind::Constructor,
            FunctionKind::Method,
            FunctionKind::Method,
            FunctionKind::Method,
            FunctionKind::Method
        ]
    );
    let m = &measured.functions[4];
    assert_eq!(m.parameters, 4);
    assert_eq!(m.name, "S.M(int,string,List<int>,int[])");
    assert_eq!(measured.functions[1].name, "S.operator+(S,S)");
    // Operators count as methods; constructors and destructors do not.
    assert_eq!(measured.types[0].methods, 3);
}

#[test]
fn type_kinds_and_member_counts() {
    let source = "
        interface I { void F(); int G { get; } }
        enum E { A, B }
        record P(int A, string B) { public int X; void F() { } }
        record struct Q(int A);
        struct S { int a, b; event Action E; }
        abstract class C<T> { protected abstract void Run(); public int V { get; } int w = 1; }
    ";
    let measured = parse(source);
    let types: Vec<_> = measured
        .types
        .iter()
        .map(|t| (t.kind, t.methods, t.fields))
        .collect();
    assert_eq!(
        types,
        [
            (TypeKind::Interface, 1, 1),
            (TypeKind::Enum, 0, 0),
            (TypeKind::Record, 1, 3),
            (TypeKind::Record, 0, 1),
            (TypeKind::Struct, 0, 3),
            (TypeKind::Class, 1, 2),
        ]
    );
}

#[test]
fn a_bodiless_method_still_has_a_record_like_a_java_interface_method() {
    let measured = parse("interface I { int F(int a); }");
    assert_eq!(measured.functions.len(), 1);
    assert_eq!(measured.functions[0].parameters, 1);
}

#[test]
fn halstead_counts_the_function_alone_and_a_string_is_one_operand() {
    let base = body("").halstead.total_operands;
    let f = body("n = n + 1;");
    assert_eq!(f.halstead.total_operands - base, 3);
    // s, "a b c", t, the text of the interpolated string, n, u, @"v".
    let s = body("var s = \"a b c\"; var t = $\"x {n}\"; var u = @\"v\";");
    assert_eq!(s.halstead.total_operands - base, 7);
    let comment = body("// a comment\nn++; /* more */");
    assert_eq!(comment.halstead.total_operands - base, 1);
}

#[test]
fn a_file_with_syntax_errors_is_flagged_and_still_measured() {
    let measured = measure(&CSharp, "class T { void M( { if (").expect("parses");
    assert!(measured.syntax_errors);
}

#[test]
fn razor_style_markup_in_a_cs_file_does_not_panic() {
    let measured = measure(&CSharp, "@page\n<div>@Model.X</div>\n").expect("parses");
    assert!(measured.syntax_errors);
}

#[test]
fn a_very_deep_expression_does_not_overflow_the_stack() {
    let source = format!(
        "class T {{ int M() {{ return {}1{}; }} }}",
        "(".repeat(20_000),
        ")".repeat(20_000)
    );
    assert!(measure(&CSharp, &source).is_some());
}
