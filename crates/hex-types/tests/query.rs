//! The tables of `@deriving(Query.Table)` (T179) as the dialects write
//! them: the DDL for Postgres and SQLite, from a program that checks.

use hex_syntax::ast::ItemKind;
use hex_syntax::{parse, SourceFile};
use hex_types::query::dialect::{create_table, Dialect, Postgres, Sqlite};
use hex_types::{check, resolve};

/// The DDL of each table of `text`, in the order written, for `dialect`;
/// panics on an error in the program.
fn ddl(text: &str, dialect: &dyn Dialect) -> String {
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
    let mut out = format!("-- {}\n", dialect.name());
    for item in &parsed.module.items {
        let ItemKind::Type(type_item) = &item.kind else {
            continue;
        };
        for def in &type_item.defs {
            let id = res.bindings[&def.name.span];
            if let Some(table) = checked.tables.get(&id) {
                out.push_str(&create_table(dialect, table));
            }
        }
    }
    out
}

/// The tables of stdlib §6 and reference §8, and every attribute (T179,
/// and T239 for `events`).
const TABLES: &str = r#"type status = Active | Deleted

@deriving(Query.Table)
@name("users")
type user = {
  @primary @uuid id: string,
  @unique email: string,
  @maxLength(12) name?: string,
  status?: status,
}

@deriving(Query.Table)
@name("orders")
type order = {
  @primary @uuid id: string,
  @references(user) userId: string,
  total: int,
  createdAt: Date.t,
}

@deriving(Query.Table)
type orderLine = {
  @primary id: int,
  @references(order) @column("order") orderId: string,
  @default(1) quantity: int,
  @default(0.5) discount: float,
  @default(false) gift: bool,
  @default("none") @maxLength(20) note: string,
  @default(Active) state: status,
  @Query.Table.references(orderLine) parent?: int,
  receipt: option<bytes>,
  shippedAt?: Date.t,
}

@deriving(Query.Table)
@name("events")
type t = {
  @primary @autoIncrement id: int,
  @references(user) @onDelete(Cascade) userId: string,
  @references(order) @onDelete(SetNull) orderId?: string,
  @references(orderLine) @Query.Table.onDelete(Restrict) lineId: int,
  @defaultNow at: Date.t,
}
"#;

#[test]
fn postgres_ddl() {
    insta::assert_snapshot!(ddl(TABLES, &Postgres));
}

#[test]
fn sqlite_ddl() {
    insta::assert_snapshot!(ddl(TABLES, &Sqlite));
}

/// Indexes and unique keys over several columns (T241, D185): `@index` on
/// a field, named or not, `@index([...])` and `@unique([...])` on the type
/// with fields mapped to their columns, also with a name of their own and
/// in the full form.
const KEYS: &str = r#"@deriving(Query.Table)
@name("users")
type user = {
  @primary @uuid id: string,
}

@deriving(Query.Table)
@name("members")
@unique(["tenantId", "email"])
@index(["userId", "createdAt"])
@Query.Table.unique(["tenantId", "handle"], "members_handle")
@index(["createdAt", "tenantId"], "recent")
type member = {
  @references(user) @index userId: string,
  tenantId: int,
  email: string,
  @column("nick_name") handle: string,
  @Query.Table.index("members_by_seen") seenAt?: Date.t,
  createdAt: Date.t,
}
"#;

#[test]
fn index_ddl() {
    insta::assert_snapshot!(format!("{}{}", ddl(KEYS, &Postgres), ddl(KEYS, &Sqlite)));
}

/// The block of `markdown` that derives `Query.Table`.
fn table_block(markdown: &str) -> String {
    let mut block = None;
    for part in markdown.split("```rescript\n").skip(1) {
        let code = part.split("```").next().unwrap_or_default();
        if code.contains("@deriving(Query.Table)") {
            block = Some(code.to_string());
            break;
        }
    }
    block.expect("a block with `@deriving(Query.Table)`")
}

#[test]
fn the_reference_example_checks() {
    // Reference §8: the example of `@deriving(Query.Table)` checks as it
    // is written, and gives these tables.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/spec/reference.md");
    let block = table_block(&std::fs::read_to_string(path).unwrap());
    insta::assert_snapshot!(format!(
        "{}{}",
        ddl(&block, &Postgres),
        ddl(&block, &Sqlite)
    ));
}

// The queries of `Query` (T180): each chain of calls, as the dialects
// write it.

use hex_types::query::sql::{write, write_inner};
use hex_types::query::tree::Func;

/// The SQL of each chain of `Query.*` calls in `text`, in the order
/// written, for both dialects, with its parameters; panics on an error.
fn queries(text: &str) -> String {
    queries_with(text, false)
}

/// The holes of a text put together when the query runs (T181), shown: what
/// the query inside it decides as `{uuid|3|no|yes}`, and what a parameter
/// that may be NULL does as `[1|null|some]`.
fn shown_holes(text: &str) -> String {
    use hex_types::query::sql::{CHOICE, FIELD, HOLE, INNER, OR, PARAM_END, PARAM_START, PART};
    let text = text.strip_prefix(HOLE).unwrap_or(text);
    let paired = |text: &str, mark: char, open: &str, close: &str| {
        let mut out = String::new();
        for (i, part) in text.split(mark).enumerate() {
            if i > 0 {
                out.push_str(if i % 2 == 1 { open } else { close });
            }
            out.push_str(part);
        }
        out
    };
    let text = paired(&paired(text, HOLE, "{", "}"), CHOICE, "[", "]");
    text.replace(INNER, "<inner>")
        .replace(PARAM_START, "<")
        .replace(PARAM_END, ">")
        .replace([FIELD, OR], "|")
        .replace(PART, " # ")
}

/// [`queries`], with the query value each is built on and, when `inner`,
/// the text of each as a select inside another (T181).
fn queries_with(text: &str, inner: bool) -> String {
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
    let mut uses: Vec<_> = checked.notes.query_uses.iter().collect();
    uses.sort_by_key(|(span, _)| span.start);
    let mut out = String::new();
    for (span, used) in uses {
        let info = &checked.queries[used.query];
        let source = &text[span.start as usize..span.end as usize];
        // A field of a value is written after it: `row.email`.
        let params: Vec<String> = (used.params.iter())
            .map(|(p, path)| {
                let mut written = text[p.start as usize..p.end as usize].to_string();
                for name in path {
                    written = format!("{written}.{name}");
                }
                written
            })
            .collect();
        out.push_str(&format!("{source}\n"));
        if let Some(on) = used.source {
            let on = &text[on.start as usize..on.end as usize];
            out.push_str(&format!("  on:       {on}\n"));
        }
        if !params.is_empty() {
            out.push_str(&format!("  params:   {}\n", params.join(", ")));
        }
        for dialect in [&Postgres as &dyn Dialect, &Sqlite] {
            let rows = write(dialect, &info.compiled.rows).expect("written");
            let rows = shown_holes(&rows);
            out.push_str(&format!("  {:9} {rows}\n", format!("{}:", dialect.name())));
            // `Query.run` writes without giving the rows back (T182).
            let run = shown_holes(&write(dialect, &info.compiled.run).expect("written"));
            if run != rows {
                out.push_str(&format!("  {:9} {run}\n", "run:"));
            }
            if inner {
                let inside = write_inner(dialect, &info.compiled.rows).expect("written");
                out.push_str(&format!("  {:9} {}\n", "inside:", shown_holes(&inside)));
            }
        }
        out.push('\n');
    }
    out
}

