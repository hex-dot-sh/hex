//! Migrations of a schema (T183; D102, D140 points 6 and 7, D186, D187).
//!
//! `hex db generate` compares the tables of a schema with the snapshot of
//! the tables its migrations add up to, and writes the SQL that turns one
//! into the other. Both are a [`Snapshot`]: each table's columns as the
//! dialect writes them (type, default, checks, reference) and its indexes,
//! so two snapshots of one dialect are compared as text, and a migration is
//! written from them alone.
//!
//! - A rename cannot be told from a drop and an add, so [`unmatched`] says
//!   which tables and columns are gone and which are new, the caller asks
//!   (or reads `--rename`), and [`diff`] takes the [`Renames`].
//! - [`Diff::losses`] are the changes that lose rows or values, which the
//!   caller confirms first.
//! - [`write`] gives the statements. What goes is dropped first, by its old
//!   name; then come the renames, and then what is new: so a name that one
//!   table gives up is free when another takes it.
//! - Postgres changes a column in place and names each constraint as it
//!   names an inline one (`<table>_<column>_key`, `_fkey`, `_check`,
//!   `<table>_pkey`), renaming them with their table or column so a later
//!   migration finds them. A schema where two would have one name is a
//!   compile error (`check::schema`).
//! - SQLite has no `alter column`: a table whose columns change is built
//!   again and its rows copied, which the runner does with foreign keys off
//!   and checks before committing, as SQLite's documentation says.
//! - Tables are created referenced first; in Postgres a reference to a
//!   table created later in the same migration, which only a cycle needs
//!   (D186), is added after both, and so is one to a key that the migration
//!   changes or moves, whose old references go before anything else.

use super::dialect::{self, Dialect};
use super::table::{ColumnKind, Generated, Index, Table};

/// The tables of a schema, as a database has them after its migrations.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub tables: Vec<SnapTable>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnapTable {
    pub name: String,
    pub columns: Vec<SnapColumn>,
    /// Its indexes, then its unique keys over several columns (D187 (a)).
    pub indexes: Vec<SnapIndex>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SnapColumn {
    pub name: String,
    /// As the dialect writes it: `varchar(40) collate "C"`.
    pub ty: String,
    pub nullable: bool,
    pub primary: bool,
    /// Numbered by the database, in a dialect that writes it
    /// (`generated always as identity`).
    pub identity: bool,
    pub unique: bool,
    /// The expression that fills it.
    pub default: Option<String>,
    /// Without `check`.
    pub checks: Vec<String>,
    pub references: Option<SnapReference>,
    /// What its field holds, which the type does not always say: SQLite
    /// has one for `int` and `bool`, and one for text and dates. `None` as
    /// read from `snapshot.json`, which does not record it. The database is
    /// the same whatever it is, so [`SnapColumn::same`] leaves it out.
    pub kind: Option<ColumnKind>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SnapReference {
    pub table: String,
    pub column: String,
    /// `cascade`, `set null` or `restrict`.
    pub on_delete: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SnapIndex {
    pub name: String,
    pub columns: Vec<String>,
    pub unique: bool,
}

impl Snapshot {
    /// The snapshot of `tables`, in `dialect`.
    pub fn of(dialect: &dyn Dialect, tables: &[&Table]) -> Snapshot {
        Snapshot {
            tables: tables.iter().map(|t| SnapTable::of(dialect, t)).collect(),
        }
    }

    pub fn table(&self, name: &str) -> Option<&SnapTable> {
        self.tables.iter().find(|t| t.name == name)
    }
}

impl SnapTable {
    pub fn of(d: &dyn Dialect, table: &Table) -> SnapTable {
        let columns = (table.columns.iter())
            .map(|c| SnapColumn {
                name: c.name.clone(),
                ty: d.column_type(c),
                nullable: c.nullable,
                primary: c.primary,
                identity: c.generated == Some(Generated::Identity) && d.identity().is_some(),
                unique: c.unique,
                default: dialect::default_of(d, c),
                checks: dialect::column_checks(d, c),
                references: c.references.as_ref().map(|r| SnapReference {
                    table: r.table.clone(),
                    column: r.column.clone(),
                    on_delete: r.on_delete.map(|a| a.sql().to_string()),
                }),
                kind: Some(c.kind.clone()),
            })
            .collect();
        let index = |i: &Index, unique: bool| SnapIndex {
            name: i.name.clone(),
            columns: i.columns.clone(),
            unique,
        };
        let indexes = (table.indexes.iter().map(|i| index(i, false)))
            .chain(table.unique_keys.iter().map(|i| index(i, true)))
            .collect();
        SnapTable {
            name: table.name.clone(),
            columns,
            indexes,
        }
    }

    pub fn column(&self, name: &str) -> Option<&SnapColumn> {
        self.columns.iter().find(|c| c.name == name)
    }
}

impl SnapColumn {
    /// Whether the database has the two as one column.
    fn same(&self, other: &SnapColumn) -> bool {
        let of = |c: &SnapColumn| SnapColumn {
            kind: None,
            ..c.clone()
        };
        of(self) == of(other)
    }

    /// Whether Postgres has the constraint `<table>_<column>_key` for it:
    /// not for a primary key that is `@unique` too, whose one index is the
    /// key's.
    fn has_unique_key(&self) -> bool {
        self.unique && !self.primary
    }

    /// What it holds: as its schema says, or as far as its check and its
    /// default tell.
    fn holds(&self) -> Option<ColumnKind> {
        if self.kind.is_some() {
            return self.kind.clone();
        }
        let fill = self.default.as_deref().unwrap_or_default();
        let name = quoted(&self.name);
        if (self.checks.iter()).any(|c| c.starts_with(&format!("{name} in ("))) {
            Some(ColumnKind::Enum(Vec::new()))
        } else if fill == dialect::SQLITE_NOW {
            Some(ColumnKind::Date)
        } else if fill == dialect::SQLITE_UUID {
            Some(ColumnKind::Uuid)
        } else if !self.checks.is_empty() || fill.starts_with('\'') {
            Some(ColumnKind::String)
        } else if self.ty == "integer" && !matches!(fill, "" | "0" | "1") {
            Some(ColumnKind::Int)
        } else {
            None
        }
    }

    /// Its definition in `create table` or `add column`, as
    /// [`dialect::column_definition`] writes it, with its reference when
    /// `reference`.
    pub fn definition(&self, d: &dyn Dialect, reference: bool) -> String {
        let mut parts = vec![d.quote(&self.name), self.ty.clone()];
        if !self.nullable {
            parts.push("not null".to_string());
        }
        if self.primary {
            parts.push("primary key".to_string());
        }
        if self.identity {
            parts.extend(d.identity());
        }
        if self.unique {
            parts.push("unique".to_string());
        }
        if let Some(fill) = &self.default {
            parts.push(format!("default {fill}"));
        }
        for check in &self.checks {
            parts.push(format!("check ({check})"));
        }
        if let (Some(r), true) = (&self.references, reference) {
            parts.push(format!(
                "references {} ({})",
                d.quote(&r.table),
                d.quote(&r.column)
            ));
            if let Some(action) = &r.on_delete {
                parts.push(format!("on delete {action}"));
            }
        }
        parts.join(" ")
    }
}

/// The renames the caller was told of: of tables, `(old, new)`, and of
/// columns, `(table, old, new)` with the table's new name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Renames {
    pub tables: Vec<(String, String)>,
    pub columns: Vec<(String, String, String)>,
}

impl Renames {
    /// The new name of the old table `name`.
    fn table(&self, name: &str) -> String {
        (self.tables.iter())
            .find(|(old, _)| old == name)
            .map_or(name, |(_, new)| new)
            .to_string()
    }

    /// The new name of the old column `column` of the table now `table`.
    fn column(&self, table: &str, column: &str) -> String {
        (self.columns.iter())
            .find(|(t, old, _)| t == table && old == column)
            .map_or(column, |(_, _, new)| new)
            .to_string()
    }

    /// The reference `r` of a table of `old`, by the new names: a database
    /// follows a renamed table or column in the references to it.
    fn reference(&self, old: &Snapshot, r: &SnapReference) -> SnapReference {
        let table = self.table(&r.table);
        let column = if old.table(&r.table).is_some() {
            self.column(&table, &r.column)
        } else {
            r.column.clone()
        };
        SnapReference {
            table,
            column,
            on_delete: r.on_delete.clone(),
        }
    }

    /// The column `c` of the table of `old` that is now `table`, as the
    /// database has it after the renames.
    fn moved(&self, old: &Snapshot, table: &str, c: &SnapColumn) -> SnapColumn {
        let name = self.column(table, &c.name);
        let (from, to) = (quoted(&c.name), quoted(&name));
        SnapColumn {
            checks: c.checks.iter().map(|k| k.replace(&from, &to)).collect(),
            references: (c.references.as_ref()).map(|r| self.reference(old, r)),
            name,
            ..c.clone()
        }
    }
}

/// What a schema has that its snapshot has not, and the reverse, after
/// `renames`: where a rename may hide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unmatched {
    pub dropped_tables: Vec<String>,
    pub created_tables: Vec<String>,
    /// For each table in both, by its new name: the columns gone and new.
    pub columns: Vec<(String, Vec<String>, Vec<String>)>,
}

