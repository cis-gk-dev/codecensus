//! The Report: the typed contract with the Analyzer.
//!
//! Facts only. No field may hold a score, grade, threshold or estimate.
//! The JSON Schema is generated from these types (see `schema.rs`).
//! Maps are `BTreeMap` so serialization order is deterministic.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::privacy::{Ident, PrivacyLevel};

pub use clones::{CloneBucket, CloneLocation, CloneParameters, CloneStats, Clones, FileClones};
pub use composition::{
    CodeRole, ComponentCode, ContentLanguage, ContentLocales, DomainFormat, RoleLines,
};
pub use ecosystems::{
    CsharpAttribute, CsharpCount, CsharpFacts, CsharpIndicator, CsharpNamespace, Ecosystems,
    JavaAnnotation, JavaCount, JavaFacts, JavaIndicator, JavaNamespace, Tally,
};
pub use ecosystems_dart::{DartCount, DartFacts, DartIndicator};
pub use ecosystems_kotlin::{KotlinCount, KotlinFacts, KotlinIndicator};
pub use ecosystems_ml::{MachineLearningFacts, MlFramework, ModelFiles, ModelFormat};
pub use ecosystems_python::{PythonCount, PythonFacts, PythonIndicator};
pub use ecosystems_rust::{RustCount, RustFacts, RustIndicator};
pub use ecosystems_swift::{SwiftCount, SwiftFacts, SwiftIndicator};
pub use ecosystems_web::{
    JsCount, JsFacts, JsHook, JsIndicator, JsModule, PhpCount, PhpFacts, PhpIndicator,
    PhpRemovedApi, PhpSuperglobal,
};
pub use git::{
    AreaAuthor, AreaHistory, AuthorCommits, Authors, CoChange, CoChangePair, FileAuthor,
    FileHistory, Git, GitCoverage, GitLimit, GitStatus, MonthCommits, MAX_PAIRS,
};
pub use invisible::{
    CodeLanguage, CreatedTables, DdlKind, DynamicKind, EmbeddedSql, GeneratorKind, InvisibleLogic,
    OrmMappingKind, QueryApi, RoutineKind, SqlDialect, SqlFacts, TemplateKind, WiringKind,
};
pub use manifests::{
    Artifact, ArtifactKind, BuildSystem, DeclaredVersion, Dependencies, Dependency, DependencyRole,
    DependencySummary, LockedNaming, LockedPackage, Lockfile, LockfileKind, LockfileResults,
    Manifest, ModuleStats, OtherSource, OtherSources, Platform, PrivateIndicators, Registry,
    RegistrySource, RuntimeKind, RuntimeTarget, Runtimes, Scope, SourceCounts, VersionStatus,
};
pub(crate) use verification::permille;
pub use verification::{
    Assertion, E2eFramework, EntropyBucket, LanguageTests, MockLibrary, PathClass, SecretCount,
    SecretFinding, SecretHistory, SecretHistoryLimit, SecretKind, Secrets, SourceLanguage,
    TestFramework, Tests, Text, TextCounts, TextShares,
};

mod clones;
mod composition;
mod ecosystems;
mod ecosystems_dart;
mod ecosystems_kotlin;
mod ecosystems_ml;
mod ecosystems_python;
mod ecosystems_rust;
mod ecosystems_swift;
mod ecosystems_web;
mod git;
mod invisible;
mod manifests;
mod targets;
mod touchpoints;
mod verification;

pub use targets::{
    ApplicationEvidence, ApplicationKind, ApplicationTarget, ApplicationVersion, WorkerHandler,
};
pub use touchpoints::{
    AppServer, AuthKind, BaseImageFamily, BrowserToolKind, CiRunner, CiSystem, CloudKind,
    CloudflareBindingKind, ConfigKey, DatabaseKind, DeploymentKind, DeviceCapability,
    EnvironmentVariables, EvidenceRole, ExternalHosts, HttpClientKind, HttpSurface, IacKind,
    ImagePinning, Infra, KubernetesKind, MigrationFacts, MigrationTool, ObservabilityFacts,
    OpsFacts, ProtocolKind, ProviderCategory, ProviderKind, QueueKind, ReleaseChannel,
    RouteFramework, RuntimeDependencies, ScheduleKind, ScriptFacts, SessionReplay, SigningFacts,
    StorageKind, TerraformProvider, TerraformService, TouchpointFinding, TouchpointTarget,
    Touchpoints, WebScrapingKind, WebServiceKind,
};

pub use crate::engine::coords::{
    CatalogNames, Coordinate, PackageSystem, PublicCatalog, PublicName, Purl, RegistryKind,
    Version, Visibility,
};
pub use crate::engine::vocab::{
    Encoding, ExtensionToken, FailureKind, KnownExtension, LanguageKey, LanguageKind, LineEnding,
    Origin, SkipReason,
};

/// Semver of the Report format. Minor versions only add fields; removing or
/// renaming a field needs a major bump.
pub const SCHEMA_VERSION: &str = "0.41.0";

/// Version of the collector binary that produced the Report.
pub const COLLECTOR_VERSION: &str = env!("CARGO_PKG_VERSION");

/// File name of the JSON report inside the output directory.
pub const REPORT_FILE_NAME: &str = "codecensus-report.json";

/// File name of the summary report written by `--summary-only`: the Report
/// with the per-file and per-entity arrays left out.
pub const SUMMARY_FILE_NAME: &str = "codecensus-summary.json";

