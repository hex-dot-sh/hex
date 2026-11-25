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
    let res = resolve(&parsed.module);
    let checked = check(&parsed.module, &res);
    let errors: Vec<String> = (res.diagnostics.iter())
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

use hex_types::query::sql::write;
use hex_types::query::tree::Func;

/// The SQL of each chain of `Query.*` calls in `text`, in the order
/// written, for both dialects, with its parameters; panics on an error.
fn queries(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    let res = resolve(&parsed.module);
    let checked = check(&parsed.module, &res);
    let errors: Vec<String> = (res.diagnostics.iter())
        .chain(&checked.diagnostics)
        .map(|d| d.render(&file))
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let mut uses: Vec<_> = checked.query_uses.iter().collect();
    uses.sort_by_key(|(span, _)| span.start);
    let mut out = String::new();
    for (span, used) in uses {
        let info = &checked.queries[used.query];
        let source = &text[span.start as usize..span.end as usize];
        let params: Vec<&str> = (used.params.iter())
            .map(|p| &text[p.start as usize..p.end as usize])
            .collect();
        out.push_str(&format!("{source}\n"));
        if !params.is_empty() {
            out.push_str(&format!("  params:   {}\n", params.join(", ")));
        }
        for dialect in [&Postgres as &dyn Dialect, &Sqlite] {
            let rows = write(dialect, &info.compiled.rows).expect("written");
            out.push_str(&format!("  {:9} {rows}\n", format!("{}:", dialect.name())));
        }
        out.push('\n');
    }
    out
}

/// The errors of `text`, rendered.
fn errors(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    let res = resolve(&parsed.module);
    let checked = check(&parsed.module, &res);
    (res.diagnostics.iter())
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
    let res = resolve(&parsed.module);
    let checked = check(&parsed.module, &res);
    let used = checked.query_uses.values().next().expect("one query");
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
let g = (q: Query.query<person>) => q->Query.filter(p => p.age > 1)
let h = people->Query.count->Query.take(1)
let i = (p: person) => people->Query.filter(x => x.id == p.id)->Query.map(x => p)
let j = Query.filter
let k = people->Query.map(p => [p.age])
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

    fn param(&self, n: usize, base: &hex_types::query::tree::Base) -> String {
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
    let res = resolve(&parsed.module);
    let checked = check(&parsed.module, &res);
    let used = checked.query_uses.values().next().expect("one query");
    let info = &checked.queries[used.query];
    assert!(write(&Postgres, &info.compiled.rows).is_ok());
    assert!(write(&Sqlite, &info.compiled.rows).is_ok());
    let wrong = write(&Plain, &info.compiled.rows).unwrap_err();
    let span = info.places[wrong.at.0 as usize];
    insta::assert_snapshot!(wrong.diagnostic(span).render(&file));
}