pub fn unmatched(old: &Snapshot, new: &Snapshot, renames: &Renames) -> Unmatched {
    let mut out = Unmatched::default();
    for table in &old.tables {
        let name = renames.table(&table.name);
        let Some(now) = new.table(&name) else {
            out.dropped_tables.push(table.name.clone());
            continue;
        };
        let gone: Vec<String> = (table.columns.iter())
            .filter(|c| now.column(&renames.column(&name, &c.name)).is_none())
            .map(|c| c.name.clone())
            .collect();
        let added: Vec<String> = (now.columns.iter())
            .filter(|c| !(table.columns.iter()).any(|o| renames.column(&name, &o.name) == c.name))
            .map(|c| c.name.clone())
            .collect();
        if !gone.is_empty() || !added.is_empty() {
            out.columns.push((name, gone, added));
        }
    }
    for table in &new.tables {
        if !(old.tables.iter()).any(|o| renames.table(&o.name) == table.name) {
            out.created_tables.push(table.name.clone());
        }
    }
    out
}

/// How a schema differs from its snapshot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    pub dropped: Vec<SnapTable>,
    pub created: Vec<SnapTable>,
    /// The tables in both that changed, in the order of the schema.
    pub changed: Vec<TableDiff>,
    /// Both sides whole, and the renames between them: a key that changes
    /// is referenced by tables that may not.
    pub old: Snapshot,
    pub new: Snapshot,
    pub renames: Renames,
}

/// How a table in both differs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableDiff {
    /// Its name in the snapshot, when the schema renamed it.
    pub renamed_from: Option<String>,
    pub new: SnapTable,
    /// The table as it was, by its old names.
    pub old: SnapTable,
    pub renamed_columns: Vec<(String, String)>,
    pub added: Vec<SnapColumn>,
    pub dropped: Vec<SnapColumn>,
    /// Each changed column, as it was (under its new name) and as it is.
    pub altered: Vec<(SnapColumn, SnapColumn)>,
    pub dropped_indexes: Vec<SnapIndex>,
    pub created_indexes: Vec<SnapIndex>,
    pub renamed_indexes: Vec<(String, String)>,
}

impl TableDiff {
    fn is_empty(&self) -> bool {
        self.renamed_from.is_none()
            && self.renamed_columns.is_empty()
            && self.added.is_empty()
            && self.dropped.is_empty()
            && self.altered.is_empty()
            && self.dropped_indexes.is_empty()
            && self.created_indexes.is_empty()
            && self.renamed_indexes.is_empty()
    }