/// File name of the self-contained HTML report, written next to the JSON.
pub const HTML_FILE_NAME: &str = "codecensus-report.html";

#[doc(hidden)]
pub const REPORT_TEMP_PREFIX: &str = ".codecensus-report.tmp-";
#[doc(hidden)]
pub const REPORT_TEMP_TOKEN_BYTES: usize = 16;

/// A codecensus Report. New sections are added as fields; each section is
/// filled by one or more extractors.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Report {
    /// Provenance of the Report: tool version, schema version, scan time and options.
    pub meta: Meta,
    /// What the collector saw, parsed, skipped or failed on, counted per file.
    pub coverage: Coverage,
    /// Files, line counts, encodings, line endings and origin.
    pub inventory: Inventory,
    /// Token, character and byte counts per readable text file.
    pub tokens: Tokens,
    /// Per-function and per-type measurements read from the syntax tree.
    pub metrics: Metrics,
    /// The dependency graph of files, types and packages, with edge and cycle statistics.
    pub graph: Graph,
    /// Dependencies declared in build manifests, with the manifests, repositories and committed artifacts around them.
    pub dependencies: Dependencies,
    /// Runtime and language targets that build files declare.
    pub runtimes: Runtimes,
    /// Frameworks and products the code shows evidence of, per language.
    pub ecosystems: Ecosystems,
    /// Duplicated code: windows of normalized tokens that occur in more than one place.
    pub clones: Clones,
    /// History facts, read by the engine from a repository at a scan root.
    pub git: Git,
    /// Logic that reading the source alone misses: SQL files, embedded SQL, dynamic code, XML wiring, templates, generators and ORM mappings.
    pub invisible_logic: InvisibleLogic,
    /// Test code found by file-name and directory convention, with counts by language and framework.
    pub tests: Tests,
    /// How much of the comment and identifier text is non-ASCII or Japanese.
    pub text: Text,
    /// Likely secrets counted by kind. No value or location is kept.
    pub secrets: Secrets,
    /// What the code and configuration reach out to: databases, queues, HTTP clients, protocols, cloud SDKs and allow-listed configuration keys.
    pub touchpoints: Touchpoints,
    /// Container, orchestration, infrastructure-as-code, CI and deployment files, counted by kind.
    pub infra: Infra,
}

impl Report {
    /// A Report with empty extractor sections. Extractors fill them in.
    pub fn new(meta: Meta) -> Self {
        Self {
            meta,
            coverage: Coverage::default(),
            inventory: Inventory::default(),
            tokens: Tokens::default(),
            metrics: Metrics::default(),
            graph: Graph::default(),
            dependencies: Dependencies::default(),
            runtimes: Runtimes::default(),
            ecosystems: Ecosystems::default(),
            clones: Clones::default(),
            git: Git::default(),
            invisible_logic: InvisibleLogic::default(),
            tests: Tests::default(),
            text: Text::default(),
            secrets: Secrets::default(),
            touchpoints: Touchpoints::default(),
            infra: Infra::default(),
        }
    }

    /// The section fields, without `meta`. What extractors fold into.
    pub fn sections(&mut self) -> Sections<'_> {
        Sections {
            _seal: Seal,
            coverage: &mut self.coverage,
            inventory: &mut self.inventory,
            tokens: &mut self.tokens,
            metrics: &mut self.metrics,
            graph: &mut self.graph,
            dependencies: &mut self.dependencies,
            runtimes: &mut self.runtimes,
            ecosystems: &mut self.ecosystems,
            clones: &mut self.clones,
            invisible_logic: &mut self.invisible_logic,
            tests: &mut self.tests,
            text: &mut self.text,
            secrets: &mut self.secrets,
            touchpoints: &mut self.touchpoints,
            infra: &mut self.infra,
        }
    }
}

/// The section fields of a [`Report`], and nothing else. Extractors fill their
/// section through this borrow, so they cannot reach `meta` (its text fields
/// are the one place free strings live) or replace the Report. Only
/// [`Report::sections`] makes one: a private field seals the struct, so no code
/// outside this module can write a struct literal for it.
pub struct Sections<'a> {
    _seal: Seal,
    pub coverage: &'a mut Coverage,
    pub inventory: &'a mut Inventory,
    pub tokens: &'a mut Tokens,
    pub metrics: &'a mut Metrics,
    pub graph: &'a mut Graph,
    pub dependencies: &'a mut Dependencies,
    pub runtimes: &'a mut Runtimes,
    pub ecosystems: &'a mut Ecosystems,
    pub clones: &'a mut Clones,
    pub invisible_logic: &'a mut InvisibleLogic,
    pub tests: &'a mut Tests,
    pub text: &'a mut Text,
    pub secrets: &'a mut Secrets,
    pub touchpoints: &'a mut Touchpoints,
    pub infra: &'a mut Infra,
}

/// Provenance of the Report: which tool, when, where and how it ran.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Meta {
    /// Version of the collector that produced this Report.
    pub collector_version: String,
    /// Semver of the Report format.
    pub schema_version: String,
    /// Scan start time, RFC 3339 in UTC.
    pub generated_at: String,
    /// Operating system family of the host that ran the scan.
    pub host_os_family: HostOsFamily,
    /// Wall-clock scan duration in milliseconds.
    pub duration_ms: u64,
    /// Options the scan ran with. Never holds paths or other identifiers.
    pub options: Options,
    /// How identifiers appear in this Report.
    pub privacy: PrivacyLevel,
    /// The commit and working-tree state the scan read, when a scan root
    /// holds a repository. Absent without a repository or with `--no-git`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub source: Option<Source>,
}

