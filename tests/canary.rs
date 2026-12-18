//! A language-independent leakage canary at the CLI seam.
//!
//! Every directory and file name in the tree, the scan root's own name, and
//! every declared package, type and function name carries a unique token. In
//! `hashed` and `aggregate` none of them may appear anywhere in the report
//! bytes. The check reads raw bytes, not parsed fields, so a leak into any
//! field (a free-text `meta` field, a map key, a node id) is caught whichever
//! extractor or language caused it.
//!
//! Add a language by adding a source to `TREE`; `every_language_is_in_the_tree`
//! names the ones that must be there.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

const FIXED_CLOCK: &str = "2026-01-01T00:00:00Z";
const TOKEN_COUNT: usize = 110;
const ROOT_TOKEN: usize = 46;

/// The token for the `n`th name. Distinct, and not a prefix of another.
fn canary(n: usize) -> String {
    format!("CNRY{n:03}ZQX")
}

/// `(path, source)` pairs. `{cN}` in either becomes the `N`th canary token, so
/// every path segment and every declared name is unique.
const TREE: &[(&str, &str)] = &[
    (
        "{c0}/{c1}/{c2}.java",
        "package {c3}.{c4};\nimport {c5}.{c6}.Other;\nimport java.util.List;\n\
         public class {c2} extends {c7} implements {c8} {\n  @Inject {c9} dep;\n  \
         public void {c10}(int a) { if (a > 0) { a++; } }\n}\n",
    ),
    (
        "{c0}/{c1}/{c11}.java",
        "package {c3}.{c4};\npublic class {c7} {}\ninterface {c8} {}\nclass {c9} {}\n",
    ),
    (
        "{c12}/{c13}/{c14}.cs",
        "namespace {c15}.{c16}\n{\n  public class {c14} : {c17}\n  {\n    \
         public void {c18}(int a) { if (a > 0) { a++; } }\n  }\n  public class {c17} {}\n}\n",
    ),
    (
        "{c19}/{c20}/{c21}.js",
        "export function {c22}(a) { if (a) { return {c23}(a); } return 1; }\n\
         function {c23}(b) { return b + 1; }\nclass {c24} {}\n",
    ),
    (
        "{c19}/{c25}/{c26}.ts",
        "export class {c27} { {c28}(a: number): number { return a > 1 ? a : 1; } }\n\
         export interface {c29} { x: number }\n",
    ),
    (
        "{c30}/{c31}/{c32}.php",
        "<?php\nnamespace {c33}\\{c34};\nclass {c32} extends {c35} {\n  \
         public function {c36}($a) { if ($a) { return 1; } return 2; }\n}\nclass {c35} {}\n",
    ),
    // Graph inputs: namespaces, `using` forms, module specifiers, path aliases,
    // workspace package names, `#imports`, bare (external) specifiers and
    // include paths. Tokens 58-97.
    (
        "{c58}/{c59}.cs",
        "using {c60}.{c61};\nusing static {c60}.{c62};\nusing {c63} = {c60}.{c64};\n\
         using {c71}.{c72};\nnamespace {c60}.{c65};\n\
         public class {c66} : {c67}, {c68} { public {c66}({c67} dep) {} }\n",
    ),
    (
        "{c58}/{c70}.cs",
        "namespace {c60}.{c61};\npublic interface {c67} {}\npublic class {c62} {}\npublic class {c64} {}\n",
    ),
    (
        "{c73}/tsconfig.json",
        "{\n  // alias\n  \"compilerOptions\": { \"baseUrl\": \".\", \"paths\": { \"@{c74}/*\": [\"{c75}/*\"] }, },\n}\n",
    ),
    (
        "{c73}/package.json",
        "{ \"name\": \"@{c76}/{c77}\", \"imports\": { \"#{c78}/*\": \"./{c75}/*.js\" } }\n",
    ),
    (
        "{c73}/{c75}/{c79}.ts",
        "import { a } from '@{c74}/{c80}';\nimport '#{c78}/{c80}';\nimport x from '@{c81}/{c82}';\n\
         import y from '{c83}-utils/deep';\nimport z from '@{c76}/{c77}';\nimport('./{c80}');\n\
         import(`./${dyn}`);\nrequire(variable);\nrequire('./{c84}');\n\
         export class {c85} extends {c86} {}\n",
    ),
    (
        "{c73}/{c75}/{c80}.ts",
        "export class {c86} {}\nexport const a = 1;\n",
    ),
    (
        "{c87}/{c88}.php",
        "<?php\nnamespace {c89}\\{c90};\nuse {c91}\\{c92};\nuse {c93}\\{c94} as {c95};\n\
         require_once __DIR__ . '/{c96}.php';\ninclude $dyn . '{c97}.php';\n\
         class {c88} extends {c92} implements {c95} {}\n",
    ),
    (
        "{c87}/{c96}.php",
        "<?php\nnamespace {c91};\nclass {c92} {}\n",
    ),
    ("{c37}/{c38}/{c39}.xyzunknown", "plain words {c40}\n"),
    ("{c37}/{c41}.{c42}", "no known extension here\n"),
    ("{c43}/{c44}/Makefile", "all:\n\techo hi\n"),
    ("{c45}.md", "# notes\n"),
    // Manifests. Tokens 48-57 are the client's own groupIds, artifactIds,
    // property names and repository hosts: none may reach the report. The
    // public coordinates and the plain version numbers may, and are checked
    // in `manifests_report_public_facts_and_hide_internal_names`.
    (
        "{c48}/pom.xml",
        "<project>\n<parent><groupId>org.springframework.boot</groupId>\
         <artifactId>spring-boot-starter-parent</artifactId><version>3.2.1</version>\
         <relativePath/></parent>\n<groupId>com.{c49}</groupId><artifactId>{c50}</artifactId>\n\
         <properties><{c54}.version>1.2.3</{c54}.version></properties>\n<dependencies>\n\
         <dependency><groupId>com.{c49}.shared</groupId><artifactId>{c51}</artifactId>\
         <version>${{c54}.version}</version></dependency>\n\
         <dependency><groupId>com.{c55}</groupId><artifactId>{c56}</artifactId>\
         <version>2.0-{c57}</version></dependency>\n\
         <dependency><groupId>org.postgresql</groupId><artifactId>postgresql</artifactId>\
         <version>42.6.0</version></dependency>\n</dependencies>\n\
         <repositories><repository><url>https://{c52}.corp.example/maven</url></repository>\
         </repositories>\n</project>\n",
    ),
    (
        "{c48}/.mvn/settings.xml",
        "<settings><mirrors><mirror><url>https://{c53}.corp.example:8443/m</url></mirror>\
         </mirrors></settings>\n",
    ),
    (
        "{c48}/gradle/build.gradle",
        "group = 'com.{c49}.gradle'\nrepositories {\n  mavenCentral()\n  \
         maven { url 'https://{c52}.corp.example/gradle' }\n}\ndependencies {\n  \
         implementation 'com.{c55}:{c56}:1.0'\n  \
         implementation 'org.apache.commons:commons-lang3:3.13.0'\n}\n",
    ),
    (
        "{c48}/lib/{c56}-client-1.0.jar",
        "PK\u{3}\u{4}\0\0not text\0\0",
    ),
    (
        "{c48}/lib/commons-lang-2.6.jar",
        "PK\u{3}\u{4}\0\0not text\0\0",
    ),
    // Ecosystems: client-named custom annotations and attributes, annotation
    // arguments, config element values, and JSP, aspx and svc file names.
    // Tokens 98-109. Only counts and closed-vocabulary keys may reach the
    // report.
    (
        "{c107}/{c100}.jsp",
        "<%@ page import=\"{c98}\" %>\n<% String {c99} = \"{c99}\"; %>\n<%= {c99} %>\n",
    ),
    (
        "{c107}/{c101}.aspx",
        "<%@ Page Inherits=\"{c102}.{c101}\" %>\n<% {c99}(); %>\n",
    ),
    ("{c107}/{c108}.svc", "<%@ ServiceHost Service=\"{c102}.{c108}\" %>\n"),
    (
        "{c107}/WEB-INF/web.xml",
        "<web-app><servlet><servlet-name>{c103}</servlet-name>\
         <servlet-class>{c102}.{c98}</servlet-class></servlet></web-app>\n",
    ),
    (
        "{c107}/applicationContext.xml",
        "<beans xmlns=\"http://www.springframework.org/schema/beans\">\
         <bean id=\"{c103}\" class=\"{c102}.{c109}\"/></beans>\n",
    ),
    (
        "{c107}/Web.config",
        "<configuration><system.serviceModel><services><service name=\"{c102}.{c108}\"/>\
         </services></system.serviceModel></configuration>\n",
    ),
    (
        "{c107}/{c104}.java",
        "package {c102};\nimport org.apache.struts.action.Action;\nimport {c102}.{c109};\n\
         @{c98}(\"{c99}\") @{c105}.{c98}\nclass {c104} extends Action {}\n",
    ),
    (
        "{c107}/{c106}.cs",
        "using System.Web.UI;\nusing {c102}.{c109};\n[{c98}(\"{c99}\")] [DllImport(\"{c99}.dll\")]\n\
         class {c106} {}\n",
    ),
];

