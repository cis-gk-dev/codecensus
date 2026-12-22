use super::{acts, created, Act, Place};

/// One word for each act: `+a` makes a table, `~a` a temporary one, `a>b`
/// renames, `!a` alters, `-a` drops, `-a.` drops a column and `=a` writes rows.
fn short(text: &str, place: Place) -> String {
    let acts = acts(text, place).into_iter().map(|act| match act {
        Act::Create { table, temporary } => format!("{}{table}", if temporary { '~' } else { '+' }),
        Act::Rename { from, to } => format!("{from}>{to}"),
        Act::Alter(table) => format!("!{table}"),
        Act::AlterType => "!type".to_string(),
        Act::DropColumn(table) => format!("-{table}."),
        Act::DropTable(table) => format!("-{table}"),
        Act::Write(table) => format!("={table}"),
    });
    acts.collect::<Vec<_>>().join(" ")
}

fn assert_acts(cases: &[(&str, &str, &str)]) {
    for (name, text, expected) in cases {
        assert_eq!(short(text, Place::File), *expected, "{name}");
    }
}

#[test]
fn migrations_as_the_tools_write_them() {
    assert_acts(&[
        (
            "prisma warnings",
            "/*\n  Warnings:\n\n  - You are about to drop the column `bio` on the `User` table; all data will be lost.\n\n*/\n\
             -- AlterTable\nALTER TABLE \"User\" DROP COLUMN \"bio\",\nADD COLUMN     \"age\" INTEGER;\n\n\
             -- DropTable\nDROP TABLE \"Note\";\n\n-- CreateTable\nCREATE TABLE \"public\".\"Post\" (\n    \"id\" TEXT NOT NULL,\n\n    CONSTRAINT \"Post_pkey\" PRIMARY KEY (\"id\")\n);\n",
            "!user -user. -note +post",
        ),
        (
            "prisma on SQLite",
            "-- RedefineTables\nPRAGMA defer_foreign_keys=ON;\nPRAGMA foreign_keys=OFF;\nCREATE TABLE \"new_User\" (\n    \"id\" INTEGER NOT NULL PRIMARY KEY\n);\n\
             INSERT INTO \"new_User\" (\"id\") SELECT \"id\" FROM \"User\";\nDROP TABLE \"User\";\nALTER TABLE \"new_User\" RENAME TO \"User\";\n",
            "+new_user =new_user -user !new_user new_user>user",
        ),
        (
            "drizzle on PostgreSQL",
            "DO $$ BEGIN\n CREATE TYPE \"public\".\"role\" AS ENUM('a', 'b;');\nEXCEPTION\n WHEN duplicate_object THEN null;\nEND $$;\n--> statement-breakpoint\n\
             DO $$ BEGIN\n ALTER TABLE \"post\" ADD CONSTRAINT \"fk\" FOREIGN KEY (\"a\") REFERENCES \"public\".\"user\"(\"id\") ON DELETE cascade ON UPDATE no action;\nEXCEPTION\n WHEN duplicate_object THEN null;\nEND $$;\n--> statement-breakpoint\n\
             ALTER TABLE \"post\" ALTER COLUMN \"b\" DROP NOT NULL;--> statement-breakpoint\nALTER TABLE \"post\" DROP COLUMN IF EXISTS \"c\";",
            "!post !post !post -post.",
        ),
        (
            "D1",
            "-- Migration number: 0002 \t 2025-01-01T00:00:00.000Z\nALTER TABLE users ADD COLUMN seen_at TEXT; -- when; may be null\nUPDATE users SET seen_at = created_at;\n",
            "!users =users",
        ),
        (
            "Flyway on SQL Server, no semicolons",
            "IF NOT EXISTS (SELECT * FROM sys.tables WHERE name = 'a')\nCREATE TABLE [dbo].[a] (\n  [id] INT\n)\nGO\n\
             IF COL_LENGTH('a', 'b') IS NULL ALTER TABLE [dbo].[a] ADD [b] INT\nUPDATE [dbo].[a]\nSET b = 1\nDELETE FROM dbo.c\nGO\n\
             CREATE PROCEDURE p AS\nBEGIN\n  UPDATE a SET b = 1;\nEND\nUPDATE a SET b = 2\nGO\nDROP TABLE old\n",
            "+a !a =a =c -old",
        ),
        (
            "Flyway on Oracle",
            "CREATE OR REPLACE PROCEDURE p AS\n  n NUMBER;\nBEGIN\n  DELETE FROM a;\nEND;\n/\nBEGIN\n  UPDATE a SET b = 1;\n  COMMIT;\nEND;\n/\nALTER TABLE a DROP (b);\n",
            "=a !a -a.",
        ),
        (
            "Flyway on MySQL",
            "DROP TABLE IF EXISTS `old`, `older`;\nDELIMITER $$\nCREATE TRIGGER t AFTER INSERT ON a FOR EACH ROW BEGIN\n  IF NEW.x THEN\n    UPDATE b SET y = 1;\n  END IF;\nEND$$\n\
             CREATE TRIGGER u AFTER INSERT ON a FOR EACH ROW BEGIN DELETE FROM b; END$$\nDELIMITER ;\nINSERT IGNORE INTO `a` VALUES ('it\\'s; DROP TABLE z', 1);\nRENAME TABLE a TO b, c TO d;\n",
            "-old -older =a a>b c>d",
        ),
        (
            "goose",
            "-- +goose Up\n-- +goose StatementBegin\nCREATE TABLE a (b int);\n-- +goose StatementEnd\n\n-- +goose Down\n-- +goose StatementBegin\nDROP TABLE a;\n-- +goose StatementEnd\n",
            "+a",
        ),
        (
            "dbmate",
            "-- migrate:up\nALTER TABLE a ADD b int;\n\n-- migrate:down\nALTER TABLE a DROP b;\n",
            "!a",
        ),
        (
            "Rails and Django as SQL",
            "BEGIN;\nALTER TABLE \"shop_item\" ADD COLUMN \"b\" integer NULL;\nUPDATE \"shop_item\" SET \"b\" = 0 WHERE \"b\" IS NULL; SET CONSTRAINTS ALL IMMEDIATE;\nALTER TABLE \"shop_item\" DROP CONSTRAINT \"c\";\nCOMMIT;\n",
            "!shop_item =shop_item !shop_item",
        ),
        (
            "Alembic, offline",
            "BEGIN;\n\n-- Running upgrade  -> 1a2b\n\nCREATE TABLE alembic_version (\n    version_num VARCHAR(32) NOT NULL\n);\n\nINSERT INTO alembic_version (version_num) VALUES ('1a2b') RETURNING alembic_version.version_num;\n\nCOMMIT;\n",
            "+alembic_version =alembic_version",
        ),
        (
            "pg_dump",
            "CREATE TABLE public.a (\n    x text\n);\nALTER TABLE public.a OWNER TO postgres;\nCOPY public.a (x) FROM stdin;\nit's; DROP TABLE a;\n\\.\n\nALTER TABLE ONLY public.a\n    ADD CONSTRAINT a_pkey PRIMARY KEY (x);\n",
            "+a !a =a !a",
        ),
    ]);
}

