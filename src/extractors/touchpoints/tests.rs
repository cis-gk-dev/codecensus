//! Extractor-level tests: one file in, the touchpoints out.

use std::collections::BTreeMap;

use crate::extract::{Extractor, FileInput};
use crate::report::{
    CloudKind, DatabaseKind as D, HttpClientKind as H, ProtocolKind, QueueKind, ScheduleKind,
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
    assert_eq!(found[&Hit::Cloud(CloudKind::Aws)], 1);
    assert_eq!(found[&Hit::Db(D::Postgresql)], 1);
    assert_eq!(found.len(), 2);
}
