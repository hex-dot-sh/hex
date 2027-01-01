//! The dialects of SQL, behind one interface (D137, D140). What differs
//! between databases is asked of a [`Dialect`]: how a name is quoted, the
//! type of a column, what fills a column the database fills in, the checks
//! a type needs, how a literal is written, the `returning` clause, and for
//! the queries of `Query` (T180) parameters, `==` on NULL, sorting by
//! bytes, `limit`, `exists`, the functions of strings and how a `Date.t`
//! is read (T182), and for migrations whether a column can be changed in
//! place and whether a reference needs its table already (T183). The rest
//! is written once: the DDL of a table and its indexes here
//! ([`create_table`], [`create_index`]), the migrations of `hex db` in
//! [`super::migrate`], and the queries in [`super::sql`]. A new dialect
//! implements the trait and touches nothing else, as the test dialect
//! below shows.

use super::table::{Column, ColumnKind, Generated, Index, Literal, Table};
use super::tree::{Base, Func};

pub trait Dialect {
    /// Its name, for messages: `Postgres`.
    fn name(&self) -> &'static str;

    /// `name` quoted as an identifier, so a name such as `user` or `order`
    /// is never read as a keyword.
    fn quote(&self, name: &str) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }

    /// Whether `a` and `b` name one thing.
    fn same_name(&self, a: &str, b: &str) -> bool {
        a == b
    }

    /// The type of `column`, with its collation: `bigint`,
    /// `varchar(40) collate "C"`.
    fn column_type(&self, column: &Column) -> String;

    /// The expression that fills `column` when a row leaves it out, when
    /// the database fills it in with a default (`@Query.Table.uuid` and
    /// `defaultNow`; [`Generated::Uuid`] and [`Generated::Now`]).
    fn generated(&self, column: &Column) -> Option<String>;

    /// The clause after `primary key` that makes the database fill in an
    /// `int` key with the next number (`@Query.Table.autoIncrement`), or
    /// `None` when its primary key of `int` is filled in already.
    fn identity(&self) -> Option<String>;

    /// The checks the type of `column` needs beside its type, without
    /// `check`: `length("name") <= 40`. A variant's is written for every
    /// dialect by [`create_table`].
    fn checks(&self, _column: &Column) -> Vec<String> {
        Vec::new()
    }

    /// `value` as a literal.
    fn literal(&self, value: &Literal) -> String {
        match value {
            Literal::Int(n) => n.to_string(),
            Literal::Float(x) => format!("{x:?}"),
            Literal::String(s) | Literal::Constructor(s) => string(s),
            Literal::Bool(b) => b.to_string(),
        }
    }

    /// `written`, a value the query writes itself, as a `base`, for where
    /// nothing beside it says its type: a column of a select, or the
    /// other side of another such value.
    fn typed(&self, written: &str, _base: &Base) -> String {
        written.to_string()
    }

    /// The clause that gives back `columns` (written already) of the rows
    /// a statement wrote.
    fn returning(&self, columns: &[String]) -> String {
        format!("returning {}", columns.join(", "))
    }

    /// The column `expr` of type `Date.t` as the program reads it (T182):
    /// as stored by default, ISO 8601 text in UTC with milliseconds
    /// (D102).
    fn read_date(&self, expr: &str) -> String {
        expr.to_string()
    }

    // The queries of `Query` (T180, `super::sql`).

    /// The `n`th parameter, from 1, whose value is a `base`.
    fn param(&self, n: &str, base: &Base) -> String;

    /// `a == b` (`!=` when `negated`), where NULL equals NULL: `==` on an
    /// `option` in Hex.
    fn same(&self, a: &str, b: &str, negated: bool) -> String {
        let not = if negated { "" } else { "not " };
        format!("{a} is {not}distinct from {b}")
    }

    /// Whether an index finds the rows with [`Dialect::same`].
    fn same_by_index(&self) -> bool {
        true
    }

    /// The `bool` column `quoted`, or not it, as the condition that chooses
    /// rows, when that takes a comparison to be served by an index.
    fn holds(&self, _quoted: &str, _truth: bool) -> Option<String> {
        None
    }

    /// The column `quoted` of an index, when it may be NULL: in the order of
    /// `Query.sortBy`, which has `None` first.
    fn nullable_in_index(&self, quoted: &str) -> String {
        quoted.to_string()
    }

    /// `expr` sorted by its bytes, as Hex sorts strings.
    fn bytes_order(&self, expr: &str) -> String {
        expr.to_string()
    }

    /// The end of a select that keeps at most `limit` rows after skipping
    /// `offset`.
    fn limit_offset(&self, limit: Option<&str>, offset: Option<&str>) -> String {
        let mut parts = Vec::new();
        if let Some(limit) = limit {
            parts.push(format!("limit {limit}"));
        }
        if let Some(offset) = offset {
            parts.push(format!("offset {offset}"));
        }
        parts.join(" ")
    }

    /// `select`, which gives the `keys` of the rows a write is for when it
    /// has a limit, as what stands in `in (...)`. Two such writes at once
    /// choose the same rows. The one that waited then writes them again,
    /// though they may not be the rows of its `where` any more: unless it
    /// locks them as it chooses them, and looks at them again (D480). It
    /// does that once: a plan that runs the select again for each row would
    /// find other rows each time.
    ///
    /// The lock is that of the write itself: `whole` for one that deletes the
    /// rows or gives them another key. Any other lets new rows refer to them
    /// meanwhile, and with a stronger lock the two waited for each other
    /// (D482).
    ///
    /// Where [`Dialect::locks_chosen`].
    fn chosen(&self, select: &str, keys: usize, whole: bool) -> String {
        let keys = (1..=keys).map(|n| self.quote(&format!("k{n}")));
        let keys = keys.collect::<Vec<_>>().join(", ");
        let name = self.quote("chosen");
        let lock = if whole { "update" } else { "no key update" };
        format!(
            "with {name} ({keys}) as materialized ({select} for {lock}) select {keys} from {name}"
        )
    }

    /// Whether [`Dialect::chosen`] locks the rows one after the other, in the
    /// order of the select: two writes must then have one order also for the
    /// rows that the sort leaves equal, or each waits for the other (D481).
    fn locks_chosen(&self) -> bool {
        true
    }

    /// `n`, or 0 when it is below zero.
    fn at_least_zero(&self, n: &str) -> String {
        format!("greatest({n}, 0)")
    }

    /// The character `c` without writing it.
    fn character(&self, c: char) -> String {
        format!("chr({})", u32::from(c))
    }

    /// A UUID as text.
    fn uuid_text(&self, value: &str) -> String {
        value.to_string()
    }

    /// Text as a UUID, NULL when it is none (T181).
    fn as_uuid(&self, value: &str) -> String {
        value.to_string()
    }

    /// Text as a UUID, an error when it is none.
    fn to_uuid(&self, value: &str) -> String {
        value.to_string()
    }

    /// Whether the text `value` is a UUID as [`Dialect::uuid_text`] writes
    /// it, or `None` where a UUID is stored as that text and any other
    /// compares with it.
    fn is_uuid(&self, _value: &str) -> Option<String> {
        None
    }

    /// The `bool` `written` as a key of `order by`.
    fn truth_order(&self, written: &str) -> String {
        written.to_string()
    }

    /// Whether the select `inner` has a row, as a select of one `bool`.
    fn exists(&self, inner: &str) -> String {
        format!("select exists ({inner})")
    }

    // Migrations (T183).

    /// Whether `alter table` changes a column and its constraints in place;
    /// without it, a migration that changes a column builds the table again
    /// and copies its rows (SQLite).
    fn alters_columns(&self) -> bool {
        true
    }

    /// Whether a reference to a table not created yet is refused, so one of
    /// a cycle of tables is added after both (D186); SQLite reads the
    /// referenced table only when a row is written.
    fn needs_referenced_table(&self) -> bool {
        true
    }

    /// `func` of `args` (operands already written; `literals` has the
    /// string literals among them), or `None` when the dialect has no form
    /// for it: the program is then told so, naming the dialect.
    fn func(&self, func: Func, args: &[String], literals: &[Option<&str>]) -> Option<String>;
}