/// The errors of `text`, rendered.
fn errors(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    (parsed.diagnostics.iter())
        .chain(&res.diagnostics)
        .chain(&checked.diagnostics)
        .map(|d| d.render(&file))
        .collect::<Vec<_>>()
        .join("\n")
}

const PEOPLE: &str = r#"type level = Low | Mid | High

@deriving(Query.Table)
@name("people")
type person = {
  @primary @uuid id: string,
  name: string,
  age: int,
  score: float,
  active: bool,
  nick?: string,
  level: level,
  bonus: option<int>,
}

type summary = {id: string, older: int, nick?: string}
"#;

#[test]
fn queries_per_dialect() {
    // T180 (D102, D140 point 5): each lambda becomes SQL; a value from
    // outside is a parameter; Hex's meaning is kept for `option` (`==`,
    // sorting and comparing `None` before any `Some`), variants (by the
    // order of their constructors) and strings (by bytes).
    let program = format!(
        "{PEOPLE}{}",
        r#"
let byAge = (min: int, name: string) =>
  people->Query.filter(p => p.age >= min && p.name != name && p.active)
let literals = people->Query.filter(p => p.score > 1.5 && p.level == Mid && !p.active && p.nick == Some("x"))
let options = (nick: option<string>, n: int) =>
  people->Query.filter(p => p.nick == nick || p.bonus == None || p.bonus != Some(n))
let ordered = (n: option<int>) =>
  people->Query.filter(p => p.bonus < n && p.level >= Mid && p.age < 3 * 4 + -p.age)
let strings = (part: string) =>
  people->Query.filter(p =>
    String.startsWith(p.name, "a%_\\b") || String.endsWith(p.name, part) ||
    String.includes(String.toLowerCase(p.name), part) || String.startsWith(p.id, "0"))
let checks = people->Query.filter(p => Option.isSome(p.nick) && Option.isNone(p.bonus))
let sorted = people->Query.sortBy(p => p.id, Query.Asc)->Query.sortBy(p => (p.level, p.nick, p.name), Query.Desc)
let page = (n: int) => people->Query.sortBy(p => p.age, Query.Asc)->Query.skip(n)->Query.take(10)
let skipped = people->Query.skip(-3)
let wrapped = (n: int) =>
  people->Query.sortBy(p => p.name, Query.Asc)->Query.take(n)->Query.filter(p => p.age > 1)->Query.sortBy(p => p.bonus, Query.Desc)->Query.take(2)
let mapped = people->Query.map(p => {id: p.id, older: p.age + 1})->Query.filter(s => s.older > 30)
let tuples = people->Query.map(p => (p.name, p.nick))->Query.sortBy(t => t, Query.Asc)
let counted = (min: int) => people->Query.filter(p => p.age > min)->Query.count
let limitedCount = people->Query.take(5)->Query.count
let anyone = (name: string) => people->Query.filter(p => p.name == name)->Query.exists
let whole = people->Query.map(p => p)
let records = (who: summary) => people->Query.filter(p => p.id == who.id && p.nick == who.nick)
"#
    );
    insta::assert_snapshot!(queries(&program));
}

#[test]
fn first_has_one_row() {
    // `Query.first` runs the same query with at most one row.
    let program = format!(
        "{PEOPLE}{}",
        "let q = people->Query.sortBy(p => p.age, Query.Desc)->Query.take(5)\n"
    );
    let file = SourceFile::new("test.hex", &program);
    let parsed = parse(&file);
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    let used = checked.notes.query_uses.values().next().expect("one query");
    let first = &checked.queries[used.query].compiled.first;
    insta::assert_snapshot!(format!(
        "{}\n{}",
        write(&Postgres, first).unwrap(),
        write(&Sqlite, first).unwrap()
    ));
}

#[test]
fn query_errors() {
    // What cannot be translated is an error at its expression, which says
    // to call it after the query has run.
    let program = format!(
        "{PEOPLE}{}",
        r#"
let format = (p: person) => p.name
let pick = (p: person) => p.age > 3
let a = people->Query.filter(p => format(p) == "x")
let b = people->Query.filter(p => if p.active { true } else { false })
let c = people->Query.filter(p => String.trim(p.name) == "x")
let d = people->Query.filter(p => p.score % 2.0 > 1.0)
let e = people->Query.filter(pick)
let f = (dir: Query.direction) => people->Query.sortBy(p => p.age, dir)
let g = (q: Query.query<person>) => people->Query.filter(p => p.age > 1)->Query.map(p => q)
let h = people->Query.count->Query.take(1)
let i = (p: person) => people->Query.filter(x => x.id == p.id)->Query.map(x => p)
let j = Query.filter
let k = people->Query.map(p => [p.age])
type row = {id: int, name?: option<string>, other: option<string>}
let l = people->Query.map(p => Some(p.nick))
let m: Query.query<row> = people->Query.map(p => {id: 1, name: p.nick, other: p.nick})
opaque type hidden = option<string>
type more = {id: int, name?: hidden}
let n: Query.query<more> = people->Query.map(p => {id: 1, name: p.nick})
"#
    );
    insta::assert_snapshot!(errors(&program));
}

/// A dialect without the functions of strings, to show an error that only
/// one dialect has, naming it.
struct Plain;

impl Dialect for Plain {
    fn name(&self) -> &'static str {
        "Plain"
    }

    fn column_type(&self, column: &hex_types::query::Column) -> String {
        Postgres.column_type(column)
    }

    fn generated(&self, _column: &hex_types::query::Column) -> Option<String> {
        None
    }

    fn identity(&self) -> Option<String> {
        None
    }

    fn param(&self, n: &str, base: &hex_types::query::tree::Base) -> String {
        Postgres.param(n, base)
    }

    fn func(&self, func: Func, args: &[String], literals: &[Option<&str>]) -> Option<String> {
        match func {
            Func::Lower => Postgres.func(func, args, literals),
            _ => None,
        }
    }
}

#[test]
fn an_error_of_one_dialect_names_it() {
    // A query a dialect cannot write is an error when the program runs
    // queries on that dialect, at the expression, naming it; the others
    // write it.
    let program = format!(
        "{PEOPLE}{}",
        "let q = (part: string) =>\n  people->Query.filter(p => String.toLowerCase(p.name) == part || String.includes(p.name, part))\n"
    );
    let file = SourceFile::new("test.hex", &program);
    let parsed = parse(&file);
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    let used = checked.notes.query_uses.values().next().expect("one query");
    let info = &checked.queries[used.query];
    assert!(write(&Postgres, &info.compiled.rows).is_ok());
    assert!(write(&Sqlite, &info.compiled.rows).is_ok());
    let wrong = write(&Plain, &info.compiled.rows).unwrap_err();
    let span = info.places[wrong.at.0 as usize];
    insta::assert_snapshot!(wrong.diagnostic(span).render(&file));
}

/// The tables of T182's writes: every way a column is filled in, and a
/// date.
const WRITES: &str = r#"type status = Active | Deleted

@deriving(Query.Table)
@name("users")
type user = {
  @primary @uuid id: string,
  @unique email: string,
  @maxLength(12) name?: string,
  @default(Active) status: status,
  @defaultNow joined: Date.t,
}

@deriving(Query.Table)
@name("posts")
type post = {
  @primary @autoIncrement id: int,
  @references(user) @onDelete(Cascade) author: string,
  title: string,
  @default(0) likes: int,
  seenAt?: Date.t,
}
"#;

