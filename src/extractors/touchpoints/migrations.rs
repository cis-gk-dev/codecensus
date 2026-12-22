//! Database migrations: which files are one, which tool they belong to, and
//! whether they alter, drop or fill what is already there. Table names are
//! compared within a file and dropped.

use std::collections::BTreeSet;

use crate::extract::FileInput;
use crate::report::{MigrationFacts, MigrationTool as T};

use super::ops::{is_comment, is_prose};
use super::tables::{is, name, word};
use super::{code, delivery, scope};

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
        let changes = if ["down.sql", ".undo.sql"]
            .iter()
            .any(|end| name.ends_with(end))
        {
            Changes::default()
        } else if file.has_extension("sql") {
            sql(text)
        } else {
            steps(
                text,
                code::lang(file).is_none() && !file.has_extension("rb"),
            )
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

#[derive(Debug, Default, PartialEq, Eq)]
struct Changes {
    alters: bool,
    drops: bool,
    data: bool,
}

/// The lines of a migration that go forward: not those after a mark that
/// starts the way back.
fn forward(text: &str) -> impl Iterator<Item = &str> {
    const BACK: &[&str] = &[
        "+goose down",
        "+migrate down",
        "migrate:down",
        "def downgrade",
        "def down",
        "void down(",
        "function down",
        "exports.down",
        "async down(",
        "down(",
        "down:",
        "down =",
        "<rollback",
        "rollback:",
    ];
    const FORTH: &[&str] = &[
        "+goose up",
        "+migrate up",
        "migrate:up",
        "def upgrade",
        "def up",
        "void up(",
        "function up",
        "exports.up",
        "async up(",
        "up(",
        "up:",
        "up =",
        "</rollback>",
        "<changeset",
        "changeset:",
    ];
    let mut back = false;
    text.lines().filter(move |line| {
        let line = line.trim_start().to_ascii_lowercase();
        let starts = |marks: &[&str]| {
            marks.iter().any(|mark| {
                line.strip_prefix(mark).is_some()
                    || (!mark.starts_with(['d', 'u']) && line.contains(mark))
                    || line
                        .strip_prefix("public ")
                        .or_else(|| line.strip_prefix("protected override "))
                        .is_some_and(|rest| rest.starts_with(mark))
            })
        };
        if starts(BACK) {
            back = true;
        } else if starts(FORTH) {
            back = false;
        }
        !back
    })
}

/// What the statements of a SQL migration do.
fn sql(text: &str) -> Changes {
    let mut lines = String::new();
    for line in forward(text).filter(|line| !line.trim_start().starts_with("--")) {
        lines.push_str(line);
        lines.push('\n');
    }
    let mut changes = Changes::default();
    let mut dropped = Vec::new();
    let mut filled = Vec::new();
    let mut renamed = BTreeSet::new();
    let mut replaced = BTreeSet::new();
    // The body of a trigger or a function runs later, not now.
    let mut body = false;
    let mut quoted = false;
    for statement in lines.split(';') {
        let (verb, rest) = word(statement);
        let marks = statement.matches("$$").count();
        if body {
            quoted ^= marks % 2 == 1;
            body = quoted || !(is(verb, &["end"]) || marks > 0);
            continue;
        }
        if is(verb, &["create"]) {
            let mut words = rest.split_whitespace().take(5);
            if words.any(|word| is(word, &["trigger", "function", "procedure"])) {
                quoted = marks % 2 == 1;
                body = quoted || (marks == 0 && !is_whole_body(statement));
            }
            continue;
        }
        let (object, after) = word(rest);
        if is(verb, &["alter"]) {
            changes.alters |= is(object, &["table", "type"]);
            let (from, after) = name(after);
            let (action, after) = word(after);
            let (next, after) = word(after);
            if is(action, &["rename"]) && is(next, &["to"]) {
                renamed.insert(from);
                replaced.insert(name(after).0);
            }
            changes.drops |= is(action, &["drop"]) && is(next, &["column"]);
        } else if is(verb, &["drop"]) && is(object, &["table"]) {
            let named = if is(word(after).0, &["if"]) {
                word(word(after).1).1
            } else {
                after
            };
            dropped.push(name(named).0);
        } else if is(verb, &["insert", "replace", "merge"]) && is(object, &["into", "or"]) {
            filled.push(name(after).0);
        } else if is(verb, &["with"]) {
            // A query with names in front can end in a write.
            changes.data |= rest
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|word| is(word, &["insert", "update", "delete", "merge"]));
        } else if is(verb, &["update", "truncate"])
            || (is(verb, &["delete"]) && is(object, &["from"]))
        {
            changes.data = true;
        }
    }
    changes.drops |= dropped.iter().any(|table| !replaced.contains(table));
    changes.data |= filled.iter().any(|table| !renamed.contains(table));
    changes
}

