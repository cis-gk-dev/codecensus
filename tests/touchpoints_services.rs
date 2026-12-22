//! What the report says a system connects to, stores data in, serves and runs
//! in the background, end to end: whole trees in, the report out. Each part has
//! a tree that shows the fact and one that only looks like it.

use std::fs;

use assert_cmd::prelude::*;
use serde_json::{json, Value};
use std::process::Command;

fn scan(files: &[(&str, &str)], privacy: &[&str]) -> Value {
    let tree = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = tree.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(tree.path())
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "services-test"])
        .args(privacy)
        .assert()
        .success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn plain(files: &[(&str, &str)]) -> Value {
    scan(files, &["--privacy", "plain", "--confirm-plain"])
}

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .expect("a map")
        .keys()
        .map(String::as_str)
        .collect()
}

const CLIENTS: &[(&str, &str)] = &[
    (
        "package.json",
        r#"{"name":"acme","dependencies":{"openai":"4","stripe":"14","left-pad":"1","@acme/ui":"workspace:*"},"devDependencies":{"vitest":"1"}}"#,
    ),
    (
        "src/client.ts",
        "import OpenAI from 'openai';\nconst ai = new OpenAI({ apiKey: process.env.OPENAI_API_KEY });\n\
         await fetch('https://api.line.me/v2/bot/message/push');\n\
         await fetch(`https://${process.env.SHARD}.billing-partner.co.jp/v1`);\n\
         const vendors = ['api.elevenlabs.io', 'sentry', 'https://example.com/x'];\n\
         // https://api.mistral.ai/v1\n",
    ),
    (
        "src/client.test.ts",
        "fetch('https://only-in-a-test.co.jp');\nprocess.env.ONLY_IN_TEST;\n",
    ),
];

#[test]
fn providers_categories_hosts_dependencies_and_variables() {
    let report = plain(CLIENTS);
    let touchpoints = &report["touchpoints"];
    assert_eq!(
        keys(&touchpoints["providers"]),
        ["line", "openai", "stripe"]
    );
    let categories = &touchpoints["providers_by_category"];
    assert_eq!(categories["ai"], 1);
    assert_eq!(categories["chat"], 1);
    assert_eq!(categories["payments"], 1);
    assert_eq!(categories["vector_store"], 0, "a zero is written");
    assert_eq!(
        touchpoints["external_hosts"],
        json!({
            "recognized": 1,
            "unrecognized": 1,
            "only_in_json": 0,
            "own": 0,
            "unrecognized_names": ["external:billing-partner.co.jp"]
        })
    );
    assert_eq!(
        touchpoints["runtime_dependencies"],
        json!({"classified": 2, "unclassified": 1})
    );
    assert_eq!(
        touchpoints["environment_variables"],
        json!({"names": 2, "credential_like": 1})
    );
}

#[test]
fn host_names_stay_out_of_every_level_but_plain() {
    for level in ["hashed", "aggregate"] {
        let report = scan(CLIENTS, &["--privacy", level]);
        assert_eq!(
            report["touchpoints"]["external_hosts"],
            json!({"recognized": 1, "unrecognized": 1, "only_in_json": 0, "own": 0}),
            "{level}"
        );
        let text = report.to_string();
        for name in ["billing-partner", "OPENAI_API_KEY", "SHARD"] {
            assert!(!text.contains(name), "{level}: {name}");
        }
    }
}

