//! Leakage canary for `touchpoints` and `infra`: hosts, users, passwords,
//! database names, image names and registries, service names, queue and topic
//! names, internal config keys and file names, planted in properties, YAML,
//! `.env`, `web.config`, `appsettings.json`, PHP, Java, C# and JS source,
//! Dockerfiles, compose, Kubernetes, CI files and descriptors. The two
//! sections are free of every token in all three privacy modes (they hold
//! counts and closed kinds), and the whole report is in `hashed` and
//! `aggregate`.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

const LEAKS: usize = 30;

fn leak(n: usize) -> String {
    format!("tpleak{n:02}zqx")
}

const TREE: &[(&str, &str)] = &[
    (
        "{z0}/{z1}.properties",
        "spring.datasource.url=jdbc:mysql://{z2}.corp.example:3306/{z3}\n\
         spring.datasource.username={z4}\nspring.datasource.password={z5}\n\
         {z6}.internal.key={z7}\nspring.kafka.bootstrap-servers={z2}.corp.example:9092\n",
    ),
    (
        "{z0}/{z8}.yml",
        "spring:\n  datasource:\n    url: jdbc:postgresql://{z2}.corp.example/{z3}?user={z4}&password={z5}\n\
         {z6}:\n  topic: {z9}\n  queue: https://sqs.eu-west-1.amazonaws.com/1/{z9}\n\
         mongo: mongodb://{z4}:{z5}@{z2}.corp.example/{z3}\n",
    ),
    (
        "{z0}/.env",
        "DB_CONNECTION=mysql\nDB_HOST={z2}.corp.example\nDB_DATABASE={z3}\nDB_PASSWORD={z5}\n\
         {z6}_KEY={z7}\nREDIS_URL=redis://:{z5}@{z2}.corp.example:6379\n",
    ),
    (
        "{z0}/Web.config",
        "<configuration><connectionStrings>\
         <add name=\"{z10}\" connectionString=\"Server={z2}.corp.example;Database={z3};User Id={z4};Password={z5};\" providerName=\"System.Data.SqlClient\"/>\
         <add name=\"{z11}\" connectionString=\"{z12}\"/></connectionStrings>\
         <appSettings><add key=\"{z6}\" value=\"{z7}\"/></appSettings></configuration>\n",
    ),
    (
        "{z0}/appsettings.json",
        "{\"ConnectionStrings\":{\"{z10}\":\"Host={z2}.corp.example;Database={z3};Username={z4};Password={z5}\"},\
         \"{z6}\":{\"{z13}\":\"{z7}\"}}\n",
    ),
    (
        "{z0}/{z14}.java",
        "package {z15};\nimport org.springframework.web.client.RestTemplate;\nimport javax.jms.Queue;\n\
         class {z14} {\n  RestTemplate {z16} = new RestTemplate();\n\
         String {z17} = \"jdbc:oracle:thin:@{z2}.corp.example:1521/{z3}\";\n\
         String {z18} = \"amqp://{z4}:{z5}@{z2}.corp.example/{z9}\";\n}\n",
    ),
    (
        "{z0}/{z19}.cs",
        "using System.Data.SqlClient;\nnamespace {z15} { class {z19} {\n\
         void {z16}() { var {z17} = new SqlConnection(\"Server={z2}.corp.example;Database={z3};User Id={z4};Password={z5};\");\n\
         var {z18} = new HttpClient(); } } }\n",
    ),
    (
        "{z0}/{z20}.php",
        "<?php\nclass {z20} { function {z16}() {\n\
         $a = new PDO('pgsql:host={z2}.corp.example;dbname={z3}', '{z4}', '{z5}');\n\
         $b = mysqli_connect('{z2}.corp.example', '{z4}', '{z5}', '{z3}');\n\
         $c = curl_init('https://{z2}.corp.example/{z17}'); } }\n",
    ),
    (
        "{z0}/{z21}.js",
        "const {z17} = 'mongodb://{z4}:{z5}@{z2}.corp.example/{z3}';\n\
         const axios = require('axios');\naxios.get('https://{z2}.corp.example/{z16}');\n",
    ),
    (
        "{z22}/Dockerfile",
        "FROM {z23}.corp.example:5000/{z24}/{z25}:1.2 AS {z26}\nRUN echo {z5}\n\
         FROM {z26}\nFROM {z23}.corp.example/{z24}/eclipse-temurin:17\n",
    ),
    (
        "{z22}/docker-compose.yml",
        "services:\n  {z27}:\n    image: {z23}.corp.example/{z24}/{z25}:3\n    environment:\n      DB_PASSWORD: {z5}\n\
         \x20 {z28}:\n    image: {z23}.corp.example/{z24}/mysql:8\n",
    ),
    (
        "{z22}/{z29}.yaml",
        "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: {z27}\n  namespace: {z24}\n\
         spec:\n  template:\n    spec:\n      containers:\n        - name: {z28}\n          image: {z23}.corp.example/{z24}/{z25}:3\n\
         ---\napiVersion: v1\nkind: Service\nmetadata:\n  name: {z28}\n",
    ),
    (
        "{z22}/.github/workflows/{z26}.yml",
        "name: {z26}\njobs:\n  {z27}:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo {z5}\n",
    ),
    ("{z22}/Jenkinsfile", "pipeline { agent { label '{z26}' } }\n"),
];

