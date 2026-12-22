//! Swift Package Manager: `Package.swift`, read as text and never run: no
//! `swift package`, no `swift build`, and the manifest's code is not
//! evaluated. The scanner looks only at the shapes manifests are written in.
//!
//! - `// swift-tools-version: 5.9` on the first lines is an engine constraint
//!   on Swift (`>=5.9`).
//! - `Package(name: "X", ...)` names the project.
//! - `platforms: [.iOS(.v15), .macOS(.v10_15), .visionOS("1.0")]` are engine
//!   constraints, one per platform (`>=15`, `>=10.15`).
//! - Every `.package(...)` call is a dependency in the `Compile` scope. Its
//!   requirement is read as `from: "1.2.3"` and `.upToNextMajor(from:)` (a
//!   caret range), `.upToNextMinor(from:)` (a tilde range), `exact:` and
//!   `.exact()` (that version) and `"1.0.0"..<"2.0.0"` (a range). A `branch:`
//!   or `revision:` pins no version.
//! - The name of a dependency is the repository, never the URL: for a GitHub
//!   URL the lower case `owner/repo` without `.git`, for any other host the
//!   lower case repository name alone. That is the key the catalog of public
//!   packages is looked up by, so a package is named in clear only when it is
//!   a row there; a fork, a private mirror and another host are not rows. The
//!   scheme, host, credentials and the rest of the path are dropped. A GitHub
//!   repository is a `vcs` repository, any other host is a `custom` one.
//! - `.package(path: "../Core")` is a `local` dependency named by its last
//!   directory. It is declared in the scan when a `Package.swift` of that name
//!   is in the scan.
//!
//! Dependencies that only a test target uses are not told apart from the
//! others. `Package.resolved` is counted, as a lockfile; see `lock.rs`.

use crate::extract::{Dialect, FileInput, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, Platform, RegistrySource, Scope};

use super::model::{Project, RawDep, RawEngine, RawRepo, LOCAL};

/// Most dependencies read from one file.
const MAX_ENTRIES: usize = 20_000;

/// `Package.swift`, or a version-specific `Package@swift-5.9.swift`.
pub(in crate::extractors) fn is_manifest(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    name == "package.swift" || (name.starts_with("package@swift-") && name.ends_with(".swift"))
}

/// The text with comments blanked, strings kept. Line breaks stay, so the
/// first line is still the first line.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut block = 0usize;
    let mut string = false;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if block > 0 {
            if c == '*' && next == Some('/') {
                block -= 1;
                i += 2;
            } else if c == '/' && next == Some('*') {
                block += 1;
                i += 2;
            } else {
                if c == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
        } else if string {
            out.push(c);
            if c == '\\' {
                if let Some(n) = next {
                    out.push(n);
                    i += 1;
                }
            } else if c == '"' || c == '\n' {
                string = false;
            }
            i += 1;
        } else if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            block = 1;
            i += 2;
        } else {
            string = c == '"';
            out.push(c);
            i += 1;
        }
    }
    out
}

