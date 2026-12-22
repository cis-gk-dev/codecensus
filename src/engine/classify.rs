//! Per-file classification: line endings, minified, generated, vendored.
//!
//! Pure functions over a relative path and decoded text. No I/O, so each rule
//! is unit-testable and cannot leak a path.

use tokei::LanguageType;

use super::vocab::{LanguageKey, LanguageKind, LineEnding, Origin};

/// Extensionless file names (`Dockerfile`, `Jenkinsfile`, `Podfile` and the
/// like) with a well-known language that tokei's name table does not know.
/// Lower-case file names.
const WELL_KNOWN_NAMES: &[(&str, LanguageType)] = &[
    ("jenkinsfile", LanguageType::Groovy),
    ("podfile", LanguageType::Ruby),
    ("gemfile", LanguageType::Ruby),
    ("vagrantfile", LanguageType::Ruby),
    ("brewfile", LanguageType::Ruby),
    ("capfile", LanguageType::Ruby),
    ("fastfile", LanguageType::Ruby),
    ("appfile", LanguageType::Ruby),
    ("deliverfile", LanguageType::Ruby),
    ("matchfile", LanguageType::Ruby),
    ("scanfile", LanguageType::Ruby),
    ("snapfile", LanguageType::Ruby),
    ("dangerfile", LanguageType::Ruby),
    ("guardfile", LanguageType::Ruby),
    ("appraisals", LanguageType::Ruby),
    ("berksfile", LanguageType::Ruby),
    ("puppetfile", LanguageType::Ruby),
    ("steepfile", LanguageType::Ruby),
    ("thorfile", LanguageType::Ruby),
    ("containerfile", LanguageType::Dockerfile),
    ("pipfile", LanguageType::Toml),
    ("tiltfile", LanguageType::Python),
];

/// The language of an extensionless file known by name alone, when tokei's
/// own file-name table does not list it.
pub(super) fn well_known_language(name: &str) -> Option<LanguageType> {
    let lower = name.to_ascii_lowercase();
    WELL_KNOWN_NAMES
        .iter()
        .find(|(known, _)| *known == lower)
        .map(|(_, language)| *language)
}

/// Whether a file named `*.pro`, which tokei calls Prolog, is a program: it has
/// a clause. ProGuard rules and Qt project files share the extension.
pub(super) fn is_prolog(name: &str, text: &str) -> bool {
    !name.to_ascii_lowercase().ends_with(".pro") || text.contains(":-")
}

/// The language an interpreter path or name runs: `python3.12`,
/// `/usr/bin/node`, `bash`.
fn interpreter_language(word: &str) -> Option<LanguageType> {
    let base = word.rsplit('/').next().unwrap_or(word).to_ascii_lowercase();
    let stem = base.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    Some(match stem {
        "node" | "nodejs" | "bun" => LanguageType::JavaScript,
        "ts-node" | "tsx" | "deno" => LanguageType::TypeScript,
        "python" | "pypy" => LanguageType::Python,
        "ruby" | "rake" | "jruby" => LanguageType::Ruby,
        "perl" => LanguageType::Perl,
        "php" => LanguageType::Php,
        "lua" | "luajit" => LanguageType::Lua,
        "bash" => LanguageType::Bash,
        "sh" | "dash" | "ash" => LanguageType::Sh,
        "zsh" => LanguageType::Zsh,
        "ksh" => LanguageType::Ksh,
        "csh" | "tcsh" => LanguageType::CShell,
        "fish" => LanguageType::Fish,
        "groovy" => LanguageType::Groovy,
        "pwsh" | "powershell" => LanguageType::PowerShell,
        "rscript" | "r" => LanguageType::R,
        "scala" => LanguageType::Scala,
        "swift" => LanguageType::Swift,
        "dart" => LanguageType::Dart,
        "elixir" | "escript" => LanguageType::Elixir,
        "julia" => LanguageType::Julia,
        "tclsh" | "wish" => LanguageType::Tcl,
        "awk" | "gawk" | "mawk" => LanguageType::AWK,
        "just" => LanguageType::Just,
        "ocaml" | "ocamlrun" => LanguageType::OCaml,
        "crystal" => LanguageType::Crystal,
        _ => return None,
    })
}