/// `text` as a pattern of `like` that matches it alone, with `\` as the
/// escape.
pub fn like_escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `text` as an SQL string literal.
pub fn string(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Postgres (`hex/postgres`).
pub struct Postgres;

/// SQLite (`hex/sqlite`).
pub struct Sqlite;

/// The type in Postgres of a value of `base` that is not a column's.
fn value_type(base: &Base) -> &'static str {
    match base {
        Base::Int => "bigint",
        Base::Float => "double precision",
        Base::String | Base::Enum(_) => "text",
        Base::Bool => "boolean",
        Base::Bytes => "bytea",
        Base::Date => "timestamptz",
        Base::Uuid => "uuid",
    }
}

impl Dialect for Postgres {
    fn name(&self) -> &'static str {
        "Postgres"
    }

    fn column_type(&self, column: &Column) -> String {
        match &column.kind {
            ColumnKind::Int => "bigint".to_string(),
            ColumnKind::Float => "double precision".to_string(),
            // Compared and sorted by bytes, as in Hex (D102).
            ColumnKind::String => match column.max_length {
                Some(n) => format!("varchar({n}) collate \"C\""),
                None => "text collate \"C\"".to_string(),
            },
            ColumnKind::Uuid => "uuid".to_string(),
            ColumnKind::Bool => "boolean".to_string(),
            ColumnKind::Bytes => "bytea".to_string(),
            // With the milliseconds a `Date.t` has: what `now()` and other
            // programs write is rounded to them, so a column compares as
            // the value that is read from it does.
            ColumnKind::Date => "timestamptz(3)".to_string(),
            ColumnKind::Enum(_) => "text collate \"C\"".to_string(),
        }
    }

    fn generated(&self, column: &Column) -> Option<String> {
        match column.generated? {
            Generated::Uuid => Some("gen_random_uuid()".to_string()),
            Generated::Now => Some("now()".to_string()),
            Generated::Identity => None,
        }
    }

    fn identity(&self) -> Option<String> {
        // `always`: the database alone numbers the rows (D179).
        Some("generated always as identity".to_string())
    }

    fn bytes_order(&self, expr: &str) -> String {
        format!("{expr} collate \"C\"")
    }

    fn typed(&self, written: &str, base: &Base) -> String {
        // Alone, `0.5` is a `numeric` and `3` an `integer`, whose sums are
        // worked out otherwise. The sign is part of the number: the
        // smallest `bigint` without it is none.
        if written.starts_with('-') {
            format!("({written})::{}", value_type(base))
        } else {
            format!("{written}::{}", value_type(base))
        }
    }

    fn param(&self, n: &str, base: &Base) -> String {
        // Postgres cannot always tell the type of a parameter, as in
        // `$1 is null`, so each says it.
        format!("${n}::{}", value_type(base))
    }

    fn same_by_index(&self) -> bool {
        // No index serves `is not distinct from` (D485).
        false
    }

    fn nullable_in_index(&self, quoted: &str) -> String {
        // NULL is last in Postgres, and an index serves only a sort that has
        // it where the index does, or the reverse of both (D485).
        format!("{quoted} nulls first")
    }

    fn as_uuid(&self, value: &str) -> String {
        let is = self.is_uuid(value).unwrap_or_default();
        format!("case when {is} then {value}::uuid end")
    }

    fn to_uuid(&self, value: &str) -> String {
        format!("{value}::uuid")
    }

    fn is_uuid(&self, value: &str) -> Option<String> {
        let uuid = "^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$";
        Some(format!("{value} ~ '{uuid}'"))
    }

    fn uuid_text(&self, value: &str) -> String {
        format!("{value}::text")
    }

    fn read_date(&self, expr: &str) -> String {
        // The milliseconds since 1970, whatever the session's time zone
        // and date style. A column of another program may have
        // microseconds, which `Date.t` drops.
        format!("floor(extract(epoch from {expr}) * 1000)::bigint")
    }

    fn func(&self, func: Func, args: &[String], literals: &[Option<&str>]) -> Option<String> {
        // A literal pattern is a `like`, which an index on the column (in
        // bytes, `collate "C"`) serves; a parameter is a function of it.
        let like =
            |pattern: String| Some(format!("{} like {} escape '\\'", args[0], string(&pattern)));
        let literal = literals.get(1).copied().flatten();
        match (func, literal) {
            (Func::StartsWith, Some(p)) => like(format!("{}%", like_escaped(p))),
            (Func::EndsWith, Some(p)) => like(format!("%{}", like_escaped(p))),
            (Func::Includes, Some(p)) => like(format!("%{}%", like_escaped(p))),
            (Func::StartsWith, None) => Some(format!("starts_with({}, {})", args[0], args[1])),
            (Func::EndsWith, None) => Some(format!(
                "right({}, length({})) = {}",
                args[0], args[1], args[1]
            )),
            (Func::Includes, None) => Some(format!("strpos({}, {}) > 0", args[0], args[1])),
            (Func::Lower, _) => Some(format!("lower({})", args[0])),
        }
    }
}

