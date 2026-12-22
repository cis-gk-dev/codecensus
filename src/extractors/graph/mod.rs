//! Graph extractor: the dependency graph of the scanned code.
//!
//! Nodes are files, types and packages (plus external dependency targets);
//! edges are imports, inheritance and statically declared injection, each with
//! a resolution status. The types in `report::Graph` document the output.
//!
//! The split every language follows:
//!
//! - A language (`java.rs`) implements [`Language`]. Per file it reads syntax
//!   into language-neutral [`Facts`]: the unit it declares (package or
//!   namespace), the types it declares, and every [`Use`] it makes of a name.
//!   Names stay inside the partial; they never reach the Report.
//! - Once every file is read, `finish` builds an [`Index`] of what the scan
//!   declares and asks the language to resolve each `Use` against it. A
//!   language owns its resolution rules and no more: resolution is by unit and
//!   type name, never by file path.
//! - This module owns the rest: node and edge records, identifiers (files and
//!   types from the engine's per-file minter, units and external targets from
//!   `Scan::entity_id`), the edge summaries and the level statistics
//!   (`stats.rs`).
//!
//! To add a language: implement [`Language`] and list it in [`language_for`].
//! Nothing else changes. Languages are kept apart: each gets its own index and
//! its own summary, and unit identifiers carry the language name. JavaScript,
//! JSX, TypeScript and TSX are one language here, because modules import each
//! other across the four.
//!
//! Languages whose imports name files (JavaScript, and PHP `include`) cannot
//! name a target by unit and type. They ask the engine for the file a literal
//! path names (`FileInput::resolve_relative`) while reading, keep the opaque
//! [`FileKey`] in the [`Reference`], and the index maps keys back to files.
//! Path-alias configuration (`tsconfig.json`, `package.json`) is read by the
//! same extractor as its own kind of partial and handed to the resolver.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use tokei::LanguageType;

use crate::extract::{
    Depth, EntityKind, Extractor, Failure, FileInput, FileKey, Ident, PathOrder, Scan,
    ScanEntityKind,
};
use crate::extractors::component;
use crate::report::{
    EdgeKind, EdgeSummary, GraphEdge, GraphNode, LanguageGraph, LanguageKey, NodeKind, Origin,
    ResolutionStatus, Sections,
};

mod csharp;
mod dart;
mod java;
mod js;
mod js_config;
mod kotlin;
pub(in crate::extractors) mod php;
mod python;
mod rust;
mod stats;
mod swift;

#[cfg(test)]
mod tests;

pub struct GraphExtractor;

/// How a `Use` names its target, as written in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Reference {
    /// A fully qualified name, as in a single-type import.
    Path(String),
    /// A fully qualified name whose last segment is a member of the named
    /// type, as in a static import.
    StaticMember(String),
    /// A unit or type whose members are all imported (`.*`).
    Wildcard(String),
    /// A name in type position: simple (`Base`) or qualified (`Outer.Inner`).
    Name(String),
    /// A namespace alias or type alias: `using A = X.Y;`, `use X\Y as A;`.
    /// Resolves like the target; also makes `A` a name for it.
    Alias(String, String),
    /// A directive that applies to every file of the same root (`global using`).
    Global(Box<Reference>),
    /// A file the extractor already found by a literal path.
    File(FileKey),
    /// A specifier that names a package or an alias, not a path: JavaScript
    /// `import 'react'`, `import '@app/x'`.
    Specifier(String),
    /// A path that is not a literal, or a literal that names no file of the
    /// scan: never evaluated, always unresolved.
    Opaque,
    /// A member of a module: the type `name` it declares, or its default
    /// export when `None`. Resolves to the module's file when it declares no
    /// such type.
    Member(Box<Reference>, Option<String>),
    /// A type named in a position that injects it (a constructor parameter).
    /// Counts only when it names an interface the scan declares.
    Injected(String),
    /// A Dart `import`, `export`, `part` or `part of` directive and the names
    /// it brings into scope.
    Directive(Box<dart::Directive>),
    /// A Rust `use` leaf or `extern crate`, as a path from its module.
    Rust(Box<rust::UsePath>),
}

/// One reference from a file, or from a type in it, to a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Use {
    /// Index into [`Facts::types`] of the declaring type; `None` for the file.
    pub from: Option<usize>,
    pub kind: EdgeKind,
    pub reference: Reference,
}

