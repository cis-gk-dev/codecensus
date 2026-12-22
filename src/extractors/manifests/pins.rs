//! Versions of runtimes and tools that are pinned outside a manifest: the files
//! version managers and wrappers read, Xcode projects, and the setup steps of
//! GitHub Actions workflows. Read as data: nothing is run or resolved.
//!
//! Only a plain version is kept. An alias (`lts/*`, `latest`), a range
//! (`>=20`) or an expression that does not lead to a version is left out.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use serde_json::Value;

use super::model::RawPin;
use crate::extract::{FileInput, Version};
use crate::extractors::yaml;
use crate::report::{Platform, RuntimeKind};

/// Files whose first line that is not a comment is the version.
const PLAIN_FILES: &[(&str, Platform)] = &[
    (".nvmrc", Platform::Node),
    (".node-version", Platform::Node),
    (".python-version", Platform::Python),
    (".ruby-version", Platform::Ruby),
    (".java-version", Platform::Java),
    (".go-version", Platform::Go),
    (".flutter-version", Platform::Flutter),
    (".xcode-version", Platform::Xcode),
];

/// Tool names of asdf (`.tool-versions`), mise and Volta.
const TOOLS: &[(&str, Platform)] = &[
    ("node", Platform::Node),
    ("nodejs", Platform::Node),
    ("python", Platform::Python),
    ("ruby", Platform::Ruby),
    ("java", Platform::Java),
    ("go", Platform::Go),
    ("golang", Platform::Go),
    ("dotnet", Platform::Dotnet),
    ("dotnet-core", Platform::Dotnet),
    ("php", Platform::Php),
    ("rust", Platform::Rust),
    ("dart", Platform::Dart),
    ("flutter", Platform::Flutter),
    ("kotlin", Platform::Kotlin),
    ("swift", Platform::Swift),
    ("gradle", Platform::Gradle),
    ("maven", Platform::MavenTool),
    ("npm", Platform::Npm),
    ("pnpm", Platform::Pnpm),
    ("yarn", Platform::Yarn),
    ("bun", Platform::Bun),
    ("deno", Platform::Deno),
];

/// Inputs of setup actions that name what they set up.
const CI_INPUTS: &[(&str, Platform)] = &[
    ("node-version", Platform::Node),
    ("python-version", Platform::Python),
    ("ruby-version", Platform::Ruby),
    ("java-version", Platform::Java),
    ("go-version", Platform::Go),
    ("dotnet-version", Platform::Dotnet),
    ("php-version", Platform::Php),
    ("flutter-version", Platform::Flutter),
    ("xcode-version", Platform::Xcode),
    ("gradle-version", Platform::Gradle),
    ("maven-version", Platform::MavenTool),
    ("bun-version", Platform::Bun),
    ("deno-version", Platform::Deno),
];

/// Build settings of an Xcode project.
const XCODE_SETTINGS: &[(&str, Platform, RuntimeKind)] = &[
    (
        "IPHONEOS_DEPLOYMENT_TARGET",
        Platform::Ios,
        RuntimeKind::ConstraintMin,
    ),
    (
        "MACOSX_DEPLOYMENT_TARGET",
        Platform::Macos,
        RuntimeKind::ConstraintMin,
    ),
    (
        "TVOS_DEPLOYMENT_TARGET",
        Platform::Tvos,
        RuntimeKind::ConstraintMin,
    ),
    (
        "WATCHOS_DEPLOYMENT_TARGET",
        Platform::Watchos,
        RuntimeKind::ConstraintMin,
    ),
    (
        "XROS_DEPLOYMENT_TARGET",
        Platform::Visionos,
        RuntimeKind::ConstraintMin,
    ),
    ("SWIFT_VERSION", Platform::Swift, RuntimeKind::Source),
];

fn lookup(table: &[(&str, Platform)], name: &str) -> Option<Platform> {
    table
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, platform)| *platform)
}

fn is_workflow(file: &FileInput) -> bool {
    let yaml = file.has_extension("yml") || file.has_extension("yaml");
    yaml && file.in_dir(".github") && (file.in_dir("workflows") || file.in_dir("actions"))
}

pub(super) fn is_pin_file(file: &FileInput) -> bool {
    PLAIN_FILES.iter().any(|(name, _)| file.has_name(name))
        || [
            ".tool-versions",
            "mise.toml",
            ".mise.toml",
            ".fvmrc",
            "rust-toolchain",
            "rust-toolchain.toml",
            "global.json",
            "gradle-wrapper.properties",
            "maven-wrapper.properties",
            "project.pbxproj",
        ]
        .iter()
        .any(|name| file.has_name(name))
        || (file.has_name("fvm_config.json") && file.in_dir(".fvm"))
        || is_workflow(file)
}