/// A UUID version 4, as text, from SQLite's own functions.
pub(super) const SQLITE_UUID: &str =
    "(lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) \
    || '-4' || substr(lower(hex(randomblob(2))), 2) || '-' \
    || substr('89ab', 1 + (abs(random()) % 4), 1) || substr(lower(hex(randomblob(2))), 2) \
    || '-' || lower(hex(randomblob(6))))";

/// The time now as `Date.toISOString` writes it, in UTC with milliseconds,
/// as a `Date.t` is stored (D102): `2026-11-25T10:00:00.000Z`. SQLite's
/// `CURRENT_TIMESTAMP` is `2026-11-25 10:00:00`, which would sort before
/// the same second written by the program.
pub(super) const SQLITE_NOW: &str = "(strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))";

impl Dialect for Sqlite {
    fn name(&self) -> &'static str {
        "SQLite"
    }

    fn character(&self, c: char) -> String {
        format!("char({})", u32::from(c))
    }

    fn same_name(&self, a: &str, b: &str) -> bool {
        // Also between quotes, for the letters of ASCII.
        a.eq_ignore_ascii_case(b)
    }

    fn holds(&self, quoted: &str, truth: bool) -> Option<String> {
        Some(format!("{quoted} = {}", i32::from(truth)))
    }

    fn truth_order(&self, written: &str) -> String {
        // SQLite works out `1 is null` and `0 and x` as it reads them, and
        // takes a number in `order by` for the place of a column.
        format!("{written} + 0")
    }

    fn column_type(&self, column: &Column) -> String {
        match &column.kind {
            ColumnKind::Int | ColumnKind::Bool => "integer",
            ColumnKind::Float => "real",
            // ISO 8601 text in UTC with milliseconds, as `Date.toISOString`
            // (D102); SQLite compares text by bytes (`BINARY`).
            ColumnKind::String | ColumnKind::Uuid | ColumnKind::Date | ColumnKind::Enum(_) => {
                "text"
            }
            ColumnKind::Bytes => "blob",
        }
        .to_string()
    }

    fn generated(&self, column: &Column) -> Option<String> {
        match column.generated? {
            Generated::Uuid => Some(SQLITE_UUID.to_string()),
            Generated::Now => Some(SQLITE_NOW.to_string()),
            Generated::Identity => None,
        }
    }

    fn identity(&self) -> Option<String> {
        // A column `integer primary key` is the row's id, which SQLite
        // fills in with the next number when a row leaves it out (also
        // with `not null`, and with an explicit NULL).
        None
    }

    fn checks(&self, column: &Column) -> Vec<String> {
        match column.max_length {
            Some(n) => vec![format!("length({}) <= {n}", self.quote(&column.name))],
            None => Vec::new(),
        }
    }

    fn literal(&self, value: &Literal) -> String {
        match value {
            Literal::Bool(b) => i32::from(*b).to_string(),
            Literal::Int(n) => n.to_string(),
            Literal::Float(x) => format!("{x:?}"),
            Literal::String(s) | Literal::Constructor(s) => string(s),
        }
    }

    fn param(&self, n: &str, _base: &Base) -> String {
        format!("?{n}")
    }

    fn alters_columns(&self) -> bool {
        false
    }

    fn needs_referenced_table(&self) -> bool {
        false
    }

    fn same(&self, a: &str, b: &str, negated: bool) -> String {
        format!("{a} is {}{b}", if negated { "not " } else { "" })
    }

    fn limit_offset(&self, limit: Option<&str>, offset: Option<&str>) -> String {
        match (limit, offset) {
            // SQLite has no offset without a limit; -1 is none.
            (None, Some(offset)) => format!("limit -1 offset {offset}"),
            (Some(limit), Some(offset)) => format!("limit {limit} offset {offset}"),
            (Some(limit), None) => format!("limit {limit}"),
            (None, None) => String::new(),
        }
    }

    /// One program writes at a time, and has the lock before it chooses.
    fn locks_chosen(&self) -> bool {
        false
    }

    fn chosen(&self, select: &str, _keys: usize, _whole: bool) -> String {
        select.to_string()
    }

    fn at_least_zero(&self, n: &str) -> String {
        format!("max({n}, 0)")
    }

    fn func(&self, func: Func, args: &[String], _literals: &[Option<&str>]) -> Option<String> {
        // SQLite's `like` ignores the case of ASCII letters, and `length`
        // and `substr` stop at a `\0` in a string: so strings are compared
        // by their bytes, which are those of their characters. `substr` of
        // no bytes is null.
        let (s, p) = (&args[0], args.get(1));
        let bytes = |text: &str| format!("cast({text} as blob)");
        Some(match func {
            Func::StartsWith => {
                let (s, p) = (bytes(s), bytes(p?));
                format!("ifnull(substr({s}, 1, length({p})), {s}) = {p}")
            }
            Func::EndsWith => {
                let (s, p) = (bytes(s), bytes(p?));
                format!("length({s}) >= length({p}) and ifnull(substr({s}, length({s}) - length({p}) + 1), {s}) = {p}")
            }
            Func::Includes => format!("instr({s}, {}) > 0", p?),
            Func::Lower => format!("lower({s})"),
        })
    }
}