/// What a language reads from one file.
#[derive(Debug, Default)]
pub(super) struct Facts {
    /// The package or namespace the file declares. Empty for none.
    pub unit: String,
    /// Types declared in the file, named by their path within it
    /// (`Outer.Inner`), in source order. The name is also the metrics
    /// extractor's name for the type, so their identifiers agree.
    pub types: Vec<String>,
    pub uses: Vec<Use>,
    /// Parallel to `types`: declared as an interface. May be shorter.
    pub interfaces: Vec<bool>,
    /// Configuration files that govern this file, nearest first.
    pub configs: Vec<FileKey>,
    /// The module declarations and names of a Rust file.
    pub rust: Option<rust::Layout>,
    pub syntax_errors: bool,
}

/// What a `Use` resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Resolution {
    /// A type or unit the scan declares.
    Internal(Target),
    /// Outside the scan, in the named unit.
    External(String),
    Unresolved,
    /// Not a dependency the graph records: an existing file that is not code
    /// the scan reads (a stylesheet, a JSON file), or an injected type that is
    /// not an interface of the scan.
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// A file, for languages whose imports name modules.
    File(usize),
    /// `(file, type)` indexes into the language's files and their types.
    Type(usize, usize),
    /// A unit the scan declares.
    Unit(String),
}

/// A language's reader and resolver.
pub(super) trait Language: Sync {
    /// `None` when the parser gives up on the file.
    fn facts(&self, file: &FileInput, text: &str) -> Option<Facts>;
    /// Whether files belong to a package or namespace node. JavaScript
    /// modules do not.
    fn declares_units(&self) -> bool {
        true
    }
    /// `from` is the index of the referencing file in the index's files.
    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution;
}

fn language_for(language: LanguageType) -> Option<&'static dyn Language> {
    match language {
        LanguageType::Java => Some(&java::Java),
        LanguageType::CSharp => Some(&csharp::CSharp),
        LanguageType::JavaScript
        | LanguageType::Jsx
        | LanguageType::TypeScript
        | LanguageType::Tsx => Some(&js::Js),
        LanguageType::Php => Some(&php::Php),
        LanguageType::Dart => Some(&dart::Dart),
        LanguageType::Kotlin => Some(&kotlin::Kotlin),
        LanguageType::Rust => Some(&rust::Rust),
        LanguageType::Python => Some(&python::Python),
        LanguageType::Swift => Some(&swift::Swift),
        _ => None,
    }
}

/// The language a file's graph is kept under, for a file the graph reads. The
/// JavaScript family is one, with the components that hold code of it.
fn graph_language(file: &FileInput) -> Option<LanguageType> {
    if component::holds_code(file) {
        return Some(LanguageType::JavaScript);
    }
    let language = file.language()?;
    language_for(language)?;
    Some(match language {
        LanguageType::Jsx | LanguageType::TypeScript | LanguageType::Tsx => {
            LanguageType::JavaScript
        }
        other => other,
    })
}

/// What one file contributes: code, or the configuration that resolves it.
pub enum Part {
    Source(FileGraph),
    Config(js_config::PathConfig),
    Pubspec(dart::Pubspec),
    Cargo(rust::CargoToml),
}

/// What one file contributes.
pub struct FileGraph {
    file: Option<Ident>,
    /// The engine's key for this file, for imports that name it.
    key: FileKey,
    language: LanguageType,
    /// The index of the file's root among the scan roots.
    root: usize,
    /// Where the file's path within its root sorts. Orders duplicate
    /// declarations; it is a rank, not the path.
    order: PathOrder,
    facts: Facts,
    /// One per entry of `facts.types`.
    type_ids: Vec<Option<Ident>>,
}

/// What the scan declares, for one language: the lookup a resolver uses.
pub(super) struct Index<'a> {
    files: &'a [FileGraph],
    /// Every declaration of a `(unit, type)`, best first: by path within the
    /// root, then root index.
    types: HashMap<(&'a str, &'a str), Vec<(usize, usize)>>,
    units: HashSet<&'a str>,
    by_key: HashMap<FileKey, usize>,
    /// The directives that apply to a whole root, by root index.
    globals: HashMap<usize, Vec<&'a Reference>>,
    configs: &'a HashMap<FileKey, js_config::PathConfig>,
    /// Workspace packages by name, best first.
    packages: HashMap<&'a str, Vec<&'a js_config::PathConfig>>,
    /// Dart packages by name, best first.
    pubspecs: HashMap<&'a str, Vec<&'a dart::Pubspec>>,
    /// The `Cargo.toml` files of the scan, for Rust.
    cargos: &'a HashMap<FileKey, rust::CargoToml>,
    rust_memo: rust::Memo,
}

