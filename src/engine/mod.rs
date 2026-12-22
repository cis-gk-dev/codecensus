//! The scan engine: the only code that touches the file system or mints
//! identifiers.
//!
//! One pass, in four steps:
//!
//! 1. `walk`: list every entry under the roots once, sorted.
//! 2. Per file, in parallel (rayon): read, decode, classify, build a
//!    [`FileInput`], run every extractor that wants it.
//! 3. Account for each file exactly once in the `coverage` section.
//! 4. Hand each extractor its partials in file order to fold into the Report.
//!
//! `rayon`'s ordered `collect` keeps file order, so the Report is the same on
//! every run. Memory stays bounded: a file's bytes and text are dropped as
//! soon as its extractors return; only the small partials are kept.
//!
//! The `engine` module is private to the crate and `FileInput`, `Identifiers`
//! and `ExtensionToken` can be built only from inside it. That is the privacy
//! boundary: extractors live outside it.

mod catalog;
mod catalog_advisory;
mod catalog_pkg;
mod classify;
pub mod coords;
mod decode;
mod git;
mod history_secrets;
pub mod input;
mod language_kind;
mod ownership;
pub mod privacy;
pub mod ranges;
pub mod vocab;
mod walk;

use std::any::Any;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rayon::prelude::*;
use tokei::{Config, LanguageType};

use crate::build_scope::{self, BuildScope};
use crate::extract::{Depth, Registry, Scan};
use crate::report::{FailureKind, FileCoverage, FileStatus, Report, SkipReason};
use decode::Decoded;
use input::{Content, FileInput, FileKey, FileTable, ScanMinter};
use privacy::{Identifiers, Privacy};
use vocab::{ExtensionToken, Origin};
use walk::{Entry, Kind, Root};

pub use git::GitOptions;

pub(crate) struct Settings {
    pub roots: Vec<PathBuf>,
    /// The `--out` directory. Left out of the walk when it is inside a root.
    pub out_dir: Option<PathBuf>,
    pub max_file_size: u64,
    pub git: GitOptions,
    /// Unix time the scan counts ages from.
    pub now_unix: i64,
    /// `--include` globs: when any is given, files matching none are excluded.
    pub include: Vec<String>,
    /// `--exclude` globs.
    pub exclude: Vec<String>,
    /// `--threads`: walker threads (the caller sizes the rayon pool).
    pub threads: Option<usize>,
    pub progress: Option<Arc<crate::scan::Progress>>,
}

type Partial = Option<Box<dyn Any + Send>>;

/// The outcome of one file: its coverage status and each extractor's partial.
struct Processed {
    id: Option<privacy::Ident>,
    status: FileStatus,
    /// A parsing extractor found error nodes in the file's syntax tree.
    syntax_errors: bool,
    /// First-party and not ignored: the files whose gaps matter.
    counts_toward_partial: bool,
    /// First-party readable text with no recognized language.
    unclassified_first_party: bool,
    /// First-party C# file outside a trusted explicit legacy compile list.
    unmatched_compile: bool,
    extension: ExtensionToken,
    /// The language of the file is not recognized.
    unknown_language: bool,
    /// One slot per extractor, in registry order.
    partials: Vec<Partial>,
}

