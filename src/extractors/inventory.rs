//! Inventory extractor: files, encodings, line endings and code/comment/blank
//! lines per language.
//!
//! Lines are counted with tokei's per-language line parser on the decoded
//! UTF-8 text. That gives the same numbers as tokei's own walk for UTF-8
//! files, and it also counts Shift-JIS, EUC-JP and UTF-16 files, which tokei
//! reads as raw bytes and gets wrong. Lines are attributed to a file's primary
//! language, plus the child languages tokei splits out as blobs (the
//! templates, scripts and styles of a `.vue` or `.svelte` file, and code
//! fences in Markdown): each blob counts under its own language and kind.
//!
//! tokei calls every inline script JavaScript, whatever its `lang`, and does
//! not split an Astro file at all. The regions of `extractors::component`
//! correct both, so TypeScript in a component counts as TypeScript.

use tokei::{Config, LanguageType};

use super::component::{self, ComponentKind, RegionKind, ScriptLanguage};
use super::locales;
use super::role::role_of;
use crate::extract::{Extractor, Failure, FileInput, Ident, Scan};
use crate::extractors::manifests::python::is_requirements_lock;
use crate::report::{
    CodeRole, ComponentCode, DomainFormat, Encoding, FileFacts, LanguageKey, LineCounts,
    LineEnding, Lines, Origin, Sections,
};

pub struct InventoryExtractor;

/// What one file contributes to the inventory.
pub struct Facts {
    version_source: Option<&'static str>,
    id: Option<Ident>,
    language: Option<LanguageType>,
    origin: Origin,
    gitignored: bool,
    size_bytes: u64,
    encoding: Option<Encoding>,
    line_endings: Option<LineEnding>,
    /// The file's primary language counts.
    lines: Option<Lines>,
    /// Child languages tokei split out of the file, in its own order.
    blobs: Vec<(LanguageKey, Lines)>,
    role: CodeRole,
    component: Option<ComponentCode>,
    domain: Option<DomainFormat>,
    locale: Option<locales::Text>,
}

fn lines_of(code: usize, comments: usize, blanks: usize) -> Lines {
    Lines {
        code: code as u64,
        comments: comments as u64,
        blanks: blanks as u64,
    }
}

fn add_lines(total: &mut Lines, part: &Lines) {
    total.code += part.code;
    total.comments += part.comments;
    total.blanks += part.blanks;
}

/// Collects tokei's child-language blobs, including blobs inside a blob, into
/// `out`, and adds their counts to `total`.
fn collect_blobs(
    blobs: &std::collections::BTreeMap<LanguageType, tokei::CodeStats>,
    total: &mut Lines,
    out: &mut Vec<(LanguageKey, Lines)>,
) {
    for (language, stats) in blobs {
        let part = lines_of(stats.code, stats.comments, stats.blanks);
        add_lines(total, &part);
        out.push((LanguageKey::from(*language), part));
        collect_blobs(&stats.blobs, total, out);
    }
}

fn script_key(language: ScriptLanguage) -> LanguageType {
    match language {
        ScriptLanguage::JavaScript => LanguageType::JavaScript,
        ScriptLanguage::TypeScript => LanguageType::TypeScript,
        ScriptLanguage::Tsx => LanguageType::Tsx,
    }
}

/// The counts of a script block, without the rest of the lines its tags are
/// on, which is how tokei counts one.
fn script_lines(language: ScriptLanguage, block: &str) -> Lines {
    let mut block = block;
    if let Some((first, rest)) = block.split_once('\n') {
        if first.trim().is_empty() {
            block = rest;
        }
    }
    if let Some((rest, last)) = block.rsplit_once('\n') {
        if last.trim().is_empty() {
            block = rest;
        }
    }
    if block.trim().is_empty() {
        return Lines::default();
    }
    let stats = script_key(language).parse_from_str(block, &Config::default());
    lines_of(stats.code, stats.comments, stats.blanks)
}

/// Takes at most `part` out of `from`, and returns what was taken.
fn take_lines(from: &mut Lines, part: &Lines) -> Lines {
    let take = |from: &mut u64, n: u64| {
        let taken = n.min(*from);
        *from -= taken;
        taken
    };
    Lines {
        code: take(&mut from.code, part.code),
        comments: take(&mut from.comments, part.comments),
        blanks: take(&mut from.blanks, part.blanks),
    }
}

