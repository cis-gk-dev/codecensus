//! The Swift part of the `ecosystems` section, in the shape the other
//! languages have: `indicators` and `counts`. Every key is a closed enum; the
//! numbers are counts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems::Tally;

/// Swift facts. Every map key comes from a fixed vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct SwiftFacts {
    /// First-party `.swift` files read. `Package.swift` manifests add
    /// indicators but are not counted.
    pub source_files: u64,
    /// Frameworks and libraries found. Key is the indicator; value is the
    /// files that show it and the evidence count.
    pub indicators: BTreeMap<SwiftIndicator, Tally>,
    /// Counts of declarations and unsafe constructs.
    pub counts: BTreeMap<SwiftCount, u64>,
}

/// A Swift framework or library. It is recognized from the module of an
/// `import` declaration and from the repository a `Package.swift` depends on,
/// by exact name, never by prefix (except `Firebase*` modules).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SwiftIndicator {
    /// `SwiftUI`.
    SwiftUi,
    /// `UIKit`.
    Uikit,
    /// `AppKit`.
    Appkit,
    /// `Combine`.
    Combine,
    /// `SwiftData`.
    Swiftdata,
    /// `CoreData`.
    Coredata,
    /// `Vapor`.
    Vapor,
    /// `ComposableArchitecture`.
    ComposableArchitecture,
    /// `RxSwift`, `RxCocoa`.
    Rxswift,
    /// `Alamofire`.
    Alamofire,
    /// `Realm`, `RealmSwift`.
    Realm,
    /// `Firebase*` modules.
    Firebase,
    /// `GRDB`.
    Grdb,
    /// `Kingfisher`.
    Kingfisher,
    /// `SnapKit`.
    Snapkit,
}

/// A countable Swift construct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SwiftCount {
    /// Class, struct, enum, extension, protocol and actor declarations.
    Types,
    /// `async` functions and methods.
    AsyncFunctions,
    /// `await` expressions.
    Awaits,
    /// Force unwraps, `x!`.
    ForceUnwraps,
    /// `try!` expressions.
    ForceTries,
    /// Actor declarations.
    Actors,
    /// `@objc` attributes.
    ObjcAttributes,
}