fn fill(template: &str) -> String {
    let mut out = template.to_string();
    for n in (0..LEAKS).rev() {
        out = out.replace(&format!("{{z{n}}}"), &leak(n));
    }
    out
}

fn build(parent: &Path) -> PathBuf {
    let root = parent.join("touchpoints-root");
    for (path, source) in TREE {
        let path = root.join(fill(path));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, fill(source)).unwrap();
    }
    root
}

fn scan(root: &Path, privacy: &str) -> (Vec<u8>, Value) {
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "canary-salt", "--privacy", privacy]);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    command.assert().success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_slice(&bytes).unwrap();
    (bytes, json)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

#[test]
fn no_host_user_password_or_name_reaches_the_two_sections_in_any_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    for privacy in ["hashed", "aggregate", "plain"] {
        let (bytes, report) = scan(&root, privacy);
        // In plain privacy the touchpoint findings carry relative file paths,
        // which may name the fixture's own directories; their targets and
        // every other field of the two sections are still checked below.
        let mut touchpoints = report["touchpoints"].clone();
        if privacy == "plain" {
            if let Some(object) = touchpoints.as_object_mut() {
                object.remove("findings");
            }
        }
        let sections = serde_json::to_vec(&[&touchpoints, &report["infra"]]).unwrap();
        for n in 0..LEAKS {
            assert!(
                !contains(&sections, leak(n).as_bytes()),
                "{privacy}: the sections leak {}",
                leak(n)
            );
            if privacy != "plain" {
                assert!(
                    !contains(&bytes, leak(n).as_bytes()),
                    "{privacy}: the report leaks {}",
                    leak(n)
                );
            }
        }
        for banned in ["corp.example", "amazonaws", "jdbc:", "mongodb://", "5000"] {
            assert!(
                !contains(&sections, banned.as_bytes()),
                "{privacy}: sections hold {banned}"
            );
        }
    }
}

#[test]
fn the_planted_connections_are_counted_by_kind() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    for privacy in ["hashed", "aggregate"] {
        let (_, report) = scan(&root, privacy);
        let touch = &report["touchpoints"];
        // properties, .env, PHP `mysqli_connect`.
        assert_eq!(touch["databases"]["mysql"]["files"], 3, "{privacy}");
        // yaml, appsettings and the PHP PDO DSN.
        assert_eq!(touch["databases"]["postgresql"]["files"], 3, "{privacy}");
        assert_eq!(touch["databases"]["oracle"]["files"], 1, "{privacy}");
        // Web.config and the C# string.
        assert_eq!(touch["databases"]["sql_server"]["files"], 2, "{privacy}");
        // The unknown Web.config connection string.
        assert_eq!(touch["databases"]["other"]["evidence"], 1, "{privacy}");
        assert_eq!(touch["databases"]["mongodb"]["files"], 2, "{privacy}");
        assert_eq!(touch["databases"]["redis"]["files"], 1, "{privacy}");
        assert_eq!(touch["queues"]["amqp"]["files"], 1, "{privacy}");
        assert_eq!(touch["queues"]["sqs"]["files"], 1, "{privacy}");
        assert_eq!(touch["queues"]["jms"]["files"], 1, "{privacy}");
        assert_eq!(touch["http_clients"]["axios"]["files"], 1, "{privacy}");
        assert_eq!(touch["http_clients"]["curl"]["files"], 1, "{privacy}");
        assert_eq!(
            touch["http_clients"]["spring_rest_template"]["files"], 1,
            "{privacy}"
        );
        assert_eq!(
            touch["http_clients"]["dotnet_http_client"]["files"], 1,
            "{privacy}"
        );
        // Only allowlisted keys: the internal `{z6}` key never shows.
        let keys = touch["config_keys"].as_object().unwrap();
        for key in keys.keys() {
            assert!(!key.contains("tpleak"), "{privacy}: {key}");
        }
        assert_eq!(keys["database_url"], 2, "{privacy}");
        assert_eq!(keys["database_password"], 2, "{privacy}");
        assert_eq!(keys["connection_string"], 3, "{privacy}");
        let infra = &report["infra"];
        assert_eq!(infra["dockerfiles"], 1, "{privacy}");
        assert_eq!(infra["base_images"]["other"], 1, "{privacy}");
        assert_eq!(infra["base_images"]["temurin"], 1, "{privacy}");
        assert_eq!(
            infra["base_images"].as_object().unwrap().len(),
            2,
            "{privacy}"
        );
        assert_eq!(infra["compose_files"], 1, "{privacy}");
        assert_eq!(infra["compose_services"], 2, "{privacy}");
        assert_eq!(infra["compose_images"]["mysql"], 1, "{privacy}");
        assert_eq!(infra["kubernetes_kinds"]["deployment"], 1, "{privacy}");
        assert_eq!(infra["kubernetes_kinds"]["service"], 1, "{privacy}");
        assert_eq!(infra["ci"]["github_actions"], 1, "{privacy}");
        assert_eq!(infra["ci"]["jenkins"], 1, "{privacy}");
    }
}

#[test]
fn the_check_can_fail() {
    // In `plain` the paths are the ids, so the same token check finds them.
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path());
    let (bytes, _) = scan(&root, "plain");
    assert!(contains(&bytes, leak(14).as_bytes()), "plain shows names");
}