#[test]
fn writes_per_dialect() {
    // T182 (D102, D181): `insert` takes a row of the insert type, each
    // field a parameter; a field the database fills in is `coalesce`d with
    // its default, and one it always numbers is not written at all.
    // `update` sets what its lambda changes (with `...`), `delete` the
    // rows its filters choose; each gives the rows back (`returning`),
    // with a `Date.t` read as milliseconds in Postgres, except for
    // `Query.run` (`run:`). A `Date.t` from outside is a parameter.
    let program = format!(
        "{WRITES}{}",
        r#"
let add = (row: userInsert) => Query.insert(users, row)
let literal = users->Query.insert({email: "ana@example.com", name: "Ana"})
let post = (author: string) => Query.insert(posts, {author, title: "Hi"})
let rename = (id: string, name: string) =>
  users->Query.filter(u => u.id == id)->Query.update(u => {...u, name, status: Deleted})
let like = posts->Query.filter(p => p.likes < 10)->Query.update(p => {...p, likes: p.likes + 1, seenAt: ?None})
let move = (from: string, target: string, at: Date.t) =>
  posts->Query.filter(p => p.author == from)->Query.update(p => {...p, author: target, seenAt: at})
let replace = (fresh: user) => users->Query.filter(u => u.id == fresh.id)->Query.update(_ => fresh)
let spread = (fresh: post) => posts->Query.update(p => {...fresh, id: p.id})
let purge = (since: Date.t) => users->Query.filter(u => u.joined < since)->Query.delete
let all = posts->Query.delete
let recent = (since: Date.t) => users->Query.filter(u => u.joined >= since)->Query.sortBy(u => u.joined, Query.Desc)
let dates = posts->Query.map(p => (p.seenAt, p.title))
"#
    );
    insta::assert_snapshot!(queries(&program));
}

#[test]
fn write_errors() {
    // T182: what `insert`, `update` and `delete` cannot write is an error
    // at the expression; a row of another type is a type error.
    let program = format!(
        "{WRITES}{}",
        r#"
let a = (p: post) => Query.insert(posts, p)
let b = (row: postInsert) => posts->Query.filter(p => p.likes > 1)->Query.insert(row)
let c = posts->Query.take(3)->Query.map(p => p)->Query.delete
let d = (q: Query.query<post>) => q->Query.take(3)->Query.update(p => {...p, likes: 0})
let e = posts->Query.map(p => {...p, likes: 0})->Query.delete
let f = posts->Query.update(p => p)
let g = posts->Query.update(p => {...p, id: p.id + 1})
let h = posts->Query.delete->Query.count
let i = posts->Query.update(p => {...p, title: String.trim(p.title)})
let j = (row: postInsert) => Query.insert(posts, row)->Query.filter(p => p.likes > 1)
let k = (fresh: post) => posts->Query.update(_ => fresh)
"#
    );
    insta::assert_snapshot!(errors(&program));
}

#[test]
fn limited_writes_per_dialect() {
    // T240 (D182 (b)): `update` and `delete` after `take` or `skip` write
    // the rows whose primary key is in the select of the chain, sorted as
    // Hex sorts (`None` first, strings by bytes), with its parameters; a
    // filter after `take` keeps it inside, and a sort alone chooses no
    // rows, so it is left out. `run:` gives no rows back.
    let program = format!(
        "{WRITES}{}",
        r#"
let oldest = users->Query.sortBy(u => u.joined, Query.Asc)->Query.take(100)->Query.delete
let page = (n: int, by: string) =>
  posts->Query.filter(p => p.author == by)->Query.sortBy(p => p.title, Query.Desc)->Query.skip(n)->Query.delete
let firstUnseen = (title: string) =>
  posts->Query.sortBy(p => p.seenAt, Query.Asc)->Query.take(1)->Query.update(p => {...p, title})
let both = (n: int) =>
  users->Query.sortBy(u => u.name, Query.Asc)->Query.skip(2)->Query.take(n)->Query.update(u => {...u, status: Deleted})
let inside = posts->Query.take(10)->Query.filter(p => p.likes > 3)->Query.delete
let sorted = posts->Query.filter(p => p.likes == 0)->Query.sortBy(p => p.title, Query.Asc)->Query.delete
"#
    );
    insta::assert_snapshot!(queries(&program));
}

#[test]
fn limited_write_errors() {
    // T240: rows written after `take` or `skip` are found by a key, so a
    // table without one is an error there (not with filters alone), also
    // with an optional `@unique` field alone (T241); `map` and a query
    // value before a write stay errors (D183).
    let program = format!(
        "{WRITES}{}",
        r#"
@deriving(Query.Table)
@name("logs")
type log = {line: string, at: Date.t}

@deriving(Query.Table)
@name("tags")
type tag = {@unique label?: string, n: int}

let f = tags->Query.take(1)->Query.delete
let a = logs->Query.sortBy(l => l.at, Query.Asc)->Query.take(10)->Query.delete
let b = logs->Query.skip(1)->Query.update(l => {...l, line: "x"})
let c = (q: Query.query<user>) => q->Query.filter(u => u.name == None)->Query.take(1)->Query.delete
let d = posts->Query.map(p => {...p, likes: 0})->Query.take(1)->Query.delete
let e = logs->Query.filter(l => l.line == "x")->Query.sortBy(l => l.at, Query.Asc)->Query.delete
"#
    );
    insta::assert_snapshot!(errors(&program));
}

/// Tables without a primary key, whose rows are written by another key
/// after `take` or `skip` (D184 (b), T241).
const KEYED: &str = r#"@deriving(Query.Table)
@name("handles")
type handle = {
  @unique nick?: string,
  @unique @column("login") name: string,
  @unique code: string,
  rank: int,
}

@deriving(Query.Table)
@name("seats")
@unique(["hall", "row", "number"])
@unique(["guest", "row"])
type seat = {
  @unique note?: string,
  hall: string,
  row: int,
  number: int,
  guest: string,
}
"#;

#[test]
fn writes_by_other_keys_per_dialect() {
    // T241 (D184 (b)): without `@primary`, the first required `@unique`
    // field (not an optional one before it), then the first
    // `@unique([...])` of the type, as a row value, `("a", "b") in
    // (select "a", "b" ...)`.
    let program = format!(
        "{KEYED}{}",
        r#"
let lowest = handles->Query.sortBy(h => h.rank, Query.Asc)->Query.take(2)->Query.delete
let renamed = (n: int) => handles->Query.filter(h => h.nick == None)->Query.skip(n)->Query.update(h => {...h, rank: 0})
let back = seats->Query.sortBy(s => s.row, Query.Desc)->Query.take(10)->Query.delete
let moved = (guest: string) =>
  seats->Query.filter(s => s.hall == "A")->Query.sortBy(s => s.number, Query.Asc)->Query.take(1)->Query.update(s => {...s, guest})
"#
    );
    insta::assert_snapshot!(queries(&program));
}

