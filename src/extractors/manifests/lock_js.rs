//! The JavaScript lockfiles: npm, pnpm, Yarn and Bun.
//!
//! Each lists its packages and what every package depends on. Which packages a
//! project declares is in the file too, except for Yarn, whose entries are
//! matched against the `package.json` files by name and range ([`YarnGraph`]).
//! From those roots a walk tells which packages only development needs.

use std::collections::HashMap;

use serde_json::{Map, Value};

use super::lock::{dev_only, Contents, RawLocked};
use super::model::url_source;
use super::npm::split_name;
use crate::extract::{PackageSystem, RegistryKind};
use crate::report::{LockfileKind, OtherSource};

const MAX_DEPTH: usize = 16;

/// The sections of a project that ship with it. `dependencies` first: a name
/// in two sections resolves the same.
const SHIPPED: &[&str] = &["dependencies", "optionalDependencies", "peerDependencies"];
const DEVELOPMENT: &[&str] = &["devDependencies"];

fn package(full: &str, version: &str) -> RawLocked {
    let (namespace, name) = split_name(full);
    RawLocked {
        namespace,
        ..RawLocked::new(PackageSystem::Npm, name, version.to_string())
    }
}

/// Where a tarball or reference (`resolved`, `resolution`) points, when that is
/// not the public registry.
fn source_of(reference: &str) -> Option<OtherSource> {
    let local = ["file:", "link:", "portal:", "workspace:", "."];
    if local.iter().any(|prefix| reference.starts_with(prefix)) {
        return Some(OtherSource::Local);
    }
    match RegistryKind::from_url(reference) {
        RegistryKind::Npmjs => None,
        // Every npm registry serves a tarball below `/-/`, and GitHub
        // Packages below `/download/`.
        RegistryKind::GithubPackages => Some(OtherSource::OtherRegistry),
        _ if reference.starts_with("http") && reference.contains("/-/") => {
            Some(OtherSource::OtherRegistry)
        }
        _ => Some(url_source(reference)),
    }
}

/// A package with this source is not looked up in the catalog: its name does
/// not say what is fetched.
fn is_foreign(source: Option<OtherSource>) -> bool {
    matches!(
        source,
        Some(OtherSource::Git | OtherSource::Url | OtherSource::Local)
    )
}

fn names<'a>(entry: &'a Value, sections: &'a [&str]) -> impl Iterator<Item = &'a String> + 'a {
    sections
        .iter()
        .filter_map(|section| entry.get(*section).and_then(Value::as_object))
        .flat_map(Map::keys)
}

/// `package-lock.json`. The count is every entry but the root project.
pub(super) fn npm(text: &str) -> Contents {
    let root: Map<String, Value> =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let mut out = Vec::new();
    if let Some(Value::Object(packages)) = root.get("packages") {
        let mut at = HashMap::new();
        for (key, entry) in packages {
            let link = entry.get("link").and_then(Value::as_bool) == Some(true);
            if key.is_empty() || link {
                continue;
            }
            at.insert(key.as_str(), out.len());
            out.push(npm_entry(key, entry));
        }
        // A key without `node_modules/` is a project: the root, or a member.
        let mut stated = false;
        for (key, entry) in packages.iter().filter(|(k, _)| !is_installed(k)) {
            for name in names(entry, SHIPPED).chain(names(entry, DEVELOPMENT)) {
                stated = true;
                if let Some(found) = resolve_installed(key, name, |path| at.get(path).copied()) {
                    out[found].direct = Some(true);
                }
            }
        }
        // A lockfile that lists no dependency of its projects leaves it to the
        // manifests, for the packages a project can reach by name.
        if !stated {
            for (key, &index) in &at {
                if key.matches("node_modules/").count() == 1 {
                    out[index].direct = None;
                }
            }
        }
        let count = packages.len() - usize::from(packages.contains_key(""));
        return Some((count as u64, out));
    }
    if let Some(Value::Object(dependencies)) = root.get("dependencies") {
        npm_v1(dependencies, &mut out, 0);
    }
    Some((out.len() as u64, out))
}

fn is_installed(key: &str) -> bool {
    key.starts_with("node_modules/") || key.contains("/node_modules/")
}

