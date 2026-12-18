use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use codecensus::privacy::{Privacy, PrivacyLevel};
use codecensus::report::{COLLECTOR_VERSION, REPORT_FILE_NAME, SCHEMA_VERSION};
use codecensus::scan::{
    scan, to_json, FixedClock, GitOptions, Outcome, ScanOptions, DEFAULT_MAX_FILE_SIZE,
};
use codecensus::schema::report_schema_pretty;

#[derive(Parser)]
#[command(
    name = "codecensus",
    about = "Offline collector of code and orchestration facts",
    disable_version_flag = true,
    after_help = "Exit codes:\n  0  scan complete, full coverage\n  1  failure, no report written\n  2  usage error\n  3  report written, partial coverage (a first-party file failed or was over --max-file-size, or a directory was unreadable)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan one or more directories and write codecensus-report.json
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
        /// Skip files larger than this many bytes (recorded as `oversized`)
        #[arg(long, default_value_t = DEFAULT_MAX_FILE_SIZE, value_name = "BYTES")]
        max_file_size: u64,
        /// Do not read git history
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
        /// Test-only: use this salt instead of a random one
        #[arg(long, hide = true, value_name = "SALT")]
        fixed_salt: Option<String>,
        /// Test-only: fix the timestamp (RFC 3339) and zero the duration
        #[arg(long, hide = true, value_name = "RFC3339")]
        fixed_clock: Option<String>,
    },
    /// Print the Report's JSON Schema
    Schema,
    /// Print the collector and schema versions
    Version,
}

fn main() -> ExitCode {
    // The default hook prints the panic payload, which can quote file content.
    std::panic::set_hook(Box::new(|info| {
        let place = info.location().map(|l| l.file()).unwrap_or("unknown");
        eprintln!("internal error in {place}");
    }));
    match run(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(Outcome::EXIT_FAILURE)
        }
    }
}

fn run(cli: Cli) -> Result<u8, String> {
    match cli.command {
        Command::Schema => {
            print!("{}", report_schema_pretty());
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
            fixed_salt,
            fixed_clock,
        } => {
            for path in &paths {
                if !path.exists() {
                    return Err(format!("scan path does not exist: {}", path.display()));
                }
            }
            let privacy = Privacy::new(privacy, confirm_plain, fixed_salt.as_deref())
                .map_err(|e| e.to_string())?;
            eprintln!("scanning {} root(s)", paths.len());
            let report = scan(ScanOptions {
                roots: paths,
                out_dir: Some(out.clone()),
                max_file_size,
                privacy,
                git: GitOptions {
                    enabled: !no_git,
                    timeout: std::time::Duration::from_secs(git_timeout),
                    max_commits: git_max_commits,
                    min_support: git_min_support,
                },
                fixed_clock: fixed_clock.map(|generated_at| FixedClock { generated_at }),
            })
            .map_err(|e| e.to_string())?;
            let json = to_json(&report).map_err(|e| e.to_string())?;
            fs::create_dir_all(&out)
                .map_err(|e| format!("cannot create output directory {}: {e}", out.display()))?;
            let target = out.join(REPORT_FILE_NAME);
            fs::write(&target, json)
                .map_err(|e| format!("cannot write {}: {e}", target.display()))?;
            let outcome = Outcome::of(&report);
            eprintln!(
                "scanned {} files ({} counted, {} skipped, {} failed), {} lines of code; wrote {}",
                report.coverage.files_total,
                report.coverage.parsed + report.coverage.counted_only,
                report.coverage.skipped.values().sum::<u64>(),
                report.coverage.failed.values().sum::<u64>(),
                report.inventory.totals.code,
                target.display()
            );
            if outcome == Outcome::PartialCoverage {
                eprintln!("partial coverage: some first-party files failed or were over --max-file-size, or a directory was unreadable");
            }
            Ok(outcome.exit_code())
        }
    }
}