#[test]
fn a_reference_to_a_key_that_is_one_has_its_type() {
    // D485: `profile_id` was `text` and referred to a `uuid`, which Postgres
    // refuses. The type is that of the last key on the way, in whatever
    // order the tables stand, and the queries compare it as one.
    let program = r#"
@deriving(Query.Table)
@name("links")
type link = {@primary id: int, @references(profile) profileId: string, @references(badge) badgeId?: string}
@deriving(Query.Table)
@name("badges")
type badge = {@primary @references(profile) owner: string}
@deriving(Query.Table)
@name("profiles")
type profile = {@primary @column("user_ref") @references(user) userId: string}
@deriving(Query.Table)
@name("users")
type user = {@primary @uuid id: string, @references(user) boss?: string}
"#;
    let of = "let of = (id: string) => links->Query.filter(l => l.profileId == id || l.badgeId == Some(id))";
    insta::assert_snapshot!(format!(
        "{}\n{}",
        ddl(program, &Postgres),
        queries(&format!("{program}{of}"))
    ));
}

#[test]
fn limited_writes_without_a_sort_per_dialect() {
    // D485: a write after `take` or `skip` without a sort takes the rows as
    // the database finds them, as an `update` by filters alone does. Sorted
    // by the key, as they were since D482, Postgres with old statistics went
    // through the whole table in the order of the key.
    let program = r#"
@deriving(Query.Table)
@name("jobs")
@index(["status", "runAt"])
type job = {
  @primary @autoIncrement id: int,
  @unique token: string,
  @index failed: bool,
  @index owner?: string,
  status: string,
  runAt: Date.t,
  tries: int,
}

let claimed = (now: Date.t) =>
  jobs->Query.filter(j => j.status == "new" && j.runAt <= now)->Query.take(5)->Query.update(j => {...j, tries: 1})
let either = jobs->Query.filter(j => j.status == "new" || "old" == j.status)->Query.take(1)->Query.update(j => {...j, tries: 1})
let free = jobs->Query.filter(j => j.owner == None)->Query.take(1)->Query.update(j => {...j, tries: 1})
let owned = (by: string) => jobs->Query.filter(j => j.owner == Some(by))->Query.take(1)->Query.update(j => {...j, tries: 1})
let fine = jobs->Query.filter(j => !j.failed)->Query.take(1)->Query.update(j => {...j, tries: 1})
let byToken = (after: string) => jobs->Query.filter(j => j.token > after)->Query.skip(5)->Query.delete

let notDone = jobs->Query.filter(j => j.status != "done")->Query.take(5)->Query.update(j => {...j, tries: 1})
let orTries = jobs->Query.filter(j => j.status == "new" || j.tries > 3)->Query.take(5)->Query.update(j => {...j, tries: 1})
let ofTwo = jobs->Query.filter(j => j.status == j.token)->Query.take(5)->Query.update(j => {...j, tries: 1})
let second = (now: Date.t) => jobs->Query.filter(j => j.runAt <= now)->Query.take(5)->Query.update(j => {...j, tries: 1})
let retried = jobs->Query.filter(j => j.tries > 3)->Query.take(5)->Query.update(j => {...j, tries: 0})
let after = (id: int) => jobs->Query.filter(j => j.id > id)->Query.take(5)->Query.delete
let all = jobs->Query.filter(j => j.status == "new")->Query.update(j => {...j, tries: 0})
"#;
    insta::assert_snapshot!(queries(program));
}

/// The tables of T181's joins: a required reference, an optional one, a
/// reference to the same table, and a unique column.
const SHOP: &str = r#"type status = Active | Deleted

@deriving(Query.Table)
@name("users")
type user = {
  @primary @uuid id: string,
  @unique email: string,
  @maxLength(12) name?: string,
  status?: status,
  @references(user) managerId?: string,
}

@deriving(Query.Table)
@name("coupons")
type coupon = {
  @primary @autoIncrement id: int,
  @unique code: string,
  nick?: string,
  percent: int,
}

@deriving(Query.Table)
@name("orders")
type order = {
  @primary @uuid id: string,
  @references(user) userId: string,
  @references(coupon) couponId?: int,
  total: int,
  createdAt: Date.t,
}

type orderRow = {id: string, total: int, user: option<user>}
type managed = {u: user, manager: option<user>}
type paid = {user: option<user>, coupon: option<coupon>}
"#;

#[test]
fn joins_per_dialect() {
    // T181 (D102): `Query.find` in the lambda of `map` joins its table by
    // a key: `inner join` when a required column references that key, so
    // the row is always there, and `left join` otherwise. The row it
    // finds is read as `None` when its first column is NULL. With a
    // join, every column is written with the name of its table.
    let program = format!(
        "{SHOP}{}",
        r#"
let recentOrders = (~userId: string) =>
  orders
  ->Query.filter(o => o.userId == userId)
  ->Query.sortBy(o => o.createdAt, Query.Desc)
  ->Query.take(20)
  ->Query.map(o => {
    id: o.id,
    total: o.total,
    user: users->Query.find(u => u.id == o.userId),
  })
let withCoupons = orders->Query.map(o => (o.id, coupons->Query.find(c => Some(c.id) == o.couponId)))
let managers = users->Query.map(u => {u, manager: users->Query.find(m => Some(m.id) == u.managerId)})
let both = orders->Query.filter(o => o.total > 1)->Query.map(o => {user: users->Query.find(u => o.userId == u.id), coupon: coupons->Query.find(c => Some(c.id) == o.couponId)})
let byCode = (code: string) => orders->Query.map(o => (o.total, coupons->Query.find(c => c.code == code)))
let afterTake = orders->Query.sortBy(o => o.total, Query.Asc)->Query.take(5)->Query.map(o => {id: o.id, total: o.total, user: users->Query.find(u => u.id == o.userId)})->Query.filter(r => r.total > 3)
let whole = orders->Query.map(o => users->Query.find(u => u.id == o.userId))
let counted = orders->Query.map(o => (o.total, users->Query.find(u => u.id == o.userId)))->Query.count
"#
    );
    insta::assert_snapshot!(queries(&program));
}

#[test]
fn the_stdlib_example_checks() {
    // Stdlib §6: the example of tables and queries checks as written, and
    // its join is an `inner join`, as `userId` is required.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/spec/stdlib.md");
    let markdown = std::fs::read_to_string(path).unwrap();
    let block = table_block(&markdown);
    insta::assert_snapshot!(queries(&block));
}

#[test]
fn queries_built_on_values() {
    // T181 (D102): a chain may start from a query the program built: that
    // query is a select inside, whose text (`inside:`) is put in at
    // `<inner>` when it runs, its columns named by the paths of its row
    // and numbered in its order (`#order`), and its parameters numbered
    // after those around it (`<1>`).
    let program = format!(
        "{SHOP}{}",
        r#"
let search = (name: option<string>, min: int, newest: bool, page: int) => {
  let mut q = orders->Query.filter(o => o.total >= min)
  if newest {
    q = q->Query.sortBy(o => o.createdAt, Query.Desc)
  }
  switch name {
  | Some(n) => q = q->Query.filter(o => o.userId == n)
  | None => ()
  }
  q->Query.skip(page * 10)->Query.take(10)
}
let mapped = (q: Query.query<order>) =>
  q->Query.map(o => {id: o.id, total: o.total, user: users->Query.find(u => u.id == o.userId)})
let onMapped = (q: Query.query<orderRow>) => q->Query.filter(r => r.total > 2)->Query.count
let found = (q: Query.query<(int, option<coupon>)>) => q->Query.exists
let plain = users->Query.filter(u => u.email == "\u{1}\u{2}")
let either = (all: bool) =>
  (if all { users } else { users->Query.filter(u => u.name == None) })->Query.take(3)
"#
    );
    insta::assert_snapshot!(queries_with(&program, true));
}

