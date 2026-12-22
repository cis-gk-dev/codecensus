//! Where CI jobs run, and the commands that sign, package, release and deploy
//! in CI files, build scripts, Makefiles and `package.json` scripts.
//!
//! A command counts when a line that is not a comment holds it as a whole
//! word. The line itself is dropped.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::extract::FileInput;
use crate::report::{CiRunner, ReleaseChannel as C, ScriptFacts};

use super::ops::holds;

const SCRIPT_EXTENSIONS: &[&str] = &["sh", "bash", "zsh", "ps1", "bat", "cmd", "mk"];

/// A shell, PowerShell or batch script, a Makefile or a justfile, by name or
/// by a shell `#!` line.
pub(super) fn is_script(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    SCRIPT_EXTENSIONS
        .iter()
        .any(|extension| file.has_extension(extension))
        || matches!(name.as_str(), "makefile" | "gnumakefile" | "justfile")
        || (!name.contains('.')
            && file.text().is_some_and(|text| {
                let first = text.lines().next().unwrap_or("");
                first.starts_with("#!") && first.ends_with("sh")
            }))
}

const SIGNING: &[&str] = &[
    "codesign",
    "signtool",
    "jarsigner",
    "apksigner",
    "osslsigncode",
];

const PACKAGING: &[&str] = &[
    "aapt2 link",
    "aapt2\" link",
    "hdiutil create",
    "create-dmg",
    "pkgbuild",
    "productbuild",
    "makensis",
    "iscc",
    "candle.exe",
    "wix build",
    "electron-builder",
    "electron-forge make",
    "pyinstaller",
    "jpackage",
    "tauri build",
    "flutter build",
    "eas build",
    "xcodebuild archive",
    "-exportarchive",
    "dpkg-deb",
    "rpmbuild",
    "docker build",
    "docker buildx build",
    "gradlew assemblerelease",
    "gradlew bundlerelease",
];

/// Deploy commands of a script beyond those of a CI job.
const SCRIPT_DEPLOY: &[&str] = &[
    "terraform apply",
    "kubectl apply",
    "helm upgrade",
    "helm install",
    "cdk deploy",
    "sam deploy",
    "serverless deploy",
    "firebase deploy",
    "wrangler deploy",
    "wrangler publish",
    "wrangler pages deploy",
    "opennextjs-cloudflare deploy",
    "flyctl deploy",
    "fly deploy",
    "vercel deploy",
    "vercel --prod",
    "netlify deploy",
    "railway up",
    "apify push",
    "gcloud run deploy",
    "gcloud app deploy",
    "gcloud functions deploy",
    "aws s3 sync",
    "aws lambda update-function-code",
    "aws ecs update-service",
    "aws cloudformation deploy",
    "az webapp deploy",
    "az webapp up",
    "ansible-playbook",
    "cap production deploy",
    "eb deploy",
    "git push heroku",
    "amplify publish",
    "eas submit",
    "fastlane pilot",
    "fastlane deliver",
    "fastlane supply",
    "fastlane release",
    "adb install",
];

