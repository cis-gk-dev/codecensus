//! Dart and Flutter: `pubspec.yaml`, read as data and never run: no `pub get`.
//!
//! - `name` and `version` are the project's own.
//! - `environment.sdk` is an engine constraint on the Dart SDK, read with
//!   `Spec` in `finish` (`^3.2.0` and `">=3.0.0 <4.0.0"` give bounds). The
//!   `flutter` constraint is not a Dart version and is not read.
//! - A `pubspec.lock` beside the file is related to it; see `lock.rs`.
//!
//! Dependencies are not listed yet: a pub coordinate needs a `PackageSystem`
//! variant and a catalog arm in the engine, and until then a pub name has no
//! way into the Report that keeps the privacy rule (see `coords.rs`). The
//! `dependencies` and `dev_dependencies` are read as test evidence by the
//! tests extractor.

use crate::extract::{Dialect, FileInput};
use crate::extractors::yaml;
use crate::report::{BuildSystem, Platform};

use super::model::{Project, RawEngine};

/// A `pubspec.yaml`, or `None` when it names no package.
pub(super) fn manifest(file: &FileInput, text: &str) -> Option<Project> {
    let mut project = Project::new(BuildSystem::Pub);
    for entry in yaml::entries(text) {
        match (entry.path.as_str(), entry.depth()) {
            ("name", 0) if !entry.value.is_empty() => project.artifact = Some(entry.value),
            ("version", 0) if !entry.value.is_empty() => project.version = Some(entry.value),
            ("environment.sdk", 1) if !entry.value.is_empty() => {
                project.engines.push(RawEngine {
                    platform: Platform::Dart,
                    dialect: Dialect::Npm,
                    value: entry.value,
                });
            }
            _ => {}
        }
    }
    project.locks.extend(file.resolve_relative("pubspec.lock"));
    project.artifact.is_some().then_some(project)
}