/// The index of the bracket that closes the one at `open`, reading strings.
fn closing(code: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    let mut string = false;
    while i < code.len() {
        let c = code[i];
        if string {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' || c == b'\n' {
                string = false;
            }
        } else {
            match c {
                b'"' => string = true,
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// The arguments of a call, split at top-level commas.
fn arguments(inner: &str) -> Vec<&str> {
    let code = inner.as_bytes();
    let mut args = Vec::new();
    let (mut depth, mut start, mut string) = (0usize, 0, false);
    let mut i = 0;
    while i < code.len() {
        let c = code[i];
        if string {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' || c == b'\n' {
                string = false;
            }
        } else {
            match c {
                b'"' => string = true,
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                b',' if depth == 0 => {
                    args.push(inner[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    let last = inner[start..].trim();
    if !last.is_empty() {
        args.push(last);
    }
    args
}

/// The inner text of every call that starts with `opener` (`.package(`),
/// outermost first.
fn calls<'a>(code: &'a str, opener: &str) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = code[from..].find(opener) {
        let open = from + at + opener.len() - 1;
        match closing(code.as_bytes(), open) {
            Some(close) => {
                found.push(&code[open + 1..close]);
                from = close + 1;
            }
            None => break,
        }
    }
    found
}

/// The label of an argument and its value: `from: "1.0.0"` is `from` and
/// `"1.0.0"`. An argument with no label has `None`.
fn labeled(arg: &str) -> (Option<&str>, &str) {
    let label_end = arg
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(arg.len());
    if label_end > 0 && arg[label_end..].starts_with(':') {
        (Some(&arg[..label_end]), arg[label_end + 1..].trim())
    } else {
        (None, arg)
    }
}

/// The first string literal in `text`, without its quotes.
fn string(text: &str) -> Option<&str> {
    let start = text.find('"')? + 1;
    let end = start + text[start..].find('"')?;
    Some(&text[start..end])
}

/// Every string literal in `text`.
fn strings(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(value) = string(rest) {
        found.push(value);
        let start = rest.find('"').unwrap_or(0) + 1;
        rest = &rest[start + value.len() + 1..];
    }
    found
}

/// A SwiftPM requirement as the constraint grammar reads it, or `None` when it
/// pins no version.
fn requirement(args: &[&str]) -> Option<String> {
    for arg in args {
        let (label, value) = labeled(arg);
        match label {
            Some("from") => return string(value).map(|v| format!("^{v}")),
            Some("exact") => return string(value).map(str::to_string),
            Some("branch" | "revision") => return None,
            Some(_) => continue,
            None => {}
        }
        if let Some(inner) = value.strip_prefix(".upToNextMajor(") {
            return string(inner).map(|v| format!("^{v}"));
        }
        if let Some(inner) = value.strip_prefix(".upToNextMinor(") {
            return string(inner).map(|v| format!("~{v}"));
        }
        if let Some(inner) = value.strip_prefix(".exact(") {
            return string(inner).map(str::to_string);
        }
        let versions = strings(value);
        if let [low, high] = versions[..] {
            let upper = if value.contains("..<") { "<" } else { "<=" };
            return Some(format!(">={low} {upper}{high}"));
        }
    }
    None
}

/// The repository a URL names, as the catalog keys it. A GitHub URL is
/// `owner/repo`; any other host gives the repository name alone. The scheme,
/// the host, credentials and every other path segment are dropped.
fn repository(url: &str) -> Option<(String, bool)> {
    let url = url.trim();
    // `https://user:pw@host:443/owner/repo.git` or `git@host:owner/repo.git`.
    let (authority, path) = match url.split_once("://") {
        Some((_, rest)) => rest.split_once('/').unwrap_or((rest, "")),
        None => url.split_once(':')?,
    };
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("").to_ascii_lowercase();
    let segments: Vec<&str> = path
        .trim_end_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let repo = segments
        .last()?
        .trim_end_matches(".git")
        .to_ascii_lowercase();
    if repo.is_empty() {
        return None;
    }
    let github = host == "github.com" || host == "www.github.com";
    match (github, segments.len()) {
        (true, n) if n >= 2 => {
            let owner = segments[n - 2].to_ascii_lowercase();
            Some((format!("{owner}/{repo}"), true))
        }
        _ => Some((repo, github)),
    }
}

/// The last directory of a path.
fn last_component(path: &str) -> Option<String> {
    let name = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty() && *n != "." && *n != "..")?;
    Some(name.to_ascii_lowercase())
}

/// The dependencies of every `.package(...)` call, with the repositories their
/// sources name.
fn dependencies(code: &str) -> (Vec<RawDep>, Vec<RawRepo>) {
    let mut deps = Vec::new();
    let mut repos = Vec::new();
    for call in calls(code, ".package(").into_iter().take(MAX_ENTRIES) {
        let args = arguments(call);
        let value = |wanted: &str| {
            args.iter()
                .map(|a| labeled(a))
                .find(|(l, _)| *l == Some(wanted))
                .and_then(|(_, v)| string(v))
        };
        let repo = |kind| RawRepo {
            kind,
            source: RegistrySource::Project,
        };
        let (name, version, repo) = if let Some(path) = value("path") {
            let Some(name) = last_component(path) else {
                continue;
            };
            (name, Some(LOCAL.to_string()), repo(RegistryKind::Local))
        } else if let Some((name, github)) = value("url").and_then(repository) {
            let kind = if github {
                RegistryKind::Vcs
            } else {
                RegistryKind::Custom
            };
            (name, requirement(&args), repo(kind))
        } else {
            continue;
        };
        deps.push(RawDep {
            features: 0,
            system: PackageSystem::SwiftPm,
            role: DependencyRole::Dependency,
            scope: Scope::Compile,
            group: None,
            name,
            version,
        });
        repos.push(repo);
    }
    (deps, repos)
}

/// `5.9` of `// swift-tools-version: 5.9` or `// swift-tools-version:5.9.1`, on
/// one of the first lines.
fn tools_version(text: &str) -> Option<String> {
    text.lines().take(5).find_map(|line| {
        let rest = line
            .trim()
            .strip_prefix("//")?
            .trim()
            .strip_prefix("swift-tools-version")?
            .trim_start()
            .strip_prefix(':')?;
        let version: String = rest
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        (!version.is_empty()).then_some(version)
    })
}

/// The version a platform requirement writes: `.v15` is `15`, `.v10_15` is
/// `10.15` and `"15.0"` is `15.0`.
fn platform_version(arg: &str) -> Option<String> {
    if let Some(quoted) = string(arg) {
        return Some(quoted.to_string());
    }
    let digits = arg.trim().strip_prefix(".v")?;
    let digits: String = digits
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '_')
        .collect();
    (!digits.is_empty()).then(|| digits.replace('_', "."))
}

fn platforms(code: &str) -> Vec<RawEngine> {
    let Some(at) = code.find("platforms:") else {
        return Vec::new();
    };
    let Some(open) = code[at..].find('[').map(|o| at + o) else {
        return Vec::new();
    };
    let Some(close) = closing(code.as_bytes(), open) else {
        return Vec::new();
    };
    let mut engines = Vec::new();
    for entry in arguments(&code[open + 1..close]) {
        let Some((head, inner)) = entry
            .trim()
            .strip_prefix('.')
            .and_then(|e| e.split_once('('))
        else {
            continue;
        };
        let platform = match head {
            "iOS" | "macCatalyst" => Platform::Ios,
            "macOS" => Platform::Macos,
            "tvOS" => Platform::Tvos,
            "watchOS" => Platform::Watchos,
            "visionOS" => Platform::Visionos,
            _ => continue,
        };
        let inner = inner.trim_end_matches(')');
        if let Some(version) = platform_version(inner) {
            engines.push(RawEngine {
                platform,
                dialect: Dialect::Npm,
                value: format!(">={version}"),
            });
        }
    }
    engines
}

/// The package name: the first `name:` of `Package(`.
fn package_name(code: &str) -> Option<String> {
    let at = code.find("Package(")? + "Package(".len() - 1;
    let close = closing(code.as_bytes(), at)?;
    let args = arguments(&code[at + 1..close]);
    args.iter()
        .map(|a| labeled(a))
        .find(|(l, _)| *l == Some("name"))
        .and_then(|(_, v)| string(v))
        .map(str::to_string)
}

/// A `Package.swift`, or `None` when it names no package.
pub(super) fn manifest(file: &FileInput, text: &str) -> Option<Project> {
    let code = strip_comments(text);
    let name = package_name(&code)?;
    let mut project = Project::new(BuildSystem::SwiftPm);
    project.artifact = Some(name);
    if let Some(version) = tools_version(text) {
        project.engines.push(RawEngine {
            platform: Platform::Swift,
            dialect: Dialect::Npm,
            value: format!(">={version}"),
        });
    }
    project.engines.extend(platforms(&code));
    (project.deps, project.repos) = dependencies(&code);
    project
        .locks
        .extend(file.resolve_relative("Package.resolved"));
    Some(project)
}

/// The lower case repository name of every dependency, for the readers that
/// recognize a well-known package by it (`vapor`, `alamofire`). Never the URL.
pub(in crate::extractors) fn dependency_names(text: &str) -> Vec<String> {
    let code = strip_comments(text);
    dependencies(&code)
        .0
        .into_iter()
        .map(|dep| dep.name.rsplit('/').next().unwrap_or("").to_string())
        .filter(|name| !name.is_empty())
        .collect()
}