pub(crate) fn run(
    settings: &Settings,
    privacy: Privacy,
    registry: &Registry,
    report: &mut Report,
) -> Result<(), String> {
    let ids = Arc::new(Identifiers::new(privacy));
    let roots = canonical_roots(&settings.roots)?;
    let exclude = settings.out_dir.as_deref().map(resolve_lenient);
    if let Some(out) = &exclude {
        refuse_foreign_output_inside_roots(out, &roots)?;
    }
    let walked = walk::walk(
        &roots,
        &walk::WalkOptions {
            exclude: exclude.as_deref(),
            include: &settings.include,
            exclude_globs: &settings.exclude,
            threads: settings.threads,
        },
    )?;
    if let Some(progress) = &settings.progress {
        progress.set_total(walked.entries.len() as u64);
    }
    let scope = compute_build_scope(&walked.entries, settings);

    let mut rels: Vec<String> = walked.entries.iter().map(|e| e.rel()).collect();
    rels.sort_unstable();
    rels.dedup();

    let mut table = FileTable::default();
    for (index, entry) in walked.entries.iter().enumerate() {
        table.insert(entry.root_index, entry.rel(), FileKey::new(index));
    }
    let table = Arc::new(table);

    // A file left out by `--include` / `--exclude` gets no history: its
    // changes count as changes to unscanned paths.
    let scanned: Vec<git::ScannedFile> = walked
        .entries
        .iter()
        .filter(|e| !e.excluded)
        .map(|e| git::ScannedFile {
            root_index: e.root_index,
            rel: e.rel(),
            size: e.size,
            read: e.kind == Kind::File && !e.gitignored && !e.nested,
        })
        .collect();
    let mut lookup = ScanLookup {
        rels: &rels,
        table: &table,
        scope: &scope,
        product_roots: vec![true; roots.len()],
    };
    lookup.product_roots = product_roots(&walked.entries, &ids, registry, &lookup);
    let extract = || -> Vec<Processed> {
        walked
            .entries
            .par_iter()
            .enumerate()
            .map(|(index, entry)| {
                let key = FileKey::new(index);
                let done = process(entry, key, settings, &ids, registry, &lookup);
                if let Some(progress) = &settings.progress {
                    progress.file_done();
                }
                done
            })
            .collect()
    };
    // History reading is one thread of mostly I/O, so it runs beside the
    // extractors instead of after them.
    let alias_path = settings.git.author_alias.as_deref();
    let alias = match alias_path {
        Some(path) if settings.git.enabled => git::load_alias(path)?,
        _ => git::Mailmap::default(),
    };
    let filters = roots
        .iter()
        .map(|root| walk::Filters::new(&root.path, &settings.include, &settings.exclude))
        .collect::<Result<Vec<_>, _>>()?;
    let (mut processed, history) = rayon::join(extract, || {
        git::collect(
            &roots,
            &filters,
            &scanned,
            &ids,
            &settings.git,
            settings.now_unix,
            &alias,
        )
    });

    account(report, &processed, &walked);
    let mut unmatched_compile_count = 0u64;
    let mut unmatched_compile_files = Vec::new();
    for file in &processed {
        if file.unmatched_compile {
            unmatched_compile_count += 1;
            if let Some(id) = &file.id {
                unmatched_compile_files.push(id.clone());
            }
        }
    }
    report.inventory.unmatched_compile_count = unmatched_compile_count;
    report.inventory.unmatched_compile_files = unmatched_compile_files;
    report.git = history.git;
    report.coverage.git = history.coverage;
    report.meta.source = history.source;

    let scan = Scan::new(
        ids.level(),
        roots
            .iter()
            .filter_map(|root| ids.root(root.index, &root_name(&root.path)))
            .collect(),
        ScanMinter::new(Arc::clone(&ids)),
    );
    for (slot, extractor) in registry.extractors().iter().enumerate() {
        let partials = processed
            .iter_mut()
            .filter_map(|p| p.partials[slot].take())
            .collect();
        extractor.finish(partials, &scan, &mut report.sections());
    }
    git::apply_secret_tracking(&history.membership, &mut report.secrets, &walked.entries);
    report.secrets.history = history.secrets.finish(&report.secrets.fingerprints);
    Ok(())
}

fn name_extension_is(name: &str, extension: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && ext.eq_ignore_ascii_case(extension))
}

