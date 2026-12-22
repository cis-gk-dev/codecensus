//! Shapes that ordinary repositories hold and that once read as something else:
//! each tree has the plain meaning, and the report has to say that and no more.

#[path = "support/tree.rs"]
mod tree;

use serde_json::{json, Value};
use tree::plain;

/// `altering`, `dropping` and `changing_data` of one migration.
fn changes(path: &str, text: &str) -> [u64; 3] {
    let report = plain(&[(path, text)]);
    let facts = &report["infra"]["ops"]["migrations"];
    assert_eq!(facts["scripts"], 1, "{path}");
    ["altering", "dropping", "changing_data"].map(|name| facts[name].as_u64().unwrap())
}

#[test]
fn a_statement_after_a_comment_is_read() {
    let prisma = "/*\n  Warnings:\n\n  - You are about to drop the `Note` table. If the table is not empty, all the data it contains will be lost.\n\n*/\n\
                  -- DropTable\nDROP TABLE \"Note\";\n";
    assert_eq!(
        changes("prisma/migrations/2_a/migration.sql", prisma),
        [0, 1, 0]
    );
    let breakpoint = "ALTER TABLE `a` ADD `b` text;--> statement-breakpoint\nDROP TABLE `c`;\n";
    assert_eq!(changes("migrations/2.sql", breakpoint), [1, 1, 0]);
    let trailing = "CREATE INDEX i ON a (b); -- then the rows\nUPDATE a SET b = 1;\n";
    assert_eq!(changes("migrations/2.sql", trailing), [0, 0, 1]);
}

#[test]
fn a_copy_of_a_sqlite_table_changes_no_data() {
    let drizzle = "PRAGMA foreign_keys=OFF;--> statement-breakpoint\n\
                   CREATE TABLE `__new_a` (`id` integer);\n--> statement-breakpoint\n\
                   INSERT INTO `__new_a`(\"id\") SELECT \"id\" FROM `a`;--> statement-breakpoint\n\
                   DROP TABLE `a`;--> statement-breakpoint\n\
                   ALTER TABLE `__new_a` RENAME TO `a`;--> statement-breakpoint\n\
                   PRAGMA foreign_keys=ON;\n";
    assert_eq!(changes("migrations/2.sql", drizzle), [1, 0, 0]);
}

#[test]
fn a_semicolon_in_a_comment_or_a_string_ends_nothing() {
    for text in [
        "-- first; DROP TABLE a;\nCREATE TABLE b (x int);\n",
        "/* old;\nDROP TABLE a;\nUPDATE a SET x = 1; */\nCREATE TABLE b (x int);\n",
        "CREATE TABLE b (x text DEFAULT 'a; DROP TABLE a; UPDATE a SET x = 1;');\n",
        "COMMENT ON TABLE b IS 'it''s; DELETE FROM a;';\n",
        "CREATE FUNCTION f() RETURNS trigger AS $function$\nBEGIN\n  IF a THEN\n    UPDATE a SET x = 1;\n  END IF;\n  DELETE FROM a;\n  RETURN NEW;\nEND;\n$function$ LANGUAGE plpgsql;\n",
    ] {
        assert_eq!(changes("migrations/2.sql", text), [0, 0, 0], "{text}");
    }
}

#[test]
fn the_way_back_is_told_in_every_spelling() {
    for down in [
        "export const down = async (knex: Knex) => knex.schema.dropTable('a');",
        "export const down: Migration = async (db) => { await db.schema.dropTable('a').execute(); };",
        "export async function down(knex) {\n  await knex.schema.dropTable('a');\n}",
        "exports.down = async (knex) => {\n  await knex.schema.dropTable('a');\n};",
        "const down = (pgm) => { pgm.dropTable('a'); };\nmodule.exports.down = down;",
    ] {
        let text = format!("export const up = async (knex) => knex.schema.createTable('a');\n{down}\n");
        assert_eq!(changes("migrations/1.ts", &text), [0, 0, 0], "{down}");
    }
    let up = "export const up = async (knex) => knex.schema.dropTable('a');\n";
    assert_eq!(changes("migrations/1.ts", up), [0, 1, 0]);
}