impl<'a> Index<'a> {
    fn new(
        files: &'a [FileGraph],
        configs: &'a HashMap<FileKey, js_config::PathConfig>,
        pubspecs: &'a HashMap<FileKey, dart::Pubspec>,
        cargos: &'a HashMap<FileKey, rust::CargoToml>,
    ) -> Self {
        let mut types: HashMap<(&str, &str), Vec<(usize, usize)>> = HashMap::new();
        let mut units = HashSet::new();
        let mut by_key = HashMap::new();
        let mut globals: HashMap<usize, Vec<&Reference>> = HashMap::new();
        for (f, file) in files.iter().enumerate() {
            by_key.insert(file.key, f);
            for usage in &file.facts.uses {
                if matches!(usage.reference, Reference::Global(_)) {
                    globals.entry(file.root).or_default().push(&usage.reference);
                }
            }
            units.insert(file.facts.unit.as_str());
            for (t, name) in file.facts.types.iter().enumerate() {
                types
                    .entry((file.facts.unit.as_str(), name.as_str()))
                    .or_default()
                    .push((f, t));
            }
        }
        let mut packages: HashMap<&str, Vec<&js_config::PathConfig>> = HashMap::new();
        for config in configs.values() {
            if let Some(name) = config.name() {
                packages.entry(name).or_default().push(config);
            }
        }
        for found in packages.values_mut() {
            found.sort_by_key(|c| c.rank());
        }
        let mut by_name: HashMap<&str, Vec<&dart::Pubspec>> = HashMap::new();
        for pubspec in pubspecs.values() {
            if let Some(name) = pubspec.name() {
                by_name.entry(name).or_default().push(pubspec);
            }
        }
        for found in by_name.values_mut() {
            found.sort_by_key(|p| p.rank());
        }
        for declarations in types.values_mut() {
            declarations.sort_by_key(|&(f, t)| (files[f].order, files[f].root, f, t));
        }
        Self {
            files,
            types,
            units,
            by_key,
            globals,
            configs,
            packages,
            pubspecs: by_name,
            cargos,
            rust_memo: rust::Memo::new(),
        }
    }

    /// The module tree of the Rust files, built on first use.
    fn rust_tree(&self) -> &rust::Tree {
        rust::tree_of(&self.rust_memo, self)
    }

