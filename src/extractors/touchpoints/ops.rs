//! Operations and build facts: observability libraries and config, database
//! migration tools and files, signing and store-upload settings, lint and
//! format configs, toolchain pin files, Docker image pinning and CI test
//! commands. Every count is evidence occurrences or matching files; no name
//! of a dependency, file or setting is kept.
//!
//! A library name counts as a whole word ([`count_words`]) and only where it is
//! evidence of use: in an import line of a source file, or in a manifest,
//! build, CI, container, deployment or configuration file ([`Reading`]).

use crate::extract::FileInput;
use crate::extractors::manifests;
use crate::report::OpsFacts;

use super::{code, config, delivery, scope};

/// Observability library tokens per category, lowercase, matched as whole
/// words.
const OBSERVABILITY: &[(&str, &[&str])] = &[
    (
        "logging",
        &[
            "log4j",
            "logback",
            "slf4j",
            "java.util.logging",
            "winston",
            "pino",
            "log4js",
            "bunyan",
            "logrus",
            "go.uber.org/zap",
            "zerolog",
            "log4net",
            "nlog",
            "serilog",
            "monolog",
            "structlog",
            "loguru",
            "env_logger",
            "python logging",
            "import logging",
        ],
    ),
    (
        "metrics",
        &[
            "micrometer",
            "prometheus",
            "dropwizard.metrics",
            "metrics-core",
            "statsd",
            "datadog",
            "graphite",
            "prom-client",
            "newrelic",
            "new-relic",
            "kamon",
        ],
    ),
    (
        "tracing",
        &[
            "opentelemetry",
            "opentracing",
            "jaeger",
            "zipkin",
            "spring-cloud-sleuth",
            "aws-xray",
            "dd-trace",
            "tracing-subscriber",
            "tracing-opentelemetry",
        ],
    ),
    (
        "error_reporting",
        &[
            "sentry",
            "rollbar",
            "bugsnag",
            "airbrake",
            "honeybadger",
            "raygun",
            "exceptionless",
            "crashlytics",
            "elmah",
        ],
    ),
    (
        "alerting",
        &[
            "alertmanager",
            "pagerduty",
            "opsgenie",
            "grafana",
            "victorops",
            "alerta",
        ],
    ),
];

/// Observability configuration files, by lower-case file name.
const OBSERVABILITY_CONFIG_FILES: &[&str] = &[
    "log4j2.xml",
    "log4j2.properties",
    "log4j.properties",
    "logback.xml",
    "logback-spring.xml",
    "prometheus.yml",
    "prometheus.yaml",
    "alertmanager.yml",
    "alertmanager.yaml",
    "otel-collector.yaml",
    "otel-collector.yml",
    "otel-collector-config.yaml",
    "otel-collector-config.yml",
    "datadog.yaml",
    "datadog.yml",
    "fluentd.conf",
    "fluent-bit.conf",
    "vector.toml",
    "filebeat.yml",
    "filebeat.yaml",
    "logstash.conf",
];

/// Database migration tool tokens.
const MIGRATION_TOOLS: &[&str] = &[
    "flyway",
    "flywaydb",
    "liquibase",
    "alembic",
    "prisma migrate",
    "prisma/migrations",
    "knex",
    "typeorm",
    "sequelize",
    "django.db.migrations",
    "diesel_migrations",
    "sqlx::migrate",
    "sqlx migrate",
    "refinery",
    "goose",
    "golang-migrate",
    "entityframeworkcore",
    "activerecord::migration",
    "active_record/migration",
    "doctrine/migrations",
    "doctrine_migration",
];

/// Fastlane files, by lower-case file name.
const FASTLANE_FILES: &[&str] = &[
    "fastfile",
    "appfile",
    "matchfile",
    "deliverfile",
    "scanfile",
    "snapfile",
    "gymfile",
    "pilotfile",
    "precheckfile",
    "supplyfile",
];

