//! What a migration does to what exists: the statements of a SQL file, the
//! calls and the SQL strings of a migration in code, and the changes of a
//! changelog. Only the way forward counts.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::extract::FileInput;
use crate::extractors::sql::{acts, Act, Place};

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Changes {
    pub alters: bool,
    pub drops: bool,
    pub data: bool,
}

impl Changes {
    fn and(self, other: Self) -> Self {
        Self {
            alters: self.alters || other.alters,
            drops: self.drops || other.drops,
            data: self.data || other.data,
        }
    }
}

pub(super) fn read(file: &FileInput, text: &str) -> Changes {
    if file.has_extension("sql") {
        of_acts(&acts(text, Place::File))
    } else if file.has_extension("xml") {
        xml_changelog(text)
    } else if file.has_extension("yaml") || file.has_extension("yml") {
        yaml_changelog(text)
    } else {
        code(text, Style::of(file))
    }
}

/// Tables that a migration drops and creates again around a copy of their rows:
/// the rows go into a table that it makes and drops for that.
fn rebuilt(acts: &[Act]) -> BTreeSet<&String> {
    let mut made = BTreeSet::new();
    let mut dropped = BTreeSet::new();
    let mut again = BTreeSet::new();
    let mut copied = false;
    for act in acts {
        match act {
            Act::Create { table, .. } => {
                if dropped.contains(table) {
                    again.insert(table);
                }
                made.insert(table);
            }
            Act::DropTable(table) if made.contains(table) => copied |= !again.contains(table),
            Act::DropTable(table) => {
                dropped.insert(table);
            }
            _ => {}
        }
    }
    if copied {
        again
    } else {
        BTreeSet::new()
    }
}

/// What a list of acts changes. A table that the same migration made is not
/// one that exists: to alter or drop it is a part of making it. A copy into a
/// new table that then takes the old name, or back from one, alters the old
/// one.
fn of_acts(acts: &[Act]) -> Changes {
    let mut changes = Changes::default();
    let mut renamed = BTreeSet::new();
    let mut replaced = BTreeSet::new();
    for act in acts {
        if let Act::Rename { from, to } = act {
            renamed.insert(from);
            replaced.insert(to);
        }
    }
    let rebuilt = rebuilt(acts);
    changes.alters |= !rebuilt.is_empty();
    let mut made = BTreeSet::new();
    let mut scratch = BTreeSet::new();
    for act in acts {
        match act {
            Act::Create { table, temporary } => {
                made.insert(table);
                if *temporary {
                    scratch.insert(table);
                }
            }
            Act::Rename { .. } | Act::AlterType => changes.alters = true,
            Act::Alter(table) => changes.alters |= !made.contains(table),
            Act::DropColumn(table) => changes.drops |= !made.contains(table),
            Act::DropTable(table) => {
                changes.drops |=
                    !made.contains(table) && !replaced.contains(table) && !rebuilt.contains(table);
            }
            Act::Write(table) => {
                changes.data |= !renamed.contains(table)
                    && !scratch.contains(table)
                    && !rebuilt.contains(table);
            }
        }
    }
    changes
}

/// How a language writes comments and strings.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    /// `//`, `/* */`; a quoted string ends on its line.
    C,
    /// `//`, `#`, `/* */`; a quoted string can go over lines.
    Php,
    /// `#`; a text in front of a body is a comment.
    Python,
    /// `#`; a quoted string can go over lines.
    Ruby,
}

impl Style {
    fn of(file: &FileInput) -> Self {
        if file.has_extension("py") {
            Self::Python
        } else if file.has_extension("rb") {
            Self::Ruby
        } else if file.has_extension("php") {
            Self::Php
        } else {
            Self::C
        }
    }
}

/// Code without its comments, and with `""` for each string. A string that is a
/// key stays as it is.
#[derive(Default)]
struct Source {
    plain: String,
    /// Each string with its place in `plain`. Strings that are joined are one.
    strings: Vec<(usize, String)>,
    /// The part of `plain` that is known to only join the last string to the
    /// next one ends here.
    joined: usize,
}