    /// The Dart package called `name`, as file `from` sees it: the one in its
    /// own root, else the first by path within its root and root index.
    pub(super) fn pubspec(&self, from: usize, name: &str) -> Option<&'a dart::Pubspec> {
        let all = self.pubspecs.get(name)?;
        let root = self.files[from].root;
        all.iter()
            .find(|p| p.root() == root)
            .or_else(|| all.first())
            .copied()
    }

    /// The file the engine's `key` names, when it is a file of this language.
    pub(super) fn file_of(&self, key: FileKey) -> Option<usize> {
        self.by_key.get(&key).copied()
    }

    /// The configuration file `key` names.
    pub(super) fn config(&self, key: FileKey) -> Option<&'a js_config::PathConfig> {
        self.configs.get(&key)
    }

    /// The workspace package called `name`, as file `from` sees it: the one in
    /// its own root, else the first by path within its root and root index.
    pub(super) fn package(&self, from: usize, name: &str) -> Option<&'a js_config::PathConfig> {
        let all = self.packages.get(name)?;
        let root = self.files[from].root;
        all.iter()
            .find(|c| c.root() == root)
            .or_else(|| all.first())
            .copied()
    }

    /// The `global` directives of every file under `root`.
    pub(super) fn globals(&self, root: usize) -> &[&'a Reference] {
        self.globals.get(&root).map_or(&[], Vec::as_slice)
    }

    /// The root the file is under.
    pub(super) fn root_of(&self, file: usize) -> usize {
        self.files[file].root
    }

    /// The type at `(file, ty)` is declared as an interface.
    pub(super) fn is_interface(&self, file: usize, ty: usize) -> bool {
        self.files[file]
            .facts
            .interfaces
            .get(ty)
            .copied()
            .unwrap_or(false)
    }

    /// The type named `name` (path within its file) in `unit`, as file `from`
    /// sees it. Of several declarations, the one in `from`'s root wins, then
    /// the first by path within its root and root index.
    pub(super) fn find(&self, from: usize, unit: &str, name: &str) -> Option<(usize, usize)> {
        let all = self.types.get(&(unit, name))?;
        let root = self.files[from].root;
        all.iter()
            .find(|&&(f, _)| self.files[f].root == root)
            .or_else(|| all.first())
            .copied()
    }

    /// Like [`Index::find`], but a declaration in file `home` wins over any other.
    pub(super) fn find_in(
        &self,
        home: usize,
        from: usize,
        unit: &str,
        name: &str,
    ) -> Option<(usize, usize)> {
        let facts = &self.files[home].facts;
        match facts.types.iter().position(|t| t == name) {
            Some(t) if facts.unit == unit => Some((home, t)),
            _ => self.find(from, unit, name),
        }
    }

    /// What the file at `file` declares and uses.
    pub(super) fn facts(&self, file: usize) -> &'a Facts {
        &self.files[file].facts
    }

    /// Some file in the scan declares this unit.
    pub(super) fn has_unit(&self, unit: &str) -> bool {
        self.units.contains(unit)
    }

    /// The unit and name of a type `find` returned.
    pub(super) fn type_at(&self, file: usize, ty: usize) -> (&'a str, &'a str) {
        let facts = &self.files[file].facts;
        (facts.unit.as_str(), facts.types[ty].as_str())
    }
}

impl Extractor for GraphExtractor {
    type Partial = Part;

    fn name(&self) -> &'static str {
        "graph"
    }

    fn depth(&self) -> Depth {
        Depth::Parses
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.text().is_some()
            && file.origin() == Origin::FirstParty
            && (graph_language(file).is_some()
                || js_config::is_config(file)
                || dart::is_pubspec(file)
                || rust::is_cargo(file))
    }

    fn extract(&self, file: &FileInput) -> Result<Part, Failure> {
        let text = file.text().ok_or_else(Failure::internal)?;
        let Some(language) = graph_language(file) else {
            if dart::is_pubspec(file) {
                return Ok(Part::Pubspec(dart::Pubspec::read(file, text)));
            }
            if rust::is_cargo(file) {
                return Ok(Part::Cargo(rust::CargoToml::read(file, text)));
            }
            return Ok(Part::Config(js_config::PathConfig::read(file, text)));
        };
        let reader = language_for(language).ok_or_else(Failure::internal)?;
        let facts = reader.facts(file, text).ok_or_else(Failure::parse)?;
        let type_ids = facts
            .types
            .iter()
            .map(|name| file.entity_id(EntityKind::Type, name))
            .collect();
        Ok(Part::Source(FileGraph {
            file: file.id().cloned(),
            key: file.key(),
            language,
            root: file.root_index(),
            order: file.path_order(),
            facts,
            type_ids,
        }))
    }

    fn has_syntax_errors(&self, partial: &Part) -> bool {
        matches!(partial, Part::Source(f) if f.facts.syntax_errors)
    }

    fn finish(&self, partials: Vec<Part>, scan: &Scan, report: &mut Sections) {
        let mut by_language: BTreeMap<LanguageKey, Vec<FileGraph>> = BTreeMap::new();
        let mut configs = HashMap::new();
        let mut pubspecs = HashMap::new();
        let mut cargos = HashMap::new();
        for partial in partials {
            match partial {
                Part::Source(file) => by_language
                    .entry(file.language.into())
                    .or_default()
                    .push(file),
                Part::Config(config) => {
                    configs.insert(config.key(), config);
                }
                Part::Pubspec(pubspec) => {
                    pubspecs.insert(pubspec.key(), pubspec);
                }
                Part::Cargo(cargo) => {
                    cargos.insert(cargo.key(), cargo);
                }
            }
        }
        // Java and Kotlin share their packages, so one index holds both and
        // each still gets its own graph.
        let jvm_keys = [LanguageType::Java, LanguageType::Kotlin].map(LanguageKey::from);
        let mut jvm = Vec::new();
        for key in jvm_keys {
            jvm.extend(by_language.remove(&key).unwrap_or_default());
        }
        let mut scopes: Vec<Vec<FileGraph>> = by_language.into_values().collect();
        if !jvm.is_empty() {
            scopes.push(jvm);
        }
        scopes.sort_by_key(|files| files.iter().map(|f| LanguageKey::from(f.language)).min());
        for files in scopes {
            let mut languages: Vec<LanguageType> = files.iter().map(|f| f.language).collect();
            languages.sort_by_key(|l| LanguageKey::from(*l));
            languages.dedup();
            for language in languages {
                let own: Vec<usize> = (0..files.len())
                    .filter(|&f| files[f].language == language)
                    .collect();
                let reader = language_for(language).expect("partials are of read languages");
                let key = LanguageKey::from(language);
                let built = Built::new(
                    reader,
                    key,
                    &files,
                    &own,
                    Sidecars {
                        configs: &configs,
                        pubspecs: &pubspecs,
                        cargos: &cargos,
                    },
                    scan,
                );
                report.graph.languages.insert(key, built.summary);
                report.graph.nodes.extend(built.nodes);
                report.graph.edges.extend(built.edges);
            }
        }
    }
}