#[test]
fn a_statement_ends_where_its_dialect_ends_it() {
    assert_acts(&[
        ("nested comment", "/* a /* b; */ DROP TABLE c; */ DROP TABLE d;", "-d"),
        ("flat comment", "/* see /* above */ DROP TABLE d;", "-d"),
        ("MySQL comment", "# old; DROP TABLE a;\nDROP TABLE b;", "-b"),
        ("operator", "SELECT a #>> '{b}' FROM c; DROP TABLE b;", "-b"),
        ("doubled quote", "INSERT INTO a VALUES ('it''s; DROP TABLE b;');", "=a"),
        ("quoted name", "CREATE TABLE \"a;b\" (x int);", "+a;b"),
        ("tag", "CREATE FUNCTION f() AS $function$ BEGIN IF a THEN DELETE FROM b; END IF; END; $function$ LANGUAGE plpgsql; DROP TABLE c;", "-c"),
        ("other tag inside", "CREATE FUNCTION f() AS $a$ BEGIN EXECUTE $$ DROP TABLE b; $$; END $a$; DROP TABLE c;", "-c"),
        ("SQLite trigger", "CREATE TRIGGER t AFTER UPDATE ON a WHEN new.x IS NOT NULL BEGIN UPDATE a SET y = CASE WHEN 1 THEN 2 END; DELETE FROM b; END; DROP TABLE c;", "-c"),
        ("trigger without a body", "CREATE TRIGGER t AFTER INSERT ON a REFERENCING NEW TABLE AS n FOR EACH STATEMENT EXECUTE FUNCTION f(); DROP TABLE c;", "-c"),
        ("upsert", "INSERT INTO a VALUES (1)\nON CONFLICT (x) DO\nUPDATE SET y = 1;", "=a"),
        ("foreign key", "CREATE TABLE a (x int REFERENCES b ON DELETE CASCADE\nON UPDATE CASCADE);", "+a"),
        ("lines", "ALTER TABLE a\n  DROP COLUMN b,\n  ALTER COLUMN c TYPE text,\n  DROP CONSTRAINT d,\n  DROP e;", "!a -a. -a."),
        ("open string", "CREATE TABLE a (x int); SELECT 'open; DROP TABLE a;", "+a"),
        ("backslash", "INSERT INTO a VALUES ('C:\\'); DROP TABLE b;", "=a -b"),
        ("escape string", "INSERT INTO a VALUES (E'\\''); DROP TABLE b;", "=a -b"),
        ("CTE", "WITH b AS (SELECT 1) DELETE FROM a USING b;", "=a"),
        ("CTE that writes", "WITH b AS (UPDATE a SET x = 1 RETURNING *) SELECT * FROM b;", "=a"),
        ("CTE that reads", "WITH b AS (SELECT updated_at FROM c FOR UPDATE) SELECT 1;", ""),
        ("temporary", "CREATE TEMP TABLE a (x int); CREATE TABLE #b (x int); DROP TABLE #b; UPDATE STATISTICS c;", "~a"),
        ("another alphabet", "CREATE TABLE 顧客 (x int);", "+顧客"),
        ("placeholder", "UPDATE ${schema}.a SET x = 1;", "=a"),
        ("nothing", "SET x = 1; GRANT CREATE TABLE, INSERT ON a TO b; COMMENT ON TABLE a IS 'b';", ""),
    ]);
}

