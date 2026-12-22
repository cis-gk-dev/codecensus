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

fn hosts(report: &Value) -> (u64, u64, Vec<String>) {
    let hosts = &report["touchpoints"]["external_hosts"];
    let names = hosts["unrecognized_names"].as_array();
    (
        hosts["recognized"].as_u64().unwrap(),
        hosts["own"].as_u64().unwrap(),
        names
            .into_iter()
            .flatten()
            .map(|name| name.as_str().unwrap().replace("external:", ""))
            .collect(),
    )
}

#[test]
fn markup_shows_what_a_page_loads_and_where_it_posts() {
    let report = plain(&[
        (
            "index.html",
            "<!doctype html>\n<head>\n<link rel=\"canonical\" href=\"https://acme-shop.jp/\">\n\
             <link href='https://fonts.acme-cdn.com/a.css' rel=stylesheet>\n\
             <script src=\"//widgets.acme-chat.io/v1.js\" async></script>\n\
             <script>const u = '<img src=\"https://in-a-script.co/x\">';</script>\n</head>\n\
             <!-- <script src=\"https://in-a-comment.co/x.js\"></script> -->\n\
             <a href=\"https://a-link.co/\">x</a>\n\
             <iframe src=\"https://www.google.com/maps?q=a\"></iframe>\n\
             <form method=post action=\"https://forms.acme-mail.co/f/1\"></form>\n\
             <img src=\"/logo.png\"><img src=\"https://acme-shop.jp/og.png\">\n",
        ),
        (
            "src/Card.vue",
            "<template><img src=\"https://img.acme-photos.co/a.png\"></template>\n<script>\nexport default {};\n</script>\n",
        ),
        ("docs/api.html", "<script src=\"https://in-the-docs.co/a.js\"></script>\n"),
    ]);
    assert_eq!(
        hosts(&report),
        (
            1,
            1,
            [
                "fonts.acme-cdn.com",
                "forms.acme-mail.co",
                "img.acme-photos.co",
                "widgets.acme-chat.io"
            ]
            .map(String::from)
            .to_vec()
        )
    );
    assert_eq!(
        report["touchpoints"]["providers"]["google_maps"]["files"],
        1
    );
}

#[test]
fn hosts_of_json_the_code_reads_docker_and_nested_variables() {
    let report = plain(&[
        (
            "src/app.ts",
            "import photos from './photos.json';\nimport more from '@/data/more.json';\n\
             const bundles = JSON.parse(readFileSync(join(root, 'bundles.json'), 'utf8'));\n",
        ),
        ("src/photos.json", "{\"a\": [\"https://img.brand-one.co/1.jpg\", \"https://img.brand-one.co/2.jpg\"]}\n"),
        ("src/data/more.json", "{\"a\": \"https://img.brand-two.co/1.jpg\"}\n"),
        ("other/more.json", "{\"a\": \"https://not-imported.co\"}\n"),
        ("src/unread.json", "{\"a\": \"https://unread.co\"}\n"),
        ("etc/bundles.json", "{\"mcp\": {\"url\": \"https://mcp.linear.app/mcp\"}}\n"),
        (
            "wrangler.jsonc",
            "{ \"vars\": { \"SITE_URL\": \"https://shop.acme.workers.dev\",\n\
             \"MAP\": { \"a\": { \"webhooks\": [\"https://hooks.acme-inside.co/x\"] } } },\n\
             \"routes\": [{ \"pattern\": \"acme-shop.jp/*\", \"zone_name\": \"acme-shop.jp\" }] }\n",
        ),
        (
            "Dockerfile",
            "FROM node:22\n# https://in-a-comment.co\nRUN curl -fsSL https://get.acme-tool.co/install.sh | sh\n\
             RUN git config --system credential.https://git.acme-code.co.helper '!x'\n",
        ),
    ]);
    let hosts_found = hosts(&report);
    assert_eq!((hosts_found.0, hosts_found.1), (1, 2));
    assert_eq!(
        hosts_found.2,
        [
            "get.acme-tool.co",
            "git.acme-code.co",
            "hooks.acme-inside.co",
            "img.brand-one.co",
            "img.brand-two.co"
        ]
    );
    assert_eq!(report["touchpoints"]["external_hosts"]["only_in_json"], 2);
    assert_eq!(report["touchpoints"]["providers"]["linear"]["files"], 1);
}

