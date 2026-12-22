//! Extractor-level tests: one file in, the touchpoints out.

use std::collections::BTreeMap;

use crate::extract::{Extractor, FileInput};
use crate::report::{
    BrowserToolKind, CloudKind, DatabaseKind as D, HttpClientKind as H, ProtocolKind, ProviderKind,
    QueueKind, ScheduleKind, StorageKind, WebScrapingKind,
};

use super::names::Hit;
use super::TouchpointsExtractor;

fn evidence(path: &str, text: &str) -> BTreeMap<Hit, u64> {
    let file = FileInput::for_test(path, text);
    let partial = TouchpointsExtractor.extract(&file).unwrap();
    partial.seen.evidence()
}

fn hit(path: &str, text: &str, expected: Hit) -> u64 {
    evidence(path, text).get(&expected).copied().unwrap_or(0)
}

#[test]
fn java_imports_and_uses() {
    let src = "import org.springframework.web.client.RestTemplate;\n\
               import javax.jms.*;\nimport com.amazonaws.services.sqs.AmazonSQS;\n\
               class A { RestTemplate t = new RestTemplate(); \n\
               @Scheduled(cron = \"0 0 * * * *\") void run() {}\n\
               void f() { new File(\"x\"); Files.readAllLines(p); }\n\
               String u = \"jdbc:mysql://db.internal:3306/billing?user=a&password=b\"; }\n";
    let found = evidence("A.java", src);
    assert_eq!(found[&Hit::Http(H::SpringRestTemplate)], 2);
    assert_eq!(found[&Hit::Queue(QueueKind::Jms)], 1);
    assert_eq!(found[&Hit::Queue(QueueKind::Sqs)], 1);
    assert_eq!(found[&Hit::Cloud(CloudKind::Aws)], 1);
    assert_eq!(found[&Hit::Db(D::Mysql)], 1);
    assert_eq!(found[&Hit::Sched(ScheduleKind::SpringScheduled)], 1);
    assert_eq!(found[&Hit::FileIo], 2);
}

#[test]
fn names_in_comments_and_unrelated_strings_are_not_hits() {
    let src = "// import javax.jms.*; new RestTemplate(); jdbc:mysql://h/x\n\
               /* new File(\"a\") */\nclass A { String s = \"RestTemplate is great\"; }\n";
    assert!(evidence("A.java", src).is_empty());
    let js = "// axios.get('x'); fetch('y'); require('mysql')\nconst s = 'axios';\n";
    assert!(evidence("a.js", js).is_empty());
    let php = "<?php\n// mysql_connect(); curl_init();\n/* mail('a'); */\n$s = 'mysql_connect';\n";
    assert!(evidence("a.php", php).is_empty());
}

#[test]
fn csharp_types_connection_strings_and_usings() {
    let src = "using System.Data.SqlClient;\nusing Quartz;\nclass A {\n\
               HttpClient c = new HttpClient();\n void F() { File.ReadAllText(p);\n\
               var s = \"Server=h;Database=x;User Id=u;Password=p;\"; } }\n";
    let found = evidence("A.cs", src);
    assert_eq!(found[&Hit::Http(H::DotnetHttpClient)], 2);
    assert_eq!(found[&Hit::FileIo], 1);
    assert_eq!(found[&Hit::Db(D::SqlServer)], 1);
    assert_eq!(found[&Hit::Sched(ScheduleKind::Quartz)], 1);
}

#[test]
fn js_calls_and_requires() {
    let src =
        "const axios = require('axios');\nimport fs from 'fs';\nconst mysql = require('mysql2');\n\
               async function f() { await fetch('/x'); axios.get('/y'); fs.readFileSync('p'); }\n";
    let found = evidence("a.js", src);
    assert_eq!(found[&Hit::Http(H::Fetch)], 1);
    assert_eq!(found[&Hit::Http(H::Axios)], 1);
    assert_eq!(found[&Hit::FileIo], 1);
    assert_eq!(found[&Hit::Db(D::Mysql)], 1);
}

#[test]
fn a_function_the_file_declares_is_not_the_library_call() {
    let smtp = Hit::Proto(ProtocolKind::Smtp);
    assert_eq!(
        hit("a.php", "<?php function mail($a) {} mail('x');", smtp),
        0
    );
    assert_eq!(hit("a.php", "<?php mail('x'); mail('y');", smtp), 2);
    assert_eq!(
        hit("a.js", "function fetch() {} fetch();", Hit::Http(H::Fetch)),
        0
    );
}

