//! Where CI runs and how a release leaves the repository, as counts by closed
//! kind.

use schemars::JsonSchema;
use serde::Serialize;

/// Where a GitHub Actions job runs, from `runs-on`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CiRunner {
    /// A label that starts with `ubuntu-`, `windows-` or `macos-`.
    GithubHosted,
    /// The `self-hosted` label, alone or in a list: a machine someone in the
    /// project owns.
    SelfHosted,
    /// Another label, a runner group or an expression. It can be either.
    Other,
}

/// A way a built version reaches its users. Read from CI files, build scripts,
/// manifests and bundle settings. A channel that is configured is not proof
/// that a release happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseChannel {
    /// `gh release create` or `upload`, or an action that publishes a GitHub
    /// release.
    GithubRelease,
    /// Apple notarization: `notarytool`, `altool --notarize-app` or
    /// `stapler staple`.
    AppleNotarization,
    /// An update feed inside the product: Sparkle (`SUFeedURL`,
    /// `generate_appcast`), `electron-updater`, Squirrel, WinSparkle, the Tauri
    /// updater or `expo-updates`.
    AutoUpdate,
    /// An upload to an app store: the App Store, Google Play or the Microsoft
    /// Store.
    AppStore,
    /// A publish to a package registry: npm, PyPI, crates.io, NuGet, Maven.
    PackageRegistry,
    /// `docker push`, or a build action with `push: true`.
    ContainerRegistry,
}

/// Commands in shell, PowerShell and batch scripts, Makefiles and
/// `package.json` scripts. A comment line is not read. One per line that holds
/// a listed command.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ScriptFacts {
    /// Script files read: `.sh`, `.bash`, `.zsh`, `.ps1`, `.bat`, `.cmd`,
    /// `Makefile`, `*.mk` and `justfile`. `package.json` is not in this count.
    pub files: u64,
    /// Lines that sign an artifact or check its signature: `codesign`, `signtool`, `jarsigner`,
    /// `apksigner`, `osslsigncode`. They also count in
    /// `ops.signing.code_signing_steps`.
    pub signing_commands: u64,
    /// Lines that build an installable package: `aapt2 link`, `hdiutil create`,
    /// `create-dmg`, `pkgbuild`, `productbuild`, `makensis`, `iscc`,
    /// `electron-builder`, `pyinstaller`, `jpackage`, `tauri build`,
    /// `flutter build`, `xcodebuild archive`, `docker build` and similar.
    pub packaging_commands: u64,
    /// Lines that deploy: the commands of `ci_deploy_jobs`, and `apify push`,
    /// `gcloud run deploy`, `aws s3 sync`, `helm upgrade`, `netlify deploy`,
    /// `opennextjs-cloudflare deploy`, `ansible-playbook`, `adb install` and
    /// similar. Above zero with no `ci_deploy_jobs` means releases are run by
    /// hand.
    pub deploy_commands: u64,
}

impl ScriptFacts {
    /// Adds the counts of `other` into this one.
    pub fn add(&mut self, other: &ScriptFacts) {
        self.files += other.files;
        self.signing_commands += other.signing_commands;
        self.packaging_commands += other.packaging_commands;
        self.deploy_commands += other.deploy_commands;
    }
}