/// Lint and format configuration files, by exact lower-case file name.
const LINT_CONFIG_FILES: &[&str] = &[
    "ruff.toml",
    ".ruff.toml",
    ".flake8",
    "pylintrc",
    ".pylintrc",
    "mypy.ini",
    ".golangci.yml",
    ".golangci.yaml",
    ".rubocop.yml",
    ".rubocop.yaml",
    ".clang-format",
    ".clang-tidy",
    "rustfmt.toml",
    ".rustfmt.toml",
    "clippy.toml",
    "biome.json",
    "biome.jsonc",
    "tslint.json",
    "detekt.yml",
    "detekt.yaml",
    ".editorconfig",
    ".swiftlint.yml",
    ".swiftlint.yaml",
    "phpcs.xml",
    "phpcs.xml.dist",
    ".php-cs-fixer.php",
    ".php-cs-fixer.dist.php",
    "pint.json",
    "checkstyle.xml",
    "pmd.xml",
    "scalafmt.conf",
    ".sqlfluff",
    "hadolint.yaml",
    ".yamllint",
    ".yamllint.yml",
    ".markdownlint.json",
    ".markdownlint.yaml",
];

/// Lint and format configuration files, by lower-case file-name prefix.
const LINT_CONFIG_PREFIXES: &[&str] = &[
    ".eslintrc",
    "eslint.config.",
    ".prettierrc",
    "prettier.config.",
    ".stylelintrc",
];

/// Toolchain pin files, by lower-case file name.
const TOOLCHAIN_PIN_FILES: &[&str] = &[
    ".nvmrc",
    ".node-version",
    ".tool-versions",
    ".mise.toml",
    "mise.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
    ".fvmrc",
    ".flutter-version",
    "global.json",
    ".python-version",
    ".ruby-version",
    ".java-version",
    ".sdkmanrc",
    ".go-version",
];

/// CI test command tokens. A line that names any of them counts once.
const TEST_COMMANDS: &[&str] = &[
    "npm test",
    "npm run test",
    "yarn test",
    "yarn run test",
    "pnpm test",
    "pnpm run test",
    "vitest",
    "jest",
    "mocha",
    "mvn test",
    "mvn verify",
    "gradle test",
    "gradlew test",
    "gradle check",
    "gradlew check",
    "pytest",
    "tox",
    "go test",
    "cargo test",
    "dotnet test",
    "phpunit",
    "rspec",
    "flutter test",
    "swift test",
    "xcodebuild test",
    "ctest",
    "bazel test",
    "make test",
    "just test",
    "ng test",
];

/// Files this module reads for their name or text beyond what the other
/// touchpoint readers already want: config and pin files, migration scripts,
/// Fastlane files and plists.
pub(super) fn wants(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    OBSERVABILITY_CONFIG_FILES.contains(&name.as_str())
        || FASTLANE_FILES.contains(&name.as_str())
        || TOOLCHAIN_PIN_FILES.contains(&name.as_str())
        || LINT_CONFIG_FILES.contains(&name.as_str())
        || LINT_CONFIG_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
        || file.in_dir("fastlane")
        || file.in_dir("migrations")
        || file.in_dir("migrate")
        || file.in_dir("migration")
        || (file.in_dir("changelog") && file.in_dir("db"))
        || ["plist", "sql", "toml"]
            .iter()
            .any(|extension| file.has_extension(extension))
}