/// Reads every `.csproj` entry before the parallel pass and builds the
/// conservative C# compile scope. Unreadable, symlinked, excluded, ignored or
/// oversized project files still act as a barrier for the files below them,
/// but contribute no exclusion.
fn compute_build_scope(entries: &[Entry], settings: &Settings) -> BuildScope {
    let mut directory_build = HashSet::new();
    for entry in entries {
        let name = entry.name.to_ascii_lowercase();
        if name == "directory.build.props" || name == "directory.build.targets" {
            directory_build.insert((entry.root_index, entry.rel().to_ascii_lowercase()));
        }
    }
    let has_directory_build = |entry: &Entry| -> bool {
        let names = ["directory.build.props", "directory.build.targets"];
        if names
            .iter()
            .any(|name| directory_build.contains(&(entry.root_index, (*name).to_string())))
        {
            return true;
        }
        (1..=entry.dirs.len()).any(|depth| {
            let prefix = entry.dirs[..depth].join("/").to_ascii_lowercase();
            names.iter().any(|name| {
                directory_build.contains(&(entry.root_index, format!("{prefix}/{name}")))
            })
        })
    };

    let mut scope = BuildScope::default();
    for entry in entries {
        if !name_extension_is(&entry.name, "csproj") {
            continue;
        }
        let dir = entry.dirs.join("/");
        let parsed = if entry.kind == Kind::File
            && !entry.excluded
            && !entry.gitignored
            && !entry.nested
            && entry.size <= settings.max_file_size
        {
            read_bounded(&entry.path, settings.max_file_size)
                .ok()
                .and_then(|bytes| match decode::decode(&bytes) {
                    Decoded::Text { text, .. } => Some(build_scope::parse_project(
                        &text,
                        &dir,
                        has_directory_build(entry),
                    )),
                    Decoded::Binary => None,
                })
        } else {
            None
        }
        .unwrap_or_else(build_scope::ParsedProject::open);
        scope.add_project(build_scope::Project {
            root_index: entry.root_index,
            dir,
            explicit: parsed.explicit,
            trusted: parsed.trusted,
        });
    }
    scope
}

fn canonical_roots(paths: &[PathBuf]) -> Result<Vec<Root>, String> {
    paths
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let path = path
                .canonicalize()
                .map_err(|e| format!("cannot open scan root {}: {e}", path.display()))?;
            Ok(Root { index, path })
        })
        .collect()
}

/// The walk leaves the `--out` directory out, so an existing directory of
/// source files there would silently vanish from the scan. A directory holding
/// previous reports and their temporary files supports retries. The same files
/// can also be in subdirectories from a previous `--per-root` scan.
fn refuse_foreign_output_inside_roots(out: &Path, roots: &[Root]) -> Result<(), String> {
    if !roots.iter().any(|root| out.starts_with(&root.path)) {
        return Ok(());
    }
    let Ok(entries) = fs::read_dir(out) else {
        return Ok(());
    };
    let foreign = entries.flatten().any(|entry| {
        let path = entry.path();
        match fs::symlink_metadata(&path).map(|m| m.file_type()) {
            Ok(t) if t.is_dir() => !holds_only_report_output(&path),
            Ok(t) if t.is_file() => !is_report_output(&entry.file_name()),
            _ => true,
        }
    });
    if foreign {
        return Err(format!(
            "--out {} is inside a scan root and already holds other files, which the scan would skip; choose an empty or new directory",
            out.display()
        ));
    }
    Ok(())
}

fn is_report_file(name: &std::ffi::OsStr) -> bool {
    name == crate::report::REPORT_FILE_NAME
        || name == crate::report::HTML_FILE_NAME
        || name == crate::report::SUMMARY_FILE_NAME
}

fn is_report_output(name: &std::ffi::OsStr) -> bool {
    use crate::report::{REPORT_TEMP_PREFIX, REPORT_TEMP_TOKEN_BYTES};

    if is_report_file(name) {
        return true;
    }
    let Some(name) = name.to_str() else {
        return false;
    };
    if let Some(token) = name.strip_prefix(REPORT_TEMP_PREFIX) {
        return token.len() == 2 * REPORT_TEMP_TOKEN_BYTES
            && token
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    }
    // Older versions used .<report name>.<PID>.tmp.
    name.strip_prefix('.')
        .and_then(|name| name.strip_suffix(".tmp"))
        .and_then(|name| name.rsplit_once('.'))
        .is_some_and(|(report, pid)| {
            is_report_file(report.as_ref())
                && pid.bytes().all(|b| b.is_ascii_digit())
                && !pid.starts_with('0')
                && pid.parse::<u32>().is_ok()
        })
}

