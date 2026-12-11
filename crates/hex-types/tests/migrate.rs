//! The migrations `hex db generate` writes (T183): from the tables of a
//! schema before and after a change, in Postgres and SQLite.

use hex_syntax::{parse, SourceFile};
use hex_types::query::dialect::{Dialect, Postgres, Sqlite};
use hex_types::query::migrate::{self, Renames, Snapshot};
use hex_types::{check, resolve};

/// The snapshot of the one schema of `text`, written with `Postgres` or
/// `Sqlite` where `DB` is; panics on an error in the program.
fn snapshot(text: &str, dialect: &dyn Dialect) -> Snapshot {
    let module = if dialect.name() == "Postgres" {
        "Postgres"
    } else {
        "Sqlite"
    };
    let text = text.replace("DB.", &format!("{module}."));
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    let errors: Vec<String> = (parsed.diagnostics.iter())
        .chain(&res.diagnostics)
        .chain(&checked.diagnostics)
        .map(|d| d.render(&file))
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let [schema] = checked.schemas.as_slice() else {
        panic!("one schema: {:?}", checked.schemas);
    };
    let tables: Vec<_> = schema.tables.iter().map(|t| &checked.tables[t]).collect();
    Snapshot::of(dialect, &tables)
}

/// The migration from `before` to `after` in both dialects, with what it
/// loses and warns of, and the tables and columns a rename may hide.
fn migration(before: &str, after: &str, renames: &Renames) -> String {
    let mut out = String::new();
    for d in [&Postgres as &dyn Dialect, &Sqlite] {
        let old = if before.is_empty() {
            Snapshot::default()
        } else {
            snapshot(before, d)
        };
        let new = snapshot(after, d);
        let diff = migrate::diff(&old, &new, renames);
        out.push_str(&format!("-- {}\n", d.name()));
        let unmatched = migrate::unmatched(&old, &new, renames);
        if !unmatched.dropped_tables.is_empty() && !unmatched.created_tables.is_empty() {
            out.push_str(&format!(
                "-- a rename? tables gone {:?}, new {:?}\n",
                unmatched.dropped_tables, unmatched.created_tables
            ));
        }
        for (table, gone, added) in &unmatched.columns {
            if !gone.is_empty() && !added.is_empty() {
                out.push_str(&format!(
                    "-- a rename? in {table}, columns gone {gone:?}, new {added:?}\n"
                ));
            }
        }
        for loss in diff.losses() {
            out.push_str(&format!("-- loses {}: {}\n", loss.item, loss.what));
        }
        for warning in diff.warnings() {
            out.push_str(&format!("-- warning: {warning}\n"));
        }
        for (table, column) in migrate::unindexed_references(&new) {
            out.push_str(&format!("-- no index: {table}.{column}\n"));
        }
        out.push_str(&migrate::write(d, &diff));
    }
    out
}

const BASE: &str = r#"type role = Admin | Member

@deriving(Query.Table)
@name("users")
@unique(["tenant", "email"])
type user = {
  @primary @uuid id: string,
  tenant: int,
  email: string,
  @maxLength(40) name?: string,
  @default(Member) role: role,
  age: int,
}

@deriving(Query.Table)
@name("posts")
type post = {
  @primary @autoIncrement id: int,
  @references(user) @onDelete(Cascade) @index author: string,
  title: string,
  @defaultNow at: Date.t,
}

pub let schema = DB.schema("main", [users, posts])
"#;

#[test]
fn the_first_migration_creates_the_schema() {
    insta::assert_snapshot!(migration("", BASE, &Renames::default()));
}

#[test]
fn no_change_writes_nothing() {
    assert_eq!(
        migration(BASE, BASE, &Renames::default()),
        "-- Postgres\n-- SQLite\n"
    );
}

#[test]
fn columns_added_dropped_and_changed() {
    // `age` is dropped, `bio` (optional), `score` (required, with a
    // default) and `nick` (required, without one, a warning) are added;
    // `name` gets longer, `role` loses its default, and `title` becomes
    // optional and unique. Postgres changes each in place; SQLite builds
    // both tables again, since it can change no column in place.
    let after = BASE
        .replace(
            "  age: int,\n",
            "  bio?: string,\n  @default(0) score: int,\n  nick: string,\n",
        )
        .replace("@maxLength(40) name?", "@maxLength(80) name?")
        .replace("@default(Member) role", "role")
        .replace("  title: string,", "  @unique title?: string,");
    insta::assert_snapshot!(migration(BASE, &after, &Renames::default()));
}

#[test]
fn a_column_added_alone_needs_no_rebuild() {
    let after = BASE.replace("  age: int,\n", "  age: int,\n  bio?: string,\n");
    insta::assert_snapshot!(migration(BASE, &after, &Renames::default()));
}

#[test]
fn renames_of_a_table_and_a_column() {
    // Without `Renames`, a drop and an add, which may hide a rename; with
    // them, the table and column keep their rows, Postgres renames the
    // constraints named after them, and the index named after the table
    // is renamed.
    let after = BASE
        .replace("@name(\"posts\")", "@name(\"articles\")")
        .replace("[users, posts]", "[users, articles]")
        .replace("  email: string,", "  mail: string,")
        .replace("[\"tenant\", \"email\"]", "[\"tenant\", \"mail\"]");
    let renames = Renames {
        tables: vec![("posts".into(), "articles".into())],
        columns: vec![("users".into(), "email".into(), "mail".into())],
    };
    insta::assert_snapshot!(format!(
        "{}\n-- with the renames\n{}",
        migration(BASE, &after, &Renames::default()),
        migration(BASE, &after, &renames)
    ));
}

#[test]
fn indexes_added_dropped_and_changed() {
    let after = BASE
        .replace(
            "@unique([\"tenant\", \"email\"])",
            "@unique([\"tenant\", \"email\"], \"by_mail\")\n@index([\"tenant\", \"age\"])",
        )
        .replace(
            "@onDelete(Cascade) @index author",
            "@onDelete(Cascade) author",
        )
        .replace("  title: string,", "  @index title: string,");
    insta::assert_snapshot!(migration(BASE, &after, &Renames::default()));
}

const CYCLE: &str = r#"@deriving(Query.Table)
@name("users")
type user = {
  @primary @autoIncrement id: int,
  name: string,
  @references(team) @onDelete(SetNull) @index teamId?: int,
}

@deriving(Query.Table)
@name("teams")
type team = {
  @primary @autoIncrement id: int,
  @references(user) @index ownerId: int,
}

pub let schema = DB.schema("main", [users, teams])
"#;

#[test]
fn a_cycle_of_references() {
    // D186: Postgres creates `teams` first, which `users.team_id` (the
    // optional field) references, then adds that reference after both;
    // SQLite writes it in `create table`. Dropping both drops the
    // references between them first in Postgres.
    let kept = r#"@deriving(Query.Table)
@name("rest")
type rest = {@primary id: int}

pub let schema = DB.schema("main", [rest])
"#;
    insta::assert_snapshot!(format!(
        "{}\n-- dropped\n{}",
        migration("", CYCLE, &Renames::default()),
        migration(CYCLE, kept, &Renames::default())
    ));
}
