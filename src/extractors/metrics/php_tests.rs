//! Unit tests of the PHP measurements. Cognitive complexity expectations
//! follow the SonarSource white paper.

use super::measure::{measure, FunctionMeasure, Measured};
use super::php::Php;
use crate::report::{FunctionKind, TypeKind};

fn parse(source: &str) -> Measured {
    let measured = measure(&Php, source).expect("parses");
    assert!(!measured.syntax_errors, "{source}");
    measured
}

/// The single function of a class wrapping `body` in a method.
fn body(body: &str) -> FunctionMeasure {
    let source = format!("<?php class T {{ function m($a, $b, $c, $n, $list) {{ {body} }} }}");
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
    let f = body("if ($a) { if ($b) { if ($c) { $n++; } } }");
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 2 + 3, 4, 3)
    );
}

#[test]
fn elseif_and_else_if_chains_are_flat() {
    let f =
        body("if ($a) { $n++; } elseif ($b) { $n--; } else if ($c) { $n = 0; } else { $n = 1; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (4, 4, 1));
}

#[test]
fn the_colon_form_with_html_between_the_tags_counts_like_braces() {
    let f = body("if ($a): ?><b>x</b><?php elseif ($b): ?>y<?php else: ?>z<?php endif;");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (3, 3, 1));
}

#[test]
fn a_condition_is_not_nested_inside_its_own_statement() {
    assert_eq!(cognitive("if ($a ? $b : $c) { $n++; }"), 2);
    assert_eq!(cognitive("while ($a ? $b : $c) { $n++; }"), 2);
    assert_eq!(cognitive("for ($i = 0; $a ? $b : $c; $i++) { $n++; }"), 2);
    assert_eq!(cognitive("foreach ($a ? $list : $list as $x) { $n++; }"), 2);
    assert_eq!(cognitive("do { $n++; } while ($a ? $b : $c);"), 2);
    assert_eq!(cognitive("switch ($a ? $n : 0) { default: $n++; }"), 2);
    assert_eq!(
        cognitive("$r = match ($a ? $n : 0) { 1 => 10, default => 0 };"),
        2
    );
}

#[test]
fn a_match_subject_is_scored_at_the_outer_level() {
    assert_eq!(
        cognitive("if ($a) { $r = match ($b ? $n : 0) { 1 => 10, default => 0 }; }"),
        1 + 2 + 2
    );
    // The arms stay inside the match.
    assert_eq!(
        cognitive("$r = match ($n) { 1 => ($a ? 1 : 2), default => 0 };"),
        1 + 2
    );
}

#[test]
fn an_elseif_condition_is_scored_at_the_outer_level() {
    assert_eq!(
        cognitive("if ($a) { $n++; } elseif ($b ? $c : $a) { $n--; }"),
        3
    );
    assert_eq!(
        cognitive("if ($a) { $n++; } else if ($b ? $c : $a) { $n--; }"),
        3
    );
    assert_eq!(
        cognitive(
            "if ($a) { if ($b) { $n++; } elseif ($c) { $n--; } elseif ($a ? $b : $c) { $n = 0; } }"
        ),
        1 + 2 + 1 + 1 + 2
    );
}

#[test]
fn a_closure_in_a_condition_nests_from_the_outer_level() {
    assert_eq!(
        cognitive("while (array_filter($list, fn($x) => $x > 0 ? true : false)) { $n++; }"),
        1 + 2
    );
}

#[test]
fn boolean_runs_count_once_and_changes_of_operator_count() {
    assert_eq!(cognitive("$x = $a && $b && $c;"), 1);
    assert_eq!(cognitive("$x = $a && $b || $c;"), 2);
    assert_eq!(cognitive("$x = $a && ($b || $c) && $a;"), 2);
    assert_eq!(body("$x = $a && $b && $c;").cyclomatic, 3);
}

#[test]
fn and_or_and_xor_are_boolean_operators_and_and_is_the_same_run_as_double_ampersand() {
    assert_eq!(cognitive("return $a and $b and $c;"), 1);
    assert_eq!(cognitive("return $a && $b AND $c;"), 1);
    assert_eq!(cognitive("return $a || $b or $c;"), 1);
    assert_eq!(cognitive("return $a && $b xor $c;"), 2);
    assert_eq!(body("return $a && $b xor $c;").cyclomatic, 3);
    assert_eq!(body("return $a or $b or $c;").cyclomatic, 3);
}

#[test]
fn null_coalescing_and_the_nullsafe_operator_add_nothing_but_the_elvis_operator_does() {
    let f = body("return $a ?? $b; $a ??= 1; $y = $a?->b;");
    assert_eq!((f.cognitive, f.cyclomatic), (0, 1));
    let f = body("$x = $a ?: $b;");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 2));
}

#[test]
fn a_ternary_pays_for_nesting_but_adds_no_depth() {
    let f = body("if ($a) { $x = $b ? 1 : 2; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (3, 3, 1));
}

#[test]
fn a_switch_counts_once_and_each_case_adds_cyclomatic() {
    let f = body("switch ($n) { case 1: case 2: $n++; break; case 3: break; default: break; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 4, 1));
}

#[test]
fn a_match_counts_once_and_each_arm_but_default_adds_cyclomatic() {
    let f = body("$r = match ($n) { 1, 2 => 'a', 3 => 'b', default => 'c' };");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 3, 1));
}

#[test]
fn loops_and_catch_follow_the_shared_rules() {
    let f = body(
        "foreach ($list as $x) { while ($a) { $n++; } } \
         try { $n++; } catch (A | B $e) { if ($a) { $n--; } } finally { $n = 0; }",
    );
    // foreach 1, while 2, catch 1, if 1 + 1 in the catch.
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 2 + 1 + 2, 5, 2)
    );
}