fn holds_only_report_output(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().all(|e| {
                is_report_output(&e.file_name())
                    && fs::symlink_metadata(e.path()).is_ok_and(|m| m.file_type().is_file())
            })
        })
        .unwrap_or(false)
}

/// Checks `out` against every root, once, so a run can refuse before it
/// writes anything.
pub(crate) fn check_output_dir(out: &Path, roots: &[PathBuf]) -> Result<(), String> {
    let roots = canonical_roots(roots)?;
    refuse_foreign_output_inside_roots(&resolve_lenient(out), &roots)
}

fn root_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Canonical form of a path that may not exist yet: canonicalize the longest
/// existing ancestor and append the rest.
fn resolve_lenient(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut tail = Vec::new();
    let mut head = absolute.as_path();
    loop {
        if let Ok(canonical) = head.canonicalize() {
            return tail
                .iter()
                .rev()
                .fold(canonical, |acc, part| acc.join(part));
        }
        match (head.parent(), head.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_os_string());
                head = parent;
            }
            _ => return absolute,
        }
    }
}

/// How much of a file over the size limit is read, to tell a binary (no gap)
/// from text that the scan misses.
const PROBE_BYTES: u64 = decode::BINARY_PROBE as u64;

/// What reading one entry gave.
enum Fetched {
    Failed,
    Skipped(SkipReason),
    Text {
        encoding: vocab::Encoding,
        text: String,
    },
}

fn read(entry: &Entry, max_file_size: u64) -> Fetched {
    match entry.kind {
        _ if entry.excluded => Fetched::Skipped(SkipReason::Excluded),
        Kind::File if entry.gitignored => Fetched::Skipped(SkipReason::Gitignored),
        _ if entry.nested => Fetched::Skipped(SkipReason::NestedRepository),
        Kind::Symlink => Fetched::Skipped(SkipReason::Symlink),
        Kind::Special => Fetched::Skipped(SkipReason::Special),
        Kind::File if entry.size > max_file_size => match read_bounded(&entry.path, PROBE_BYTES) {
            Err(_) => Fetched::Failed,
            Ok(start) => Fetched::Skipped(match decode::decode(&start) {
                Decoded::Binary => SkipReason::Binary,
                Decoded::Text { .. } => SkipReason::Oversized,
            }),
        },
        Kind::File => match read_bounded(&entry.path, max_file_size) {
            Err(_) => Fetched::Failed,
            Ok(bytes) => match decode::decode(&bytes) {
                Decoded::Binary => Fetched::Skipped(SkipReason::Binary),
                Decoded::Text { encoding, text } => Fetched::Text { encoding, text },
            },
        },
    }
}

struct ScanLookup<'a> {
    rels: &'a [String],
    table: &'a Arc<FileTable>,
    scope: &'a BuildScope,
    /// Per root: whether it holds a program that `Registry::is_product` calls
    /// the product.
    product_roots: Vec<bool>,
}

/// Which roots hold a program outside their tool directories, from names
/// alone. See [`FileInput::root_has_product`].
fn product_roots(
    entries: &[Entry],
    ids: &Arc<Identifiers>,
    registry: &Registry,
    lookup: &ScanLookup<'_>,
) -> Vec<bool> {
    (0..lookup.product_roots.len())
        .map(|root| {
            entries.par_iter().enumerate().any(|(index, entry)| {
                entry.root_index == root
                    && entry.kind == Kind::File
                    && !(entry.gitignored || entry.nested || entry.excluded)
                    && registry.is_product(&unread(
                        entry,
                        FileKey::new(index),
                        language_for(entry),
                        ids,
                        lookup,
                    ))
            })
        })
        .collect()
}

