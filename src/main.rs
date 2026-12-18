use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use codecensus::privacy::{Privacy, PrivacyLevel};
use codecensus::report::{COLLECTOR_VERSION, REPORT_FILE_NAME, SCHEMA_VERSION};
use codecensus::scan::{scan, to_json, FixedClock, ScanOptions};
use codecensus::schema::report_schema_pretty;

#[derive(Parser)]
#[command(
    name = "codecensus",
    about = "Offline collector of code and orchestration facts",
    disable_version_flag = true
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
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::Schema => {
            print!("{}", report_schema_pretty());
            Ok(())
        }
        Command::Version => {
            println!("codecensus {COLLECTOR_VERSION}");
            println!("schema {SCHEMA_VERSION}");
            Ok(())
        }
        Command::Scan {
            paths,
            out,
            privacy,
            confirm_plain,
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
                privacy,
                fixed_clock: fixed_clock.map(|generated_at| FixedClock { generated_at }),
            })
            .map_err(|e| e.to_string())?;
            let json = to_json(&report).map_err(|e| e.to_string())?;
            fs::create_dir_all(&out)
                .map_err(|e| format!("cannot create output directory {}: {e}", out.display()))?;
            let target = out.join(REPORT_FILE_NAME);
            fs::write(&target, json)
                .map_err(|e| format!("cannot write {}: {e}", target.display()))?;
            eprintln!(
                "scanned {} files, {} lines of code; wrote {}",
                report.inventory.totals.files,
                report.inventory.totals.code,
                target.display()
            );
            Ok(())
        }
    }
}
