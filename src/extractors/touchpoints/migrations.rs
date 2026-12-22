//! Database migrations: which files are one, which tool they belong to, and
//! whether they alter, drop or fill what is already there. Table names are
//! compared within a file and dropped.

use std::collections::BTreeSet;

use crate::extract::FileInput;
use crate::report::{MigrationFacts, MigrationTool as T};

use super::migration_steps::{self, Changes};
use super::ops::{is_comment, is_prose};
use super::{delivery, scope};

const DIRS: &[&str] = &["migrations", "Migrations", "migrate", "migration"];

pub(super) fn wants(file: &FileInput) -> bool {
    DIRS.iter().any(|dir| file.in_dir(dir))
        || matches!(
            file.name_lowercase().as_str(),
            ".sequelizerc" | "alembic.ini" | "liquibase.properties"
        )
}

/// `V1__a.sql`, `V1.2__a.sql`, and `R__a.sql`, which runs again on a change.
fn is_flyway(name: &str) -> bool {
    let numbered = name
        .strip_prefix('v')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()) && rest.contains("__"));
    numbered || (name.starts_with("r__") && name.ends_with(".sql"))
}

/// A file that only takes a change back, by the names the tools give it:
/// `1_a.down.sql`, Flyway's `U1__a.sql`.
fn is_way_back(name: &str) -> bool {
    let undo = name
        .strip_prefix('u')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()) && rest.contains("__"));
    let ends = ["down", "undo", "rollback"].iter().any(|word| {
        name.strip_suffix(".sql")
            .and_then(|stem| stem.strip_suffix(word))
            .is_some_and(|rest| rest.is_empty() || rest.ends_with(['.', '_', '-']))
    });
    undo || ends
}

fn is_changelog(file: &FileInput, text: &str) -> bool {
    let known = ["xml", "yaml", "yml", "json", "sql"];
    known.iter().any(|extension| file.has_extension(extension))
        && text.lines().take(40).any(|line| {
            line.contains("databaseChangeLog") || line.starts_with("--liquibase formatted sql")
        })
}

fn is_alembic(file: &FileInput, text: &str) -> bool {
    file.has_extension("py") && file.in_dir("versions") && text.contains("down_revision")
}

fn is_drizzle(file: &FileInput) -> bool {
    file.has_extension("sql") && file.resolve_relative("meta/_journal.json").is_some()
}

/// Whether a file belongs to the migrations of a database.
pub(super) fn is_migration(file: &FileInput, name: &str, text: &str) -> bool {
    if matches!(name, "__init__.py" | ".gitkeep" | ".keep" | "alembic.ini")
        || name.starts_with("readme")
    {
        return false;
    }
    is_flyway(name)
        || DIRS.iter().any(|dir| file.in_dir(dir))
        || (file.in_dir("changelog") && file.in_dir("db"))
        || is_changelog(file, text)
        || is_alembic(file, text)
        || is_drizzle(file)
}

const SCRIPT_EXTENSIONS: &[&str] = &[
    "sql", "py", "js", "mjs", "cjs", "ts", "mts", "cts", "php", "rb", "cs", "java", "kt", "go",
    "rs", "xml", "yaml", "yml",
];

/// A migration file that holds a change, not a picture of the result.
fn is_script(file: &FileInput, name: &str) -> bool {
    SCRIPT_EXTENSIONS
        .iter()
        .any(|extension| file.has_extension(extension))
        && !name.ends_with(".d.ts")
        && !name.ends_with(".designer.cs")
        && !name.ends_with("modelsnapshot.cs")
        && !file.in_dir("meta")
}

/// Text that only a migration of one tool holds.
const MARKS: &[(&str, T)] = &[
    ("MigrationInterface", T::Typeorm),
    ("queryInterface", T::Sequelize),
    ("migrationBuilder", T::EntityFramework),
    ("EntityFrameworkCore.Migrations", T::EntityFramework),
    ("migrations.Migration", T::Django),
    ("ActiveRecord::Migration", T::Rails),
    ("Illuminate\\Database\\Migrations", T::Laravel),
    ("Doctrine\\Migrations", T::Doctrine),
    ("-- +goose", T::Goose),
    ("knex", T::Knex),
];

