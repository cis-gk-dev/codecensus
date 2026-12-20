//! Unit tests of the Swift measurements.

use super::measure::{measure, FunctionMeasure, Measured};
use super::swift::Swift;
use crate::report::{FunctionKind, TypeKind};

fn parse(source: &str) -> Measured {
    let measured = measure(&Swift, source).expect("parses");
    assert!(!measured.syntax_errors, "{source}");
    measured
}

/// The single function whose body is `body`.
fn body(body: &str) -> FunctionMeasure {
    let source = format!("func m(_ a: Bool, b: Bool, n: Int) {{\n{body}\n}}\n");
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
fn an_empty_function_is_the_baseline() {
    let f = body("");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (0, 1, 0));
    assert_eq!(f.parameters, 3);
    assert_eq!(f.name, "m(_:b:n:)");
}

#[test]
fn nested_ifs_and_guards_pay_for_nesting() {
    let f = body("if a { if b { guard a else { return } } }");
    assert_eq!(
        (f.cognitive, f.cyclomatic, f.max_nesting),
        (1 + 2 + 3, 4, 3)
    );
}

#[test]
fn else_if_chains_are_flat() {
    let f = body("if a { n += 1 } else if b { n -= 1 } else if a { n = 0 } else { n = 1 }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (4, 4, 1));
}

#[test]
fn if_let_counts_as_one_decision() {
    let f = body("let x: Int? = nil\nif let y = x, y > 1 { n = y }");
    assert_eq!((f.cognitive, f.cyclomatic), (1, 2));
}

#[test]
fn switch_counts_once_and_each_case_but_default() {
    let f = body("switch n { case 1: break\ncase 2, 3: break\ndefault: break }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (1, 3, 1));
}

#[test]
fn loops_catch_ternary_and_nil_coalescing() {
    let f = body(
        "for _ in 0..<n { while a { } }\nrepeat { } while b\nlet q = a ? 1 : 2\nlet r: Int? = nil\nn = r ?? 0",
    );
    assert_eq!(f.cyclomatic, 1 + 2 + 1 + 1 + 1);
    let f = body("do { try g() } catch let e as E { } catch { }");
    assert_eq!((f.cognitive, f.cyclomatic, f.max_nesting), (2, 3, 1));
}

#[test]
fn a_run_of_one_boolean_operator_counts_once() {
    let f = body("if a && b && a { }");
    assert_eq!((f.cyclomatic, f.cognitive), (4, 2));
}

#[test]
fn closures_inside_a_function_nest_and_are_not_functions() {
    let f = body("let g = { (x: Int) in if a { n = x } }");
    assert_eq!((f.cognitive, f.cyclomatic), (2, 2));
}

#[test]
fn a_property_closure_is_an_anonymous_function() {
    let measured = parse("struct S { let f = { (x: Int) in x + 1 } }");
    let f = function(&measured, "S.<anonymous>");
    assert_eq!((f.kind, f.parameters), (FunctionKind::Function, 1));
}

#[test]
fn a_recursive_call_adds_one() {
    let measured = parse("func f(_ n: Int) -> Int { return n == 0 ? 0 : f(n - 1) }");
    assert_eq!(measured.functions[0].cognitive, 1 + 1);
}

#[test]
fn types_members_and_kinds() {
    let source = "\
public final class Cart: Base {
    var items: [Int] = []
    let id: Int
    var total: Int { items.count }
    var name: String { get { \"a\" } set { } }
    var seen = 0 { didSet { print(seen) } }
    init(id: Int) { self.id = id }
    init?(raw: Int) { return nil }
    deinit { }
    func add(_ item: Int, to cart: Int = 3) async throws -> Int { return 1 }
    func add(_ item: Int) -> Int { return 1 }
    subscript(i: Int) -> Int { return i }
}
struct S { static func f() {} }
enum E { case a, b
    func g() {} }
protocol P { func h(); var p: Int { get } }
extension Array<Int>: P { func h() {}; var p: Int { 1 } }
actor A { }
";
    let measured = parse(source);
    let t = |name: &str| {
        measured
            .types
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no type {name}"))
    };
    assert_eq!(
        (t("Cart").kind, t("Cart").methods, t("Cart").fields),
        (TypeKind::Class, 3, 5)
    );
    assert_eq!(t("S").kind, TypeKind::Struct);
    assert_eq!(
        (t("E").kind, t("E").methods, t("E").fields),
        (TypeKind::Enum, 1, 0)
    );
    assert_eq!(
        (t("P").kind, t("P").methods, t("P").fields),
        (TypeKind::Interface, 1, 1)
    );
    assert_eq!(t("Array").kind, TypeKind::Extension);
    assert_eq!(t("A").kind, TypeKind::Class);

    let kinds = |name: &str| function(&measured, name).kind;
    assert_eq!(kinds("Cart.init(id:)"), FunctionKind::Constructor);
    assert_eq!(kinds("Cart.init(raw:)"), FunctionKind::Constructor);
    assert_eq!(kinds("Cart.deinit"), FunctionKind::Method);
    assert_eq!(kinds("Cart.add(_:to:)"), FunctionKind::Method);
    assert_eq!(kinds("Cart.add(_:)"), FunctionKind::Method);
    assert_eq!(kinds("Cart.total"), FunctionKind::Accessor);
    assert_eq!(kinds("Cart.name"), FunctionKind::Accessor);
    assert_eq!(kinds("Cart.name="), FunctionKind::Accessor);
    assert_eq!(kinds("Cart.seen.didSet"), FunctionKind::Accessor);
    assert_eq!(kinds("S.f()"), FunctionKind::Method);
    assert_eq!(kinds("P.h()"), FunctionKind::Method);
    assert_eq!(function(&measured, "Cart.add(_:to:)").parameters, 2);
}