#[test]
fn an_s3_client_at_another_endpoint_is_not_aws() {
    let package = (
        "package.json",
        r#"{"dependencies":{"@aws-sdk/client-s3":"3"}}"#,
    );
    let r2 = plain(&[
        package,
        (
            "src/backup.ts",
            "import { S3Client } from '@aws-sdk/client-s3';\n\
             new S3Client({ region: 'auto', endpoint: `https://${process.env.ACCOUNT}.r2.cloudflarestorage.com` });\n",
        ),
    ]);
    assert_eq!(keys(&r2["touchpoints"]["storage"]), ["cloudflare_r2"]);
    assert_eq!(r2["touchpoints"]["cloud"], json!({}));

    for options in ["{ region: 'eu-west-1' }", "options"] {
        let source =
            format!("import {{ S3Client }} from '@aws-sdk/client-s3';\nnew S3Client({options});\n");
        let aws = plain(&[package, ("src/backup.ts", &source)]);
        assert_eq!(keys(&aws["touchpoints"]["storage"]), ["amazon_s3"]);
        assert_eq!(keys(&aws["touchpoints"]["cloud"]), ["aws"]);
    }
    let compatible = plain(&[
        ("requirements.txt", "boto3==1\n"),
        (
            "store.py",
            "import boto3\nc = boto3.client('s3', endpoint_url='https://objects.acme-cloud.io')\n",
        ),
    ]);
    assert_eq!(
        keys(&compatible["touchpoints"]["storage"]),
        ["s3_compatible"]
    );
    assert_eq!(compatible["touchpoints"]["cloud"], json!({}));
}

#[test]
fn an_object_mapper_yields_to_a_named_database() {
    let mapper = r#"{"dependencies":{"drizzle-orm":"1"}}"#;
    let schema = (
        "src/schema.ts",
        "import { sqliteTable } from 'drizzle-orm/sqlite-core';\n",
    );
    let d1 = plain(&[
        ("package.json", mapper),
        schema,
        ("src/db.ts", "import { drizzle } from 'drizzle-orm/d1';\n"),
    ]);
    assert_eq!(keys(&d1["touchpoints"]["databases"]), ["cloudflare_d1"]);
    let dialect = plain(&[("package.json", mapper), schema]);
    assert_eq!(keys(&dialect["touchpoints"]["databases"]), ["sqlite"]);
    let unknown = plain(&[("package.json", mapper)]);
    assert_eq!(keys(&unknown["touchpoints"]["databases"]), ["other"]);
    let prisma = plain(&[(
        "prisma/schema.prisma",
        "generator client {\n  provider = \"prisma-client-js\"\n}\ndatasource db {\n  provider = \"postgresql\"\n}\n",
    )]);
    assert_eq!(keys(&prisma["touchpoints"]["databases"]), ["postgresql"]);
}

#[test]
fn background_work_has_its_own_kinds() {
    let report = plain(&[
        (
            "package.json",
            r#"{"dependencies":{"croner":"9","react":"19"}}"#,
        ),
        (
            "server/jobs/poll.ts",
            "setInterval(run, 1000);\nconst q = `SELECT id FROM jobs ORDER BY id FOR UPDATE SKIP LOCKED LIMIT 1`;\n",
        ),
        ("src/components/Clock.tsx", "setInterval(tick, 1000);\n"),
        ("src/clock.ts", "setInterval(tick, 1000);\n"),
        (
            "compose.yaml",
            "services:\n  app:\n    image: node:22\n    environment:\n      TASK_CRON: ${TASK_CRON:-*/3 * * * *}\n",
        ),
        (
            ".github/workflows/nightly.yml",
            "on:\n  schedule:\n    - cron: '0 3 * * *'\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: npm test\n",
        ),
        ("content/lesson.yaml", "example: '*/5 * * * *'\n"),
    ]);
    let schedules = &report["touchpoints"]["schedules"];
    assert_eq!(
        keys(schedules),
        [
            "ci_schedule",
            "cron_expression",
            "js_scheduler",
            "recurring_timer"
        ]
    );
    assert_eq!(
        schedules["recurring_timer"],
        json!({"files": 1, "evidence": 1})
    );
    assert_eq!(schedules["cron_expression"]["evidence"], 1);
    assert_eq!(keys(&report["touchpoints"]["queues"]), ["database_queue"]);
}

