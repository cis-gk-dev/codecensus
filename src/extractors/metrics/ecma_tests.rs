//! Unit tests of the JavaScript, JSX, TypeScript and TSX measurements.
//! Cognitive complexity expectations follow the SonarSource white paper.

use super::ecma::{Dialect, Ecma};
use super::measure::{measure, FunctionMeasure, Measured};
use crate::report::{FunctionKind, TypeKind};

fn parse_as(dialect: Dialect, source: &str) -> Measured {
    let measured = measure(&Ecma(dialect), source).expect("parses");
    assert!(!measured.syntax_errors, "{source}");
    measured
}

fn js(source: &str) -> Measured {
    parse_as(Dialect::JavaScript, source)
}

fn ts(source: &str) -> Measured {
    parse_as(Dialect::TypeScript, source)
}

fn tsx(source: &str) -> Measured {
    parse_as(Dialect::Tsx, source)
}

/// The single function declaration wrapping `body`.
fn body(body: &str) -> FunctionMeasure {
    let source = format!("function m(a, b, c, n, list) {{ {body} }}");
    let mut measured = js(&source);
    assert_eq!(measured.functions.len(), 1, "{source}");
    measured.functions.remove(0)
}

fn cognitive(source: &str) -> u64 {
    body(source).cognitive
}

fn names(measured: &Measured) -> Vec<&str> {
    measured.functions.iter().map(|f| f.name.as_str()).collect()
}

#[test]
fn an_empty_function_is_the_baseline() {
    let f = body("");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 0));
    assert_eq!(f.parameters, 5);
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
fn an_if_inside_an_else_block_is_nested() {
    assert_eq!(
        cognitive("if (a) { n++; } else { if (b) { n--; } }"),
        1 + 1 + 2
    );
}

#[test]
fn a_condition_is_not_nested_inside_its_own_statement() {
    assert_eq!(cognitive("if (a ? b : c) { n++; }"), 2);
    assert_eq!(cognitive("while (a ? b : c) { n++; }"), 2);
    assert_eq!(cognitive("for (let i = 0; a ? b : c; i++) { n++; }"), 2);
    assert_eq!(cognitive("for (const x of a ? list : list) { n++; }"), 2);
    assert_eq!(cognitive("do { n++; } while (a ? b : c);"), 2);
    assert_eq!(cognitive("switch (a ? n : 0) { default: n++; }"), 2);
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
fn a_callback_in_a_condition_nests_from_the_outer_level() {
    assert_eq!(
        cognitive("while (list.some(x => x > 0 ? true : false)) { n++; }"),
        1 + 2
    );
}

#[test]
fn boolean_runs_count_once_and_nullish_coalescing_adds_nothing() {
    assert_eq!(cognitive("const x = a && b && c;"), 1);
    assert_eq!(cognitive("const x = a && b || c;"), 2);
    assert_eq!(cognitive("const x = a || b && c && a;"), 2);
    assert_eq!(body("const x = a && b && c;").cyclomatic, 3);
    let f = body("const x = a?.b ?? 0;");
    assert_eq!((f.cognitive, f.cyclomatic), (0, 1));
}

#[test]
fn an_anonymous_callback_is_not_a_function_but_nests() {
    assert_eq!(cognitive("list.forEach(x => { n++; });"), 0);
    let f = body("list.forEach(x => { if (a) { n++; } });");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (2, 2, 1));
    let expression = body("list.forEach(function (x) { if (a) { n++; } });");
    assert_eq!(expression.cognitive, 2);
    assert_eq!(
        cognitive("list.forEach(x => list.forEach(y => { if (a) { n++; } }));"),
        3
    );
}

#[test]
fn a_named_function_inside_a_function_is_its_own_function() {
    let measured = js("function m(a) { if (a) { } const inner = (z) => { if (z) { return 1; } return 0; }; function other() {} }");
    assert_eq!(names(&measured), ["m", "m.inner", "m.other"]);
    assert_eq!(measured.functions[0].cognitive, 1);
    assert_eq!(measured.functions[1].cognitive, 1);
    assert_eq!(measured.functions[1].parameters, 1);
    assert!(measured
        .functions
        .iter()
        .all(|f| f.kind == FunctionKind::Function));
}