/// The commit and working-tree state a scan read, from the first scan root
/// (in root order) that holds a repository. Read from local data only: no
/// fetch, no network.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Source {
    /// `HEAD` commit id: the full id in `plain`, a salted hash otherwise.
    /// Absent in `aggregate`, which holds no identifiers.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub head: Option<Ident>,
    /// Author time of the `HEAD` commit, RFC 3339 in UTC.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub head_time: Option<String>,
    /// The index or the working tree differs from `HEAD`: a staged change,
    /// an edited or deleted file, or an untracked file that git does not
    /// ignore.
    pub dirty: bool,
    /// Commits the remote-tracking ref of the branch has that `HEAD` does
    /// not, as of the last fetch. Absent when there is no upstream ref, when a
    /// limit ended the count, and when a shallow clone or an unreadable commit
    /// hides history that the count needs.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub commits_behind_upstream: Option<u64>,
    /// Where `HEAD` stands against the remote's default branch.
    pub mainline: Mainline,
}

/// Where the scanned `HEAD` stands against the mainline: the branch that
/// `refs/remotes/<remote>/HEAD` names, or when that is missing or dangling,
/// `main` and then `master` of that remote. `origin` is asked first, then the
/// other remotes in the local config by name. Read from local refs, so it is as
/// old as the last fetch. No branch or remote name is recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Mainline {
    /// Whether the two could be compared.
    pub status: MainlineStatus,
    /// How the mainline was found. Absent when `status` is
    /// `no_remote_default`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub default_branch: Option<MainlineBranch>,
    /// Commits reachable from `HEAD` and not from the mainline, merges
    /// included. Present when `status` is `compared`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub ahead: Option<u64>,
    /// Commits reachable from the mainline and not from `HEAD`, merges
    /// included: work that the scan did not see. Present when `status` is
    /// `compared`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(default)]
    pub behind: Option<u64>,
}

/// Whether `HEAD` was compared with the mainline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MainlineStatus {
    /// `ahead` and `behind` are known. Both are 0 when `HEAD` is the mainline.
    Compared,
    /// No local ref says what the mainline is: no remote, or one with neither
    /// a default branch nor `main` nor `master`.
    NoRemoteDefault,
    /// `--git-timeout` or `--git-max-commits` ended the history walk, or the
    /// mainline has over 100,000 commits.
    LimitHit,
    /// The history of `HEAD` or of the mainline is not all there: it ends at
    /// the boundary of a shallow clone or at a commit that could not be read.
    /// Counts would be wrong, so there are none. When both are the same commit
    /// the status is `compared` all the same.
    HistoryIncomplete,
}

/// How the mainline branch was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MainlineBranch {
    /// `refs/remotes/<remote>/HEAD` names it: the default branch of the remote
    /// when it was cloned, or when that ref was last set.
    RemoteHead,
    /// That ref is missing or names no commit, so the remote's `main`, else its
    /// `master`, was taken. The remote may work on another branch and this one
    /// may be stale: read `ahead` and `behind` as a guess.
    GuessedFromName,
}

/// Operating system family of the host that ran the scan: `linux`, `macos`,
/// `windows`, or `other` for any other system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum HostOsFamily {
    Linux,
    Macos,
    Windows,
    Other,
}

impl HostOsFamily {
    pub fn current() -> Self {
        match std::env::consts::OS {
            "linux" => Self::Linux,
            "macos" => Self::Macos,
            "windows" => Self::Windows,
            _ => Self::Other,
        }
    }
}

/// Scan options recorded in the Report. Counts and limits only, no paths or
/// other identifiers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Options {
    /// Number of scan roots. The roots themselves are identifiers and are not recorded.
    pub root_count: u64,
    /// Text files larger than this many bytes are skipped as `oversized`.
    pub max_file_size_bytes: u64,
}

