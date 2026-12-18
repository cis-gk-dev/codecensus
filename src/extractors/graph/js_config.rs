//! Configuration that resolves JavaScript and TypeScript specifiers:
//! `tsconfig.json` and `jsconfig.json` (`baseUrl`, `paths`, `extends`) and
//! `package.json` (`name`, entry fields, `imports`). Read as data, never run.
//! `js.rs` documents the rules.

use serde_json::Value;

use super::{FileInput, FileKey, Index, Resolution, Target};
use crate::extract::PathOrder;

/// Extensions tried after a specifier, in order.
const EXTENSIONS: &[&str] = &[".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts"];

/// Configuration files read besides sources.
const CONFIG_NAMES: &[&str] = &[
    "tsconfig.json",
    "jsconfig.json",
    "package.json",
    "tsconfig.base.json",
    "tsconfig.app.json",
    "tsconfig.build.json",
    "tsconfig.paths.json",
    "tsconfig.common.json",
];

pub(super) fn is_config(file: &FileInput) -> bool {
    CONFIG_NAMES.iter().any(|name| file.has_name(name))
}

/// A path inside the scan that a specifier can name: the path as written, a
/// `.ts` file for a `.js` one, the path with an extension, then as a
/// directory. `None` when no file exists.
pub(super) fn probe(from: &FileInput, base: &str) -> Option<FileKey> {
    if let Some(key) = from.resolve_relative(base) {
        return Some(key);
    }
    for (js, ts) in [
        (".js", ".ts"),
        (".jsx", ".tsx"),
        (".mjs", ".mts"),
        (".cjs", ".cts"),
    ] {
        if let Some(stem) = base.strip_suffix(js) {
            if let Some(key) = from.resolve_relative(&format!("{stem}{ts}")) {
                return Some(key);
            }
            if js == ".js" {
                if let Some(key) = from.resolve_relative(&format!("{stem}.tsx")) {
                    return Some(key);
                }
            }
        }
    }
    let base = base.trim_end_matches('/');
    EXTENSIONS
        .iter()
        .find_map(|ext| from.resolve_relative(&format!("{base}{ext}")))
        .or_else(|| {
            EXTENSIONS
                .iter()
                .find_map(|ext| from.resolve_relative(&format!("{base}/index{ext}")))
        })
}

/// `@scope/name` or `name`, from a specifier that may carry a subpath.
fn package_of(specifier: &str) -> &str {
    let mut parts = specifier.splitn(3, '/');
    let first = parts.next().unwrap_or("");
    if first.starts_with('@') {
        let end = first.len() + parts.next().map_or(0, |second| second.len() + 1);
        &specifier[..end]
    } else {
        first
    }
}

/// What a `tsconfig.json` or `package.json` says about specifiers. Kept as a
/// partial of its own until the sources are resolved.
pub struct PathConfig {
    input: FileInput,
    key: FileKey,
    root: usize,
    order: PathOrder,
    is_package: bool,
    base_url: Option<String>,
    /// `compilerOptions.paths`, or a package's `imports`: pattern, targets.
    paths: Vec<Pattern>,
    extends: Vec<FileKey>,
    name: Option<String>,
    /// Where a workspace package's entry may be, relative to its directory.
    entries: Vec<String>,
}