/// Commands and actions that publish, by channel.
const RELEASE: &[(&str, C)] = &[
    ("gh release create", C::GithubRelease),
    ("gh release upload", C::GithubRelease),
    ("softprops/action-gh-release", C::GithubRelease),
    ("actions/create-release", C::GithubRelease),
    ("ncipollo/release-action", C::GithubRelease),
    ("goreleaser release", C::GithubRelease),
    ("goreleaser/goreleaser-action", C::GithubRelease),
    ("notarytool submit", C::AppleNotarization),
    ("notarytool", C::AppleNotarization),
    ("altool --notarize-app", C::AppleNotarization),
    ("stapler staple", C::AppleNotarization),
    ("generate_appcast", C::AutoUpdate),
    ("sign_update", C::AutoUpdate),
    ("altool --upload-app", C::AppStore),
    ("altool --upload-package", C::AppStore),
    ("eas submit", C::AppStore),
    ("fastlane pilot", C::AppStore),
    ("fastlane deliver", C::AppStore),
    ("fastlane supply", C::AppStore),
    ("upload_to_play_store", C::AppStore),
    ("upload_to_app_store", C::AppStore),
    ("upload_to_testflight", C::AppStore),
    ("upload-google-play", C::AppStore),
    ("upload-testflight-build", C::AppStore),
    ("upload-testflight", C::AppStore),
    ("npm publish", C::PackageRegistry),
    ("pnpm publish", C::PackageRegistry),
    ("yarn publish", C::PackageRegistry),
    ("twine upload", C::PackageRegistry),
    ("uv publish", C::PackageRegistry),
    ("poetry publish", C::PackageRegistry),
    ("pypa/gh-action-pypi-publish", C::PackageRegistry),
    ("cargo publish", C::PackageRegistry),
    ("dotnet nuget push", C::PackageRegistry),
    ("nuget push", C::PackageRegistry),
    ("mvn deploy", C::PackageRegistry),
    ("docker push", C::ContainerRegistry),
    ("podman push", C::ContainerRegistry),
    ("push: true", C::ContainerRegistry),
];

/// Packages and settings that make a product update itself.
const UPDATERS: &[&str] = &[
    "electron-updater",
    "update-electron-app",
    "expo-updates",
    "tauri-plugin-updater",
    "@tauri-apps/plugin-updater",
    "autoupdater.net",
    "velopack",
    "netsparkleupdater",
    "auto_updater",
];

#[derive(Default)]
pub(super) struct Found {
    pub runners: BTreeMap<CiRunner, u64>,
    pub disabled_jobs: u64,
    pub release_jobs: u64,
    pub channels: BTreeMap<C, u64>,
    pub scripts: ScriptFacts,
}

fn is_comment(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with('#')
        || line.starts_with("//")
        || line.starts_with("::")
        || line
            .get(..4)
            .is_some_and(|start| start.eq_ignore_ascii_case("rem "))
}

/// Lines that hold a command, without comments and echoed text.
fn commands(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| {
        let start = line.trim_start().trim_start_matches(['@', '-', ' ']);
        !is_comment(line) && !start.starts_with("echo ") && !start.starts_with("printf ")
    })
}

fn any(line: &str, commands: &[&str]) -> bool {
    commands.iter().any(|command| holds(line, command))
}

/// True for a signing command, or a check of a signature: not `--no-codesign`.
pub(super) fn signs(line: &str) -> bool {
    any(line, SIGNING)
}

fn channel(line: &str) -> Option<C> {
    RELEASE
        .iter()
        .find(|(command, _)| holds(line, command))
        .map(|(_, channel)| *channel)
}

pub(super) fn count_channels(text: &str, found: &mut Found) {
    for channel in commands(text).filter_map(channel) {
        *found.channels.entry(channel).or_default() += 1;
    }
}

fn count_commands(text: &str, scripts: &mut ScriptFacts) {
    for line in commands(text) {
        scripts.signing_commands += u64::from(signs(line));
        scripts.packaging_commands += u64::from(any(line, PACKAGING));
        scripts.deploy_commands += u64::from(any(line, SCRIPT_DEPLOY));
    }
}

/// Reads a build script. `text` is the whole file.
pub(super) fn script(text: &str, found: &mut Found) {
    found.scripts.files += 1;
    count_commands(text, &mut found.scripts);
    count_channels(text, found);
}

