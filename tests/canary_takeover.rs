//! Leakage canary for the inputs that show what a takeover costs: hosts in
//! markup, JSON, Dockerfiles and nested variables, the product's own address,
//! tables created in code, migrations, webhook variables, middleware paths,
//! translation folders and platform templates. None of the names planted there
//! is in `hashed` or `aggregate`, and in `plain` only hosts and paths are.

use std::fs;

use assert_cmd::Command;
use serde_json::Value;

const LEAKS: usize = 26;

fn leak(n: usize) -> String {
    format!("tkleak{n:02}zqx")
}

const TREE: &[(&str, &str)] = &[
    (
        "index.html",
        "<link rel=\"canonical\" href=\"https://{z0}.co/{z1}\">\n<script src=\"https://{z2}.co/{z1}.js\"></script>\n\
         <form action=\"https://{z3}.co/{z1}\"></form>\n<meta property=\"og:url\" content=\"https://{z4}.co\">\n",
    ),
    ("CNAME", "{z5}.co\n"),
    ("public/robots.txt", "Sitemap: https://{z6}.co/{z1}.xml\n"),
    (
        "package.json",
        "{\"name\": \"{z7}\", \"homepage\": \"https://{z8}.co\", \"dependencies\": {\"astro\": \"5\"}}\n",
    ),
    ("config/{z9}.json", "{\"{z10}\": {\"url\": \"https://{z11}.co/{z1}\", \"key\": \"GITHUB_TOKEN\"}}\n"),
    (
        "wrangler.jsonc",
        "{ \"main\": \"src/{z12}.ts\", \"vars\": { \"SITE_URL\": \"https://{z13}.co\", \"MAP\": { \"{z10}\": [\"https://{z14}.co/{z1}\"] } },\n\
         \"routes\": [{ \"pattern\": \"{z15}.co/*\" }] }\n",
    ),
    ("src/{z12}.ts", "export default { async email(message) { await fetch(env.SLACK_WEBHOOK_{z16}); } };\n"),
    (
        "Dockerfile",
        "FROM node:22\nRUN curl https://{z17}.co/{z1} && gh api /{z18}\n",
    ),
    (
        "src/middleware.ts",
        "export const onRequest = ({ pathname }) => { if (pathname === '/{z19}') return new Response(null); };\n",
    ),
    ("src/{z20}.ts", "db.exec(`CREATE TABLE {z21} (id int)`);\nspawn('gh', ['pr', '{z18}']);\n"),
    ("migrations/{z22}.sql", "ALTER TABLE {z21} ADD COLUMN {z23} int;\nUPDATE {z21} SET {z23} = '{z24}';\n"),
    ("content/{z22}/en/{z24}.md", "{z24}\n"),
    ("content/{z22}/ja/{z24}.md", "{z24}\n"),
    ("pubspec.yaml", "name: {z7}\n"),
    ("windows/runner/main.cpp", "#include <windows.h>\n// {z24}\nWin32Window::Size size(1280, 720);\n"),
    (
        "Sources/App/{z20}.swift",
        "let a = ProcessInfo.processInfo.environment[\"ACME_{z25}_KEY\"]\n",
    ),
    ("drawings/{z22}.dxf", "0\n{z24}\n"),
];

fn fill(template: &str) -> String {
    (0..LEAKS).rev().fold(template.to_string(), |out, n| {
        out.replace(&format!("{{z{n}}}"), &leak(n))
    })
}

fn scan(privacy: &str) -> Value {
    let tree = tempfile::tempdir().unwrap();
    for (path, text) in TREE {
        let path = tree.path().join(fill(path));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, fill(text)).unwrap();
    }
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command
        .arg("scan")
        .arg(tree.path())
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "canary-salt", "--privacy", privacy]);
    if privacy == "plain" {
        command.arg("--confirm-plain");
    }
    command.assert().success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// The numbers that the planted inputs give.
fn facts(report: &Value) -> Vec<Value> {
    let touchpoints = &report["touchpoints"];
    let inventory = &report["inventory"];
    vec![
        touchpoints["external_hosts"]["own"].clone(),
        touchpoints["external_hosts"]["unrecognized"].clone(),
        touchpoints["external_hosts"]["only_in_json"].clone(),
        touchpoints["providers_by_role"].clone(),
        touchpoints["outbound_webhooks"].clone(),
        touchpoints["http_surface"]["middleware_paths"].clone(),
        touchpoints["environment_variables"].clone(),
        report["invisible_logic"]["created_tables"].clone(),
        report["infra"]["migration_tools"].clone(),
        report["infra"]["ops"]["migrations"].clone(),
        inventory["content_locales"].clone(),
        inventory["domain_files"].clone(),
        inventory["worker_handlers"].clone(),
        inventory["application_targets"].clone(),
    ]
}

#[test]
fn no_planted_name_leaves_and_every_level_has_the_same_numbers() {
    let plain = scan("plain");
    let expected = facts(&plain);
    // The inputs are read: the canary is not green because nothing happened.
    assert_eq!(expected[0], 7, "own addresses");
    assert_eq!(expected[1], 5, "unrecognized hosts");
    assert_eq!(expected[2], 1, "a host only in JSON");
    assert_eq!(expected[3]["github"]["product"]["files"], 2);
    assert_eq!(expected[4]["files"], 1);
    assert_eq!(expected[5], 1);
    assert_eq!(expected[7]["in_code"], 1);
    assert_eq!(expected[9]["altering"], 1);
    assert_eq!(expected[10]["locales"], 2);
    for value in &expected {
        let text = value.to_string();
        assert!(!text.contains("tkleak"), "plain: {text}");
    }
    for privacy in ["hashed", "aggregate"] {
        let report = scan(privacy);
        assert_eq!(facts(&report), expected, "{privacy}");
        let text = report.to_string().to_lowercase();
        for n in 0..LEAKS {
            assert!(!text.contains(&leak(n)), "{privacy}: leaks {}", leak(n));
        }
        for word in ["github_token", "slack_webhook", "site_url"] {
            assert!(!text.contains(word), "{privacy}: {word}");
        }
    }
}