/// The entry Node finds for `name` from a project directory: the nearest
/// `node_modules` on the way up.
fn resolve_installed(
    project: &str,
    name: &str,
    at: impl Fn(&str) -> Option<usize>,
) -> Option<usize> {
    let mut dir = project;
    while !dir.is_empty() {
        if let Some(found) = at(&format!("{dir}/node_modules/{name}")) {
            return Some(found);
        }
        dir = dir.rsplit_once('/').map_or("", |(parent, _)| parent);
    }
    at(&format!("node_modules/{name}"))
}

fn npm_entry(key: &str, entry: &Value) -> RawLocked {
    let field = |name: &str| entry.get(name).and_then(Value::as_str);
    // An alias is installed under its own name, and `name` has the real one.
    let folder = key.rsplit("node_modules/").next().unwrap_or(key);
    let installed = is_installed(key);
    let source = match field("resolved") {
        _ if !installed => Some(OtherSource::Local),
        Some(resolved) => source_of(resolved),
        None => None,
    };
    // Bundled packages, and every package under `omit-lockfile-registry-resolved`,
    // have no `resolved`. They are still registry packages when hashed or
    // bundled.
    let known = field("resolved").is_some()
        || field("integrity").is_some()
        || entry.get("inBundle").and_then(Value::as_bool) == Some(true);
    RawLocked {
        foreign: is_foreign(source) || !known,
        direct: Some(false),
        dev: installed.then(|| entry.get("dev").and_then(Value::as_bool) == Some(true)),
        source,
        ..package(
            field("name").unwrap_or(folder),
            field("version").unwrap_or(""),
        )
    }
}

/// Lockfile version 1: nested `dependencies`, no list of what the project
/// declares. Only a package at the top can be one of those.
fn npm_v1(dependencies: &Map<String, Value>, out: &mut Vec<RawLocked>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for (name, entry) in dependencies {
        let field = |name: &str| entry.get(name).and_then(Value::as_str);
        let version = field("version").unwrap_or("");
        let (name, version) = match version.strip_prefix("npm:").and_then(split_identity) {
            Some((real, version)) => (real, version),
            None => (name.as_str(), version),
        };
        let numbered = version.starts_with(|c: char| c.is_ascii_digit());
        let reference = if numbered {
            field("resolved")
        } else {
            Some(version)
        };
        let source = reference.and_then(source_of);
        out.push(RawLocked {
            foreign: is_foreign(source),
            direct: (depth > 0).then_some(false),
            dev: Some(entry.get("dev").and_then(Value::as_bool) == Some(true)),
            source,
            ..package(name, version)
        });
        if let Some(Value::Object(inner)) = entry.get("dependencies") {
            npm_v1(inner, out, depth + 1);
        }
    }
}

/// `name@rest`, where the name can start with `@`.
fn split_identity(text: &str) -> Option<(&str, &str)> {
    let at = text.get(1..)?.find('@')? + 1;
    Some((&text[..at], &text[at + 1..]))
}

/// The key of a mapping line and its value, both without quotes.
fn yaml_pair(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let quote = line.chars().next().filter(|c| matches!(c, '"' | '\''));
    let (key, rest) = match quote {
        Some(quote) => {
            let end = line[1..].find(quote)? + 1;
            (&line[1..end], line[end + 1..].strip_prefix(':')?)
        }
        None => match line.find(": ") {
            Some(at) => (&line[..at], &line[at + 1..]),
            None => (line.strip_suffix(':')?, ""),
        },
    };
    Some((key, rest.trim().trim_matches(['"', '\''])))
}

/// `pnpm-lock.yaml` and `pubspec.lock`: each key two spaces in, under the
/// top-level `packages:`.
pub(super) fn count_packages(text: &str) -> u64 {
    let mut in_packages = false;
    let mut count = 0;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            in_packages = line.trim_end() == "packages:";
        } else if in_packages
            && line.starts_with("  ")
            && !line.starts_with("   ")
            && line.trim_end().ends_with(':')
        {
            count += 1;
        }
    }
    count
}

/// How a `pnpm-lock.yaml` writes package keys.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PnpmKeys {
    /// `/name/1.2.3_peers`, before lockfile version 6.
    Slash,
    /// `/name@1.2.3(peers)` and `name@1.2.3(peers)`.
    At,
}

