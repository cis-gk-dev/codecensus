//! Unit tests of the Python measurements. Cognitive complexity expectations
//! follow the SonarSource white paper.

use super::measure::{measure, FunctionMeasure, Measured};
use super::python::Python;
use crate::report::{FunctionKind, TypeKind};

fn parse(source: &str) -> Measured {
    let measured = measure(&Python, source).expect("parses");
    assert!(!measured.syntax_errors, "{source}");
    measured
}

/// The single function whose body is `body`, indented.
fn body(body: &str) -> FunctionMeasure {
    let indented: String = body.lines().map(|l| format!("    {l}\n")).collect();
    let source = format!("def m(a, b, c, n, items):\n{indented}");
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
    let f = body("pass");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 0));
    assert_eq!(f.parameters, 5);
}

#[test]
fn nested_ifs_pay_for_nesting() {
    let f = body("if a:\n    if b:\n        if c:\n            n += 1");
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 2 + 3, 4, 3)
    );
}

#[test]
fn elif_and_else_chains_are_flat() {
    let f = body("if a:\n    n += 1\nelif b:\n    n -= 1\nelif c:\n    n = 0\nelse:\n    n = 1");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (4, 4, 1));
}

#[test]
fn a_condition_is_not_nested_inside_its_own_statement() {
    assert_eq!(cognitive("if (1 if a else 2):\n    n += 1"), 2);
    assert_eq!(cognitive("while (1 if a else 2):\n    n += 1"), 2);
    assert_eq!(cognitive("for x in (items if a else []):\n    n += 1"), 2);
    assert_eq!(
        cognitive("match (1 if a else 2):\n    case 1:\n        n += 1"),
        2
    );
}

#[test]
fn an_elif_condition_is_scored_at_the_outer_level() {
    assert_eq!(
        cognitive("if a:\n    n += 1\nelif (1 if b else 2):\n    n -= 1"),
        3
    );
    assert_eq!(
        cognitive(
            "if a:\n    if b:\n        n += 1\n    elif c:\n        n -= 1\n    elif (1 if a else 2):\n        n = 0"
        ),
        1 + 2 + 1 + 1 + 2
    );
}

#[test]
fn boolean_runs_count_once_and_changes_of_operator_count() {
    assert_eq!(cognitive("return a and b and c"), 1);
    assert_eq!(cognitive("return a and b or c"), 2);
    assert_eq!(cognitive("return a and (b or c)"), 2);
    assert_eq!(cognitive("return (a and b) and c"), 1);
    assert_eq!(body("return a and b or c and n").cyclomatic, 1 + 3);
}

#[test]
fn loops_try_and_match_nest() {
    let f = body("for x in items:\n    while a:\n        n += 1");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1 + 2, 3, 2));
    let f = body("try:\n    n += 1\nexcept ValueError:\n    n = 0\nexcept (KeyError, TypeError):\n    n = 1\nfinally:\n    n = 2");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (2, 3, 1));
    let f = body("match n:\n    case 1:\n        a = 1\n    case 2 | 3:\n        a = 2\n    case _:\n        a = 0");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 3, 1));
}

#[test]
fn a_case_guard_and_a_wildcard_add_nothing_but_their_case() {
    let f = body("match n:\n    case x if x > 0:\n        a = 1\n    case _ if a:\n        a = 2");
    assert_eq!(f.cyclomatic, 1 + 1 + 1);
}

#[test]
fn a_handler_body_nests_but_sits_at_the_depth_of_its_try() {
    let f = body("try:\n    n += 1\nexcept E:\n    if a:\n        n = 0");
    assert_eq!((f.cognitive, f.max_nesting), (1 + 2, 2));
}

#[test]
fn comprehension_clauses_are_decisions() {
    let f = body("return [x for x in items if x > 0 if x < 9 for y in items]");
    assert_eq!((f.cyclomatic, f.cognitive), (1 + 4, 0));
    let f = body("return {k: v for k, v in items if v}");
    assert_eq!(f.cyclomatic, 1 + 2);
    let f = body("return sum(x for x in items if x)");
    assert_eq!(f.cyclomatic, 1 + 2);
}

