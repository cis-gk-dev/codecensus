//! Ecosystems extractor: framework and platform indicators per language.
//!
//! Java: Spring Boot and Spring XML, Struts, JSF, EJB, Servlet and JSP, JPA,
//! Hibernate, MyBatis, Lombok, CDI, JAX-RS, application server descriptors,
//! annotation counts and `javax` against `jakarta` imports. C#: WebForms, MVC,
//! Web API, ASP.NET Core, WCF, WinForms, WPF, COM interop, P/Invoke, IIS
//! config, `Global.asax`, Entity Framework 6 and Core, `async` and `await`.
//! JS/TS: React components and hooks, state libraries, jQuery and legacy
//! markers, build tools, module systems, `any`. PHP: frameworks, removed APIs,
//! superglobals, procedural against OO, `eval`, dynamic includes. Dart and
//! Flutter: Flutter and its state, routing and persistence packages, platform
//! folders, widget classes, `dynamic` and `await`. Rust: tokio, actix-web, axum,
//! Rocket, warp, serde, clap, Tauri, Bevy and wasm-bindgen by `use` path and
//! `Cargo.toml` dependency, and counts of `unsafe`, `unwrap` and `expect`.
//! Python: web, data, task and tooling libraries by import and by manifest,
//! `async`, decorators, Python 2 statements. Kotlin: Android, Compose, Ktor,
//! Spring, coroutines, Multiplatform, `data` and `sealed` classes, `suspend`.
//! Machine learning model files and frameworks, for every language, are in
//! `ml.rs`. The `report::ecosystems` types document the output.
//!
//! Facts, not verdicts, and no text from the tree. Every key is a variant of a
//! closed enum picked by a `match` on a fixed string in this folder. An
//! annotation or attribute the vocabulary does not list is counted as `other`
//! and its name is dropped. File and directory names are read to pick a kind
//! (`web.xml`, `Page.aspx`) and never kept.
//!
//! Source is read with tree-sitter (so a name inside a comment or a string is
//! not a hit); config and markup files are read as XML or scanned for `<% %>`
//! blocks. The dependency facts that `manifests` already holds are not read
//! again: a framework a build file declares but no source imports does not
//! show here.
//!
//! To add an ecosystem: a reader module with a `Found` alias over its key
//! enums, a field on [`Partial`], and a fold in `finish`. The map shape and the
//! section wiring stay.

use std::collections::BTreeMap;

use crate::extract::{Extractor, Failure, FileInput, Scan};
use crate::report::{MlFramework, Origin, Sections, Tally};

mod csharp;
mod dart;
mod java;
mod js;
mod kotlin;
mod markup;
mod ml;
mod php;
mod python;
mod rust;
mod swift;

pub struct EcosystemsExtractor;

/// What one file contributes, as the keys it hit and how many times. The same
/// shape for every language: `I` indicators, `A` annotations or attributes,
/// `N` namespaces and `C` counts.
pub(super) struct Found<I, A, N, C> {
    /// True for a source file of the language, counted in `source_files`.
    source: bool,
    syntax_errors: bool,
    indicators: BTreeMap<I, u64>,
    annotations: BTreeMap<A, u64>,
    namespaces: BTreeMap<N, u64>,
    counts: BTreeMap<C, u64>,
    /// Machine learning libraries, which one section holds for all languages.
    ml: BTreeMap<MlFramework, u64>,
}

impl<I: Ord, A: Ord, N: Ord, C: Ord> Found<I, A, N, C> {
    fn new(source: bool) -> Self {
        Self {
            source,
            syntax_errors: false,
            indicators: BTreeMap::new(),
            annotations: BTreeMap::new(),
            namespaces: BTreeMap::new(),
            counts: BTreeMap::new(),
            ml: BTreeMap::new(),
        }
    }

    /// One import or declaration of a machine learning library.
    fn ml(&mut self, framework: Option<MlFramework>) {
        if let Some(framework) = framework {
            *self.ml.entry(framework).or_default() += 1;
        }
    }

    fn evidence(&mut self, indicator: I, n: u64) {
        *self.indicators.entry(indicator).or_default() += n;
    }