/// What the collector saw, parsed, skipped or failed on. Every file the
/// collector could list is counted exactly once, so `files_total` equals
/// `parsed` + `counted_only` + the sum of `skipped` + the sum of `failed`, and
/// (outside `aggregate`) equals `files.len()`. Directories the collector could
/// not read are not files: they are counted apart in `unreadable_directories`
/// and are in neither `files_total` nor `failed`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Coverage {
    /// Number of files listed under the scan roots, once per root: a file
    /// under two roots, or a root passed twice, counts twice. Symlinks and
    /// other non-regular entries count; directories do not.
    pub files_total: u64,
    /// Read, and parsed by at least one extractor beyond counting.
    pub parsed: u64,
    /// Files among `parsed` whose syntax tree holds error nodes. Their
    /// measurements cover the parts that did parse. A subset of `parsed`, not
    /// a gap: it does not make a scan partial.
    pub files_with_syntax_errors: u64,
    /// Read and counted (lines, encoding), but no extractor parsed it.
    pub counted_only: u64,
    /// Files recorded but not counted or parsed, by reason (`binary`,
    /// `oversized`, `minified`, `symlink`, `special`, `excluded`,
    /// `gitignored`, `nested_repository`). Only reasons that occurred appear.
    pub skipped: BTreeMap<SkipReason, u64>,
    /// Files that failed, by error kind (`io`, `parse`, `internal`). Only
    /// kinds that occurred appear.
    pub failed: BTreeMap<FailureKind, u64>,
    /// Directories that could not be listed. Their contents are unknown, so
    /// they are counted here and in no per-file field.
    pub unreadable_directories: u64,
    /// First-party files, not ignored by git, that failed or were skipped as
    /// `oversized`. A subset of `failed` and `skipped.oversized`.
    /// Non-zero (or non-zero `unreadable_directories`) means partial coverage.
    pub incomplete_first_party: u64,
    /// The files of `incomplete_first_party` by extension, whether or not the
    /// language is recognized, so the values sum to it. Only well-known
    /// extensions appear by name; see `ExtensionToken`. Empty when no file is
    /// missing.
    pub incomplete_by_extension: BTreeMap<ExtensionToken, u64>,
    /// Files that a `.gitignore` matches and the git index holds. Git tracks
    /// them, so they are the repository's own files: read like any other, and
    /// in no `gitignored` count. The index is read with `--no-git` too.
    pub tracked_ignored_files: u64,
    /// Clones of other projects inside a scanned repository: directories with
    /// their own `.git` that the repository around them neither tracks nor
    /// names as a submodule and that no `.gitignore` matches, outermost only.
    /// Their files are skipped as `nested_repository`. Linked worktrees of the
    /// scanned repository are skipped too and not counted. A scan root with
    /// no `.git` of its own is a folder of projects: the repositories directly
    /// inside it are scanned and not counted here.
    pub nested_repositories: u64,
    /// The same, for clones that a `.gitignore` matches: package checkouts and
    /// caches, or the parts of a project that keeps each part in a repository
    /// of its own. Their files are skipped as `gitignored`.
    pub ignored_nested_repositories: u64,
    /// Submodules that the indexes under the scan roots name, those of
    /// submodules included. The files of a checked-out submodule are read as
    /// part of the repository that pins it; its own history is not.
    pub submodules: u64,
    /// Submodules whose directory is missing, empty or a symbolic link: their
    /// code is not in the scan. A subset of `submodules`. Does not make a scan
    /// partial.
    pub submodules_missing: u64,
    /// Repositories whose index exists and was not read: it is damaged or in an
    /// unknown format, another directory with the same git directory was read
    /// before, submodules are over 16 deep, or the indexes of the root are over
    /// 512 MiB together. For these, tracked files that a `.gitignore` matches
    /// are skipped as `gitignored`, and nested repositories and submodules are
    /// not recognized.
    pub unreadable_indexes: u64,
    /// First-party readable text files with no recognized language, by
    /// extension or by name and shebang for extensionless files. Ignored,
    /// generated and vendored files are not counted, and these files add no
    /// lines to `inventory.totals`. Same files as `inventory.unrecognized_files`.
    pub unclassified_first_party: u64,
    /// The repository's own files with no recognized language, by extension:
    /// binaries and vendored files too, but no file that a `.gitignore` matches
    /// and no file of a nested repository. Only well-known extensions appear by
    /// name; see `ExtensionToken`.
    pub unknown_extensions: BTreeMap<ExtensionToken, u64>,
    /// One record per file. Empty in `aggregate`.
    pub files: Vec<FileCoverage>,
    /// What the git history walk saw. See `git`.
    pub git: GitCoverage,
}

/// What happened to one file: its status and, when it was parsed with errors,
/// a syntax-error flag. The status fields sit inline in the record.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FileCoverage {
    /// Identifier of the file: a salted hash in `hashed`, the path relative to
    /// the scan root in `plain`.
    pub id: Ident,
    #[serde(flatten)]
    pub status: FileStatus,
    /// Present and true when the file parsed but with error nodes in its
    /// syntax tree. Left out otherwise.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schemars(default)]
    pub syntax_errors: bool,
}

/// How the collector handled one file, in the `status` field: `parsed`,
/// `counted_only`, `skipped` (with a `reason`) or `failed` (with an `error`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum FileStatus {
    /// Read, and parsed by at least one extractor beyond counting.
    Parsed,
    /// Read and counted (lines, encoding), but no extractor parsed it.
    CountedOnly,
    /// Recorded but not read for content.
    Skipped {
        /// Why the file was not read.
        reason: SkipReason,
    },
    /// The read or an extractor failed on the file.
    Failed {
        /// The kind of failure. Messages are never recorded.
        error: FailureKind,
    },
}

/// Coverage of one recognized lockfile or exact-version manifest format.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct VersionSources {
    /// Files detected by name outside vendor and ignored directories.
    pub detected: u64,
    /// Unknown when source identifiers are unavailable.
    pub contributing: Option<u64>,
    // Internal join keys. Do not emit an additional per-file array.
    #[serde(skip)]
    #[schemars(skip)]
    pub files: Vec<Ident>,
}