#[test]
fn a_string_of_code_is_unescaped_and_can_be_a_sentence() {
    for (text, expected) in [
        ("-- a\\nCREATE TABLE \\\"b\\\" (x int)", "+b"),
        ("CREATE TABLE \\`b\\` (x int)", "+b"),
        ("Update the table", ""),
        ("Delete user", ""),
        ("insert date", ""),
        ("truncate a long name", ""),
        ("Then CREATE TABLE a (x int)", ""),
    ] {
        assert_eq!(short(text, Place::Code), expected, "{text}");
    }
}

fn names(text: &str) -> Vec<String> {
    created(text, Place::Code).into_iter().collect()
}

#[test]
fn created_names_are_read_in_every_quoting() {
    assert_eq!(
        names(
            "create table a (x int); CREATE TABLE IF NOT EXISTS \"s\".\"B\" (x int);\n\
             CREATE UNLOGGED TABLE `c`(x int); CREATE TABLE [dbo].[d] (x int);\n\
             CREATE VIRTUAL TABLE e USING fts5(x); CREATE TABLE \\`f\\` (x int);"
        ),
        ["a", "b", "c", "d", "e", "f"]
    );
}

#[test]
fn prose_temporary_and_built_names_are_not_created_tables() {
    for text in [
        "Create table view for users",
        "CREATE TEMP TABLE a (x int)",
        "CREATE TABLE ${name} (x int)",
        "CREATE TABLE %s (x int)",
        "CREATE TABLE a_{name} (x int)",
        "-- CREATE TABLE a (x int)",
        "/* CREATE TABLE a (x int); */",
        "recreate table a (x int)",
        "CREATE TABLE \"a",
        "CREATE TABLE new_a (x int); ALTER TABLE new_a RENAME TO a;",
        "CREATE TABLE old_a AS SELECT * FROM a; DROP TABLE old_a;",
    ] {
        assert!(names(text).is_empty(), "{text}");
    }
}
