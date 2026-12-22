//! Hostile files, one shape per test: the time every extractor takes grows as
//! the file does. A rule that looks back over the file for each thing it finds
//! is quadratic, and a crafted file of 2 MB then holds a scan for minutes.
//!
//! Each test compares two sizes and not a time with a clock, so a loaded
//! machine slows both alike.

use std::time::{Duration, Instant};

use super::registry;
use crate::extract::FileInput;

/// The best of three runs, the one other work on the machine disturbed least.
/// Every run gets a new file, so no extractor finds what another one kept.
fn times(path: &str, text: &str) -> Vec<Option<Duration>> {
    let mut best = Vec::new();
    for _ in 0..3 {
        let file = FileInput::for_test(path, text);
        // The parser has a time limit of its own.
        let _ = super::parse::source_trees(&file);
        for (at, extractor) in registry().extractors().iter().enumerate() {
            let took = extractor.wants(&file).then(|| {
                let started = Instant::now();
                assert!(extractor.extract(&file).is_ok(), "{path}: extractor {at}");
                started.elapsed()
            });
            match best.get_mut(at) {
                None => best.push(took),
                Some(least) => *least = took.min(*least),
            }
        }
    }
    best
}

/// Four times the input takes a linear extractor 4 times as long and a
/// quadratic one 16. The allowance on top is for runs too short to compare.
fn assert_linear(path: &str, n: usize, text: impl Fn(usize) -> String) {
    let small = times(path, &text(n));
    let large = times(path, &text(4 * n));
    assert!(
        small.iter().any(Option::is_some),
        "no extractor reads {path}"
    );
    for (at, (small, large)) in small.iter().zip(&large).enumerate() {
        let (Some(small), Some(large)) = (small, large) else {
            continue;
        };
        assert!(
            *large < 9 * *small + Duration::from_millis(150),
            "{path}: extractor {at} took {small:?} for {n} and {large:?} for {}",
            4 * n
        );
    }
}

#[test]
fn comments_before_a_rust_function() {
    assert_linear("src/lib.rs", 1_000, |n| {
        format!("struct A;\n{}fn a() {{}}\n", "//\n".repeat(n))
    });
}

#[test]
fn comments_before_a_rust_module() {
    assert_linear("src/lib.rs", 1_000, |n| {
        format!("struct A;\n{}mod a;\n", "//\n".repeat(n))
    });
}

#[test]
fn workflow_steps_that_read_a_matrix() {
    assert_linear(".github/workflows/ci.yml", 300, |n| {
        format!(
            "jobs:\n t:\n  strategy:\n   matrix:\n    node:\n{}  steps:\n{}",
            "     - 20\n".repeat(n),
            "  - with:\n     node-version: ${{ matrix.node }}\n".repeat(n)
        )
    });
}

#[test]
fn astro_imports_and_expressions() {
    assert_linear("src/a.astro", 400, |n| {
        let imports: String = (0..n)
            .map(|i| format!("import a{i} from 'p{i}';\n"))
            .collect();
        format!("---\n{imports}---\n{}", "{a}\n".repeat(4 * n))
    });
}

#[test]
fn script_imports_and_calls() {
    assert_linear("src/a.js", 400, |n| {
        let imports: String = (0..n)
            .map(|i| format!("import a{i} from 'p{i}';\n"))
            .collect();
        format!("{imports}{}", "a.get('/x', b);\n".repeat(n))
    });
}

#[test]
fn settings_of_an_xml_file() {
    assert_linear("web.config", 1_000, |n| {
        format!(
            "<configuration><appSettings>\n{}</appSettings></configuration>\n",
            "<add key=\"a\" value=\"b\"/>\n".repeat(n)
        )
    });
}

#[test]
fn settings_of_a_json_file() {
    assert_linear("appsettings.json", 500, |n| {
        let keys: Vec<String> = (0..n).map(|i| format!("\"k{i}\": \"v{i}\"")).collect();
        format!("{{\n{}\n}}\n", keys.join(",\n"))
    });
}

#[test]
fn dependencies_of_a_manifest() {
    assert_linear("package.json", 500, |n| {
        let names: Vec<String> = (0..n).map(|i| format!("\"p{i}\": \"1.0.0\"")).collect();
        format!("{{\"dependencies\": {{\n{}\n}}}}\n", names.join(",\n"))
    });
}

#[test]
fn bindings_of_a_worker() {
    assert_linear("wrangler.jsonc", 500, |n| {
        let names: Vec<String> = (0..n)
            .map(|i| format!("{{\"binding\": \"K{i}\"}}"))
            .collect();
        format!("{{\"kv_namespaces\": [\n{}\n]}}\n", names.join(",\n"))
    });
}

#[test]
fn lockfile_entries_that_name_a_package_with_many_versions() {
    let packages = |n: usize, entry: &str| -> String {
        (0..n)
            .map(|i| format!("[[package]]\nname = \"b\"\nversion = \"1.{i}.0\"\n{entry}\n"))
            .collect()
    };
    assert_linear("Cargo.lock", 1_000, |n| {
        let project = "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n";
        let needs = "\"b\",\n".repeat(n);
        format!("{project}dependencies = [\n{needs}]\n{}", packages(n, ""))
    });
    assert_linear("uv.lock", 1_500, |n| {
        packages(n, "dependencies = [{ name = \"b\" }]")
    });
}

