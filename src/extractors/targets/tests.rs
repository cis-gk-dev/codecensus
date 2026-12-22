use std::collections::BTreeMap;

use super::{fold, TargetsExtractor, E, K, V};
use crate::extract::{Extractor, FileInput};
use crate::report::ApplicationTarget;

type Targets = BTreeMap<K, ApplicationTarget>;

/// Runs the extractor over a tree and folds what each wanted file shows.
fn run(files: &[(&str, &str)]) -> Targets {
    let tree: Vec<&str> = files.iter().map(|(path, _)| *path).collect();
    let partials = files
        .iter()
        .map(|(path, text)| FileInput::for_test_in(&tree, path, text))
        .filter(|file| TargetsExtractor.wants(file))
        .map(|file| TargetsExtractor.extract(&file).unwrap())
        .collect();
    let mut targets = Targets::new();
    fold(partials, &mut targets);
    assert_eq!(targets.len(), K::ALL.len(), "every kind is present");
    targets
}

/// The kinds and evidence found.
fn shown(files: &[(&str, &str)]) -> Vec<(K, E)> {
    run(files)
        .into_iter()
        .flat_map(|(kind, target)| target.evidence.into_keys().map(move |e| (kind, e)))
        .collect()
}

fn versions(targets: &Targets, kind: K, version: V) -> Vec<String> {
    targets[&kind]
        .versions
        .get(&version)
        .into_iter()
        .flatten()
        .map(|v| {
            serde_json::to_value(v)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect()
}

const MANIFEST: &str = r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android">
  <uses-sdk android:minSdkVersion="26" android:targetSdkVersion="33"/>
  <application android:label="Acme"/></manifest>"#;

#[test]
fn an_android_manifest_without_gradle_gives_its_sdk_levels() {
    let targets = run(&[("android/AndroidManifest.xml", MANIFEST)]);
    assert_eq!(targets[&K::AndroidApp].files, 1);
    assert_eq!(versions(&targets, K::AndroidApp, V::AndroidMinSdk), ["26"]);
    assert_eq!(
        versions(&targets, K::AndroidApp, V::AndroidTargetSdk),
        ["33"]
    );
}

#[test]
fn a_variant_overlay_a_library_and_a_bare_manifest_are_not_applications() {
    let targets = run(&[
        ("app/src/main/AndroidManifest.xml", MANIFEST),
        ("app/src/debug/AndroidManifest.xml", MANIFEST),
    ]);
    assert_eq!(targets[&K::AndroidApp].files, 1);
    let library = [
        ("lib/src/main/AndroidManifest.xml", MANIFEST),
        ("lib/build.gradle", "plugins { id 'com.android.library' }\n"),
    ];
    assert_eq!(shown(&library), []);
    assert_eq!(shown(&[("a/AndroidManifest.xml", "<manifest/>")]), []);
}

fn xcode(product: &str, own: &str, shared: &str) -> String {
    format!(
        "// !$*UTF8*$!\n{{\n objects = {{\n\
         A1 /* App */ = {{ isa = PBXNativeTarget; buildConfigurationList = L1 /* c */; \
         name = \"Acme App\"; productType = \"{product}\"; }};\n\
         P1 = {{ isa = PBXProject; buildConfigurationList = L2; targets = ( A1 /* App */, ); }};\n\
         L1 = {{ isa = XCConfigurationList; buildConfigurations = ( C1, ); }};\n\
         L2 = {{ isa = XCConfigurationList; buildConfigurations = ( C2 ); }};\n\
         C1 = {{ isa = XCBuildConfiguration; buildSettings = {{ {own} }}; }};\n\
         C2 = {{ isa = XCBuildConfiguration; buildSettings = {{ {shared} }}; }};\n\
         }};\n}}\n"
    )
}

#[test]
fn an_xcode_application_target_takes_its_platform_from_the_settings() {
    let app = "com.apple.product-type.application";
    let path = "Acme.xcodeproj/project.pbxproj";
    let ios = xcode(
        app,
        "",
        "SDKROOT = iphoneos; IPHONEOS_DEPLOYMENT_TARGET = 18.0;",
    );
    let targets = run(&[(path, &ios)]);
    assert_eq!(targets[&K::IosApp].files, 1);
    assert_eq!(targets[&K::MacosApp].files, 0);
    assert_eq!(
        versions(&targets, K::IosApp, V::IosDeploymentTarget),
        ["18.0"]
    );
    let both = xcode(
        app,
        "SDKROOT = auto; SUPPORTED_PLATFORMS = \"iphoneos iphonesimulator macosx\";",
        "SDKROOT = iphoneos;",
    );
    assert_eq!(
        shown(&[(path, &both)]),
        [
            (K::IosApp, E::XcodeApplication),
            (K::MacosApp, E::XcodeApplication)
        ]
    );
    let tests = xcode(
        "com.apple.product-type.bundle.unit-test",
        "",
        "SDKROOT = iphoneos;",
    );
    assert_eq!(shown(&[(path, &tests)]), []);
    assert_eq!(shown(&[(path, "{ objects = { A = { ")]), []);
}

fn plist(entries: &str) -> String {
    format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>{entries}</dict></plist>")
}

#[test]
fn an_info_plist_of_an_application_gives_its_platform() {
    let mac = plist(
        "<key>CFBundlePackageType</key><string>APPL</string>\
         <key>LSMinimumSystemVersion</key><string>14.0</string>",
    );
    let targets = run(&[("Info.plist", &mac)]);
    assert_eq!(targets[&K::MacosApp].files, 1);
    assert_eq!(
        versions(&targets, K::MacosApp, V::MacosDeploymentTarget),
        ["14.0"]
    );
    let framework = plist("<key>CFBundlePackageType</key><string>FMWK</string>");
    assert_eq!(shown(&[("Info.plist", &framework)]), []);
}

#[test]
fn a_swift_entry_point_is_placed_by_its_imports_or_its_package() {
    let app = "import SwiftUI\n@main\nstruct AcmeApp: App {\n  var body: some Scene { WindowGroup {} }\n}\n";
    let package = "let package = Package(name: \"a\", platforms: [.macOS(.v14)],\n\
                   targets: [.executableTarget(name: \"a\")])\n";
    assert_eq!(shown(&[("Sources/a/A.swift", app)]), []);
    assert_eq!(
        shown(&[("Sources/a/A.swift", app), ("Package.swift", package)]),
        [(K::MacosApp, E::SwiftAppEntry)]
    );
    let appkit = format!("import AppKit\n{app}");
    assert_eq!(
        shown(&[("Sources/a/A.swift", &appkit)]),
        [(K::MacosApp, E::SwiftAppEntry)]
    );
    let command =
        "import ArgumentParser\n@main struct Run: AsyncParsableCommand { func run() {} }\n";
    assert_eq!(
        shown(&[("Sources/a/A.swift", command)]),
        [(K::CommandLineTool, E::ArgumentParser)]
    );
    let comment = "import AppKit\n// @main\nstruct AcmeApp: App {}\n";
    assert_eq!(shown(&[("Sources/a/A.swift", comment)]), []);
}

#[test]
fn npm_packages_by_what_they_run() {
    let shows = |text: &str| shown(&[("package.json", text)]);
    assert_eq!(
        shows(r#"{"bin": "cli.js", "dependencies": {"fastify": "5"}}"#),
        [
            (K::CommandLineTool, E::DeclaredCommand),
            (K::WebService, E::ServiceFramework)
        ]
    );
    assert_eq!(
        shows(r#"{"dependencies": {"next": "15"}, "devDependencies": {"electron": "30"}}"#),
        [(K::DesktopApp, E::Electron), (K::WebApp, E::WebFramework)]
    );
    assert_eq!(
        shows(r#"{"devDependencies": {"express": "4"}, "peerDependencies": {"next": "15"}}"#),
        []
    );
}

#[test]
fn pages_need_a_bundler_or_the_scan_root() {
    let vite = r#"{"devDependencies": {"vite": "7"}}"#;
    assert_eq!(
        shown(&[("web/package.json", vite), ("web/index.html", "<p>")]),
        [(K::WebApp, E::BundledPage)]
    );
    assert_eq!(shown(&[("package.json", vite)]), []);
    assert_eq!(
        shown(&[("index.html", "<p>")]),
        [(K::WebApp, E::StaticPage)]
    );
    assert_eq!(shown(&[("reports/index.html", "<p>")]), []);
}

#[test]
fn extension_manifests_are_told_from_web_app_manifests() {
    let extension = r#"{"manifest_version": 3, "name": "a"}"#;
    assert_eq!(
        shown(&[("ext/manifest.json", extension)]),
        [(K::BrowserExtension, E::ExtensionManifest)]
    );
    assert_eq!(
        shown(&[(
            "public/manifest.json",
            r#"{"name": "a", "display": "standalone"}"#
        )]),
        []
    );
    assert_eq!(shown(&[("tests/data/manifest.json", extension)]), []);
}

#[test]
fn servers_by_construction_annotation_and_worker_config() {
    assert_eq!(
        shown(&[("a.py", "from fastapi import FastAPI\napp = FastAPI()\n")]),
        [(K::WebService, E::ServiceFramework)]
    );
    assert_eq!(
        shown(&[("a.py", "class FastAPI: pass\nFastAPI()\n# fastapi\n")]),
        []
    );
    assert_eq!(
        shown(&[("wrangler.jsonc", "{ // note\n \"main\": \"src/a.ts\", }")]),
        [(K::WebService, E::WorkerConfig)]
    );
    assert_eq!(
        shown(&[("A.java", "@SpringBootApplication\nclass A {}\n")]),
        [(K::WebService, E::SpringBootApplication)]
    );
    assert_eq!(
        shown(&[("A.java", "class A { /* @SpringBootApplication */ }\n")]),
        []
    );
}

#[test]
fn dotnet_projects_by_output() {
    let win = "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>WinExe</OutputType>\
               </PropertyGroup></Project>";
    assert_eq!(
        shown(&[("A.csproj", win)]),
        [(K::WindowsDesktop, E::WindowsExecutable)]
    );
    let library = "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><UseWPF>true</UseWPF>\
                   </PropertyGroup></Project>";
    assert_eq!(shown(&[("A.csproj", library)]), []);
    assert_eq!(
        shown(&[("A.csproj", "<Project Sdk=\"Microsoft.NET.Sdk.Web\"/>")]),
        [(K::WebService, E::DotnetWebProject)]
    );
}

#[test]
fn a_binary_crate_shows_what_it_depends_on_and_a_library_nothing() {
    let manifest = "[package]\nname = \"a\"\n[dependencies]\nclap = \"4\"\n";
    assert_eq!(
        shown(&[("Cargo.toml", manifest), ("src/main.rs", "fn main() {}")]),
        [(K::CommandLineTool, E::ArgumentParser)]
    );
    assert_eq!(shown(&[("Cargo.toml", manifest)]), []);
}
