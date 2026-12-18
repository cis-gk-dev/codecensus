//! C#, JavaScript, JSX, TypeScript and TSX metrics at the CLI seam. The
//! expected numbers were computed by hand from the SonarSource rules and the
//! definitions in `src/extractors/metrics/`, not copied from the output.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use assert_cmd::Command;
use serde_json::Value;

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn scan(fixture_name: &str, args: &[&str]) -> String {
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(fixture(fixture_name))
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", FIXED_CLOCK, "--fixed-salt", "test-salt"])
        .args(args)
        .assert()
        .success();
    fs::read_to_string(out.path().join("codecensus-report.json")).unwrap()
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn plain(fixture_name: &str) -> Value {
    json(&scan(
        fixture_name,
        &["--privacy", "plain", "--confirm-plain"],
    ))
}

fn entity<'a>(report: &'a Value, section: &str, file: &str, kind: &str, name: &str) -> &'a Value {
    let id = format!("{file}#{kind}:{name}");
    report["metrics"][section]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id.as_str())
        .unwrap_or_else(|| panic!("no {id}"))
}

/// Cyclomatic, cognitive, max nesting, parameters and kind of a function.
type Shape = (u64, u64, u64, u64, &'static str);

fn check(report: &Value, file: &str, name: &str, expected: Shape) {
    let f = entity(report, "functions", file, "function", name);
    let number = |key: &str| f[key].as_u64().unwrap();
    assert_eq!(
        (
            number("cyclomatic"),
            number("cognitive"),
            number("max_nesting"),
            number("parameters"),
            f["kind"].as_str().unwrap()
        ),
        expected,
        "{file} {name}"
    );
}

fn members(report: &Value, file: &str, name: &str) -> (u64, u64) {
    let t = entity(report, "types", file, "type", name);
    (
        t["methods"].as_u64().unwrap(),
        t["fields"].as_u64().unwrap(),
    )
}

#[test]
fn csharp_metrics_match_hand_computed_values() {
    let report = plain("csharp-service");
    let service = "src/Orders/OrderService.cs";
    let reconcile = "OrderService.Reconcile(IEnumerable<Order>,IList<Order>,bool)";
    // foreach 1, foreach 2, if 3, if 3, `&&` 1, else if 1, goto 1, catch 3.
    check(&report, service, reconcile, (8, 15, 3, 3, "method"));
    assert_eq!(
        entity(&report, "functions", service, "function", reconcile)["length_lines"],
        38
    );
    // The local function is measured apart from the method around it.
    check(
        &report,
        service,
        &format!("{reconcile}.Audit(Order,Order)"),
        (2, 1, 0, 2, "function"),
    );
    // A switch expression counts once; each arm but the discard adds cyclomatic.
    check(
        &report,
        service,
        "OrderService.Describe(OrderStatus)",
        (3, 1, 1, 1, "method"),
    );
    // `&&` in a lambda counts; the lambda is not a function.
    check(
        &report,
        service,
        "OrderService.OpenOrdersAsync()",
        (2, 1, 0, 0, "method"),
    );
    check(
        &report,
        service,
        "OrderService.Failed.set()",
        (1, 0, 0, 0, "accessor"),
    );
    let rules = "src/Orders/OrderRules.cs";
    check(
        &report,
        rules,
        "OrderRules.Classify(object)",
        (6, 1, 1, 1, "method"),
    );
    // if 1, `||` 1, switch expression 1.
    check(
        &report,
        rules,
        "OrderRules.Weight(Order)",
        (5, 3, 1, 1, "method"),
    );
    assert_eq!(members(&report, service, "OrderService"), (5, 5));
    let order = "src/Orders/Order.cs";
    assert_eq!(
        entity(&report, "types", order, "type", "Order")["kind"],
        "record"
    );
    assert_eq!(
        entity(&report, "types", order, "type", "Money")["kind"],
        "struct"
    );
    let csharp = &report["metrics"]["languages"]["C#"];
    assert_eq!(csharp["files"], 5);
    assert_eq!(csharp["functions"]["cognitive"]["max"], 15);
}

#[test]
fn razor_and_aspx_are_counted_only_and_code_behind_is_parsed() {
    let report = plain("csharp-service");
    let coverage = &report["coverage"];
    assert_eq!(coverage["files_total"], 8);
    assert_eq!(coverage["parsed"], 5);
    assert_eq!(coverage["counted_only"], 3);
    assert_eq!(coverage["files_with_syntax_errors"], 1);
    let status = |id: &str| {
        coverage["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == id)
            .unwrap_or_else(|| panic!("no coverage record for {id}"))["status"]
            .clone()
    };
    for id in [
        "Views/Orders/Index.cshtml",
        "Pages/Legacy.aspx",
        "Components/Badge.razor",
    ] {
        assert_eq!(status(id), "counted_only", "{id}");
    }
    assert_eq!(status("Pages/Legacy.aspx.cs"), "parsed");
    let languages = report["metrics"]["languages"].as_object().unwrap();
    assert_eq!(languages.keys().collect::<Vec<_>>(), ["C#"]);
}

#[test]
fn javascript_metrics_match_hand_computed_values() {
    let report = plain("js-app");
    let server = "server.js";
    // if 1, `||` 1, if 1, `&&` 1, else if 1, `&&` 1.
    check(&report, server, "validate", (7, 6, 1, 2, "function"));
    // for 1, catch 1 + 1, if 1 + 2.
    check(&report, server, "retry", (4, 6, 3, 2, "function"));
    // A route callback at module level is a function; its `filter` callback is not.
    check(&report, server, "<anonymous>", (3, 2, 1, 2, "function"));
    check(&report, server, "<anonymous>#2", (2, 1, 0, 2, "function"));
    check(&report, server, "total", (1, 0, 0, 1, "function"));

    let list = "components/OrderList.jsx";
    check(&report, list, "OrderList.render", (2, 1, 0, 0, "method"));
    check(
        &report,
        list,
        "OrderList.handleChange",
        (1, 0, 0, 1, "method"),
    );
    check(
        &report,
        list,
        "OrderList.visible.get",
        (1, 0, 0, 0, "accessor"),
    );
    check(
        &report,
        list,
        "OrderList.constructor",
        (1, 0, 0, 1, "constructor"),
    );
    check(&report, list, "Badge", (2, 1, 0, 1, "function"));
    assert_eq!(members(&report, list, "OrderList"), (3, 1));

    let languages = &report["metrics"]["languages"];
    assert_eq!(languages["JavaScript"]["files"], 2);
    assert_eq!(languages["JSX"]["files"], 1);
    assert_eq!(report["coverage"]["files_with_syntax_errors"], 1);
}

#[test]
fn typescript_and_tsx_metrics_match_hand_computed_values() {
    let report = plain("ts-app");
    let types = "src/types.ts";
    // for 1, if 2, else 1.
    check(&report, types, "groupBy", (3, 4, 2, 2, "function"));
    // One switch; the overload signatures are not functions.
    check(&report, types, "describe", (3, 1, 1, 1, "function"));
    // A method named `get` is a method, not an accessor.
    check(&report, types, "Cache.get", (2, 1, 1, 1, "method"));
    assert_eq!(members(&report, types, "Cache"), (2, 1));
    assert_eq!(members(&report, types, "Repository"), (2, 1));
    assert_eq!(
        entity(&report, "types", types, "type", "Status")["kind"],
        "enum"
    );
    assert_eq!(
        entity(&report, "types", types, "type", "Order")["kind"],
        "interface"
    );

    // The useEffect callback nests: if 1 + 1, `&&` 1. useMemo `||` 1. if 1.
    // The ternary in the `map` callback costs 1 + 1.
    let tsx = "src/orders.tsx";
    check(&report, tsx, "OrderTable", (6, 7, 1, 1, "function"));
    check(&report, tsx, "useToggle", (1, 0, 0, 1, "function"));
    assert_eq!(
        report["metrics"]["functions"].as_array().unwrap().len(),
        6,
        "hooks callbacks are not functions of their own"
    );

    let languages = &report["metrics"]["languages"];
    assert_eq!(languages["TypeScript"]["files"], 2);
    assert_eq!(languages["TSX"]["files"], 1);
    assert_eq!(report["coverage"]["files_with_syntax_errors"], 1);
}

#[test]
fn hashed_and_aggregate_reports_leak_no_name() {
    let names: [(&str, &[&str]); 3] = [
        (
            "csharp-service",
            &[
                "OrderService",
                "OrderRules",
                "OrderStatus",
                "IOrderRepository",
                "Reconcile",
                "Audit",
                "Describe",
                "FindAsync",
                "Classify",
                "Weight",
                "WithTotal",
                "Money",
                "Legacy",
                "Page_Load",
                "Badge",
                "Heading",
                "Acme",
                "UnfinishedDraft",
                "Views",
                "Pages",
                "Components",
                ".cshtml",
                ".razor",
                ".aspx",
                ".cs",
            ],
        ),
        (
            "js-app",
            &[
                "validate",
                "retry",
                "loadOrders",
                "OrderList",
                "Badge",
                "handleChange",
                "render",
                "express",
                "server",
                "broken",
                "components",
                ".jsx",
                ".js",
            ],
        ),
        (
            "ts-app",
            &[
                "groupBy",
                "describe",
                "OrderTable",
                "useToggle",
                "Cache",
                "Repository",
                "Summary",
                "Cancelled",
                "handleClick",
                "broken",
                ".tsx",
                ".ts",
            ],
        ),
    ];
    for (name, leaks) in names {
        for level in ["hashed", "aggregate"] {
            let text = scan(name, &["--privacy", level]);
            for leak in leaks {
                assert!(!text.contains(leak), "{name} {level}: leaked {leak}");
            }
        }
    }
}

fn collect_keys(value: &Value, keys: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                keys.push(key.clone());
                collect_keys(inner, keys);
            }
        }
        Value::Array(items) => items.iter().for_each(|i| collect_keys(i, keys)),
        _ => {}
    }
}

