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

/// The tables of stdlib §6 and reference §8, and every attribute.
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