impl Source {
    fn string(&mut self, value: &str, is_key: bool) {
        if is_key {
            self.plain.push_str(value);
            return;
        }
        if let Some((_, last)) = self.strings.last_mut() {
            let between = self.plain.get(self.joined..).unwrap_or("");
            if between
                .chars()
                .all(|c| c.is_whitespace() || matches!(c, '+' | '.'))
            {
                last.push_str(value);
                self.joined = self.plain.len();
                return;
            }
        }
        self.strings.push((self.plain.len(), value.to_string()));
        self.plain.push_str("\"\"");
        self.joined = self.plain.len();
    }

    fn of(text: &str, style: Style) -> Self {
        let mut source = Self::default();
        let bytes = text.as_bytes();
        let find =
            |from: usize, end: &str| text.get(from..).and_then(|t| t.find(end)).map(|n| from + n);
        let mut at = 0;
        while let Some(c) = text[at..].chars().next() {
            let rest = &text[at..];
            let slashes = matches!(style, Style::C | Style::Php);
            if (slashes && rest.starts_with("//")) || (style != Style::C && c == '#') {
                at = find(at, "\n").unwrap_or(text.len());
            } else if slashes && rest.starts_with("/*") {
                at = find(at + 2, "*/").map_or(text.len(), |end| end + 2);
            } else if rest.starts_with("\"\"\"") || rest.starts_with("'''") {
                let end = find(at + 3, &rest[..3]).unwrap_or(text.len());
                let before = source.plain.trim_end().chars().next_back();
                // The text in front of a body says what it is for.
                if style == Style::Python && matches!(before, None | Some(':')) {
                    source.plain.push_str("\"\"");
                } else {
                    source.string(&text[at + 3..end], false);
                }
                at = (end + 3).min(text.len());
            } else if matches!(c, '"' | '\'' | '`') {
                let over_lines = c == '`' || matches!(style, Style::Php | Style::Ruby);
                let verbatim = c == '"' && ["@", "@$"].iter().any(|at| source.plain.ends_with(at));
                let end = quote_end(bytes, at, over_lines || verbatim, verbatim);
                let value = text[at + 1..end].trim_end_matches(['"', '\'', '`']);
                let is_key = value.len() <= 20 && text[end..].trim_start().starts_with(':');
                source.string(value, is_key);
                at = end;
            } else if let Some((body, next)) = heredoc(text, at, style) {
                source.string(&text[body], false);
                at = next;
            } else {
                source.plain.push(c);
                at += c.len_utf8();
            }
        }
        source
    }
}

/// The index after the closing quote, or the end of the line or file for one
/// that does not close.
fn quote_end(bytes: &[u8], open: usize, over_lines: bool, verbatim: bool) -> usize {
    let quote = bytes[open];
    let mut at = open + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' if !verbatim => at += 1,
            b'\n' if !over_lines => return at,
            c if c == quote => {
                if verbatim && bytes.get(at + 1) == Some(&quote) {
                    at += 1;
                } else {
                    return at + 1;
                }
            }
            _ => {}
        }
        at += 1;
    }
    bytes.len()
}

