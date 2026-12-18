//! Inventory extractor: files and code/comment/blank lines per language, via tokei.
//!
//! Lines are attributed to each file's primary language. Embedded languages
//! (for example JavaScript inside HTML) are not split out yet.

use tokei::{Config, Languages};

use crate::extract::{Context, ExtractResult, Extractor};
use crate::report::{Inventory, LineCounts, Report};

pub struct InventoryExtractor;

impl Extractor for InventoryExtractor {
    fn name(&self) -> &'static str {
        "inventory"
    }

    fn extract(&self, ctx: &Context, report: &mut Report) -> ExtractResult {
        // Never read ignore files (global or parent ones live outside the scan
        // root) and count hidden files too. `Config::from_config_files` is not
        // used for the same reason. Ignore-aware walking comes with #8.
        let config = Config {
            no_ignore: Some(true),
            hidden: Some(true),
            ..Config::default()
        };

        let mut languages = Languages::new();
        languages.get_statistics(&ctx.roots, &[".git"], &config);

        let mut inventory = Inventory {
            roots: (0..ctx.roots.len())
                .filter_map(|i| ctx.root_ident(i))
                .collect(),
            ..Inventory::default()
        };
        for (language_type, language) in &languages {
            let counts = LineCounts {
                files: language.reports.len() as u64,
                code: language.code as u64,
                comments: language.comments as u64,
                blanks: language.blanks as u64,
            };
            if counts.files == 0 {
                continue;
            }
            inventory.totals.add(&counts);
            inventory
                .languages
                .insert(language_type.name().to_string(), counts);
        }
        report.inventory = inventory;
        Ok(())
    }
}
