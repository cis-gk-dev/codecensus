//! The scan pipeline: build Meta, run every extractor, assemble the Report.

use std::error::Error;
use std::path::PathBuf;
use std::time::Instant;

use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::extract::{registry, Context};
use crate::privacy::Privacy;
use crate::report::{HostOsFamily, Meta, Options, Report, COLLECTOR_VERSION, SCHEMA_VERSION};

/// Overrides for wall-clock values, so tests get byte-identical Reports.
pub struct FixedClock {
    pub generated_at: String,
}

pub struct ScanOptions {
    pub roots: Vec<PathBuf>,
    pub fixed_clock: Option<FixedClock>,
    pub privacy: Privacy,
}

pub fn scan(options: ScanOptions) -> Result<Report, Box<dyn Error + Send + Sync>> {
    let started = Instant::now();
    let generated_at = match &options.fixed_clock {
        Some(clock) => clock.generated_at.clone(),
        None => OffsetDateTime::now_utc().format(&Rfc3339)?,
    };

    let ctx = Context::new(options.roots, options.privacy);
    let meta = Meta {
        collector_version: COLLECTOR_VERSION.to_string(),
        schema_version: SCHEMA_VERSION.to_string(),
        generated_at,
        host_os_family: HostOsFamily::current(),
        duration_ms: 0,
        privacy: ctx.privacy_level(),
        options: Options {
            root_count: ctx.roots.len() as u64,
        },
    };

    let mut report = Report::new(meta);
    for extractor in registry() {
        extractor
            .extract(&ctx, &mut report)
            .map_err(|e| format!("extractor `{}` failed: {e}", extractor.name()))?;
    }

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