fn fill(template: &str, tokens: &[String]) -> String {
    let mut out = template.to_string();
    for (n, token) in tokens.iter().enumerate().rev() {
        out = out.replace(&format!("{{c{n}}}"), token);
    }
    out
}

fn build(parent: &Path, tokens: &[String]) -> PathBuf {
    let root = parent.join(format!("{}-root", tokens[ROOT_TOKEN]));
    for (path, source) in TREE {
        let path = root.join(fill(path, tokens));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, fill(source, tokens)).unwrap();
    }
    root
}

fn scan(root: &Path, privacy: &[&str]) -> (Vec<u8>, Value) {
    let out = tempfile::tempdir().unwrap();
    let output = Command::cargo_bin("codecensus")
        .unwrap()
        .arg("scan")
        .arg(root)
        .arg("--out")
        .arg(out.path())
        .args(["--fixed-clock", FIXED_CLOCK, "--fixed-salt", "canary-salt"])
        .args(privacy)
        .output()
        .unwrap();
    assert!(output.status.success(), "{privacy:?}: {output:?}");
    let bytes = fs::read(out.path().join("codecensus-report.json")).unwrap();
    let json = serde_json::from_slice(&bytes).unwrap();
    (bytes, json)
}

fn plain(root: &Path) -> (Vec<u8>, Value) {
    scan(root, &["--privacy", "plain", "--confirm-plain"])
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

fn tokens() -> Vec<String> {
    (0..TOKEN_COUNT).map(canary).collect()
}

#[test]
fn no_name_reaches_the_report_in_hashed_or_aggregate() {
    let tmp = tempfile::tempdir().unwrap();
    let tokens = tokens();
    let root = build(tmp.path(), &tokens);
    for privacy in ["hashed", "aggregate"] {
        let (bytes, _) = scan(&root, &["--privacy", privacy]);
        for token in &tokens {
            assert!(
                !contains(&bytes, token.as_bytes()),
                "{privacy}: the report leaks {token}"
            );
        }
    }
}

#[test]
fn ecosystems_count_the_planted_files_and_hide_their_names() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path(), &tokens());
    for privacy in ["hashed", "aggregate"] {
        let (_, report) = scan(&root, &["--privacy", privacy]);
        let java = &report["ecosystems"]["java"];
        assert_eq!(java["counts"]["jsp_files"], 1, "{privacy}");
        assert_eq!(java["counts"]["jsp_scriptlets"], 1, "{privacy}");
        assert_eq!(java["indicators"]["struts1"]["files"], 1, "{privacy}");
        assert_eq!(java["indicators"]["spring_xml"]["files"], 1, "{privacy}");
        assert_eq!(java["indicators"]["web_xml"]["files"], 1, "{privacy}");
        // `@Name("x") @pkg.Name`: both custom annotations are `other`.
        assert_eq!(java["annotations"]["other"], 2, "{privacy}");
        let csharp = &report["ecosystems"]["csharp"];
        assert_eq!(csharp["counts"]["aspx_files"], 1, "{privacy}");
        assert_eq!(csharp["counts"]["svc_files"], 1, "{privacy}");
        assert_eq!(csharp["indicators"]["wcf"]["files"], 2, "{privacy}");
        assert_eq!(csharp["attributes"]["other"], 1, "{privacy}");
        assert_eq!(csharp["attributes"]["dll_import"], 1, "{privacy}");
        // Only closed vocabulary keys appear.
        let allowed = |key: &str| {
            key.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        };
        for language in [java, csharp] {
            for map in [
                "indicators",
                "annotations",
                "attributes",
                "namespaces",
                "counts",
            ] {
                for key in language[map]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, _)| k)
                {
                    assert!(allowed(key), "{privacy}: odd key {key}");
                }
            }
        }
    }
}