/// The scripts of a `package.json`, and an updater among its dependencies.
pub(super) fn package_json(text: &str, found: &mut Found) {
    let Ok(root) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return;
    };
    let scripts = root.get("scripts").and_then(Value::as_object);
    for command in scripts.into_iter().flat_map(|map| map.values()) {
        if let Some(command) = command.as_str() {
            count_commands(command, &mut found.scripts);
            count_channels(command, found);
        }
    }
    for section in ["dependencies", "devDependencies"] {
        let names = root.get(section).and_then(Value::as_object);
        for name in names.into_iter().flat_map(|map| map.keys()) {
            if UPDATERS.contains(&name.as_str()) {
                *found.channels.entry(C::AutoUpdate).or_default() += 1;
            }
        }
    }
}

/// An update feed key of an `Info.plist`, or an updater package of another
/// manifest.
pub(super) fn updater_settings(text: &str, found: &mut Found) {
    let count = text
        .lines()
        .filter(|line| {
            line.contains("<key>SUFeedURL</key>")
                || (!is_comment(line)
                    && UPDATERS
                        .iter()
                        .any(|name| holds(&line.to_ascii_lowercase(), name)))
        })
        .count() as u64;
    if count > 0 {
        *found.channels.entry(C::AutoUpdate).or_default() += count;
    }
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// The value of a key that sits directly under a job, with the lines nested
/// under it.
fn job_setting(block: &str, key: &str) -> Option<String> {
    let mut lines = block.lines().skip(1).peekable();
    let own = block
        .lines()
        .skip(1)
        .find(|line| !line.trim().is_empty() && !is_comment(line))
        .map(indent_of)?;
    while let Some(line) = lines.next() {
        let Some(value) = line
            .trim_start()
            .strip_prefix(key)
            .and_then(|rest| rest.strip_prefix(':'))
            .filter(|_| indent_of(line) == own)
        else {
            continue;
        };
        let mut value = value.split(" #").next().unwrap_or("").trim().to_string();
        while let Some(next) = lines.peek() {
            let nested = next.trim().is_empty()
                || indent_of(next) > own
                || (indent_of(next) == own && next.trim_start().starts_with("- "));
            if !nested {
                break;
            }
            value.push(' ');
            value.push_str(next.trim());
            lines.next();
        }
        return Some(value);
    }
    None
}

/// A job with a constant `if: false`.
pub(super) fn is_disabled(block: &str) -> bool {
    job_setting(block, "if").is_some_and(|value| {
        let value: String = value
            .trim_matches(['"', '\''])
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        value == "false" || value == "${{false}}"
    })
}

fn is_hosted(label: &str) -> bool {
    ["ubuntu-", "windows-", "macos-"]
        .iter()
        .any(|start| label.starts_with(start))
}

fn runner(block: &str) -> Option<CiRunner> {
    let value = job_setting(block, "runs-on")?.to_ascii_lowercase();
    if value.contains("self-hosted") {
        return Some(CiRunner::SelfHosted);
    }
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '[' | ']' | '"' | '\''))
            .filter(|label| !matches!(*label, "" | "-"))
            .map(str::to_string)
            .collect()
    };
    if value.contains("matrix.") {
        let matrix = block.to_ascii_lowercase();
        return Some(if matrix.contains("self-hosted") {
            CiRunner::SelfHosted
        } else if words(&matrix).iter().any(|label| is_hosted(label)) {
            CiRunner::GithubHosted
        } else {
            CiRunner::Other
        });
    }
    let labels = words(&value);
    Some(
        if !labels.is_empty() && labels.iter().all(|label| is_hosted(label)) {
            CiRunner::GithubHosted
        } else {
            CiRunner::Other
        },
    )
}

/// The jobs of one GitHub Actions file.
pub(super) fn github_jobs(blocks: &[String], found: &mut Found) {
    for block in blocks {
        found.disabled_jobs += u64::from(is_disabled(block));
        if let Some(runner) = runner(block) {
            *found.runners.entry(runner).or_default() += 1;
        }
    }
}