/// What fills `column` when a row leaves it out: what the database
/// generates, or its `@Query.Table.default`.
pub fn default_of(dialect: &dyn Dialect, column: &Column) -> Option<String> {
    match dialect.generated(column) {
        Some(fill) => Some(fill),
        None => column.default.as_ref().map(|value| dialect.literal(value)),
    }
}

/// The definition of `column` in `create table`.
pub fn column_definition(dialect: &dyn Dialect, column: &Column) -> String {
    let mut parts = vec![dialect.quote(&column.name), dialect.column_type(column)];
    if !column.nullable {
        parts.push("not null".to_string());
    }
    if column.primary {
        parts.push("primary key".to_string());
    }
    if column.generated == Some(Generated::Identity) {
        parts.extend(dialect.identity());
    }
    if column.unique {
        parts.push("unique".to_string());
    }
    if let Some(fill) = default_of(dialect, column) {
        parts.push(format!("default {fill}"));
    }
    for check in column_checks(dialect, column) {
        parts.push(format!("check ({check})"));
    }
    if let Some(reference) = &column.references {
        parts.push(format!(
            "references {} ({})",
            dialect.quote(&reference.table),
            dialect.quote(&reference.column)
        ));
        if let Some(action) = reference.on_delete {
            parts.push(format!("on delete {}", action.sql()));
        }
    }
    parts.join(" ")
}