/// Files, line counts, encodings and origin. Counts in `totals`, `kinds` and
/// `languages` cover first-party files only; generated and vendored files are
/// counted in their own buckets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Inventory {
    /// Recognized version inventories, keyed by a normalized format identifier
    /// such as `cargo_lock` or `packages_config`. Includes unsupported or
    /// unreadable formats. A file contributes if it yielded at least one
    /// version, not necessarily every version. The key identifies a format,
    /// not a path.
    pub version_sources: BTreeMap<String, VersionSources>,
    /// First-party C# files absent from an explicit project compile list. This is not a build result.
    pub unmatched_compile_count: u64,
    /// File identifiers for the above count, omitted in aggregate mode.
    pub unmatched_compile_files: Vec<Ident>,
    /// One identifier per scan root, in command-line order. Empty in `aggregate`.
    pub roots: Vec<Ident>,
    /// First-party files with a recognized language that were read: not
    /// skipped (minified or oversized, for example) and not failed. Every
    /// recognized language counts here, so `code` includes the lines of data
    /// files such as JSON and YAML and `comments` includes the text of prose
    /// such as Markdown. `kinds` splits these counts by kind; its
    /// `programming` entry is the measure of code.
    pub totals: LineCounts,
    /// The same files and lines as `totals`, split by the kind of language:
    /// `programming`, `markup`, `data` or `prose` (GitHub Linguist's types).
    /// A kind with no files has no entry. Summed, the entries equal `totals`.
    pub kinds: BTreeMap<LanguageKind, LineCounts>,
    /// First-party counts keyed by language name, sorted by name. The scripts
    /// of a component file count under their own language (`lang="ts"` is
    /// TypeScript) and add no file.
    pub languages: BTreeMap<LanguageKey, LineCounts>,
    /// The lines of `totals` and `generated` split by what a file is for:
    /// `product`, `test`, `tooling`, `generated` or `content`. Every role is
    /// present. The roles other than `generated` sum to `totals`. Test code
    /// inside a production file (a Rust `#[cfg(test)]` module) stays with its
    /// file; `tests.test_lines` counts it.
    pub roles: BTreeMap<CodeRole, RoleLines>,
    /// What the tree builds, by kind: `android_app`, `ios_app`, `macos_app`,
    /// `windows_desktop`, `desktop_app`, `browser_extension`,
    /// `command_line_tool`, `web_app`, `web_service` and `event_worker`. Every kind
    /// is present; one with zero `files` was looked for and not found. Test, vendored,
    /// generated and ignored files are not evidence.
    pub application_targets: BTreeMap<ApplicationKind, ApplicationTarget>,
    /// Entry files of Cloudflare Workers by the handler they export (`fetch`,
    /// `email`, `scheduled`, `queue`, `tail`): the file that `main` of a Wrangler
    /// file names. Every handler is present. An entry whose default export is
    /// not an object or a class in the file itself, such as a framework's
    /// application, or takes a part of itself from elsewhere (a spread, a base
    /// class other than `WorkerEntrypoint`, a computed name) is not counted, and
    /// is a `web_service`.
    pub worker_handlers: BTreeMap<WorkerHandler, u64>,
    /// The code inside component files (Vue, Svelte, Astro and HTML), keyed by
    /// the component's language. A format with no files is absent. MDX, Razor,
    /// JSP, Blade and other templates are not read as components.
    pub components: BTreeMap<LanguageKey, ComponentCode>,
    /// Generated files with a recognized language that were read, as for
    /// `totals`.
    pub generated: LineCounts,
    /// Vendored files with a recognized language that were read, as for
    /// `totals`. A file that a `.gitignore` matches, such as an installed
    /// `node_modules` package, is not read (`gitignored` in
    /// `coverage.skipped`) and is not counted here.
    pub vendored: LineCounts,
    /// All files, skipped ones included, by origin.
    pub origins: BTreeMap<Origin, u64>,
    /// Readable text files by detected encoding.
    pub encodings: BTreeMap<Encoding, u64>,
    /// Readable text files by line ending style.
    pub line_endings: BTreeMap<LineEnding, u64>,
    /// First-party readable text files with no recognized language.
    pub unrecognized_files: u64,
    /// Files of formats that belong to a trade (`cad`, `gis`,
    /// `medical_imaging`, `audio`, `three_d`), by extension, binary files
    /// included. Every kind is present. Vendored and ignored files are not
    /// counted. A file can be a test sample or an asset: the count says that the
    /// format is there, not that the software reads it.
    pub domain_files: BTreeMap<DomainFormat, u64>,
    /// Languages of the content: folders and files named by a language code below
    /// a content, documentation, page or translation directory (`content/ja/`,
    /// `locales/en.json`, `_locales/ja/`, `app_ja.arb`, `a.ja.md` beside `a.md`,
    /// `ja.lproj`, `values-ja`), when the same place holds at least two of them.
    /// In content and page directories a code that is also a common word (`id`,
    /// `no`, `it`) counts only beside one that is not. Test, vendored, generated and ignored
    /// files are not counted, and neither is a database or a remote service that
    /// holds texts.
    pub content_locales: ContentLocales,
    /// Files matched by a `.gitignore` that git does not track. They are listed
    /// and not read.
    pub gitignored_files: u64,
    /// One record per file. Empty in `aggregate`.
    pub files: Vec<FileFacts>,
}

/// Inventory facts about one file.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FileFacts {
    /// Identifier of the file: a salted hash in `hashed`, the path relative to
    /// the scan root in `plain`.
    pub id: Ident,
    /// Language detected from the file name. `null` when none is recognized.
    pub language: Option<LanguageKey>,
    /// Whether the file is first-party, generated or vendored.
    pub origin: Origin,
    /// What the file is for. `null` for a vendored file.
    pub role: Option<CodeRole>,
    /// Whether a `.gitignore` matches the file and git does not track it.
    pub gitignored: bool,
    /// File size in bytes on disk.
    pub size_bytes: u64,
    /// `None` when the file was not read.
    pub encoding: Option<Encoding>,
    /// Line ending style of the file. `null` when the file was not read.
    pub line_endings: Option<LineEnding>,
    /// Line counts. `null` when the file has no recognized language or was
    /// skipped. A binary or oversized file is not counted; a minified
    /// file is read to detect it, so it has `encoding` and `line_endings`,
    /// but is not counted.
    pub lines: Option<Lines>,
}

