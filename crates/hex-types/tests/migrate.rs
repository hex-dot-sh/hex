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

#[test]
fn an_index_has_null_where_a_sort_has_it() {
    // D485: an index of Postgres serves a sort with NULL at the same end
    // only, and `Query.sortBy` has `None` first. So a column that may be
    // `None` now, or may no longer, turns the indexes it is in, under their
    // new names, but for those that are made with it.
    let before = schema(&[(
        "a",
        "@index([\"x\", \"id\"]) @index([\"y\", \"id\"]) @unique([\"z\", \"id\"])",
        "@primary id: int, x: int, y?: int, z: int, @index kept?: int, @index(\"w\") w: int",
    )]);
    let after = schema(&[(
        "b",
        "@index([\"x\", \"id\"]) @index([\"y\", \"id\"]) @unique([\"z\", \"id\"])",
        "@primary id: int, x?: int, y: int, z: int, @index kept?: int, @index(\"v\") w?: int",
    )]);
    insta::assert_snapshot!(migration(&before, &after, &renamed(&[("a", "b")], &[])));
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

/// A schema of `tables`, each a name, its attributes and its fields, whose
/// type is named after it: `r_users`.
fn schema(tables: &[(&str, &str, &str)]) -> String {
    let mut out = String::new();
    for (name, attributes, fields) in tables {
        out.push_str(&format!(
            "@deriving(Query.Table) @name(\"{name}\") {attributes}\ntype r_{name} = {{{fields}}}\n"
        ));
    }
    let names: Vec<&str> = tables.iter().map(|t| t.0).collect();
    out + &format!(
        "pub let schema = DB.schema(\"main\", [{}])\n",
        names.join(", ")
    )
}

fn renamed(tables: &[(&str, &str)], columns: &[(&str, &str, &str)]) -> Renames {
    Renames {
        tables: (tables.iter())
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        columns: (columns.iter())
            .map(|(t, a, b)| (t.to_string(), a.to_string(), b.to_string()))
            .collect(),
    }
}

#[test]
fn a_name_is_free_before_another_takes_it() {
    // The index `byx` goes from `a`, which SQLite builds again, to `b`
    // before it; and `x`, now `n`, gets the constraint name that `n_b` had.
    let before = schema(&[
        ("a", "", "@primary id: int, @index(\"byx\") x: int"),
        ("b", "", "@primary id: int, x: int"),
        ("x", "", "@primary id: int, @unique b_c: string"),
        ("n_b", "", "id: int, @unique c: string"),
    ]);
    let after = schema(&[
        ("b", "", "@primary id: int, @index(\"byx\") x: int"),
        ("a", "", "@primary id: int, x: float"),
        ("n", "", "@primary id: int, @unique b_c: string"),
        ("n_b", "", "id: int, c: string"),
    ]);
    insta::assert_snapshot!(migration(&before, &after, &renamed(&[("x", "n")], &[])), @r#"
-- Postgres
-- loses a.x: changes the type of `a.x` from `bigint` to `double precision`, which may change or refuse its values
drop index "byx";
alter table "n_b" drop constraint "n_b_c_key";
alter table "x" rename to "n";
alter table "n" rename constraint "x_pkey" to "n_pkey";
alter table "n" rename constraint "x_b_c_key" to "n_b_c_key";
alter table "a" alter column "x" type double precision using "x"::double precision;
create index "byx" on "b" ("x");
-- SQLite
-- loses a.x: changes the type of `a.x` from `integer` to `real`, which may change or refuse its values
drop index "byx";
alter table "x" rename to "n";
create index "byx" on "b" ("x");
-- SQLite builds `a` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_a" (
  "id" integer not null primary key,
  "x" real not null
);
insert into "__hex_new_a" ("id", "x") select "id", "x" from "a";
drop table "a";
alter table "__hex_new_a" rename to "a";
-- SQLite builds `n_b` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_n_b" (
  "id" integer not null,
  "c" text not null
);
insert into "__hex_new_n_b" ("id", "c") select "id", "c" from "n_b";
drop table "n_b";
alter table "__hex_new_n_b" rename to "n_b";
"#);
}