/// Commands that run migrations, as words.
const COMMANDS: &[(&str, T)] = &[
    ("prisma migrate", T::Prisma),
    ("drizzle-kit migrate", T::Drizzle),
    ("drizzle-kit generate", T::Drizzle),
    ("knex migrate", T::Knex),
    ("typeorm migration", T::Typeorm),
    ("sequelize db:migrate", T::Sequelize),
    ("sequelize-cli db:migrate", T::Sequelize),
    ("d1 migrations", T::CloudflareD1),
    ("supabase db push", T::Supabase),
    ("supabase migration", T::Supabase),
    ("flyway migrate", T::Flyway),
    ("liquibase update", T::Liquibase),
    ("dotnet ef database update", T::EntityFramework),
    ("alembic upgrade", T::Alembic),
    ("manage.py migrate", T::Django),
    ("rails db:migrate", T::Rails),
    ("rake db:migrate", T::Rails),
    ("artisan migrate", T::Laravel),
    ("doctrine:migrations:migrate", T::Doctrine),
    ("goose up", T::Goose),
    ("diesel migration", T::Diesel),
    ("sqlx migrate", T::Sqlx),
];

/// A file whose commands someone or something runs.
fn runs_commands(file: &FileInput, name: &str) -> bool {
    name == "package.json"
        || name == "procfile"
        || name.contains("dockerfile")
        || file.has_extension("yml")
        || file.has_extension("yaml")
        || delivery::is_script(file)
}

/// The words of a line with one space between them. A command written as a list
/// (`["prisma", "migrate"]`) reads like the same command in a line.
fn plain(line: &str) -> String {
    let words =
        line.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | '[' | ']'));
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

fn tools(file: &FileInput, name: &str, text: &str, migration: bool) -> BTreeSet<T> {
    let mut found = BTreeSet::new();
    let by_name = match name {
        "migration_lock.toml" => Some(T::Prisma),
        "alembic.ini" => Some(T::Alembic),
        ".sequelizerc" => Some(T::Sequelize),
        "liquibase.properties" => Some(T::Liquibase),
        "diesel.toml" => Some(T::Diesel),
        "migration.sql" if migration => Some(T::Prisma),
        "_journal.json" if file.in_dir("meta") => Some(T::Drizzle),
        _ if name.starts_with("prisma.config.") => Some(T::Prisma),
        _ if name.starts_with("drizzle.config.") => Some(T::Drizzle),
        _ if name.starts_with("knexfile.") => Some(T::Knex),
        _ if is_flyway(name) => Some(T::Flyway),
        _ if is_drizzle(file) => Some(T::Drizzle),
        _ if is_changelog(file, text) => Some(T::Liquibase),
        _ if is_alembic(file, text) => Some(T::Alembic),
        _ if migration && name.ends_with(".up.sql") => Some(T::GolangMigrate),
        _ if migration && file.in_dir("supabase") => Some(T::Supabase),
        _ => None,
    };
    found.extend(by_name);
    if migration && found.is_empty() {
        found.extend(
            MARKS
                .iter()
                .find(|(mark, _)| text.contains(mark))
                .map(|(_, tool)| *tool),
        );
    }
    if migration && found.is_empty() && file.has_extension("sql") {
        let beside = ["../wrangler.jsonc", "../wrangler.json", "../wrangler.toml"];
        if beside
            .iter()
            .any(|name| file.resolve_relative(name).is_some())
        {
            found.insert(T::CloudflareD1);
        }
    }
    if !migration && runs_commands(file, name) {
        for line in text
            .lines()
            .filter(|line| line.contains("migrat") || line.contains("db push"))
        {
            if is_comment(line.trim_start()) {
                continue;
            }
            let line = plain(line);
            let run = COMMANDS
                .iter()
                .filter(|(command, _)| line.contains(command));
            found.extend(run.map(|(_, tool)| *tool));
        }
    }
    found
}

/// Counts one file, and says which tools it shows.
pub(super) fn read(file: &FileInput, text: &str, facts: &mut MigrationFacts) -> BTreeSet<T> {
    let name = file.name_lowercase();
    if is_prose(&name) {
        return BTreeSet::new();
    }
    let migration = is_migration(file, &name, text);
    let tools = tools(file, &name, text, migration);
    if facts.tools == 0 {
        facts.tools += tools.len() as u64;
    }
    if !migration {
        return tools;
    }
    facts.files += 1;
    if is_script(file, &name) {
        facts.scripts += 1;
        let changes = if is_way_back(&name) {
            Changes::default()
        } else {
            migration_steps::read(file, text)
        };
        facts.altering += u64::from(changes.alters);
        facts.dropping += u64::from(changes.drops);
        facts.changing_data += u64::from(changes.data);
    }
    if scope::is_test(file) {
        return BTreeSet::new();
    }
    tools
}