#[test]
fn routes_webhooks_and_authentication() {
    let report = plain(&[
        (
            "package.json",
            r#"{"dependencies":{"express":"4","astro":"5"}}"#,
        ),
        (
            "src/app.ts",
            "import express from 'express';\nconst app = express();\n\
             app.get('/users', list);\napp.post('/webhooks/stripe', (req, res) => {\n\
             stripe.webhooks.constructEvent(req.body, req.headers['stripe-signature'], key);\n});\n\
             app.get('env');\ncache.get('/users');\n",
        ),
        (
            "src/call.ts",
            "client.get('/users', options);\nfetch(url, { headers: { authorization: token } });\n\
             headers['Authorization'] = token;\n",
        ),
        (
            "src/pages/api/me.ts",
            "export const GET = async ({ request }) => request.headers.get('authorization');\nexport const prerender = false;\n",
        ),
        ("src/pages/index.astro", "<h1>x</h1>\n"),
        (".gitignore", "/build-cache/\n"),
        ("build-cache/pages/old.astro", "<h1>x</h1>\n"),
        (
            "server/api/items.get.ts",
            "export default defineEventHandler(() => []);\n",
        ),
        ("server/api/util.ts", "export const x = 1;\n"),
        (
            "worker/index.js",
            "export default { fetch(request) { const url = new URL(request.url);\n\
             if (url.pathname === '/v1/a' && request.method === 'GET') return new Response('a');\n\
             if (url.pathname === '/v1/webhook-settings' && request.method === 'PUT') return new Response('b');\n\
             } };\n",
        ),
        (
            "api/main.py",
            "from fastapi import FastAPI\napp = FastAPI()\n@app.get('/health')\ndef health():\n    return requests.get('/x')\n",
        ),
        (
            "src/main/java/A.java",
            "import org.springframework.web.bind.annotation.*;\n@RequestMapping(\"/a\")\nclass A {\n\
             @PostMapping(\"/webhook\") void a() {}\n@PreAuthorize(\"x\") @GetMapping void b() {}\n}\n",
        ),
        (
            "Api.cs",
            "using Microsoft.AspNetCore.Mvc;\nclass A { [HttpGet] [Authorize] public void B() {} }\n",
        ),
        (
            "routes/web.php",
            "<?php\nRoute::get('/x', [C::class, 'x']);\nRoute::middleware('auth')->post('/y', 'C@y');\n$request->get('/z');\n",
        ),
    ]);
    let surface = &report["touchpoints"]["http_surface"];
    assert_eq!(
        surface["routes"],
        json!({
            "asp_net": 1, "astro": 1, "express": 2, "fastapi": 1, "laravel": 2,
            "nuxt": 1, "path_comparison": 2, "spring": 2
        })
    );
    assert_eq!(surface["pages"], json!({"astro": 1}));
    assert_eq!(surface["webhook_handlers"], 2);
    assert_eq!(surface["webhook_signature_checks"], 2);
    assert_eq!(
        surface["authentication"],
        json!({
            "authorization_header": {"files": 1, "evidence": 1},
            "route_guard": {"files": 3, "evidence": 3}
        })
    );
}

#[test]
fn the_script_of_a_page_is_not_server_code() {
    const TIMER: &str = "setInterval(tick, 1000);\n\
         const secret = process.client ? null : request.headers.authorization;\n\
         const token = request.headers.get('authorization');\n\
         if (url.pathname === '/a') show(new Response('a'));\n";
    let page = |tag: &str| format!("<{tag}>\n{TIMER}</script>\n<p>x</p>\n");
    let surface = |path: &str, text: &str| {
        let report = plain(&[("package.json", "{}"), (path, text)]);
        let touchpoints = &report["touchpoints"];
        (
            touchpoints["schedules"].clone(),
            touchpoints["http_surface"]["routes"].clone(),
            touchpoints["http_surface"]["authentication"].clone(),
        )
    };
    let none = (json!({}), json!({}), json!({}));
    let once = json!({"files": 1, "evidence": 1});
    let twice = json!({"files": 1, "evidence": 2});
    let server = (
        json!({"recurring_timer": once}),
        json!({"path_comparison": 1}),
        json!({"authorization_header": twice}),
    );

    for (path, tag) in [
        ("index.html", "script"),
        ("pages/index.vue", "script setup lang=\"ts\""),
        ("server/Status.vue", "script"),
        ("src/routes/+page.svelte", "script"),
        ("src/pages/index.astro", "script"),
        ("src/pages/index.astro", "script is:inline"),
    ] {
        assert_eq!(surface(path, &page(tag)), none, "{path} {tag}");
    }
    // The same code in a plain server file, and in Astro's frontmatter
    // wherever the component sits.
    assert_eq!(surface("src/server.js", TIMER), server);
    for path in ["src/pages/index.astro", "src/components/Card.astro"] {
        let text = format!("---\n{TIMER}---\n{}", page("script"));
        assert_eq!(surface(path, &text), server, "{path}");
    }
    let expression =
        "---\nconst a = 1;\n---\n<p>{Astro.request.headers.get('authorization')}</p>\n";
    assert_eq!(
        surface("src/pages/index.astro", expression).2,
        json!({"authorization_header": once})
    );
}