#[test]
fn join_errors() {
    // T181: `Query.find` only in the lambda of `map`, by `==` on a key
    // that is not optional; the row it gives is whole, not its fields;
    // and rows are written only from a table.
    let program = format!(
        "{SHOP}{}",
        r#"
let a = users->Query.find(u => u.email == "a")
let b = orders->Query.filter(o => users->Query.find(u => u.id == o.userId) != None)
let c = orders->Query.map(o => users->Query.find(u => u.name == Some("a")))
let d = orders->Query.map(o => users->Query.find(u => u.id == o.userId && u.status == None))
let e = orders->Query.map(o => coupons->Query.find(c => c.nick == Some("x")))
let f = orders->Query.map(o => users->Query.filter(u => u.id == o.userId)->Query.find(u => u.id == o.userId))
let g = orders->Query.map(o => {id: o.id, total: o.total, user: users->Query.find(u => u.id == o.userId)})->Query.filter(r => r.user != None)
let h = orders->Query.map(o => {id: o.id, total: o.total, user: users->Query.find(u => u.id == o.userId)})->Query.sortBy(r => r.user, Query.Asc)
let i = orders->Query.map(o => users->Query.filter(u => u.id == o.userId))
let j = (q: Query.query<order>) => q->Query.delete
let k = orders->Query.map(o => users->Query.find(u => u.id == u.id))
"#
    );
    insta::assert_snapshot!(errors(&program));
}

#[test]
fn a_query_with_an_argument_left_out() {
    // The row was not checked, and the compiler stopped later, saying that
    // `Query.insert` "cannot be compiled yet".
    let program = format!(
        "{WRITES}{}",
        r#"
let a = Query.insert(posts, _)
let b = 5->Query.insert(posts, _)
let c = Query.insert(posts, ...)
let d = posts->Query.filter(_, p => p.likes > 1)->Query.count
"#
    );
    insta::assert_snapshot!(errors(&program));
}

#[test]
fn nothing_leaves_the_lambda_of_a_query() {
    // The lambda never runs: what it would return was returned from the
    // function around the query, whatever its type.
    let program = format!(
        "{PEOPLE}{}",
        r#"
let a = (found: option<int>): string => {
  let q = people->Query.map(p => (p.id, switch found { | Some(n) => n | None => return ("x", 2) }))
  let r = people->Query.filter(p => p.age > (if found == None { return true } else { 1 }))
  "end"
}
let b = (n: result<int, string>): result<Query.query<person>, string> =>
  Ok(people->Query.filter(p => p.age > (try n)))
let c = (xs: array<int>) =>
  people->Query.filter(p => p.age > xs->Array.reduce(0, (a, x) => {
    if x > 1 { return a }
    a + x
  }))
"#
    );
    insta::assert_snapshot!(errors(&program));
}

#[test]
fn no_name_or_number_stands_for_another_column() {
    // Each of these gave other rows, or an error of the database: a name in
    // `order by` is a column the select gives before one of the table (in
    // Postgres also one the database names, as `floor`), a number there is
    // the place of a column, and SQLite does not tell `aB` from `ab`.
    let long = "a".repeat(70);
    let program = format!(
        r#"
type status = Draft | Live
@deriving(Query.Table)
@name("rooms")
type room = {{@primary id: int, floor: int, title: string, made: Date.t, owner: int}}
@deriving(Query.Table)
@name("j1")
type job = {{@primary id: int, @references(room) owner: int}}
type line = {{id: int, floor: int}}
type tupled = {{id: int, order: (int, int)}}
type cased = {{aB: int, ab: int}}
type long = {{{long}b: int, {long}c: int}}
type marked = {{kind: int, id: int, status: status}}

let renamed = rooms->Query.sortBy(r => r.floor, Query.Asc)->Query.take(2)
  ->Query.map((r): line => {{id: r.id, floor: r.owner}})->Query.filter(l => l.id > 0)
let named = rooms->Query.sortBy(r => r.floor, Query.Asc)->Query.map(r => r.made)
let tuples = rooms->Query.sortBy(r => r.floor, Query.Asc)->Query.map((r): tupled => {{id: r.id, order: (r.id, r.owner)}})
  ->Query.take(3)->Query.filter(l => l.id > 0)
let literals = rooms->Query.map((r): marked => {{kind: 2, id: r.id, status: Live}})
  ->Query.sortBy(m => (m.kind, m.status, -1, "a", 1.5, m.id), Query.Desc)
let none = rooms->Query.sortBy(_ => 1, Query.Asc)
let cases = rooms->Query.map((r): cased => {{aB: r.id, ab: r.owner}})->Query.take(2)->Query.filter(c => c.ab > c.aB)
let longs = rooms->Query.map((r): long => {{{long}b: r.id, {long}c: r.owner}})->Query.take(2)
  ->Query.filter(c => c.{long}c > 1)
let joined = j1->Query.map(j => (j.id, rooms->Query.find(r => r.id == j.owner)))
"#
    );
    insta::assert_snapshot!(queries_with(&program, true));
}