#[test]
fn names_that_trade_places() {
    // `a` and `b` trade names, and so do two columns of `c`; `one` is the
    // name `two` had, which is `three` now.
    let before = schema(&[
        ("a", "", "@primary id: int"),
        ("b", "", "@primary id: int, x: int"),
        ("c", "", "@unique p: int, q: int"),
        ("one", "", "@index(\"i1\") x: int"),
        ("two", "", "@index(\"i2\") y: int"),
    ]);
    let after = schema(&[
        ("a", "", "@primary id: int, x: int"),
        ("b", "", "@primary id: int"),
        ("c", "", "p: int, @unique q: int"),
        ("two", "", "@index(\"i2\") x: int"),
        ("three", "", "@index(\"i3\") y: int"),
    ]);
    let renames = renamed(
        &[("a", "b"), ("b", "a"), ("one", "two"), ("two", "three")],
        &[("c", "p", "q"), ("c", "q", "p")],
    );
    insta::assert_snapshot!(migration(&before, &after, &renames), @r#"
-- Postgres
alter table "c" rename constraint "c_p_key" to "c_q_key";
alter table "two" rename to "three";
alter table "one" rename to "two";
alter index "i2" rename to "i3";
alter index "i1" rename to "i2";
alter table "b" rename to "__hex_old_1";
alter table "a" rename to "b";
alter table "__hex_old_1" rename to "a";
alter table "a" rename constraint "b_pkey" to "__hex_old_2";
alter table "b" rename constraint "a_pkey" to "b_pkey";
alter table "a" rename constraint "__hex_old_2" to "a_pkey";
alter table "c" rename column "p" to "__hex_old_1";
alter table "c" rename column "q" to "p";
alter table "c" rename column "__hex_old_1" to "q";
-- SQLite
drop index "i1";
drop index "i2";
alter table "two" rename to "three";
alter table "one" rename to "two";
alter table "b" rename to "__hex_old_1";
alter table "a" rename to "b";
alter table "__hex_old_1" rename to "a";
alter table "c" rename column "p" to "__hex_old_1";
alter table "c" rename column "q" to "p";
alter table "c" rename column "__hex_old_1" to "q";
create index "i2" on "two" ("x");
create index "i3" on "three" ("y");
"#);
}

#[test]
fn a_name_sqlite_takes_for_another() {
    // `b` is dropped and `a` is `B` now, which SQLite takes for one name,
    // in a table it builds again: it has `b` until then.
    let before = schema(&[("t", "", "a: int, b: int, c: int")]);
    let after = schema(&[("t", "", "@column(\"B\") b: int, @unique c: int")]);
    insta::assert_snapshot!(migration(&before, &after, &renamed(&[], &[("t", "a", "B")])), @r#"
-- Postgres
-- loses t.b: drops the column `t.b` and its values
alter table "t" drop column "b";
alter table "t" rename column "a" to "B";
alter table "t" add constraint "t_c_key" unique ("c");
-- SQLite
-- loses t.b: drops the column `t.b` and its values
alter table "t" rename column "b" to "__hex_gone_0";
alter table "t" rename column "a" to "B";
-- SQLite builds `t` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_t" (
  "B" integer not null,
  "c" integer not null unique
);
insert into "__hex_new_t" ("B", "c") select "B", "c" from "t";
drop table "t";
alter table "__hex_new_t" rename to "t";
"#);
}

#[test]
fn a_key_changes_with_its_references() {
    // The key of `users` changes type with the column that references it,
    // and the key of `teams` moves to `code`, which a new column, a new
    // table and the table itself reference; `gone` referenced the old one.
    // Postgres drops the old references first and adds the new ones last.
    let before = schema(&[
        ("users", "", "@primary id: int"),
        ("teams", "", "@primary id: int, code: string"),
        (
            "posts",
            "",
            "@references(r_users) user: int, @references(r_teams) team: int",
        ),
        ("gone", "", "@references(r_teams) team: int"),
    ]);
    let after = schema(&[
        ("users", "", "@primary id: string"),
        (
            "teams",
            "",
            "id: int, @primary code: string, @references(r_teams) up?: string",
        ),
        (
            "posts",
            "",
            "@references(r_users) user: string, @references(r_teams) of?: string",
        ),
        ("made", "", "@references(r_teams) team: string"),
    ]);
    insta::assert_snapshot!(migration(&before, &after, &Renames::default()), @r#"
-- Postgres
-- a rename? tables gone ["gone"], new ["made"]
-- a rename? in posts, columns gone ["team"], new ["of"]
-- loses gone: drops the table `gone` and its rows
-- loses users.id: changes the type of `users.id` from `bigint` to `text collate "C"`, which may change or refuse its values
-- loses posts.team: drops the column `posts.team` and its values
-- loses posts.user: changes the type of `posts.user` from `bigint` to `text collate "C"`, which may change or refuse its values
-- no index: teams.up
-- no index: posts.user
-- no index: posts.of
-- no index: made.team
alter table "posts" drop constraint "posts_user_fkey";
alter table "posts" drop constraint "posts_team_fkey";
alter table "gone" drop constraint "gone_team_fkey";
alter table "teams" drop constraint "teams_pkey";
alter table "posts" drop column "team";
drop table "gone";
create table "made" (
  "team" text collate "C" not null
);
alter table "teams" add column "up" text collate "C";
alter table "posts" add column "of" text collate "C";
alter table "users" alter column "id" type text collate "C" using "id"::text;
alter table "posts" alter column "user" type text collate "C" using "user"::text;
alter table "teams" add primary key ("code");
alter table "posts" add constraint "posts_user_fkey" foreign key ("user") references "users" ("id");
alter table "made" add constraint "made_team_fkey" foreign key ("team") references "teams" ("code");
alter table "teams" add constraint "teams_up_fkey" foreign key ("up") references "teams" ("code");
alter table "posts" add constraint "posts_of_fkey" foreign key ("of") references "teams" ("code");
-- SQLite
-- a rename? tables gone ["gone"], new ["made"]
-- a rename? in posts, columns gone ["team"], new ["of"]
-- loses gone: drops the table `gone` and its rows
-- loses users.id: changes the type of `users.id` from `integer` to `text`, which may change or refuse its values
-- loses posts.team: drops the column `posts.team` and its values
-- loses posts.user: changes the type of `posts.user` from `integer` to `text`, which may change or refuse its values
-- no index: teams.up
-- no index: posts.user
-- no index: posts.of
-- no index: made.team
drop table "gone";
create table "made" (
  "team" text not null references "teams" ("code")
);
-- SQLite builds `users` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_users" (
  "id" text not null primary key
);
insert into "__hex_new_users" ("id") select "id" from "users";
drop table "users";
alter table "__hex_new_users" rename to "users";
-- SQLite builds `teams` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_teams" (
  "id" integer not null,
  "code" text not null primary key,
  "up" text references "teams" ("code")
);
insert into "__hex_new_teams" ("id", "code") select "id", "code" from "teams";
drop table "teams";
alter table "__hex_new_teams" rename to "teams";
-- SQLite builds `posts` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_posts" (
  "user" text not null references "users" ("id"),
  "of" text references "teams" ("code")
);
insert into "__hex_new_posts" ("user") select "user" from "posts";
drop table "posts";
alter table "__hex_new_posts" rename to "posts";
"#);
}