/// The language of a `#!` line's interpreter. Handles a direct path
/// (`#!/usr/local/bin/node`), `env` (`#!/usr/bin/env python3`) and `env` with
/// options or assignments (`#!/usr/bin/env -S node --flag`).
pub(super) fn shebang_language(line: &str) -> Option<LanguageType> {
    let rest = line.trim_end().strip_prefix("#!")?;
    let mut words = rest.split_whitespace();
    let first = words.next()?;
    let base = first.rsplit('/').next().unwrap_or(first);
    if base == "env" {
        let word = words.find(|word| !word.starts_with('-') && !word.contains('='))?;
        interpreter_language(word)
    } else {
        interpreter_language(first)
    }
}

/// Directory names (any depth) whose content is third-party code.
const VENDORED_DIRS: &[&str] = &[
    "node_modules",
    "vendor",
    "third_party",
    "third-party",
    "thirdparty",
    "bower_components",
    "jspm_packages",
    "pods",
    "carthage",
];

/// Directory names (any depth) that hold tool output.
const GENERATED_DIRS: &[&str] = &[
    "generated",
    "generated-sources",
    "generated-test-sources",
    "generated_sources",
    "__generated__",
];

/// Lower-case file-name suffixes of known generator output and lockfiles.
const GENERATED_SUFFIXES: &[&str] = &[
    ".designer.cs",
    ".designer.vb",
    ".g.cs",
    ".g.i.cs",
    ".pb.go",
    ".pb.cc",
    ".pb.h",
    "_pb2.py",
    "_pb2_grpc.py",
    // Source maps: build output of a bundler or transpiler.
    ".map",
];

const GENERATED_NAMES: &[&str] = &[
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "composer.lock",
    "cargo.lock",
    "gemfile.lock",
    "poetry.lock",
    "packages.lock.json",
    "gradle.lockfile",
];

/// Lower-case phrases that mark a file as tool output when they sit in a
/// comment near the top.
const GENERATED_MARKERS: &[&str] = &[
    "@generated",
    "<auto-generated",
    "auto-generated",
    "autogenerated",
    "auto generated",
    "automatically generated",
    "do not edit",
    "code generated by",
    "generated by",
    "this file was generated",
    "this file is generated",
];

const COMMENT_STARTS: &[&str] = &["//", "/*", "*", "#", "<!--", "--", "'", ";", "%", "rem "];

/// Lines of a file's top that may hold a generated-code marker.
const HEADER_LINES: usize = 20;

/// Origin from the path alone. `dirs` are the directory names between the
/// scan root and the file, `name` is the file name.
pub(super) fn origin_from_path(dirs: &[String], name: &str) -> Origin {
    let lower_dirs: Vec<String> = dirs.iter().map(|d| d.to_ascii_lowercase()).collect();
    let name = name.to_ascii_lowercase();

    let vendored_dir = lower_dirs
        .iter()
        .any(|d| VENDORED_DIRS.contains(&d.as_str()))
        || lower_dirs
            .windows(2)
            .any(|pair| pair[0] == "wwwroot" && pair[1] == "lib");
    if vendored_dir || is_vendored_bundle(&name) {
        return Origin::Vendored;
    }

    let generated_dir = lower_dirs
        .iter()
        .any(|d| GENERATED_DIRS.contains(&d.as_str()));
    let generated_name = GENERATED_NAMES.contains(&name.as_str())
        || GENERATED_SUFFIXES.iter().any(|s| name.ends_with(s))
        || name.contains(".generated.");
    if generated_dir || generated_name {
        return Origin::Generated;
    }
    Origin::FirstParty
}

/// Committed third-party bundles: `*.min.js`, `*-min.css`, `jquery-3.6.0.js`.
fn is_vendored_bundle(lower_name: &str) -> bool {
    let bundle_ext = lower_name.ends_with(".js") || lower_name.ends_with(".css");
    (bundle_ext && (lower_name.contains(".min.") || lower_name.contains("-min.")))
        || (lower_name.ends_with(".js") && lower_name.starts_with("jquery"))
}

