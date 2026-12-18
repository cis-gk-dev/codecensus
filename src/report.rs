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
pub use ecosystems::{
    CsharpAttribute, CsharpCount, CsharpFacts, CsharpIndicator, CsharpNamespace, Ecosystems,
    JavaAnnotation, JavaCount, JavaFacts, JavaIndicator, JavaNamespace, Tally,
};
pub use ecosystems_web::{
    JsCount, JsFacts, JsHook, JsIndicator, JsModule, PhpCount, PhpFacts, PhpIndicator,
    PhpRemovedApi, PhpSuperglobal,
};
pub use git::{
    AuthorCommits, Authors, CoChange, CoChangePair, FileAuthor, FileHistory, Git, GitCoverage,
    GitLimit, GitStatus, MonthCommits, MAX_PAIRS,
};
pub use invisible::{
    CodeLanguage, DdlKind, DynamicKind, EmbeddedSql, GeneratorKind, InvisibleLogic, OrmMappingKind,
    QueryApi, RoutineKind, SqlDialect, SqlFacts, TemplateKind, WiringKind,
};
pub use manifests::{
    Artifact, ArtifactKind, BuildSystem, DeclaredVersion, Dependencies, Dependency, DependencyRole,
    DependencySummary, Lockfile, LockfileKind, Manifest, ModuleStats, Platform, PrivateIndicators,
    Registry, RegistrySource, RuntimeKind, RuntimeTarget, Runtimes, Scope, VersionStatus,
};
pub(crate) use verification::permille;
pub use verification::{
    Assertion, E2eFramework, LanguageTests, MockLibrary, SecretCount, SecretKind, Secrets,
    SourceLanguage, TestFramework, Tests, Text, TextCounts, TextShares,
};

mod clones;
mod ecosystems;
mod ecosystems_web;
mod git;
mod invisible;
mod manifests;
mod touchpoints;
mod verification;

pub use touchpoints::{
    AppServer, BaseImageFamily, CiSystem, CloudKind, ConfigKey, DatabaseKind, DeploymentKind,
    HttpClientKind, IacKind, Infra, KubernetesKind, ProtocolKind, QueueKind, ScheduleKind,
    Touchpoints, WebServiceKind,
};

pub use crate::engine::coords::{
    Coordinate, PackageSystem, PublicName, RegistryKind, Version, Visibility,
};
pub use crate::engine::vocab::{
    Encoding, ExtensionToken, FailureKind, KnownExtension, LanguageKey, LineEnding, Origin,
    SkipReason,
};

/// Semver of the Report format. Minor versions only add fields; removing or
/// renaming a field needs a major bump.
pub const SCHEMA_VERSION: &str = "0.20.0";

/// Version of the collector binary that produced the Report.
pub const COLLECTOR_VERSION: &str = env!("CARGO_PKG_VERSION");