/// `<<~SQL` of Ruby and `<<<SQL` of PHP: the text, and where the code goes on.
/// One that does not close holds the rest of the file.
fn heredoc(text: &str, at: usize, style: Style) -> Option<(Range<usize>, usize)> {
    let opener = match style {
        Style::Ruby => "<<",
        Style::Php => "<<<",
        _ => return None,
    };
    let rest = text[at..].strip_prefix(opener)?;
    let name = rest.trim_start_matches(['~', '-', '"', '\'']);
    let length = name.find(|c: char| !(c.is_ascii_uppercase() || c == '_'))?;
    let name = Some(&name[..length]).filter(|name| !name.is_empty())?;
    let from = at + text[at..].find('\n')? + 1;
    let mut line_at = from;
    for line in text[from..].split_inclusive('\n') {
        let after = line.trim_start().strip_prefix(name);
        if after.is_some_and(|after| !after.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        {
            let indent = line.len() - line.trim_start().len();
            return Some((from..line_at, line_at + indent + name.len()));
        }
        line_at += line.len();
    }
    Some((from..text.len(), text.len()))
}

/// Words in front of the name of a function or a setting.
const MODIFIERS: &[&str] = &[
    "export",
    "default",
    "const",
    "let",
    "var",
    "async",
    "static",
    "public",
    "protected",
    "private",
    "override",
    "virtual",
    "final",
    "suspend",
    "void",
    "function",
    "function*",
    "fun",
    "def",
    "func",
];

/// Whether a piece of code opens the way back, or the way forward: a function,
/// method or setting called `down` or `up`, or Rails' `dir.down do`.
fn direction(piece: &str) -> Option<bool> {
    let mut rest = piece.trim();
    if rest.starts_with("class ") {
        return Some(false);
    }
    let mut defines = "";
    while let Some((word, after)) = rest.split_once(char::is_whitespace) {
        if !MODIFIERS.contains(&word) {
            break;
        }
        defines = word;
        rest = after.trim_start();
    }
    for object in ["module.exports.", "exports.", "self."] {
        rest = rest.strip_prefix(object).unwrap_or(rest);
    }
    let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'));
    let (name, after) = rest.split_at(end.unwrap_or(rest.len()));
    let block = after
        .strip_prefix('.')
        .map(|method| method.trim_end().trim_end_matches(" do"));
    if let Some(method @ ("up" | "down")) = block {
        return Some(method == "down");
    }
    let after = after.trim_start();
    if !(after.starts_with(['(', ':', '=', '<']) || (after.is_empty() && defines == "def")) {
        return None;
    }
    let is = |names: &[&str]| {
        names.iter().any(|expected| {
            // Go names the function of each file: `downAddUsers`.
            let part = name.get(..expected.len()).unwrap_or(name);
            let more = name[part.len()..].chars().next();
            part.eq_ignore_ascii_case(expected)
                && more.is_none_or(|c| defines == "func" && !c.is_lowercase())
        })
    };
    let function = matches!(defines, "def" | "function");
    if is(&["down", "downgrade", "backwards"]) || (function && is(&["reverse", "rollback"])) {
        Some(true)
    } else if is(&["up", "upgrade", "forwards"]) {
        Some(false)
    } else {
        None
    }
}

const ALTERS: &[&str] = &[
    "altertable",
    "alter_table",
    "altercolumn",
    "alter_column",
    "addcolumn",
    "add_column",
    "add_reference",
    "add_timestamps",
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
    "change_table",
    "schema::table",
    "schema::rename",
    "schema.table(",
    "alter.table(",
];

const DROPS: &[&str] = &[
    "droptable",
    "drop_table",
    "drop_join_table",
    "dropcolumn",
    "drop_column",
    "deletemodel",
    "removefield",
    "removecolumn",
    "remove_column",
    "remove_reference",
    "dropifexists",
    "delete.table(",
    "delete.column(",
];

const FILLS: &[&str] = &[
    "runpython",
    "bulk_insert",
    "bulkinsert",
    "bulkupdate",
    "bulkdelete",
    "insertdata",
    "updatedata",
    "deletedata",
    "update_all",
    "delete_all",
    ".insert(",
    "->insert(",
    ".update(",
    "->update(",
    "insert.intotable(",
    "update.table(",
];

/// Calls that print their text.
const PRINTS: &[&str] = &[
    "console.", "print", "puts ", "echo ", "say ", "log.", "logger", "fmt.p",
];

/// A migration in code: its calls, and the SQL of its strings.
fn code(text: &str, style: Style) -> Changes {
    let source = Source::of(text, style);
    let mut strings = source.strings.iter().peekable();
    let mut statements = Vec::new();
    let mut calls = Changes::default();
    let mut back = false;
    // Django's `RunSQL(forward, reverse)`: the strings of the call so far.
    let mut run_sql: Option<usize> = None;
    let mut at = 0;
    for piece in source.plain.split_inclusive(['\n', ',', '{', '}', ';']) {
        let end = at + piece.len();
        let mut held = Vec::new();
        while let Some((_, value)) = strings.next_if(|(start, _)| *start < end) {
            held.push(value);
        }
        at = end;
        let piece = piece.trim_end_matches(['\n', ',', '{', '}', ';']).trim();
        if let Some(turn) = direction(piece) {
            back = turn;
        }
        let lower = piece.to_ascii_lowercase();
        if lower.contains("runsql(") {
            run_sql = (!lower.contains('[')).then_some(0);
        } else if !lower.is_empty() && lower.trim_end_matches([')', ' ']) != "\"\"" {
            run_sql = None;
        }
        let reverses = lower.starts_with("reverse_sql") || run_sql.is_some_and(|before| before > 0);
        run_sql = run_sql.map(|before| before + held.len());
        let is_import = lower.starts_with("import ") || lower.starts_with("from ");
        if back || reverses || is_import {
            continue;
        }
        let holds = |marks: &[&str]| marks.iter().any(|mark| lower.contains(mark));
        calls.alters |= holds(ALTERS);
        calls.drops |= holds(DROPS);
        calls.data |= holds(FILLS);
        if !PRINTS.iter().any(|print| lower.starts_with(print)) {
            for value in held {
                statements.extend(acts(value, Place::Code));
            }
        }
    }
    calls.and(of_acts(&statements))
}

/// A change of a changelog by its name.
fn change(name: &str, changes: &mut Changes) {
    match name.to_ascii_lowercase().as_str() {
        "addcolumn" | "renamecolumn" | "renametable" | "modifydatatype" => changes.alters = true,
        "dropcolumn" | "droptable" => changes.drops = true,
        "insert" | "update" | "delete" | "loaddata" | "loadupdatedata" => changes.data = true,
        _ => {}
    }
}

fn xml_changelog(text: &str) -> Changes {
    let mut changes = Changes::default();
    let mut statements = Vec::new();
    let mut back = false;
    let mut comment = false;
    for piece in text.split('<').skip(1) {
        comment |= piece.starts_with("!--");
        if comment {
            comment = !piece.contains("-->");
            continue;
        }
        let (tag, body) = piece.split_once('>').unwrap_or((piece, ""));
        let end = tag
            .find([' ', '\n', '\r', '\t', '/'])
            .filter(|end| *end > 0);
        let name = &tag[..end.unwrap_or(tag.len())];
        let name = name.rsplit(':').next().unwrap_or(name);
        match name {
            "rollback" if !tag.ends_with('/') => back = true,
            "/rollback" | "changeSet" => back = false,
            _ if back => {}
            "sql" => statements.extend(acts(body, Place::File)),
            _ => {
                if let Some(raw) = piece.strip_prefix("![CDATA[") {
                    let raw = raw.split("]]>").next().unwrap_or("");
                    statements.extend(acts(raw, Place::File));
                }
                change(name, &mut changes);
            }
        }
    }
    changes.and(of_acts(&statements))
}

fn yaml_changelog(text: &str) -> Changes {
    let mut changes = Changes::default();
    let mut statements = Vec::new();
    let mut back = false;
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim_start_matches([' ', '-', '"', '\'']);
        match key.trim_end_matches([' ', '"', '\'']) {
            "rollback" => back = true,
            "changeSet" => back = false,
            _ if back => {}
            "sql" => statements.extend(acts(value.trim_matches([' ', '"', '\'']), Place::File)),
            key if value.trim().is_empty() => change(key, &mut changes),
            _ => {}
        }
    }
    changes.and(of_acts(&statements))
}