impl PnpmKeys {
    /// Name and version, without peers. The version can be a tarball, git or
    /// file reference. `None` for a key that is only a reference.
    fn split(self, key: &str) -> Option<(&str, &str)> {
        let key = key.split('(').next().unwrap_or(key);
        let key = key.strip_prefix('/').unwrap_or(key);
        match self {
            Self::At => split_identity(key),
            Self::Slash => {
                let (name, version) = key.rsplit_once('/')?;
                let version = version.split('_').next().unwrap_or(version);
                version
                    .starts_with(|c: char| c.is_ascii_digit())
                    .then_some((name, version))
            }
        }
    }

    /// One text per package for a key.
    fn node(self, key: &str) -> String {
        match self.split(key) {
            Some((name, version)) => format!("{name}@{version}"),
            None => key.trim_start_matches('/').to_string(),
        }
    }

    /// The same text for a dependency entry `name: version`. The version is a
    /// key of its own for an alias. A `link:` is another project of the
    /// workspace.
    fn target(self, name: &str, version: &str) -> Option<String> {
        let version = version.split('(').next().unwrap_or(version);
        if version.starts_with("link:") {
            return None;
        }
        let alias = split_identity(version).is_some_and(|(head, _)| !head.contains(':'));
        let number = version.starts_with(|c: char| c.is_ascii_digit());
        Some(match self {
            Self::Slash if number => {
                format!("{name}@{}", version.split('_').next().unwrap_or(version))
            }
            Self::Slash => self.node(version),
            Self::At if version.starts_with('/') || (alias && !number) => self.node(version),
            Self::At => format!("{name}@{version}"),
        })
    }
}

/// What the lines of a `pnpm-lock.yaml` say, by package text.
#[derive(Default)]
struct PnpmLines {
    order: Vec<String>,
    /// `(field, value)` lines of each package.
    fields: HashMap<String, Vec<(String, String)>>,
    /// `(package, dependency name, version)`.
    needs: Vec<(String, String, String)>,
    /// `(section, dependency name, version)` of every project.
    roots: Vec<(String, String, String)>,
}

fn pnpm_lines(text: &str, keys: PnpmKeys) -> PnpmLines {
    let mut out = PnpmLines::default();
    // The key of each open mapping, with its indent.
    let mut open: Vec<(usize, &str)> = Vec::new();
    for line in text.lines() {
        let content = line.trim_start();
        let indent = line.len() - content.len();
        if content.is_empty() || content.starts_with(['#', '-']) {
            continue;
        }
        let Some((key, value)) = yaml_pair(content) else {
            continue;
        };
        while open.last().is_some_and(|(at, _)| *at >= indent) {
            open.pop();
        }
        let path: Vec<&str> = open.iter().map(|(_, key)| *key).collect();
        let is_section = |name: &str| SHIPPED.contains(&name) || DEVELOPMENT.contains(&name);
        // A project's dependency is `name: version` before version 6, and a
        // mapping with `specifier` and `version` since.
        let root = match path.as_slice() {
            ["importers", _, section] | [section] if is_section(section) => {
                (!value.is_empty()).then_some((*section, key, value))
            }
            ["importers", _, section, name] | [section, name]
                if is_section(section) && key == "version" =>
            {
                Some((*section, *name, value))
            }
            _ => None,
        };
        if let Some((section, name, version)) = root {
            out.roots
                .push((section.to_string(), name.to_string(), version.to_string()));
        }
        match path.as_slice() {
            ["packages"] => {
                let node = keys.node(key);
                if !out.fields.contains_key(&node) {
                    out.order.push(node.clone());
                    out.fields.insert(node, Vec::new());
                }
            }
            ["packages", of] => {
                if let Some(fields) = out.fields.get_mut(&keys.node(of)) {
                    fields.push((key.to_string(), value.to_string()));
                }
            }
            ["packages" | "snapshots", of, "dependencies" | "optionalDependencies"] => {
                out.needs
                    .push((keys.node(of), key.to_string(), value.to_string()));
            }
            _ => {}
        }
        if value.is_empty() {
            open.push((indent, key));
        }
    }
    out
}