#[test]
fn the_products_own_address_is_not_an_external_system() {
    let own = |files: &[(&str, &str)]| {
        let mut files = files.to_vec();
        files.push(("src/a.js", "fetch('https://acme-shop.jp/api');\n"));
        let found = hosts(&plain(&files));
        (found.1, found.2.len())
    };
    for files in [
        &[("CNAME", "acme-shop.jp\n")][..],
        &[(
            "public/robots.txt",
            "User-agent: *\nSitemap: https://acme-shop.jp/sitemap.xml\n",
        )],
        &[(
            "public/sitemap.xml",
            "<urlset><url><loc>https://acme-shop.jp/a</loc></url></urlset>\n",
        )],
        &[("package.json", "{\"homepage\": \"https://acme-shop.jp\"}\n")],
        &[(
            "astro.config.mjs",
            "export default defineConfig({ site: 'https://acme-shop.jp' });\n",
        )],
        &[(
            ".env.example",
            "NEXT_PUBLIC_SITE_URL=https://acme-shop.jp\n",
        )],
        &[(
            "src/site.ts",
            "export const SITE_URL = 'https://acme-shop.jp';\n",
        )],
    ] {
        assert_eq!(own(files), (1, 0), "{}", files[0].0);
    }
    assert_eq!(own(&[("README.md", "https://acme-shop.jp\n")]), (0, 1));
    // The home page of a repository on a shared host names no address of its own.
    let shared = hosts(&plain(&[
        (
            "package.json",
            "{\"homepage\": \"https://github.com/acme/shop#readme\"}\n",
        ),
        ("src/a.js", "open('https://github.com/acme/other');\n"),
    ]));
    assert_eq!((shared.1, shared.2.len()), (0, 1));
    // A sentence with an address in it is not an address the code calls.
    let prose = hosts(&plain(&[(
        "src/a.js",
        "const source = 'https://papers.acme.co/chart.txt, as published';\n",
    )]));
    assert_eq!(prose.2.len(), 0);
}

#[test]
fn a_service_behind_a_command_or_a_token_is_named() {
    let github = |files: &[(&str, &str)]| {
        plain(files)["touchpoints"]["providers"]["github"]["files"].clone()
    };
    for (name, files) in [
        ("spawned", &[("src/a.ts", "spawn('gh', ['pr', 'create']);\n")][..]),
        ("shell line", &[("src/a.py", "subprocess.run('cd x && gh pr list', shell=True)\n")]),
        ("list", &[("src/a.py", "subprocess.run(['gh', 'api', path])\n")]),
        (
            "image",
            &[("Dockerfile", "FROM node:22\nRUN git config --system a.helper '!gh auth git-credential'\n")],
        ),
        (
            "token and clone",
            &[(
                "src/a.ts",
                "const t = process.env.GITHUB_TOKEN;\nexec(`git clone ${u}`);\nconst u = `https://x:${t}@github.com/acme/a.git`;\n",
            )],
        ),
        (
            "token elsewhere",
            &[
                ("config/bundles.json", "{\"tokenEnv\": \"GITHUB_TOKEN\"}\n"),
                ("src/a.ts", "export const base = 'https://github.com';\n"),
            ],
        ),
    ] {
        assert_eq!(github(files), 1, "{name}");
    }
    for (name, files) in [
        ("token alone", &[("src/a.ts", "const t = process.env.GITHUB_TOKEN;\n")][..]),
        ("link alone", &[("src/a.ts", "open('https://github.com/acme/a');\n")]),
        ("a word", &[("src/a.ts", "run('gh');\nlog('gh pr');\n")]),
        (
            "CI",
            &[(
                ".github/workflows/a.yml",
                "on: push\njobs:\n  a:\n    runs-on: x\n    steps:\n      - run: gh pr list\n        env:\n          GITHUB_TOKEN: a\n",
            )],
        ),
    ] {
        assert_eq!(github(files), Value::Null, "{name}");
    }
}

#[test]
fn a_provider_says_in_which_part_it_was_seen() {
    let report = plain(&[
        (
            "src/a.ts",
            "import Stripe from 'stripe';\nfetch('https://api.openai.com/v1');\n",
        ),
        (
            "tests/a.test.ts",
            "fetch('https://api.openai.com/v1');\nfetch('https://api.x.ai/v1');\n",
        ),
        (
            "scripts/seed.ts",
            "import { Client } from '@notionhq/client';\n",
        ),
        ("scripts/pr.sh", "#!/bin/sh\ngh pr create --fill\n"),
        (
            "docs/board/app.js",
            "fetch('https://api.linear.app/graphql');\n",
        ),
        ("Dockerfile", "FROM node:22\nRUN gh auth status\n"),
    ]);
    let touchpoints = &report["touchpoints"];
    let one = json!({"files": 1, "evidence": 1});
    assert_eq!(
        touchpoints["providers_by_role"],
        json!({
            "openai": {"product": one, "test": one},
            "stripe": {"product": one},
            "xai": {"test": one},
            "notion": {"tooling": one},
            "github": {"product": one, "tooling": one},
            "linear": {"documentation": one},
        })
    );
    let product: Vec<&String> = touchpoints["providers"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    assert_eq!(product, ["github", "openai", "stripe"]);
    assert_eq!(touchpoints["providers_by_category"]["business_data"], 1);
}