/// True when `token` stands at `at` as a word of its own: the characters
/// around it are not letters or digits, or the case changes there as in
/// `sentryClient`. A digit may follow (`log4j2`), and a `no-` before it negates
/// it (`--no-codesign`).
fn is_word_at(line: &str, at: usize, token: &str) -> bool {
    let found = &line[at..at + token.len()];
    let first = found.chars().next();
    let last = found.chars().next_back();
    let before = line[..at].chars().next_back();
    let after = line[at + token.len()..].chars().next();
    let starts = match (before, first) {
        (Some(before), Some(first)) if first.is_alphanumeric() => {
            !before.is_alphanumeric()
                || (first.is_uppercase() && (before.is_lowercase() || before.is_ascii_digit()))
        }
        _ => true,
    };
    let ends = match (last, after) {
        (Some(last), Some(after)) if last.is_alphanumeric() => {
            !after.is_alphabetic() || (after.is_uppercase() && last.is_lowercase())
        }
        _ => true,
    };
    let head = &line[..at];
    let negated = head.len() >= 3
        && head
            .get(head.len() - 3..)
            .is_some_and(|start| start.eq_ignore_ascii_case("no-"));
    starts && ends && !negated
}

/// The occurrences of a lowercase token in a line as a whole word.
fn count_words(line: &str, lower: &str, token: &str) -> u64 {
    lower
        .match_indices(token)
        .filter(|(at, _)| is_word_at(line, *at, token))
        .count() as u64
}

/// True when a line holds a lowercase token as a whole word, in any case.
pub(super) fn holds(line: &str, token: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    count_words(line, &lower, token) > 0
}

fn count_tokens(lines: &[&str], tokens: &[&str]) -> u64 {
    lines
        .iter()
        .map(|line| {
            let lower = line.to_ascii_lowercase();
            tokens
                .iter()
                .map(|token| count_words(line, &lower, token))
                .sum::<u64>()
        })
        .sum()
}

/// How much of a file can show that a library is used.
enum Reading {
    /// Manifests, build, CI, container, deployment and configuration files.
    Whole,
    /// Source: import lines, and Rust paths into a crate.
    Imports,
    /// Content and data: nothing.
    Nothing,
}

const LOCK_NAMES: &[&str] = &["pnpm-lock.yaml", "package-lock.json", "composer.lock"];

fn reading(file: &FileInput, name: &str, text: &str, is_ci: bool) -> Reading {
    if LOCK_NAMES.contains(&name) {
        return Reading::Nothing;
    }
    if is_ci || matches!(name, "build.gradle" | "build.gradle.kts") || is_migration_file(file, name)
    {
        return Reading::Whole;
    }
    if code::lang(file).is_some() {
        return Reading::Imports;
    }
    if file.has_extension("json") {
        let known = matches!(
            name,
            "package.json" | "composer.json" | "local.settings.json"
        ) || name.starts_with("appsettings");
        return if known {
            Reading::Whole
        } else {
            Reading::Nothing
        };
    }
    if file.has_extension("yml") || file.has_extension("yaml") {
        let resource = text.lines().any(|line| line.starts_with("apiVersion:"));
        let known = resource
            || scope::is_config_data(file)
            || matches!(name, "pubspec.yaml" | "chart.yaml")
            || OBSERVABILITY_CONFIG_FILES.contains(&name);
        return if known {
            Reading::Whole
        } else {
            Reading::Nothing
        };
    }
    if delivery::is_script(file)
        || config::kind(file).is_some()
        || manifests::python::is_manifest(file)
        || !file.has_extension("plist")
    {
        return Reading::Whole;
    }
    Reading::Nothing
}

fn is_comment(line: &str) -> bool {
    ["//", "#", "*", "/*", "<!--"]
        .iter()
        .any(|start| line.starts_with(start))
        && !line.starts_with("#[")
        && !line.starts_with("#!")
}

fn is_import(line: &str) -> bool {
    [
        "import ",
        "from ",
        "using ",
        "global using ",
        "use ",
        "pub use ",
        "extern crate ",
        "require",
    ]
    .iter()
    .any(|start| line.starts_with(start))
        || ["require(", "import(", "} from ", "* from "]
            .iter()
            .any(|part| line.contains(part))
}

/// A Rust line that names a crate by path (`env_logger::init()`), outside a
/// string.
fn is_crate_path(line: &str) -> bool {
    line.contains("::") && !line.contains('"')
}