#[test]
fn the_canary_check_can_fail() {
    // In `plain` names are the ids, so the same check must find them. Without
    // this the test above could pass on a check that finds nothing.
    let tmp = tempfile::tempdir().unwrap();
    let tokens = tokens();
    let root = build(tmp.path(), &tokens);
    let (bytes, _) = plain(&root);
    assert!(contains(&bytes, tokens[2].as_bytes()), "plain shows names");
}

#[test]
fn graph_names_show_in_plain_and_the_planted_edges_resolve() {
    // In `plain` the graph names namespaces, packages and specifiers, so the
    // hashed check above can fail; and the planted aliases, externals and
    // dynamic imports each took their branch.
    let tmp = tempfile::tempdir().unwrap();
    let tokens = tokens();
    let root = build(tmp.path(), &tokens);
    let (bytes, report) = plain(&root);
    for n in [60, 81, 83, 91] {
        assert!(
            contains(&bytes, tokens[n].as_bytes()),
            "plain shows token {n}"
        );
    }
    let from = format!("{}/{}/{}.ts", tokens[73], tokens[75], tokens[79]);
    let alias_target = format!("{}/{}/{}.ts", tokens[73], tokens[75], tokens[80]);
    let edges = report["graph"]["edges"].as_array().unwrap();
    let of_file: Vec<&Value> = edges.iter().filter(|e| e["from"] == from).collect();
    let internal_to_target = of_file
        .iter()
        .filter(|e| e["status"] == "internal" && e["to"] == alias_target)
        .count();
    // The alias, the `#import`, the `.js` probe and the literal dynamic import.
    assert_eq!(internal_to_target, 3, "{of_file:?}");
    let count = |status: &str| of_file.iter().filter(|e| e["status"] == status).count();
    assert_eq!(count("external"), 2, "two bare specifiers");
    // The template import, `require(variable)`, the missing file and the
    // workspace package that has no entry file.
    assert_eq!(count("unresolved"), 4);
}

