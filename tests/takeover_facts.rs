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
        (
            target["files"].clone(),
            target["without_backend_files"].clone(),
        )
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
    assert_eq!(target(&own, "web_service")["without_backend_files"], 0);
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

#[test]
fn a_signed_request_is_a_webhook_whatever_its_path() {
    let surface = |files: &[(&str, &str)]| plain(files)["touchpoints"]["http_surface"].clone();
    let line = surface(&[(
        "server/api/inbound/line.post.ts",
        "export default defineEventHandler(async (event) => {\n\
         const signature = getHeader(event, 'x-line-signature');\n  return ok(signature);\n});\n",
    )]);
    assert_eq!(line["webhook_handlers"], 0);
    assert_eq!(line["webhook_handlers_by_signature"], 1);
    let named = surface(&[(
        "src/app.ts",
        "import express from 'express';\nconst app = express();\n\
         app.post('/webhooks/stripe', (req) => check(req.headers['stripe-signature']));\n",
    )]);
    assert_eq!(named["webhook_handlers"], 1);
    assert_eq!(named["webhook_handlers_by_signature"], 0, "counted once");
    let helper = surface(&[(
        "src/verify.ts",
        "export const verify = (req) => req.headers.get('x-slack-signature');\n",
    )]);
    assert_eq!(helper["webhook_handlers_by_signature"], 0, "serves nothing");
    let provider = plain(&[(
        "src/verify.ts",
        "export const verify = (req) => req.headers.get('x-line-signature');\n",
    )]);
    assert_eq!(provider["touchpoints"]["providers"]["line"]["files"], 1);
}

#[test]
fn posts_to_a_webhook_address_are_outbound() {
    let outbound =
        |path: &str, text: &str| plain(&[(path, text)])["touchpoints"]["outbound_webhooks"].clone();
    for (path, text) in [
        (
            "src/a.ts",
            "await fetch(config.webhookUrl, { method: 'POST' });\n",
        ),
        ("src/a.ts", "await fetch(process.env.ALERT_WEBHOOK_URL);\n"),
        (
            "src/a.ts",
            "axios.post(`${webhook_url}?wait=true`, body);\n",
        ),
        ("src/a.py", "requests.post(WEBHOOK_URL, json=body)\n"),
        (
            "src/a.ts",
            "const map = parse(env.DISCORD_WEBHOOK_MAPPING);\n",
        ),
        ("src/a.ts", "await sendWebhook(input.webhookUrl, body);\n"),
        (
            "src/a.ts",
            "const url = (vars.NOTE_WEBHOOK_URL ?? '').trim();\n",
        ),
    ] {
        assert_eq!(
            outbound(path, text),
            json!({"files": 1, "evidence": 1}),
            "{text}"
        );
    }
    for text in [
        "fetch('/api/webhooks', { method: 'POST' });\n",
        "const secret = process.env.STRIPE_WEBHOOK_SECRET;\nfetch(url);\n",
        "app.post(webhookPath, handler);\n",
        "app.post(config.webhookEndpoint, handler);\n",
        "bot.setWebhook(process.env.WEBHOOK_URL);\n",
        "bot.setWebhook(process.env.TELEGRAM_WEBHOOK_URL);\n",
        "sendMail(user.address);\n",
    ] {
        assert_eq!(
            outbound("src/a.ts", text),
            json!({"files": 0, "evidence": 0}),
            "{text}"
        );
    }
}

#[test]
fn alarms_and_android_jobs_are_schedules() {
    let schedules =
        |path: &str, text: &str| plain(&[(path, text)])["touchpoints"]["schedules"].clone();
    let one = json!({"files": 1, "evidence": 1});
    let room =
        "export class Room {\n  async plan() { await this.ctx.storage.setAlarm(Date.now()); }\n\
                async alarm() {}\n}\n";
    assert_eq!(
        schedules("src/room.js", room),
        json!({"durable_object_alarm": one})
    );
    assert_eq!(schedules("src/clock.js", "clock.setAlarm(7);\n"), json!({}));
    let java = |import: &str| format!("package a;\nimport {import};\nclass A {{}}\n");
    for (import, kind) in [
        ("android.app.AlarmManager", "android_alarm"),
        ("androidx.work.WorkManager", "android_work"),
        ("android.app.job.JobScheduler", "android_job"),
    ] {
        assert_eq!(
            schedules("app/A.java", &java(import)),
            json!({kind: one}),
            "{import}"
        );
    }
    assert_eq!(
        schedules("app/A.java", &java("android.app.AlertDialog")),
        json!({})
    );
}