pub(super) fn pnpm(text: &str) -> (u64, Vec<RawLocked>) {
    let major = text
        .lines()
        .find_map(|line| line.strip_prefix("lockfileVersion:"))
        .and_then(|v| {
            v.trim()
                .trim_matches(['"', '\''])
                .split('.')
                .next()?
                .parse()
                .ok()
        })
        .unwrap_or(9);
    let keys = if major < 6 {
        PnpmKeys::Slash
    } else {
        PnpmKeys::At
    };
    let lines = pnpm_lines(text, keys);
    let index: HashMap<&str, usize> = lines
        .order
        .iter()
        .enumerate()
        .map(|(at, node)| (node.as_str(), at))
        .collect();
    let find = |name: &str, version: &str| {
        keys.target(name, version)
            .and_then(|node| index.get(node.as_str()).copied())
    };
    let mut edges = vec![Vec::new(); lines.order.len()];
    for (of, name, version) in &lines.needs {
        if let (Some(from), Some(to)) = (index.get(of.as_str()), find(name, version)) {
            edges[*from].push(to);
        }
    }
    let (mut prod, mut dev) = (Vec::new(), Vec::new());
    for (section, name, version) in &lines.roots {
        let roots = if DEVELOPMENT.contains(&section.as_str()) {
            &mut dev
        } else {
            &mut prod
        };
        roots.extend(find(name, version));
    }
    let walked = dev_only(&edges, &prod, &dev);
    let mut locked: Vec<RawLocked> = lines
        .order
        .iter()
        .zip(&walked)
        .map(|(node, walked)| {
            let field = |name: &str| {
                let fields = &lines.fields[node];
                fields
                    .iter()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value.as_str())
            };
            // The text is `name@version`, `name@reference` or a reference.
            let (name, version) = split_identity(node)
                .filter(|(name, _)| !name.contains(':'))
                .unwrap_or(("", node));
            let numbered = version.starts_with(|c: char| c.is_ascii_digit());
            let source = if numbered { None } else { source_of(version) };
            RawLocked {
                foreign: is_foreign(source),
                direct: None,
                dev: field("dev").map(|v| v == "true").or(*walked),
                source,
                ..package(
                    field("name").unwrap_or(name),
                    if numbered {
                        version
                    } else {
                        field("version").unwrap_or("")
                    },
                )
            }
        })
        .collect();
    if !(prod.is_empty() && dev.is_empty()) {
        for package in &mut locked {
            package.direct = Some(false);
        }
        for at in prod.into_iter().chain(dev) {
            locked[at].direct = Some(true);
        }
    }
    (count_packages(text), locked)
}

/// One entry of a Yarn 1 or Berry lockfile: header line, body lines.
struct YarnBlock<'a> {
    header: &'a str,
    body: &'a str,
}

fn yarn_blocks(text: &str) -> Vec<YarnBlock<'_>> {
    let mut blocks = Vec::new();
    let mut start: Option<(usize, &str)> = None;
    let mut offset = 0;
    for line in text.lines() {
        let header = !line.starts_with([' ', '\t', '#'])
            && line.trim_end().ends_with(':')
            && !line.starts_with("__metadata:");
        if header {
            if let Some((at, head)) = start.take() {
                blocks.push(YarnBlock {
                    header: head,
                    body: &text[at..offset],
                });
            }
            start = Some((offset, line));
        }
        offset += line.len() + 1;
    }
    if let Some((at, head)) = start {
        let end = offset.min(text.len());
        blocks.push(YarnBlock {
            header: head,
            body: &text[at..end],
        });
    }
    blocks
}

/// The entries of a `yarn.lock` and what they depend on. The file does not
/// say which packages a project declares, or which of them are for
/// development: `roots` finds the entries of a manifest's dependencies.
#[derive(Debug, Clone, Default)]
pub(super) struct YarnGraph {
    /// Entry by `(name, range)`, as every entry's header lists them.
    ranges: HashMap<(String, String), usize>,
    edges: Vec<Vec<usize>>,
}

impl YarnGraph {
    pub(super) fn find(&self, name: &str, range: &str) -> Option<usize> {
        self.ranges
            .get(&(name.to_string(), plain_range(range).to_string()))
            .copied()
    }

    pub(super) fn dev_only(&self, prod: &[usize], dev: &[usize]) -> Vec<Option<bool>> {
        dev_only(&self.edges, prod, dev)
    }
}