#[test]
fn manifests_report_public_facts_and_hide_internal_names() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path(), &tokens());
    for privacy in [
        &["--privacy", "hashed"][..],
        &["--privacy", "aggregate"][..],
    ] {
        let (_, report) = scan(&root, privacy);
        let deps = &report["dependencies"];
        let named: Vec<&str> = deps["dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["coordinate"]["name"].as_str())
            .collect();
        for public in ["spring-boot-starter-parent", "postgresql", "commons-lang3"] {
            assert!(named.contains(&public), "{privacy:?}: {public} is public");
        }
        let hidden = deps["dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["coordinate"]["name"].is_null())
            .count();
        let indicators = &deps["summary"]["private_dependency_indicators"];
        // Counted in the summary even when not listed (aggregate).
        assert_eq!(indicators["not_public_dependencies"], 2, "{privacy:?}");
        assert_eq!(
            indicators["declared_in_scan_dependencies"], 1,
            "{privacy:?}"
        );
        assert_eq!(indicators["custom_registries"], 3, "{privacy:?}");
        assert_eq!(indicators["committed_jars"], 2, "{privacy:?}");
        if privacy == ["--privacy", "aggregate"] {
            assert_eq!(hidden, 0, "aggregate lists public coordinates only");
        } else {
            assert_eq!(hidden, 3, "hashed lists hidden ones by identifier");
        }
        let runtime_text = report["runtimes"].to_string();
        assert!(!runtime_text.contains("CNRY"));
    }
}

#[test]
fn plain_shows_the_internal_coordinates_so_the_check_can_fail() {
    let tmp = tempfile::tempdir().unwrap();
    let tokens = tokens();
    let root = build(tmp.path(), &tokens);
    let (bytes, _) = plain(&root);
    for n in [49, 51, 55, 56] {
        assert!(
            contains(&bytes, tokens[n].as_bytes()),
            "plain shows token {n}"
        );
    }
    // A repository host is never kept, even in plain.
    for n in [52, 53] {
        assert!(
            !contains(&bytes, tokens[n].as_bytes()),
            "no host, token {n}"
        );
    }
}

#[test]
fn every_language_is_in_the_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = build(tmp.path(), &tokens());
    let (_, report) = plain(&root);
    let languages = report["metrics"]["languages"].as_object().unwrap();
    for wanted in ["Java", "C#", "JavaScript", "TypeScript", "PHP"] {
        assert!(languages.contains_key(wanted), "no {wanted} in metrics");
    }
    for wanted in ["Java", "C#", "JavaScript", "PHP"] {
        assert!(
            report["graph"]["languages"][wanted].is_object(),
            "no {wanted} graph"
        );
    }
    assert!(
        report["coverage"]["unknown_extensions"]
            .as_object()
            .is_some_and(|m| !m.is_empty()),
        "no unknown file"
    );
}

