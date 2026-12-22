use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use codecensus::html::render_html;
use codecensus::privacy::{Privacy, PrivacyLevel};
use codecensus::report::{
    COLLECTOR_VERSION, HTML_FILE_NAME, REPORT_FILE_NAME, REPORT_TEMP_PREFIX,
    REPORT_TEMP_TOKEN_BYTES, SCHEMA_VERSION, SUMMARY_FILE_NAME,
};
use codecensus::scan::{
    scan, to_json, FixedClock, GitOptions, Outcome, Progress, ScanOptions, DEFAULT_MAX_FILE_SIZE,
};
use codecensus::schema::{report_schema_pretty, summary_schema_pretty};
use codecensus::summary::{self, FinishedReport, ScanSummary};

#[derive(Parser)]
#[command(
    name = "codecensus",
    about = "Offline collector of code and orchestration facts",
    after_help = "Exit codes:\n  0  scan complete, full coverage\n  1  failure, no report written\n  2  usage error\n  3  report written, partial coverage (a first-party file not matched by a .gitignore failed or was over --max-file-size, or a directory was unreadable)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
enum Command {
    /// Scan one or more directories and write codecensus-report.json and codecensus-report.html
    Scan {
        /// Directories to scan
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Output directory (created if missing)
        #[arg(long)]
        out: PathBuf,
        /// How identifiers (paths, names) appear in the Report
        #[arg(long, value_enum, default_value_t = PrivacyLevel::Hashed)]
        privacy: PrivacyLevel,
        /// Required with `--privacy plain`, which writes real paths and names
        #[arg(long)]
        confirm_plain: bool,
        /// Skip text files larger than this many bytes (recorded as `oversized`)
        #[arg(long, default_value_t = DEFAULT_MAX_FILE_SIZE, value_name = "BYTES")]
        max_file_size: u64,
        /// Do not read git history. The index is still read, to tell tracked
        /// files from ignored ones
        #[arg(long)]
        no_git: bool,
        /// Stop reading git history after this many seconds (partial results are recorded in coverage)
        #[arg(long, default_value_t = 60, value_name = "SECONDS")]
        git_timeout: u64,
        /// Read at most this many commits per scan (partial results are recorded in coverage)
        #[arg(long, default_value_t = 100_000, value_name = "N")]
        git_max_commits: u64,
        /// List files as changing together when they share at least this many commits
        #[arg(long, default_value_t = 3, value_name = "N")]
        git_min_support: u64,
        /// File of author identity mappings in .mailmap format, applied to
        /// repositories that have no .mailmap of their own
        #[arg(long, value_name = "FILE")]
        author_alias: Option<PathBuf>,
        /// Only scan files matching this glob (gitignore syntax, relative to
        /// each root). Repeatable. Other files are recorded as skipped (excluded)
        #[arg(long, value_name = "GLOB")]
        include: Vec<String>,
        /// Skip files matching this glob (gitignore syntax, relative to each
        /// root). Repeatable. Recorded as skipped (excluded)
        #[arg(long, value_name = "GLOB")]
        exclude: Vec<String>,
        /// Worker threads (default: one per core)
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..=1024))]
        threads: Option<u64>,
        /// With several roots, write one report per root in `<out>/root-N/`
        /// instead of one combined report
        #[arg(long)]
        per_root: bool,
        /// After the reports are written, print one JSON object on stdout:
        /// versions, privacy, exit code, report paths, totals and coverage
        /// counts. Nothing else goes to stdout
        #[arg(long)]
        summary_json: bool,
        /// Write `codecensus-summary.json` instead of the full report and
        /// HTML: the same sections without the per-file and per-entity arrays
        #[arg(long)]
        summary_only: bool,
        /// Test-only: use this salt instead of a random one
        #[arg(long, hide = true, value_name = "SALT")]
        fixed_salt: Option<String>,
        /// Test-only: fix the timestamp (RFC 3339) and zero the duration
        #[arg(long, hide = true, value_name = "RFC3339")]
        fixed_clock: Option<String>,
    },
    /// Print the Report's JSON Schema (or the summary report's with --summary)
    Schema {
        /// Print the schema of the `--summary-only` summary report
        #[arg(long)]
        summary: bool,
    },
    /// Print the collector and schema versions
    Version,
}

fn main() -> ExitCode {
    // The default hook prints the panic payload, which can quote file content.
    std::panic::set_hook(Box::new(|info| {
        let place = info.location().map(|l| l.file()).unwrap_or("unknown");
        eprintln!("internal error in {place}");
    }));
    match run(parse_cli()) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(Outcome::EXIT_FAILURE)
        }
    }
}

/// `--version` and `-V` print what `codecensus version` prints.
fn parse_cli() -> Cli {
    let command = Cli::command().version(format!("{COLLECTOR_VERSION}\nschema {SCHEMA_VERSION}"));
    let mut matches = command.get_matches();
    Cli::from_arg_matches_mut(&mut matches).unwrap_or_else(|error| error.exit())
}

