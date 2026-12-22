//! Explicit legacy C# compile scope at the CLI seam: unmatched first-party
//! source stays in the inventory but leaves active clone analysis, and all
//! uncertain or default project shapes stay active.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::Value;

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn body(class: &str) -> String {
    let mut text = format!("class {class} {{\n    int Run(int a, int b) {{\n");
    text.push_str("        int v0 = a + b;\n");
    for i in 1..45 {
        let previous = i - 1;
        text.push_str(&format!("        int v{i} = v{previous} * 2 + b;\n"));
    }
    text.push_str("        return v44;\n    }\n}\n");
    text
}

fn scan(root: &Path, extra: &[&str]) -> Value {
    let out = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("codecensus").unwrap();
    command
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .arg("--no-git")
        .args(["--fixed-clock", FIXED_CLOCK, "--fixed-salt", "scope-salt"])
        .args(extra)
        .assert()
        .success();
    let text = fs::read_to_string(out.path().join("codecensus-report.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn plain(root: &Path) -> Value {
    scan(root, &["--privacy", "plain", "--confirm-plain"])
}

fn files_of_clones(report: &Value) -> Vec<String> {
    report["clones"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["id"].as_str().unwrap().to_string())
        .collect()
}

fn location_files(report: &Value) -> Vec<String> {
    let mut files = Vec::new();
    for bucket in report["clones"]["buckets"].as_array().unwrap() {
        for location in bucket["locations"].as_array().unwrap() {
            files.push(location["file"].as_str().unwrap().to_string());
        }
    }
    files
}

fn legacy_project(compiles: &[&str]) -> String {
    let mut project = String::from(
        "<Project ToolsVersion=\"15.0\" xmlns=\"http://schemas.microsoft.com/developer/msbuild/2003\">\n  <ItemGroup>\n",
    );
    for file in compiles {
        project.push_str(&format!("    <Compile Include=\"{file}\" />\n"));
    }
    project.push_str("  </ItemGroup>\n</Project>\n");
    project
}

fn plain_files(report: &Value, wanted: &str) -> bool {
    report["inventory"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|file| file["id"].as_str() == Some(wanted))
}

#[test]
fn explicit_legacy_compile_list_marks_only_first_party_unmatched_source() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("tree");
    write(
        &root,
        "App/App.csproj",
        &legacy_project(&["Main.cs", "Keep.cs"]),
    );
    write(&root, "App/Main.cs", &body("Main"));
    write(&root, "App/Keep.cs", &body("Keep"));
    write(&root, "App/Unused.cs", &body("Unused"));
    // A generated path is not first-party, even when the compile list omits it.
    write(&root, "App/Form.Designer.cs", "partial class Form {}\n");

    let report = plain(&root);
    assert_eq!(report["inventory"]["unmatched_compile_count"], 1);
    assert_eq!(
        report["inventory"]["unmatched_compile_files"],
        serde_json::json!(["App/Unused.cs"])
    );
    assert!(plain_files(&report, "App/Unused.cs"));
    assert!(plain_files(&report, "App/Form.Designer.cs"));
    let csharp = &report["inventory"]["languages"]["C#"];
    assert_eq!(csharp["files"], 3, "Main, Keep and Unused stay counted");
    assert!(csharp["code"].as_u64().unwrap() > 0);
    let coverage = report["coverage"]["files"].as_array().unwrap();
    assert!(coverage.iter().any(|file| file["id"] == "App/Unused.cs"));

    let clones_files = files_of_clones(&report);
    assert!(clones_files.contains(&"App/Main.cs".to_string()));
    assert!(clones_files.contains(&"App/Keep.cs".to_string()));
    assert!(!clones_files.contains(&"App/Unused.cs".to_string()));
    let functions = report["metrics"]["functions"].as_array().unwrap();
    assert!(functions.iter().any(|f| f["file"] == "App/Main.cs"));
    assert!(!functions.iter().any(|f| f["file"] == "App/Unused.cs"));
    let locations = location_files(&report);
    assert!(!locations.contains(&"App/Unused.cs".to_string()));
    assert!(locations.contains(&"App/Main.cs".to_string()));
    assert!(locations.contains(&"App/Keep.cs".to_string()));
}

#[test]
fn privacy_levels_apply_the_same_identifier_rules_to_unmatched_files() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("tree");
    write(&root, "App/App.csproj", &legacy_project(&["Main.cs"]));
    write(&root, "App/Main.cs", &body("Main"));
    write(&root, "App/Unused.cs", &body("Unused"));

    let hashed = scan(&root, &[]);
    assert_eq!(hashed["inventory"]["unmatched_compile_count"], 1);
    let ids = hashed["inventory"]["unmatched_compile_files"]
        .as_array()
        .unwrap();
    assert_eq!(ids.len(), 1);
    let id = ids[0].as_str().unwrap();
    assert_ne!(id, "App/Unused.cs");
    let inventory_match = hashed["inventory"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["id"].as_str() == Some(id))
        .expect("unmatched ID is an inventory file ID");
    assert_eq!(inventory_match["language"], "C#");
    assert!(!serde_json::to_string(&hashed)
        .unwrap()
        .contains("Unused.cs"));

    let aggregate = scan(&root, &["--privacy", "aggregate"]);
    assert_eq!(aggregate["inventory"]["unmatched_compile_count"], 1);
    assert_eq!(
        aggregate["inventory"]["unmatched_compile_files"],
        serde_json::json!([])
    );
    assert!(!serde_json::to_string(&aggregate)
        .unwrap()
        .contains("Unused.cs"));
}