#[test]
fn markup_with_tags_that_never_close() {
    for tag in ["<img src='", "<script>", "<!-- ", "<a b=\"c\" ", "<%", "</"] {
        assert_linear("index.html", 2_000, |n| tag.repeat(n));
    }
}

#[test]
fn a_page_of_scripts() {
    assert_linear("index.html", 1_000, |n| {
        "<script src=\"https://a.co/x\">a < b;</script>\n".repeat(n)
    });
}

#[test]
fn addresses_in_json() {
    assert_linear("config/a.json", 1_000, |n| {
        let items: Vec<String> = (0..n).map(|i| format!("\"https://a{i}.co/x\"")).collect();
        format!("[{}]", items.join(",\n"))
    });
}

#[test]
fn commands_of_a_dockerfile() {
    assert_linear("Dockerfile", 1_000, |n| {
        format!("FROM a\nRUN {}\n", "gh api https://a.co/x && ".repeat(n))
    });
}

#[test]
fn statements_of_a_migration() {
    for statement in [
        "CREATE TABLE a (b int);\n",
        "CREATE GLOBAL ",
        "ALTER TABLE a RENAME TO b;\n",
        "CREATE TABLE \"",
        "CREATE TRIGGER a BEGIN $$ ",
    ] {
        assert_linear("migrations/1.sql", 1_000, |n| statement.repeat(n));
    }
}

#[test]
fn tables_in_strings_of_code() {
    assert_linear("src/a.ts", 500, |n| {
        format!("db.exec(`{}`);\n", "CREATE TABLE a (b int); ".repeat(n))
    });
    assert_linear("src/a.ts", 100, |n| {
        format!(
            "x = {}`create`{};\n",
            "`create ${".repeat(n),
            "}`".repeat(n)
        )
    });
}

#[test]
fn path_comparisons_of_a_middleware() {
    assert_linear("src/middleware.ts", 300, |n| {
        (0..n)
            .map(|i| format!("if (pathname === '/a{i}') fetch(hooks.webhookUrl);\n"))
            .collect()
    });
}

/// Text with nothing to split it at: no space, no line end, no quote that
/// closes. A rule that reads up to the next separator reads the whole rest.
const UNBROKEN: &[&str] = &[
    "$c",
    "$c$",
    "create $c$",
    "https://",
    "a.",
    "a,",
    "a:",
    "/*",
    "--",
    "#",
    "'",
    "\"",
    "`",
    "\\'",
    "(",
    "[",
    "{",
    "<",
    "<a",
    "<!--",
    "${",
    "`${",
    "E'",
    "$$",
];

fn assert_unbroken(paths: &[&str], n: usize) {
    for path in paths {
        for piece in UNBROKEN {
            assert_linear(path, n, |n| piece.repeat(n));
        }
    }
}

#[test]
fn a_long_word_after_a_word_of_a_rule() {
    for (path, start, piece) in [
        ("migrations/1.sql", "create ", "$c"),
        ("migrations/1.sql", "create table ", "a."),
        ("Dockerfile", "RUN gh ", "https://"),
        ("Dockerfile", "RUN gh ", "http://https://"),
        ("src/a.ts", "x = 'create ", "$c"),
    ] {
        assert_linear(path, 40_000, |n| format!("{start}{}", piece.repeat(n)));
    }
}

#[test]
fn strings_inside_strings() {
    for open in ["`a ${", "f(`a ${", "`create table ${a ? "] {
        assert_linear("src/a.ts", 1_000, |n| {
            let close = if open.starts_with('f') { "}`)" } else { "}`" };
            let close = if open.ends_with("? ") {
                " : ''}`"
            } else {
                close
            };
            format!("x = {}b{};\n", open.repeat(n), close.repeat(n))
        });
    }
}

#[test]
fn unbroken_text_in_sql_and_settings() {
    assert_unbroken(
        &[
            "migrations/1.sql",
            "Dockerfile",
            ".env",
            "config/a.properties",
            "config/a.yaml",
            "scripts/a.sh",
            "Makefile",
            "index.html",
            "docs/a.md",
        ],
        3_000,
    );
}

#[test]
fn unbroken_text_in_migrations_in_code() {
    assert_unbroken(
        &[
            "db/migrate/1.rb",
            "migrations/1.go",
            "migrations/1.xml",
            "db/changelog/a.yaml",
        ],
        3_000,
    );
}

#[test]
fn joined_strings_in_a_migration() {
    assert_linear("migrations/1.ts", 10_000, |n| {
        format!(
            "export const up = (q) => q(\n{}\"\");\n",
            "\"a\" +\n".repeat(n)
        )
    });
}

#[test]
fn quotes_that_never_close_in_sql() {
    assert_linear("db/a.sql", 10_000, |n| {
        format!("SELECT {}'a", "'\\' x', ".repeat(n))
    });
}

#[test]
fn unbroken_text_in_source() {
    assert_unbroken(
        &[
            "src/a.ts",
            "src/worker.js",
            "src/a.vue",
            "src/a.rs",
            "src/a.java",
            "src/a.kt",
            "src/a.dart",
            "migrations/1.py",
            "database/migrations/1.php",
            "next.config.js",
            "wrangler.jsonc",
            "db/a.sql",
        ],
        300,
    );
}