/// A routine that ends in its own statement (`LANGUAGE sql AS '...'`).
fn is_whole_body(statement: &str) -> bool {
    !statement
        .split_whitespace()
        .any(|word| is(word, &["begin"]))
}

const ALTERS: &[&str] = &[
    "altertable",
    "alter_table",
    "altercolumn",
    "alter_column",
    "addcolumn",
    "add_column",
    "addfield",
    "alterfield",
    "renamefield",
    "renamemodel",
    "renamecolumn",
    "rename_column",
    "renametable",
    "rename_table",
    "changecolumn",
    "change_column",
    "modifydatatype",
    "schema::table",
    "schema.table",
    "alter table",
];

const DROPS: &[&str] = &[
    "droptable",
    "drop_table",
    "dropcolumn",
    "drop_column",
    "deletemodel",
    "removefield",
    "removecolumn",
    "remove_column",
    "dropifexists",
    "drop table",
    "drop column",
];

const FILLS: &[&str] = &[
    "runpython",
    "bulk_insert",
    "bulkinsert",
    "insertdata",
    "updatedata",
    "deletedata",
    "loaddata",
    "update_all",
    ".insert(",
    "->insert(",
    ".update(",
    "->update(",
    "insert into ",
    "delete from ",
];

/// What the calls of a migration in code do, or the changes of a changelog.
fn steps(text: &str, changelog: bool) -> Changes {
    let mut changes = Changes::default();
    for line in forward(text) {
        let line = line.trim().to_ascii_lowercase();
        if is_comment(&line) || line.starts_with("import ") || line.starts_with("from ") {
            continue;
        }
        let holds = |marks: &[&str]| marks.iter().any(|mark| line.contains(mark));
        changes.alters |= holds(ALTERS);
        changes.drops |= holds(DROPS);
        changes.data |= holds(FILLS)
            || (line.contains("update ") && line.contains(" set "))
            || (changelog
                && [
                    "<insert ",
                    "<update ",
                    "<delete ",
                    "- insert:",
                    "- update:",
                    "- delete:",
                ]
                .iter()
                .any(|mark| line.starts_with(mark)));
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::{sql, steps, Changes};

    fn changes(alters: bool, drops: bool, data: bool) -> Changes {
        Changes {
            alters,
            drops,
            data,
        }
    }

    #[test]
    fn sql_statements_by_what_they_do_to_what_exists() {
        for (text, expected) in [
            ("CREATE INDEX a ON b (c);", changes(false, false, false)),
            ("alter table \"a\" drop column b;", changes(true, true, false)),
            ("DROP TABLE IF EXISTS a;", changes(false, true, false)),
            ("INSERT INTO a VALUES (1);", changes(false, false, true)),
            (
                "WITH b AS (SELECT 1) DELETE FROM a USING b;",
                changes(false, false, true),
            ),
            (
                "WITH b AS (SELECT updated_at FROM c) SELECT 1;",
                changes(false, false, false),
            ),
            (
                "-- +goose Up\nCREATE TABLE a (b int);\n-- +goose Down\nDROP TABLE a;",
                changes(false, false, false),
            ),
            (
                "CREATE FUNCTION f() RETURNS trigger AS $$ BEGIN DELETE FROM a; RETURN NEW; END; $$ LANGUAGE plpgsql;\nTRUNCATE a;",
                changes(false, false, true),
            ),
            (
                "CREATE FUNCTION f() RETURNS trigger AS $$ BEGIN DELETE FROM a; RETURN NEW; END; $$ LANGUAGE plpgsql;",
                changes(false, false, false),
            ),
        ] {
            assert_eq!(sql(text), expected, "{text}");
        }
    }

    #[test]
    fn the_way_back_of_code_is_not_a_change() {
        let knex = "exports.up = (knex) => knex.schema.createTable('a');\nexports.down = (knex) => knex.schema.dropTable('a');\n";
        assert_eq!(steps(knex, false), changes(false, false, false));
        let laravel = "public function up() {\n Schema::table('a', fn ($t) => $t->dropColumn('b'));\n}\npublic function down() {\n DB::table('a')->insert([]);\n}\n";
        assert_eq!(steps(laravel, false), changes(true, true, false));
        let changelog = "<changeSet id=\"1\">\n<insert tableName=\"a\"/>\n<rollback>\n<dropTable/>\n</rollback>\n</changeSet>\n";
        assert_eq!(steps(changelog, true), changes(false, false, true));
    }
}
