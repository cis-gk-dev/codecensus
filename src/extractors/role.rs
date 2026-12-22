//! What a file is for: product code, tests, tooling or content. One decision
//! function, [`role_of`], from the path alone, used by the inventory and by the
//! extractors that leave test code out.
//!
//! The rule is by convention and conservative: a file no rule names is
//! product. In order, the first match wins:
//!
//! 1. Generated: the engine's origin says so.
//! 2. Test: the `tests` extractor's file rule for a source language; for any
//!    other file a directory named in [`TEST_DIRS`], or a Go or Ruby `_test`
//!    or `_spec` name; for both a directory of [`TEST_DATA_DIRS`], or a
//!    `fixtures` directory at the root of the scan.
//! 3. Content: prose (Markdown, MDX, plain text and other text written for
//!    people) and SVG images anywhere, and data files (YAML, JSON, TOML, XML
//!    and so on) below a directory named in [`CONTENT_DIRS`].
//! 4. Tooling: shell, PowerShell and batch scripts and build files (Make,
//!    CMake, Gradle, Dockerfile) anywhere; a file with the name of a tool's
//!    configuration (`vite.config.ts`, `.eslintrc.js`, `gulpfile.js`,
//!    `setup.py`, `build.rs`); a file below a directory whose name starts with
//!    a dot (`.github`, `.storybook`); and a file below a directory named in
//!    [`TOOLING_DIRS`]. The last does not hold below a source or public
//!    directory ([`PRODUCT_DIRS`]), where `tools` and `scripts` are product
//!    names, unless the directory sits beside a `package.json`; nor beside an
//!    `index.html` alone, where `scripts` holds the site's own scripts; nor in
//!    a scan root with no program outside those directories, where they hold
//!    the product itself ([`is_product_program`]).
//!
//! Directory names are matched in lower case only, as they are written: an
//! ASP.NET project's `Scripts` folder holds the pages' own JavaScript.

use tokei::LanguageType;

use super::testing::is_test_source;
use crate::extract::FileInput;
use crate::report::{CodeRole, LanguageKey, LanguageKind, Origin};

/// Directories whose non-source files are test data or test support.
const TEST_DIRS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "__mocks__",
    "__snapshots__",
    "e2e",
    "cypress",
];

/// Directories that hold test data in any language.
const TEST_DATA_DIRS: &[&str] = &["testdata", "test-data", "__fixtures__"];

/// Directories whose data files are text for readers, not settings.
const CONTENT_DIRS: &[&str] = &[
    "content",
    "contents",
    "_posts",
    "_data",
    "docs",
    "doc",
    "documentation",
    "locales",
    "locale",
    "i18n",
    "l10n",
    "translations",
];

const TOOLING_DIRS: &[&str] = &[
    "scripts",
    "script",
    "tools",
    "tooling",
    "hack",
    "ci",
    "buildSrc",
    "build-logic",
    "eslint-rules",
    "lint-rules",
];

/// Directories below which `scripts` or `tools` names a part of the product.
const PRODUCT_DIRS: &[&str] = &[
    "src", "app", "apps", "lib", "Sources", "source", "public", "static", "assets", "www",
    "wwwroot", "web", "site", "htdocs", "content", "js",
];

/// Directories whose children are pages, screens or features, so that one
/// called `test` or `tests` may be a part of the product.
const FEATURE_DIRS: &[&str] = &[
    "app",
    "pages",
    "routes",
    "screens",
    "views",
    "components",
    "features",
];

/// Stems of a build or check tool's own files.
const TOOLING_STEMS: &[&str] = &[
    "gulpfile",
    "gruntfile",
    ".eslintrc",
    ".prettierrc",
    ".stylelintrc",
    ".babelrc",
    "babel.config",
    "noxfile",
    "dangerfile",
];

/// True when some directory of `names` is above the file and none of `unless`
/// is above that one.
pub(super) fn below(file: &FileInput, names: &[&str], unless: &[&str]) -> bool {
    file.dir_names()
        .iter()
        .take_while(|dir| !unless.contains(&dir.as_str()))
        .any(|dir| names.contains(&dir.as_str()))
}

/// True when a directory of `names` is above the file, and is not a page,
/// screen or feature of the product.
pub(super) fn below_test_dir(file: &FileInput, names: &[&str]) -> bool {
    below(file, names, FEATURE_DIRS)
}

pub(super) fn role_of(file: &FileInput) -> CodeRole {
    let kind = file.language().map(|l| LanguageKey::from(l).kind());
    if file.origin() == Origin::Generated {
        CodeRole::Generated
    } else if is_test(file) {
        CodeRole::Test
    } else if is_content(file, kind) {
        CodeRole::Content
    } else if is_tooling(file) {
        CodeRole::Tooling
    } else {
        CodeRole::Product
    }
}

/// True for a program that is the product by its name alone: source in a
/// programming language, other than SQL and type declarations, that no rule
/// above makes a test, a tool or content.
pub(super) fn is_product_program(file: &FileInput) -> bool {
    let program = file.language().is_some_and(|language| {
        language != LanguageType::Sql
            && LanguageKey::from(language).kind() == LanguageKind::Programming
    });
    program
        && file.origin() == Origin::FirstParty
        && !file.name_lowercase().ends_with(".d.ts")
        && role_of(file) == CodeRole::Product
}