/// The three ways a client-internal name hides behind a public one. Each token
/// is planted in every manifest format; none may reach `hashed` or `aggregate`,
/// and all must show in `plain`, so the check can fail.
///
/// - internal group under a public prefix (`org.apache.<z>`)
/// - internal artifact under a real public group (`org.springframework.boot:<z>`)
/// - internal plugin id under a public prefix (`org.apache.<z>.conventions`)
mod public_prefix {
    use super::*;

    const LEAKS: usize = 24;

    fn leak(n: usize) -> String {
        format!("zebraleak{n:02}zqx")
    }

    const TREE: &[(&str, &str)] = &[
        (
            "mvn/pom.xml",
            "<project><modelVersion>4.0.0</modelVersion><groupId>g</groupId><artifactId>a</artifactId>\
             <version>1</version><dependencies>\n\
             <dependency><groupId>org.apache.{z0}</groupId><artifactId>{z1}-core</artifactId><version>1.0</version></dependency>\n\
             <dependency><groupId>com.google.{z0}</groupId><artifactId>{z2}</artifactId><version>2.0</version></dependency>\n\
             <dependency><groupId>org.springframework.boot</groupId><artifactId>{z3}-starter</artifactId><version>1.0</version></dependency>\n\
             <dependency><groupId>org.apache.struts</groupId><artifactId>struts-core-{z4}</artifactId><version>1.0</version></dependency>\n\
             <dependency><groupId>org.slf4j</groupId><artifactId>slf4j-api</artifactId><version>2.0.9</version></dependency>\n\
             </dependencies><build><plugins>\
             <plugin><groupId>org.apache.maven.plugins</groupId><artifactId>{z5}-plugin</artifactId><version>1.0</version></plugin>\n\
             <plugin><groupId>org.apache.{z0}</groupId><artifactId>{z6}-maven-plugin</artifactId><version>1.0</version></plugin>\n\
             </plugins></build></project>\n",
        ),
        (
            "groovy/build.gradle",
            "buildscript {\n  dependencies {\n    classpath 'org.apache.{z0}:{z7}:1.0'\n    \
             classpath group: 'org.springframework.boot', name: '{z8}', version: '1.0'\n  }\n}\n\
             plugins {\n  id 'org.apache.{z0}.conventions{z9}' version '1.0'\n  \
             id 'org.springframework.boot.{z10}'\n  id 'java'\n}\n\
             dependencies {\n  implementation 'com.google.{z0}:{z11}:1.0'\n  \
             implementation 'org.springframework.boot:{z12}:1.0'\n  \
             implementation 'org.slf4j:slf4j-api:2.0.9'\n}\n",
        ),
        (
            "kts/build.gradle.kts",
            "buildscript {\n  dependencies {\n    classpath(\"org.apache.{z0}:{z13}:1.0\")\n    \
             classpath(\"org.springframework.boot:{z14}:1.0\")\n  }\n}\n\
             plugins {\n  id(\"org.apache.{z0}.kconv{z15}\") version \"1.0\"\n  \
             id(\"org.springframework.boot.{z16}\")\n  java\n}\n\
             dependencies {\n  api(\"org.apache.{z0}:{z17}:1.0\")\n  \
             implementation(\"com.google.{z0}:{z18}:1.0\")\n  \
             implementation(\"org.springframework.boot:{z19}:1.0\")\n  \
             implementation(\"org.slf4j:slf4j-api:2.0.9\")\n}\n",
        ),
        (
            "ivy/ivy.xml",
            "<ivy-module version=\"2.0\"><info organisation=\"o\" module=\"m\"/><dependencies>\
             <dependency org=\"org.apache.{z0}\" name=\"{z20}\" rev=\"1.0\"/>\
             <dependency org=\"org.springframework.boot\" name=\"{z21}\" rev=\"1.0\"/>\
             <dependency org=\"com.google.{z0}\" name=\"{z22}\" rev=\"1.0\"/>\
             <dependency org=\"org.slf4j\" name=\"slf4j-api\" rev=\"2.0.9\"/>\
             </dependencies></ivy-module>\n",
        ),
        ("jars/lib/{z23}-1.0.jar", "PK\u{3}\u{4}\0\0not text\0\0"),
    ];