#[test]
fn a_type_changes_with_its_default() {
    // Postgres casts a default with its column, which it cannot always:
    // the old one goes first and the new one comes after. It has no cast
    // between some types, which it says also of an empty table: a `bool`
    // is an `int` through `int`, and the rest goes through text.
    let before = schema(&[(
        "t",
        "",
        "@default(\"a\") x: string, @defaultNow at: Date.t, on: bool, n: int, raw: bytes",
    )]);
    let after = schema(&[(
        "t",
        "",
        "@default(1) x: int, at: float, @default(0) on: int, n: bool, raw: string",
    )]);
    insta::assert_snapshot!(migration(&before, &after, &Renames::default()), @r#"
-- Postgres
-- loses t.x: changes the type of `t.x` from `text collate "C"` to `bigint`, which may change or refuse its values
-- loses t.at: changes the type of `t.at` from `timestamptz(3)` to `double precision`, which may change or refuse its values
-- loses t.on: changes the type of `t.on` from `boolean` to `bigint`, which may change or refuse its values
-- loses t.n: changes the type of `t.n` from `bigint` to `boolean`, which may change or refuse its values
-- loses t.raw: changes the type of `t.raw` from `bytea` to `text collate "C"`, which may change or refuse its values
alter table "t" alter column "x" drop default;
alter table "t" alter column "x" type bigint using "x"::bigint;
alter table "t" alter column "x" set default 1;
alter table "t" alter column "at" drop default;
alter table "t" alter column "at" type double precision using "at"::text::double precision;
alter table "t" alter column "on" type bigint using "on"::int::bigint;
alter table "t" alter column "on" set default 0;
alter table "t" alter column "n" type boolean using "n"::text::boolean;
alter table "t" alter column "raw" type text collate "C" using "raw"::text;
-- SQLite
-- loses t.x: changes the type of `t.x` from `text` to `integer`, which may change or refuse its values
-- loses t.at: changes the type of `t.at` from `text` to `real`, which may change or refuse its values
-- loses t.raw: changes the type of `t.raw` from `blob` to `text`, which may change or refuse its values
-- SQLite builds `t` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_t" (
  "x" integer not null default 1,
  "at" real not null,
  "on" integer not null default 0,
  "n" integer not null,
  "raw" text not null
);
insert into "__hex_new_t" ("x", "at", "on", "n", "raw") select "x", "at", "on", "n", "raw" from "t";
drop table "t";
alter table "__hex_new_t" rename to "t";
"#);
}