#[test]
fn a_conditional_expression_is_a_decision() {
    let f = body("return 1 if a else 2");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 2, 0));
    assert_eq!(cognitive("if a:\n    return 1 if b else 2"), 1 + 2);
}

#[test]
fn for_and_while_else_add_nothing() {
    let f = body("for x in items:\n    n += 1\nelse:\n    n = 0");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 2));
    let f = body("try:\n    n += 1\nexcept E:\n    n = 0\nelse:\n    n = 1");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 2));
    let f = body("if a:\n    n += 1\nelse:\n    n = 0");
    assert_eq!((f.cognitive, f.cyclomatic), (2, 2));
}

#[test]
fn assert_with_and_async_add_nothing() {
    let f = body("assert a, 'x'\nwith open('f') as fh:\n    n = fh.read()");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 0));
}

#[test]
fn recursion_adds_one_cognitive_point() {
    let measured = parse("def fact(n):\n    return 1 if n < 2 else n * fact(n - 1)\n");
    assert_eq!(function(&measured, "fact").cognitive, 2);
    let measured = parse("class T:\n    def walk(self, n):\n        return self.walk(n)\n    def other(self, n):\n        return self.walk(n)\n");
    assert_eq!(function(&measured, "T.walk").cognitive, 1);
    assert_eq!(function(&measured, "T.other").cognitive, 0);
    let measured =
        parse("class T:\n    @classmethod\n    def walk(cls, n):\n        return cls.walk(n)\n");
    assert_eq!(function(&measured, "T.walk").cognitive, 1);
}

#[test]
fn a_lambda_in_a_function_is_part_of_it_and_nests() {
    let measured = parse("def f(a):\n    g = lambda x: 1 if x else 2\n    return g\n");
    assert_eq!(measured.functions.len(), 1);
    let f = &measured.functions[0];
    assert_eq!((f.cyclomatic, f.cognitive), (2, 1 + 1));
}

#[test]
fn a_module_level_lambda_is_an_anonymous_function() {
    let measured = parse("key = lambda x, y: x if x else y\nother = lambda: 0\n");
    let names: Vec<&str> = measured.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["<anonymous>", "<anonymous>#2"]);
    assert_eq!(measured.functions[0].parameters, 2);
    assert_eq!(measured.functions[0].kind, FunctionKind::Function);
    assert_eq!(measured.functions[0].cyclomatic, 2);
}

#[test]
fn nested_functions_are_functions_of_their_own() {
    let measured = parse(
        "def outer(a):\n    if a:\n        pass\n    def inner(b):\n        if b:\n            pass\n        return b\n    return inner\n",
    );
    assert_eq!(function(&measured, "outer").cyclomatic, 2);
    assert_eq!(function(&measured, "outer.inner").cyclomatic, 2);
    assert_eq!(
        function(&measured, "outer.inner").kind,
        FunctionKind::Function
    );
}

#[test]
fn kinds_follow_where_and_how_a_function_is_declared() {
    let measured = parse(
        "def free():\n    pass\n\nasync def fetch(url):\n    pass\n\nclass T:\n    def __init__(self):\n        pass\n    def run(self):\n        pass\n    @staticmethod\n    def make():\n        pass\n    @property\n    def size(self):\n        return 1\n    @size.setter\n    def size(self, value):\n        pass\n    @functools.cached_property\n    def lazy(self):\n        return 1\n    async def go(self):\n        pass\n",
    );
    let kind = |name| function(&measured, name).kind;
    assert_eq!(kind("free"), FunctionKind::Function);
    assert_eq!(kind("fetch"), FunctionKind::Function);
    assert_eq!(kind("T.__init__"), FunctionKind::Constructor);
    assert_eq!(kind("T.run"), FunctionKind::Method);
    assert_eq!(kind("T.make"), FunctionKind::Method);
    assert_eq!(kind("T.size"), FunctionKind::Accessor);
    assert_eq!(kind("T.size#2"), FunctionKind::Accessor);
    assert_eq!(kind("T.lazy"), FunctionKind::Accessor);
    assert_eq!(kind("T.go"), FunctionKind::Method);
    assert_eq!(measured.functions.len(), 9);
}