#[test]
fn php_dsn_driver_arrays_and_dynamic_pdo() {
    let src = "<?php\n$a = new PDO('mysql:host=h;dbname=x', 'u', 'p');\n$b = new PDO($dsn);\n\
               return ['default' => env('DB_CONNECTION', 'pgsql'), 'driver' => 'sqlite', 'name' => 'redis'];\n\
               $c = curl_init(); ftp_connect('h');\n";
    let found = evidence("config/database.php", src);
    assert_eq!(found[&Hit::Db(D::Mysql)], 1);
    assert_eq!(found[&Hit::Db(D::Other)], 1);
    assert_eq!(found[&Hit::Db(D::Postgresql)], 1);
    assert_eq!(found[&Hit::Db(D::Sqlite)], 1);
    assert!(!found.contains_key(&Hit::Db(D::Redis)));
    assert_eq!(found[&Hit::Http(H::Curl)], 1);
    assert_eq!(found[&Hit::Proto(ProtocolKind::Ftp)], 1);
}

#[test]
fn laravel_schedule_calls() {
    let src = "<?php\nclass K { protected function schedule($schedule) { $schedule->command('x')->daily(); $schedule->job(new J); } }\n";
    assert_eq!(
        hit("K.php", src, Hit::Sched(ScheduleKind::LaravelSchedule)),
        2
    );
}

#[test]
fn manifests_report_cloud_and_driver_families_only() {
    let json = "{\"dependencies\":{\"@aws-sdk/client-s3\":\"3\",\"@internal-billing/core\":\"1\",\"pg\":\"8\"}}";
    let found = evidence("package.json", json);
    assert_eq!(found[&Hit::S3Client], 1, "`finish` tells which store");
    assert_eq!(found[&Hit::Db(D::Postgresql)], 1);
    assert_eq!(found.len(), 2);
}

#[test]
fn js_fetch_calls_respect_local_names() {
    let fetch = Hit::Http(H::Fetch);
    for declaration in [
        "const fetch = (u) => u;",
        "let fetch = function (u) {};",
        "import fetch from './myfetch';",
        "import { fetch } from './myfetch';",
        "import { other as fetch } from './myfetch';",
        "const { fetch } = require('./myfetch');",
        "const fetch = require('./myfetch').fetch;",
        "const { other: { get: fetch } } = require('./myfetch');",
        "const { fetch = other } = require('./myfetch');",
    ] {
        let source = format!("{declaration} fetch('/a');");
        assert_eq!(hit("a.js", &source, fetch), 0, "{declaration}");
    }
    for declaration in [
        "const { fetch: other } = require('./myfetch');",
        "import { fetch as other } from './myfetch';",
        "import type { fetch } from './myfetch';",
        "import { type fetch } from './myfetch';",
        "import { fetch } from 'undici';",
        "const { fetch } = require('undici');",
        "const fetch = require('undici').fetch;",
        "const fetch = require('node-fetch').default;",
    ] {
        let source = format!("{declaration} fetch('/a'); fetch('/b');");
        assert_eq!(hit("a.ts", &source, fetch), 2, "{declaration}");
    }
}

#[test]
fn js_module_names_do_not_match_php_imports_or_composer_dependencies() {
    assert!(evidence("a.php", "<?php use Request; use Cron; use Ftp;").is_empty());
    assert!(evidence(
        "composer.json",
        r#"{"require":{"request":"1","cron":"1","ftp":"1"}}"#,
    )
    .is_empty());
    let packages = evidence(
        "package.json",
        r#"{"dependencies":{"request":"1","cron":"1","ftp":"1"}}"#,
    );
    assert_eq!(packages[&Hit::Http(H::OtherJs)], 1);
    assert_eq!(packages[&Hit::Sched(ScheduleKind::JsScheduler)], 1);
    assert_eq!(packages[&Hit::Proto(ProtocolKind::Ftp)], 1);
}

