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
//! its own summary, and unit identifiers carry the language name.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use tokei::LanguageType;

use crate::extract::{
    Depth, EntityKind, Extractor, Failure, FileInput, Ident, PathOrder, Scan, ScanEntityKind,
};
use crate::report::{
    EdgeKind, EdgeSummary, GraphEdge, GraphNode, LanguageGraph, LanguageKey, NodeKind, Origin,
    ResolutionStatus, Sections,
};

mod java;
mod stats;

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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// `(file, type)` indexes into the language's files and their types.
    Type(usize, usize),
    /// A unit the scan declares.
    Unit(String),
}

/// A language's reader and resolver.
pub(super) trait Language: Sync {
    /// `None` when the parser gives up on the file.
    fn facts(&self, text: &str) -> Option<Facts>;
    /// `from` is the index of the referencing file in the index's files.
    fn resolve(&self, index: &Index<'_>, from: usize, usage: &Use) -> Resolution;
}

fn language_for(language: LanguageType) -> Option<&'static dyn Language> {
    match language {
        LanguageType::Java => Some(&java::Java),
        _ => None,
    }
}

/// What one file contributes.
pub struct FileGraph {
    file: Option<Ident>,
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
}

impl<'a> Index<'a> {
    fn new(files: &'a [FileGraph]) -> Self {
        let mut types: HashMap<(&str, &str), Vec<(usize, usize)>> = HashMap::new();
        let mut units = HashSet::new();
        for (f, file) in files.iter().enumerate() {
            units.insert(file.facts.unit.as_str());
            for (t, name) in file.facts.types.iter().enumerate() {
                types
                    .entry((file.facts.unit.as_str(), name.as_str()))
                    .or_default()
                    .push((f, t));
            }
        }
        for declarations in types.values_mut() {
            declarations.sort_by_key(|&(f, t)| (files[f].order, files[f].root, f, t));
        }
        Self {
            files,
            types,
            units,
        }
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
    type Partial = FileGraph;

    fn name(&self) -> &'static str {
        "graph"
    }

    fn depth(&self) -> Depth {
        Depth::Parses
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.text().is_some()
            && file.origin() == Origin::FirstParty
            && file.language().and_then(language_for).is_some()
    }

    fn extract(&self, file: &FileInput) -> Result<FileGraph, Failure> {
        let language = file.language().ok_or_else(Failure::internal)?;
        let reader = language_for(language).ok_or_else(Failure::internal)?;
        let text = file.text().ok_or_else(Failure::internal)?;
        let facts = reader.facts(text).ok_or_else(Failure::parse)?;
        let type_ids = facts
            .types
            .iter()
            .map(|name| file.entity_id(EntityKind::Type, name))
            .collect();
        Ok(FileGraph {
            file: file.id().cloned(),
            language,
            root: file.root_index(),
            order: file.path_order(),
            facts,
            type_ids,
        })
    }

    fn has_syntax_errors(&self, partial: &FileGraph) -> bool {
        partial.facts.syntax_errors
    }

    fn finish(&self, partials: Vec<FileGraph>, scan: &Scan, report: &mut Sections) {
        let mut by_language: BTreeMap<LanguageKey, Vec<FileGraph>> = BTreeMap::new();
        for partial in partials {
            by_language
                .entry(partial.language.into())
                .or_default()
                .push(partial);
        }
        for (key, files) in by_language {
            let reader = language_for(files[0].language).expect("partials are of read languages");
            let built = Built::new(reader, key, &files, scan);
            report.graph.languages.insert(key, built.summary);
            report.graph.nodes.extend(built.nodes);
            report.graph.edges.extend(built.edges);
        }
    }
}

/// One language's nodes, edges and summary.
struct Built {
    nodes: Vec<GraphNode>,
    edges: Vec<GraphEdge>,
    summary: LanguageGraph,
}

