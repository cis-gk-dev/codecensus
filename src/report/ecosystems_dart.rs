//! The Dart and Flutter part of the `ecosystems` section, in the shape the
//! other languages have: `indicators` and `counts`. Every key is a closed
//! enum; the numbers are counts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems::Tally;

/// Dart and Flutter facts. Every map key comes from a fixed vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct DartFacts {
    /// First-party `.dart` files read.
    pub source_files: u64,
    /// Frameworks, libraries and platform folders found. Key is the
    /// indicator; value is the files that show it and the evidence count.
    pub indicators: BTreeMap<DartIndicator, Tally>,
    /// Counts of widgets, declarations and other constructs.
    pub counts: BTreeMap<DartCount, u64>,
}

/// A Dart or Flutter framework, library or platform target. A package is
/// recognized from `package:` imports and from `dependencies` and
/// `dev_dependencies` in a `pubspec.yaml`, by exact package name. A platform
/// folder counts only when the scan also has Dart source or a Flutter
/// `pubspec.yaml`, since native and React Native apps share those folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DartIndicator {
    /// `package:flutter/` imports, the `flutter` SDK dependency or a `flutter:`
    /// section of a `pubspec.yaml`.
    Flutter,
    /// `package:flutter/material.dart` and its parts.
    FlutterMaterial,
    /// `package:flutter/cupertino.dart` and its parts.
    FlutterCupertino,
    /// `riverpod`, `flutter_riverpod`, `hooks_riverpod`.
    Riverpod,
    /// `provider`.
    Provider,
    /// `bloc`, `flutter_bloc`.
    Bloc,
    /// `get` (GetX).
    Getx,
    /// `mobx`, `flutter_mobx`.
    Mobx,
    /// `redux`, `flutter_redux`.
    Redux,
    /// `go_router`.
    GoRouter,
    /// `auto_route`.
    AutoRoute,
    /// `get_it`.
    GetIt,
    /// `freezed`, `freezed_annotation`.
    Freezed,
    /// `json_serializable`, `json_annotation`.
    JsonSerializable,
    /// `build_runner`: code generation.
    BuildRunner,
    /// `firebase_*` packages and `cloud_firestore`.
    Firebase,
    /// `hive`, `hive_flutter`, `isar`, `objectbox`, `drift`, `floor` or
    /// `sqflite`.
    LocalDatabase,
    /// `dart:ffi` or `package:ffi`: native code.
    Ffi,
    /// `dart:mirrors`: reflection, not available to compiled Flutter apps.
    Mirrors,
    /// `dart:html`, `dart:js` or `dart:js_util`: the legacy web libraries.
    LegacyWeb,
    /// A file under `android/`: `AndroidManifest.xml`.
    PlatformAndroid,
    /// A file under `ios/`: `Info.plist`.
    PlatformIos,
    /// A `web/index.html` of a Flutter app.
    PlatformWeb,
    /// A file under `macos/`: `Info.plist`.
    PlatformMacos,
    /// A file under `linux/`: `CMakeLists.txt`.
    PlatformLinux,
    /// A file under `windows/`: `CMakeLists.txt`.
    PlatformWindows,
}

impl DartIndicator {
    /// A platform folder of a Flutter app, as opposed to a package.
    pub fn is_platform(self) -> bool {
        matches!(
            self,
            Self::PlatformAndroid
                | Self::PlatformIos
                | Self::PlatformWeb
                | Self::PlatformMacos
                | Self::PlatformLinux
                | Self::PlatformWindows
        )
    }
}

/// A countable Dart construct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DartCount {
    /// Classes that extend `StatelessWidget`.
    StatelessWidgets,
    /// Classes that extend `StatefulWidget`.
    StatefulWidgets,
    /// Classes that extend `State`.
    States,
    /// Class, mixin, enum, extension and extension type declarations.
    Types,
    /// `await` expressions.
    Awaits,
    /// Uses of the `dynamic` type.
    DynamicTypes,
    /// `part` and `part of` directives.
    Parts,
    /// `// ignore:` and `// ignore_for_file:` analyzer suppressions.
    IgnoreComments,
    /// A `// @dart=2.x` comment: the file opts out of null safety.
    NullSafetyOptOuts,
}