#[test]
fn file_io_requires_a_known_module_or_type() {
    assert!(evidence("a.js", "import lib from 'fs-minipass';").is_empty());
    assert_eq!(
        hit("a.js", "import fs from 'node:fs/promises';", Hit::FileIo),
        1,
    );
    assert_eq!(
        hit(
            "a.cs",
            r#"class C { void F() { System.IO.File.ReadAllText("a"); } }"#,
            Hit::FileIo,
        ),
        1,
    );
}

#[test]
fn only_the_activemq_key_classifies_a_tcp_url_as_activemq() {
    let activemq = Hit::Queue(QueueKind::Activemq);
    assert_eq!(
        hit(
            "application.properties",
            "spring.activemq.broker-url=tcp://host.example:61616",
            activemq,
        ),
        1,
    );
    assert_eq!(
        hit(
            "application.properties",
            "broker.url=tcp://host.example:80",
            activemq
        ),
        0,
    );
}

#[test]
fn kotlin_imports_types_calls_and_strings() {
    let src = "import io.ktor.client.HttpClient\nimport okhttp3.OkHttpClient\nimport retrofit2.Retrofit\n\
               import androidx.room.Room\nimport org.jetbrains.exposed.sql.Database\n\
               import com.google.firebase.auth.FirebaseAuth\nimport kotlinx.coroutines.launch\n\
               import java.io.File as F\n\n\
               class Repo(private val jdbc: JdbcTemplate) {\n    fun go() {\n        val f = File(\"a.txt\")\n        \
               val url = \"jdbc:postgresql://db.internal/app\"\n        // Files.list()\n        Files.list(p)\n    }\n}\n";
    let found = evidence("src/Repo.kt", src);
    assert_eq!(found[&Hit::Http(H::Ktor)], 1);
    assert_eq!(found[&Hit::Http(H::Okhttp)], 1);
    assert_eq!(found[&Hit::Http(H::Retrofit)], 1);
    assert_eq!(found[&Hit::Db(D::Sqlite)], 1);
    assert!(
        found.contains_key(&Hit::Db(D::OtherJdbc)),
        "exposed and JdbcTemplate"
    );
    assert_eq!(found[&Hit::Db(D::Postgresql)], 1);
    assert_eq!(found[&Hit::Cloud(CloudKind::Gcp)], 1);
    assert!(
        found.contains_key(&Hit::FileIo),
        "java.io.File, File() and Files"
    );
    assert_eq!(found[&Hit::Provider(ProviderKind::Firebase)], 1);
    assert_eq!(found[&Hit::Provider(ProviderKind::FirebaseAuth)], 1);
    assert_eq!(found.len(), 10, "coroutines name nothing");
}

#[test]
fn dart_imports_calls_strings_and_pubspec() {
    let src = "import 'package:sqflite/sqflite.dart';\nimport 'package:http/http.dart' as http;\n\
               import 'package:cloud_firestore/cloud_firestore.dart';\nimport 'package:postgres/postgres.dart';\n\
               import 'package:flutter/material.dart';\nimport 'package:http_parser/http_parser.dart';\n\
               void main() { final f = File('a.txt'); final d = Dio(); \n\
               var u = 'mongodb://db.internal/app'; /* Directory() */ }\n";
    let found = evidence("lib/main.dart", src);
    assert_eq!(found[&Hit::Db(D::Sqlite)], 1);
    assert_eq!(found[&Hit::Db(D::Postgresql)], 1);
    assert_eq!(found[&Hit::Cloud(CloudKind::Gcp)], 1);
    assert_eq!(
        found[&Hit::Http(H::DartHttp)],
        1,
        "the Dio call is the use; the import adds none"
    );
    assert_eq!(found[&Hit::FileIo], 1);
    assert_eq!(found[&Hit::Db(D::Mongodb)], 1);
    assert_eq!(found[&Hit::Db(D::Firestore)], 1);
    assert_eq!(found.len(), 7, "flutter and http_parser name nothing");

    let pubspec = "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n  dio: ^5.0.0\n  mongo_dart: ^0.9.0\ndev_dependencies:\n  drift: ^2.0.0\nflutter:\n  http: nope\n";
    let found = evidence("pubspec.yaml", pubspec);
    assert_eq!(found.len(), 3);
    assert!(found.contains_key(&Hit::Http(H::DartHttp)));
    assert!(found.contains_key(&Hit::Db(D::Mongodb)));
    assert!(found.contains_key(&Hit::Db(D::Sqlite)));
}