    /// One piece of evidence, counted once per file however often it recurs
    /// when it is a file-level fact (a descriptor).
    fn present(&mut self, indicator: I) {
        self.indicators.entry(indicator).or_insert(1);
    }

    fn annotate(&mut self, annotation: A) {
        *self.annotations.entry(annotation).or_default() += 1;
    }

    fn namespace(&mut self, namespace: N) {
        *self.namespaces.entry(namespace).or_default() += 1;
    }

    fn count(&mut self, count: C, n: u64) {
        if n > 0 {
            *self.counts.entry(count).or_default() += n;
        }
    }

    fn is_empty(&self) -> bool {
        !self.source
            && self.indicators.is_empty()
            && self.annotations.is_empty()
            && self.namespaces.is_empty()
            && self.counts.is_empty()
    }
}

/// Folds one file's hits into a section's maps.
fn fold<I: Ord, A: Ord, N: Ord, C: Ord>(
    found: Found<I, A, N, C>,
    source_files: &mut u64,
    indicators: &mut BTreeMap<I, Tally>,
    annotations: &mut BTreeMap<A, u64>,
    namespaces: &mut BTreeMap<N, u64>,
    counts: &mut BTreeMap<C, u64>,
) {
    *source_files += u64::from(found.source);
    for (key, evidence) in found.indicators {
        indicators.entry(key).or_default().add_file(evidence);
    }
    for (key, n) in found.annotations {
        *annotations.entry(key).or_default() += n;
    }
    for (key, n) in found.namespaces {
        *namespaces.entry(key).or_default() += n;
    }
    for (key, n) in found.counts {
        *counts.entry(key).or_default() += n;
    }
}

#[derive(Default)]
pub struct Partial {
    java: Option<java::Found>,
    csharp: Option<csharp::Found>,
    js: Option<js::Found>,
    php: Option<php::Found>,
    dart: Option<dart::Found>,
    kotlin: Option<kotlin::Found>,
    rust: Option<rust::Found>,
    python: Option<python::Found>,
    swift: Option<swift::Found>,
    model: Option<ml::Model>,
}

impl Partial {
    /// Takes the machine learning libraries the language readers found.
    fn take_ml(&mut self) -> BTreeMap<MlFramework, u64> {
        fn of<I, A, N, C>(found: &mut Option<Found<I, A, N, C>>) -> BTreeMap<MlFramework, u64> {
            found
                .as_mut()
                .map(|f| std::mem::take(&mut f.ml))
                .unwrap_or_default()
        }
        let mut all = of(&mut self.java);
        for part in [
            of(&mut self.csharp),
            self.js.as_mut().map(js::Found::take_ml).unwrap_or_default(),
            of(&mut self.dart),
            of(&mut self.kotlin),
            of(&mut self.rust),
            of(&mut self.python),
            of(&mut self.swift),
        ] {
            for (framework, n) in part {
                *all.entry(framework).or_default() += n;
            }
        }
        all
    }
}

/// A first-party text file some language reader wants.
fn is_read(file: &FileInput) -> bool {
    file.text().is_some()
        && file.origin() == Origin::FirstParty
        && (java::wants(file)
            || csharp::wants(file)
            || js::wants(file)
            || php::wants(file)
            || dart::wants(file)
            || rust::wants(file)
            || python::wants(file)
            || kotlin::wants(file)
            || swift::wants(file))
}

impl Extractor for EcosystemsExtractor {
    type Partial = Partial;