/// Puts the script lines of a component under the language each script is
/// written in, and counts its code.
fn split_component(
    file: &FileInput,
    kind: ComponentKind,
    text: &str,
    primary: &mut Lines,
    blobs: &mut Vec<(LanguageKey, Lines)>,
) -> ComponentCode {
    let mut component = ComponentCode {
        files: 1,
        ..ComponentCode::default()
    };
    let mut markup = String::new();
    let mut at = 0;
    for block in component::scripts(kind, text) {
        let (start, end) = (block.range.start_byte, block.range.end_byte);
        let code = &text[start..end];
        if block.kind == RegionKind::Expression || code.trim().is_empty() {
            continue;
        }
        component.script_blocks += 1;
        let key = LanguageKey::from(script_key(block.language));
        let lines = script_lines(block.language, code);
        component.script_lines += lines.code;
        if kind == ComponentKind::Astro {
            // Whole lines only: what shares a line with a tag is markup.
            let first = code.find('\n').map(|n| start + n + 1);
            let last = code.rfind('\n').map(|n| start + n + 1);
            if let (Some(first), Some(last)) = (first, last) {
                if first < last {
                    markup.push_str(&text[at..first]);
                    at = last;
                    blobs.push((key, script_lines(block.language, &text[first..last])));
                }
            }
        } else if block.language != ScriptLanguage::JavaScript {
            let javascript = LanguageKey::from(LanguageType::JavaScript);
            if let Some((_, blob)) = blobs.iter_mut().find(|(key, _)| *key == javascript) {
                let moved = take_lines(blob, &lines);
                blobs.push((key, moved));
            }
        }
    }
    if at > 0 {
        markup.push_str(&text[at..]);
        let stats = LanguageType::Astro.parse_from_str(&markup, &Config::default());
        *primary = lines_of(stats.code, stats.comments, stats.blanks);
    }
    let empty = |lines: &Lines| lines.code + lines.comments + lines.blanks == 0;
    blobs.retain(|(_, lines)| !empty(lines));
    let html = LanguageKey::from(LanguageType::Html);
    component.markup_lines = primary.code
        + blobs
            .iter()
            .filter(|(key, _)| *key == html)
            .map(|(_, lines)| lines.code)
            .sum::<u64>();
    if let Ok(scripts) = component::scripts_of(file) {
        component.expressions_not_read = scripts.unread_expressions;
        component.expressions = scripts
            .trees
            .iter()
            .filter(|t| t.kind == RegionKind::Expression)
            .count() as u64;
    }
    component.files_with_code = u64::from(component.script_blocks > 0 || component.expressions > 0);
    component
}

const DOMAIN_EXTENSIONS: &[(DomainFormat, &[&str])] = &[
    (
        DomainFormat::Cad,
        &[
            "dwg", "dxf", "dgn", "jww", "jwc", "sfc", "p21", "step", "stp", "iges", "igs", "ifc",
            "rvt", "skp", "3dm", "sldprt", "sldasm", "catpart",
        ],
    ),
    (
        DomainFormat::Gis,
        &["shp", "geojson", "kml", "kmz", "gpkg", "mbtiles", "osm"],
    ),
    (
        DomainFormat::MedicalImaging,
        &["dcm", "dicom", "nii", "nrrd", "mha"],
    ),
    (
        DomainFormat::Audio,
        &[
            "wav", "mp3", "m4a", "aac", "flac", "ogg", "opus", "aif", "aiff", "wma", "amr", "mid",
            "midi",
        ],
    ),
    (
        DomainFormat::ThreeD,
        &[
            "stl", "3mf", "3ds", "fbx", "gltf", "glb", "dae", "ply", "blend", "usd", "usda",
            "usdc", "usdz", "obj",
        ],
    ),
];

fn domain_format(file: &FileInput) -> Option<DomainFormat> {
    if file.is_foreign() || file.origin() == Origin::Vendored {
        return None;
    }
    // A binary `.obj` is what a compiler writes.
    if file.has_extension("obj") && file.text().is_none() {
        return None;
    }
    DOMAIN_EXTENSIONS
        .iter()
        .find(|(_, extensions)| extensions.iter().any(|e| file.has_extension(e)))
        .map(|(format, _)| *format)
}

// Count candidate inputs independently from successful manifest parsing.
fn version_source(file: &FileInput) -> Option<&'static str> {
    if file.is_foreign() || file.origin() == Origin::Vendored {
        return None;
    }
    let filename = file.name_lowercase();
    [
        "bun.lock",
        "bun.lockb",
        "package-lock.json",
        "npm-shrinkwrap.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "cargo.lock",
        "pubspec.lock",
        "packages.config",
        "packages.lock.json",
        "package.resolved",
        "podfile.lock",
        "composer.lock",
        "poetry.lock",
        "pdm.lock",
        "pipfile.lock",
        "uv.lock",
        "gradle.lockfile",
        "go.sum",
        "gemfile.lock",
    ]
    .into_iter()
    .find(|name| filename == *name)
    .or_else(|| is_requirements_lock(&filename).then_some("requirements.lock"))
}

