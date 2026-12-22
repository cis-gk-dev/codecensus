//! The embedded lists of package names that public security advisories name.
//!
//! Data only, and the same rule as `catalog_pkg.rs`: a package is named in clear
//! when its exact name is a row, and the text that reaches the Report is the
//! row's own. A name in a public advisory is public knowledge, and it is the
//! only name a vulnerability check needs, so a `hashed` report supports the
//! same check as a `plain` one. A name that only malware advisories carry is
//! not a row: those often copy a company's internal package name.
//!
//! `scripts/osv_names.py` writes the lists, in the order each is searched in.
//! `third_party/osv/` holds them with their source and licences.

use std::cmp::Ordering;
use std::sync::OnceLock;

/// The day the advisory dumps were fetched.
macro_rules! snapshot {
    () => {
        "2026-12-21"
    };
}

pub(super) const DATE: &str = snapshot!();

/// One list. Its lines are indexed on the first lookup.
pub(super) struct Names {
    text: &'static str,
    rows: OnceLock<Vec<&'static str>>,
}

impl Names {
    const fn new(text: &'static str) -> Self {
        Self {
            text,
            rows: OnceLock::new(),
        }
    }

    pub(super) fn rows(&self) -> &[&'static str] {
        self.rows.get_or_init(|| self.text.lines().collect())
    }

    /// The row `compare` calls equal. `compare` orders a row against the name
    /// looked for, in the order the list is sorted in.
    pub(super) fn find(&self, compare: impl Fn(&str) -> Ordering) -> Option<&'static str> {
        let rows = self.rows();
        rows.binary_search_by(|row| compare(row))
            .ok()
            .map(|at| rows[at])
    }
}

macro_rules! names {
    ($file:literal) => {
        Names::new(include_str!(concat!(
            "../../third_party/osv/",
            snapshot!(),
            "/names/",
            $file
        )))
    };
}

/// `group:artifact`.
pub(super) static MAVEN: Names = names!("maven.txt");
pub(super) static NUGET: Names = names!("nuget.txt");
pub(super) static NPM: Names = names!("npm.txt");
pub(super) static PACKAGIST: Names = names!("packagist.txt");
pub(super) static PUB: Names = names!("pub.txt");
pub(super) static CARGO: Names = names!("crates_io.txt");
pub(super) static PYPI: Names = names!("pypi.txt");
pub(super) static SWIFTPM: Names = names!("swift.txt");