/// JSON with comments and trailing commas, as `tsconfig.json` allows.
fn strip_jsonc(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}');
    let chars: Vec<char> = text.chars().collect();
    let mut plain = String::with_capacity(text.len());
    let (mut i, mut in_string) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            plain.push(c);
            if c == '\\' && i + 1 < chars.len() {
                plain.push(chars[i + 1]);
                i += 1;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            plain.push(c);
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 1;
            plain.push(' ');
        } else {
            plain.push(c);
        }
        i += 1;
    }
    // Trailing commas, now that no comment can sit between one and its bracket.
    let chars: Vec<char> = plain.chars().collect();
    let mut out = String::with_capacity(plain.len());
    let mut in_string = false;
    for (i, &c) in chars.iter().enumerate() {
        if in_string {
            out.push(c);
            let escaped = i > 0 && chars[i - 1] == '\\' && (i < 2 || chars[i - 2] != '\\');
            if c == '"' && !escaped {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == ',' {
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if !matches!(next, Some('}' | ']')) {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The string a package field names: the value, or the first string leaf of
/// a conditions object, preferring `default`, `import` and `require`.
fn leaf(value: &Value) -> Option<&str> {
    match value {
        Value::String(s) => Some(s),
        Value::Object(map) => ["default", "import", "require", "node"]
            .iter()
            .find_map(|key| map.get(*key).and_then(leaf))
            .or_else(|| map.values().find_map(leaf)),
        _ => None,
    }
}

impl PathConfig {
    pub(super) fn key(&self) -> FileKey {
        self.key
    }

    /// Reads a configuration file. Text that is not a JSON object is empty.
    pub(super) fn read(file: &FileInput, text: &str) -> Self {
        let mut config = Self {
            input: file.clone(),
            key: file.key(),
            root: file.root_index(),
            order: file.path_order(),
            is_package: file.has_name("package.json"),
            base_url: None,
            paths: Vec::new(),
            extends: Vec::new(),
            name: None,
            entries: Vec::new(),
        };
        let json: Option<Value> = serde_json::from_str(&strip_jsonc(text)).ok();
        let Some(object) = json.as_ref().and_then(Value::as_object) else {
            return config;
        };
        let string = |key: &str| object.get(key).and_then(Value::as_str).map(String::from);
        if config.is_package {
            config.name = string("name");
            for field in ["main", "module", "source"] {
                config.entries.extend(string(field));
            }
            if let Some(exports) = object.get("exports") {
                let dot = exports
                    .as_object()
                    .and_then(|m| m.get("."))
                    .unwrap_or(exports);
                config.entries.extend(leaf(dot).map(String::from));
            }
            config.entries.extend(string("types"));
            if let Some(imports) = object.get("imports").and_then(Value::as_object) {
                for (pattern, target) in imports {
                    if let Some(target) = leaf(target) {
                        config
                            .paths
                            .push((pattern.clone(), vec![target.to_string()]));
                    }
                }
            }
            return config;
        }
        let options = object.get("compilerOptions").and_then(Value::as_object);
        config.base_url = options
            .and_then(|o| o.get("baseUrl"))
            .and_then(Value::as_str)
            .map(String::from);
        if let Some(paths) = options
            .and_then(|o| o.get("paths"))
            .and_then(Value::as_object)
        {
            for (pattern, targets) in paths {
                let targets: Vec<String> = targets
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|t| t.as_str().map(String::from))
                    .collect();
                config.paths.push((pattern.clone(), targets));
            }
        }
        let extends: Vec<&str> = match object.get("extends") {
            Some(Value::String(s)) => vec![s.as_str()],
            Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        for reference in extends.into_iter().filter(|r| r.starts_with('.')) {
            let with_json = format!("{reference}.json");
            let key = file
                .resolve_relative(reference)
                .or_else(|| file.resolve_relative(&with_json));
            config.extends.extend(key);
        }
        config
    }

    /// The files this config's `package.json` entry names, first that exists.
    fn entry(&self, subpath: &str) -> Option<FileKey> {
        if subpath.is_empty() {
            self.entries
                .iter()
                .map(String::as_str)
                .chain(["index", "src/index"])
                .find_map(|entry| probe(&self.input, entry))
        } else {
            let sub = subpath.trim_start_matches('/');
            probe(&self.input, sub).or_else(|| probe(&self.input, &format!("src/{sub}")))
        }
    }
}

/// A path pattern and the targets it maps to.
type Pattern = (String, Vec<String>);

/// The base URL and paths a file's configs settle on, each with the config
/// that declared it (a path is relative to it).
struct Effective<'a> {
    base: Option<(&'a PathConfig, &'a str)>,
    paths: Option<(&'a PathConfig, &'a [Pattern])>,
}

fn settle<'a>(index: &Index<'a>, config: &'a PathConfig, depth: usize, out: &mut Effective<'a>) {
    if depth > 8 || (out.base.is_some() && out.paths.is_some()) {
        return;
    }
    if out.base.is_none() {
        out.base = config.base_url.as_deref().map(|url| (config, url));
    }
    if out.paths.is_none() && !config.paths.is_empty() {
        out.paths = Some((config, config.paths.as_slice()));
    }
    for parent in config.extends.iter().rev() {
        if let Some(parent) = index.config(*parent) {
            settle(index, parent, depth + 1, out);
        }
    }
}

/// The captured part of `specifier` when `pattern` matches it.
fn matches<'s>(pattern: &str, specifier: &'s str) -> Option<&'s str> {
    match pattern.split_once('*') {
        None => (pattern == specifier).then_some(""),
        Some((prefix, suffix)) => {
            let rest = specifier.strip_prefix(prefix)?;
            let middle = rest.strip_suffix(suffix)?;
            (specifier.len() >= prefix.len() + suffix.len()).then_some(middle)
        }
    }
}

/// The target of the longest pattern that matches, as the files it names.
/// `None` when no pattern matches.
fn through_patterns(
    owner: &PathConfig,
    patterns: &[Pattern],
    base: Option<(&PathConfig, &str)>,
    specifier: &str,
) -> Option<Option<FileKey>> {
    let (_, captured, targets) = patterns
        .iter()
        .filter_map(|(pattern, targets)| {
            matches(pattern, specifier).map(|captured| (pattern, captured, targets))
        })
        .max_by_key(|(pattern, _, _)| pattern.split('*').next().map_or(0, str::len))?;
    let found = targets.iter().find_map(|target| {
        let target = target.replacen('*', captured, 1);
        match base {
            Some((owner, url)) => probe(&owner.input, &format!("{url}/{target}")),
            None => probe(&owner.input, &target),
        }
    });
    Some(found)
}

pub(super) fn resolve_specifier(index: &Index<'_>, from: usize, specifier: &str) -> Resolution {
    if specifier.starts_with("node:") {
        return Resolution::External("node".to_string());
    }
    let internal = |key: Option<FileKey>| match key {
        None => Resolution::Unresolved,
        Some(key) => match index.file_of(key) {
            Some(file) => Resolution::Internal(Target::File(file)),
            None => Resolution::Skip,
        },
    };
    let configs: Vec<&PathConfig> = index
        .facts(from)
        .configs
        .iter()
        .filter_map(|key| index.config(*key))
        .collect();

    if specifier.starts_with('#') {
        let package = configs.iter().find(|c| c.is_package);
        return match package {
            Some(package) => match through_patterns(package, &package.paths, None, specifier) {
                Some(found) => internal(found),
                None => Resolution::Unresolved,
            },
            None => Resolution::Unresolved,
        };
    }

    let mut settled = Effective {
        base: None,
        paths: None,
    };
    for config in configs.iter().filter(|c| !c.is_package) {
        settle(index, config, 0, &mut settled);
        if settled.base.is_some() && settled.paths.is_some() {
            break;
        }
    }
    if let Some((owner, patterns)) = settled.paths {
        if let Some(found) = through_patterns(owner, patterns, settled.base, specifier) {
            return internal(found);
        }
    }
    if let Some((owner, url)) = settled.base {
        if let Some(key) = probe(&owner.input, &format!("{url}/{specifier}")) {
            return internal(Some(key));
        }
    }

    let package = package_of(specifier);
    if let Some(workspace) = index.package(from, package) {
        return internal(workspace.entry(&specifier[package.len()..]));
    }
    Resolution::External(package.to_string())
}

impl PathConfig {
    pub(super) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Where the config's file sorts, and its root, for choosing among
    /// workspace packages of one name.
    pub(super) fn rank(&self) -> (PathOrder, usize) {
        (self.order, self.root)
    }

    pub(super) fn root(&self) -> usize {
        self.root
    }
}