    fn fill(template: &str) -> String {
        let mut out = template.to_string();
        for n in (0..LEAKS).rev() {
            out = out.replace(&format!("{{z{n}}}"), &leak(n));
        }
        out
    }

    fn build(parent: &Path) -> PathBuf {
        let root = parent.join("public-prefix-root");
        for (path, source) in TREE {
            let path = root.join(fill(path));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, fill(source)).unwrap();
        }
        root
    }

    #[test]
    fn internal_names_behind_a_public_prefix_stay_out_of_hashed_and_aggregate() {
        let tmp = tempfile::tempdir().unwrap();
        let root = build(tmp.path());
        for privacy in ["hashed", "aggregate"] {
            let (bytes, report) = scan(&root, &["--privacy", privacy]);
            for n in 0..LEAKS {
                assert!(
                    !contains(&bytes, leak(n).as_bytes()),
                    "{privacy}: the report leaks {}",
                    leak(n)
                );
            }
            assert!(!contains(&bytes, b"zebraleak"), "{privacy}");
            let named: Vec<&str> = report["dependencies"]["dependencies"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|d| d["coordinate"]["name"].as_str())
                .collect();
            assert!(
                named.contains(&"slf4j-api"),
                "{privacy}: exact catalog rows stay named, got {named:?}"
            );
            let not_public = report["dependencies"]["summary"]["private_dependency_indicators"]
                ["not_public_dependencies"]
                .as_u64()
                .unwrap();
            assert!(
                not_public >= 18,
                "{privacy}: counted in aggregate: {not_public}"
            );
        }
    }

    #[test]
    fn plain_shows_them_so_the_check_can_fail() {
        let tmp = tempfile::tempdir().unwrap();
        let root = build(tmp.path());
        let (bytes, _) = plain(&root);
        for n in 0..LEAKS {
            assert!(
                contains(&bytes, leak(n).as_bytes()),
                "plain shows {} in {}",
                leak(n),
                String::from_utf8_lossy(&bytes)
                    .chars()
                    .take(6000)
                    .collect::<String>()
            );
        }
    }
}