/// Line counts of one file, by tokei's rules for its language. A line holding
/// code and a comment counts as code. Embedded languages (JavaScript inside
/// HTML) are not split out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Lines {
    /// Lines holding code.
    pub code: u64,
    /// Lines holding only comment text.
    pub comments: u64,
    /// Empty lines and lines of whitespace only.
    pub blanks: u64,
}

/// Line counts summed over a group of files, by tokei's rules for each file's
/// language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LineCounts {
    /// Number of files in the group.
    pub files: u64,
    /// Lines holding code.
    pub code: u64,
    /// Lines holding only comment text.
    pub comments: u64,
    /// Empty lines and lines of whitespace only.
    pub blanks: u64,
}

impl LineCounts {
    pub fn add(&mut self, other: &LineCounts) {
        self.files += other.files;
        self.code += other.code;
        self.comments += other.comments;
        self.blanks += other.blanks;
    }
}

/// Token, character and byte counts per readable text file.
///
/// Tokens are counted with the `o200k_base` byte-pair encoding, embedded in the
/// collector. That is an approximation of what any one model would count:
/// other models tokenize differently. Use it to compare files with each other,
/// not as a billing figure. Characters are Unicode scalar values of the decoded
/// text; bytes are the file's size on disk. Counts cover first-party files in
/// `totals` and `languages`; generated and vendored files have their own
/// buckets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Tokens {
    /// The tokenizer the token counts were made with.
    pub tokenizer: Tokenizer,
    /// First-party readable text files, including those with no recognized
    /// language. Minified files are not read and are not counted.
    pub totals: TokenCounts,
    /// First-party counts keyed by language name. Files with no recognized
    /// language are in `totals` only.
    pub languages: BTreeMap<LanguageKey, TokenCounts>,
    /// Generated readable text files.
    pub generated: TokenCounts,
    /// Vendored readable text files. A file that a `.gitignore` matches,
    /// such as an installed `node_modules` package, is not read and is not
    /// counted here.
    pub vendored: TokenCounts,
    /// One record per readable text file. Empty in `aggregate`.
    pub files: Vec<FileTokens>,
}

/// The tokenizer that produced the token counts. The only value is `o200k_base`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tokenizer {
    /// OpenAI's `o200k_base` byte-pair encoding.
    #[default]
    O200kBase,
}

/// Token, character and byte counts summed over a group of files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TokenCounts {
    /// Number of files in the group.
    pub files: u64,
    /// Tokens in the `o200k_base` encoding. An approximation of any one
    /// model's count.
    pub tokens: u64,
    /// Unicode scalar values of the decoded text.
    pub chars: u64,
    /// Size of the files on disk, in bytes.
    pub bytes: u64,
}

impl TokenCounts {
    pub fn add(&mut self, other: &TokenCounts) {
        self.files += other.files;
        self.tokens += other.tokens;
        self.chars += other.chars;
        self.bytes += other.bytes;
    }
}

/// Token, character and byte counts of one readable text file.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FileTokens {
    /// Identifier of the file: a salted hash in `hashed`, the path relative to
    /// the scan root in `plain`.
    pub id: Ident,
    /// Tokens in the `o200k_base` encoding.
    pub tokens: u64,
    /// Unicode scalar values of the decoded text.
    pub chars: u64,
    /// Size of the file on disk, in bytes.
    pub bytes: u64,
}

/// Per-function and per-type measurements from parsing source code. Raw
/// values only: no thresholds, scores, grades or labels.
///
/// Counts cover first-party files. `languages` holds distributions in every
/// privacy level; `functions` and `types` hold one record per entity and are
/// empty in `aggregate`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Metrics {
    /// Distributions per language, keyed by language name. Present at every
    /// privacy level. A language with no parsed first-party file has no entry.
    pub languages: BTreeMap<LanguageKey, LanguageMetrics>,
    /// One record per function in first-party files. Empty in `aggregate`.
    pub functions: Vec<FunctionRecord>,
    /// One record per named type in first-party files. Empty in `aggregate`.
    pub types: Vec<TypeRecord>,
}

/// Function and type distributions for one language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct LanguageMetrics {
    /// Files parsed for this language.
    pub files: u64,
    /// Distributions over every function of the language.
    pub functions: FunctionStats,
    /// Distributions over every type of the language.
    pub types: TypeStats,
    /// The same files, functions and types split by the role of their file
    /// (`product`, `test`, `tooling`, `content`), by the rule of
    /// `inventory.roles`. `product` and `test` are always present; another role
    /// with no parsed file is absent. Counts and sums add up to those of the
    /// language. Test functions inside a production file (a Rust
    /// `#[cfg(test)]` module) stay with their file.
    pub roles: BTreeMap<CodeRole, RoleMetrics>,
}

/// Function and type distributions for the files of one role in one language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct RoleMetrics {
    /// Files parsed.
    pub files: u64,
    /// Distributions over the functions of those files.
    pub functions: FunctionStats,
    /// Distributions over the types of those files.
    pub types: TypeStats,
}

/// Distributions over every function of one language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct FunctionStats {
    /// Number of functions.
    pub count: u64,
    /// Distribution of function length, in lines from the first line of the
    /// declaration to its last.
    pub length_lines: Distribution,
    /// Distribution of the number of declared parameters per function.
    pub parameters: Distribution,
    /// Distribution of cyclomatic complexity per function: 1 plus one for each
    /// decision point.
    pub cyclomatic: Distribution,
    /// Distribution of cognitive complexity per function, by the SonarSource
    /// rules.
    pub cognitive: Distribution,
    /// Distribution of the deepest nesting of structural blocks per function.
    pub max_nesting: Distribution,
    /// Distributions of the Halstead base counts per function.
    pub halstead: HalsteadStats,
}