#[cfg(test)]
mod tests {
    use super::{code, of_acts, xml_changelog, yaml_changelog, Changes, Style};
    use crate::extractors::sql::{acts, Place};

    /// `a` for alters, `d` for drops and `w` for a change of data.
    fn letters(changes: &Changes) -> String {
        let all = [
            (changes.alters, 'a'),
            (changes.drops, 'd'),
            (changes.data, 'w'),
        ];
        all.iter().filter(|(on, _)| *on).map(|(_, c)| c).collect()
    }

    #[test]
    fn sql_counts_only_what_it_does_to_tables_that_exist() {
        for (text, expected) in [
            ("CREATE INDEX a ON b (c);", ""),
            ("alter table \"a\" drop column b;", "ad"),
            ("DROP TABLE IF EXISTS a;", "d"),
            ("INSERT INTO a VALUES (1);", "w"),
            ("CREATE TABLE a (x int); ALTER TABLE a ADD FOREIGN KEY (x) REFERENCES b (y);", ""),
            ("CREATE TABLE a (x int); INSERT INTO a VALUES (1);", "w"),
            ("CREATE TEMP TABLE a AS SELECT 1; UPDATE a SET x = 1; DROP TABLE a;", ""),
            ("ALTER TABLE a RENAME TO a_old; CREATE TABLE a (x int); INSERT INTO a SELECT x FROM a_old; DROP TABLE a_old;", "a"),
            ("CREATE TABLE b AS SELECT * FROM a; DROP TABLE a; CREATE TABLE a (x int); INSERT INTO a SELECT x FROM b; DROP TABLE b;", "a"),
            ("DROP TABLE IF EXISTS a; CREATE TABLE a (x int); INSERT INTO a VALUES (1);", "dw"),
            ("-- +goose Up\nCREATE TABLE a (b int);\n-- +goose Down\nDROP TABLE a;", ""),
            ("CREATE FUNCTION f() RETURNS trigger AS $$ BEGIN DELETE FROM a; RETURN NEW; END; $$ LANGUAGE plpgsql;\nTRUNCATE a;", "w"),
        ] {
            assert_eq!(letters(&of_acts(&acts(text, Place::File))), expected, "{text}");
        }
    }

