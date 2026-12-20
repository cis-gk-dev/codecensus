//! The scan pipeline: build Meta, run the engine and every extractor, return
//! the Report with its coverage.

use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

pub use crate::engine::GitOptions;
use crate::engine::{self, Settings};
use crate::extractors::registry;
use crate::privacy::Privacy;
use crate::report::{HostOsFamily, Meta, Options, Report, COLLECTOR_VERSION, SCHEMA_VERSION};

/// Default `--max-file-size`: 2 MiB. Source files above it are almost always
/// data or generated output.
pub const DEFAULT_MAX_FILE_SIZE: u64 = 2 * 1024 * 1024;

/// Overrides for wall-clock values, so tests get byte-identical Reports.
pub struct FixedClock {
    pub generated_at: String,
}

/// Files scanned so far. Counts only: nothing here can name a file, so it is
/// safe to print at every privacy level.
#[derive(Debug, Default)]
pub struct Progress {
    total: AtomicU64,
    done: AtomicU64,
}

impl Progress {
    pub(crate) fn set_total(&self, total: u64) {
        self.total.store(total, Ordering::Relaxed);
    }

    pub(crate) fn file_done(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }

    /// `(done, total)`. The total is 0 until the walk has finished.
    pub fn snapshot(&self) -> (u64, u64) {
        (
            self.done.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
        )
    }
}

pub struct ScanOptions {
    pub roots: Vec<PathBuf>,
    /// The output directory. Excluded from the walk when it is inside a root.
    pub out_dir: Option<PathBuf>,
    pub max_file_size: u64,
    pub fixed_clock: Option<FixedClock>,
    pub privacy: Privacy,
    pub git: GitOptions,
    /// Gitignore-style globs, relative to each root. When any is given, files
    /// matching none are recorded as `skipped` (`excluded`).
    pub include: Vec<String>,
    /// Files matching any of these are recorded as `skipped` (`excluded`).
    pub exclude: Vec<String>,
    /// Worker threads. `None` uses one per core.
    pub threads: Option<usize>,
    pub progress: Option<Arc<Progress>>,
}

/// Refuses an output directory that is inside a root and holds files the scan
/// would skip. Call once before a run that writes several reports. The
/// output can contain previous reports and recognized temporary report files,
/// including in `--per-root` subdirectories.
pub fn check_output_dir(out: &std::path::Path, roots: &[PathBuf]) -> Result<(), String> {
    engine::check_output_dir(out, roots)
}

/// Stack bytes per byte of the largest file read. Extractors walk syntax
/// trees recursively, and a file can nest one level per few bytes (a long
/// `a + b + ...` chain), so the default 2 MiB thread stack overflows and
/// aborts the whole scan. A 2 MiB chain at the deepest nesting passes with
/// 256 bytes per byte in every parsed language; this is twice that. The stack
/// is reserved, not committed: pages a shallow file never touches cost
/// nothing.
const STACK_BYTES_PER_FILE_BYTE: u64 = 512;

pub fn scan(options: ScanOptions) -> Result<Report, Box<dyn Error + Send + Sync>> {
    let started = Instant::now();
    let (generated_at, now) = match &options.fixed_clock {
        Some(clock) => (
            clock.generated_at.clone(),
            OffsetDateTime::parse(&clock.generated_at, &Rfc3339)?,
        ),
        None => {
            let now = OffsetDateTime::now_utc();
            (now.format(&Rfc3339)?, now)
        }
    };

    let meta = Meta {
        collector_version: COLLECTOR_VERSION.to_string(),
        schema_version: SCHEMA_VERSION.to_string(),
        generated_at,
        host_os_family: HostOsFamily::current(),
        duration_ms: 0,
        privacy: options.privacy.level(),
        options: Options {
            root_count: options.roots.len() as u64,
            max_file_size_bytes: options.max_file_size,
        },
    };

    let mut report = Report::new(meta);
    let settings = Settings {
        roots: options.roots,
        out_dir: options.out_dir,
        max_file_size: options.max_file_size,
        git: options.git,
        now_unix: now.unix_timestamp(),
        include: options.include,
        exclude: options.exclude,
        threads: options.threads,
        progress: options.progress,
    };
    // `num_threads(0)` is one thread per core.
    let stack = settings
        .max_file_size
        .saturating_mul(STACK_BYTES_PER_FILE_BYTE)
        .clamp(8 << 20, 4 << 30);
    rayon::ThreadPoolBuilder::new()
        .num_threads(settings.threads.unwrap_or(0))
        .stack_size(usize::try_from(stack).unwrap_or(usize::MAX))
        .build()?
        .install(|| engine::run(&settings, options.privacy, &registry(), &mut report))?;

    if options.fixed_clock.is_none() {
        report.meta.duration_ms = started.elapsed().as_millis() as u64;
    }
    Ok(report)
}

/// Deterministic JSON: struct fields in declaration order, maps sorted, trailing newline.
pub fn to_json(report: &Report) -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string_pretty(report)?;
    text.push('\n');
    Ok(text)
}

/// Process exit status of a finished scan. The Report is written in both
/// success cases; a failure writes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Every directory was listed, and every first-party file not matched by
    /// a `.gitignore` was read or deliberately skipped (binary, minified,
    /// links, excluded).
    Complete,
    /// A first-party file not matched by a `.gitignore` failed or was too
    /// large to read, or a directory could not be listed, so facts are
    /// missing. A directory counts whether a `.gitignore` matches it or not.
    PartialCoverage,
}

impl Outcome {
    pub const EXIT_COMPLETE: u8 = 0;
    pub const EXIT_FAILURE: u8 = 1;
    /// Code 2 is left to clap's usage errors.
    pub const EXIT_PARTIAL_COVERAGE: u8 = 3;

    /// A failed or oversized file that is vendored, generated or matched by a
    /// `.gitignore` is recorded but does not make a scan partial: only
    /// first-party gaps and directories that could not be listed do.
    pub fn of(report: &Report) -> Self {
        let coverage = &report.coverage;
        if coverage.incomplete_first_party + coverage.unreadable_directories > 0 {
            Self::PartialCoverage
        } else {
            Self::Complete
        }
    }

    pub fn exit_code(self) -> u8 {
        match self {
            Self::Complete => Self::EXIT_COMPLETE,
            Self::PartialCoverage => Self::EXIT_PARTIAL_COVERAGE,
        }
    }
}
