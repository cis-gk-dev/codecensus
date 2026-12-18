//! Invisible-logic extractor: logic that reading the source statically does
//! not show.
//!
//! - SQL files: DDL counts and routine definitions by dialect (`sql`), read
//!   with a light tokenizer that skips comments and strings.
//! - SQL inside code: string literals that look like SQL (`literal`) and calls
//!   of query APIs, per language.
//! - Dynamic code: reflection, `eval`, variable functions and classes.
//! - Config-driven wiring, ORM mapping files, templates and code generators
//!   (`files`, `xml`).
//!
//! Counts only. The text of a literal, a SQL statement, an object name or a
//! class name is read to pick a closed enum variant and then dropped; no key
//! comes from the tree. The section is the same at every privacy level.
//!
//! Reused, not repeated: JSP scriptlets and PHP `eval` and dynamic includes are
//! counted by `ecosystems` and are left out here. Source in generated
//! files is not read for dynamic code or SQL (a generator's own output would
//! swamp the counts); generated files are read for their generator header
//! only.

use crate::extract::{Extractor, Failure, FileInput, Scan};
use crate::report::{
    CodeLanguage, DynamicKind, GeneratorKind, InvisibleLogic, Origin, OrmMappingKind, QueryApi,
    Sections, TemplateKind, WiringKind,
};

mod csharp;
mod files;
mod java;
mod js;
mod literal;
mod php;
mod sql;
mod xml;

#[cfg(test)]
mod tests;

pub struct InvisibleLogicExtractor;

/// What one file contributes: its own section, summed in `finish`.
pub struct Partial {
    found: InvisibleLogic,
    syntax_errors: bool,
}

impl Extractor for InvisibleLogicExtractor {
    type Partial = Partial;

    fn name(&self) -> &'static str {
        "invisible_logic"
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.text().is_some()
            && match file.origin() {
                Origin::FirstParty => files::wants(file),
                Origin::Generated => files::wants_generated(file),
                Origin::Vendored => false,
            }
    }

    fn extract(&self, file: &FileInput) -> Result<Partial, Failure> {
        let text = file.text().ok_or_else(Failure::internal)?;
        let mut found = InvisibleLogic::default();
        let syntax_errors = if file.origin() == Origin::Generated {
            files::read_generated(file, text, &mut found);
            false
        } else {
            files::read(file, text, &mut found)?
        };
        Ok(Partial {
            found,
            syntax_errors,
        })
    }

    fn has_syntax_errors(&self, partial: &Partial) -> bool {
        partial.syntax_errors
    }

    fn finish(&self, partials: Vec<Partial>, _: &Scan, report: &mut Sections) {
        let section = &mut *report.invisible_logic;
        for partial in partials {
            merge(section, partial.found);
        }
    }
}

fn add<K: Ord>(map: &mut std::collections::BTreeMap<K, u64>, key: K, n: u64) {
    if n > 0 {
        *map.entry(key).or_default() += n;
    }
}

/// Sums `from` into `into`.
fn merge(into: &mut InvisibleLogic, from: InvisibleLogic) {
    into.sql.files += from.sql.files;
    for (kind, n) in from.sql.ddl {
        add(&mut into.sql.ddl, kind, n);
    }
    for (dialect, kinds) in from.sql.routines {
        let target = into.sql.routines.entry(dialect).or_default();
        for (kind, n) in kinds {
            add(target, kind, n);
        }
    }
    for (language, embedded) in from.embedded_sql {
        let target = into.embedded_sql.entry(language).or_default();
        target.literals += embedded.literals;
        for (api, n) in embedded.query_apis {
            add(&mut target.query_apis, api, n);
        }
    }
    for (language, kinds) in from.dynamic_code {
        let target = into.dynamic_code.entry(language).or_default();
        for (kind, n) in kinds {
            add(target, kind, n);
        }
    }
    for (kind, n) in from.wiring {
        add(&mut into.wiring, kind, n);
    }
    for (kind, n) in from.templates {
        add(&mut into.templates, kind, n);
    }
    for (kind, n) in from.generators {
        add(&mut into.generators, kind, n);
    }
    for (kind, n) in from.orm_mappings {
        add(&mut into.orm_mappings, kind, n);
    }
}

/// Short adders, so a reader names the fact and not the map.
impl Counts for InvisibleLogic {
    fn literal(&mut self, language: CodeLanguage) {
        self.embedded_sql.entry(language).or_default().literals += 1;
    }

    fn query_api(&mut self, language: CodeLanguage, api: QueryApi, n: u64) {
        if n > 0 {
            add(
                &mut self.embedded_sql.entry(language).or_default().query_apis,
                api,
                n,
            );
        }
    }

    fn dynamic(&mut self, language: CodeLanguage, kind: DynamicKind, n: u64) {
        if n > 0 {
            add(self.dynamic_code.entry(language).or_default(), kind, n);
        }
    }

    fn wiring(&mut self, kind: WiringKind, n: u64) {
        add(&mut self.wiring, kind, n);
    }

    fn template(&mut self, kind: TemplateKind, n: u64) {
        add(&mut self.templates, kind, n);
    }

    fn generator(&mut self, kind: GeneratorKind, n: u64) {
        add(&mut self.generators, kind, n);
    }

    fn orm(&mut self, kind: OrmMappingKind, n: u64) {
        add(&mut self.orm_mappings, kind, n);
    }
}

trait Counts {
    fn literal(&mut self, language: CodeLanguage);
    fn query_api(&mut self, language: CodeLanguage, api: QueryApi, n: u64);
    fn dynamic(&mut self, language: CodeLanguage, kind: DynamicKind, n: u64);
    fn wiring(&mut self, kind: WiringKind, n: u64);
    fn template(&mut self, kind: TemplateKind, n: u64);
    fn generator(&mut self, kind: GeneratorKind, n: u64);
    fn orm(&mut self, kind: OrmMappingKind, n: u64);
}