/// Internal names of the .NET, npm and composer manifests: NuGet ids, npm
/// scopes and package names, composer vendors and packages, and the hosts of
/// private feeds, in every file that can hold one. None may reach `hashed` or
/// `aggregate`. `plain` shows the coordinates (never a host or a token), so the
/// check can fail.
mod ecosystems {
    use super::*;

    const LEAKS: usize = 19;

    fn leak(n: usize) -> String {
        format!("ecoleak{n:02}zqx")
    }

    const TREE: &[(&str, &str)] = &[
        (
            "{z1}/{z2}.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><TargetFramework>net8.0</TargetFramework>\
             <{z5}>x</{z5}></PropertyGroup>\n<ItemGroup>\
             <PackageReference Include=\"{z0}.Billing\" />\
             <PackageReference Include=\"Newtonsoft.Json\" Version=\"13.0.3\" />\
             <PackageReference Include=\"{z0}.Extras\" Version=\"[1.0,2.0)\" /></ItemGroup>\n\
             <ItemGroup><ProjectReference Include=\"{z3}/{z3}.csproj\" /></ItemGroup></Project>\n",
        ),
        (
            "{z1}/{z3}/{z3}.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup>\
             <TargetFramework>netstandard2.0</TargetFramework></PropertyGroup></Project>\n",
        ),
        (
            "{z1}/{z2}.sln",
            "Microsoft Visual Studio Solution File, Format Version 12.00\r\n\
             Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"{z2}\", \"{z2}.csproj\", \"{1}\"\r\n\
             EndProject\r\n\
             Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"{z3}\", \"{z3}\\{z3}.csproj\", \"{2}\"\r\n\
             EndProject\r\n",
        ),
        (
            "{z1}/Directory.Packages.props",
            "<Project><ItemGroup><PackageVersion Include=\"{z0}.Billing\" Version=\"1.0.0\" />\
             </ItemGroup></Project>\n",
        ),
        (
            "{z1}/packages.config",
            "<packages><package id=\"{z0}.Legacy\" version=\"1.0.0\" /></packages>\n",
        ),
        (
            "{z1}/nuget.config",
            "<configuration><packageSources>\
             <add key=\"{z6}\" value=\"https://{z6}.corp.example/nuget/v3/index.json\" />\
             </packageSources><packageSourceCredentials><{z6}>\
             <add key=\"ClearTextPassword\" value=\"{z6}\" /></{z6}></packageSourceCredentials>\
             </configuration>\n",
        ),
        ("{z1}/lib/{z4}.dll", "MZ\u{90}\0not text\0"),
        (
            "{z17}/package.json",
            "{\"name\":\"@{z7}/{z8}\",\"workspaces\":[\"packages/*\"],\
             \"engines\":{\"node\":\">=18\"},\"dependencies\":{\"@{z7}/{z9}\":\"workspace:*\",\
             \"{z8}-lib\":\"^1.2.0\",\"react\":\"^18.2.0\"}}\n",
        ),
        (
            "{z17}/packages/{z9}/package.json",
            "{\"name\":\"@{z7}/{z9}\",\"version\":\"1.0.0\"}\n",
        ),
        (
            "{z17}/.npmrc",
            "@{z7}:registry=https://{z10}.corp.example/npm/\n\
             //{z10}.corp.example/npm/:_authToken={z11}\n",
        ),
        (
            "{z17}/yarn.lock",
            "# yarn lockfile v1\n\n\"@{z7}/{z9}@^1.0.0\":\n  version \"1.0.0\"\n\n\
             {z8}-lib@^1.2.0:\n  version \"1.2.0\"\n",
        ),
        (
            "{z18}/composer.json",
            "{\"name\":\"{z12}/{z13}\",\"require\":{\"php\":\">=7.4\",\"{z12}/shared\":\"^1.0\",\
             \"{z14}/{z15}\":\"^2.0\",\"monolog/monolog\":\"^3.0\"},\
             \"repositories\":[{\"type\":\"composer\",\"url\":\"https://{z16}.corp.example/\"},\
             {\"type\":\"vcs\",\"url\":\"git@{z16}.corp.example:x/y.git\"}]}\n",
        ),
        (
            "{z18}/composer.lock",
            "{\"packages\":[{\"name\":\"{z14}/{z15}\",\"version\":\"2.0.0\"}],\"packages-dev\":[]}\n",
        ),
    ];