#[test]
fn rust_first_party_type_names_do_not_match_short_catalog_prefixes() {
    // Local types whose names are catalog prefixes: Agenda, Pg, Soap, Quartz.
    let src = "struct Agenda;\nimpl Agenda { fn new() -> Self { Agenda } }\n\
               struct Pg;\nimpl Pg { fn connect() {} }\n\
               struct Soap;\nimpl Soap { fn call(&self) {} }\n\
               fn main() {\n    let _ = Agenda::new();\n    Pg::connect();\n    \
               let _ = Soap::new();\n    Self::helper();\n}\n";
    let found = evidence("src/agenda.rs", src);
    assert!(
        found.is_empty(),
        "a first-party type is not a touchpoint: {found:?}"
    );

    // A crate the file does not `use` is not matched from a bare path either.
    let found = evidence("src/http.rs", "fn f() { hyper::Client::new(); }\n");
    assert!(!found.contains_key(&Hit::Http(H::RustHttp)));
    let found = evidence(
        "src/http.rs",
        "use hyper::Client;\nfn f() { hyper::Client::new(); }\n",
    );
    assert_eq!(found[&Hit::Http(H::RustHttp)], 1);
}

#[test]
fn rust_use_paths_calls_strings_and_cargo_toml() {
    let src = "use reqwest::Client;\nuse sqlx::{postgres::PgPool, Row};\nuse tokio_postgres::NoTls;\n\
               use aws_sdk_sqs::Client as Sqs;\nuse aws_sdk_s3 as s3;\nuse lapin::Connection;\n\
               use std::fs;\nuse std::collections::HashMap;\nuse crate::reqwest_like::Thing;\n\
               fn main() {\n    let body = fs::read_to_string(\"a\");\n    let f = File::open(\"b\");\n\
               let r = hyper::Client::new();\n    let u = \"mongodb://db.internal/app\";\n\
               let raw = r#\"redis://cache.internal:6379\"#;\n    // use ureq::get(\"x\");\n}\n";
    let found = evidence("src/main.rs", src);
    assert_eq!(found[&Hit::Http(H::RustHttp)], 1);
    assert_eq!(found[&Hit::Db(D::Postgresql)], 1);
    assert_eq!(found[&Hit::Db(D::Other)], 1);
    assert_eq!(found[&Hit::Queue(QueueKind::Sqs)], 1);
    assert_eq!(found[&Hit::Cloud(CloudKind::Aws)], 1);
    assert_eq!(found[&Hit::S3Client], 1);
    assert_eq!(found[&Hit::Queue(QueueKind::Rabbitmq)], 1);
    assert_eq!(
        found[&Hit::FileIo],
        2,
        "fs::read_to_string and File::open; the import adds none"
    );
    assert_eq!(found[&Hit::Db(D::Mongodb)], 1);
    assert_eq!(found[&Hit::Db(D::Redis)], 1);
    assert!(!found.contains_key(&Hit::Proto(ProtocolKind::Smtp)));
    assert_eq!(
        found.len(),
        10,
        "ureq is in a comment; crate:: names nothing"
    );

    let manifest = "[package]\nname = \"app\"\n[dependencies]\nreqwest = \"0.12\"\nrusqlite = { version = \"0.31\" }\nserde = \"1\"\n\
                    [dev-dependencies]\nlapin = \"2\"\n[target.'cfg(unix)'.dependencies]\naws-sdk-s3 = \"1\"\n\
                    [workspace.dependencies]\nsqlx = \"0.7\"\n";
    let found = evidence("Cargo.toml", manifest);
    assert!(found.contains_key(&Hit::Http(H::RustHttp)));
    assert!(found.contains_key(&Hit::Db(D::Sqlite)));
    assert!(found.contains_key(&Hit::Queue(QueueKind::Rabbitmq)));
    assert!(found.contains_key(&Hit::S3Client));
    assert!(found.contains_key(&Hit::Db(D::Other)));
    assert_eq!(found.len(), 5, "serde names nothing");
}