/// The lines of a file that can hold evidence.
fn evidence_lines<'a>(file: &FileInput, text: &'a str, reading: &Reading) -> Vec<&'a str> {
    let rust = file.has_extension("rs");
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !is_comment(line))
        .filter(|line| match reading {
            Reading::Whole => true,
            Reading::Imports => is_import(line) || (rust && is_crate_path(line)),
            Reading::Nothing => false,
        })
        .collect()
}

/// Whether a file is documentation that would only mention libraries in prose.
fn is_prose(name: &str) -> bool {
    name.ends_with(".md")
        || name.ends_with(".rst")
        || name.ends_with(".adoc")
        || name.ends_with(".txt") && !name.starts_with("requirements")
}

/// Whether a file is a database migration script.
fn is_migration_file(file: &FileInput, name: &str) -> bool {
    if matches!(
        name,
        "__init__.py" | ".gitkeep" | ".keep" | "alembic.ini" | "readme.md"
    ) || name.starts_with("readme")
    {
        return false;
    }
    let flyway = name
        .strip_prefix('v')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()) && rest.contains("__"));
    flyway
        || file.in_dir("migrations")
        || file.in_dir("migrate")
        || file.in_dir("migration")
        || (file.in_dir("changelog") && file.in_dir("db"))
}

/// Whether a lint or format config sits in this file's name or text.
fn is_lint_config(name: &str, text: &str) -> bool {
    if LINT_CONFIG_FILES.contains(&name)
        || LINT_CONFIG_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
    {
        return true;
    }
    if name == "pyproject.toml" {
        return [
            "[tool.ruff",
            "[tool.black",
            "[tool.isort",
            "[tool.mypy",
            "[tool.flake8",
        ]
        .iter()
        .any(|table| text.contains(table));
    }
    name == "setup.cfg" && text.contains("[flake8]")
}

fn read_observability(lines: &[&str], name: &str, ops: &mut OpsFacts) {
    let mut bump = |key: &str, n: u64| match key {
        "logging" => ops.observability.logging += n,
        "metrics" => ops.observability.metrics += n,
        "tracing" => ops.observability.tracing += n,
        "error_reporting" => ops.observability.error_reporting += n,
        "alerting" => ops.observability.alerting += n,
        _ => {}
    };
    for (key, tokens) in OBSERVABILITY {
        bump(key, count_tokens(lines, tokens));
    }
    if OBSERVABILITY_CONFIG_FILES.contains(&name) {
        ops.observability.config_files += 1;
    }
}

const STORE_UPLOADS: &[&str] = &[
    "fastlane pilot",
    "fastlane deliver",
    "fastlane supply",
    "upload_to_play_store",
    "upload_to_app_store",
    "upload_to_testflight",
    "upload-google-play",
    "upload-testflight",
    "upload-testflight-build",
    "app-store-connect",
    "altool --upload-app",
];

/// Files whose commands or settings sign and upload: CI, scripts, build files,
/// Fastlane and Xcode projects.
fn can_sign(file: &FileInput, name: &str, is_ci: bool) -> bool {
    is_ci
        || delivery::is_script(file)
        || FASTLANE_FILES.contains(&name)
        || file.in_dir("fastlane")
        || matches!(
            name,
            "build.gradle" | "build.gradle.kts" | "package.json" | "pom.xml" | "build.xml"
        )
        || ["csproj", "vbproj", "fsproj", "props", "targets", "plist"]
            .iter()
            .any(|extension| file.has_extension(extension))
}