/// A pinned version without what tools write around it: `v22.1.0`, `20.x`,
/// `3.22.0-stable`, `temurin-17.0.9+9`, `pnpm@10.6.3+sha512.abc`.
pub(super) fn version(text: &str) -> Option<String> {
    let text = text.trim().trim_matches(['"', '\'']).trim();
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let (before, number) = text.split_at(start);
    // `lts/v20` and `>=20` do not name one version.
    let vendor = before
        .strip_suffix('-')
        .is_some_and(|v| v.bytes().all(|b| b.is_ascii_lowercase()));
    if !(before.is_empty() || before == "v" || vendor) {
        return None;
    }
    let number = number.split('+').next().unwrap_or(number);
    let number = [".x", ".*", "-stable"]
        .iter()
        .fold(number, |n, suffix| n.trim_end_matches(suffix));
    Version::parse(number).map(|v| v.as_str().to_string())
}

fn pin(platform: Platform, kind: RuntimeKind, text: &str) -> Option<RawPin> {
    Some(RawPin {
        platform,
        kind,
        value: version(text)?,
    })
}

fn file_pin(platform: Platform, text: &str) -> Option<RawPin> {
    pin(platform, RuntimeKind::VersionFile, text)
}

/// `packageManager` (`pnpm@10.6.3+sha512...`), `devEngines.packageManager` and
/// `volta` of a `package.json`.
pub(super) fn of_package_json(object: &serde_json::Map<String, Value>) -> Vec<RawPin> {
    let mut out = Vec::new();
    let mut manager = |name: &str, text: &str| {
        let platform = lookup(TOOLS, name);
        out.extend(platform.and_then(|p| pin(p, RuntimeKind::PackageManager, text)));
    };
    if let Some((name, text)) = object
        .get("packageManager")
        .and_then(Value::as_str)
        .and_then(|text| text.split_once('@'))
    {
        manager(name, text);
    } else if let Some(tool) = object
        .get("devEngines")
        .and_then(|all| all.get("packageManager"))
    {
        let field = |key: &str| tool.get(key).and_then(Value::as_str).unwrap_or("");
        manager(field("name"), field("version"));
    }
    let volta = object.get("volta").and_then(Value::as_object);
    for (tool, text) in volta.into_iter().flatten() {
        out.extend(
            lookup(TOOLS, tool)
                .zip(text.as_str())
                .and_then(|(platform, text)| file_pin(platform, text)),
        );
    }
    out
}

pub(super) fn read(file: &FileInput, text: &str) -> Vec<RawPin> {
    let name = file.name_lowercase();
    let lines = || {
        text.lines()
            .map(|line| line.split('#').next().unwrap_or("").trim())
            .filter(|line| !line.is_empty())
    };
    let json = |path: &[&str]| -> Option<String> {
        let mut value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        for key in path {
            value = value.get_mut(*key)?.take();
        }
        value.as_str().map(str::to_string)
    };
    if let Some(platform) = lookup(PLAIN_FILES, &name) {
        return lines()
            .next()
            .and_then(|line| file_pin(platform, line))
            .into_iter()
            .collect();
    }
    match name.as_str() {
        ".tool-versions" => lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                file_pin(lookup(TOOLS, words.next()?)?, words.next()?)
            })
            .collect(),
        "mise.toml" | ".mise.toml" => mise(text),
        ".fvmrc" => json(&["flutter"])
            .and_then(|v| file_pin(Platform::Flutter, &v))
            .into_iter()
            .collect(),
        "fvm_config.json" => json(&["flutterSdkVersion"])
            .and_then(|v| file_pin(Platform::Flutter, &v))
            .into_iter()
            .collect(),
        "global.json" => json(&["sdk", "version"])
            .and_then(|v| file_pin(Platform::Dotnet, &v))
            .into_iter()
            .collect(),
        "rust-toolchain" | "rust-toolchain.toml" => {
            let table = text.parse::<toml::Table>().ok();
            let channel = table
                .as_ref()
                .and_then(|t| t.get("toolchain")?.get("channel")?.as_str())
                .or_else(|| lines().next());
            channel
                .and_then(|v| file_pin(Platform::Rust, v))
                .into_iter()
                .collect()
        }
        "gradle-wrapper.properties" => wrapper(text, "/gradle-", Platform::Gradle),
        "maven-wrapper.properties" => wrapper(text, "/apache-maven-", Platform::MavenTool),
        "project.pbxproj" => xcode(text),
        _ => workflow(text),
    }
}