    fn name(&self) -> &'static str {
        "ecosystems"
    }

    fn wants(&self, file: &FileInput) -> bool {
        is_read(file) || ml::read_model(file).is_some()
    }

    fn extract(&self, file: &FileInput) -> Result<Partial, Failure> {
        let model = ml::read_model(file);
        if !is_read(file) {
            return Ok(Partial {
                model,
                ..Partial::default()
            });
        }
        let text = file.text().ok_or_else(Failure::internal)?;
        let java = if java::wants(file) {
            Some(java::read(file, text)?)
        } else {
            None
        };
        let csharp = if csharp::wants(file) {
            Some(csharp::read(file, text)?)
        } else {
            None
        };
        let js = if js::wants(file) {
            Some(js::read(file, text)?)
        } else {
            None
        };
        let php = if php::wants(file) {
            Some(php::read(file, text)?)
        } else {
            None
        };
        let dart = if dart::wants(file) {
            Some(dart::read(file, text)?)
        } else {
            None
        };
        let rust = if rust::wants(file) {
            Some(rust::read(file, text)?)
        } else {
            None
        };
        let python = if python::wants(file) {
            Some(python::read(file, text)?)
        } else {
            None
        };
        let swift = if swift::wants(file) {
            Some(swift::read(file, text)?)
        } else {
            None
        };
        let kotlin = if kotlin::wants(file) {
            Some(kotlin::read(file, text)?)
        } else {
            None
        };
        Ok(Partial {
            java,
            csharp,
            js,
            php,
            dart,
            kotlin,
            rust,
            python,
            swift,
            model,
        })
    }

    fn has_syntax_errors(&self, partial: &Partial) -> bool {
        partial.java.as_ref().is_some_and(|f| f.syntax_errors)
            || partial.csharp.as_ref().is_some_and(|f| f.syntax_errors)
            || partial.js.as_ref().is_some_and(js::Found::syntax_errors)
            || partial.php.as_ref().is_some_and(|f| f.syntax_errors)
            || partial.dart.as_ref().is_some_and(|f| f.syntax_errors)
            || partial.kotlin.as_ref().is_some_and(|f| f.syntax_errors)
            || partial.rust.as_ref().is_some_and(|f| f.syntax_errors)
            || partial.python.as_ref().is_some_and(|f| f.syntax_errors)
            || partial.swift.as_ref().is_some_and(|f| f.syntax_errors)
    }

    fn finish(&self, partials: Vec<Partial>, _: &Scan, report: &mut Sections) {
        let section = &mut *report.ecosystems;
        for mut partial in partials {
            for (framework, evidence) in partial.take_ml() {
                let tally = section.machine_learning.frameworks.entry(framework);
                tally.or_default().add_file(evidence);
            }
            if let Some(model) = partial.model.take() {
                let part = model.files;
                let ml = &mut section.machine_learning;
                ml.model_files += part.files;
                ml.model_bytes += part.bytes;
                let all = ml.formats.entry(model.format).or_default();
                all.files += part.files;
                all.bytes += part.bytes;
                all.gitignored += part.gitignored;
                all.lfs_pointers += part.lfs_pointers;
            }
            if let Some(found) = partial.java.filter(|f| !f.is_empty()) {
                let java = &mut section.java;
                fold(
                    found,
                    &mut java.source_files,
                    &mut java.indicators,
                    &mut java.annotations,
                    &mut java.namespaces,
                    &mut java.counts,
                );
            }
            if let Some(found) = partial.csharp.filter(|f| !f.is_empty()) {
                let csharp = &mut section.csharp;
                fold(
                    found,
                    &mut csharp.source_files,
                    &mut csharp.indicators,
                    &mut csharp.attributes,
                    &mut csharp.namespaces,
                    &mut csharp.counts,
                );
            }
            if let Some(found) = partial.js.filter(|f| !f.is_empty()) {
                js::fold(found, &mut section.js);
            }
            if let Some(found) = partial.php.filter(|f| !f.is_empty()) {
                php::fold(found, &mut section.php);
            }
            if let Some(found) = partial.dart.filter(|f| !f.is_empty()) {
                dart::fold(found, &mut section.dart);
            }
            if let Some(found) = partial.rust.filter(|f| !f.is_empty()) {
                rust::fold(found, &mut section.rust);
            }
            if let Some(found) = partial.python.filter(|f| !f.is_empty()) {
                python::fold(found, &mut section.python);
            }
            if let Some(found) = partial.swift.filter(|f| !f.is_empty()) {
                swift::fold(found, &mut section.swift);
            }
            if let Some(found) = partial.kotlin.filter(|f| !f.is_empty()) {
                kotlin::fold(found, &mut section.kotlin);
            }
        }
        dart::drop_platforms_without_dart(&mut section.dart);
        kotlin::drop_without_kotlin(&mut section.kotlin);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod web_tests;
