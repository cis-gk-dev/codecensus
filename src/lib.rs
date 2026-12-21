//! codecensus: offline collector of code and orchestration facts.

mod engine;
pub mod extract;
pub mod extractors;
mod gitleaks_config;
pub mod html;
pub mod privacy;
pub mod report;
pub mod scan;
pub mod schema;
pub mod summary;