#[test]
fn python_imports_calls_and_strings() {
    let src = "import requests\nimport psycopg2.extras\nfrom urllib import request\nfrom google.cloud import storage\n\
               import boto3 as b\nfrom . import requests_local\nimport os\n\n\
               def main():\n    with open('a.txt') as f:\n        pass\n    url = 'mongodb://db.internal/app'\n    \"\"\"redis://{}\"\"\"\n".replace("{}", &"x".repeat(2000));
    let found = evidence("app/main.py", &src);
    for expected in [
        Hit::Http(H::PythonHttp),
        Hit::Db(D::Postgresql),
        Hit::Cloud(CloudKind::Gcp),
        Hit::Storage(StorageKind::GoogleCloudStorage),
        Hit::Boto,
        Hit::FileIo,
        Hit::Db(D::Mongodb),
    ] {
        assert!(found.contains_key(&expected), "{expected:?}: {found:?}");
    }
    assert_eq!(found.len(), 7, "{found:?}");
}

#[test]
fn swift_imports_types_and_strings() {
    let src = "import Foundation\nimport Alamofire\nimport GRDB\nimport CoreData\nimport RealmSwift\nimport FirebaseAuth\nimport SwiftUI\n\n\
               final class Api {\n    func load() {\n        URLSession.shared.dataTask(with: u)\n        let m = FileManager.default\n        let url = \"mongodb://db.internal/app\"\n    }\n}\n";
    let found = evidence("Sources/App/Api.swift", src);
    for expected in [
        Hit::Http(H::SwiftHttp),
        Hit::Db(D::Sqlite),
        Hit::Db(D::Other),
        Hit::Cloud(CloudKind::Gcp),
        Hit::Provider(ProviderKind::FirebaseAuth),
        Hit::FileIo,
        Hit::Db(D::Mongodb),
    ] {
        assert!(found.contains_key(&expected), "{expected:?}: {found:?}");
    }
    assert_eq!(found.len(), 7, "{found:?}");
}

#[test]
fn a_python_function_named_open_is_not_file_io() {
    let src = "def open(path):\n    pass\n\nopen('x')\n";
    assert!(!evidence("a.py", src).contains_key(&Hit::FileIo));
}

#[test]
fn apify_and_gemini_are_providers_and_browser_tools_stay_tools() {
    let packages = evidence(
        "package.json",
        r#"{"dependencies":{"apify-client":"1","@ai-sdk/google":"2","playwright":"1","browserbase":"1"}}"#,
    );
    assert_eq!(packages[&Hit::Provider(ProviderKind::Apify)], 1);
    assert_eq!(packages[&Hit::Provider(ProviderKind::GoogleGemini)], 1);
    assert_eq!(packages[&Hit::Provider(ProviderKind::Browserbase)], 1);
    assert_eq!(packages[&Hit::Browser(BrowserToolKind::Playwright)], 1);
    assert_eq!(packages.len(), 4);

    let src = "import { ApifyClient } from 'apify-client';\n\
               import { google } from '@ai-sdk/google';\n\
               import { chromium } from 'playwright';\n\
               new ApifyClient({ token: 'x' });\n\
               const model = google('gemini-2.5-pro');\n\
               chromium.launch();\n";
    let found = evidence("server/task.ts", src);
    assert_eq!(found[&Hit::Provider(ProviderKind::Apify)], 1);
    assert_eq!(found[&Hit::Provider(ProviderKind::GoogleGemini)], 1);
    assert_eq!(found[&Hit::Browser(BrowserToolKind::Playwright)], 1);

    let test_only = evidence(
        "test/e2e/a.spec.ts",
        "import { test, expect } from '@playwright/test';\ntest('x', () => {});\n",
    );
    assert!(test_only.contains_key(&Hit::Browser(BrowserToolKind::Playwright)));
    assert!(!test_only.keys().any(|hit| matches!(hit, Hit::Provider(_))));

    let providers = evidence(
        "src/worker.ts",
        "import { Browserbase } from '@browserbasehq/sdk';\n\
         import { Stagehand } from '@browserbasehq/stagehand';\n\
         import { browserless } from 'browserless';\n\
         new Stagehand({});\n",
    );
    assert_eq!(providers[&Hit::Provider(ProviderKind::Browserbase)], 1);
    assert_eq!(providers[&Hit::Provider(ProviderKind::Browserless)], 1);
    assert_eq!(providers[&Hit::Browser(BrowserToolKind::Stagehand)], 1);
}