/// The configuration files that resolve each language's paths.
struct Sidecars<'a> {
    configs: &'a HashMap<FileKey, js_config::PathConfig>,
    pubspecs: &'a HashMap<FileKey, dart::Pubspec>,
    cargos: &'a HashMap<FileKey, rust::CargoToml>,
}

/// One language's nodes, edges and summary.
///
/// `files` is what the index holds and `own` the positions in it of the files
/// this language's graph is made of. They differ for Java and Kotlin, which
/// resolve names against each other's files.
struct Built {
    nodes: Vec<GraphNode>,
    edges: Vec<GraphEdge>,
    summary: LanguageGraph,
}

impl Built {
    fn new(
        reader: &dyn Language,
        language: LanguageKey,
        files: &[FileGraph],
        own: &[usize],
        sidecars: Sidecars<'_>,
        scan: &Scan,
    ) -> Self {
        let index = Index::new(files, sidecars.configs, sidecars.pubspecs, sidecars.cargos);
        let has_units = reader.declares_units();
        let unit_id =
            |kind, unit: &str| scan.entity_id(kind, &format!("{}:{unit}", language.name()));
        // A unit only the other language declares is that language's node.
        // Built once: wildcard imports ask for it per import.
        let mut unit_owner: HashMap<&str, LanguageKey> = HashMap::new();
        for f in files {
            unit_owner
                .entry(f.facts.unit.as_str())
                .or_insert_with(|| LanguageKey::from(f.language));
        }
        for &f in own {
            unit_owner.insert(files[f].facts.unit.as_str(), language);
        }
        let target_unit_id = |unit: &str| {
            let owner = unit_owner.get(unit).copied().unwrap_or(language);
            scan.entity_id(ScanEntityKind::Package, &format!("{}:{unit}", owner.name()))
        };

        let units: BTreeSet<&str> = own
            .iter()
            .map(|&f| &files[f])
            .filter(|_| has_units)
            .map(|f| f.facts.unit.as_str())
            .collect();
        let own_number: HashMap<usize, usize> =
            own.iter().enumerate().map(|(n, &f)| (f, n)).collect();
        let unit_number: HashMap<&str, usize> =
            units.iter().enumerate().map(|(i, u)| (*u, i)).collect();
        let mut externals: BTreeSet<&str> = BTreeSet::new();
        let mut edges = Vec::new();
        let mut edge_summary = EdgeSummary::default();
        // The internal graphs, collapsed to distinct edges between distinct nodes.
        let mut file_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut unit_edges: BTreeSet<(usize, usize)> = BTreeSet::new();

        let resolutions: Vec<Vec<Resolution>> = own
            .iter()
            .map(|&f| {
                files[f]
                    .facts
                    .uses
                    .iter()
                    .map(|usage| reader.resolve(&index, f, usage))
                    .collect()
            })
            .collect();

        for (n, &f) in own.iter().enumerate() {
            let file = &files[f];
            for (usage, resolution) in file.facts.uses.iter().zip(&resolutions[n]) {
                let status = match resolution {
                    Resolution::Internal(_) => ResolutionStatus::Internal,
                    Resolution::External(_) => ResolutionStatus::External,
                    Resolution::Unresolved => ResolutionStatus::Unresolved,
                    Resolution::Skip => continue,
                };
                edge_summary.total += 1;
                edge_summary.by_status.add(status);
                edge_summary
                    .by_kind
                    .entry(usage.kind)
                    .or_default()
                    .add(status);

                let source_unit = unit_number.get(file.facts.unit.as_str()).copied();
                let target_unit = match resolution {
                    Resolution::Internal(Target::Type(tf, _) | Target::File(tf)) => {
                        if let Some(&target) = own_number.get(tf).filter(|&&t| t != n) {
                            file_edges.insert((n, target));
                        }
                        unit_number.get(files[*tf].facts.unit.as_str())
                    }
                    Resolution::Internal(Target::Unit(unit)) => unit_number.get(unit.as_str()),
                    Resolution::External(unit) => {
                        externals.insert(unit);
                        None
                    }
                    Resolution::Unresolved | Resolution::Skip => None,
                };
                if let (Some(source), Some(&target)) = (source_unit, target_unit) {
                    if target != source {
                        unit_edges.insert((source, target));
                    }
                }

                let from = match usage.from {
                    Some(t) => file.type_ids[t].clone(),
                    None => file.file.clone(),
                };
                // `Some(None)` is an unresolved target; a missing identifier
                // (`aggregate`) leaves no record at all.
                let to = match resolution {
                    Resolution::Unresolved | Resolution::Skip => Some(None),
                    Resolution::Internal(Target::Type(tf, tt)) => {
                        files[*tf].type_ids[*tt].clone().map(Some)
                    }
                    Resolution::Internal(Target::File(tf)) => files[*tf].file.clone().map(Some),
                    Resolution::Internal(Target::Unit(unit)) => target_unit_id(unit).map(Some),
                    Resolution::External(unit) => unit_id(ScanEntityKind::External, unit).map(Some),
                };
                if let (Some(from), Some(to)) = (from, to) {
                    edges.push(GraphEdge {
                        from,
                        to,
                        kind: usage.kind,
                        status,
                    });
                }
            }
        }

        let own_files: Vec<&FileGraph> = own.iter().map(|&f| &files[f]).collect();
        let mut nodes = Vec::new();
        for file in &own_files {
            if let Some(id) = file.file.clone() {
                nodes.push(GraphNode {
                    id,
                    kind: NodeKind::File,
                    language,
                    parent: has_units
                        .then(|| unit_id(ScanEntityKind::Package, &file.facts.unit))
                        .flatten(),
                });
            }
        }
        for file in &own_files {
            for id in file.type_ids.iter().flatten() {
                nodes.push(GraphNode {
                    id: id.clone(),
                    kind: NodeKind::Type,
                    language,
                    parent: file.file.clone(),
                });
            }
        }
        // Sorted by identifier, not by name: in `hashed` the order of the names
        // must not show.
        for (kind, names) in [
            (NodeKind::Package, &units),
            (NodeKind::External, &externals),
        ] {
            let entity = if kind == NodeKind::Package {
                ScanEntityKind::Package
            } else {
                ScanEntityKind::External
            };
            let mut ids: Vec<Ident> = names.iter().filter_map(|n| unit_id(entity, n)).collect();
            ids.sort();
            nodes.extend(ids.into_iter().map(|id| GraphNode {
                id,
                kind,
                language,
                parent: None,
            }));
        }

        let counts = [
            (NodeKind::File, own_files.len()),
            (
                NodeKind::Type,
                own_files.iter().map(|f| f.facts.types.len()).sum(),
            ),
            (NodeKind::Package, units.len()),
            (NodeKind::External, externals.len()),
        ];
        let summary = LanguageGraph {
            files: own_files.len() as u64,
            nodes: counts
                .into_iter()
                .filter(|(_, n)| *n > 0)
                .map(|(kind, n)| (kind, n as u64))
                .collect(),
            edges: edge_summary,
            file_level: stats::level(own_files.len(), &file_edges),
            package_level: stats::level(units.len(), &unit_edges),
        };
        Self {
            nodes,
            edges,
            summary,
        }
    }
}