#[test]
fn a_date_that_is_a_key_changes_with_what_references_it() {
    // A key and what references it lose their microseconds one after the
    // other. In between Postgres found no key for the rows that had some, so
    // the migration to `timestamptz(3)` failed.
    let program = schema(&[
        ("ev", "", "@primary at: Date.t, name: string"),
        ("note", "", "@primary id: int, @references(r_ev) ev: Date.t"),
        ("other", "", "@primary id: int, at: Date.t"),
    ]);
    let mut old = snapshot(&program, &Postgres);
    for column in old.tables.iter_mut().flat_map(|t| &mut t.columns) {
        if column.ty == "timestamptz(3)" {
            column.ty = "timestamptz".to_string();
        }
    }
    let diff = migrate::diff(&old, &snapshot(&program, &Postgres), &Renames::default());
    insta::assert_snapshot!(migrate::write(&Postgres, &diff), @r#"
alter table "note" drop constraint "note_ev_fkey";
alter table "ev" alter column "at" type timestamptz(3) using date_trunc('milliseconds', "at")::timestamptz(3);
alter table "note" alter column "ev" type timestamptz(3) using date_trunc('milliseconds', "ev")::timestamptz(3);
alter table "other" alter column "at" type timestamptz(3) using date_trunc('milliseconds', "at")::timestamptz(3);
alter table "note" add constraint "note_ev_fkey" foreign key ("ev") references "ev" ("at");
"#);
}

#[test]
fn a_counter_goes_on_after_the_rows_that_are_there() {
    // `@autoIncrement` on a filled table: Postgres starts to count at 1.
    // The names are quoted in SQL and again in the text that names them.
    // SQLite numbers an `integer primary key` itself.
    let column = |auto: &str| {
        let name = "@column(\"I'd \\\"q\\\"\")";
        schema(&[("tB", "", &format!("@primary {auto} {name} id: int"))])
    };
    insta::assert_snapshot!(
        migration(&column(""), &column("@autoIncrement"), &Renames::default()), @r#"
-- Postgres
alter table "tB" alter column "I'd ""q""" add generated always as identity;
select setval(pg_get_serial_sequence('"tB"', 'I''d "q"'), max("I'd ""q""")) from "tB" having max("I'd ""q""") > 0;
-- SQLite
"#);
}

#[test]
fn the_rows_stay_when_no_column_does() {
    // SQLite cannot drop the last column, and a table built again has no
    // column to copy: each row is copied with what the new ones are filled
    // with. A required one without a default refuses them.
    let before = schema(&[
        ("a", "", "x: string"),
        ("b", "", "x: string"),
        ("c", "", "x: string"),
        ("d", "", "x: string"),
    ]);
    let after = schema(&[
        ("a", "", "y?: string"),
        ("b", "", "@default(7) y: int, @unique z?: string"),
        ("c", "", "@primary @autoIncrement id: int"),
        ("d", "", "y: string"),
    ]);
    insta::assert_snapshot!(migration(&before, &after, &Renames::default()), @r#"
-- Postgres
-- a rename? in a, columns gone ["x"], new ["y"]
-- a rename? in b, columns gone ["x"], new ["y", "z"]
-- a rename? in c, columns gone ["x"], new ["id"]
-- a rename? in d, columns gone ["x"], new ["y"]
-- loses a.x: drops the column `a.x` and its values
-- loses b.x: drops the column `b.x` and its values
-- loses c.x: drops the column `c.x` and its values
-- loses d.x: drops the column `d.x` and its values
-- warning: the new column `d.y` is required and has no default, so adding it fails if the table has rows; give it `@default(...)`, make it optional, or fill it in the migration
alter table "a" drop column "x";
alter table "b" drop column "x";
alter table "c" drop column "x";
alter table "d" drop column "x";
alter table "a" add column "y" text collate "C";
alter table "b" add column "y" bigint not null default 7;
alter table "b" add column "z" text collate "C" unique;
alter table "c" add column "id" bigint not null primary key generated always as identity;
alter table "d" add column "y" text collate "C" not null;
-- SQLite
-- a rename? in a, columns gone ["x"], new ["y"]
-- a rename? in b, columns gone ["x"], new ["y", "z"]
-- a rename? in c, columns gone ["x"], new ["id"]
-- a rename? in d, columns gone ["x"], new ["y"]
-- loses a.x: drops the column `a.x` and its values
-- loses b.x: drops the column `b.x` and its values
-- loses c.x: drops the column `c.x` and its values
-- loses d.x: drops the column `d.x` and its values
-- warning: the new column `d.y` is required and has no default, so adding it fails if the table has rows; give it `@default(...)`, make it optional, or fill it in the migration
-- SQLite builds `a` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_a" (
  "y" text
);
insert into "__hex_new_a" ("y") select null from "a";
drop table "a";
alter table "__hex_new_a" rename to "a";
-- SQLite builds `b` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_b" (
  "y" integer not null default 7,
  "z" text unique
);
insert into "__hex_new_b" ("y") select 7 from "b";
drop table "b";
alter table "__hex_new_b" rename to "b";
-- SQLite builds `c` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_c" (
  "id" integer not null primary key
);
insert into "__hex_new_c" ("id") select null from "c";
drop table "c";
alter table "__hex_new_c" rename to "c";
-- SQLite builds `d` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_d" (
  "y" text not null
);
insert into "__hex_new_d" ("y") select null from "d";
drop table "d";
alter table "__hex_new_d" rename to "d";
"#);
}

