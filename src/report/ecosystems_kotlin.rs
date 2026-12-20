//! The Kotlin part of the `ecosystems` section, in the shape the other
//! languages have: `indicators` and `counts`. Every key is a closed enum; the
//! numbers are counts.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::ecosystems::Tally;

/// Kotlin facts. Every map key comes from a fixed vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct KotlinFacts {
    /// First-party `.kt` and `.kts` files read. Gradle and `*.main.kts`
    /// scripts are build files, not source, and are not counted.
    pub source_files: u64,
    /// Frameworks and libraries found. Key is the indicator; value is the
    /// files that show it and the evidence count.
    pub indicators: BTreeMap<KotlinIndicator, Tally>,
    /// Counts of declarations and other constructs.
    pub counts: BTreeMap<KotlinCount, u64>,
}

/// A Kotlin framework, library or build setup. A library is recognized from
/// the package of an `import` and a build setup from the plugins a
/// `build.gradle` or `build.gradle.kts` applies. Indicators count only when
/// the scan also has Kotlin source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KotlinIndicator {
    /// `android.*` and `androidx.*` imports (Jetpack Compose and Room aside,
    /// which also count here), or a `com.android.*` Gradle plugin.
    Android,
    /// `androidx.compose.*` imports, or the Compose Gradle plugin
    /// (`org.jetbrains.kotlin.plugin.compose`, `org.jetbrains.compose`).
    JetpackCompose,
    /// `io.ktor.*` imports, or the `io.ktor.plugin` Gradle plugin.
    Ktor,
    /// `org.springframework.*` imports, or the `org.springframework.boot` or
    /// `org.jetbrains.kotlin.plugin.spring` Gradle plugin.
    SpringBoot,
    /// `kotlinx.coroutines.*` imports.
    Coroutines,
    /// The `org.jetbrains.kotlin.multiplatform` Gradle plugin.
    Multiplatform,
    /// `kotlinx.serialization.*` imports, or the
    /// `org.jetbrains.kotlin.plugin.serialization` Gradle plugin.
    Serialization,
    /// `dagger.hilt.*` imports, or the `com.google.dagger.hilt.android`
    /// Gradle plugin.
    Hilt,
    /// `dagger.*` imports other than Hilt.
    Dagger,
    /// `org.koin.*` imports.
    Koin,
    /// `androidx.room.*` imports.
    Room,
    /// `org.jetbrains.exposed.*` imports.
    Exposed,
}

/// A countable Kotlin construct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KotlinCount {
    /// Class, interface, enum class, annotation class and `object`
    /// declarations.
    Types,
    /// Classes with the `data` modifier.
    DataClasses,
    /// Classes and interfaces with the `sealed` modifier.
    SealedTypes,
    /// Functions with the `suspend` modifier.
    SuspendFunctions,
    /// Functions annotated `@Composable`.
    Composables,
    /// Functions with a receiver type (`fun String.shout()`).
    ExtensionFunctions,
    /// Uses of the `!!` not-null assertion.
    NotNullAssertions,
    /// Properties with the `lateinit` modifier.
    Lateinit,
    /// Declarations with the `expect` modifier.
    ExpectDeclarations,
    /// Declarations with the `actual` modifier.
    ActualDeclarations,
}