fn read_signing(file: &FileInput, name: &str, text: &str, is_ci: bool, ops: &mut OpsFacts) {
    let signing = &mut ops.signing;
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !is_comment(line))
        .collect();
    if name == "build.gradle" || name == "build.gradle.kts" {
        signing.android_signing_configs += count_tokens(&lines, &["signingconfigs"]);
    }
    if name.starts_with("exportoptions") && name.ends_with(".plist") {
        signing.ios_export_options += 1;
    }
    if FASTLANE_FILES.contains(&name) || file.in_dir("fastlane") {
        signing.fastlane_configs += 1;
    }
    if can_sign(file, name, is_ci) {
        signing.ios_export_options +=
            count_tokens(&lines, &["-exportoptionsplist", "--export-options-plist"]);
        signing.code_signing_steps +=
            lines.iter().filter(|line| delivery::signs(line)).count() as u64;
        signing.store_upload_settings += lines
            .iter()
            .filter(|line| STORE_UPLOADS.iter().any(|token| holds(line, token)))
            .count() as u64;
    }
}

/// Adds one file's operations and build facts to `ops`.
pub(super) fn read(file: &FileInput, text: &str, is_ci: bool, ops: &mut OpsFacts) {
    let name = file.name_lowercase();
    if is_prose(&name) {
        return;
    }
    let lines = evidence_lines(file, text, &reading(file, &name, text, is_ci));
    read_observability(&lines, &name, ops);

    ops.migrations.tools += count_tokens(&lines, MIGRATION_TOOLS);
    if is_migration_file(file, &name) {
        ops.migrations.files += 1;
    }

    read_signing(file, &name, text, is_ci, ops);

    if is_lint_config(&name, text) {
        ops.lint_format_configs += 1;
    }
    if TOOLCHAIN_PIN_FILES.contains(&name.as_str()) {
        ops.toolchain_pins += 1;
    }
    if is_ci {
        ops.ci_test_commands += text
            .to_ascii_lowercase()
            .lines()
            .filter(|line| TEST_COMMANDS.iter().any(|token| line.contains(token)))
            .count() as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::{holds, read};
    use crate::extract::FileInput;
    use crate::report::OpsFacts;

    fn facts(path: &str, text: &str) -> OpsFacts {
        let mut ops = OpsFacts::default();
        read(&FileInput::for_test(path, text), text, false, &mut ops);
        ops
    }

    #[test]
    fn a_token_needs_a_word_boundary_or_a_case_change() {
        for (line, token) in [
            ("import sentry_sdk", "sentry"),
            ("const c = sentryClient", "sentry"),
            ("log4j2.xml", "log4j"),
            ("SENTRY_DSN=x", "sentry"),
            ("xcrun codesign --verify app", "codesign"),
        ] {
            assert!(holds(line, token), "{line}");
        }
        for (line, token) in [
            ("--hide-scrollbars", "rollbar"),
            ("class Scrollbar", "rollbar"),
            ("unknownLogged", "nlog"),
            ("flutter build ipa --no-codesign", "codesign"),
            ("pnpm publish", "npm publish"),
        ] {
            assert!(!holds(line, token), "{line}");
        }
    }

    #[test]
    fn source_counts_imports_and_not_names_in_strings_or_comments() {
        let ops = facts(
            "src/a.ts",
            "import pino from 'pino';\n// sentry later\nconst vendors = ['sentry', 'winston'];\n",
        );
        assert_eq!(ops.observability.logging, 2, "the binding and the module");
        assert_eq!(ops.observability.error_reporting, 0);
        let ops = facts(
            "src/a.rs",
            "const T: &[&str] = &[\"sentry\"];\nfn f() { env_logger::init(); }\n",
        );
        assert_eq!(ops.observability.error_reporting, 0);
        assert_eq!(ops.observability.logging, 1);
    }

    #[test]
    fn content_and_lockfiles_are_not_read_and_configuration_is() {
        for path in ["lessons/01.yaml", "pnpm-lock.yaml", "data/tools.json"] {
            let ops = facts(path, "title: prometheus and sentry\n");
            assert_eq!(ops.observability.metrics, 0, "{path}");
            assert_eq!(ops.observability.error_reporting, 0, "{path}");
        }
        let ops = facts(
            "docker-compose.yml",
            "services:\n  p:\n    image: prom/prometheus\n",
        );
        assert_eq!(ops.observability.metrics, 1);
    }
}
