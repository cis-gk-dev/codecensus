//! Report types for what a tree builds: applications, services and tools.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::Serialize;

use crate::engine::coords::Version;

/// What the tree has evidence of building, of one kind.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct ApplicationTarget {
    /// Count of files that show it. Zero means none was found. It is not a
    /// count of applications: one application can have several such files.
    pub files: u64,
    /// The evidence, by what the file shows, each with the count of times.
    pub evidence: BTreeMap<ApplicationEvidence, u64>,
    /// Platform versions the evidence states as a literal: Android API levels
    /// of a manifest's `uses-sdk` (a Gradle module's are in `runtimes`), and
    /// the deployment targets of an Xcode application target or an
    /// `Info.plist`.
    pub versions: BTreeMap<ApplicationVersion, BTreeSet<Version>>,
}

/// A kind of thing a tree builds. `web_app` is pages for a browser, `web_service`
/// is a process that answers requests; a framework that does both is a
/// `web_app`. `desktop_app` is a cross-platform shell (Electron, Tauri).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationKind {
    AndroidApp,
    IosApp,
    MacosApp,
    WindowsDesktop,
    DesktopApp,
    BrowserExtension,
    CommandLineTool,
    WebApp,
    WebService,
}

impl ApplicationKind {
    pub const ALL: [Self; 9] = [
        Self::AndroidApp,
        Self::IosApp,
        Self::MacosApp,
        Self::WindowsDesktop,
        Self::DesktopApp,
        Self::BrowserExtension,
        Self::CommandLineTool,
        Self::WebApp,
        Self::WebService,
    ];
}

/// What shows a kind of application. `src/extractors/targets/` has the rules.
///
/// `android_manifest`: an `AndroidManifest.xml` with an `application` element,
/// other than a build variant's overlay or a library module's.
/// `xcode_application` and `xcode_tool`: a target of that product type in a
/// `project.pbxproj`, counted by target. `info_plist`: `CFBundlePackageType` is
/// `APPL`. `swift_app_entry`: the `@main` of a SwiftUI, AppKit or UIKit
/// application. `windows_executable`: a project whose output is a windowed
/// program. `flutter_runner`: Flutter's Windows runner. `expo_config`: an
/// `app.json` with an `expo` key. `electron` and `tauri`: the dependency or the
/// config file. `extension_manifest`: a `manifest.json` with
/// `manifest_version`. `declared_command`: `bin` of a `package.json`, Python
/// entry point scripts, or a packed .NET tool. `argument_parser`: a binary crate
/// that depends on clap, or a Swift `ParsableCommand` `@main`. `web_framework`
/// and `service_framework`: a dependency that is not a development one, or for
/// Python a construction of the application object. `bundled_page`: an
/// `index.html` beside a `package.json` that uses Vite. `static_page`: an
/// `index.html` at the scan root without a `package.json`. `servlet_descriptor`:
/// a `web.xml`. `spring_boot_application`: the annotation. `dotnet_web_project`:
/// a project with the Web SDK or the web application type. `worker_config`: a
/// Wrangler config with `main`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationEvidence {
    AndroidManifest,
    XcodeApplication,
    XcodeTool,
    InfoPlist,
    SwiftAppEntry,
    WindowsExecutable,
    FlutterRunner,
    ExpoConfig,
    Electron,
    Tauri,
    ExtensionManifest,
    DeclaredCommand,
    ArgumentParser,
    WebFramework,
    ServiceFramework,
    BundledPage,
    StaticPage,
    ServletDescriptor,
    SpringBootApplication,
    DotnetWebProject,
    WorkerConfig,
}

/// Which platform version a number is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationVersion {
    AndroidMinSdk,
    AndroidTargetSdk,
    IosDeploymentTarget,
    MacosDeploymentTarget,
}
