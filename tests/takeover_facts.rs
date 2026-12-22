//! Facts that change what taking over a system costs, end to end: whole trees
//! in, the report out. Each part has a tree that shows the fact and one that
//! only looks like it, and nothing of a tree's own names leaves in `hashed`.

use std::fs;

use assert_cmd::prelude::*;
use serde_json::{json, Value};
use std::process::Command;

fn scan(files: &[(&str, &str)], privacy: &str) -> Value {
    let tree = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = tree.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command
        .arg("scan")
        .arg(tree.path())
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "takeover-test", "--privacy", privacy]);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    command.assert().success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn plain(files: &[(&str, &str)]) -> Value {
    scan(files, "plain")
}

fn product_code(report: &Value) -> &Value {
    &report["inventory"]["roles"]["product"]["kinds"]["programming"]["code"]
}

#[test]
fn a_pro_file_is_prolog_only_when_it_has_a_clause() {
    let report = plain(&[
        (
            "android/app/proguard-rules.pro",
            "# keep\n-keep class com.acme.** { *; }\n-dontwarn com.acme.x\n",
        ),
        ("viewer/viewer.pro", "TEMPLATE = app\nSOURCES += main.cpp\n"),
        (
            "logic/family.pro",
            "parent(a, b).\nchild(X, Y) :- parent(Y, X).\n",
        ),
    ]);
    let prolog = &report["inventory"]["languages"]["Prolog"];
    assert_eq!(prolog["files"], 1);
    assert_eq!(prolog["code"], 2);
    assert_eq!(report["coverage"]["unknown_extensions"]["pro"], 2);
}

#[test]
fn unknown_extensions_and_domain_files_are_the_repositorys_own() {
    let report = plain(&[
        (".gitignore", "/exports/\n*.log\n"),
        ("drawings/a.dxf", "0\nSECTION\n"),
        ("drawings/b.sfc", "x\n"),
        ("models/part.obj", "v 0 0 0\n"),
        ("models/part.stl", "solid\n"),
        ("maps/area.geojson", "{}\n"),
        ("exports/c.dxf", "0\n"),
        ("exports/d.dcm", "x\n"),
        ("run.log", "x\n"),
    ]);
    let unknown = &report["coverage"]["unknown_extensions"];
    assert_eq!(unknown["dxf"], 1);
    assert_eq!(unknown["log"], Value::Null);
    assert_eq!(
        report["inventory"]["domain_files"],
        json!({"cad": 2, "gis": 1, "medical_imaging": 0, "audio": 0, "three_d": 2})
    );
}

#[test]
fn scripts_are_the_product_when_nothing_else_is() {
    let script = "import sys\n\n\ndef main():\n    print(sys.argv)\n\n\nmain()\n";
    let alone = plain(&[
        ("README.md", "# Render\n"),
        ("skills/render/scripts/render.py", script),
        ("skills/render/spec.json", "{\"a\": 1}\n"),
        ("schema.sql", "SELECT 1;\n"),
        ("install.sh", "echo a\n"),
        ("tests/test_render.py", "def test_a():\n    assert True\n"),
    ]);
    assert_eq!(product_code(&alone), 5, "render.py and the SQL");
    let beside = plain(&[("src/app.py", "x = 1\n"), ("scripts/render.py", script)]);
    assert_eq!(product_code(&beside), 1);
}

fn target<'a>(report: &'a Value, kind: &str) -> &'a Value {
    &report["inventory"]["application_targets"][kind]
}

const PUBSPEC: &str = "name: acme\ndependencies:\n  flutter:\n    sdk: flutter\n";
const RUNNER: &str =
    "#include <flutter/dart_project.h>\n#include <flutter/flutter_view_controller.h>\n\
     #include <windows.h>\n\n#include \"flutter_window.h\"\n#include \"utils.h\"\n\n\
     int APIENTRY wWinMain() {\n  Win32Window::Size size(1280, 720);\n  return 0;\n}\n";
const MAC_PLIST: &str = "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>\
     <key>CFBundlePackageType</key><string>APPL</string>\
     <key>LSMinimumSystemVersion</key><string>10.14</string></dict></plist>\n";
const MAC_WINDOW: &str =
    "import Cocoa\nimport FlutterMacOS\n\nclass MainFlutterWindow: NSWindow {\n  \
     override func awakeFromNib() {\n    super.awakeFromNib()\n  }\n}\n";