/// Distributions of the four Halstead base counts over functions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct HalsteadStats {
    /// Distribution of distinct operators (n1) per function.
    pub distinct_operators: Distribution,
    /// Distribution of distinct operands (n2) per function.
    pub distinct_operands: Distribution,
    /// Distribution of total operators (N1) per function.
    pub total_operators: Distribution,
    /// Distribution of total operands (N2) per function.
    pub total_operands: Distribution,
}

/// Distributions over every type of one language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct TypeStats {
    /// Number of types.
    pub count: u64,
    /// Distribution of type length, in lines from the first line of the
    /// declaration to its last.
    pub length_lines: Distribution,
    /// Distribution of the number of methods per type.
    pub methods: Distribution,
    /// Distribution of the number of fields per type.
    pub fields: Distribution,
}

/// Summary of a list of non-negative integers. Percentiles use the
/// nearest-rank method, so each is a value that occurs in the list. All zero
/// when `count` is zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Distribution {
    /// Number of values summarized.
    pub count: u64,
    /// Sum of the values.
    pub sum: u64,
    /// Smallest value.
    pub min: u64,
    /// Largest value.
    pub max: u64,
    /// 50th percentile (median), nearest-rank.
    pub p50: u64,
    /// 90th percentile, nearest-rank.
    pub p90: u64,
    /// 99th percentile, nearest-rank.
    pub p99: u64,
}

impl Distribution {
    pub fn of(mut values: Vec<u64>) -> Self {
        if values.is_empty() {
            return Self::default();
        }
        values.sort_unstable();
        let n = values.len();
        let rank = |percent: usize| values[(n * percent).div_ceil(100).max(1) - 1];
        Self {
            count: n as u64,
            sum: values.iter().sum(),
            min: values[0],
            max: values[n - 1],
            p50: rank(50),
            p90: rank(90),
            p99: rank(99),
        }
    }
}

/// What kind of function a record describes: `method`, `constructor`,
/// `function` or `accessor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FunctionKind {
    /// A function declared in a type, operators and destructors included.
    Method,
    /// A constructor of a type.
    Constructor,
    /// A function that belongs to no type: a JS/TS function or bound arrow
    /// function, or a C# local function.
    Function,
    /// A C# property, indexer or event accessor with a body, a JS/TS `get`
    /// or `set` method, a Dart getter or setter, or a Kotlin property getter or setter with a body.
    Accessor,
}

/// What kind of type declaration a record describes. `annotation` is a Java
/// annotation type, `struct` a C# struct, `trait` a PHP trait, `mixin` a Dart
/// mixin, `extension` a Dart extension (which adds members to another
/// type and is not a type itself) and `object` a Kotlin `object` or
/// `companion object`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TypeKind {
    Class,
    Interface,
    Enum,
    Record,
    Annotation,
    Struct,
    Trait,
    Mixin,
    Extension,
    Object,
}

/// Halstead base counts for one function. Volume, difficulty and effort follow
/// from these four numbers; they are not computed here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Halstead {
    /// n1: distinct operators.
    pub distinct_operators: u64,
    /// n2: distinct operands.
    pub distinct_operands: u64,
    /// N1: total operators.
    pub total_operators: u64,
    /// N2: total operands.
    pub total_operands: u64,
}

/// Measurements of one function.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FunctionRecord {
    /// Identifier of the function: a salted hash in `hashed`, the file path
    /// with the qualified function name and parameter types in `plain`.
    pub id: Ident,
    /// The file holding the function.
    pub file: Ident,
    /// Role of the file, the same as its `inventory.files[].role`.
    pub role: CodeRole,
    /// What kind of function it is.
    pub kind: FunctionKind,
    /// Lines from the first line of the declaration to its last.
    pub length_lines: u64,
    /// Number of declared parameters.
    pub parameters: u64,
    /// Cyclomatic complexity: 1 plus one for each decision point the language
    /// reports.
    pub cyclomatic: u64,
    /// Cognitive complexity by the SonarSource rules.
    pub cognitive: u64,
    /// Depth of the deepest stack of nested structural blocks in the function.
    /// 0 when the body has none.
    pub max_nesting: u64,
    /// Halstead base counts over the function's own tokens.
    pub halstead: Halstead,
}

/// Measurements of one named type.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct TypeRecord {
    /// Identifier of the type: a salted hash in `hashed`, the file path with
    /// the qualified type name in `plain`.
    pub id: Ident,
    /// The file holding the type.
    pub file: Ident,
    /// Role of the file, the same as its `inventory.files[].role`.
    pub role: CodeRole,
    /// What kind of type declaration it is.
    pub kind: TypeKind,
    /// Lines from the first line of the declaration to its last.
    pub length_lines: u64,
    /// Number of methods the type declares. Constructors are not counted.
    pub methods: u64,
    /// Number of fields the type declares. What counts as a field depends on
    /// the language: for instance declared variables, properties and record
    /// components, but not enum members.
    pub fields: u64,
}