    /// The columns in both, as they were (by their old names) and as they
    /// are.
    fn kept(&self) -> impl Iterator<Item = (&SnapColumn, &SnapColumn)> {
        self.old.columns.iter().filter_map(|c| {
            let renamed = self.renamed_columns.iter().find(|(old, _)| *old == c.name);
            let now = renamed.map_or(&c.name, |(_, new)| new);
            Some((c, self.new.column(now)?))
        })
    }

    /// The old name of the column now `name`.
    fn was<'t>(&'t self, name: &'t str) -> &'t str {
        (self.renamed_columns.iter())
            .find(|(_, new)| new == name)
            .map_or(name, |(old, _)| old)
    }
}

/// A change that loses rows or values: `item` is what `--allow-loss`
/// names (`users`, `users.age`), `what` says what it loses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loss {
    pub item: String,
    pub what: String,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.dropped.is_empty() && self.created.is_empty() && self.changed.is_empty()
    }

    /// The changes that lose data: a dropped table or column, and a column
    /// whose type changes, but for a longer `varchar` or `text`. SQLite has
    /// one type for several of Hex's, so there a change between those is
    /// one too, as far as [`SnapColumn::holds`] tells.
    pub fn losses(&self) -> Vec<Loss> {
        let mut out = Vec::new();
        for table in &self.dropped {
            out.push(Loss {
                item: table.name.clone(),
                what: format!("drops the table `{}` and its rows", table.name),
            });
        }
        for t in &self.changed {
            for c in &t.dropped {
                out.push(Loss {
                    item: format!("{}.{}", t.new.name, c.name),
                    what: format!(
                        "drops the column `{}.{}` and its values",
                        t.new.name, c.name
                    ),
                });
            }
            for (old, new) in &t.altered {
                if old.ty != new.ty && !widens(&old.ty, &new.ty) {
                    out.push(Loss {
                        item: format!("{}.{}", t.new.name, new.name),
                        what: format!(
                            "changes the type of `{}.{}` from `{}` to `{}`, which may change or \
                             refuse its values",
                            t.new.name, new.name, old.ty, new.ty
                        ),
                    });
                } else if let Some((from, to)) = refused(old, new) {
                    out.push(Loss {
                        item: format!("{}.{}", t.new.name, new.name),
                        what: format!(
                            "changes the type of `{}.{}` from {from} to {to}, which cannot \
                             read every value it has",
                            t.new.name, new.name
                        ),
                    });
                }
            }
        }
        out
    }

    /// What may fail on a table with rows: a required column added to it
    /// without a default.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        for t in &self.changed {
            for c in &t.added {
                // `integer` is SQLite's, which numbers such a key itself.
                let numbered = c.identity || (c.primary && c.ty == "integer");
                if !c.nullable && c.default.is_none() && !numbered {
                    out.push(format!(
                        "the new column `{}.{}` is required and has no default, so adding it \
                         fails if the table has rows; give it `@default(...)`, make it \
                         optional, or fill it in the migration",
                        t.new.name, c.name
                    ));
                }
            }
        }
        out
    }
}

/// The type of a `Date.t` in Postgres before it had its digits, and now.
/// The values change by the microseconds that no `Date.t` read has.
const DATES: (&str, &str) = ("timestamptz", "timestamptz(3)");

/// Whether a column of type `old` keeps every value as one of type `new`:
/// a longer `varchar`, or `text`, or the dates a program reads.
fn widens(old: &str, new: &str) -> bool {
    if (old, new) == DATES {
        return true;
    }
    let length = |ty: &str| -> Option<(u64, String)> {
        let rest = ty.strip_prefix("varchar(")?;
        let (n, tail) = rest.split_once(')')?;
        Some((n.parse().ok()?, tail.to_string()))
    };
    match (length(old), length(new)) {
        (Some((a, ta)), Some((b, tb))) => b >= a && ta == tb,
        (Some((_, ta)), None) => new.strip_prefix("text").is_some_and(|tb| tb == ta),
        _ => false,
    }
}

/// What a column of the same type held and holds, when it held values it
/// cannot read any more: text that is no date, or a number that is no
/// `bool`. A variant's check refuses the others by itself.
fn refused(old: &SnapColumn, new: &SnapColumn) -> Option<(&'static str, &'static str)> {
    match (old.holds()?, new.holds()?) {
        (ColumnKind::Int, ColumnKind::Bool) => Some(("`int`", "`bool`")),
        (ColumnKind::String, ColumnKind::Date) => Some(("`string`", "`Date.t`")),
        (ColumnKind::Uuid, ColumnKind::Date) => Some(("a UUID", "`Date.t`")),
        (ColumnKind::Enum(_), ColumnKind::Date) => Some(("a variant", "`Date.t`")),
        _ => None,
    }
}

/// The type `ty` without its length and collation: `varchar` and `text`
/// are both `text`, whose values compare with each other's, and so do those
/// of `timestamptz` with and without its digits.
fn base_type(ty: &str) -> &str {
    let ty = ty.split(" collate ").next().unwrap_or(ty);
    match ty.split_once('(') {
        Some(("varchar", _)) => "text",
        Some((name, _)) => name,
        None => ty,
    }
}

/// Whether a column that goes from the type `old` to `new` has the values it
/// had, so that one that references it and has not changed yet still finds
/// them. A date may lose its microseconds.
fn same_values(old: &str, new: &str) -> bool {
    base_type(old) == base_type(new) && (old, new) != DATES
}

/// The value of the column `c`, quoted already, of the Postgres type `old`
/// as one of `new`. Between some types Postgres has no cast, and refuses
/// the statement also when the table is empty: those go through their
/// text, which only takes a value both types write the same.
fn cast(c: &str, old: &str, new: &str) -> String {
    let to = new.split(" collate ").next().unwrap_or(new);
    let number = |ty: &str| matches!(ty, "bigint" | "double precision");
    match (base_type(old), base_type(new)) {
        // As it was read: a cast would round it to the next millisecond.
        _ if (old, new) == DATES => format!("date_trunc('milliseconds', {c})::{to}"),
        ("text", _) | (_, "text") => format!("{c}::{to}"),
        (a, b) if a == b || (number(a) && number(b)) => format!("{c}::{to}"),
        ("boolean", b) if number(b) => format!("{c}::int::{to}"),
        _ => format!("{c}::text::{to}"),
    }
}