/// Counts the jobs that publish. Notarization alone does not.
pub(super) fn release_jobs(blocks: &[String], found: &mut Found) {
    found.release_jobs += blocks
        .iter()
        .filter(|block| {
            !is_disabled(block)
                && commands(block)
                    .filter_map(channel)
                    .any(|channel| !matches!(channel, C::AppleNotarization | C::AutoUpdate))
        })
        .count() as u64;
}

#[cfg(test)]
mod tests {
    use super::{github_jobs, is_disabled, package_json, release_jobs, script, Found};
    use crate::report::{CiRunner, ReleaseChannel as C};

    fn job(body: &str) -> String {
        format!("  build:\n{body}")
    }

    fn runner_of(body: &str) -> Vec<CiRunner> {
        let mut found = Found::default();
        github_jobs(&[job(body)], &mut found);
        found.runners.into_keys().collect()
    }

    #[test]
    fn runners_are_hosted_self_hosted_or_other() {
        for (body, expected) in [
            ("    runs-on: ubuntu-latest\n", CiRunner::GithubHosted),
            ("    runs-on: [ubuntu-latest]\n", CiRunner::GithubHosted),
            (
                "    runs-on: [self-hosted, macOS, arm64]\n",
                CiRunner::SelfHosted,
            ),
            (
                "    runs-on:\n      - self-hosted\n      - linux\n",
                CiRunner::SelfHosted,
            ),
            (
                "    runs-on: ${{ matrix.os }}\n    strategy:\n      matrix:\n        os: [ubuntu-latest, macos-14]\n",
                CiRunner::GithubHosted,
            ),
            ("    runs-on: acme-large\n", CiRunner::Other),
            ("    runs-on: ${{ inputs.runner }}\n", CiRunner::Other),
        ] {
            assert_eq!(runner_of(body), vec![expected], "{body}");
        }
        assert!(runner_of("    uses: ./.github/workflows/x.yml\n").is_empty());
    }

    #[test]
    fn only_a_constant_false_at_job_level_disables_a_job() {
        assert!(is_disabled(&job("    if: false\n    runs-on: x\n")));
        assert!(is_disabled(&job("    runs-on: x\n    if: ${{ false }}\n")));
        for body in [
            "    if: github.ref == 'refs/heads/main'\n",
            "    runs-on: x\n    steps:\n      - if: false\n        run: y\n",
        ] {
            assert!(!is_disabled(&job(body)), "{body}");
        }
    }

    #[test]
    fn a_disabled_job_and_a_test_job_do_not_release() {
        let mut found = Found::default();
        release_jobs(
            &[
                job("    steps:\n      - run: gh release create v1\n"),
                job("    if: false\n    steps:\n      - run: gh release create v1\n"),
                job("    steps:\n      - run: gh release view\n      # npm publish\n"),
            ],
            &mut found,
        );
        assert_eq!(found.release_jobs, 1);
    }

    #[test]
    fn scripts_count_signing_packaging_deploy_and_channels() {
        let mut found = Found::default();
        script(
            "#!/bin/sh\n# codesign everything\n\"$BT/aapt2\" link -o a.apk\n\"$BT/apksigner\" sign a.apk\n\
             flutter build ios --no-codesign\nxcrun notarytool submit a.zip\nwrangler deploy\necho 'docker push'\n",
            &mut found,
        );
        assert_eq!(found.scripts.files, 1);
        assert_eq!(found.scripts.signing_commands, 1);
        assert_eq!(found.scripts.packaging_commands, 2);
        assert_eq!(found.scripts.deploy_commands, 1);
        assert_eq!(found.channels, [(C::AppleNotarization, 1)].into());

        let mut found = Found::default();
        package_json(
            r#"{"scripts":{"deploy":"vite build && wrangler deploy","lint":"eslint ."},"dependencies":{"electron-updater":"6"}}"#,
            &mut found,
        );
        assert_eq!(found.scripts.files, 0);
        assert_eq!(found.scripts.deploy_commands, 1);
        assert_eq!(found.channels, [(C::AutoUpdate, 1)].into());
    }
}