/// Yarn 2 writes `npm:^1.0.0` where a manifest writes `^1.0.0`.
fn plain_range(range: &str) -> &str {
    let range = range.trim();
    range.strip_prefix("npm:").unwrap_or(range)
}

pub(super) fn yarn(text: &str) -> (LockfileKind, Vec<RawLocked>, YarnGraph) {
    let berry = text.lines().any(|line| line.starts_with("__metadata:"));
    let mut graph = YarnGraph::default();
    let mut needs = Vec::new();
    let mut out = Vec::new();
    for block in yarn_blocks(text) {
        let header = block.header.trim().trim_end_matches(':');
        let asked: Vec<(&str, &str)> = header
            .split(',')
            .filter_map(|part| split_identity(part.trim().trim_matches('"')))
            .collect();
        let Some((asked_name, range)) = asked.first().copied() else {
            continue;
        };
        let at = out.len();
        for (name, range) in &asked {
            graph
                .ranges
                .insert(((*name).to_string(), plain_range(range).to_string()), at);
        }
        let mut version = "";
        let mut reference = "";
        let mut section = "";
        for line in block.body.lines().skip(1) {
            let indent = line.len() - line.trim_start().len();
            let line = line.trim();
            let pair = if berry {
                yaml_pair(line)
            } else {
                yarn_pair(line)
            };
            let (key, value) = pair.unwrap_or((line.trim_end_matches(':'), ""));
            if indent > 2 {
                if SHIPPED[..2].contains(&section) {
                    needs.push((at, key.to_string(), value.to_string()));
                }
                continue;
            }
            section = key;
            match key {
                "version" => version = value,
                "resolved" | "resolution" => reference = value,
                _ => {}
            }
        }
        // The name asked for can be an alias. Yarn 2 resolves it to
        // `real@npm:1.2.3`, Yarn 1 asks for `npm:real@^1.2.0`.
        let (name, source) = if berry {
            match split_identity(reference) {
                // Yarn 2 names the tarball of another registry in the target.
                Some((name, target)) if target.starts_with("npm:") => {
                    let other = target.contains("__archiveUrl=");
                    (name, other.then_some(OtherSource::OtherRegistry))
                }
                Some((name, target)) if target.starts_with("patch:") => (name, None),
                Some((name, target)) => (name, source_of(target)),
                None => (asked_name, None),
            }
        } else {
            let real = range.strip_prefix("npm:").and_then(split_identity);
            let source = (!reference.is_empty()).then(|| source_of(reference));
            (
                real.map_or(asked_name, |(name, _)| name),
                source.flatten().or_else(|| {
                    // A `file:` package has no `resolved`.
                    (source_of(range) == Some(OtherSource::Local)).then_some(OtherSource::Local)
                }),
            )
        };
        out.push(RawLocked {
            foreign: is_foreign(source),
            source,
            ..package(name, version)
        });
    }
    graph.edges = vec![Vec::new(); out.len()];
    for (from, name, range) in needs {
        if let Some(to) = graph.find(&name, &range) {
            graph.edges[from].push(to);
        }
    }
    let kind = if berry {
        LockfileKind::YarnBerry
    } else {
        LockfileKind::YarnClassic
    };
    (kind, out, graph)
}

/// `key "value"` of a Yarn 1 lockfile; either can be bare.
fn yarn_pair(line: &str) -> Option<(&str, &str)> {
    let (key, value) = match line.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?,
        None => line.split_once(' ')?,
    };
    Some((key, value.trim().trim_matches('"')))
}