/// How `new` differs from `old`, with `renames`.
pub fn diff(old: &Snapshot, new: &Snapshot, renames: &Renames) -> Diff {
    let mut out = Diff {
        old: old.clone(),
        new: new.clone(),
        renames: renames.clone(),
        ..Diff::default()
    };
    for table in &old.tables {
        if new.table(&renames.table(&table.name)).is_none() {
            out.dropped.push(table.clone());
        }
    }
    for table in &new.tables {
        let Some(before) = (old.tables.iter()).find(|o| renames.table(&o.name) == table.name)
        else {
            out.created.push(table.clone());
            continue;
        };
        let changed = table_diff(old, before, table, renames);
        if !changed.is_empty() {
            out.changed.push(changed);
        }
    }
    out
}

fn table_diff(
    old: &Snapshot,
    before: &SnapTable,
    table: &SnapTable,
    renames: &Renames,
) -> TableDiff {
    let name = &table.name;
    let mut out = TableDiff {
        renamed_from: (before.name != *name).then(|| before.name.clone()),
        new: table.clone(),
        old: before.clone(),
        ..TableDiff::default()
    };
    // The old columns under their new names.
    let mut moved: Vec<SnapColumn> = Vec::new();
    for c in &before.columns {
        let now = renames.moved(old, name, c);
        if now.name != c.name && table.column(&now.name).is_some() {
            out.renamed_columns.push((c.name.clone(), now.name.clone()));
        }
        moved.push(now);
    }
    for c in &moved {
        match table.column(&c.name) {
            None => out.dropped.push(c.clone()),
            Some(now) if !now.same(c) => out.altered.push((c.clone(), now.clone())),
            Some(_) => {}
        }
    }
    for c in &table.columns {
        if !moved.iter().any(|o| o.name == c.name) {
            out.added.push(c.clone());
        }
    }
    // Indexes, with their old columns under the new names.
    let old_indexes: Vec<SnapIndex> = (before.indexes.iter())
        .map(|i| SnapIndex {
            columns: i.columns.iter().map(|c| renames.column(name, c)).collect(),
            ..i.clone()
        })
        .collect();
    let same = |a: &SnapIndex, b: &SnapIndex| a.columns == b.columns && a.unique == b.unique;
    let mut gone: Vec<SnapIndex> = Vec::new();
    for i in &old_indexes {
        match table.indexes.iter().find(|n| n.name == i.name) {
            Some(n) if same(i, n) => {}
            _ => gone.push(i.clone()),
        }
    }
    let mut made: Vec<SnapIndex> = Vec::new();
    for n in &table.indexes {
        match old_indexes.iter().find(|i| i.name == n.name) {
            Some(i) if same(i, n) => {}
            _ => made.push(n.clone()),
        }
    }
    // An index under another name, as after its table is renamed.
    let mut kept_gone = Vec::new();
    for i in gone {
        let taken = (old_indexes.iter()).any(|o| made.iter().any(|m| m.name == o.name));
        match made.iter().position(|m| same(&i, m)) {
            Some(k) if !taken && !table.indexes.iter().any(|n| n.name == i.name) => {
                let m = made.remove(k);
                out.renamed_indexes.push((i.name.clone(), m.name.clone()));
            }
            _ => kept_gone.push(i),
        }
    }
    out.dropped_indexes = kept_gone;
    out.created_indexes = made;
    out
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The SQL of `diff`, each statement ending with `;` and a new line.
pub fn write(d: &dyn Dialect, diff: &Diff) -> String {
    let mut w = Writer { d, out: Vec::new() };
    if d.alters_columns() {
        w.altering(diff);
    } else {
        w.rebuilding(diff);
    }
    w.out.concat()
}

/// The SQL that creates every table of `snapshot` in an empty database.
pub fn create_all(d: &dyn Dialect, snapshot: &Snapshot) -> String {
    write(
        d,
        &diff(&Snapshot::default(), snapshot, &Renames::default()),
    )
}

/// The columns of `tables` that reference a table and are not the first
/// column of an index (D185 (c)): `(table, column)`. A primary key or a
/// `@unique` column has one already.
pub fn unindexed_references(snapshot: &Snapshot) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for t in &snapshot.tables {
        for c in &t.columns {
            if c.references.is_none() || c.primary || c.unique {
                continue;
            }
            if !(t.indexes.iter()).any(|i| i.columns.first() == Some(&c.name)) {
                out.push((t.name.clone(), c.name.clone()));
            }
        }
    }
    out
}

/// The order to create `created` in: a table after those it references,
/// as far as cycles let it, each with the columns whose references name a
/// table created after it (D186). Tables not created are there already.
fn creation_order(created: &[SnapTable]) -> Vec<(usize, Vec<String>)> {
    let mut left: Vec<usize> = (0..created.len()).collect();
    let mut done: Vec<String> = Vec::new();
    let mut out = Vec::new();
    let waits = |t: &SnapTable, done: &[String], optional_too: bool| {
        t.columns.iter().any(|c| match &c.references {
            Some(r) => {
                r.table != t.name
                    && created.iter().any(|o| o.name == r.table)
                    && !done.contains(&r.table)
                    && (optional_too || !c.nullable)
            }
            None => false,
        })
    };
    while !left.is_empty() {
        let next = (left.iter().position(|&i| !waits(&created[i], &done, true)))
            .or_else(|| left.iter().position(|&i| !waits(&created[i], &done, false)))
            .unwrap_or(0);
        let i = left.remove(next);
        let t = &created[i];
        let deferred: Vec<String> = (t.columns.iter())
            .filter(|c| {
                c.references.as_ref().is_some_and(|r| {
                    r.table != t.name
                        && created.iter().any(|o| o.name == r.table)
                        && !done.contains(&r.table)
                })
            })
            .map(|c| c.name.clone())
            .collect();
        done.push(t.name.clone());
        out.push((i, deferred));
    }
    out
}