/// The checks of `column`, without `check`: its dialect's, then the
/// constructors of a variant.
pub fn column_checks(dialect: &dyn Dialect, column: &Column) -> Vec<String> {
    let mut checks = dialect.checks(column);
    if let ColumnKind::Enum(constructors) = &column.kind {
        let names: Vec<String> = constructors
            .iter()
            .map(|c| dialect.literal(&Literal::Constructor(c.clone())))
            .collect();
        checks.push(format!(
            "{} in ({})",
            dialect.quote(&column.name),
            names.join(", ")
        ));
    }
    checks
}

/// `columns` quoted, between parentheses: `("tenant_id", "email")`.
fn column_list(dialect: &dyn Dialect, columns: &[String]) -> String {
    let quoted: Vec<String> = columns.iter().map(|c| dialect.quote(c)).collect();
    format!("({})", quoted.join(", "))
}

/// `create table` for `table`, one column a line, then a `create index`
/// for each of its indexes (T241) and a `create unique index` for each of
/// its unique keys over several columns (D187 (a)), which a migration can
/// add and drop in SQLite without rebuilding the table.
pub fn create_table(dialect: &dyn Dialect, table: &Table) -> String {
    let mut out = create_table_alone(dialect, table, &[]);
    out.push_str(&table_indexes(dialect, table));
    out
}