/// `bun.lock` is JSONC: comments and trailing commas are allowed.
fn strip_jsonc(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut without_comments = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            without_comments.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            without_comments.push(b);
            i += 1;
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            without_comments.push(b' ');
        } else {
            without_comments.push(b);
            i += 1;
        }
    }
    let mut out = Vec::with_capacity(without_comments.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;
    while i < without_comments.len() {
        let b = without_comments[i];
        if in_string {
            out.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            out.push(b);
            i += 1;
            continue;
        }
        if b == b',' {
            let mut j = i + 1;
            while j < without_comments.len() && without_comments[j].is_ascii_whitespace() {
                j += 1;
            }
            if without_comments
                .get(j)
                .is_some_and(|&next| next == b'}' || next == b']')
            {
                i += 1;
                continue;
            }
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

fn parse_bun_json(text: &str) -> Option<Map<String, Value>> {
    let stripped = strip_jsonc(text.trim_start_matches('\u{feff}'));
    let Value::Object(root) = serde_json::from_str(&stripped).ok()? else {
        return None;
    };
    Some(root)
}

/// `name@version` or `@scope/name@version` from the first element of a Bun
/// package entry. An alias or a malformed identity is left out.
fn split_bun_package(identity: &str) -> Option<(String, String)> {
    let identity = identity.trim();
    let at = identity.rfind('@')?;
    if at == 0 {
        return None;
    }
    let name = &identity[..at];
    let version = &identity[at + 1..];
    if name.is_empty() || version.is_empty() {
        return None;
    }
    if name.starts_with('@') {
        let (scope, bare) = name.split_once('/')?;
        if scope.len() < 2 || bare.is_empty() || bare.contains('@') {
            return None;
        }
    } else if name.contains('@') {
        return None;
    }
    Some((name.to_string(), version.to_string()))
}

/// The package keys to try for a dependency of the package at `key`: nested
/// under it, then under each package around it, then at the top.
fn bun_paths<'a>(key: &'a str, name: &'a str) -> impl Iterator<Item = String> + 'a {
    let mut at = Some(key);
    std::iter::from_fn(move || {
        let current = at?;
        if current.is_empty() {
            at = None;
            return Some(name.to_string());
        }
        // `@scope/name` is one step.
        let parent = current.rsplit_once('/').map_or("", |(parent, _)| parent);
        let scope = parent.rsplit('/').next().unwrap_or("");
        at = Some(if scope.starts_with('@') {
            parent.rsplit_once('/').map_or("", |(above, _)| above)
        } else {
            parent
        });
        Some(format!("{current}/{name}"))
    })
}

/// `bun.lock`: `workspaces` lists the projects, and an entry of `packages` is
/// `[name@version, registry, {dependencies}, integrity]`.
pub(super) fn bun(text: &str) -> Contents {
    let root = parse_bun_json(text)?;
    let empty = Map::new();
    let table = |key: &str| root.get(key).and_then(Value::as_object).unwrap_or(&empty);
    let packages = table("packages");
    let mut index = HashMap::new();
    let mut out = Vec::new();
    let mut entries = Vec::new();
    for (key, entry) in packages {
        let Some(identity) = entry.get(0).and_then(Value::as_str) else {
            continue;
        };
        let Some((full, version)) = split_bun_package(identity) else {
            continue;
        };
        let registry = entry.get(1).and_then(Value::as_str).unwrap_or("");
        let numbered = version.starts_with(|c: char| c.is_ascii_digit());
        // An empty registry is the default one.
        let source = match (numbered, registry) {
            (false, _) => source_of(&version),
            (true, "") => None,
            (true, registry) => source_of(registry),
        };
        index.insert(key.as_str(), out.len());
        entries.push((key.as_str(), entry));
        out.push(RawLocked {
            foreign: is_foreign(source),
            source,
            ..package(&full, &version)
        });
    }
    let find = |from: &str, name: &str| {
        bun_paths(from, name).find_map(|path| index.get(path.as_str()).copied())
    };
    let edges: Vec<Vec<usize>> = entries
        .iter()
        .map(|(key, entry)| {
            let info = entry
                .as_array()
                .and_then(|fields| fields.iter().find(|field| field.is_object()));
            info.into_iter()
                .flat_map(|info| names(info, &SHIPPED[..2]))
                .filter_map(|name| find(key, name))
                .collect()
        })
        .collect();
    let (mut prod, mut dev) = (Vec::new(), Vec::new());
    for project in table("workspaces").values() {
        let from = project.get("name").and_then(Value::as_str).unwrap_or("");
        prod.extend(names(project, SHIPPED).filter_map(|name| find(from, name)));
        dev.extend(names(project, DEVELOPMENT).filter_map(|name| find(from, name)));
    }
    for (package, only_dev) in out.iter_mut().zip(dev_only(&edges, &prod, &dev)) {
        package.dev = only_dev;
        package.direct = root.contains_key("workspaces").then_some(false);
    }
    for at in prod.into_iter().chain(dev) {
        out[at].direct = Some(true);
    }
    Some((packages.len() as u64, out))
}