#[test]
fn goto_adds_cognitive_only() {
    let f = body("goto end; end: $n++;");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 1));
}

#[test]
fn a_closure_counts_toward_its_function_and_nests() {
    let f = body("$f = function ($q) use ($a) { if ($q) { return 1; } return 0; };");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (2, 2, 1));
    let f = body("$g = fn($q) => $q && $a;");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 2, 0));
}

#[test]
fn recursion_is_a_call_to_the_own_name_without_regard_to_case() {
    let f = body("return $this->M($n - 1) + self::m(1) + static::m(2) + Other::m(3) + $x->m(4);");
    assert_eq!(f.cognitive, 3);
    let measured = parse("<?php function fact($n) { return $n < 2 ? 1 : $n * FACT($n - 1); }");
    let f = function(&measured, "fact");
    assert_eq!((f.cognitive, f.cyclomatic), (2, 2));
}

#[test]
fn recursion_through_the_nullsafe_operator_and_a_global_backslash_name_counts() {
    let f = body("return $this?->M($n - 1) + $x?->m(2);");
    assert_eq!(f.cognitive, 1);
    let measured = parse(
        "<?php function fact($n) { return $n * \\fact($n - 1) + Other\\fact(1) + \\Other\\fact(2); }",
    );
    assert_eq!(function(&measured, "fact").cognitive, 1);
}

#[test]
fn a_top_level_closure_is_an_anonymous_function() {
    let measured = parse(
        "<?php $h = function ($a, $b) { if ($a) { return 1; } return $b; }; $g = fn($x) => $x ?: 1;",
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
        (2, 1, 0, 1)
    );
}

#[test]
fn an_anonymous_class_has_no_record_and_its_methods_are_functions() {
    let measured = parse("<?php class T { function m() { return new class { function run($a) { if ($a) { return 1; } } }; } }");
    assert_eq!(measured.types.len(), 1);
    assert_eq!(measured.functions.len(), 2);
    assert_eq!(function(&measured, "T.m").cyclomatic, 1);
    assert_eq!(function(&measured, "T.m.<anonymous1>.run").cyclomatic, 2);
}

#[test]
fn types_count_methods_and_fields() {
    let measured = parse(
        "<?php
interface I { const K = 1; function f($a); }
trait T { public $p = 1, $q; use U; function g() {} }
enum E: string { case A = 'a'; case B = 'b'; const X = 1; public function h(): int { return 1; } }
abstract class C extends B implements I {
    var $v;
    public static int $s = 1, $t;
    const K = 1, L = 2;
    function C($a) {}
    public function __construct(private int $a, public readonly ?string $b = null, ...$rest) {}
    abstract function z();
    function m() {}
}",
    );
    let shape = |name: &str| {
        let t = measured.types.iter().find(|t| t.name == name).unwrap();
        (t.kind, t.methods, t.fields)
    };
    assert_eq!(shape("I"), (TypeKind::Interface, 1, 1));
    assert_eq!(shape("T"), (TypeKind::Trait, 1, 2));
    assert_eq!(shape("E"), (TypeKind::Enum, 1, 1));
    assert_eq!(shape("C"), (TypeKind::Class, 2, 7));
    // Both the PHP 4 constructor and `__construct` are constructors.
    let old = function(&measured, "C.C");
    assert_eq!((old.kind, old.parameters), (FunctionKind::Constructor, 1));
    let new = function(&measured, "C.__construct");
    assert_eq!((new.kind, new.parameters), (FunctionKind::Constructor, 3));
    assert_eq!(function(&measured, "C.z").kind, FunctionKind::Method);
    assert_eq!(measured.functions.len(), 7);
}

#[test]
fn html_is_not_code() {
    let plain = parse("<?php function f($a) { return $a; }");
    let mixed = parse("<html><?php function f($a) { ?> <b>hi</b> <?php return $a; } ?></html>");
    let (p, m) = (&plain.functions[0], &mixed.functions[0]);
    // function, `(`, `{` and `return`; `f`, `$a` and `$a` again.
    assert_eq!(
        (
            p.halstead.distinct_operators,
            p.halstead.total_operators,
            p.halstead.distinct_operands,
            p.halstead.total_operands
        ),
        (4, 4, 2, 3)
    );
    assert_eq!(m.halstead, p.halstead);
    assert_eq!(m.length_lines, p.length_lines);
    assert_eq!(m.cyclomatic, 1);
    assert_eq!(mixed.functions.len(), 1);
}

#[test]
fn a_file_of_only_html_has_nothing_to_measure_and_does_not_fail() {
    let measured = parse("<html><body><p>hello</p></body></html>\n");
    assert!(measured.functions.is_empty() && measured.types.is_empty());
}

#[test]
fn php5_procedural_syntax_parses() {
    let measured = parse(
        "<?php
$rows = array(1, 2, 3);
function lookup($id, &$out) {
    $r = mysql_query(\"SELECT * FROM t WHERE id = $id\");
    while ($row = mysql_fetch_assoc($r)) { $out[] = $row; }
    list($a, $b) = array(1, 2);
    return count($out);
}
class Legacy {
    var $conn;
    function Legacy($dsn) { $this->conn = mysql_connect($dsn); }
}
?>",
    );
    assert_eq!(measured.functions.len(), 2);
    let lookup = function(&measured, "lookup");
    assert_eq!(
        (lookup.cyclomatic, lookup.cognitive, lookup.parameters),
        (2, 1, 2)
    );
    assert_eq!(
        function(&measured, "Legacy.Legacy").kind,
        FunctionKind::Constructor
    );
}