#[test]
fn linked_compile_items_match_across_project_directories() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("tree");
    write(
        &root,
        "Pkg/Pkg.csproj",
        "<Project><ItemGroup>\
           <Compile Include=\"Main.cs\" />\
           <Compile Include=\"..\\Shared\\Linked.cs\"><Link>Linked.cs</Link></Compile>\
         </ItemGroup></Project>\n",
    );
    write(&root, "Pkg/Main.cs", "class Main {}\n");
    write(&root, "Pkg/Unused.cs", "class Unused {}\n");
    write(&root, "Shared/Other.csproj", &legacy_project(&["Other.cs"]));
    write(&root, "Shared/Other.cs", "class Other {}\n");
    write(&root, "Shared/Linked.cs", "class Linked {}\n");

    let report = plain(&root);
    assert_eq!(report["inventory"]["unmatched_compile_count"], 1);
    assert_eq!(
        report["inventory"]["unmatched_compile_files"],
        serde_json::json!(["Pkg/Unused.cs"])
    );
    let clones_files = files_of_clones(&report);
    assert!(clones_files.contains(&"Shared/Linked.cs".to_string()));
    assert!(clones_files.contains(&"Pkg/Main.cs".to_string()));
    assert!(!clones_files.contains(&"Pkg/Unused.cs".to_string()));
}

#[test]
fn sdk_default_conditional_wildcard_and_incomplete_projects_stay_active() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("tree");
    write(
        &root,
        "sdk/Sdk.csproj",
        "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup>\
           <TargetFramework>net8.0</TargetFramework></PropertyGroup></Project>\n",
    );
    write(&root, "sdk/Main.cs", &body("SdkMain"));
    write(&root, "sdk/Unused.cs", &body("SdkUnused"));
    write(&root, "wild/Wild.csproj", &legacy_project(&["**\\*.cs"]));
    write(&root, "wild/Unused.cs", "class WildUnused {}\n");
    write(
        &root,
        "cond/Cond.csproj",
        "<Project><ItemGroup Condition=\"'$(Configuration)' == 'Debug'\">\
           <Compile Include=\"Main.cs\" /></ItemGroup></Project>\n",
    );
    write(&root, "cond/Main.cs", "class CondMain {}\n");
    write(&root, "cond/Unused.cs", "class CondUnused {}\n");
    write(
        &root,
        "broken/Broken.csproj",
        "<Project><ItemGroup><Compile Include=\"Main.cs\"></Project>\n",
    );
    write(&root, "broken/Unused.cs", "class BrokenUnused {}\n");
    write(&root, "orphan/Unused.cs", "class Orphan {}\n");
    write(
        &root,
        "dirbuild/Directory.Build.props",
        "<Project><ItemGroup><Compile Include=\"Main.cs\" /></ItemGroup></Project>\n",
    );
    write(&root, "dirbuild/Dir.csproj", &legacy_project(&["Main.cs"]));
    write(&root, "dirbuild/Main.cs", "class DirMain {}\n");
    write(&root, "dirbuild/Unused.cs", "class DirUnused {}\n");

    let report = plain(&root);
    assert_eq!(report["inventory"]["unmatched_compile_count"], 0);
    assert_eq!(
        report["inventory"]["unmatched_compile_files"],
        serde_json::json!([])
    );
    let clones_files = files_of_clones(&report);
    assert!(clones_files.contains(&"sdk/Unused.cs".to_string()));
    assert!(clones_files.contains(&"wild/Unused.cs".to_string()));
    assert!(clones_files.contains(&"cond/Unused.cs".to_string()));
    assert!(clones_files.contains(&"broken/Unused.cs".to_string()));
    assert!(clones_files.contains(&"orphan/Unused.cs".to_string()));
    assert!(clones_files.contains(&"dirbuild/Unused.cs".to_string()));
    let locations = location_files(&report);
    assert!(locations.contains(&"sdk/Unused.cs".to_string()));
    assert!(locations.contains(&"sdk/Main.cs".to_string()));
}