impl Extractor for InventoryExtractor {
    type Partial = Facts;

    fn name(&self) -> &'static str {
        "inventory"
    }

    /// Every file, so skipped and non-first-party files are inventoried too.
    fn wants(&self, _: &FileInput) -> bool {
        true
    }

    fn lists_nested(&self) -> bool {
        true
    }

    fn extract(&self, file: &FileInput) -> Result<Facts, Failure> {
        let mut blobs = Vec::new();
        let mut component = None;
        let lines = match (file.text(), file.language()) {
            (Some(text), Some(language)) => {
                // tokei splits lines on `\n` only, so classic Mac text (lone
                // `\r`) would count as one line.
                let text = match file.line_endings() {
                    Some(LineEnding::Cr) => text.replace('\r', "\n").into(),
                    _ => std::borrow::Cow::Borrowed(text),
                };
                let stats = language.parse_from_str(&*text, &Config::default());
                let mut primary = lines_of(stats.code, stats.comments, stats.blanks);
                let mut total = primary;
                collect_blobs(&stats.blobs, &mut total, &mut blobs);
                if let Some(kind) = ComponentKind::of(language) {
                    component = Some(split_component(file, kind, &text, &mut primary, &mut blobs));
                }
                Some(primary)
            }
            _ => None,
        };
        Ok(Facts {
            version_source: version_source(file),
            id: file.id().cloned(),
            language: file.language(),
            origin: file.origin(),
            gitignored: file.is_gitignored(),
            size_bytes: file.size_bytes(),
            encoding: file.encoding(),
            line_endings: file.line_endings(),
            lines,
            blobs,
            role: role_of(file),
            component,
            domain: domain_format(file),
            locale: locales::read(file),
        })
    }

    fn finish(&self, partials: Vec<Facts>, scan: &Scan, report: &mut Sections) {
        let inventory = &mut report.inventory;
        inventory.content_locales =
            locales::count(partials.iter().filter_map(|f| f.locale.as_ref()));
        inventory.roots = scan.roots.clone();
        for role in CodeRole::ALL {
            inventory.roles.entry(role).or_default();
        }
        for format in DomainFormat::ALL {
            inventory.domain_files.entry(format).or_default();
        }
        for facts in partials {
            if let Some(kind) = facts.version_source {
                let source = inventory
                    .version_sources
                    .entry(kind.replace(['.', '-'], "_"))
                    .or_default();
                source.detected += 1;
                if let Some(id) = &facts.id {
                    source.files.push(id.clone());
                }
            }
            if let Some(format) = facts.domain {
                *inventory.domain_files.entry(format).or_default() += 1;
            }
            *inventory.origins.entry(facts.origin).or_default() += 1;
            inventory.gitignored_files += u64::from(facts.gitignored);
            if let Some(encoding) = facts.encoding {
                *inventory.encodings.entry(encoding).or_default() += 1;
            }
            if let Some(ending) = facts.line_endings {
                *inventory.line_endings.entry(ending).or_default() += 1;
            }

            let total_lines = facts.lines.map(|primary| {
                let mut total = primary;
                for (_, blob) in &facts.blobs {
                    add_lines(&mut total, blob);
                }
                (primary, total)
            });
            if let Some((primary_lines, all_lines)) = total_lines {
                let all = LineCounts {
                    files: 1,
                    code: all_lines.code,
                    comments: all_lines.comments,
                    blanks: all_lines.blanks,
                };
                if facts.origin != Origin::Vendored {
                    let role = inventory.roles.entry(facts.role).or_default();
                    role.totals.add(&all);
                    let primary = facts
                        .language
                        .map(|l| (LanguageKey::from(l), primary_lines, 1));
                    let blobs = facts.blobs.iter().map(|(key, lines)| (*key, *lines, 0));
                    for (key, lines, files) in primary.into_iter().chain(blobs) {
                        let part = LineCounts {
                            files,
                            code: lines.code,
                            comments: lines.comments,
                            blanks: lines.blanks,
                        };
                        role.kinds.entry(key.kind()).or_default().add(&part);
                        role.languages.entry(key).or_default().add(&part);
                    }
                }
                match facts.origin {
                    Origin::FirstParty => {
                        inventory.totals.add(&all);
                        if let (Some(language), Some(part)) = (facts.language, facts.component) {
                            let all = inventory
                                .components
                                .entry(LanguageKey::from(language))
                                .or_default();
                            all.files += part.files;
                            all.files_with_code += part.files_with_code;
                            all.script_blocks += part.script_blocks;
                            all.script_lines += part.script_lines;
                            all.expressions += part.expressions;
                            all.expressions_not_read += part.expressions_not_read;
                            all.markup_lines += part.markup_lines;
                        }
                        if let Some(language) = facts.language {
                            let key = LanguageKey::from(language);
                            let primary = LineCounts {
                                files: 1,
                                code: primary_lines.code,
                                comments: primary_lines.comments,
                                blanks: primary_lines.blanks,
                            };
                            inventory.kinds.entry(key.kind()).or_default().add(&primary);
                            inventory.languages.entry(key).or_default().add(&primary);
                        }
                        // A blob is not a file of its own: it adds lines to
                        // its language and kind, never to a file count.
                        for (language, blob) in &facts.blobs {
                            let part = LineCounts {
                                files: 0,
                                code: blob.code,
                                comments: blob.comments,
                                blanks: blob.blanks,
                            };
                            inventory
                                .kinds
                                .entry(language.kind())
                                .or_default()
                                .add(&part);
                            inventory.languages.entry(*language).or_default().add(&part);
                        }
                    }
                    Origin::Generated => inventory.generated.add(&all),
                    Origin::Vendored => inventory.vendored.add(&all),
                }
            } else if facts.language.is_none()
                && facts.encoding.is_some()
                && facts.origin == Origin::FirstParty
            {
                inventory.unrecognized_files += 1;
            }

            if let Some(id) = facts.id {
                let mut total = facts.lines;
                if let Some(lines) = &mut total {
                    for (_, blob) in &facts.blobs {
                        add_lines(lines, blob);
                    }
                }
                inventory.files.push(FileFacts {
                    id,
                    language: facts.language.map(LanguageKey::from),
                    origin: facts.origin,
                    role: (facts.origin != Origin::Vendored).then_some(facts.role),
                    gitignored: facts.gitignored,
                    size_bytes: facts.size_bytes,
                    encoding: facts.encoding,
                    line_endings: facts.line_endings,
                    lines: total,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Facts, InventoryExtractor};
    use crate::extract::{Extractor, FileInput};

    fn facts(path: &str, text: &str) -> Facts {
        let file = FileInput::for_test(path, text);
        InventoryExtractor.extract(&file).expect("counts")
    }

    /// Code lines by language: the file's own first.
    fn code(facts: &Facts) -> Vec<(String, u64)> {
        let own = facts.language.map(crate::report::LanguageKey::from);
        let own = own.zip(facts.lines).into_iter();
        own.chain(facts.blobs.iter().copied())
            .map(|(key, lines)| {
                let name = serde_json::to_value(key).unwrap();
                (name.as_str().unwrap().to_string(), lines.code)
            })
            .collect()
    }

    fn owned(expected: &[(&str, u64)]) -> Vec<(String, u64)> {
        expected.iter().map(|(k, n)| (k.to_string(), *n)).collect()
    }

    #[test]
    fn a_typescript_block_of_a_component_counts_as_typescript() {
        let source = "<script setup lang=\"ts\">\nconst a: number = 1\n\n// note\n</script>\n\
                      <template>\n  <p>a</p>\n</template>\n";
        let facts = facts("A.vue", source);
        assert_eq!(
            code(&facts),
            owned(&[("Vue", 4), ("HTML", 1), ("TypeScript", 1)])
        );
        let part = facts.component.unwrap();
        assert_eq!((part.script_blocks, part.script_lines), (1, 1));
        assert_eq!(part.markup_lines, 5);
    }

    #[test]
    fn a_plain_script_stays_javascript() {
        let facts = facts(
            "a.html",
            "<p>a</p>\n<script>\nvar a = 1;\nvar b = 2;\n</script>\n",
        );
        assert!(code(&facts).contains(&("JavaScript".to_string(), 2)));
    }

    #[test]
    fn astro_code_leaves_the_markup_and_no_line_is_lost() {
        let source = "---\nconst a = 1;\n// note\n\nconst b = 2;\n---\n<p>{a}</p>\n\
                      <script>\nconsole.log(1);\n</script>\n";
        let facts = facts("A.astro", source);
        assert_eq!(
            code(&facts),
            owned(&[("Astro", 5), ("TypeScript", 2), ("TypeScript", 1)])
        );
        let all = facts
            .lines
            .into_iter()
            .chain(facts.blobs.iter().map(|b| b.1));
        let total: u64 = all.map(|l| l.code + l.comments + l.blanks).sum();
        assert_eq!(total, source.lines().count() as u64);
        let part = facts.component.unwrap();
        assert_eq!((part.expressions, part.markup_lines), (1, 5));
    }
}
