//! Operations and build facts: observability libraries and config, database
//! migration tools and files, signing and store-upload settings, lint and
//! format configs, toolchain pin files, Docker image pinning and CI test
//! commands. Every count is evidence occurrences or matching files; no name
//! of a dependency, file or setting is kept.

use crate::extract::FileInput;
use crate::report::OpsFacts;

/// Observability library tokens per category, matched as case-insensitive
/// substrings of a file's lowercased text.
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
            "oncall",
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

fn count_any(lower: &str, tokens: &[&str]) -> u64 {
    tokens
        .iter()
        .map(|token| lower.matches(token).count() as u64)
        .sum()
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

fn read_observability(lower: &str, name: &str, ops: &mut OpsFacts) {
    let mut bump = |key: &str, n: u64| match key {
        "logging" => ops.observability.logging += n,
        "metrics" => ops.observability.metrics += n,
        "tracing" => ops.observability.tracing += n,
        "error_reporting" => ops.observability.error_reporting += n,
        "alerting" => ops.observability.alerting += n,
        _ => {}
    };
    for (key, tokens) in OBSERVABILITY {
        bump(key, count_any(lower, tokens));
    }
    if OBSERVABILITY_CONFIG_FILES.contains(&name) {
        ops.observability.config_files += 1;
    }
}

fn read_signing(file: &FileInput, name: &str, lower: &str, ops: &mut OpsFacts) {
    let signing = &mut ops.signing;
    if name == "build.gradle" || name == "build.gradle.kts" {
        signing.android_signing_configs += lower.matches("signingconfigs").count() as u64;
    }
    if (name.starts_with("exportoptions") && name.ends_with(".plist"))
        || lower.contains("-exportoptionsplist")
    {
        signing.ios_export_options +=
            if name.starts_with("exportoptions") && name.ends_with(".plist") {
                1
            } else {
                lower.matches("-exportoptionsplist").count() as u64
            };
    }
    if FASTLANE_FILES.contains(&name) || file.in_dir("fastlane") {
        signing.fastlane_configs += 1;
    }
    signing.code_signing_steps += count_any(
        lower,
        &[
            "codesign",
            "signtool",
            "jarsigner",
            "apksigner",
            "osslsigncode",
        ],
    );
    signing.store_upload_settings += count_any(
        lower,
        &[
            "fastlane pilot",
            "fastlane deliver",
            "fastlane supply",
            "upload_to_play_store",
            "upload_to_app_store",
            "upload-google-play",
            "upload-testflight",
            "app-store-connect",
        ],
    );
}

/// Adds one file's operations and build facts to `ops`.
pub(super) fn read(file: &FileInput, text: &str, is_ci: bool, ops: &mut OpsFacts) {
    let name = file.name_lowercase();
    if is_prose(&name) {
        return;
    }
    let lower = text.to_ascii_lowercase();

    read_observability(&lower, &name, ops);

    ops.migrations.tools += count_any(&lower, MIGRATION_TOOLS);
    if is_migration_file(file, &name) {
        ops.migrations.files += 1;
    }

    read_signing(file, &name, &lower, ops);

    if is_lint_config(&name, text) {
        ops.lint_format_configs += 1;
    }
    if TOOLCHAIN_PIN_FILES.contains(&name.as_str()) {
        ops.toolchain_pins += 1;
    }
    if is_ci {
        ops.ci_test_commands += lower
            .lines()
            .filter(|line| TEST_COMMANDS.iter().any(|token| line.contains(token)))
            .count() as u64;
    }
}