fn touchpoints(files: &[(&str, &str)]) -> Value {
    plain(files)["touchpoints"].clone()
}

#[test]
fn a_comment_after_a_setting_hides_no_host() {
    for (path, line) in [
        (
            ".env.example",
            "OPENAI_BASE_URL=https://api.openai.com/v1 # default\n",
        ),
        (
            ".env.example",
            "OPENAI_BASE_URL=\"https://api.openai.com/v1\" # default\n",
        ),
        (
            "config/app.properties",
            "openai.url=https://api.openai.com/v1 # default\n",
        ),
        (
            "config/app.yaml",
            "openai:\n  url: \"https://api.openai.com/v1\" # default\n",
        ),
    ] {
        let found = touchpoints(&[(path, line)]);
        assert_eq!(found["external_hosts"]["recognized"], 1, "{path}: {line}");
        assert_eq!(found["providers"]["openai"]["files"], 1, "{path}: {line}");
    }
}

#[test]
fn a_file_that_answers_requests_has_routes_wherever_it_sits() {
    let worker =
        "export default {\n  async fetch(request) {\n    const url = new URL(request.url);\n\
                  \x20   if (url.pathname === '/health') return new Response('ok');\n\
                  \x20   if (url.pathname === '/v1/chat') return fetch(upstream);\n\
                  \x20   return new Response(null, { status: 404 });\n  },\n};\n";
    for path in ["src/proxy.ts", "src/middleware/router.ts"] {
        let surface = touchpoints(&[(path, worker)])["http_surface"].clone();
        assert_eq!(surface["routes"], json!({"path_comparison": 2}), "{path}");
        assert_eq!(surface["middleware_paths"], 0, "{path}");
    }
    for (path, text) in [
        (
            "src/proxy.ts",
            "export function proxy(request) {\n  if (request.nextUrl.pathname === '/a') return new Response(null, { status: 401 });\n}\n",
        ),
        (
            "middleware.ts",
            "export default (request) => {\n  if (request.nextUrl.pathname === '/a') return new Response(null, { status: 401 });\n};\n",
        ),
        (
            "src/middleware/guard.js",
            "module.exports = (req, res, next) => {\n  if (req.path === '/a') return res.writeHead(401);\n  next();\n};\n",
        ),
        (
            "src/hooks.server.ts",
            "export const handle = async ({ event, resolve }) => {\n  if (event.url.pathname && url.pathname === '/a') return new Response(null);\n  return resolve(event);\n};\n",
        ),
    ] {
        let surface = touchpoints(&[(path, text)])["http_surface"].clone();
        assert_eq!(surface["routes"], json!({}), "{path}");
        assert_eq!(surface["middleware_paths"], 1, "{path}");
    }
}

fn target<'a>(report: &'a Value, kind: &str) -> &'a Value {
    &report["inventory"]["application_targets"][kind]
}

#[test]
fn a_worker_whose_fetch_cannot_be_ruled_out_is_a_web_service() {
    let worker = |entry: &str| {
        plain(&[
            ("wrangler.jsonc", "{ \"main\": \"src/index.ts\" }\n"),
            ("src/index.ts", entry),
        ])
    };
    for entry in [
        "export default { \"fetch\": app.fetch, async scheduled() {} };\n",
        "export default { ['fetch']: app.fetch, async scheduled() {} };\n",
        "export default class extends WorkerEntrypoint {\n  fetch = app.fetch;\n  async scheduled() {}\n}\n",
        "import { Base } from './base';\nexport default class extends Base {\n  async scheduled() {}\n}\n",
        "const worker = { async scheduled() {} };\nworker.fetch = app.fetch;\nexport default worker;\n",
    ] {
        let report = worker(entry);
        assert_eq!(target(&report, "web_service")["files"], 1, "{entry}");
        assert_eq!(target(&report, "event_worker")["files"], 0, "{entry}");
    }
    for entry in [
        "export default { 'scheduled': run };\n",
        "import { WorkerEntrypoint } from 'cloudflare:workers';\nexport default class extends WorkerEntrypoint {\n  async scheduled() { await fetch(url); }\n}\n",
    ] {
        let report = worker(entry);
        assert_eq!(target(&report, "event_worker")["files"], 1, "{entry}");
        assert_eq!(report["inventory"]["worker_handlers"]["scheduled"], 1, "{entry}");
    }
}