#[test]
fn functions_get_the_name_they_are_bound_to() {
    let measured = js("
        const f = function () {};
        let g; g = async (x) => x;
        exports.handler = function (e) {};
        module.exports = { run() {}, go: () => 1, 'quoted': function () {} };
        const h = function named() {};
        export default () => 1;
    ");
    assert_eq!(
        names(&measured),
        ["f", "g", "handler", "run", "go", "quoted", "named", "default"]
    );
}

#[test]
fn an_anonymous_function_at_module_level_is_measured_as_a_function() {
    let measured = js("
        router.get('/', async (req, res) => { if (req) { res.send(1); } });
        (function () { if (a) {} })();
    ");
    assert_eq!(names(&measured), ["<anonymous>", "<anonymous>#2"]);
    assert_eq!(measured.functions[0].parameters, 2);
    assert_eq!(measured.functions[0].cognitive, 1);
}

#[test]
fn switch_counts_once_and_each_case_adds_cyclomatic() {
    let f = body("switch (n) { case 1: n++; break; case 2: n--; break; default: n = 0; }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 3, 1));
}

#[test]
fn try_catch_counts_the_catch_and_nests_inside_it() {
    let f = body("try { if (a) { n++; } } catch (e) { if (b) { n--; } } finally { n = 0; }");
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 1 + 2, 4, 2)
    );
}

#[test]
fn labeled_break_counts_and_plain_break_does_not() {
    let labeled = body(
        "outer: for (let i = 0; i < n; i++) { for (let j = 0; j < n; j++) { if (a) { break outer; } } }",
    );
    assert_eq!(labeled.cognitive, 1 + 2 + 3 + 1);
    let plain =
        body("for (let i = 0; i < n; i++) { for (let j = 0; j < n; j++) { if (a) { break; } } }");
    assert_eq!(plain.cognitive, 1 + 2 + 3);
}

#[test]
fn recursion_adds_one() {
    let direct = js("function fact(n) { if (n <= 1) { return 1; } return n * fact(n - 1); }");
    assert_eq!(direct.functions[0].cognitive, 1 + 1);
    let bound = js("const f = (n) => n ? f(n - 1) : 0;");
    assert_eq!(bound.functions[0].cognitive, 1 + 1);
    let this = js("class K { m() { this.m(); } }");
    assert_eq!(this.functions[0].cognitive, 1);
    let other = js("class K { m(k) { k.m(); } }");
    assert_eq!(other.functions[0].cognitive, 0);
}

#[test]
fn class_members_are_methods_constructors_and_accessors() {
    let measured = js("class K extends B {
        static s = 1;
        field = () => { if (a) {} };
        #p = 3;
        constructor(a) { super(a); }
        get v() { return 1; }
        set v(z) {}
        static m() {}
        async *gen() {}
    }");
    let kinds: Vec<_> = measured.functions.iter().map(|f| f.kind).collect();
    assert_eq!(
        kinds,
        [
            FunctionKind::Method,
            FunctionKind::Constructor,
            FunctionKind::Accessor,
            FunctionKind::Accessor,
            FunctionKind::Method,
            FunctionKind::Method,
        ]
    );
    assert_eq!(
        names(&measured),
        [
            "K.field",
            "K.constructor",
            "K.v.get",
            "K.v.set",
            "K.m",
            "K.gen"
        ]
    );
    let class = &measured.types[0];
    assert_eq!(class.kind, TypeKind::Class);
    // Methods: get v, set v, m, gen and the arrow field. Fields: s and #p.
    assert_eq!((class.methods, class.fields), (5, 2));
}

#[test]
fn a_class_expression_without_a_name_gets_no_type_record() {
    let measured = js("const K = class { m() {} };");
    assert!(measured.types.is_empty());
    assert_eq!(measured.functions.len(), 1);
    let named = js("const K = class Named { m() {} };");
    assert_eq!(named.types.len(), 1);
}

#[test]
fn a_jsx_class_component_and_a_function_component() {
    let measured = js("
        class App extends React.Component {
            render() { return this.props.a ? <b>{this.props.a}</b> : null; }
        }
        const Row = ({ item }) => <li>{item.a && item.b ? 'x' : 'y'}</li>;
    ");
    assert_eq!(names(&measured), ["App.render", "Row"]);
    assert_eq!(measured.functions[0].cognitive, 1);
    // ternary 1, `&&` 1.
    assert_eq!(measured.functions[1].cognitive, 2);
    assert_eq!(measured.functions[1].parameters, 1);
}

#[test]
fn hooks_callbacks_count_toward_the_function_component() {
    let measured = tsx("
        export function App({ a }: Props): JSX.Element {
            const [s, setS] = useState<number>(0);
            useEffect(() => { if (s) { setS(1); } }, [s]);
            const handle = useCallback((e: Event) => { setS(2); }, []);
            return <div onClick={handle}>{s > 0 ? <b /> : null}</div>;
        }
    ");
    assert_eq!(names(&measured), ["App"]);
    // useEffect callback nests 1, its if costs 2; the ternary costs 1.
    let app = &measured.functions[0];
    assert_eq!((app.cognitive, app.cyclomatic), (2 + 1, 1 + 1 + 1));
}

#[test]
fn memo_wrapped_components_at_module_level_are_measured() {
    let measured = tsx("const Memo = React.memo(function Inner() { return null; });
        const Wrapped = React.memo(() => { if (a) {} return null; });");
    assert_eq!(names(&measured), ["Inner", "<anonymous>"]);
}

#[test]
fn typescript_declarations() {
    let measured = ts("
        enum Color { Red, Green }
        interface Props<T> { name: string; onX(a: number): void; readonly y?: T; (a: number): void }
        type Alias = { a: number };
        abstract class Base<T> implements Props<T> {
            private readonly z: number = 1;
            abstract run(a: number): void;
            constructor(private a: number, public b?: string) { super(); }
            get v(): number { return 1; }
            over(a: string): void;
            over(a: number): void;
            over(a: any): void {}
        }
        declare function decl(a: number): void;
        function over(a: string): void;
        function over(a: any): void {}
        namespace NS { export const k = 1; }
    ");
    let types: Vec<_> = measured
        .types
        .iter()
        .map(|t| (t.kind, t.methods, t.fields))
        .collect();
    assert_eq!(
        types,
        [
            (TypeKind::Enum, 0, 0),
            (TypeKind::Interface, 1, 2),
            // Methods: abstract run, get v, over (implementation). Fields: z
            // and the two constructor parameter properties.
            (TypeKind::Class, 3, 3),
        ]
    );
    // Signatures without a body are not functions.
    assert_eq!(
        names(&measured),
        ["Base.constructor", "Base.v.get", "Base.over", "over"]
    );
    assert_eq!(measured.functions[0].parameters, 2);
}

#[test]
fn constructor_parameter_properties_are_fields() {
    let measured = ts("
        class A {
            x = 1;
            constructor(private readonly r: number, readonly s: string, t: number, protected u = 2) {}
        }
    ");
    assert_eq!(
        (measured.types[0].methods, measured.types[0].fields),
        (0, 4)
    );
}

#[test]
fn a_generic_arrow_function_in_tsx() {
    let measured = tsx("export const useThing = <T,>(x: T): T => x;");
    assert_eq!(names(&measured), ["useThing"]);
    assert_eq!(measured.functions[0].parameters, 1);
}

#[test]
fn type_assertions_do_not_change_the_names_or_counts() {
    let measured = ts("const f = ((x: number) => x) as Fn; const g = (() => 1) satisfies Fn;");
    assert_eq!(names(&measured), ["f", "g"]);
}

#[test]
fn comments_are_not_counted_and_strings_are_one_operand() {
    let base = body("").halstead.total_operands;
    let f = body("// a comment\nn++; /* more */");
    assert_eq!(f.halstead.total_operands - base, 1);
    let s = body("const s = 'a b c'; const t = `x ${n} y`;");
    // s, 'a b c', t, x, n, y: the quoted string is one operand.
    assert_eq!(s.halstead.total_operands - base, 6);
}

#[test]
fn a_file_with_syntax_errors_is_flagged_and_still_measured() {
    let measured = measure(&Ecma(Dialect::JavaScript), "function m( { if (").expect("parses");
    assert!(measured.syntax_errors);
}

#[test]
fn jsx_in_a_typescript_file_is_a_syntax_error_but_not_in_tsx() {
    let source = "const A = () => <div>{1}</div>;";
    assert!(
        measure(&Ecma(Dialect::TypeScript), source)
            .expect("parses")
            .syntax_errors
    );
    assert_eq!(tsx(source).functions.len(), 1);
}

#[test]
fn a_very_deep_expression_does_not_overflow_the_stack() {
    let source = format!(
        "function m() {{ return {}1{}; }}",
        "(".repeat(20_000),
        ")".repeat(20_000)
    );
    assert!(measure(&Ecma(Dialect::JavaScript), &source).is_some());
}