/// True when a comment in the first lines says a tool wrote the file, or
/// an HTML file declares a generator with non-empty content in its head.
pub(super) fn has_generated_header(file_name: &str, text: &str) -> bool {
    let comment = text.lines().take(HEADER_LINES).any(|line| {
        let line = line.trim_start().to_ascii_lowercase();
        COMMENT_STARTS.iter().any(|start| line.starts_with(start))
            && GENERATED_MARKERS.iter().any(|marker| line.contains(marker))
    });
    if comment {
        return true;
    }
    let lower_name = file_name.to_ascii_lowercase();
    if !(lower_name.ends_with(".html") || lower_name.ends_with(".htm")) {
        return false;
    }
    let head: String = text
        .lines()
        .take(HEADER_LINES)
        .collect::<Vec<_>>()
        .join("\n")
        .to_ascii_lowercase();
    let mut rest = head.as_str();
    while let Some(start) = rest.find("<meta") {
        rest = &rest[start + 5..];
        let end = rest.find('>').unwrap_or(rest.len());
        let compact: String = rest[..end].chars().filter(|c| !c.is_whitespace()).collect();
        rest = &rest[end..];
        let names_generator = compact.contains("name=\"generator\"")
            || compact.contains("name='generator'")
            || compact.contains("name=generator");
        let has_content = compact.contains("content=")
            && !compact.contains("content=\"\"")
            && !compact.contains("content=''");
        if names_generator && has_content {
            return true;
        }
    }
    false
}

pub(super) fn line_ending(text: &str) -> LineEnding {
    let bytes = text.as_bytes();
    let (mut lf, mut crlf, mut cr) = (0usize, 0usize, 0usize);
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => {
                crlf += 1;
                i += 1;
            }
            b'\r' => cr += 1,
            b'\n' => lf += 1,
            _ => {}
        }
        i += 1;
    }
    match (lf > 0, crlf > 0, cr > 0) {
        (false, false, false) => LineEnding::NoBreak,
        (true, false, false) => LineEnding::Lf,
        (false, true, false) => LineEnding::Crlf,
        (false, false, true) => LineEnding::Cr,
        _ => LineEnding::Mixed,
    }
}

/// Formats whose long lines are the format or its values, not minification: a
/// mysqldump `INSERT` holds thousands of rows on one line, a committed API dump
/// is one line of JSON, and an environment file can hold a whole key file in
/// one value. Prose with one paragraph per line is the same case. Their facts
/// are still wanted.
fn is_line_shape_exempt(file_name: &str, language: Option<LanguageType>) -> bool {
    const EXTENSIONS: &[&str] = &[
        "sql",
        "json",
        "env",
        "properties",
        "ini",
        "toml",
        "yml",
        "yaml",
    ];
    let lower = file_name.to_ascii_lowercase();
    language.is_some_and(|l| LanguageKey::from(l).kind() == LanguageKind::Prose)
        || lower.starts_with(".env")
        || lower
            .rsplit_once('.')
            .is_some_and(|(_, ext)| EXTENSIONS.contains(&ext))
}

/// Longest average line, in characters, that a person or a formatter writes.
const MAX_AVERAGE_LINE: usize = 200;

/// Minified or machine-flattened text: a kilobyte or more at an average line
/// length no human editor produces. Characters count, not bytes, so Japanese
/// text gets the same limit as English. A long line of prose, such as a
/// paragraph in a string literal, counts as an empty one.
pub(super) fn is_minified(file_name: &str, language: Option<LanguageType>, text: &str) -> bool {
    const MIN_BYTES: usize = 1024;
    if text.len() < MIN_BYTES || is_line_shape_exempt(file_name, language) {
        return false;
    }
    let (mut lines, mut chars) = (0usize, 0usize);
    for line in text.lines() {
        lines += 1;
        let length = line.chars().count();
        if length <= MAX_AVERAGE_LINE || !is_prose(line, length) {
            chars += length;
        }
    }
    chars / lines.max(1) > MAX_AVERAGE_LINE
}