    fn fill(template: &str) -> String {
        let mut out = template.to_string();
        for n in (0..LEAKS).rev() {
            out = out.replace(&format!("{{z{n}}}"), &leak(n));
        }
        out
    }

    fn build(parent: &Path) -> PathBuf {
        let root = parent.join("ecosystems-root");
        for (path, source) in TREE {
            let path = root.join(fill(path));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, fill(source)).unwrap();
        }
        root
    }

    #[test]
    fn internal_names_and_private_hosts_stay_out_of_hashed_and_aggregate() {
        let tmp = tempfile::tempdir().unwrap();
        let root = build(tmp.path());
        for privacy in ["hashed", "aggregate"] {
            let (bytes, report) = scan(&root, &["--privacy", privacy]);
            for n in 0..LEAKS {
                assert!(
                    !contains(&bytes, leak(n).as_bytes()),
                    "{privacy}: the report leaks {}",
                    leak(n)
                );
            }
            assert!(!contains(&bytes, b"ecoleak"), "{privacy}");
            let named: Vec<&str> = report["dependencies"]["dependencies"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|d| d["coordinate"]["name"].as_str())
                .collect();
            for public in ["Newtonsoft.Json", "react", "monolog/monolog"] {
                assert!(
                    named.contains(&public),
                    "{privacy}: {public} is public, got {named:?}"
                );
            }
            let summary = &report["dependencies"]["summary"];
            let indicators = &summary["private_dependency_indicators"];
            // The NuGet feed, the scoped npm registry, and the composer
            // repository and vcs source: four, counted in `aggregate` too.
            assert_eq!(indicators["custom_registries"], 4, "{privacy}");
            assert_eq!(indicators["committed_dlls"], 1, "{privacy}");
            assert_eq!(summary["lockfiles"]["yarn_classic"], 1, "{privacy}");
            assert_eq!(summary["lockfiles"]["composer"], 1, "{privacy}");
            assert!(
                indicators["not_public_dependencies"].as_u64().unwrap() >= 7,
                "{privacy}: {indicators}"
            );
        }
    }

    #[test]
    fn plain_shows_the_coordinates_but_never_a_host_or_a_token() {
        let tmp = tempfile::tempdir().unwrap();
        let root = build(tmp.path());
        let (bytes, _) = plain(&root);
        for n in [0, 7, 8, 9, 12, 14, 15] {
            assert!(
                contains(&bytes, leak(n).as_bytes()),
                "plain shows {}",
                leak(n)
            );
        }
        for n in [6, 10, 11, 16] {
            assert!(
                !contains(&bytes, leak(n).as_bytes()),
                "plain drops {}",
                leak(n)
            );
        }
    }
}