#[test]
fn paths_a_middleware_compares_are_not_handlers() {
    let guard = "export const onRequest = defineMiddleware(async ({ url }, next) => {\n\
                 const { pathname } = url;\n  if (pathname === '/admin' || pathname.startsWith('/api/')) return new Response(null, { status: 403 });\n\
                 return next();\n});\n";
    let surface = plain(&[
        ("package.json", r#"{"dependencies":{"astro":"5"}}"#),
        ("src/middleware.ts", guard),
        (
            "src/pages/api/me.ts",
            "export const GET = async () => new Response('a');\n",
        ),
    ])["touchpoints"]["http_surface"]
        .clone();
    assert_eq!(surface["routes"], json!({"astro": 1}));
    assert_eq!(surface["middleware_paths"], 2);
    let redirect =
        "const home = (url) => url.pathname.startsWith('//') ? new Response(null) : url;\n";
    let other_site = plain(&[("src/index.ts", redirect)])["touchpoints"]["http_surface"].clone();
    assert_eq!(other_site["routes"], json!({}));
    let worker = plain(&[("src/index.ts", guard)])["touchpoints"]["http_surface"].clone();
    assert_eq!(worker["routes"], json!({"path_comparison": 2}));
    assert_eq!(worker["middleware_paths"], 0);
}

#[test]
fn swift_variables_and_pass_codes_are_counted() {
    let variables = |path: &str, text: &str| {
        plain(&[(path, text)])["touchpoints"]["environment_variables"].clone()
    };
    assert_eq!(
        variables(
            "Sources/App/A.swift",
            "import Foundation\nlet a = ProcessInfo.processInfo.environment[\"ACME_PORT\"] ?? \"\"\n\
             let environment = ProcessInfo.processInfo.environment\nlet b = environment[\"ACME_TOKEN\"]\n\
             let c = getenv(\"ACME_HOME\")\n",
        ),
        json!({"names": 3, "credential_like": 1})
    );
    assert_eq!(
        variables(
            "Sources/App/A.swift",
            "let b = environment[\"A_KEY\"]\nlet c = theme[\"B_KEY\"]\n"
        ),
        json!({"names": 0, "credential_like": 0})
    );
    assert_eq!(
        variables(
            "src/a.ts",
            "f(process.env.STUDIO_PASSCODE, process.env.DOOR_PIN, process.env.PINNED, process.env.SPIN_RATE);\n",
        ),
        json!({"names": 4, "credential_like": 2})
    );
}

#[test]
fn screens_and_sessions_that_are_recorded() {
    let touchpoints = |path: &str, text: &str| plain(&[(path, text)])["touchpoints"].clone();
    for (path, text) in [
        ("src/a.ts", "navigator.mediaDevices.getDisplayMedia({ video: true });\n"),
        ("Sources/A.swift", "import ScreenCaptureKit\n"),
        ("Info.plist", "<plist><dict>\n<key>NSScreenCaptureUsageDescription</key><string>a</string>\n</dict></plist>\n"),
        ("app/A.java", "import android.media.projection.MediaProjection;\nclass A {}\n"),
    ] {
        assert_eq!(touchpoints(path, text)["devices"]["screen_capture"]["files"], 1, "{path}");
    }
    let replay = |path: &str, text: &str| touchpoints(path, text)["session_replay"].clone();
    let expected = |masking: u64| json!({"files": 1, "input_masking_off": masking});
    assert_eq!(
        replay(
            "src/a.ts",
            "posthog.init(key, { disable_session_recording: false, session_recording: { maskAllInputs: false } });\n",
        ),
        expected(1)
    );
    for text in [
        "Sentry.init({ integrations: [Sentry.replayIntegration()], replaysSessionSampleRate: 0.1 });\n",
        "posthog.init(key, { session_recording: { maskAllInputs: true } });\n",
        "LogRocket.init('acme/a');\n",
        "datadogRum.init({ sessionReplaySampleRate: 20 });\n",
    ] {
        assert_eq!(replay("src/a.ts", text), expected(0), "{text}");
    }
    assert_eq!(
        replay("lib/a.dart", "void f() { config.sessionReplay = true; }\n"),
        expected(0)
    );
    for text in [
        "posthog.init(key, { disable_session_recording: true });\n",
        "datadogRum.init({ sessionReplaySampleRate: 0 });\n",
        "const form = { maskAllInputs: false };\n",
    ] {
        assert_eq!(
            replay("src/a.ts", text),
            json!({"files": 0, "input_masking_off": 0}),
            "{text}"
        );
    }
}

#[test]
fn tables_that_code_creates_are_counted_by_name() {
    let report = plain(&[
        (
            "db/init.sql",
            "CREATE TABLE users (id int);\n-- CREATE TABLE old (id int);\nCREATE TABLE \"public\".\"orders\" (id int);\n",
        ),
        (
            "src/db.ts",
            "db.exec(`CREATE TABLE IF NOT EXISTS users (id int);\n  create table notes(id int); CREATE TEMP TABLE scratch (id int)`);\n\
             db.exec('CREATE TABLE IF NOT EXISTS notes (id int)');\nconst help = 'Create table view for users';\n\
             db.exec(`CREATE TABLE ${name} (id int)`);\n",
        ),
        ("app/store.py", "cur.execute('CREATE TABLE cache AS SELECT 1')\n"),
        (
            "migrations/0002.sql",
            "CREATE TABLE `__new_users` (id int);\nDROP TABLE `users`;\nALTER TABLE `__new_users` RENAME TO `users`;\n",
        ),
        ("tests/db.test.ts", "db.exec('CREATE TABLE only_in_a_test (id int)');\n"),
    ]);
    assert_eq!(
        report["invisible_logic"]["created_tables"],
        json!({"in_code": 3, "in_sql_files": 2, "in_both": 1})
    );
}

fn migrations(files: &[(&str, &str)]) -> (Value, Value) {
    let infra = plain(files)["infra"].clone();
    (
        infra["migration_tools"].clone(),
        infra["ops"]["migrations"].clone(),
    )
}

#[test]
fn every_migration_tool_is_recognized_by_its_own_files() {
    let ef = "using Microsoft.EntityFrameworkCore.Migrations;\nclass A : Migration {\n\
              protected override void Up(MigrationBuilder migrationBuilder) { migrationBuilder.CreateTable(name: \"a\"); }\n}\n";
    for (tool, path, text) in [
        (
            "prisma",
            "prisma/migrations/1_a/migration.sql",
            "CREATE TABLE a (x int);\n",
        ),
        (
            "prisma",
            "compose.yaml",
            "services:\n  m:\n    command: [\"pnpm\", \"prisma\", \"migrate\", \"deploy\"]\n",
        ),
        (
            "drizzle",
            "drizzle/meta/_journal.json",
            "{\"entries\": []}\n",
        ),
        (
            "knex",
            "migrations/1_a.js",
            "exports.up = (knex) => knex.schema.createTable('a');\n",
        ),
        (
            "typeorm",
            "src/migrations/1.ts",
            "export class A implements MigrationInterface {}\n",
        ),
        (
            "sequelize",
            "migrations/1.js",
            "module.exports = { up: (queryInterface) => {} };\n",
        ),
        ("flyway", "db/V1__a.sql", "CREATE TABLE a (x int);\n"),
        (
            "liquibase",
            "db/changelog/a.yaml",
            "databaseChangeLog:\n  - changeSet:\n      id: 1\n",
        ),
        ("entity_framework", "Data/Migrations/1_A.cs", ef),
        (
            "alembic",
            "alembic/versions/1_a.py",
            "from alembic import op\ndown_revision = None\n",
        ),
        (
            "django",
            "shop/migrations/0001_initial.py",
            "from django.db import migrations\nclass Migration(migrations.Migration):\n    pass\n",
        ),
        (
            "rails",
            "db/migrate/1_a.rb",
            "class A < ActiveRecord::Migration[7.1]\nend\n",
        ),
        (
            "laravel",
            "database/migrations/1_a.php",
            "<?php\nuse Illuminate\\Database\\Migrations\\Migration;\n",
        ),
        (
            "supabase",
            "supabase/migrations/1_a.sql",
            "CREATE TABLE a (x int);\n",
        ),
        (
            "golang_migrate",
            "migrations/1_a.up.sql",
            "CREATE TABLE a (x int);\n",
        ),
        (
            "goose",
            "migrations/1_a.sql",
            "-- +goose Up\nCREATE TABLE a (x int);\n",
        ),
    ] {
        let (tools, facts) = migrations(&[(path, text)]);
        assert_eq!(tools[tool], 1, "{tool}: {tools}");
        assert!(facts["tools"].as_u64() > Some(0), "{tool}");
    }
    let (tools, facts) = migrations(&[
        (
            "wrangler.toml",
            "name = \"a\"\n[[d1_databases]]\nbinding = \"DB\"\n",
        ),
        ("migrations/0001.sql", "CREATE TABLE a (x int);\n"),
    ]);
    assert_eq!(tools, json!({"cloudflare_d1": 1}));
    assert_eq!(facts["files"], 1);
    let (tools, facts) = migrations(&[
        ("src/a.ts", "const note = 'prisma and knex';\n"),
        ("data/versions/a.py", "x = 1\n"),
        ("README.md", "prisma migrate deploy\n"),
    ]);
    assert_eq!((tools, facts["files"].clone()), (json!({}), json!(0)));
}

#[test]
fn migrations_that_alter_drop_or_change_data() {
    let (_, facts) = migrations(&[
        ("drizzle/meta/_journal.json", "{}\n"),
        ("drizzle/0000.sql", "CREATE TABLE a (x int REFERENCES b ON DELETE CASCADE ON UPDATE CASCADE);\n"),
        ("drizzle/0001.sql", "ALTER TABLE a ADD COLUMN y int;\nUPDATE a SET y = 1;\n"),
        (
            "drizzle/0002.sql",
            "CREATE TABLE `__new_a` (x int);\nINSERT INTO `__new_a` SELECT x FROM a;\nDROP TABLE `a`;\nALTER TABLE `__new_a` RENAME TO `a`;\n",
        ),
        ("drizzle/0003.sql", "-- DROP TABLE kept;\nDROP TABLE gone;\n"),
        (
            "drizzle/0004.sql",
            "CREATE TRIGGER t AFTER INSERT ON a BEGIN\n  UPDATE a SET x = 1;\n  DELETE FROM b;\nEND;\n",
        ),
    ]);
    assert_eq!(facts["files"], 5);
    assert_eq!(facts["scripts"], 5);
    assert_eq!(facts["altering"], 2);
    assert_eq!(facts["dropping"], 1);
    assert_eq!(facts["changing_data"], 1);

    let (_, code) = migrations(&[
        (
            "alembic/versions/1.py",
            "down_revision = None\ndef upgrade():\n    op.create_table('a')\ndef downgrade():\n    op.drop_table('a')\n",
        ),
        (
            "alembic/versions/2.py",
            "down_revision = '1'\ndef upgrade():\n    op.drop_column('a', 'x')\n    op.execute(\"DELETE FROM a\")\n",
        ),
        ("migrations/1.down.sql", "DROP TABLE a;\n"),
        (
            "Data/Migrations/1_A.cs",
            "class A : Migration {\n  protected override void Up(MigrationBuilder m) {\n    m.AddColumn<int>(\"x\");\n  }\n\
             \x20 protected override void Down(MigrationBuilder m) {\n    m.DropColumn(\"x\");\n  }\n}\n",
        ),
        ("Data/Migrations/1_A.Designer.cs", "partial class A { void f() { m.DropColumn(\"x\"); } }\n"),
        ("Data/Migrations/AppContextModelSnapshot.cs", "class S { void f() { m.DropColumn(\"x\"); } }\n"),
    ]);
    assert_eq!(code["scripts"], 4);
    assert_eq!(code["altering"], 1);
    assert_eq!(code["dropping"], 1);
    assert_eq!(code["changing_data"], 1);
}

#[test]
fn languages_of_the_content_are_counted_with_their_lines() {
    let locales = |files: &[(&str, &str)]| plain(files)["inventory"]["content_locales"].clone();
    assert_eq!(
        locales(&[
            ("src/content/lessons/en/one/a.mdx", "# A\n\ntext\n"),
            ("src/content/lessons/ja/one/a.mdx", "# A\n\ntext\nmore\n"),
            ("i18n/locales/en.json", "{\n  \"a\": \"b\"\n}\n"),
            ("i18n/locales/pt-BR.json", "{ \"a\": \"b\" }\n"),
            ("src/lib/en/a.ts", "x;\n"),
            ("src/lib/ja/a.ts", "x;\n"),
            ("README.ja.md", "a\n"),
        ]),
        json!({"locales": 3, "files": 4, "lines": {"en": 5, "ja": 3, "pt": 1}})
    );
    assert_eq!(
        locales(&[
            ("lib/l10n/app_en.arb", "{}\n"),
            ("lib/l10n/app_ja.arb", "{}\n"),
            ("app/src/main/res/values/strings.xml", "<resources/>\n"),
            ("app/src/main/res/values-ko/strings.xml", "<resources/>\n"),
            ("ios/ja.lproj/Localizable.strings", "\"a\" = \"b\";\n"),
            ("ios/en.lproj/Localizable.strings", "\"a\" = \"b\";\n"),
            ("src/messages.properties", "a=b\n"),
            ("src/messages_fr.properties", "a=b\n"),
        ]),
        json!({
            "locales": 5,
            "files": 8,
            "lines": {"default": 2, "en": 2, "fr": 1, "ja": 2, "ko": 1}
        })
    );
    assert_eq!(
        locales(&[
            ("content/id/a.md", "a\n"),
            ("content/users/a.md", "a\n"),
            ("i18n/index.ts", "x;\n"),
            ("tests/locales/en.json", "{}\n"),
            ("tests/locales/ja.json", "{}\n"),
        ]),
        json!({"locales": 0, "files": 0, "lines": {}})
    );
}