#[test]
fn an_unused_flutter_template_is_only_a_possible_application() {
    let ci = |command: &str| {
        format!("on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: {command}\n")
    };
    let tree = |ci: &'static str, window: &'static str| {
        plain(&[
            ("pubspec.yaml", PUBSPEC),
            ("windows/runner/main.cpp", RUNNER),
            ("macos/Runner/Info.plist", MAC_PLIST),
            ("macos/Runner/MainFlutterWindow.swift", window),
            (".github/workflows/a.yml", ci),
        ])
    };
    let leaked = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    let unused = tree(leaked(ci("flutter build appbundle --release")), MAC_WINDOW);
    for kind in ["windows_desktop", "macos_app"] {
        let target = target(&unused, kind);
        assert_eq!(target["files"], 0, "{kind}");
        assert_eq!(target["possible_files"], 1, "{kind}");
        assert_eq!(target["evidence"], json!({}), "{kind}");
        assert_eq!(target["versions"], json!({}), "{kind}");
    }
    let built = tree(leaked(ci("flutter build windows")), MAC_WINDOW);
    assert_eq!(target(&built, "windows_desktop")["files"], 1);
    assert_eq!(target(&built, "windows_desktop")["possible_files"], 0);
    assert_eq!(target(&built, "macos_app")["files"], 0);
    let by_variable = tree(leaked(ci("flutter build ${{ matrix.os }}")), MAC_WINDOW);
    assert_eq!(target(&by_variable, "windows_desktop")["files"], 1);
    let edited = tree(
        leaked(ci("flutter test")),
        "import Cocoa\nimport FlutterMacOS\nimport window_manager\n\nclass MainFlutterWindow: NSWindow {}\n",
    );
    assert_eq!(target(&edited, "macos_app")["files"], 1);
    let native = plain(&[("macos/Runner/Info.plist", MAC_PLIST)]);
    assert_eq!(
        target(&native, "macos_app")["files"],
        1,
        "no Flutter project"
    );
}

#[test]
fn a_worker_that_only_receives_events_is_not_a_web_service() {
    let worker = |entry: &str| {
        plain(&[
            ("wrangler.jsonc", "{ \"main\": \"src/index.ts\" }\n"),
            ("src/index.ts", entry),
        ])
    };
    let email = worker(
        "export default {\n  async email(message, env) { await message.forward('a'); },\n\
         } satisfies ExportedHandler;\n",
    );
    assert_eq!(target(&email, "web_service")["files"], 0);
    assert_eq!(target(&email, "event_worker")["files"], 1);
    assert_eq!(
        email["inventory"]["worker_handlers"],
        json!({"fetch": 0, "email": 1, "scheduled": 0, "queue": 0, "tail": 0})
    );
    let both = worker(
        "const handler = { fetch: serve, async scheduled() {} };\nexport default handler;\n",
    );
    assert_eq!(target(&both, "web_service")["files"], 1);
    assert_eq!(target(&both, "event_worker")["files"], 0);
    assert_eq!(both["inventory"]["worker_handlers"]["scheduled"], 1);
    // What the entry exports cannot be read: a request handler as before.
    let framework = worker("const app = new Hono();\nexport default app;\n");
    assert_eq!(target(&framework, "web_service")["files"], 1);
    let spread = worker("export default { ...base, async email() {} };\n");
    assert_eq!(target(&spread, "web_service")["files"], 1);
}

#[test]
fn pages_with_no_server_are_static() {
    let web = |files: &[(&str, &str)]| {
        let report = plain(files);
        let target = target(&report, "web_app");
        (target["files"].clone(), target["static_files"].clone())
    };
    let vite = ("package.json", r#"{"devDependencies":{"vite":"7"}}"#);
    assert_eq!(
        web(&[vite, ("index.html", "<p>a</p>\n")]),
        (json!(1), json!(1))
    );
    let astro = r#"{"dependencies":{"astro":"5"}}"#;
    assert_eq!(web(&[("package.json", astro)]), (json!(1), json!(1)));
    let adapter = r#"{"dependencies":{"astro":"5","@astrojs/node":"9"}}"#;
    assert_eq!(web(&[("package.json", adapter)]), (json!(1), json!(0)));
    let next = ("package.json", r#"{"dependencies":{"next":"15"}}"#);
    assert_eq!(web(&[next]), (json!(1), json!(0)));
    assert_eq!(
        web(&[
            next,
            ("next.config.mjs", "export default { output: 'export' };\n")
        ]),
        (json!(1), json!(1))
    );
    let own = plain(&[("package.json", r#"{"dependencies":{"express":"4"}}"#)]);
    assert_eq!(target(&own, "web_service")["static_files"], 0);
}

#[test]
fn a_model_of_an_installed_package_is_not_a_missing_model() {
    let report = plain(&[
        (".gitignore", ".venv/\n/dist/\n/models/\n"),
        (".venv/lib/python3.12/site-packages/demo/a.onnx", "x"),
        ("dist/App/b.onnx", "x"),
        ("models/c.onnx", "x"),
        ("src/d.onnx", "x"),
    ]);
    let onnx = &report["ecosystems"]["machine_learning"]["formats"]["onnx"];
    assert_eq!(onnx["files"], 1);
    assert_eq!(onnx["gitignored"], 1, "models/c.onnx");
}