#[test]
fn a_key_is_made_from_no_null() {
    // SQLite gives a row whose `integer primary key` is NULL the next
    // number, which nothing said it had: the copy refuses it, as Postgres
    // does.
    let before = schema(&[("t", "", "n?: int, x: int")]);
    let after = schema(&[("t", "", "@primary n: int, x: int")]);
    insta::assert_snapshot!(migration(&before, &after, &Renames::default()), @r#"
-- Postgres
alter table "t" alter column "n" set not null;
alter table "t" add primary key ("n");
-- SQLite
-- SQLite builds `t` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_t" (
  "n" integer not null primary key,
  "x" integer not null
);
insert into "__hex_new_t" ("n", "x") select ifnull("n", 'NULL'), "x" from "t";
drop table "t";
alter table "__hex_new_t" rename to "t";
"#);
}

#[test]
fn a_primary_key_that_is_unique_too() {
    // Postgres makes one constraint of the two, `t_pkey`, so there is no
    // `t_id_key` to drop.
    let table = |id: &str, n: &str| schema(&[("t", "", &format!("{id} id: int, {n} n: int"))]);
    insta::assert_snapshot!(
        format!(
            "{}\n-- the key moves\n{}",
            migration(
                &table("@primary @unique", ""),
                &table("@primary", ""),
                &Renames::default()
            ),
            migration(
                &table("@primary @unique", ""),
                &table("@unique", "@primary"),
                &Renames::default()
            )
        ), @r#"
-- Postgres
-- SQLite
-- SQLite builds `t` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_t" (
  "id" integer not null primary key,
  "n" integer not null
);
insert into "__hex_new_t" ("id", "n") select "id", "n" from "t";
drop table "t";
alter table "__hex_new_t" rename to "t";

-- the key moves
-- Postgres
alter table "t" drop constraint "t_pkey";
alter table "t" add constraint "t_id_key" unique ("id");
alter table "t" add primary key ("n");
-- SQLite
-- SQLite builds `t` again to change it. A trigger, an index or a column of it
-- that only a migration file has is not kept: write it here again. A view of it
-- has to be dropped before this, and made again after it.
create table "__hex_new_t" (
  "id" integer not null unique,
  "n" integer not null primary key
);
insert into "__hex_new_t" ("id", "n") select "id", "n" from "t";
drop table "t";
alter table "__hex_new_t" rename to "t";
"#);
}

