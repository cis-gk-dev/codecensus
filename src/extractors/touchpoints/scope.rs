//! What kind of file this is, for evidence that counts only in some places:
//! test code, user interface code, server code and configuration YAML.

use crate::extract::FileInput;
use crate::extractors::role;
use crate::report::{CodeRole, EvidenceRole};

const TEST_DIRS: &[&str] = &[
    "test",
    "tests",
    "Test",
    "Tests",
    "UnitTests",
    "__tests__",
    "__mocks__",
    "__fixtures__",
    "spec",
    "specs",
    "e2e",
    "cypress",
    "fixtures",
    "testdata",
    "test-data",
    "mocks",
    "androidTest",
    "integration_test",
    "test_driver",
];

const TEST_STEM_ENDS: &[&str] = &[
    ".test", ".spec", ".cy", ".e2e", ".stories", ".mock", "_test", "_spec",
];

/// Test code, fixtures and mocks, in any language.
pub(super) fn is_test(file: &FileInput) -> bool {
    let stem = file.file_stem();
    let lower = stem.to_ascii_lowercase();
    TEST_STEM_ENDS.iter().any(|end| lower.ends_with(end))
        || lower.starts_with("test_")
        || lower == "conftest"
        || (["Test", "Tests", "TestCase"]
            .iter()
            .any(|end| stem.ends_with(end))
            && ["java", "kt", "cs", "swift", "php"]
                .iter()
                .any(|extension| file.has_extension(extension)))
        || file.dir_names().iter().any(|dir| {
            TEST_DIRS.contains(&dir.as_str())
                || [".Tests", ".Test", "UITests", "UnitTests"]
                    .iter()
                    .any(|end| dir.ends_with(end))
        })
}

fn in_any(file: &FileInput, dirs: &[&str]) -> bool {
    dirs.iter().any(|dir| file.in_dir(dir))
}

const SERVER_DIRS: &[&str] = &[
    "server",
    "api",
    "worker",
    "workers",
    "jobs",
    "services",
    "bot",
    "cron",
    "scheduler",
    "backend",
    "functions",
    "lambda",
    "daemon",
];

/// A path that server code sits in by convention.
pub(super) fn in_server_dir(file: &FileInput) -> bool {
    in_any(file, SERVER_DIRS)
}

const UI_DIRS: &[&str] = &[
    "components",
    "composables",
    "islands",
    "hooks",
    "public",
    "static",
    "assets",
    "client",
    "frontend",
    "views",
    "stores",
    "wwwroot",
    "renderer",
    "docs",
];

/// A script that runs in a page, by its extension or path.
pub(super) fn is_ui_path(file: &FileInput) -> bool {
    file.has_extension("jsx")
        || file.has_extension("tsx")
        || (in_any(file, UI_DIRS) && !file.in_dir("server"))
}

const CONFIG_YAML_STEMS: &[&str] = &[
    "application",
    "bootstrap",
    "config",
    "settings",
    "values",
    "app",
    "appsettings",
    "serverless",
    "environment",
    "env",
];

/// A file of settings in code: by a word of its name (`site-config.ts`,
/// `nuxt.config.ts`), or in a configuration directory.
pub(super) fn holds_settings(file: &FileInput) -> bool {
    const WORDS: &[&str] = &[
        "config",
        "constants",
        "env",
        "metadata",
        "seo",
        "settings",
        "site",
    ];
    let stem = file.file_stem();
    let mut words = stem.split(|c: char| !c.is_ascii_alphanumeric());
    let by_name = words.any(|word| WORDS.contains(&word.to_ascii_lowercase().as_str()));
    by_name || stem.ends_with("Config") || in_any(file, &["config", "configs", "settings"])
}

/// The part of the repository a file belongs to. `ships` is true for a file
/// that says what goes into the product: a manifest or a Dockerfile.
pub(super) fn evidence_role(file: &FileInput, ships: bool) -> EvidenceRole {
    let role = role::role_of(file);
    if is_test(file) || role == CodeRole::Test {
        EvidenceRole::Test
    } else if role == CodeRole::Content || in_any(file, &["docs", "doc", "documentation"]) {
        EvidenceRole::Documentation
    } else if role == CodeRole::Tooling && !(ships && !role::is_below_tools(file)) {
        EvidenceRole::Tooling
    } else {
        EvidenceRole::Product
    }
}

/// YAML and JSON whose values configure the software: compose files, files in a
/// configuration directory, and conventional names (`application-prod.yml`,
/// `values.yaml`). Content, translation and data YAML is not.
pub(super) fn is_config_data(file: &FileInput) -> bool {
    let name = file.name_lowercase();
    if name.starts_with("docker-compose") || name.starts_with("compose.") {
        return true;
    }
    let first = name.split(['.', '-', '_']).next().unwrap_or("");
    CONFIG_YAML_STEMS.contains(&first)
        || in_any(
            file,
            &[
                "config",
                "configs",
                "conf",
                "k8s",
                "kubernetes",
                "helm",
                "charts",
                "deploy",
            ],
        )
}