/// `[tools]` of a `mise.toml`: a version, a list of them, or a table with one.
fn mise(text: &str) -> Vec<RawPin> {
    let Ok(root) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    let tools = root.get("tools").and_then(toml::Value::as_table);
    let mut out = Vec::new();
    for (tool, value) in tools.into_iter().flatten() {
        let Some(platform) = lookup(TOOLS, tool) else {
            continue;
        };
        let list = match value {
            toml::Value::Array(list) => list.as_slice(),
            one => std::slice::from_ref(one),
        };
        out.extend(list.iter().filter_map(|item| {
            let text = item.as_str().or_else(|| item.get("version")?.as_str())?;
            file_pin(platform, text)
        }));
    }
    out
}

/// The version in the file name of a wrapper's `distributionUrl`.
fn wrapper(text: &str, before: &str, platform: Platform) -> Vec<RawPin> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("distributionUrl"))
        .filter_map(|url| url.rsplit_once(before))
        .filter_map(|(_, file)| {
            let number = file
                .trim_end_matches(".zip")
                .trim_end_matches("-bin")
                .trim_end_matches("-all");
            file_pin(platform, number)
        })
        .take(1)
        .collect()
}

/// Every distinct value of each setting. An Xcode project repeats a setting
/// for every target and configuration.
fn xcode(text: &str) -> Vec<RawPin> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once(" = ") else {
            continue;
        };
        let Some((_, platform, kind)) = XCODE_SETTINGS.iter().find(|(name, ..)| *name == key)
        else {
            continue;
        };
        let value = value.trim_end_matches(';');
        if let Some(pin) = pin(*platform, *kind, value) {
            if seen.insert((*platform, pin.value.clone())) {
                out.push(pin);
            }
        }
    }
    out
}

/// `[18, 20.x]` or one value.
fn listed(value: &str) -> Vec<&str> {
    match value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        Some(items) => items.split(',').map(str::trim).collect(),
        None => vec![value],
    }
}

/// The version inputs of `with:` in every step, once per distinct version.
fn workflow(text: &str) -> Vec<RawPin> {
    let entries = yaml::entries(text);
    let defined = defined(&entries);
    // Steps repeat an expression, and each gives the same versions again.
    let mut resolved = HashSet::new();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for entry in &entries {
        if entry.parents.last().map(|parent| &**parent) != Some("with") {
            continue;
        }
        let Some(platform) = lookup(CI_INPUTS, &entry.key) else {
            continue;
        };
        let expression = entry
            .value
            .strip_prefix("${{")
            .and_then(|v| v.strip_suffix("}}"))
            .map(str::trim);
        let own = [entry.value.as_str()];
        let values = match expression.and_then(|e| e.split_once('.')) {
            Some((context, name)) => {
                let name = Name::new(context, entry, name);
                let known = defined.get(&name).map_or(&[][..], Vec::as_slice);
                if resolved.insert((platform, name)) {
                    known
                } else {
                    &[]
                }
            }
            None => &own,
        };
        for text in values.iter().flat_map(|value| listed(value)) {
            if let Some(pin) = pin(platform, RuntimeKind::CiSetup, text) {
                if seen.insert((platform, pin.value.clone())) {
                    out.push(pin);
                }
            }
        }
    }
    out
}

/// What an expression names: `env.X` of the file, or `matrix.X` of a job.
#[derive(PartialEq, Eq, Hash)]
struct Name<'a> {
    context: &'a str,
    job: Option<&'a [Rc<str>]>,
    name: &'a str,
}

impl<'a> Name<'a> {
    fn new(context: &'a str, entry: &'a yaml::Entry, name: &'a str) -> Self {
        Self {
            context,
            job: entry.parents.get(..2).filter(|_| context != "env"),
            name,
        }
    }
}

