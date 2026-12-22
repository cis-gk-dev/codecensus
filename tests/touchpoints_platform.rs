//! End-to-end checks for platform and provider indicators emitted by the
//! touchpoints extractor.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::{json, Value};

fn put(root: &Path, path: &str, content: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn scan_tree(files: &[(&str, &str)]) -> Value {
    let tree = tempfile::tempdir().unwrap();
    for (path, content) in files {
        put(tree.path(), path, content);
    }
    let out = tempfile::tempdir().unwrap();
    Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(tree.path())
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", "2026-01-01T00:00:00Z"])
        .args(["--fixed-salt", "platform-test"])
        .args(["--privacy", "plain", "--confirm-plain"])
        .assert()
        .success();
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn project() -> Value {
    scan_tree(&[
        (
            "package.json",
            r#"{"dependencies":{"apify-client":"1","@ai-sdk/google":"2","playwright":"1","browserbase":"1","@browserbasehq/stagehand":"1"},"devDependencies":{"wrangler":"4"}}"#,
        ),
        (
            "server/apify.ts",
            "import { ApifyClient } from 'apify-client';\nnew ApifyClient({ token: 'x' });\n",
        ),
        (
            "party/src/index.ts",
            "type Env = { Pile: DurableObjectNamespace };\n",
        ),
        (
            "wrangler.jsonc",
            r#"{"name":"x","durable_objects":{"bindings":[{"name":"P","class_name":"P"}]}}"#,
        ),
        (
            "Dockerfile",
            "FROM node:22-bookworm AS deps\n\
             FROM node:22-bookworm AS builder\n\
             FROM node:22-bookworm AS production\n",
        ),
        (".nvmrc", "22\n"),
        (
            "App.csproj",
            r#"<Project ToolsVersion="15.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003"><PropertyGroup><OutputType>WinExe</OutputType><TargetFrameworkVersion>v4.8</TargetFrameworkVersion></PropertyGroup></Project>"#,
        ),
        (
            "Lib.csproj",
            r#"<Project ToolsVersion="15.0" xmlns="http://schemas.microsoft.com/developer/msbuild/2003"><PropertyGroup><OutputType>Library</OutputType><TargetFrameworkVersion>v4.8</TargetFrameworkVersion></PropertyGroup></Project>"#,
        ),
        (
            "Cross.csproj",
            r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>Library</OutputType><TargetFramework>net8.0</TargetFramework></PropertyGroup></Project>"#,
        ),
        ("Setup.vdproj", "\"DeployProject\""),
    ])
}

#[test]
fn providers_and_browser_tools_are_separate_fields() {
    let report = project();
    let touch = &report["touchpoints"];
    let providers = &touch["providers"];
    assert_eq!(providers["apify"]["files"], 2);
    assert_eq!(providers["google_gemini"]["files"], 1);
    assert_eq!(providers["browserbase"]["files"], 1);
    assert!(providers.get("playwright").is_none());
    assert!(providers.get("stagehand").is_none());

    let browser = &touch["browser_automation"];
    assert_eq!(browser["playwright"]["files"], 1);
    assert_eq!(browser["stagehand"]["files"], 1);

    let findings = touch["findings"].as_array().unwrap();
    assert!(findings.iter().any(|finding| {
        finding["file"] == "server/apify.ts"
            && finding["target"] == json!({"type": "provider", "kind": "apify"})
    }));
    assert!(findings.iter().any(|finding| {
        finding["target"] == json!({"type": "browser_automation", "kind": "playwright"})
    }));
}

#[test]
fn platform_release_indicators_are_counted() {
    let report = project();
    assert_eq!(
        report["touchpoints"]["cloud"]["cloudflare"]["files"], 3,
        "the package, the Worker types and the Wrangler configuration"
    );
    assert_eq!(
        report["infra"]["deployment"],
        json!({
            "cloudflare_wrangler": 1,
            "cloudflare_durable_objects": 2,
            "windows_win_exe": 1,
            "windows_library": 1,
            "windows_installer": 1
        })
    );
    assert_eq!(
        report["infra"]["node_versions"],
        json!({
            "docker_build:22": 2,
            "docker_final:22": 1,
            "version_file:22": 1
        })
    );
}