#[test]
fn a_type_sqlite_has_another_name_for() {
    // `snapshot.json` has the types of the database, and SQLite has one for
    // `int` and `bool` and one for text and dates. The old column tells
    // more by its default or its check: then a change to a type that cannot
    // read its values is a loss, as in Postgres, and one to a type that can
    // is not.
    let read = |text: &str| {
        let mut old = snapshot(text, &Sqlite);
        for t in &mut old.tables {
            for c in &mut t.columns {
                c.kind = None;
            }
        }
        old
    };
    let kind = "type kind = A | B\n";
    let before = format!(
        "{kind}{}",
        schema(&[(
            "t",
            "",
            "@default(7) n: int, @maxLength(9) s: string, k: kind, @default(\"\") u: string, \
             @default(true) on: bool, @defaultNow at: Date.t",
        )])
    );
    let after = format!(
        "{kind}{}",
        schema(&[(
            "t",
            "",
            "n: bool, s: Date.t, k: Date.t, u: kind, @default(2) on: int, at: string",
        )])
    );
    let old = read(&before);
    let diff = migrate::diff(&old, &snapshot(&after, &Sqlite), &Renames::default());
    let losses: Vec<String> = diff.losses().into_iter().map(|l| l.what).collect();
    insta::assert_snapshot!(losses.join("\n"), @r#"
changes the type of `t.n` from `int` to `bool`, which cannot read every value it has
changes the type of `t.s` from `string` to `Date.t`, which cannot read every value it has
changes the type of `t.k` from a variant to `Date.t`, which cannot read every value it has
"#);
    // The same schema has not changed, whatever its snapshot tells.
    for text in [&before, &after] {
        let new = snapshot(text, &Sqlite);
        assert!(migrate::diff(&read(text), &new, &Renames::default()).is_empty());
    }
}