#[test]
fn a_function_in_a_branch_is_numbered_when_repeated() {
    let measured = parse("try:\n    import fast\n    def f():\n        pass\nexcept ImportError:\n    def f():\n        pass\n");
    let names: Vec<&str> = measured.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["f", "f#2"]);
}

#[test]
fn parameters_count_every_kind_but_the_separators() {
    let measured = parse("def f(a, b: int, c=1, d: int = 2, *args, e, **kw):\n    pass\ndef g(a, /, b, *, c):\n    pass\ndef h():\n    pass\n");
    assert_eq!(function(&measured, "f").parameters, 7);
    assert_eq!(function(&measured, "g").parameters, 3);
    assert_eq!(function(&measured, "h").parameters, 0);
}

#[test]
fn classes_count_methods_and_fields() {
    let measured = parse(
        "class Order(Base):\n    \"\"\"Doc.\"\"\"\n    limit = 10\n    name: str\n    total: int = 0\n    a, b = 1, 2\n    x = y = 3\n    def __init__(self):\n        self.items = []\n    @property\n    def size(self):\n        return 0\n    async def load(self):\n        pass\n    class Inner:\n        def m(self):\n            pass\n",
    );
    assert_eq!(measured.types.len(), 2);
    let order = &measured.types[0];
    assert_eq!(order.name, "Order");
    assert_eq!(order.kind, TypeKind::Class);
    assert_eq!((order.methods, order.fields), (3, 7));
    let inner = &measured.types[1];
    assert_eq!(inner.name, "Order.Inner");
    assert_eq!((inner.methods, inner.fields), (1, 0));
    assert_eq!(
        function(&measured, "Order.Inner.m").kind,
        FunctionKind::Method
    );
}

#[test]
fn a_class_declared_in_a_function_is_a_type_and_its_methods_are_functions() {
    let measured = parse("def make():\n    class Local:\n        def m(self):\n            if 1:\n                pass\n    return Local\n");
    assert_eq!(measured.types[0].name, "make.Local");
    assert_eq!(function(&measured, "make.Local.m").cyclomatic, 2);
    assert_eq!(function(&measured, "make").cyclomatic, 1);
}

#[test]
fn length_starts_at_the_def_line() {
    let measured = parse("@decorator\ndef f():\n    pass\n    pass\n");
    assert_eq!(function(&measured, "f").length_lines, 3);
}

#[test]
fn halstead_ignores_comments_and_takes_a_string_as_one_operand() {
    let plain = body("n = 1 + 2  # note\nreturn f'{a} {b}'");
    let bare = body("n = 1 + 2\nreturn f'{a} {b}'");
    assert_eq!(plain.halstead, bare.halstead);
    let short = body("return 'x'");
    let long = body("return f'a {b} {c + n} d'");
    assert_eq!(short.halstead, long.halstead);
}

#[test]
fn a_syntax_error_is_flagged_and_the_rest_still_measures() {
    let measured = measure(
        &Python,
        "def ok():\n    if x:\n        pass\ndef broken(:\n    pass\n",
    )
    .expect("parses");
    assert!(measured.syntax_errors);
    assert_eq!(function(&measured, "ok").cyclomatic, 2);
}

#[test]
fn python_two_statements_parse_and_measure() {
    let measured = parse(
        "def f(a):\n    print 'x', a\n    try:\n        exec 'y = 1'\n    except ValueError, e:\n        raise\n    return `a`\n",
    );
    assert_eq!(function(&measured, "f").cyclomatic, 2);
}
