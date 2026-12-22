//! Apple platforms: Xcode projects, `Info.plist` files and the `@main` of a
//! Swift application.

use std::collections::BTreeMap;

use super::Found;
use crate::extract::FileInput;
use crate::extractors::manifests::xml;
use crate::extractors::parse::syntax_tree;
use crate::report::{ApplicationEvidence as E, ApplicationKind as K, ApplicationVersion as V};

/// A value of an OpenStep property list, the format of `project.pbxproj`.
#[derive(Debug, PartialEq)]
enum Plist {
    Text(String),
    List(Vec<Plist>),
    Dict(BTreeMap<String, Plist>),
}

impl Plist {
    fn get(&self, key: &str) -> Option<&Plist> {
        match self {
            Self::Dict(entries) => entries.get(key),
            _ => None,
        }
    }

    fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The texts of a list, or a text on its own.
    fn texts(&self, key: &str) -> Vec<&str> {
        match self.get(key) {
            Some(Self::Text(text)) => vec![text],
            Some(Self::List(items)) => items
                .iter()
                .filter_map(|item| match item {
                    Self::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

/// A project file nests six levels or so.
const MAX_DEPTH: usize = 32;

impl Reader<'_> {
    fn skip_blank(&mut self) {
        while let Some(&byte) = self.bytes.get(self.at) {
            let rest = &self.bytes[self.at..];
            let end = if byte.is_ascii_whitespace() {
                1
            } else if rest.starts_with(b"//") {
                rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len())
            } else if rest.starts_with(b"/*") {
                rest.windows(2)
                    .position(|w| w == b"*/")
                    .map_or(rest.len(), |n| n + 2)
            } else {
                return;
            };
            self.at += end;
        }
    }

    fn take(&mut self, byte: u8) -> Option<()> {
        self.skip_blank();
        (self.bytes.get(self.at) == Some(&byte)).then(|| self.at += 1)
    }

    fn string(&mut self) -> Option<String> {
        self.skip_blank();
        let mut out = Vec::new();
        if self.bytes.get(self.at) == Some(&b'"') {
            self.at += 1;
            loop {
                let byte = *self.bytes.get(self.at)?;
                self.at += 1;
                match byte {
                    b'"' => break,
                    b'\\' => {
                        out.push(*self.bytes.get(self.at)?);
                        self.at += 1;
                    }
                    _ => out.push(byte),
                }
            }
        } else {
            while let Some(&byte) = self.bytes.get(self.at) {
                if byte.is_ascii_whitespace() || b"=;,(){}\"".contains(&byte) {
                    break;
                }
                out.push(byte);
                self.at += 1;
            }
            if out.is_empty() {
                return None;
            }
        }
        Some(String::from_utf8_lossy(&out).into_owned())
    }

    fn value(&mut self, depth: usize) -> Option<Plist> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip_blank();
        match self.bytes.get(self.at)? {
            b'{' => {
                self.at += 1;
                let mut entries = BTreeMap::new();
                while self.take(b'}').is_none() {
                    let key = self.string()?;
                    self.take(b'=')?;
                    entries.insert(key, self.value(depth + 1)?);
                    self.take(b';')?;
                }
                Some(Plist::Dict(entries))
            }
            b'(' => {
                self.at += 1;
                let mut items = Vec::new();
                while self.take(b')').is_none() {
                    items.push(self.value(depth + 1)?);
                    if self.take(b',').is_none() {
                        self.take(b')')?;
                        break;
                    }
                }
                Some(Plist::List(items))
            }
            _ => self.string().map(Plist::Text),
        }
    }
}

/// The build settings of a target or project, one per configuration.
fn settings<'a>(objects: &'a Plist, owner: &Plist) -> Vec<&'a Plist> {
    owner
        .text("buildConfigurationList")
        .and_then(|id| objects.get(id))
        .map(|list| list.texts("buildConfigurations"))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| objects.get(id)?.get("buildSettings"))
        .collect()
}

/// The platforms a target's settings name, the project's settings standing in
/// for what the target leaves out.
fn platforms(own: &[&Plist], shared: &[&Plist]) -> Vec<K> {
    let named = |settings: &[&Plist], key: &str| {
        let words: Vec<String> = settings
            .iter()
            .flat_map(|s| s.texts(key))
            .flat_map(str::split_whitespace)
            .map(String::from)
            .collect();
        let mut kinds = Vec::new();
        for (word, kind) in [("iphoneos", K::IosApp), ("macosx", K::MacosApp)] {
            if words.iter().any(|w| w.starts_with(word)) {
                kinds.push(kind);
            }
        }
        (!words.is_empty()).then_some((kinds, words.iter().any(|w| w == "auto")))
    };
    let first = |key: &str| named(own, key).or_else(|| named(shared, key));
    match first("SDKROOT") {
        Some((kinds, false)) => kinds,
        _ => first("SUPPORTED_PLATFORMS").map_or(Vec::new(), |(kinds, _)| kinds),
    }
}