#[test]
fn what_a_query_writes_itself_has_a_type() {
    // Alone, `0.5` is a `numeric` in Postgres and `3` an `integer`: a row
    // did not read them, and what a query around it worked out was not
    // what Hex works out. A string that is no column compared in the order
    // of the database's language.
    insta::assert_snapshot!(queries_with(
        r#"
@deriving(Query.Table)
@name("rows")
type row = {@primary @uuid id: string, f: float, n: int, s: string}
type made = {n: int, rate: float, big: int, less: float, name: string, given: string, gone: option<int>}

let given = "x"
let read = rows->Query.map(r => (r.f, 0.5, -0.5, 3, -9223372036854775807, "a", true))
let mapped = rows
  ->Query.map((r): made => {n: r.n, rate: 0.1, big: 3000000, less: -1.5, name: "B", given, gone: None})
  ->Query.filter(m => m.rate * 3.0 > 0.3 && m.big * 3000000 > 5 && m.name < "a" && m.given < "a")
let both = rows->Query.filter(r => 0.1 + 0.2 != 0.3 && r.f * 2.0 > 1.0 && "B" < given && r.s < "a")
let ids = rows->Query.filter(r => r.id->String.toLowerCase < "a")
"#,
        true
    ), @r##"
rows->Query.map(r => (r.f, 0.5, -0.5, 3, -9223372036854775807, "a", true))
  Postgres: select "f", 0.5::double precision, (-0.5)::double precision, 3::bigint, (-9223372036854775807)::bigint, 'a', true from "rows"
  inside:   select "f" as "0", 0.5::double precision as "1", (-0.5)::double precision as "2", 3::bigint as "3", (-9223372036854775807)::bigint as "4", 'a'::text collate "C" as "5", true as "6" from "rows" #  # ,
  SQLite:   select "f", 0.5, -0.5, 3, -9223372036854775807, 'a', 1 from "rows"
  inside:   select "f" as "0", 0.5 as "1", -0.5 as "2", 3 as "3", -9223372036854775807 as "4", 'a' as "5", 1 as "6" from "rows" #  # ,

rows
  ->Query.map((r): made => {n: r.n, rate: 0.1, big: 3000000, less: -1.5, name: "B", given, gone: None})
  ->Query.filter(m => m.rate * 3.0 > 0.3 && m.big * 3000000 > 5 && m.name < "a" && m.given < "a")
  params:   given
  Postgres: select "n", 0.1::double precision, 3000000::bigint, (-1.5)::double precision, 'B', $1::text, null from "rows" where ((((0.1::double precision * 3.0) > 0.3) and ((3000000::bigint * 3000000) > 5)) and ('B' collate "C" < 'a')) and ($1::text collate "C" < 'a')
  inside:   select "n", 0.1::double precision as "rate", 3000000::bigint as "big", (-1.5)::double precision as "less", 'B'::text collate "C" as "name", $<1>::text collate "C" as "given", null::bigint as "gone" from "rows" where ((((0.1::double precision * 3.0) > 0.3) and ((3000000::bigint * 3000000) > 5)) and ('B' collate "C" < 'a')) and ($<1>::text collate "C" < 'a') #  # ,
  SQLite:   select "n", 0.1, 3000000, -1.5, 'B', ?1, null from "rows" where ((((0.1 * 3.0) > 0.3) and ((3000000 * 3000000) > 5)) and ('B' < 'a')) and (?1 < 'a')
  inside:   select "n", 0.1 as "rate", 3000000 as "big", -1.5 as "less", 'B' as "name", ?<1> as "given", null as "gone" from "rows" where ((((0.1 * 3.0) > 0.3) and ((3000000 * 3000000) > 5)) and ('B' < 'a')) and (?<1> < 'a') #  # ,

rows->Query.filter(r => 0.1 + 0.2 != 0.3 && r.f * 2.0 > 1.0 && "B" < given && r.s < "a")
  params:   0.1 + 0.2 != 0.3, "B" < given
  Postgres: select "id", "f", "n", "s" from "rows" where (($1::boolean and (("f" * 2.0) > 1.0)) and $2::boolean) and ("s" < 'a')
  inside:   select "id"::text collate "C" as "id", "f", "n", "s", "id" as "#uuid.0" from "rows" where (($<1>::boolean and (("f" * 2.0) > 1.0)) and $<2>::boolean) and ("s" < 'a') #  # ,0,
  SQLite:   select "id", "f", "n", "s" from "rows" where ((?1 and (("f" * 2.0) > 1.0)) and ?2) and ("s" < 'a')
  inside:   select "id", "f", "n", "s" from "rows" where ((?<1> and (("f" * 2.0) > 1.0)) and ?<2>) and ("s" < 'a') #  # ,

rows->Query.filter(r => r.id->String.toLowerCase < "a")
  Postgres: select "id", "f", "n", "s" from "rows" where lower("id"::text collate "C") collate "C" < 'a'
  inside:   select "id"::text collate "C" as "id", "f", "n", "s", "id" as "#uuid.0" from "rows" where lower("id"::text collate "C") collate "C" < 'a' #  # ,0,
  SQLite:   select "id", "f", "n", "s" from "rows" where lower("id") < 'a'
  inside:   select "id", "f", "n", "s" from "rows" where lower("id") < 'a' #  # ,
"##);
}

#[test]
fn a_uuid_compares_as_its_text() {
    // A string that is no UUID was an error of Postgres, and one in capitals
    // was equal. A key is still compared as a UUID, which its index has. What
    // the query writes itself as the date it leaves out has a type, and a
    // `bool` to sort by is no number, which SQLite takes for a column (D448).
    insta::assert_snapshot!(queries_with(
        r#"
@deriving(Query.Table)
@name("rows")
type row = {@primary @uuid id: string, @uuid boss?: string, s: string, at?: Date.t}
type made = {id: string, ended?: Date.t, stage: option<int>}

let text = "x"
let some = Some("x")
let known = rows->Query.filter(r => r.boss == some)
let kept = rows->Query.map(r => r.boss == some)
let a = rows->Query.filter(r => r.id == text && (r.s == "a" || r.id == text))
let b = rows->Query.filter(r => !(r.id == text) && r.id != text && r.id < text)
let c = rows->Query.filter(r => r.boss == some || r.boss != some || r.id == r.s)
let d = rows->Query.filter(r => r.id == "abc" || r.id == "0ab00000-0000-4000-8000-000000000001")
let e = rows->Query.map(r => (r.s, rows->Query.find(o => o.id == r.s)))
let f = rows->Query.map((r): made => {id: r.id, ended: ?None, stage: Some(1)})->Query.sortBy(m => m.stage != None, Query.Asc)
"#,
        true
    ), @r##"
rows->Query.filter(r => r.boss == some)
  params:   some
  Postgres: select "id", "boss", "s", floor(extract(epoch from "at") * 1000)::bigint from "rows" where [1|("boss" is null) and ($1::text is null)|"boss" = case when $1::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $1::text::uuid end]
  inside:   select "id"::text collate "C" as "id", "boss"::text collate "C" as "boss", "s", "at", "id" as "#uuid.0", "boss" as "#uuid.1" from "rows" where [1|("boss" is null) and ($<1>::text is null)|"boss" = case when $<1>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $<1>::text::uuid end] #  # ,0,1,
  SQLite:   select "id", "boss", "s", "at" from "rows" where "boss" is ?1
  inside:   select "id", "boss", "s", "at" from "rows" where "boss" is ?<1> #  # ,

rows->Query.map(r => r.boss == some)
  params:   some
  Postgres: select "boss" is not distinct from case when $1::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $1::text::uuid end and ($1::text is null or $1::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$') from "rows"
  inside:   select "boss" is not distinct from case when $<1>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $<1>::text::uuid end and ($<1>::text is null or $<1>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$') as "value" from "rows" #  # ,
  SQLite:   select "boss" is ?1 from "rows"
  inside:   select "boss" is ?<1> as "value" from "rows" #  # ,

rows->Query.filter(r => r.id == text && (r.s == "a" || r.id == text))
  params:   text, text
  Postgres: select "id", "boss", "s", floor(extract(epoch from "at") * 1000)::bigint from "rows" where ("id" = case when $1::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $1::text::uuid end) and (("s" = 'a') or ("id" = case when $2::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $2::text::uuid end))
  inside:   select "id"::text collate "C" as "id", "boss"::text collate "C" as "boss", "s", "at", "id" as "#uuid.0", "boss" as "#uuid.1" from "rows" where ("id" = case when $<1>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $<1>::text::uuid end) and (("s" = 'a') or ("id" = case when $<2>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $<2>::text::uuid end)) #  # ,0,1,
  SQLite:   select "id", "boss", "s", "at" from "rows" where ("id" = ?1) and (("s" = 'a') or ("id" = ?2))
  inside:   select "id", "boss", "s", "at" from "rows" where ("id" = ?<1>) and (("s" = 'a') or ("id" = ?<2>)) #  # ,

rows->Query.filter(r => !(r.id == text) && r.id != text && r.id < text)
  params:   text, text, text
  Postgres: select "id", "boss", "s", floor(extract(epoch from "at") * 1000)::bigint from "rows" where ((not ("id" = case when $1::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $1::text::uuid end and $1::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$')) and ("id" <> case when $2::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $2::text::uuid end or not ($2::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'))) and (($3::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' and "id" < case when $3::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $3::text::uuid end) or (not ($3::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$') and "id"::text collate "C" < $3::text))
  inside:   select "id"::text collate "C" as "id", "boss"::text collate "C" as "boss", "s", "at", "id" as "#uuid.0", "boss" as "#uuid.1" from "rows" where ((not ("id" = case when $<1>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $<1>::text::uuid end and $<1>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$')) and ("id" <> case when $<2>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $<2>::text::uuid end or not ($<2>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'))) and (($<3>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' and "id" < case when $<3>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $<3>::text::uuid end) or (not ($<3>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$') and "id"::text collate "C" < $<3>::text)) #  # ,0,1,
  SQLite:   select "id", "boss", "s", "at" from "rows" where ((not ("id" = ?1)) and ("id" <> ?2)) and ("id" < ?3)
  inside:   select "id", "boss", "s", "at" from "rows" where ((not ("id" = ?<1>)) and ("id" <> ?<2>)) and ("id" < ?<3>) #  # ,

rows->Query.filter(r => r.boss == some || r.boss != some || r.id == r.s)
  params:   some, some
  Postgres: select "id", "boss", "s", floor(extract(epoch from "at") * 1000)::bigint from "rows" where (([1|("boss" is null) and ($1::text is null)|"boss" = case when $1::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $1::text::uuid end]) or ("boss" is distinct from case when $2::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $2::text::uuid end or ($2::text is not null and not ($2::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$')))) or ("id"::text = "s")
  inside:   select "id"::text collate "C" as "id", "boss"::text collate "C" as "boss", "s", "at", "id" as "#uuid.0", "boss" as "#uuid.1" from "rows" where (([1|("boss" is null) and ($<1>::text is null)|"boss" = case when $<1>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $<1>::text::uuid end]) or ("boss" is distinct from case when $<2>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then $<2>::text::uuid end or ($<2>::text is not null and not ($<2>::text ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$')))) or ("id"::text = "s") #  # ,0,1,
  SQLite:   select "id", "boss", "s", "at" from "rows" where (("boss" is ?1) or ("boss" is not ?2)) or ("id" = "s")
  inside:   select "id", "boss", "s", "at" from "rows" where (("boss" is ?<1>) or ("boss" is not ?<2>)) or ("id" = "s") #  # ,

rows->Query.filter(r => r.id == "abc" || r.id == "0ab00000-0000-4000-8000-000000000001")
  Postgres: select "id", "boss", "s", floor(extract(epoch from "at") * 1000)::bigint from "rows" where ("id"::text collate "C" = 'abc') or ("id" = '0ab00000-0000-4000-8000-000000000001')
  inside:   select "id"::text collate "C" as "id", "boss"::text collate "C" as "boss", "s", "at", "id" as "#uuid.0", "boss" as "#uuid.1" from "rows" where ("id"::text collate "C" = 'abc') or ("id" = '0ab00000-0000-4000-8000-000000000001') #  # ,0,1,
  SQLite:   select "id", "boss", "s", "at" from "rows" where ("id" = 'abc') or ("id" = '0ab00000-0000-4000-8000-000000000001')
  inside:   select "id", "boss", "s", "at" from "rows" where ("id" = 'abc') or ("id" = '0ab00000-0000-4000-8000-000000000001') #  # ,

rows->Query.map(r => (r.s, rows->Query.find(o => o.id == r.s)))
  Postgres: select "rows"."s", "j1"."id", "j1"."id", "j1"."boss", "j1"."s", floor(extract(epoch from "j1"."at") * 1000)::bigint from "rows" left join "rows" as "j1" on "j1"."id" = case when "rows"."s" ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then "rows"."s"::uuid end
  inside:   select "rows"."s" as "0", "j1"."id"::text collate "C" as "1?", "j1"."id"::text collate "C" as "1.id", "j1"."boss"::text collate "C" as "1.boss", "j1"."s" as "1.s", "j1"."at" as "1.at", "j1"."id" as "#uuid.2", "j1"."boss" as "#uuid.3" from "rows" left join "rows" as "j1" on "j1"."id" = case when "rows"."s" ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' then "rows"."s"::uuid end #  # ,2,3,
  SQLite:   select "rows"."s", "j1"."id", "j1"."id", "j1"."boss", "j1"."s", "j1"."at" from "rows" left join "rows" as "j1" on "j1"."id" = "rows"."s"
  inside:   select "rows"."s" as "0", "j1"."id" as "1?", "j1"."id" as "1.id", "j1"."boss" as "1.boss", "j1"."s" as "1.s", "j1"."at" as "1.at" from "rows" left join "rows" as "j1" on "j1"."id" = "rows"."s" #  # ,

rows->Query.map((r): made => {id: r.id, ended: ?None, stage: Some(1)})->Query.sortBy(m => m.stage != None, Query.Asc)
  Postgres: select "id", floor(extract(epoch from null::timestamptz) * 1000)::bigint, 1::bigint from "rows" order by (1 is not null)
  inside:   select "id"::text collate "C" as "id", null::timestamptz as "ended", 1::bigint as "stage", (1 is not null) as "#order.0", "id" as "#uuid.0" from "rows" # ; # ,0,
  SQLite:   select "id", null, 1 from "rows" order by (1 is not null) + 0
  inside:   select "id", null as "ended", 1 as "stage", (1 is not null) + 0 as "#order.0" from "rows" # ; # ,
"##);
}

#[test]
fn a_call_that_lacks_an_argument_is_an_error_of_its_type() {
    insta::assert_snapshot!(errors(
        r#"
@deriving(Query.Table)
@name("rows")
type row = {@primary id: int, name: string}

let a = rows->Query.sortBy(r => r.id)
let b = rows->Query.filter()
let c = rows->Query.filter(r => r.name->String.includes)
let d = rows->Query.filter(_ => Option.isNone())
"#
    ), @r#"
error: this function takes 3 arguments, but 2 were given
 --> test.hex:6:9
  |
6 | let a = rows->Query.sortBy(r => r.id)
  |         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ 2 arguments
  |               ------------ takes 3 arguments
  |
  = help: pass the missing arguments, or write `...` last for partial application

error: this function takes 2 arguments, but 1 was given
 --> test.hex:7:9
  |
7 | let b = rows->Query.filter()
  |         ^^^^^^^^^^^^^^^^^^^^ 1 argument
  |               ------------ takes 2 arguments
  |
  = help: pass the missing arguments, or write `...` last for partial application

error: this function takes 2 arguments, but 1 was given
 --> test.hex:8:33
  |
8 | let c = rows->Query.filter(r => r.name->String.includes)
  |                                 ^^^^^^^^^^^^^^^^^^^^^^^ 1 argument
  |                                         --------------- takes 2 arguments
  |
  = help: pass the missing arguments, or write `...` last for partial application

error: this function takes 1 argument, but 0 were given
 --> test.hex:9:33
  |
9 | let d = rows->Query.filter(_ => Option.isNone())
  |                                 ^^^^^^^^^^^^^^^ 0 arguments
  |                                 ------------- takes 1 argument
  |
  = help: pass the missing arguments, or write `...` last for partial application
"#);
}

#[test]
fn a_statement_has_the_values_it_uses() {
    // A value of a part that is left out was sent all the same, and the
    // database refused it: every such query failed.
    let program = format!(
        "{PEOPLE}{}",
        r#"
type line = {id: string, mine: bool, older: int}
let a = (me: string, n: int) => people->Query.map(p => {id: p.id, mine: p.name == me, older: p.age + n})->Query.count
let b = (me: string, n: int) => people->Query.map(p => {id: p.id, mine: p.name == me, older: p.age + n})
  ->Query.filter(l => l.older > 3)->Query.exists
let c = (me: string, n: int, m: int) => people->Query.map(p => {id: p.id, mine: p.name == me, older: p.age + n})
  ->Query.map(l => l.older)->Query.filter(o => o < m && o != n)
let d = (me: string) => people->Query.sortBy(p => p.name == me, Query.Desc)->Query.count
let e = (me: string, n: int) => people->Query.sortBy(p => p.name == me, Query.Desc)->Query.take(n)->Query.count
"#
    );
    insta::assert_snapshot!(queries_with(&program, true));
}

#[test]
fn a_lambda_that_takes_its_row_apart() {
    // It said that the function is not written in the call.
    let program = format!(
        "{PEOPLE}{}",
        r#"
let a = people->Query.map(p => (p.id, p.age))->Query.filter(((_, age)) => age > 1)
let b = people->Query.filter(({age}) => age > 1)
"#
    );
    insta::assert_snapshot!(errors(&program));
}

#[test]
fn a_row_that_names_no_column_is_read_field_by_field() {
    // It said that the row "cannot be a parameter", as one value.
    let program = format!(
        "{PEOPLE}{}",
        r#"
type out = {label: string, n: int, at?: int}
let a = (limit: int) => people->Query.map(_ => {label: "x", n: limit})
let b = (n: int): Query.query<(int, (string, option<int>))> => people->Query.map(_ => (n + 1, ("t", None)))
let c = (row: out) => people->Query.map(_ => {...row, n: 1})
let d = people->Query.sortBy(_ => (1, 2), Query.Asc)
"#
    );
    insta::assert_snapshot!(queries(&program));
}

#[test]
fn a_minus_before_minus_zero_is_no_comment() {
    // `--0.0` was one, which swallowed the rest of the line.
    let program = format!(
        "{PEOPLE}{}",
        r#"
type row = {id: string, z: float}
let a = people->Query.map((p): row => {id: p.id, z: -0.0})->Query.map(r => (r.id, -r.z))
"#
    );
    insta::assert_snapshot!(queries(&program));
}

#[test]
fn text_with_nul_is_no_part_of_the_sql() {
    // SQLite ends a statement there, and its `length` and `substr` a text.
    let program = format!(
        "{PEOPLE}{}",
        r#"
let a = people->Query.filter(p => p.name == "a\u{0}b")
let b = (end: string) => people->Query.filter(p => String.endsWith(p.name, end))
let c = people->Query.filter(p => String.startsWith(p.name, "a"))
"#
    );
    insta::assert_snapshot!(queries(&program));
    insta::assert_snapshot!(errors(
        "@deriving(Query.Table)\n@name(\"ts\")\ntype t = {@primary id: int, @default(\"a\\u{0}\") s: string}\n"
    ));
}

#[test]
fn an_optional_field_of_an_option_is_no_column() {
    // `Some(None)` was written as `null`, and read as `None`.
    insta::assert_snapshot!(errors(
        "@deriving(Query.Table)\n@name(\"ts\")\ntype t = {@primary id: int, n?: option<int>, m: option<int>}\n"
    ));
}

#[test]
fn a_type_with_its_own_eq_is_not_compared_by_the_database() {
    // The database compares the name of a constructor, and does not run the
    // `impl`: the rows were others than those of the same lambda on an array.
    let program = r#"type level = Low | High | Critical
impl Eq for level = { let equal = (_, _) => true }
type size = Small | Large
impl Ord for size = { let compare = (_, _) => 0 }

@deriving(Query.Table)
@name("alerts")
type alert = {@primary id: int, level?: level, size: size}

let a = alerts->Query.filter(a => a.level == Some(High))
let b = (l: level) => alerts->Query.filter(a => (a.level, a.id) != (Some(l), 1))
let c = alerts->Query.filter(a => a.size > Small)
let d = alerts->Query.sortBy(a => a.size, Query.Asc)
let e = alerts->Query.sortBy(a => (a.id, a.size), Query.Asc)
"#;
    insta::assert_snapshot!(errors(program));
    let program = r#"type level = Low | High
impl Eq for level = { let equal = (_, _) => true }
type size = Small | Large
impl Ord for size = { let compare = (_, _) => 0 }

@deriving(Query.Table)
@name("alerts")
type alert = {@primary id: int, level?: level, size: size}
opaque type found = Query.query<alert>
opaque type row = alert

let a = alerts->Query.filter(a => a.level == None || a.level != None)
let b: found = alerts->Query.filter((a: row) => a.size == Small)
let c = (q: found) => q->Query.map(a => a.level)
"#;
    insta::assert_snapshot!(queries(program));
}

#[test]
fn optional_columns_bound_an_index() {
    // D486: where a filter chooses rows, a comparison with an optional column
    // is the plain one, which an index serves, beside `is null` only where
    // `None` may be chosen: not with a `Some`, nor when another filter has
    // the column as not `None`. With an `option` from outside, one of two
    // texts is run. As a value it is never NULL, as before. SQLite uses an
    // index for a `bool` only when it is compared.
    let program = r#"
@deriving(Query.Table)
@name("bills")
type bill = {@primary id: int, paid?: int, owner?: string, sent: bool}

let inRange = (from: int, until: int) => bills->Query.filter(b => b.paid >= Some(from) && b.paid < Some(until))
let twoFilters = (until: int) => bills->Query.filter(b => b.paid != None)->Query.filter(b => b.paid <= Some(until))
let below = (until: int) => bills->Query.filter(b => b.paid < Some(until))
let given = (from: option<int>, until: option<int>, owner: option<string>) =>
  bills->Query.filter(b => b.paid > from && until >= b.paid && b.owner == owner)
let between = (a: option<int>, b: option<int>) => bills->Query.filter(_ => a < b)
let twoColumns = bills->Query.filter(b => b.paid < Some(b.id) || Some(b.id) <= b.paid)
let notBelow = (until: int) => bills->Query.filter(b => !(b.paid < Some(until)))
let asValue = (until: int) => bills->Query.map(b => (b.id, b.paid < Some(until)))
let unsent = bills->Query.filter(b => !b.sent && (b.sent || b.id > 3))
"#;
    insta::assert_snapshot!(queries(program));
}

#[test]
fn limited_writes_sorted_after_the_limit() {
    // D486: the key goes at the end of each sort, and only there. In the
    // first limit, which sorts nothing, it had Postgres walk the whole table
    // in the order of the key when its statistics were old (D485).
    let program = r#"
@deriving(Query.Table)
@name("jobs")
type job = {@primary id: int, state: string, prio: int}

let urgent = jobs->Query.filter(j => j.state == "new")->Query.take(100)->Query.sortBy(j => j.prio, Query.Desc)->Query.take(5)->Query.update(j => {...j, state: "run"})
let sorted = jobs->Query.take(5)->Query.sortBy(j => j.prio, Query.Asc)->Query.delete
let twice = jobs->Query.sortBy(j => j.state, Query.Desc)->Query.take(9)->Query.sortBy(j => j.prio, Query.Asc)->Query.take(3)->Query.delete
"#;
    insta::assert_snapshot!(queries(program));
}

#[test]
fn a_reference_in_a_cycle_through_a_key_has_its_type() {
    // D486: `shown` was `text`, as the key it refers to is a reference back
    // to the table of `shown`, and Postgres refused the migration.
    let program = r#"
@deriving(Query.Table)
@name("accounts")
type account = {@primary @uuid id: string, @references(profile) shown?: string}
@deriving(Query.Table)
@name("profiles")
type profile = {@primary @references(account) accountId: string}
"#;
    insta::assert_snapshot!(ddl(program, &Postgres));
}