impl Diff {
    /// Whether the key that `r` names, by its new names, is there all along:
    /// the primary key before and after, of types whose values compare. A
    /// table made by this migration has its key from the start, and one
    /// outside the schema does not change.
    fn key_stays(&self, r: &SnapReference) -> bool {
        let old = (self.old.tables.iter()).find(|t| self.renames.table(&t.name) == r.table);
        let Some(old) = old else {
            return true;
        };
        let before = (old.columns.iter())
            .find(|c| self.renames.column(&r.table, &c.name) == r.column && c.primary);
        let after = (self.new.table(&r.table))
            .and_then(|t| t.column(&r.column))
            .filter(|c| c.primary);
        match (before, after) {
            (Some(a), Some(b)) => same_values(&a.ty, &b.ty),
            _ => false,
        }
    }

    /// Whether the reference of the new column `c`, if it has one, can be
    /// written with it: the key it names is there already.
    fn reference_is_ready(&self, c: &SnapColumn) -> bool {
        c.references.as_ref().is_none_or(|r| self.key_stays(r))
    }
}

/// The references that a migration of Postgres takes apart: one that
/// changes, and one whose column or key changes type or stops being the
/// key, also of a table that does not change itself. One that goes with its
/// column or its table is dropped apart when the key it names goes too.
#[derive(Default)]
struct Loose {
    /// `(table, column)` by their old names: dropped before anything else.
    dropped: Vec<(String, String)>,
    /// The table by its new name and the column, for what is there already:
    /// added after everything it names.
    added: Vec<(String, SnapColumn)>,
}

fn loose_references(diff: &Diff) -> Loose {
    let mut out = Loose::default();
    for t in &diff.old.tables {
        let name = diff.renames.table(&t.name);
        let now = diff.new.table(&name);
        for c in &t.columns {
            let after = now.and_then(|n| n.column(&diff.renames.column(&name, &c.name)));
            let has = after.filter(|a| a.references.is_some());
            let Some(r) = &c.references else {
                out.added.extend(has.map(|a| (name.clone(), a.clone())));
                continue;
            };
            let key = diff.renames.reference(&diff.old, r);
            let goes = !diff.key_stays(&key)
                || after.is_some_and(|a| {
                    a.references.as_ref() != Some(&key) || !same_values(&c.ty, &a.ty)
                });
            // A table takes a reference to itself with it.
            if goes && (now.is_some() || r.table != t.name) {
                out.dropped.push((t.name.clone(), c.name.clone()));
                out.added.extend(has.map(|a| (name.clone(), a.clone())));
            }
        }
    }
    out
}

/// The constraint `@unique` of a column makes in Postgres.
fn unique_name(table: &str, column: &str) -> String {
    format!("{table}_{column}_key")
}

/// The constraint of the checks of a column in Postgres.
fn check_name(table: &str, column: &str) -> String {
    format!("{table}_{column}_check")
}

/// `name` as Postgres keeps it, which cuts a name after 63 bytes: it does so
/// itself where a statement names a column, not where a text does.
fn kept_by_postgres(name: &str) -> &str {
    let end = (0..=name.len().min(63)).rfind(|&i| name.is_char_boundary(i));
    &name[..end.unwrap_or(0)]
}

/// What a [`Rename`] of a database's names renames.
#[derive(Clone)]
enum Named {
    Table,
    /// A constraint of the table that had this name.
    Constraint(String),
    Index,
}

struct Rename<T> {
    from: String,
    to: String,
    what: T,
}

impl<T> Rename<T> {
    fn new(from: String, to: String, what: T) -> Rename<T> {
        Rename { from, to, what }
    }
}

/// `renames` without those that change nothing, in an order where each new
/// name is free: one whose name another still has waits for it, and when
/// all wait, as two that trade names do, one steps aside first.
fn in_order<T: Clone>(d: &dyn Dialect, renames: Vec<Rename<T>>) -> Vec<Rename<T>> {
    let mut left: Vec<Rename<T>> = renames.into_iter().filter(|r| r.from != r.to).collect();
    let mut out = Vec::new();
    let mut aside = 0;
    while !left.is_empty() {
        let free = |r: &Rename<T>| !left.iter().any(|o| d.same_name(&o.from, &r.to));
        if let Some(i) = left.iter().position(free) {
            out.push(left.remove(i));
            continue;
        }
        aside += 1;
        let name = format!("__hex_old_{aside}");
        let first = &mut left[0];
        let from = std::mem::replace(&mut first.from, name.clone());
        out.push(Rename::new(from, name, first.what.clone()));
    }
    out
}

struct Writer<'d> {
    d: &'d dyn Dialect,
    out: Vec<String>,
}