fn run(cli: Cli) -> Result<u8, String> {
    match cli.command {
        Command::Schema { summary } => {
            if summary {
                print!("{}", summary_schema_pretty());
            } else {
                print!("{}", report_schema_pretty());
            }
            Ok(0)
        }
        Command::Version => {
            println!("codecensus {COLLECTOR_VERSION}");
            println!("schema {SCHEMA_VERSION}");
            Ok(0)
        }
        Command::Scan {
            paths,
            out,
            privacy,
            confirm_plain,
            max_file_size,
            no_git,
            git_timeout,
            git_max_commits,
            git_min_support,
            author_alias,
            include,
            exclude,
            threads,
            per_root,
            summary_json,
            summary_only,
            fixed_salt,
            fixed_clock,
        } => {
            for path in &paths {
                if !path.exists() {
                    return Err(format!("scan path does not exist: {}", path.display()));
                }
            }
            codecensus::scan::check_output_dir(&out, &paths)?;
            let plan = Plan {
                out: out.clone(),
                privacy,
                git: GitOptions {
                    enabled: !no_git,
                    timeout: Duration::from_secs(git_timeout),
                    max_commits: git_max_commits,
                    min_support: git_min_support,
                    author_alias,
                },
                confirm_plain,
                max_file_size,
                include,
                exclude,
                threads: threads.map(|n| n as usize),
                summary_only,
                fixed_salt,
                fixed_clock,
            };
            let jobs: Vec<(Vec<PathBuf>, PathBuf)> = if per_root && paths.len() > 1 {
                let names = per_root_dir_names(&paths, privacy);
                paths
                    .iter()
                    .zip(names)
                    .map(|(path, name)| (vec![path.clone()], out.join(name)))
                    .collect()
            } else {
                vec![(paths, out)]
            };
            let count = jobs.len();
            if count > 1 {
                for (_, dir) in &jobs {
                    match fs::symlink_metadata(dir) {
                        Ok(meta) if meta.file_type().is_dir() => {}
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        Ok(_) => {
                            return Err(format!(
                                "per-root output is not a regular directory: {}",
                                dir.display()
                            ))
                        }
                        Err(error) => {
                            return Err(format!(
                                "cannot check per-root output {}: {error}",
                                dir.display()
                            ))
                        }
                    }
                }
            }
            for (_, dir) in &jobs {
                let names: &[&str] = if summary_only {
                    &[SUMMARY_FILE_NAME]
                } else {
                    &[REPORT_FILE_NAME, HTML_FILE_NAME]
                };
                for name in names {
                    check_report_destination(&dir.join(name))?;
                }
            }
            let mut worst = Outcome::Complete;
            let mut finished = Vec::with_capacity(count);
            let mut next_root = 1;
            for (index, (roots, dir)) in jobs.into_iter().enumerate() {
                let label = (count > 1).then(|| format!("root {}/{count}", index + 1));
                let root_indexes: Vec<u32> = (next_root..next_root + roots.len() as u32).collect();
                next_root += roots.len() as u32;
                let done = plan.run_one(roots, root_indexes, &dir, label.as_deref())?;
                if done.outcome() == Outcome::PartialCoverage {
                    worst = Outcome::PartialCoverage;
                }
                finished.push(done);
            }
            if worst == Outcome::PartialCoverage {
                eprintln!("partial coverage: some first-party files failed or were over --max-file-size, or a directory was unreadable");
            }
            if summary_json {
                let summary = ScanSummary::new(privacy, finished);
                let line = summary.to_json_line().map_err(|e| e.to_string())?;
                print!("{line}");
            }
            Ok(worst.exit_code())
        }
    }
}

/// Directory names for `--per-root`. Never the root's real name, which can
/// identify the client, unless `--privacy plain` says names may be written.
fn per_root_dir_names(paths: &[PathBuf], privacy: PrivacyLevel) -> Vec<String> {
    let mut taken: Vec<String> = Vec::new();
    paths
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let mut name = format!("root-{}", index + 1);
            if privacy == PrivacyLevel::Plain {
                let real = path
                    .canonicalize()
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .map(|n| n.replace(['/', '\\', ':'], "_"))
                    .filter(|n| !n.is_empty() && n != "." && n != "..");
                if let Some(real) = real {
                    name = real;
                }
            }
            let base = name.clone();
            let mut suffix = 1;
            while taken.contains(&name) {
                suffix += 1;
                name = format!("{base}-{suffix}");
            }
            taken.push(name.clone());
            name
        })
        .collect()
}