/// `project.pbxproj`: each target whose product is an application or a
/// command line tool. Extensions, frameworks, tests, watch and TV applications
/// are not counted.
pub(super) fn xcode_project(text: &str, found: &mut Found) {
    let mut reader = Reader {
        bytes: text.as_bytes(),
        at: 0,
    };
    let Some(root) = reader.value(0) else {
        return;
    };
    let Some(objects @ Plist::Dict(entries)) = root.get("objects") else {
        return;
    };
    let shared: Vec<&Plist> = entries
        .values()
        .filter(|o| o.text("isa") == Some("PBXProject"))
        .flat_map(|project| settings(objects, project))
        .collect();
    for target in entries.values() {
        let product = target.text("productType").unwrap_or("");
        let own = settings(objects, target);
        match product {
            "com.apple.product-type.tool" => {
                found.shows(K::CommandLineTool, E::XcodeTool);
            }
            "com.apple.product-type.application" => {
                for kind in platforms(&own, &shared) {
                    found.shows(kind, E::XcodeApplication);
                    let (key, version) = if kind == K::IosApp {
                        ("IPHONEOS_DEPLOYMENT_TARGET", V::IosDeploymentTarget)
                    } else {
                        ("MACOSX_DEPLOYMENT_TARGET", V::MacosDeploymentTarget)
                    };
                    let stated: Vec<&str> = own.iter().filter_map(|s| s.text(key)).collect();
                    let stated = if stated.is_empty() {
                        shared.iter().filter_map(|s| s.text(key)).collect()
                    } else {
                        stated
                    };
                    for value in stated {
                        found.version(kind, version, value);
                    }
                }
            }
            _ => {}
        }
    }
}

/// An XML `Info.plist` whose package type is an application's. The usual keys
/// of an iOS or a macOS bundle tell which.
pub(super) fn info_plist(text: &str, found: &mut Found) {
    let Some(doc) = xml::parse(text) else {
        return;
    };
    let Some(dict) = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("dict"))
    else {
        return;
    };
    let mut entries = BTreeMap::new();
    let mut key = None;
    for node in dict.children().filter(|n| n.is_element()) {
        if node.has_tag_name("key") {
            key = node.text().map(str::trim);
        } else if let Some(key) = key.take() {
            entries.insert(key, node.text().map_or("", str::trim));
        }
    }
    if entries.get("CFBundlePackageType") != Some(&"APPL") {
        return;
    }
    let any = |keys: &[&str]| keys.iter().any(|key| entries.contains_key(key));
    let (kind, key, version) = if any(&[
        "LSRequiresIPhoneOS",
        "UIDeviceFamily",
        "MinimumOSVersion",
        "UILaunchStoryboardName",
        "UIApplicationSceneManifest",
    ]) {
        (K::IosApp, "MinimumOSVersion", V::IosDeploymentTarget)
    } else if any(&[
        "LSMinimumSystemVersion",
        "LSUIElement",
        "NSPrincipalClass",
        "NSHighResolutionCapable",
    ]) {
        (
            K::MacosApp,
            "LSMinimumSystemVersion",
            V::MacosDeploymentTarget,
        )
    } else {
        return;
    };
    found.shows(kind, E::InfoPlist);
    if let Some(value) = entries.get(key) {
        found.version(kind, version, value);
    }
}

/// The platforms a `Package.swift` with an executable names.
#[derive(Default)]
pub(super) struct SwiftPackage {
    pub ios: bool,
    pub macos: bool,
}

pub(super) fn swift_package(text: &str) -> Option<SwiftPackage> {
    let is_program = [".executableTarget(", ".executable(", ".iOSApplication("]
        .iter()
        .any(|call| text.contains(call));
    is_program.then(|| SwiftPackage {
        ios: text.contains(".iOS("),
        macos: text.contains(".macOS("),
    })
}

/// The entry point of a Swift file: a type marked `@main` (or with the older
/// `@NSApplicationMain` and `@UIApplicationMain`) that is a SwiftUI `App`, an
/// application delegate or an ArgumentParser command, or a `main.swift` that
/// starts `NSApplication`. True for a SwiftUI application whose platform the
/// file does not tell.
pub(super) fn swift_entry(file: &FileInput, text: &str, found: &mut Found) -> bool {
    let imports = |modules: &[&str]| {
        text.lines().any(|line| {
            line.trim()
                .strip_prefix("import ")
                .is_some_and(|module| modules.contains(&module.trim()))
        })
    };
    if file.has_name("main.swift") {
        if imports(&["AppKit", "Cocoa"]) && text.contains("NSApplication.shared") {
            found.shows(K::MacosApp, E::SwiftAppEntry);
        }
        return false;
    }
    let Some(tree) = syntax_tree(file, &tree_sitter_swift::LANGUAGE.into()) else {
        return false;
    };
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        let mut cursor = node.walk();
        if node.kind() != "class_declaration" {
            if node.kind() != "function_declaration" {
                stack.extend(node.children(&mut cursor));
            }
            continue;
        }
        let end = node
            .child_by_field_name("body")
            .map_or(node.end_byte(), |body| body.start_byte());
        let head = &text[node.start_byte()..end];
        let words: Vec<&str> = head
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '@')
            .collect();
        let has = |word: &str| words.contains(&word);
        if has("@NSApplicationMain") {
            found.shows(K::MacosApp, E::SwiftAppEntry);
        } else if has("@UIApplicationMain") {
            found.shows(K::IosApp, E::SwiftAppEntry);
        } else if !has("@main") {
            continue;
        } else if has("ParsableCommand") || has("AsyncParsableCommand") {
            found.shows(K::CommandLineTool, E::ArgumentParser);
        } else if has("NSApplicationDelegate") {
            found.shows(K::MacosApp, E::SwiftAppEntry);
        } else if has("UIApplicationDelegate") {
            found.shows(K::IosApp, E::SwiftAppEntry);
        } else if has("App") {
            if imports(&["AppKit", "Cocoa"])
                || text.contains("NSApplicationDelegateAdaptor")
                || text.contains("MenuBarExtra")
            {
                found.shows(K::MacosApp, E::SwiftAppEntry);
            } else if imports(&["UIKit"]) || text.contains("UIApplicationDelegateAdaptor") {
                found.shows(K::IosApp, E::SwiftAppEntry);
            } else {
                return true;
            }
        }
        return false;
    }
    false
}
