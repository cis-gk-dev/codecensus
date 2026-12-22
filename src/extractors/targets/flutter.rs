//! The desktop folders of a Flutter project. `flutter create` writes a runner
//! for each desktop platform whether or not the product is ever built for it,
//! so such a folder shows an application only when something else does too: a
//! build command, a signing setting, or an edit of the runner.

use std::collections::BTreeSet;

use crate::extract::{FileInput, FileKey};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Platform {
    Macos,
    Windows,
}

const PLATFORMS: [(&str, Platform); 2] =
    [("macos", Platform::Macos), ("windows", Platform::Windows)];

/// A platform folder, as the project file above it and the platform.
type Folder = (FileKey, Platform);

/// What one file says about the desktop folders.
#[derive(Default)]
pub(super) struct Signs {
    folder: Option<Folder>,
    /// The file shows that its folder is worked on: edited or signed.
    used: bool,
    /// Platforms that a command of this file builds.
    builds: Vec<Platform>,
}

fn folder(file: &FileInput) -> Option<Folder> {
    let dirs = file.dir_names();
    PLATFORMS.iter().find_map(|(name, platform)| {
        let at = dirs.iter().position(|dir| dir == name)?;
        let up = "../".repeat(dirs.len() - at);
        let project = file.resolve_relative(&format!("{up}pubspec.yaml"))?;
        Some((project, *platform))
    })
}

fn is_command_file(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    [
        "yml", "yaml", "sh", "bash", "ps1", "bat", "cmd", "mk", "json", "toml", "dart",
    ]
    .iter()
    .any(|extension| file.has_extension(extension))
        || ["makefile", "justfile", "fastfile", "jenkinsfile"].contains(&name.as_str())
}

const RUNNER_FILES: &[&str] = &[
    "MainFlutterWindow.swift",
    "AppDelegate.swift",
    "main.cpp",
    "flutter_window.cpp",
];

pub(super) fn wants(file: &FileInput, text: &str) -> bool {
    (is_command_file(file) && builds(file, text).next().is_some())
        || (RUNNER_FILES.iter().any(|name| file.has_name(name)) && folder(file).is_some())
}

/// Targets of `flutter build` that are not a desktop platform here.
const OTHER_TARGETS: &[&str] = &[
    "aar",
    "apk",
    "appbundle",
    "bundle",
    "ios",
    "ios-framework",
    "ipa",
    "linux",
    "web",
];

/// The platforms a file's commands build. A target that is not a literal can
/// be any. A package that wraps a desktop build counts as one.
fn builds<'a>(file: &'a FileInput, text: &'a str) -> impl Iterator<Item = Platform> + 'a {
    let all = [Platform::Macos, Platform::Windows];
    let project = file.has_name("pubspec.yaml");
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with(['#', '/']))
        .flat_map(move |line| {
            let mut found = Vec::new();
            if project && line.starts_with("msix") {
                found.push(Platform::Windows);
            }
            if project && line.starts_with("flutter_distributor") {
                found.extend(all);
            }
            for (at, command) in line.match_indices("flutter build ") {
                let rest = &line[at + command.len()..];
                let target = rest
                    .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | '&' | ','))
                    .find(|word| !word.is_empty())
                    .unwrap_or("");
                match PLATFORMS.iter().find(|(name, _)| *name == target) {
                    Some((_, platform)) => found.push(*platform),
                    None if OTHER_TARGETS.contains(&target) => {}
                    None => found.extend(all),
                }
            }
            found
        })
}

/// Whether a runner file differs from the one `flutter create` writes: another
/// import, another member, another window size.
fn is_edited(file: &FileInput, text: &str) -> bool {
    let only = |starts: &[&str], known: &[&str]| {
        text.lines()
            .filter_map(|line| {
                let line = line.trim();
                starts.iter().find_map(|start| line.split_once(start))
            })
            .all(|(_, name)| {
                known
                    .iter()
                    .any(|known| name.trim_start().starts_with(known))
            })
    };
    if file.has_extension("swift") {
        return !(only(&["import "], &["Cocoa", "FlutterMacOS"])
            && only(
                &["func "],
                &[
                    "awakeFromNib",
                    "applicationShouldTerminateAfterLastWindowClosed",
                    "applicationSupportsSecureRestorableState",
                ],
            ));
    }
    let includes = only(
        &["#include "],
        &[
            "<flutter/dart_project.h>",
            "<flutter/flutter_view_controller.h>",
            "<windows.h>",
            "<optional>",
            "\"flutter_window.h\"",
            "\"utils.h\"",
            "\"run_loop.h\"",
            "\"flutter/generated_plugin_registrant.h\"",
        ],
    );
    !includes || (file.has_name("main.cpp") && !text.contains("size(1280, 720)"))
}

/// A development team, which a template leaves out.
fn is_signed(file: &FileInput, text: &str) -> bool {
    file.has_extension("pbxproj")
        && text
            .split("DEVELOPMENT_TEAM = ")
            .skip(1)
            .any(|value| !value.starts_with([';', '"']))
}

pub(super) fn read(file: &FileInput, text: &str) -> Signs {
    let folder = folder(file);
    Signs {
        folder,
        used: folder.is_some()
            && (is_signed(file, text)
                || (RUNNER_FILES.iter().any(|name| file.has_name(name)) && is_edited(file, text))),
        builds: if is_command_file(file) {
            builds(file, text).collect()
        } else {
            Vec::new()
        },
    }
}

/// What the whole scan says about its platform folders.
pub(super) struct Templates {
    built: BTreeSet<(usize, Platform)>,
    used: BTreeSet<Folder>,
}

impl Templates {
    pub fn of<'a>(signs: impl Iterator<Item = (usize, &'a Signs)>) -> Self {
        let mut all = Self {
            built: BTreeSet::new(),
            used: BTreeSet::new(),
        };
        for (root, signs) in signs {
            all.built
                .extend(signs.builds.iter().map(|platform| (root, *platform)));
            all.used.extend(signs.folder.filter(|_| signs.used));
        }
        all
    }

    /// True for a file of a platform folder that nothing builds, signs or
    /// changed.
    pub fn is_unused(&self, root: usize, signs: &Signs) -> bool {
        signs.folder.is_some_and(|folder| {
            !self.used.contains(&folder) && !self.built.contains(&(root, folder.1))
        })
    }
}