impl Built {
    fn new(reader: &dyn Language, language: LanguageKey, files: &[FileGraph], scan: &Scan) -> Self {
        let index = Index::new(files);
        let unit_id =
            |kind, unit: &str| scan.entity_id(kind, &format!("{}:{unit}", language.name()));

        let units: BTreeSet<&str> = files.iter().map(|f| f.facts.unit.as_str()).collect();
        let unit_number: HashMap<&str, usize> =
            units.iter().enumerate().map(|(i, u)| (*u, i)).collect();
        let mut externals: BTreeSet<&str> = BTreeSet::new();
        let mut edges = Vec::new();
        let mut edge_summary = EdgeSummary::default();
        // The internal graphs, collapsed to distinct edges between distinct nodes.
        let mut file_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut unit_edges: BTreeSet<(usize, usize)> = BTreeSet::new();

        let resolutions: Vec<Vec<Resolution>> = files
            .iter()
            .enumerate()
            .map(|(f, file)| {
                file.facts
                    .uses
                    .iter()
                    .map(|usage| reader.resolve(&index, f, usage))
                    .collect()
            })
            .collect();

        for (f, file) in files.iter().enumerate() {
            for (usage, resolution) in file.facts.uses.iter().zip(&resolutions[f]) {
                let status = match resolution {
                    Resolution::Internal(_) => ResolutionStatus::Internal,
                    Resolution::External(_) => ResolutionStatus::External,
                    Resolution::Unresolved => ResolutionStatus::Unresolved,
                };
                edge_summary.total += 1;
                edge_summary.by_status.add(status);
                edge_summary
                    .by_kind
                    .entry(usage.kind)
                    .or_default()
                    .add(status);

                let source_unit = unit_number[file.facts.unit.as_str()];
                let target_unit = match resolution {
                    Resolution::Internal(Target::Type(tf, _)) => {
                        if *tf != f {
                            file_edges.insert((f, *tf));
                        }
                        unit_number.get(files[*tf].facts.unit.as_str())
                    }
                    Resolution::Internal(Target::Unit(unit)) => unit_number.get(unit.as_str()),
                    Resolution::External(unit) => {
                        externals.insert(unit);
                        None
                    }
                    Resolution::Unresolved => None,
                };
                if let Some(&target) = target_unit {
                    if target != source_unit {
                        unit_edges.insert((source_unit, target));
                    }
                }

                let from = match usage.from {
                    Some(t) => file.type_ids[t].clone(),
                    None => file.file.clone(),
                };
                // `Some(None)` is an unresolved target; a missing identifier
                // (`aggregate`) leaves no record at all.
                let to = match resolution {
                    Resolution::Unresolved => Some(None),
                    Resolution::Internal(Target::Type(tf, tt)) => {
                        files[*tf].type_ids[*tt].clone().map(Some)
                    }
                    Resolution::Internal(Target::Unit(unit)) => {
                        unit_id(ScanEntityKind::Package, unit).map(Some)
                    }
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

        let mut nodes = Vec::new();
        for file in files {
            if let Some(id) = file.file.clone() {
                nodes.push(GraphNode {
                    id,
                    kind: NodeKind::File,
                    language,
                    parent: unit_id(ScanEntityKind::Package, &file.facts.unit),
                });
            }
        }
        for file in files {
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
            (NodeKind::File, files.len()),
            (
                NodeKind::Type,
                files.iter().map(|f| f.facts.types.len()).sum(),
            ),
            (NodeKind::Package, units.len()),
            (NodeKind::External, externals.len()),
        ];
        let summary = LanguageGraph {
            files: files.len() as u64,
            nodes: counts
                .into_iter()
                .filter(|(_, n)| *n > 0)
                .map(|(kind, n)| (kind, n as u64))
                .collect(),
            edges: edge_summary,
            file_level: stats::level(files.len(), &file_edges),
            package_level: stats::level(units.len(), &unit_edges),
        };
        Self {
            nodes,
            edges,
            summary,
        }
    }
}