fn is_test(file: &FileInput) -> bool {
    let by_name = || {
        let stem = file.file_stem();
        below_test_dir(file, TEST_DIRS)
            || (["go", "rb"].iter().any(|e| file.has_extension(e))
                && ["_test", "_spec"].iter().any(|s| stem.ends_with(s)))
    };
    is_test_source(file).unwrap_or_else(by_name)
        || below(file, TEST_DATA_DIRS, &[])
        || file.dir_names().first().is_some_and(|d| d == "fixtures")
}

fn is_content(file: &FileInput, kind: Option<LanguageKind>) -> bool {
    match (file.language(), kind) {
        (Some(LanguageType::Mdx | LanguageType::Svg), _) | (_, Some(LanguageKind::Prose)) => true,
        (_, Some(LanguageKind::Data)) => below(file, CONTENT_DIRS, &[]),
        _ => false,
    }
}

fn is_tooling(file: &FileInput) -> bool {
    use LanguageType as L;
    if matches!(
        file.language(),
        Some(
            L::Sh
                | L::Bash
                | L::Zsh
                | L::Ksh
                | L::CShell
                | L::Fish
                | L::PowerShell
                | L::Batch
                | L::Makefile
                | L::CMake
                | L::Dockerfile
        )
    ) {
        return true;
    }
    let stem = file.file_stem().to_ascii_lowercase();
    let name = file.name_lowercase();
    if TOOLING_STEMS.contains(&stem.as_str())
        || stem.ends_with(".config")
        || matches!(name.as_str(), "build.rs" | "setup.py")
        || name == "package.swift"
        || file.has_extension("gradle")
        || name.ends_with(".gradle.kts")
        || file
            .dir_names()
            .iter()
            .any(|dir| dir.starts_with('.') && dir != ".well-known")
    {
        return true;
    }
    is_below_tools(file)
}

/// A file below a directory of tools or scripts, by the last rule above.
pub(super) fn is_below_tools(file: &FileInput) -> bool {
    if !file.root_has_product() {
        return false;
    }
    let beside = |name: &str| file.resolve_relative(name).is_some();
    if beside("../package.json") {
        return below(file, TOOLING_DIRS, &[]);
    }
    below(file, TOOLING_DIRS, PRODUCT_DIRS) && !beside("../index.html")
}

#[cfg(test)]
mod tests {
    use super::{role_of, CodeRole};
    use crate::extract::FileInput;

    fn role(path: &str) -> CodeRole {
        role_of(&FileInput::for_test(path, "x\n"))
    }

    #[test]
    fn an_unknown_path_is_product() {
        for path in [
            "src/a.ts",
            "main.go",
            "examples/a.py",
            "data/prices.json",
            "tsconfig.json",
            "docs/widget.js",
        ] {
            assert_eq!(role(path), CodeRole::Product, "{path}");
        }
    }

    #[test]
    fn test_directories_hold_tests_unless_they_are_a_feature() {
        for path in [
            "tests/support/world.ts",
            "src/test/setup.ts",
            "e2e/login.ts",
            "tests/data/order.json",
            "fixtures/shop/A.java",
            "pkg/testdata/a.go",
            "src/a.test.ts",
            "src/test-utils.tsx",
        ] {
            assert_eq!(role(path), CodeRole::Test, "{path}");
        }
        for path in [
            "app/tests/page.tsx",
            "src/pages/test/index.ts",
            "src/features/tests/take.ts",
            "src/latest/a.ts",
        ] {
            assert_eq!(role(path), CodeRole::Product, "{path}");
        }
    }

    #[test]
    fn tool_directories_are_tooling_outside_the_source_tree() {
        for path in [
            "scripts/release.py",
            "tools/check/main.py",
            "packages/ui/scripts/build.mjs",
            "src/deploy.sh",
            "vite.config.ts",
            ".github/actions/a/index.js",
            "Makefile",
        ] {
            assert_eq!(role(path), CodeRole::Tooling, "{path}");
        }
        for path in [
            "src/tools/search.ts",
            "public/scripts/menu.js",
            "Site/Scripts/menu.js",
            "lib/scripts/run.py",
        ] {
            assert_eq!(role(path), CodeRole::Product, "{path}");
        }
        let tree = ["index.html", "scripts/menu.js"];
        let page = FileInput::for_test_in(&tree, tree[1], "x\n");
        assert_eq!(role_of(&page), CodeRole::Product);
        let tree = ["index.html", "package.json", "scripts/build.js"];
        let project = FileInput::for_test_in(&tree, tree[2], "x\n");
        assert_eq!(role_of(&project), CodeRole::Tooling);
    }

    #[test]
    fn prose_and_data_in_content_folders_are_content() {
        for path in [
            "README.md",
            "src/content/en/lesson.yaml",
            "src/pages/about.mdx",
            "locales/ja.json",
            "public/logo.svg",
        ] {
            assert_eq!(role(path), CodeRole::Content, "{path}");
        }
        assert_eq!(role("src/i18n/ja.ts"), CodeRole::Product);
        assert_eq!(role("config/app.yaml"), CodeRole::Product);
    }
}