impl Writer<'_> {
    fn q(&self, name: &str) -> String {
        self.d.quote(name)
    }

    fn push(&mut self, statement: String) {
        self.out.push(format!("{statement};\n"));
    }

    fn create_index(&mut self, table: &SnapTable, index: &SnapIndex) {
        let nullable = |name: &str| table.column(name).is_some_and(|c| c.nullable);
        let i = Index {
            name: index.name.clone(),
            columns: index.columns.clone(),
        };
        let text = if index.unique {
            dialect::create_unique_index(self.d, &table.name, &i)
        } else {
            dialect::create_index(self.d, &table.name, &i, &nullable)
        };
        self.out.push(text);
    }

    fn drop_index(&mut self, name: &str) {
        self.push(format!("drop index {}", self.q(name)));
    }

    fn create_table(&mut self, t: &SnapTable, deferred: &[String], name: &str) {
        let lines: Vec<String> = (t.columns.iter())
            .map(|c| format!("  {}", c.definition(self.d, !deferred.contains(&c.name))))
            .collect();
        self.out.push(format!(
            "create table {} (\n{}\n);\n",
            self.q(name),
            lines.join(",\n")
        ));
    }

    fn add_reference(&mut self, table: &str, c: &SnapColumn) {
        let Some(r) = &c.references else {
            return;
        };
        let mut text = format!(
            "alter table {} add constraint {} foreign key ({}) references {} ({})",
            self.q(table),
            self.q(&dialect::reference_name(table, &c.name)),
            self.q(&c.name),
            self.q(&r.table),
            self.q(&r.column)
        );
        if let Some(action) = &r.on_delete {
            text.push_str(&format!(" on delete {action}"));
        }
        self.push(text);
    }

    fn drop_constraint(&mut self, table: &str, name: &str) {
        self.push(format!(
            "alter table {} drop constraint {}",
            self.q(table),
            self.q(name)
        ));
    }

    /// Renames the tables of `diff`, and in Postgres with them the
    /// constraints named after a table or a column, and the indexes; then
    /// the columns. `loose` are the references dropped already.
    fn rename(&mut self, diff: &Diff, loose: &[(String, String)]) {
        let mut names: Vec<Rename<Named>> = Vec::new();
        for t in &diff.changed {
            let (from, to) = (&t.old.name, &t.new.name);
            names.push(Rename::new(from.clone(), to.clone(), Named::Table));
            if !self.d.alters_columns() {
                continue;
            }
            let mut constraint = |old: String, new: String| {
                names.push(Rename::new(old, new, Named::Constraint(from.clone())));
            };
            for (old, new) in t.kept() {
                let (a, b) = (&old.name, &new.name);
                if old.primary && new.primary {
                    constraint(format!("{from}_pkey"), format!("{to}_pkey"));
                }
                if old.has_unique_key() && new.has_unique_key() {
                    constraint(unique_name(from, a), unique_name(to, b));
                }
                let dropped = loose.iter().any(|(t, c)| t == from && c == a);
                if old.references.is_some() && !dropped {
                    constraint(
                        dialect::reference_name(from, a),
                        dialect::reference_name(to, b),
                    );
                }
                let checks = diff.renames.moved(&diff.old, to, old).checks;
                if !checks.is_empty() && checks == new.checks {
                    constraint(check_name(from, a), check_name(to, b));
                }
            }
            for (from, to) in &t.renamed_indexes {
                names.push(Rename::new(from.clone(), to.clone(), Named::Index));
            }
        }
        // Where each table is by now, for its constraints.
        let mut tables: Vec<(String, String)> = Vec::new();
        for Rename { from, to, what } in in_order(self.d, names) {
            let (from_q, to_q) = (self.q(&from), self.q(&to));
            match what {
                Named::Table => {
                    self.push(format!("alter table {from_q} rename to {to_q}"));
                    match tables.iter_mut().find(|(_, now)| *now == from) {
                        Some((_, now)) => *now = to,
                        None => tables.push((from, to)),
                    }
                }
                Named::Constraint(table) => {
                    let now = tables.iter().find(|(old, _)| *old == table);
                    let now = self.q(now.map_or(&table, |(_, now)| now));
                    self.push(format!(
                        "alter table {now} rename constraint {from_q} to {to_q}"
                    ));
                }
                Named::Index => self.push(format!("alter index {from_q} rename to {to_q}")),
            }
        }
        for t in &diff.changed {
            let mut columns: Vec<Rename<()>> = (t.renamed_columns.iter())
                .map(|(from, to)| Rename::new(from.clone(), to.clone(), ()))
                .collect();
            // A table that SQLite builds again has what it drops until then,
            // and `b` there is in the way of a column renamed to `B`.
            if !self.d.alters_columns() && needs_rebuild(t) {
                for (i, c) in t.dropped.iter().enumerate() {
                    if columns.iter().any(|r| self.d.same_name(&r.to, &c.name)) {
                        let aside = format!("__hex_gone_{i}");
                        columns.push(Rename::new(c.name.clone(), aside, ()));
                    }
                }
            }
            for Rename { from, to, .. } in in_order(self.d, columns) {
                self.push(format!(
                    "alter table {} rename column {} to {}",
                    self.q(&t.new.name),
                    self.q(&from),
                    self.q(&to)
                ));
            }
        }
    }

    fn drop_column(&mut self, table: &str, column: &str) {
        self.push(format!(
            "alter table {} drop column {}",
            self.q(table),
            self.q(column)
        ));
    }

    fn drop_tables(&mut self, diff: &Diff) {
        for t in &diff.dropped {
            self.push(format!("drop table {}", self.q(&t.name)));
        }
    }

    /// Creates the tables `diff` adds, with their indexes; gives the
    /// references Postgres adds after them.
    fn create_tables(&mut self, diff: &Diff) -> Vec<(String, SnapColumn)> {
        let mut later = Vec::new();
        for (i, mut deferred) in creation_order(&diff.created) {
            let t = &diff.created[i];
            if self.d.needs_referenced_table() {
                deferred.extend(
                    (t.columns.iter())
                        .filter(|c| !diff.reference_is_ready(c))
                        .map(|c| c.name.clone()),
                );
            } else {
                deferred.clear();
            }
            self.create_table(t, &deferred, &t.name);
            for c in &t.columns {
                if deferred.contains(&c.name) {
                    later.push((t.name.clone(), c.clone()));
                }
            }
            for index in &t.indexes {
                self.create_index(t, index);
            }
        }
        later
    }

    /// Postgres: each change in place.
    fn altering(&mut self, diff: &Diff) {
        // What goes, by its old name. References first, which hold on to
        // the keys and tables they name.
        let Loose { dropped, added } = loose_references(diff);
        for (table, c) in &dropped {
            self.drop_constraint(table, &dialect::reference_name(table, c));
        }
        for t in &diff.changed {
            for index in &t.dropped_indexes {
                self.drop_index(&index.name);
            }
        }
        for t in &diff.changed {
            let table = &t.old.name;
            for (old, new) in &t.altered {
                let c = t.was(&new.name);
                if old.has_unique_key() && !new.has_unique_key() {
                    self.drop_constraint(table, &unique_name(table, c));
                }
                if !old.checks.is_empty() && old.checks != new.checks {
                    self.drop_constraint(table, &check_name(table, c));
                }
                if old.primary && !new.primary {
                    self.drop_constraint(table, &format!("{table}_pkey"));
                }
                if old.identity && !new.identity {
                    self.push(format!(
                        "alter table {} alter column {} drop identity",
                        self.q(table),
                        self.q(c)
                    ));
                }
            }
            for c in &t.dropped {
                self.drop_column(table, &c.name);
            }
        }
        self.drop_tables(diff);
        self.rename(diff, &dropped);
        let mut later = added;
        later.extend(self.create_tables(diff));
        for t in &diff.changed {
            for c in &t.added {
                let ready = diff.reference_is_ready(c);
                self.push(format!(
                    "alter table {} add column {}",
                    self.q(&t.new.name),
                    c.definition(self.d, ready)
                ));
                if !ready {
                    later.push((t.new.name.clone(), c.clone()));
                }
            }
        }
        for t in &diff.changed {
            for (old, new) in &t.altered {
                self.alter_column(&t.new.name, old, new);
            }
        }
        // What a changed column has now.
        for t in &diff.changed {
            for (old, new) in &t.altered {
                self.add_constraints(&t.new.name, old, new);
            }
        }
        for (table, c) in later {
            self.add_reference(&table, &c);
        }
        for t in &diff.changed {
            // An index has a column that may be NULL now, or may no longer,
            // in another order.
            for index in t.new.indexes.iter().filter(|i| !i.unique) {
                let turned = (t.altered.iter()).any(|(old, new)| {
                    old.nullable != new.nullable && index.columns.contains(&new.name)
                });
                if turned && !t.created_indexes.contains(index) {
                    self.drop_index(&index.name);
                    self.create_index(&t.new, index);
                }
            }
            for index in &t.created_indexes {
                self.create_index(&t.new, index);
            }
        }
    }

    /// The type, NULL and the default of a changed column. A default of
    /// another type goes before the type changes, which Postgres would cast
    /// it to and may not be able to.
    fn alter_column(&mut self, table: &str, old: &SnapColumn, new: &SnapColumn) {
        let (table, c) = (self.q(table), self.q(&new.name));
        let retyped = old.ty != new.ty;
        if old.default.is_some() && (retyped || new.default.is_none()) {
            self.push(format!("alter table {table} alter column {c} drop default"));
        }
        if retyped {
            self.push(format!(
                "alter table {table} alter column {c} type {} using {}",
                new.ty,
                cast(&c, &old.ty, &new.ty)
            ));
        }
        if old.nullable != new.nullable {
            let set = if new.nullable { "drop" } else { "set" };
            self.push(format!(
                "alter table {table} alter column {c} {set} not null"
            ));
        }
        if let Some(fill) = &new.default {
            if retyped || old.default != new.default {
                self.push(format!(
                    "alter table {table} alter column {c} set default {fill}"
                ));
            }
        }
    }

    /// What a changed column has now and had not, but for its reference.
    fn add_constraints(&mut self, table: &str, old: &SnapColumn, new: &SnapColumn) {
        let c = &new.name;
        if new.identity && !old.identity {
            self.push(format!(
                "alter table {} alter column {} add {}",
                self.q(table),
                self.q(c),
                self.d.identity().unwrap_or_default()
            ));
            // It counts from 1, also when the table has rows: it goes on
            // after the largest number there. An empty table has none, and
            // a counter takes none below 1.
            let (table, column) = (self.q(table), self.q(c));
            self.push(format!(
                "select setval(pg_get_serial_sequence({}, {}), max({column})) from {table} \
                 having max({column}) > 0",
                dialect::string(&table),
                dialect::string(kept_by_postgres(c)),
            ));
        }
        if new.primary && !old.primary {
            self.push(format!(
                "alter table {} add primary key ({})",
                self.q(table),
                self.q(c)
            ));
        }
        if new.has_unique_key() && !old.has_unique_key() {
            self.push(format!(
                "alter table {} add constraint {} unique ({})",
                self.q(table),
                self.q(&unique_name(table, c)),
                self.q(c)
            ));
        }
        if !new.checks.is_empty() && old.checks != new.checks {
            self.push(format!(
                "alter table {} add constraint {} check ({})",
                self.q(table),
                self.q(&check_name(table, c)),
                new.checks.join(" and ")
            ));
        }
    }

    /// SQLite: a column is added or dropped in place when SQLite can, and
    /// otherwise the table is built again.
    fn rebuilding(&mut self, diff: &Diff) {
        let rebuilt: Vec<bool> = diff.changed.iter().map(needs_rebuild).collect();
        // What goes, by its old name: also the indexes of a table built
        // again, whose names another table may take before it is.
        for t in &diff.changed {
            for (from, _) in &t.renamed_indexes {
                self.drop_index(from);
            }
            for index in &t.dropped_indexes {
                self.drop_index(&index.name);
            }
        }
        for (t, rebuilt) in diff.changed.iter().zip(&rebuilt) {
            if !rebuilt {
                for c in &t.dropped {
                    self.drop_column(&t.old.name, &c.name);
                }
            }
        }
        self.drop_tables(diff);
        self.rename(diff, &[]);
        self.create_tables(diff);
        for (t, rebuilt) in diff.changed.iter().zip(&rebuilt) {
            if *rebuilt {
                self.rebuild(t);
                continue;
            }
            for c in &t.added {
                self.push(format!(
                    "alter table {} add column {}",
                    self.q(&t.new.name),
                    c.definition(self.d, true)
                ));
            }
            for (_, to) in &t.renamed_indexes {
                if let Some(index) = t.new.indexes.iter().find(|i| &i.name == to) {
                    self.create_index(&t.new, index);
                }
            }
            for index in &t.created_indexes {
                self.create_index(&t.new, index);
            }
        }
    }

    /// The table `t` built again under a new name, its rows copied, the
    /// old one dropped and the new one renamed, then its indexes, which go
    /// with the old table. What only a migration file gave the old table goes
    /// too: this file says so, since nothing else knows of it.
    fn rebuild(&mut self, t: &TableDiff) {
        let name = &t.new.name;
        let temporary = format!("__hex_new_{name}");
        let first = self.out.len();
        self.create_table(&t.new, &[], &temporary);
        self.out[first].insert_str(0, &again(name));
        let (mut into, mut values) = (Vec::new(), Vec::new());
        for c in &t.new.columns {
            let Some((old, _)) = t.kept().find(|(_, new)| new.name == c.name) else {
                continue;
            };
            let name = self.q(&c.name);
            // SQLite numbers a row whose key is NULL, so a column that
            // becomes the key would get values it never had. A text is no
            // such key, and is refused.
            let numbered = c.primary && c.ty == "integer";
            values.push(if old.nullable && numbered {
                format!("ifnull({name}, 'NULL')")
            } else {
                name.clone()
            });
            into.push(name);
        }
        // When no column stays the rows do, each with what the new columns
        // are filled with: naming one of them is enough. A required one
        // without a default refuses the rows, as in Postgres.
        if let ([], Some(c)) = (into.as_slice(), t.new.columns.first()) {
            into.push(self.q(&c.name));
            values.push(c.default.clone().unwrap_or("null".to_string()));
        }
        self.push(format!(
            "insert into {} ({}) select {} from {}",
            self.q(&temporary),
            into.join(", "),
            values.join(", "),
            self.q(name)
        ));
        self.push(format!("drop table {}", self.q(name)));
        self.push(format!(
            "alter table {} rename to {}",
            self.q(&temporary),
            self.q(name)
        ));
        for index in &t.new.indexes {
            self.create_index(&t.new, index);
        }
    }
}