/// The dependency graph: nodes, edges and summary statistics.
///
/// Nodes are files, types, packages and external dependency targets. Edges
/// are `import`, `extends`, `implements` and `injects` references, each with a
/// resolution status. Resolution is best-effort and syntax-based: it matches
/// names against what the scan declared, with no compiler or classpath.
///
/// `languages` holds the summary statistics in every privacy level. `nodes`
/// and `edges` hold one record per entity and are empty in `aggregate`. An
/// edge record carries identifiers, its kind and its status; it never carries
/// a name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Graph {
    /// Summary statistics per language, keyed by language name. JavaScript,
    /// JSX, TypeScript and TSX share the `JavaScript` entry. Present at every
    /// privacy level.
    pub languages: BTreeMap<LanguageKey, LanguageGraph>,
    /// One record per node. Empty in `aggregate`.
    pub nodes: Vec<GraphNode>,
    /// One record per reference. Empty in `aggregate`.
    pub edges: Vec<GraphEdge>,
}

/// What a graph node stands for: `file`, `type`, `package` or `external`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    File,
    Type,
    /// A package, namespace or module declared in the scan. Java packages
    /// today; other ecosystems map their namespaces onto it.
    Package,
    /// A dependency target that the scan does not declare, at package level.
    External,
}

/// What kind of reference an edge records: `import`, `extends`, `implements`
/// or `injects`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// An import declaration: single-type, on-demand (`.*`) or static.
    Import,
    /// A class extends a class, or an interface extends interfaces.
    Extends,
    /// A class, enum or record implements an interface.
    Implements,
    /// Dependency injection declared by annotation on a field, a constructor
    /// parameter or a setter parameter.
    Injects,
}

/// Where an edge's target was found: `internal` (declared in the scan),
/// `external` (outside the scan) or `unresolved` (not found).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionStatus {
    /// The target is declared in the scan.
    Internal,
    /// The target is outside the scan: its package is not declared in it.
    External,
    /// The target is not found: a simple name no import, package or
    /// built-in explains, or a type missing from a package the scan declares.
    Unresolved,
}

/// One node of the dependency graph.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct GraphNode {
    /// Identifier of the node: a salted hash in `hashed`, a readable name or
    /// path in `plain`.
    pub id: Ident,
    /// What the node stands for.
    pub kind: NodeKind,
    /// The language whose graph holds the node, by language name. The
    /// JavaScript family is one language, `JavaScript`.
    pub language: LanguageKey,
    /// The node that holds this one: a file's package, a type's file. `None`
    /// for packages and external targets.
    pub parent: Option<Ident>,
}

/// One reference from a file or type to a target.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct GraphEdge {
    /// Identifier of the referencing node: the declaring type when a type
    /// makes the reference, otherwise its file.
    pub from: Ident,
    /// `None` when the target is unresolved: there is no node to point at.
    pub to: Option<Ident>,
    /// What kind of reference it is.
    pub kind: EdgeKind,
    /// Where the target was found.
    pub status: ResolutionStatus,
}

/// Counts of edges by resolution status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct StatusCounts {
    /// Edges whose target is declared in the scan.
    pub internal: u64,
    /// Edges whose target is outside the scan.
    pub external: u64,
    /// Edges whose target was not found.
    pub unresolved: u64,
}

impl StatusCounts {
    pub fn add(&mut self, status: ResolutionStatus) {
        match status {
            ResolutionStatus::Internal => self.internal += 1,
            ResolutionStatus::External => self.external += 1,
            ResolutionStatus::Unresolved => self.unresolved += 1,
        }
    }
}

/// Counts of the references of one language, one per edge record. Counted at
/// every privacy level, so they stay when the edge list is empty.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct EdgeSummary {
    /// Number of edges of every kind and status.
    pub total: u64,
    /// The edges split by resolution status.
    pub by_status: StatusCounts,
    /// Only the kinds that occur.
    pub by_kind: BTreeMap<EdgeKind, StatusCounts>,
}

/// Summary of one language's graph. The `file_level` and `package_level`
/// graphs hold only internal edges between distinct nodes, collapsed so that
/// two nodes have at most one edge per direction. An edge to a package (an
/// on-demand import) counts at package level only.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct LanguageGraph {
    /// Files parsed for this language.
    pub files: u64,
    /// Only the kinds that occur.
    pub nodes: BTreeMap<NodeKind, u64>,
    /// Every reference counted once, by kind and resolution status.
    pub edges: EdgeSummary,
    /// The graph whose nodes are files.
    pub file_level: LevelStats,
    /// The graph whose nodes are packages or namespaces. All zero for a
    /// language that has none, such as JavaScript.
    pub package_level: LevelStats,
}

/// Degree and cycle statistics of one level of the graph.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct LevelStats {
    /// Number of nodes at this level: the language's files at file level, its
    /// declared packages at package level.
    pub nodes: u64,
    /// Distinct edges between distinct nodes.
    pub edges: u64,
    /// Edges leaving each node, over every node of the level.
    pub out_degree: Distribution,
    /// Edges entering each node, over every node of the level.
    pub in_degree: Distribution,
    /// Strongly connected components of this level's graph.
    pub cycles: Cycles,
}

/// Strongly connected components (Tarjan). A component of more than one node
/// holds a dependency cycle.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Cycles {
    /// Every strongly connected component, single nodes included.
    pub components: u64,
    /// Components of more than one node: the cycles.
    pub cyclic_components: u64,
    /// Nodes that sit in a cyclic component.
    pub nodes_in_cycles: u64,
    /// Sizes of the cyclic components only.
    pub cyclic_sizes: Distribution,
}

/// Private to this module, so only `Report::sections` can fill `Sections::_seal`.
struct Seal;