/// The values below every `matrix` and `env`, by what an expression calls
/// them. Built once: a search of the file for each step is quadratic in a
/// workflow of steps.
fn defined(entries: &[yaml::Entry]) -> HashMap<Name<'_>, Vec<&str>> {
    let mut out: HashMap<Name<'_>, Vec<&str>> = HashMap::new();
    for entry in entries {
        // `name: value`, or an item of the list below `name:`.
        let name = match entry.key.as_str() {
            "" => entry.parents.last().map_or("", |parent| parent),
            key => key,
        };
        for context in ["matrix", "env"] {
            if entry.parents.iter().any(|parent| **parent == *context) {
                out.entry(Name::new(context, entry, name))
                    .or_default()
                    .push(&entry.value);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{is_pin_file, read, version};
    use crate::extract::FileInput;
    use crate::report::Platform;

    fn pins(path: &str, text: &str) -> Vec<(Platform, String)> {
        let file = FileInput::for_test(path, text);
        assert!(is_pin_file(&file), "{path}");
        read(&file, text)
            .into_iter()
            .map(|pin| (pin.platform, pin.value))
            .collect()
    }

    #[test]
    fn a_pinned_version_loses_only_what_tools_write_around_it() {
        for (text, expected) in [
            ("v22.1.0", "22.1.0"),
            ("20.x", "20"),
            ("'3.12'", "3.12"),
            ("3.22.0-stable", "3.22.0"),
            ("temurin-17.0.9+9", "17.0.9"),
            ("10.6.3+sha512.abc", "10.6.3"),
        ] {
            assert_eq!(version(text).as_deref(), Some(expected), "{text}");
        }
        for text in [
            "lts/*",
            "lts/v20",
            "latest",
            "stable",
            ">=20",
            "^20",
            "",
            "20-acme",
            "graalvm-java17-22.3",
            "${{ matrix.node }}",
        ] {
            assert_eq!(version(text), None, "{text}");
        }
    }

    #[test]
    fn version_files_name_their_tool() {
        assert_eq!(
            pins(".nvmrc", "# ci\nv22.1\n"),
            [(Platform::Node, "22.1".into())]
        );
        assert_eq!(pins(".nvmrc", "lts/iron\n"), []);
        assert_eq!(
            pins(
                ".tool-versions",
                "nodejs 20.11.0\npython 3.12.1 3.11\nacme-tool 1.0\njava temurin-21.0.2+13\n"
            ),
            [
                (Platform::Node, "20.11.0".into()),
                (Platform::Python, "3.12.1".into()),
                (Platform::Java, "21.0.2".into()),
            ]
        );
        assert_eq!(
            pins(
                "mise.toml",
                "[tools]\nnode = [\"22\", \"20\"]\npython = { version = \"3.13\" }\nruby = \"latest\"\n[env]\ngo = \"1.2\"\n"
            ),
            [
                (Platform::Node, "22".into()),
                (Platform::Node, "20".into()),
                (Platform::Python, "3.13".into()),
            ]
        );
        assert_eq!(
            pins(".fvmrc", "{\"flutter\": \"3.24.1\"}"),
            [(Platform::Flutter, "3.24.1".into())]
        );
        assert_eq!(
            pins("global.json", "{\"sdk\":{\"version\":\"8.0.100\"}}"),
            [(Platform::Dotnet, "8.0.100".into())]
        );
        assert_eq!(
            pins("rust-toolchain.toml", "[toolchain]\nchannel = \"1.79.0\"\n"),
            [(Platform::Rust, "1.79.0".into())]
        );
        assert_eq!(
            pins(
                "gradle/wrapper/gradle-wrapper.properties",
                "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.14.3-all.zip\n"
            ),
            [(Platform::Gradle, "8.14.3".into())]
        );
    }

    #[test]
    fn an_xcode_project_gives_each_distinct_target_once() {
        let text = "\t\tIPHONEOS_DEPLOYMENT_TARGET = 18.0;\n\t\tIPHONEOS_DEPLOYMENT_TARGET = 18.0;\n\t\tSWIFT_VERSION = 5.0;\n\t\tPRODUCT_NAME = 9.9;\n";
        assert_eq!(
            pins("App.xcodeproj/project.pbxproj", text),
            [
                (Platform::Ios, "18.0".into()),
                (Platform::Swift, "5.0".into())
            ]
        );
    }

    #[test]
    fn a_workflow_gives_the_versions_its_setup_steps_install() {
        let text = "
env:
  PY: '3.12'
jobs:
  test:
    strategy:
      matrix:
        node: [20, 22.x]
        java:
          - 17
          - 21
        flutter: [ '3.24.0' ]
    steps:
      - uses: actions/setup-node@v4
        with:
          node-version: ${{ matrix.node }}
      - uses: actions/setup-java@v4
        with:
          java-version: ${{ matrix.java }}
      - uses: actions/setup-python@v5
        with:
          python-version: ${{ env.PY }}
      - uses: acme/deploy@v1
        with:
          version: 9.9
          node-version-file: .nvmrc
  lint:
    steps:
      - uses: actions/setup-node@v4
        with:
          node-version: 22
      - uses: actions/setup-go@v5
        with:
          go-version: ${{ matrix.node }}
      - run: echo node-version 1.0
";
        assert_eq!(
            pins(".github/workflows/ci.yml", text),
            [
                (Platform::Node, "20".into()),
                (Platform::Node, "22".into()),
                (Platform::Java, "17".into()),
                (Platform::Java, "21".into()),
                (Platform::Python, "3.12".into()),
            ]
        );
        assert!(!is_pin_file(&FileInput::for_test(
            "deploy/ci.yml",
            "a: 1\n"
        )));
    }
}