#[test]
fn entity_ids_are_opaque_and_unique_and_aggregate_keeps_only_distributions() {
    for name in ["csharp-service", "js-app", "ts-app"] {
        let hashed = json(&scan(name, &[]));
        let plain = plain(name);
        let aggregate = json(&scan(name, &["--privacy", "aggregate"]));
        for section in ["functions", "types"] {
            let ids: Vec<&str> = hashed["metrics"][section]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["id"].as_str().unwrap())
                .collect();
            assert_eq!(
                ids.len(),
                plain["metrics"][section].as_array().unwrap().len()
            );
            let unique: BTreeSet<&str> = ids.iter().copied().collect();
            assert_eq!(unique.len(), ids.len(), "{name} {section} ids collide");
            assert!(ids
                .iter()
                .all(|id| id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit())));
            assert_eq!(aggregate["metrics"][section], serde_json::json!([]));
        }
        assert_eq!(
            aggregate["metrics"]["languages"],
            hashed["metrics"]["languages"]
        );
        let mut keys = Vec::new();
        collect_keys(&hashed, &mut keys);
        for key in keys {
            for word in [
                "threshold",
                "score",
                "grade",
                "rating",
                "severity",
                "risk",
                "smell",
                "verdict",
            ] {
                assert!(!key.contains(word), "{name}: verdict-like key `{key}`");
            }
        }
    }
}