/// File name of the JSON report inside the output directory.
pub const REPORT_FILE_NAME: &str = "codecensus-report.json";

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
    pub meta: Meta,
    pub coverage: Coverage,
    pub inventory: Inventory,
    pub tokens: Tokens,
    pub metrics: Metrics,
    pub graph: Graph,
    pub dependencies: Dependencies,
    pub runtimes: Runtimes,
    pub ecosystems: Ecosystems,
    pub clones: Clones,
    /// History facts, read by the engine from a repository at a scan root.
    pub git: Git,
    pub invisible_logic: InvisibleLogic,
    pub tests: Tests,
    pub text: Text,
    pub secrets: Secrets,
    pub touchpoints: Touchpoints,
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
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
}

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Options {
    /// Number of scan roots. The roots themselves are identifiers and are not recorded.
    pub root_count: u64,
    /// Files larger than this many bytes are skipped as `oversized`.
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
    pub files_total: u64,
    /// Read, and parsed by at least one extractor beyond counting.
    pub parsed: u64,
    /// Files among `parsed` whose syntax tree holds error nodes. Their
    /// measurements cover the parts that did parse. A subset of `parsed`, not
    /// a gap: it does not make a scan partial.
    pub files_with_syntax_errors: u64,
    /// Read and counted (lines, encoding), but no extractor parsed it.
    pub counted_only: u64,
    pub skipped: BTreeMap<SkipReason, u64>,
    pub failed: BTreeMap<FailureKind, u64>,
    /// Directories that could not be listed. Their contents are unknown, so
    /// they are counted here and in no per-file field.
    pub unreadable_directories: u64,
    /// First-party files, not matched by a `.gitignore`, that failed or were
    /// skipped as `oversized`. A subset of `failed` and `skipped.oversized`.
    /// Non-zero (or non-zero `unreadable_directories`) means partial coverage.
    pub incomplete_first_party: u64,
    /// Files with no recognized language, by extension. Only well-known
    /// extensions appear by name; see `ExtensionToken`.
    pub unknown_extensions: BTreeMap<ExtensionToken, u64>,
    /// One record per file. Empty in `aggregate`.
    pub files: Vec<FileCoverage>,
    /// What the git history walk saw. See `git`.
    pub git: GitCoverage,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FileCoverage {
    pub id: Ident,
    #[serde(flatten)]
    pub status: FileStatus,
    /// Present and true when the file parsed but with error nodes in its
    /// syntax tree. Left out otherwise.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schemars(default)]
    pub syntax_errors: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum FileStatus {
    Parsed,
    CountedOnly,
    Skipped { reason: SkipReason },
    Failed { error: FailureKind },
}

/// Files, line counts, encodings and origin. Counts in `totals` and
/// `languages` cover first-party files only; generated and vendored files are
/// counted in their own buckets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Inventory {
    /// One identifier per scan root, in command-line order. Empty in `aggregate`.
    pub roots: Vec<Ident>,
    /// First-party files with a recognized language and readable text.
    pub totals: LineCounts,
    /// First-party counts keyed by language name, sorted by name.
    pub languages: BTreeMap<LanguageKey, LineCounts>,
    /// Generated files with a recognized language and readable text.
    pub generated: LineCounts,
    /// Vendored files with a recognized language and readable text.
    pub vendored: LineCounts,
    /// All files, skipped ones included, by origin.
    pub origins: BTreeMap<Origin, u64>,
    /// Readable text files by detected encoding.
    pub encodings: BTreeMap<Encoding, u64>,
    /// Readable text files by line ending style.
    pub line_endings: BTreeMap<LineEnding, u64>,
    /// First-party readable text files with no recognized language.
    pub unrecognized_files: u64,
    /// Files matched by a `.gitignore`. They are counted like any other file.
    pub gitignored_files: u64,
    /// One record per file. Empty in `aggregate`.
    pub files: Vec<FileFacts>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FileFacts {
    pub id: Ident,
    pub language: Option<LanguageKey>,
    pub origin: Origin,
    pub gitignored: bool,
    pub size_bytes: u64,
    /// `None` when the file was not read.
    pub encoding: Option<Encoding>,
    pub line_endings: Option<LineEnding>,
    pub lines: Option<Lines>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Lines {
    pub code: u64,
    pub comments: u64,
    pub blanks: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LineCounts {
    pub files: u64,
    pub code: u64,
    pub comments: u64,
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
    pub tokenizer: Tokenizer,
    pub totals: TokenCounts,
    pub languages: BTreeMap<LanguageKey, TokenCounts>,
    pub generated: TokenCounts,
    pub vendored: TokenCounts,
    /// One record per readable text file. Empty in `aggregate`.
    pub files: Vec<FileTokens>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tokenizer {
    /// OpenAI's `o200k_base` byte-pair encoding.
    #[default]
    O200kBase,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TokenCounts {
    pub files: u64,
    pub tokens: u64,
    pub chars: u64,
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

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FileTokens {
    pub id: Ident,
    pub tokens: u64,
    pub chars: u64,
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
    pub languages: BTreeMap<LanguageKey, LanguageMetrics>,
    pub functions: Vec<FunctionRecord>,
    pub types: Vec<TypeRecord>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct LanguageMetrics {
    /// Files parsed for this language.
    pub files: u64,
    pub functions: FunctionStats,
    pub types: TypeStats,
}

/// Distributions over every function of one language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct FunctionStats {
    pub count: u64,
    pub length_lines: Distribution,
    pub parameters: Distribution,
    pub cyclomatic: Distribution,
    pub cognitive: Distribution,
    pub max_nesting: Distribution,
    pub halstead: HalsteadStats,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct HalsteadStats {
    pub distinct_operators: Distribution,
    pub distinct_operands: Distribution,
    pub total_operators: Distribution,
    pub total_operands: Distribution,
}

/// Distributions over every type of one language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct TypeStats {
    pub count: u64,
    pub length_lines: Distribution,
    pub methods: Distribution,
    pub fields: Distribution,
}

/// Summary of a list of non-negative integers. Percentiles use the
/// nearest-rank method, so each is a value that occurs in the list. All zero
/// when `count` is zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Distribution {
    pub count: u64,
    pub sum: u64,
    pub min: u64,
    pub max: u64,
    pub p50: u64,
    pub p90: u64,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FunctionKind {
    /// A function declared in a type, operators and destructors included.
    Method,
    Constructor,
    /// A function that belongs to no type: a JS/TS function or bound arrow
    /// function, or a C# local function.
    Function,
    /// A C# property, indexer or event accessor with a body, or a JS/TS
    /// `get` or `set` method.
    Accessor,
}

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

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FunctionRecord {
    pub id: Ident,
    /// The file holding the function.
    pub file: Ident,
    pub kind: FunctionKind,
    /// Lines from the first line of the declaration to its last.
    pub length_lines: u64,
    pub parameters: u64,
    pub cyclomatic: u64,
    pub cognitive: u64,
    pub max_nesting: u64,
    pub halstead: Halstead,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct TypeRecord {
    pub id: Ident,
    pub file: Ident,
    pub kind: TypeKind,
    pub length_lines: u64,
    pub methods: u64,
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
    pub languages: BTreeMap<LanguageKey, LanguageGraph>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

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

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct GraphNode {
    pub id: Ident,
    pub kind: NodeKind,
    pub language: LanguageKey,
    /// The node that holds this one: a file's package, a type's file. `None`
    /// for packages and external targets.
    pub parent: Option<Ident>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct GraphEdge {
    pub from: Ident,
    /// `None` when the target is unresolved: there is no node to point at.
    pub to: Option<Ident>,
    pub kind: EdgeKind,
    pub status: ResolutionStatus,
}

/// Counts of edges by resolution status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct StatusCounts {
    pub internal: u64,
    pub external: u64,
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct EdgeSummary {
    pub total: u64,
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
    pub edges: EdgeSummary,
    pub file_level: LevelStats,
    pub package_level: LevelStats,
}

/// Degree and cycle statistics of one level of the graph.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct LevelStats {
    pub nodes: u64,
    /// Distinct edges between distinct nodes.
    pub edges: u64,
    /// Edges leaving each node, over every node of the level.
    pub out_degree: Distribution,
    /// Edges entering each node, over every node of the level.
    pub in_degree: Distribution,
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