/// The comment above the statements that build the table `name` again.
fn again(name: &str) -> String {
    // A line break in a name would end the comment.
    let name = name.replace(['\n', '\r'], " ");
    format!(
        "-- SQLite builds `{name}` again to change it. A trigger, an index or a column of it\n\
         -- that only a migration file has is not kept: write it here again. A view of it\n\
         -- has to be dropped before this, and made again after it.\n"
    )
}

/// Whether SQLite builds the table of `t` again: for a changed column, for
/// a column it cannot add or drop in place, and when no column stays, since
/// it cannot drop the last one.
fn needs_rebuild(t: &TableDiff) -> bool {
    let simple_drop = |c: &SnapColumn| !c.primary && !c.unique && c.references.is_none();
    // A constant default: an expression in parentheses is not one.
    let simple_add = |c: &SnapColumn| {
        let constant = c.default.as_ref().is_none_or(|d| !d.starts_with('('));
        !c.primary
            && !c.unique
            && constant
            && (c.nullable || c.default.is_some())
            && (c.references.is_none() || (c.nullable && c.default.is_none()))
    };
    !t.altered.is_empty()
        || t.kept().next().is_none()
        || !t.dropped.iter().all(simple_drop)
        || !t.added.iter().all(simple_add)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::dialect::{create_table, Postgres, Sqlite};
    use crate::query::table::{Column, ColumnKind, Literal, OnDelete, Reference};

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

    fn table() -> Table {
        Table {
            name: "orders".into(),
            columns: vec![
                Column {
                    primary: true,
                    generated: Some(Generated::Identity),
                    ..column("id", ColumnKind::Int)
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
                    max_length: Some(20),
                    unique: true,
                    nullable: true,
                    ..column("code", ColumnKind::String)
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
                name: "orders_state_idx".into(),
                columns: vec!["state".into()],
            }],
            unique_keys: vec![Index {
                name: "orders_user_id_code_key".into(),
                columns: vec!["user_id".into(), "code".into()],
            }],
        }
    }

    #[test]
    fn a_snapshot_writes_the_tables_ddl() {
        for d in [&Postgres as &dyn Dialect, &Sqlite] {
            let t = table();
            let snapshot = Snapshot::of(d, &[&t]);
            assert_eq!(create_all(d, &snapshot), create_table(d, &t));
        }
    }

    #[test]
    fn a_date_gets_the_digits_of_a_date() {
        let mut dates = table();
        dates.columns.push(Column {
            generated: Some(Generated::Now),
            ..column("at", ColumnKind::Date)
        });
        let new = Snapshot::of(&Postgres, &[&dates]);
        let mut old = new.clone();
        let at = old.tables[0].columns.last_mut().unwrap();
        at.ty = "timestamptz".into();
        let diff = diff(&old, &new, &Renames::default());
        assert!(diff.losses().is_empty() && diff.warnings().is_empty());
        assert_eq!(
            write(&Postgres, &diff),
            "alter table \"orders\" alter column \"at\" drop default;\n\
             alter table \"orders\" alter column \"at\" type timestamptz(3) \
             using date_trunc('milliseconds', \"at\")::timestamptz(3);\n\
             alter table \"orders\" alter column \"at\" set default now();\n"
        );
    }

    #[test]
    fn types_that_keep_every_value() {
        assert!(widens(
            "varchar(20) collate \"C\"",
            "varchar(40) collate \"C\""
        ));
        assert!(widens("varchar(20) collate \"C\"", "text collate \"C\""));
        assert!(!widens(
            "varchar(40) collate \"C\"",
            "varchar(20) collate \"C\""
        ));
        assert!(!widens("text collate \"C\"", "varchar(20) collate \"C\""));
        assert!(!widens("bigint", "text"));
    }
}