/// `create table` for `table` alone, without the references of the
/// columns named in `deferred`: those a schema adds after its tables, as
/// [`add_reference`] writes them (D186).
pub fn create_table_alone(dialect: &dyn Dialect, table: &Table, deferred: &[String]) -> String {
    let lines: Vec<String> = table
        .columns
        .iter()
        .map(|c| {
            if deferred.contains(&c.name) {
                let alone = Column {
                    references: None,
                    ..c.clone()
                };
                format!("  {}", column_definition(dialect, &alone))
            } else {
                format!("  {}", column_definition(dialect, c))
            }
        })
        .collect();
    format!(
        "create table {} (\n{}\n);\n",
        dialect.quote(&table.name),
        lines.join(",\n")
    )
}

/// The indexes and the unique keys of `table`, after its `create table`.
pub fn table_indexes(dialect: &dyn Dialect, table: &Table) -> String {
    let mut out = String::new();
    let nullable = |name: &str| table.columns.iter().any(|c| c.name == name && c.nullable);
    for index in &table.indexes {
        out.push_str(&create_index(dialect, &table.name, index, &nullable));
    }
    for key in &table.unique_keys {
        out.push_str(&create_unique_index(dialect, &table.name, key));
    }
    out
}

/// `create index` for `index` of the table named `table` (T241), whose
/// columns may be NULL where `nullable` says so.
pub fn create_index(
    dialect: &dyn Dialect,
    table: &str,
    index: &Index,
    nullable: &dyn Fn(&str) -> bool,
) -> String {
    let column = |name: &String| {
        let quoted = dialect.quote(name);
        match nullable(name) {
            true => dialect.nullable_in_index(&quoted),
            false => quoted,
        }
    };
    format!(
        "create index {} on {} ({});\n",
        dialect.quote(&index.name),
        dialect.quote(table),
        (index.columns.iter().map(column).collect::<Vec<_>>()).join(", ")
    )
}

/// `create unique index` for the unique key `key` of the table named
/// `table` (D187 (a)), the same in Postgres and SQLite.
pub fn create_unique_index(dialect: &dyn Dialect, table: &str, key: &Index) -> String {
    format!(
        "create unique index {} on {} {};\n",
        dialect.quote(&key.name),
        dialect.quote(table),
        column_list(dialect, &key.columns)
    )
}

/// The name a database gives the reference of `column` of `table` written
/// in `create table`, which [`add_reference`] gives too, so a migration
/// can drop it: `<table>_<column>_fkey`, as Postgres names it.
pub fn reference_name(table: &str, column: &str) -> String {
    format!("{table}_{column}_fkey")
}