/// At least four in five characters are letters, spaces or not ASCII. Minified
/// code, markup and path data stay under seven in ten: the rest is punctuation
/// and digits.
fn is_prose(line: &str, length: usize) -> bool {
    let words = line
        .chars()
        .filter(|c| c.is_ascii_alphabetic() || *c == ' ' || !c.is_ascii())
        .count();
    words * 5 >= length * 4
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(path: &str) -> (Vec<String>, String) {
        let mut parts: Vec<String> = path.split('/').map(String::from).collect();
        let name = parts.pop().unwrap();
        (parts, name)
    }

    fn origin(path: &str) -> Origin {
        let (d, n) = dirs(path);
        origin_from_path(&d, &n)
    }

    #[test]
    fn vendored_directories_and_bundles() {
        assert_eq!(origin("web/node_modules/x/index.js"), Origin::Vendored);
        assert_eq!(origin("lib/Vendor/a.php"), Origin::Vendored);
        assert_eq!(origin("third_party/z/a.c"), Origin::Vendored);
        assert_eq!(origin("src/wwwroot/lib/bootstrap/a.js"), Origin::Vendored);
        assert_eq!(origin("static/app.min.js"), Origin::Vendored);
        assert_eq!(origin("static/jquery-3.6.0.js"), Origin::Vendored);
        assert_eq!(origin("src/wwwroot/app.js"), Origin::FirstParty);
    }

    #[test]
    fn generated_names_and_directories() {
        assert_eq!(origin("a/Form1.Designer.cs"), Origin::Generated);
        assert_eq!(origin("a/api.pb.go"), Origin::Generated);
        assert_eq!(origin("package-lock.json"), Origin::Generated);
        assert_eq!(origin("web/app.js.map"), Origin::Generated);
        assert_eq!(origin("target/generated-sources/A.java"), Origin::Generated);
        assert_eq!(origin("src/Main.java"), Origin::FirstParty);
    }

    #[test]
    fn well_known_extensionless_names_get_a_language() {
        assert_eq!(
            well_known_language("Jenkinsfile"),
            Some(LanguageType::Groovy)
        );
        assert_eq!(well_known_language("Gemfile"), Some(LanguageType::Ruby));
        assert_eq!(well_known_language("Podfile"), Some(LanguageType::Ruby));
        assert_eq!(
            well_known_language("Containerfile"),
            Some(LanguageType::Dockerfile)
        );
        assert_eq!(well_known_language("Pipfile"), Some(LanguageType::Toml));
        assert_eq!(well_known_language("notes"), None);
    }

    #[test]
    fn shebang_lines_map_to_interpreters() {
        assert_eq!(
            shebang_language("#!/usr/bin/env node"),
            Some(LanguageType::JavaScript)
        );
        assert_eq!(
            shebang_language("#!/usr/bin/env -S node --experimental"),
            Some(LanguageType::JavaScript)
        );
        assert_eq!(
            shebang_language("#!/usr/local/bin/ts-node"),
            Some(LanguageType::TypeScript)
        );
        assert_eq!(
            shebang_language("#!/usr/bin/env ruby -w"),
            Some(LanguageType::Ruby)
        );
        assert_eq!(
            shebang_language("#!/usr/bin/php8.2"),
            Some(LanguageType::Php)
        );
        assert_eq!(shebang_language("#!/bin/bash -e"), Some(LanguageType::Bash));
        assert_eq!(
            shebang_language("#!/usr/bin/env Rscript"),
            Some(LanguageType::R)
        );
        assert_eq!(
            shebang_language("#!/usr/bin/env FOO=1 node"),
            Some(LanguageType::JavaScript)
        );
        assert_eq!(shebang_language("#!/usr/bin/env nonsense"), None);
        assert_eq!(shebang_language("not a shebang"), None);
    }

    #[test]
    fn vendored_wins_over_generated() {
        assert_eq!(origin("vendor/generated/a.php"), Origin::Vendored);
    }

    #[test]
    fn generated_header_only_counts_in_a_top_comment() {
        assert!(has_generated_header(
            "Api.java",
            "// Code generated by protoc. DO NOT EDIT.\npackage a\n"
        ));
        assert!(has_generated_header(
            "A.java",
            "/* <auto-generated> */\nclass A {}\n"
        ));
        assert!(has_generated_header("a.py", "# @generated\nx = 1\n"));
        assert!(!has_generated_header(
            "A.java",
            "class A {\n  String s = \"generated by hand\";\n}\n"
        ));
        assert!(has_generated_header(
            "docs/architecture.html",
            "<html><head><meta content=\"archify 2.0\" name=\"generator\"></head></html>"
        ));
        assert!(!has_generated_header(
            "site/index.html",
            "<meta name=\"generator\" content=\"\">"
        ));
        assert!(!has_generated_header(
            "src/app.js",
            "<meta name=\"generator\" content=\"x\">"
        ));
        let deep = format!("{}// generated by x\n", "int a;\n".repeat(30));
        assert!(!has_generated_header("A.java", &deep));
    }

    #[test]
    fn line_endings() {
        assert_eq!(line_ending("a\nb\n"), LineEnding::Lf);
        assert_eq!(line_ending("a\r\nb\r\n"), LineEnding::Crlf);
        assert_eq!(line_ending("a\rb\r"), LineEnding::Cr);
        assert_eq!(line_ending("a\r\nb\nc\r"), LineEnding::Mixed);
        assert_eq!(line_ending("a\nb\r\n"), LineEnding::Mixed);
        assert_eq!(line_ending("single line"), LineEnding::NoBreak);
        assert_eq!(line_ending(""), LineEnding::NoBreak);
    }

    #[test]
    fn minified_needs_size_and_long_lines() {
        let flat = "a=1;".repeat(600);
        let js = Some(LanguageType::JavaScript);
        assert!(is_minified("a.js", js, &flat));
        assert!(!is_minified("a.js", js, "a=1;"));
        assert!(!is_minified("a.js", js, &"var x = 1;\n".repeat(500)));
        assert!(!is_minified("dump.sql", Some(LanguageType::Sql), &flat));
        assert!(!is_minified("api.JSON", Some(LanguageType::Json), &flat));
        assert!(!is_minified(".env.local", None, &flat));
        assert!(is_minified("rows.xyz", None, &flat));
    }

    #[test]
    fn long_prose_lines_are_not_minified_code() {
        let english = "You are a patient tutor, and you explain each step before the next. ";
        let japanese = "あなたは丁寧な家庭教師です。次の手順に進む前に、必ず説明してください。";
        for paragraph in [english.repeat(8), japanese.repeat(12)] {
            let source = format!(
                "export const PROMPT = `\n{}`;\n",
                format!("{paragraph}\n").repeat(6)
            );
            assert!(!is_minified(
                "prompt.ts",
                Some(LanguageType::TypeScript),
                &source
            ));
            assert!(!is_minified(
                "notes.md",
                Some(LanguageType::Markdown),
                &source
            ));
        }
    }

    #[test]
    fn a_japanese_line_gets_the_same_limit_as_an_english_one() {
        let row = "番号1;状態=済;担当=営業;".repeat(8);
        assert!(row.len() > 200 && row.chars().count() < 200);
        assert!(!is_minified(
            "rows.txt2",
            None,
            &format!("{row}\n").repeat(9)
        ));
    }

    #[test]
    fn a_bundle_with_text_in_it_is_still_minified() {
        let code = "function a(b,c){return b[c]||(b[c]=d(e(c),{f:1,g:2}))}".repeat(40);
        let bundle = format!(
            "{code}\nvar t=\"{}\";{code}\n",
            "Try again later. ".repeat(40)
        );
        assert!(is_minified(
            "app.js",
            Some(LanguageType::JavaScript),
            &bundle
        ));
        let path = "<path d=\"M12 3.5 L4.2 5 C1 2 3 4 5 6Z\"/>".repeat(60);
        assert!(is_minified("logo.svg", Some(LanguageType::Svg), &path));
    }
}