#[test]
fn cloudflare_wrangler_durable_objects_and_sdk_imports() {
    let worker = evidence(
        "party/src/index.ts",
        "type Env = { Pile: DurableObjectNamespace };\n\
         import { DurableObject } from 'cloudflare:workers';\n",
    );
    assert!(worker.contains_key(&Hit::Cloud(CloudKind::Cloudflare)));

    let config = evidence(
        "party/cloudflare.config.ts",
        "import { defineConfig } from 'cf/config';\nexport default defineConfig({});\n",
    );
    assert!(config.contains_key(&Hit::Cloud(CloudKind::Cloudflare)));

    let packages = evidence(
        "party/package.json",
        r#"{"dependencies":{"partyserver":"1"},"devDependencies":{"wrangler":"4"}}"#,
    );
    assert_eq!(packages[&Hit::Cloud(CloudKind::Cloudflare)], 1);
}

#[test]
fn a_url_literal_with_no_plausible_host_is_not_a_service() {
    let ftp = Hit::Proto(ProtocolKind::Ftp);
    for source in [
        "let bad = ['ftp://x', 'file:///a', 'postgres://']; check(bad);",
        "assert(!isWeb('ftp://x'));",
    ] {
        assert!(evidence("src/urls.ts", source).is_empty(), "{source}");
    }
    assert_eq!(hit("src/a.ts", "put('ftp://files.acme.io/in');", ftp), 1);
    let db = "connect(`postgres://${user}:${password}@${host}/app`);";
    assert_eq!(hit("src/a.ts", db, Hit::Db(D::Postgresql)), 1);
}

#[test]
fn sqlite_and_libsql_drivers_are_databases() {
    for (module, kind) in [
        ("node:sqlite", D::Sqlite),
        ("bun:sqlite", D::Sqlite),
        ("better-sqlite3", D::Sqlite),
        ("@libsql/client", D::Libsql),
        ("drizzle-orm/libsql", D::Libsql),
        ("@duckdb/node-api", D::Duckdb),
    ] {
        let source = format!("import x from '{module}';");
        assert_eq!(hit("src/a.ts", &source, Hit::Db(kind)), 1, "{module}");
    }
    assert!(evidence("src/a.ts", "import x from './sqlite';").is_empty());
    let lazy = "const { drizzle } = await import('drizzle-orm/d1');";
    assert_eq!(hit("src/a.ts", lazy, Hit::Db(D::CloudflareD1)), 1);
}

#[test]
fn node_https_counts_as_a_client_and_not_as_a_server() {
    let client = Hit::Http(H::NodeHttp);
    for source in [
        "import { request } from 'node:https';\nrequest(url);",
        "import https from 'https';\nhttps.get(url);",
    ] {
        assert_eq!(hit("src/a.ts", source, client), 1, "{source}");
    }
    for source in [
        "import http from 'http';\nhttp.createServer(f);",
        "import { get } from './http';\nhttp.get(url);",
    ] {
        assert_eq!(hit("src/a.ts", source, client), 0, "{source}");
    }
}

#[test]
fn an_openai_compatible_package_is_not_openai() {
    let found = evidence(
        "src/a.ts",
        "import { createOpenAICompatible } from '@ai-sdk/openai-compatible';",
    );
    assert_eq!(
        found.into_keys().collect::<Vec<_>>(),
        [Hit::Provider(ProviderKind::OpenaiCompatible)]
    );
}

#[test]
fn vendor_names_in_a_table_are_not_evidence() {
    let source = "pub const T: &[&str] = &[\"api.openai.com\", \"sentry\", \"stripe\", \"authorization\", \"stripe-signature\", \"for update skip locked\"];\n";
    assert!(evidence("src/table.rs", source).is_empty());
    let tests = "#[cfg(test)]\nmod tests {\n    fn f() { get(\"https://api.openai.com\"); std::env::var(\"X\"); }\n}\n";
    assert!(evidence("src/table.rs", tests).is_empty());
}

#[test]
fn crawling_tools_and_proxies_have_kinds() {
    let found = evidence(
        "src/main.ts",
        "import { PlaywrightCrawler } from '@crawlee/playwright';\nconst proxyConfiguration = await Actor.createProxyConfiguration(x);\n",
    );
    assert_eq!(found[&Hit::Scrape(WebScrapingKind::Crawlee)], 1);
    assert_eq!(found[&Hit::Scrape(WebScrapingKind::ProxyConfiguration)], 1);
}