/// The input of a file before its content is read.
fn unread(
    entry: &Entry,
    key: FileKey,
    language: Option<LanguageType>,
    ids: &Arc<Identifiers>,
    lookup: &ScanLookup<'_>,
) -> FileInput {
    let rel = entry.rel();
    FileInput {
        order: input::PathOrder::new(lookup.rels.binary_search(&rel).unwrap_or_default()),
        id: ids.file(entry.root_index, &rel),
        in_build_scope: lookup.scope.in_scope(
            entry.root_index,
            &entry.dirs,
            &rel,
            name_extension_is(&entry.name, "cs"),
        ),
        table: Arc::clone(lookup.table),
        key,
        minter: input::Minter {
            ids: Arc::clone(ids),
            root_index: entry.root_index,
            rel,
        },
        dirs: entry.dirs.clone(),
        name: entry.name.clone(),
        language,
        encoding: None,
        line_endings: None,
        origin: classify::origin_from_path(&entry.dirs, &entry.name),
        gitignored: entry.gitignored,
        nested: entry.nested,
        size_bytes: entry.size,
        content: Content::Skipped(SkipReason::Special),
        syntax: Default::default(),
        root_has_product: lookup.product_roots[entry.root_index],
    }
}

fn process(
    entry: &Entry,
    key: FileKey,
    settings: &Settings,
    ids: &Arc<Identifiers>,
    registry: &Registry,
    lookup: &ScanLookup<'_>,
) -> Processed {
    let mut language = match entry.kind {
        Kind::File => language_for(entry),
        _ => None,
    };
    let extension = ExtensionToken::from_file_name(&entry.name);
    let mut unknown_language = entry.kind == Kind::File && language.is_none();
    let mut input = unread(entry, key, language, ids, lookup);
    let id = input.id.clone();
    let in_build_scope = input.in_build_scope;
    match read(entry, settings.max_file_size) {
        Fetched::Failed => {
            return Processed {
                id,
                status: FileStatus::Failed {
                    error: FailureKind::Io,
                },
                syntax_errors: false,
                counts_toward_partial: input.origin == Origin::FirstParty && !input.gitignored,
                unclassified_first_party: false,
                unmatched_compile: false,
                extension,
                unknown_language,
                partials: empty_slots(registry),
            };
        }
        Fetched::Skipped(reason) => input.content = Content::Skipped(reason),
        Fetched::Text { encoding, text } => {
            if language == Some(LanguageType::Prolog) && !classify::is_prolog(&entry.name, &text) {
                language = None;
                input.language = None;
                unknown_language = true;
            }
            input.encoding = Some(encoding);
            input.line_endings = Some(classify::line_ending(&text));
            if input.origin == Origin::FirstParty
                && classify::has_generated_header(&entry.name, &text)
            {
                input.origin = Origin::Generated;
            }
            input.content = if classify::is_minified(&entry.name, language, &text) {
                Content::Minified(text)
            } else {
                Content::Text(text)
            };
        }
    }

    let unmatched_compile = !in_build_scope
        && language == Some(LanguageType::CSharp)
        && input.origin == Origin::FirstParty
        && input.encoding.is_some();
    let (status, syntax_errors, partials) = run_extractors(&input, registry);
    Processed {
        id,
        status,
        syntax_errors,
        counts_toward_partial: input.origin == Origin::FirstParty && !input.gitignored,
        unclassified_first_party: language.is_none()
            && input.origin == Origin::FirstParty
            && input.encoding.is_some(),
        unmatched_compile,
        extension,
        unknown_language,
        partials,
    }
}

/// The language of a file: a well-known extensionless name tokei does not
/// list, otherwise tokei's own lookup by name and extension, with the
/// shebang of an extensionless script when tokei's interpreter table has no
/// row for it. A file that is not the repository's own is never opened for its
/// shebang.
fn language_for(entry: &Entry) -> Option<LanguageType> {
    if let Some(language) = classify::well_known_language(&entry.name) {
        return Some(language);
    }
    let extensionless = Path::new(&entry.name).extension().is_none();
    if extensionless && (entry.gitignored || entry.nested) {
        return None;
    }
    if let Some(language) = LanguageType::from_path(&entry.path, &Config::default()) {
        return Some(language);
    }
    if extensionless {
        return shebang_line(&entry.path).and_then(|line| classify::shebang_language(&line));
    }
    None
}