/// `alter table ... add constraint ... foreign key` for the reference of
/// `column` of the table `table`: in Postgres, a reference of a cycle of
/// tables, added after both are created (D186).
pub fn add_reference(dialect: &dyn Dialect, table: &str, column: &Column) -> Option<String> {
    let reference = column.references.as_ref()?;
    let mut out = format!(
        "alter table {} add constraint {} foreign key ({}) references {} ({})",
        dialect.quote(table),
        dialect.quote(&reference_name(table, &column.name)),
        dialect.quote(&column.name),
        dialect.quote(&reference.table),
        dialect.quote(&reference.column)
    );
    if let Some(action) = reference.on_delete {
        out.push_str(&format!(" on delete {}", action.sql()));
    }
    out.push_str(";\n");
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::table::{OnDelete, Reference};

    /// A dialect of its own, to show that one is the trait and nothing
    /// else (D137).
    struct Backtick;

    impl Dialect for Backtick {
        fn name(&self) -> &'static str {
            "Backtick"
        }

        fn quote(&self, name: &str) -> String {
            format!("`{name}`")
        }

        fn column_type(&self, column: &Column) -> String {
            format!("{:?}", column.kind).to_uppercase()
        }

        fn generated(&self, column: &Column) -> Option<String> {
            (column.generated == Some(Generated::Uuid)).then(|| "UUID()".to_string())
        }

        fn identity(&self) -> Option<String> {
            Some("AUTO_INCREMENT".to_string())
        }

        fn func(
            &self,
            _func: Func,
            _args: &[String],
            _literals: &[Option<&str>],
        ) -> Option<String> {
            None
        }

        fn param(&self, n: &str, _base: &Base) -> String {
            format!("?{n}")
        }
    }

    fn column(name: &str, kind: ColumnKind) -> Column {
        Column {
            name: name.into(),
            field: name.into(),
            kind,
            nullable: false,
            primary: false,
            unique: false,
            generated: None,
            default: None,
            max_length: None,
            references: None,
        }
    }

    #[test]
    fn a_new_dialect_is_the_trait_alone() {
        let table = Table {
            name: "orders".into(),
            columns: vec![
                Column {
                    primary: true,
                    generated: Some(Generated::Uuid),
                    ..column("id", ColumnKind::Uuid)
                },
                Column {
                    references: Some(Reference {
                        table: "users".into(),
                        column: "id".into(),
                        on_delete: Some(OnDelete::Cascade),
                    }),
                    ..column("user_id", ColumnKind::Uuid)
                },
                Column {
                    primary: true,
                    generated: Some(Generated::Identity),
                    ..column("n", ColumnKind::Int)
                },
                Column {
                    default: Some(Literal::Constructor("Open".into())),
                    ..column(
                        "state",
                        ColumnKind::Enum(vec!["Open".into(), "Done".into()]),
                    )
                },
            ],
            indexes: vec![Index {
                name: "orders_state_n_idx".into(),
                columns: vec!["state".into(), "n".into()],
            }],
            unique_keys: vec![Index {
                name: "orders_user_id_n_key".into(),
                columns: vec!["user_id".into(), "n".into()],
            }],
        };
        assert_eq!(
            create_table(&Backtick, &table),
            "create table `orders` (\n  `id` UUID not null primary key default UUID(),\n  \
             `user_id` UUID not null references `users` (`id`) on delete cascade,\n  \
             `n` INT not null primary key AUTO_INCREMENT,\n  `state` ENUM([\"OPEN\", \
             \"DONE\"]) not null default 'Open' check (`state` in ('Open', 'Done'))\n);\n\
             create index `orders_state_n_idx` on `orders` (`state`, `n`);\n\
             create unique index `orders_user_id_n_key` on `orders` (`user_id`, `n`);\n"
        );
        assert_eq!(
            Backtick.returning(&["`id`".to_string(), "`name`".to_string()]),
            "returning `id`, `name`"
        );
        assert_eq!(Postgres.quote("a\"b"), "\"a\"\"b\"");
        assert_eq!(Sqlite.literal(&Literal::Bool(true)), "1");
        assert_eq!(Postgres.literal(&Literal::String("it's".into())), "'it''s'");
    }
}