struct Plan {
    out: PathBuf,
    privacy: PrivacyLevel,
    confirm_plain: bool,
    max_file_size: u64,
    git: GitOptions,
    include: Vec<String>,
    exclude: Vec<String>,
    threads: Option<usize>,
    summary_only: bool,
    fixed_salt: Option<String>,
    fixed_clock: Option<String>,
}

impl Plan {
    /// Scans `roots` as one Report and writes the JSON and HTML into `dir`.
    fn run_one(
        &self,
        roots: Vec<PathBuf>,
        root_indexes: Vec<u32>,
        dir: &Path,
        label: Option<&str>,
    ) -> Result<FinishedReport, String> {
        let privacy = Privacy::new(self.privacy, self.confirm_plain, self.fixed_salt.as_deref())
            .map_err(|e| e.to_string())?;
        eprintln!(
            "scanning {} root(s){}",
            roots.len(),
            label.map(|l| format!(" ({l})")).unwrap_or_default()
        );
        let progress = Arc::new(Progress::default());
        let report = with_progress(&progress, label, || {
            scan(ScanOptions {
                roots,
                // The whole --out: a per-root directory is inside it.
                out_dir: Some(self.out.clone()),
                max_file_size: self.max_file_size,
                git: self.git.clone(),
                privacy,
                fixed_clock: self
                    .fixed_clock
                    .clone()
                    .map(|generated_at| FixedClock { generated_at }),
                include: self.include.clone(),
                exclude: self.exclude.clone(),
                threads: self.threads,
                progress: Some(Arc::clone(&progress)),
            })
        })
        .map_err(|e| e.to_string())?;
        let json = if self.summary_only {
            summary::to_json(&report).map_err(|e| e.to_string())?
        } else {
            to_json(&report).map_err(|e| e.to_string())?
        };
        fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create output directory {}: {e}", dir.display()))?;
        let target = dir.join(if self.summary_only {
            SUMMARY_FILE_NAME
        } else {
            REPORT_FILE_NAME
        });
        write_report_file(&target, json.as_bytes())?;
        let html_target = if self.summary_only {
            None
        } else {
            let html_target = dir.join(HTML_FILE_NAME);
            let html = render_html(&json);
            write_report_file(&html_target, html.as_bytes())?;
            Some(html_target)
        };
        eprintln!(
            "scanned {} files ({} counted, {} skipped, {} failed), {} lines of code; wrote {}",
            report.coverage.files_total,
            report.coverage.parsed + report.coverage.counted_only,
            report.coverage.skipped.values().sum::<u64>(),
            report.coverage.failed.values().sum::<u64>(),
            report
                .inventory
                .kinds
                .get(&codecensus::report::LanguageKind::Programming)
                .map_or(0, |lines| lines.code),
            match &html_target {
                Some(html_target) => format!("{} and {}", target.display(), html_target.display()),
                None => target.display().to_string(),
            },
        );
        Ok(FinishedReport::new(
            &report,
            root_indexes,
            &target,
            html_target.as_deref(),
        ))
    }
}

fn check_report_destination(target: &Path) -> Result<(), String> {
    let reason = match fs::symlink_metadata(target) {
        Ok(meta) if !meta.file_type().is_file() => {
            "destination exists and is not a regular file (symlink or directory)".into()
        }
        Ok(meta) if cfg!(windows) && meta.permissions().readonly() => {
            "destination is read-only".into()
        }
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => e.to_string(),
    };
    Err(format!("cannot write {}: {reason}", target.display()))
}

/// Replace a report only after its new contents are written to a temporary file.
fn write_report_file(target: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;

    check_report_destination(target)?;
    let fail = |e: &dyn std::fmt::Display| format!("cannot write {}: {e}", target.display());
    let mut random = [0; REPORT_TEMP_TOKEN_BYTES];
    getrandom::fill(&mut random).map_err(|e| fail(&e))?;
    let token = u128::from_ne_bytes(random);
    let temp = target.with_file_name(format!("{REPORT_TEMP_PREFIX}{token:032x}"));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| fail(&e))?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written.and_then(|()| fs::rename(&temp, target)) {
        let _ = fs::remove_file(&temp);
        return Err(fail(&e));
    }
    Ok(())
}

/// Runs `work` while a thread prints `files scanned` to stderr about once a
/// second. Counts only: no file name is ever printed.
fn with_progress<T: Send>(
    progress: &Progress,
    label: Option<&str>,
    work: impl FnOnce() -> T + Send,
) -> T {
    let finished = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut waited = 0;
            while !finished.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                waited += 50;
                if waited >= 1000 {
                    waited = 0;
                    let (done, total) = progress.snapshot();
                    if total > 0 && !finished.load(Ordering::Relaxed) {
                        let prefix = label.map(|l| format!("{l}: ")).unwrap_or_default();
                        eprintln!("progress: {prefix}{done}/{total} files scanned");
                    }
                }
            }
        });
        let result = work();
        finished.store(true, Ordering::Relaxed);
        result
    })
}