/// The first line of a script, at most 128 bytes read, for its `#!`.
fn shebang_line(path: &Path) -> Option<String> {
    let mut buf = [0u8; 128];
    let len = fs::File::open(path).ok()?.read(&mut buf).ok()?;
    let line = buf[..len].split(|byte| *byte == b'\n').next()?;
    std::str::from_utf8(line).ok().map(str::to_string)
}

/// Reads at most `cap` bytes, so a file that grew since the walk cannot blow
/// the memory bound.
fn read_bounded(path: &Path, cap: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(cap).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn empty_slots(registry: &Registry) -> Vec<Partial> {
    registry.extractors().iter().map(|_| None).collect()
}

/// Runs every extractor that wants the file. The status is `failed` when any
/// extractor failed, else the skip reason, else `parsed` when a parsing
/// extractor ran, else `counted_only`.
fn run_extractors(input: &FileInput, registry: &Registry) -> (FileStatus, bool, Vec<Partial>) {
    let mut partials = empty_slots(registry);
    let mut failure = None;
    let mut parsed = false;
    let mut syntax_errors = false;
    for (slot, extractor) in registry.extractors().iter().enumerate() {
        if !extractor.wants(input) {
            continue;
        }
        match extractor.extract(input) {
            Ok((partial, errors)) => {
                partials[slot] = Some(partial);
                parsed |= extractor.depth() == Depth::Parses;
                syntax_errors |= errors;
            }
            Err(failed) => failure = failure.or(Some(failed.0)),
        }
    }
    let status = match (failure, input.skip_reason()) {
        (Some(error), _) => FileStatus::Failed { error },
        (None, Some(reason)) => FileStatus::Skipped { reason },
        (None, None) if parsed => FileStatus::Parsed,
        (None, None) => FileStatus::CountedOnly,
    };
    (
        status,
        syntax_errors && status == FileStatus::Parsed,
        partials,
    )
}

/// Fills the `coverage` section: each file once, by status.
fn account(report: &mut Report, processed: &[Processed], walked: &walk::Walked) {
    let coverage = &mut report.coverage;
    for file in processed {
        coverage.files_total += 1;
        match file.status {
            FileStatus::Parsed => {
                coverage.parsed += 1;
                coverage.files_with_syntax_errors += u64::from(file.syntax_errors);
            }
            FileStatus::CountedOnly => coverage.counted_only += 1,
            FileStatus::Skipped { reason } => *coverage.skipped.entry(reason).or_default() += 1,
            FileStatus::Failed { error } => *coverage.failed.entry(error).or_default() += 1,
        }
        let gap = matches!(
            file.status,
            FileStatus::Failed { .. }
                | FileStatus::Skipped {
                    reason: SkipReason::Oversized
                }
        );
        if gap && file.counts_toward_partial {
            coverage.incomplete_first_party += 1;
            *coverage
                .incomplete_by_extension
                .entry(file.extension)
                .or_default() += 1;
        }
        if file.unclassified_first_party {
            coverage.unclassified_first_party += 1;
        }
        let own = !matches!(
            file.status,
            FileStatus::Skipped {
                reason: SkipReason::Gitignored | SkipReason::NestedRepository
            }
        );
        if file.unknown_language && own {
            *coverage
                .unknown_extensions
                .entry(file.extension)
                .or_default() += 1;
        }
        if let Some(id) = &file.id {
            coverage.files.push(FileCoverage {
                id: id.clone(),
                status: file.status,
                syntax_errors: file.syntax_errors,
            });
        }
    }
    // Directories the walker could not list are not files: counted apart.
    coverage.unreadable_directories = walked.unreadable;
    let repositories = &walked.repositories;
    coverage.tracked_ignored_files = repositories.tracked_ignored;
    coverage.nested_repositories = repositories.nested;
    coverage.ignored_nested_repositories = repositories.ignored_nested;
    coverage.submodules = repositories.submodules;
    coverage.submodules_missing = repositories.submodules_missing;
    coverage.unreadable_indexes = repositories.unreadable_indexes;
}