#[test]
fn a_webhook_that_was_received_is_not_sent() {
    for text in [
        "await notifyTeam(webhookEvent.id);\n",
        "await notifyTeam(webhookEvent);\n",
        "await sendReceipt(webhook.data.object);\n",
        "await postProcess(webhookPayload, db);\n",
        "await fetch(webhookEvent.data.url);\n",
        "await notifyTeam(`got ${webhookEvent}`);\n",
    ] {
        let found = touchpoints(&[("src/a.ts", text)]);
        assert_eq!(found["outbound_webhooks"]["evidence"], 0, "{text}");
    }
    for text in [
        "await notifyTeam(settings.webhookUrl);\n",
        "await fetch(hooks.webhook);\n",
        "await notify(env.SLACK_WEBHOOK, text);\n",
        "await fetch(webhook.url);\n",
        "await fetch(process.env.ALERT_EVENTS_WEBHOOK_URL);\n",
    ] {
        let found = touchpoints(&[("src/a.ts", text)]);
        assert_eq!(found["outbound_webhooks"]["evidence"], 1, "{text}");
    }
}

#[test]
fn pages_with_a_server_or_an_unsure_export_are_not_static() {
    let next = ("package.json", r#"{"dependencies":{"next":"15"}}"#);
    let without_backend =
        |files: &[(&str, &str)]| target(&plain(files), "web_app")["without_backend_files"].clone();
    for (config, expected) in [
        ("// output: 'export'\nexport default {};\n", 0),
        ("export default {\n  /* output: 'export', */\n};\n", 0),
        (
            "export default { output: process.env.CI ? 'export' : undefined };\n",
            0,
        ),
        ("export default { ...(ci && { output: 'export' }) };\n", 0),
        (
            "const url = 'https://a.co'; module.exports = { \"output\": \"export\" };\n",
            1,
        ),
        ("export default { output: 'export' as const };\n", 1),
        (
            "const nextConfig = {};\nnextConfig.output = 'export';\nexport default nextConfig;\n",
            1,
        ),
    ] {
        assert_eq!(
            without_backend(&[next, ("next.config.ts", config)]),
            expected,
            "{config}"
        );
    }
    for package in [
        r#"{"dependencies":{"express":"4","react":"19"},"devDependencies":{"vite":"7"}}"#,
        r#"{"dependencies":{"@hono/node-server":"1"},"devDependencies":{"vite":"7"}}"#,
        r#"{"scripts":{"start":"node server.js"},"devDependencies":{"vite":"7"}}"#,
    ] {
        let files = [("package.json", package), ("index.html", "<p>a</p>\n")];
        assert_eq!(without_backend(&files), 0, "{package}");
    }
    let vite = [
        ("package.json", r#"{"devDependencies":{"vite":"7"}}"#),
        ("index.html", "<p>a</p>\n"),
    ];
    assert_eq!(without_backend(&vite), 1);
    let worker = ("wrangler.toml", "main = \"src/worker.ts\"\n");
    let beside = [vite[0], vite[1], worker];
    assert_eq!(
        without_backend(&beside),
        0,
        "a Worker answers beside the page"
    );
}

#[test]
fn a_create_statement_in_a_comment_or_a_message_makes_no_table() {
    let report = plain(&[
        (
            "db/a.sql",
            "/*\nCREATE TABLE a (x int);\n*/\nCREATE TABLE b (x int); -- CREATE TABLE c (x int);\n\
             COMMENT ON TABLE b IS 'CREATE TABLE d (x int)';\n\
             CREATE FUNCTION f() RETURNS void AS $f$ BEGIN CREATE TABLE e (x int); END IF; END; $f$ LANGUAGE plpgsql;\n",
        ),
        (
            "src/a.ts",
            "console.log('Run this first: CREATE TABLE g (x int)');\nconsole.error('CREATE TABLE h (x int) failed');\n\
             throw new Error(`CREATE TABLE i (x int) failed`);\ndb.exec(\"-- CREATE TABLE j (x int)\\nCREATE TABLE \\\"k\\\" (x int)\");\n",
        ),
    ]);
    assert_eq!(
        report["invisible_logic"]["created_tables"],
        json!({"in_code": 1, "in_sql_files": 1, "in_both": 0})
    );
}

#[test]
fn a_language_code_counts_only_where_it_is_one() {
    let locales =
        |files: &[(&str, &str)]| plain(files)["inventory"]["content_locales"]["locales"].clone();
    let page = "a\n";
    assert_eq!(
        locales(&[("pages/id/a.md", page), ("pages/no/a.md", page)]),
        0
    );
    assert_eq!(
        locales(&[
            ("src/application.properties", "a=b\n"),
            ("src/application-it.properties", "a=b\n"),
            ("src/application-no.properties", "a=b\n"),
        ]),
        0
    );
    assert_eq!(
        locales(&[
            ("_locales/en/messages.json", "{}\n"),
            ("_locales/ja/messages.json", "{}\n"),
        ]),
        2
    );
    assert_eq!(
        locales(&[("docs/a.md", page), ("docs/a.ja.md", page)]),
        2,
        "the default language and Japanese"
    );
    assert_eq!(
        locales(&[("docs/policy.md", page), ("docs/policy-hr.md", page)]),
        0
    );
    assert_eq!(
        locales(&[("pages/en/a.md", page), ("pages/id/a.md", page)]),
        2
    );
}

#[test]
fn the_address_of_another_company_is_not_the_products_own() {
    let own =
        |path: &str, text: &str| touchpoints(&[(path, text)])["external_hosts"]["own"].clone();
    for (path, text) in [
        (
            "src/partners.ts",
            "export const partners = [{ name: 'A', siteUrl: 'https://partner.co' }];\n",
        ),
        ("src/a.ts", "show({ siteUrl: 'https://partner.co' });\n"),
        (
            "config/partners.yaml",
            "partners:\n  - name: a\n    siteUrl: https://partner.co\n",
        ),
    ] {
        assert_eq!(own(path, text), 0, "{path}");
    }
    for (path, text) in [
        (
            "src/config/site.ts",
            "export const siteConfig = { siteUrl: 'https://acme-shop.jp' };\n",
        ),
        (
            "app/layout.tsx",
            "export const metadata = { metadataBase: new URL('https://acme-shop.jp') };\n",
        ),
        ("config/app.yaml", "app:\n  siteUrl: https://acme-shop.jp\n"),
    ] {
        assert_eq!(own(path, text), 1, "{path}");
    }
}

#[test]
fn a_token_of_a_script_makes_no_provider_of_the_product() {
    let found = touchpoints(&[
        ("src/a.ts", "open('https://github.com/acme/a');\n"),
        (
            "scripts/release.ts",
            "const t = process.env.GITHUB_TOKEN;\n",
        ),
    ]);
    assert_eq!(found["providers_by_role"], json!({}));
    let found = touchpoints(&[
        ("src/a.ts", "const x = 1;\n"),
        (
            "scripts/release.ts",
            "const t = process.env.GITHUB_TOKEN;\nfetch('https://github.com/acme/a');\n",
        ),
    ]);
    assert_eq!(
        found["providers_by_role"]["github"],
        json!({"tooling": {"files": 1, "evidence": 1}})
    );
}