#[test]
fn a_component_is_one_file_however_many_scripts_it_has() {
    // The markup picks what to show by the path, which serves nothing.
    let astro = "---\nif (url.pathname === '/a') return new Response('a');\n---\n\
         <p>{url.pathname === '/a' ? 'x' : 'y'}</p>\n<p>{url.pathname === '/b' ? 'x' : 'y'}</p>\n";
    let script = "<script>\nif (url.pathname === '/c') show(new Response('c'));\n</script>\n";
    let report = plain(&[
        ("package.json", r#"{"dependencies":{"next":"15"}}"#),
        ("src/pages/index.astro", astro),
        ("index.html", &script.repeat(2)),
        (
            "pages/api/Docs.vue",
            "<script>\nexport default {};\n</script>\n",
        ),
        (
            "middleware/Auth.vue",
            "<script>\nlet a;\n</script>\n<script setup>\nlet b;\n</script>\n",
        ),
    ]);
    let surface = &report["touchpoints"]["http_surface"];
    assert_eq!(surface["routes"], json!({"path_comparison": 1}));
    assert_eq!(surface["authentication"], json!({}));
}

#[test]
fn delivery_reads_runners_scripts_and_channels() {
    let report = plain(&[
        (
            ".github/workflows/release.yml",
            "on: push\njobs:\n  build:\n    runs-on: [self-hosted, linux]\n    steps:\n      - run: gh release create v1\n\
             \x20 old:\n    if: false\n    runs-on: ubuntu-latest\n    steps:\n      - run: wrangler deploy\n",
        ),
        (
            "scripts/build.sh",
            "#!/bin/sh\ncodesign --sign x app\nhdiutil create a.dmg\nrsync a b\n",
        ),
        (
            "ios/Info.plist",
            "<plist><dict>\n<key>SUFeedURL</key>\n<string>https://acme.io/appcast.xml</string>\n<key>NSCameraUsageDescription</key>\n<string>x</string>\n</dict></plist>\n",
        ),
        (".actor/actor.json", "{\"actorSpecification\":1}"),
        ("scripts/notes.md", "codesign wrangler deploy\n"),
    ]);
    let infra = &report["infra"];
    assert_eq!(
        infra["ci_runners"],
        json!({"github_hosted": 1, "self_hosted": 1})
    );
    assert_eq!(infra["ci_disabled_jobs"], 1);
    assert_eq!(infra["ci_deploy_jobs"], 0, "the only deploy job is off");
    assert_eq!(infra["ci_release_jobs"], 1);
    assert_eq!(
        infra["release_channels"],
        json!({"auto_update": 1, "github_release": 1})
    );
    assert_eq!(
        infra["scripts"],
        json!({"files": 1, "signing_commands": 1, "packaging_commands": 1, "deploy_commands": 0})
    );
    assert_eq!(infra["deployment"]["apify_actor"], 1);
    assert_eq!(
        report["touchpoints"]["devices"],
        json!({"camera": {"files": 1, "evidence": 1}})
    );
}