    #[test]
    fn migrations_in_code_as_the_tools_write_them() {
        for (name, style, text, expected) in [
            ("knex", Style::C, "exports.up = (knex) => knex.schema.createTable('a');\nexports.down = (knex) => knex.schema.dropTable('a');\n", ""),
            ("knex raw", Style::C, "exports.up = async (knex) => {\n  await knex.raw(`\n    ALTER TABLE a ADD b int;\n    CREATE FUNCTION f() RETURNS void AS $$ BEGIN UPDATE a SET b = 1; END; $$ LANGUAGE plpgsql;\n  `);\n};\n", "a"),
            ("sequelize", Style::C, "module.exports = { up: (q) => q.addColumn('a', 'b'), down: (q) => q.removeColumn('a', 'b') };\n", "a"),
            ("sequelize, quoted", Style::C, "module.exports = {\n  'up': async (q) => q.bulkInsert('a', []),\n  'down': async (q) => q.dropTable('a'),\n};\n", "w"),
            ("typeorm", Style::C, "export class A implements MigrationInterface {\n  public async up(q: QueryRunner): Promise<void> {\n    await q.query(`ALTER TABLE \"a\" ` + `DROP COLUMN \"b\"`);\n  }\n  public async down(q: QueryRunner): Promise<void> {\n    await q.query(`UPDATE a SET b = 1`);\n  }\n}\n", "ad"),
            ("comments", Style::C, "export async function up(db) {\n  /* await db.dropTable('a');\n     alterTable */\n  await db.createTable('a'); // dropTable later\n  console.log('DROP TABLE a');\n}\n", ""),
            ("entity framework", Style::C, "protected override void Up(MigrationBuilder m) {\n  m.Sql(@\"UPDATE a SET b = \"\"c\"\";\");\n}\nprotected override void Down(MigrationBuilder m) {\n  m.DropTable(\"a\");\n}\n", "w"),
            ("goose in Go", Style::C, "func upA(tx *sql.Tx) error {\n\t_, err := tx.Exec(\"DELETE FROM a\")\n}\nfunc downA(tx *sql.Tx) error {\n\t_, err := tx.Exec(\"DROP TABLE a\")\n}\n", "w"),
            ("alembic", Style::Python, "\"\"\"drop table a, alter_table b\n\"\"\"\ndef upgrade() -> None:\n    \"\"\"drop_column\"\"\"\n    op.execute(\n        \"\"\"\n        UPDATE a\n        SET b = 1\n        \"\"\"\n    )\n    # op.drop_table('a')\n\ndef downgrade() -> None:\n    op.drop_table('a')\n", "w"),
            ("alembic batch", Style::Python, "def upgrade():\n    with op.batch_alter_table('a') as batch_op:\n        batch_op.drop_column('b')\n", "ad"),
            ("django", Style::Python, "def reverse(apps, editor):\n    pass\n\nclass Migration(migrations.Migration):\n    operations = [\n        migrations.AddField('a', 'b', models.TextField()),\n        migrations.RunSQL(\"CREATE INDEX i ON a (b)\", \"DROP TABLE a\"),\n        migrations.RunSQL(sql='CREATE INDEX i ON a (b)', reverse_sql='DROP TABLE a'),\n    ]\n", "a"),
            ("rails", Style::Ruby, "class A < ActiveRecord::Migration[7.1]\n  def up\n    execute <<~SQL\n      UPDATE users SET name = 'it''s' WHERE a;\n    SQL\n    # drop_table :b\n  end\n\n  def down\n    drop_table :a\n  end\nend\n", "w"),
            ("rails, reversible", Style::Ruby, "def change\n  reversible do |dir|\n    dir.up do\n      add_column :a, :b, :text\n    end\n    dir.down do\n      drop_table :a\n    end\n  end\nend\n", "a"),
            ("laravel", Style::Php, "public function up(): void\n{\n    Schema::table('a', function (Blueprint $t) {\n        $t->dropColumn('b');\n    });\n    DB::statement(\"\n        INSERT INTO a (x) VALUES (1)\n    \");\n}\npublic function down(): void\n{\n    Schema::dropIfExists('a');\n}\n", "adw"),
            ("laravel, create", Style::Php, "public function up()\n{\n    Schema::create('a', function ($t) { $t->comment('Update the row, set by hand'); });\n}\npublic function down()\n{\n    Schema::dropIfExists('a');\n}\n", ""),
        ] {
            assert_eq!(letters(&code(text, style)), expected, "{name}");
        }
    }

    #[test]
    fn changelogs_by_their_changes() {
        let xml = "<databaseChangeLog>\n<!-- <dropTable tableName=\"a\"/> -->\n<changeSet id=\"1\">\n<insert tableName=\"a\"/>\n\
                   <sql>ALTER TABLE a\nADD b int;</sql>\n<rollback><dropTable/></rollback>\n</changeSet>\n</databaseChangeLog>\n";
        assert_eq!(letters(&xml_changelog(xml)), "aw");
        let self_closing = "<changeSet id=\"1\"><rollback/><dropColumn/></changeSet>";
        assert_eq!(letters(&xml_changelog(self_closing)), "d");
        let yaml = "databaseChangeLog:\n  - changeSet:\n      changes:\n        - addColumn:\n            tableName: a\n        - sql:\n            sql: UPDATE a SET b = 1\n      rollback:\n        - dropTable:\n            tableName: a\n";
        assert_eq!(letters(&yaml_changelog(yaml)), "aw");
    }
}
