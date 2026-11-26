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
//! - [`write`] gives the statements. Postgres changes a column in place
//!   and names each constraint as it names an inline one
//!   (`<table>_<column>_key`, `_fkey`, `_check`, `<table>_pkey`), renaming
//!   them with their table or column so a later migration finds them.
//!   SQLite has no `alter column`: a table whose columns change is built
//!   again and its rows copied, which the runner does with foreign keys off
//!   and checks before committing, as SQLite's documentation says.
//! - Tables are created referenced first; in Postgres a reference to a
//!   table created later in the same migration, which only a cycle needs
//!   (D186), is added after both, and a table dropped with others drops its
//!   references to them first.

use super::dialect::{self, Dialect};
use super::table::{Generated, Index, Table};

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
    /// The tables of the schema, for the order of references.
    pub tables: Vec<String>,
}

/// How a table in both differs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableDiff {
    /// Its name in the snapshot, when the schema renamed it.
    pub renamed_from: Option<String>,
    pub new: SnapTable,
    /// The columns as they were, by their old names.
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
    /// whose type changes, but for a longer `varchar` or `text`.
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
                if !c.nullable && c.default.is_none() && !c.identity {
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

/// Whether a column of type `old` keeps every value as one of type `new`:
/// a longer `varchar`, or `text`.
fn widens(old: &str, new: &str) -> bool {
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

/// How `new` differs from `old`, with `renames`.
pub fn diff(old: &Snapshot, new: &Snapshot, renames: &Renames) -> Diff {
    let mut out = Diff {
        tables: new.tables.iter().map(|t| t.name.clone()).collect(),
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
        let changed = table_diff(d_old(before, renames, old), table, renames);
        if !changed.is_empty() {
            out.changed.push(changed);
        }
    }
    out
}

/// `before`, with the names of the tables and columns its references name
/// changed as `renames` say: a database follows a renamed table or column
/// in the references to it.
fn d_old(before: &SnapTable, renames: &Renames, old: &Snapshot) -> SnapTable {
    let mut table = before.clone();
    for c in &mut table.columns {
        if let Some(r) = &mut c.references {
            let target = renames.table(&r.table);
            if old.table(&r.table).is_some() {
                r.column = renames.column(&target, &r.column);
            }
            r.table = target;
        }
    }
    table
}

fn table_diff(before: SnapTable, table: &SnapTable, renames: &Renames) -> TableDiff {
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
        let now = renames.column(name, &c.name);
        if now != c.name && table.column(&now).is_some() {
            out.renamed_columns.push((c.name.clone(), now.clone()));
        }
        let mut c2 = c.clone();
        if now != c.name {
            let (from, to) = (quoted(&c.name), quoted(&now));
            c2.checks = c2.checks.iter().map(|k| k.replace(&from, &to)).collect();
            c2.name = now;
        }
        moved.push(c2);
    }
    for c in &moved {
        match table.column(&c.name) {
            None => out.dropped.push(c.clone()),
            Some(now) if now != c => out.altered.push((c.clone(), now.clone())),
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

    fn create_index(&mut self, table: &str, index: &SnapIndex) {
        let i = Index {
            name: index.name.clone(),
            columns: index.columns.clone(),
        };
        let text = if index.unique {
            dialect::create_unique_index(self.d, table, &i)
        } else {
            dialect::create_index(self.d, table, &i)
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

    fn rename_constraint(&mut self, table: &str, from: &str, to: &str) {
        if from != to {
            self.push(format!(
                "alter table {} rename constraint {} to {}",
                self.q(table),
                self.q(from),
                self.q(to)
            ));
        }
    }

    /// The constraints Postgres named after the table `from` and the
    /// column `column` (`<table>_<column>_key`), renamed for `to` and
    /// `now`, on the table now named `table`.
    fn rename_column_constraints(
        &mut self,
        table: &str,
        (from, to): (&str, &str),
        c: &SnapColumn,
        now: &str,
    ) {
        if c.unique {
            self.rename_constraint(
                table,
                &format!("{from}_{}_key", c.name),
                &format!("{to}_{now}_key"),
            );
        }
        if c.references.is_some() {
            self.rename_constraint(
                table,
                &dialect::reference_name(from, &c.name),
                &dialect::reference_name(to, now),
            );
        }
        if !c.checks.is_empty() {
            self.rename_constraint(
                table,
                &format!("{from}_{}_check", c.name),
                &format!("{to}_{now}_check"),
            );
        }
    }

    fn rename_tables(&mut self, diff: &Diff) {
        for t in &diff.changed {
            if let Some(from) = &t.renamed_from {
                self.push(format!(
                    "alter table {} rename to {}",
                    self.q(from),
                    self.q(&t.new.name)
                ));
                if self.d.alters_columns() {
                    if t.old.columns.iter().any(|c| c.primary) {
                        self.rename_constraint(
                            &t.new.name,
                            &format!("{from}_pkey"),
                            &format!("{}_pkey", t.new.name),
                        );
                    }
                    for c in &t.old.columns {
                        self.rename_column_constraints(
                            &t.new.name,
                            (from, &t.new.name),
                            c,
                            &c.name,
                        );
                    }
                }
            }
        }
    }

    fn rename_columns(&mut self, diff: &Diff) {
        for t in &diff.changed {
            let table = &t.new.name;
            for (from, to) in &t.renamed_columns {
                self.push(format!(
                    "alter table {} rename column {} to {}",
                    self.q(table),
                    self.q(from),
                    self.q(to)
                ));
                if self.d.alters_columns() {
                    if let Some(c) = t.old.column(from) {
                        self.rename_column_constraints(table, (table, table), c, to);
                    }
                }
            }
        }
    }

    /// The tables `diff` drops: in Postgres, the references among them go
    /// first, so a cycle can be dropped (D186).
    fn drop_tables(&mut self, diff: &Diff) {
        if self.d.alters_columns() {
            for t in &diff.dropped {
                for c in &t.columns {
                    let Some(r) = &c.references else {
                        continue;
                    };
                    if r.table != t.name && diff.dropped.iter().any(|o| o.name == r.table) {
                        self.drop_constraint(&t.name, &dialect::reference_name(&t.name, &c.name));
                    }
                }
            }
        }
        for t in &diff.dropped {
            self.push(format!("drop table {}", self.q(&t.name)));
        }
    }

    /// Creates the tables `diff` adds, with their indexes; gives the
    /// references Postgres adds after them.
    fn create_tables(&mut self, diff: &Diff) -> Vec<(String, SnapColumn)> {
        let mut later = Vec::new();
        for (i, deferred) in creation_order(&diff.created) {
            let t = &diff.created[i];
            let deferred = if self.d.needs_referenced_table() {
                deferred
            } else {
                Vec::new()
            };
            self.create_table(t, &deferred, &t.name);
            for c in &t.columns {
                if deferred.contains(&c.name) {
                    later.push((t.name.clone(), c.clone()));
                }
            }
            for index in &t.indexes {
                self.create_index(&t.name, index);
            }
        }
        later
    }

    /// Postgres: each change in place.
    fn altering(&mut self, diff: &Diff) {
        self.rename_tables(diff);
        self.rename_columns(diff);
        for t in &diff.changed {
            for (from, to) in &t.renamed_indexes {
                self.push(format!(
                    "alter index {} rename to {}",
                    self.q(from),
                    self.q(to)
                ));
            }
            for index in &t.dropped_indexes {
                self.drop_index(&index.name);
            }
        }
        // What a changed column no longer has.
        for t in &diff.changed {
            let table = &t.new.name;
            for (old, new) in &t.altered {
                let c = &new.name;
                if old.references.is_some() && old.references != new.references {
                    self.drop_constraint(table, &dialect::reference_name(table, c));
                }
                if old.unique && !new.unique {
                    self.drop_constraint(table, &format!("{table}_{c}_key"));
                }
                if !old.checks.is_empty() && old.checks != new.checks {
                    self.drop_constraint(table, &format!("{table}_{c}_check"));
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
                self.push(format!(
                    "alter table {} drop column {}",
                    self.q(table),
                    self.q(&c.name)
                ));
            }
        }
        self.drop_tables(diff);
        let mut later = self.create_tables(diff);
        for t in &diff.changed {
            for c in &t.added {
                self.push(format!(
                    "alter table {} add column {}",
                    self.q(&t.new.name),
                    c.definition(self.d, true)
                ));
            }
        }
        // The type, NULL and the default.
        for t in &diff.changed {
            let table = self.q(&t.new.name);
            for (old, new) in &t.altered {
                let c = self.q(&new.name);
                if old.ty != new.ty {
                    let cast = new.ty.split(" collate ").next().unwrap_or(&new.ty);
                    self.push(format!(
                        "alter table {table} alter column {c} type {} using {c}::{cast}",
                        new.ty
                    ));
                }
                if old.nullable != new.nullable {
                    let set = if new.nullable { "drop" } else { "set" };
                    self.push(format!(
                        "alter table {table} alter column {c} {set} not null"
                    ));
                }
                if old.default != new.default {
                    match &new.default {
                        Some(fill) => self.push(format!(
                            "alter table {table} alter column {c} set default {fill}"
                        )),
                        None => {
                            self.push(format!("alter table {table} alter column {c} drop default"))
                        }
                    }
                }
            }
        }
        // What a changed column has now.
        for t in &diff.changed {
            let table = &t.new.name;
            for (old, new) in &t.altered {
                let c = &new.name;
                if new.identity && !old.identity {
                    self.push(format!(
                        "alter table {} alter column {} add {}",
                        self.q(table),
                        self.q(c),
                        self.d.identity().unwrap_or_default()
                    ));
                }
                if new.primary && !old.primary {
                    self.push(format!(
                        "alter table {} add primary key ({})",
                        self.q(table),
                        self.q(c)
                    ));
                }
                if new.unique && !old.unique {
                    self.push(format!(
                        "alter table {} add constraint {} unique ({})",
                        self.q(table),
                        self.q(&format!("{table}_{c}_key")),
                        self.q(c)
                    ));
                }
                if !new.checks.is_empty() && old.checks != new.checks {
                    self.push(format!(
                        "alter table {} add constraint {} check ({})",
                        self.q(table),
                        self.q(&format!("{table}_{c}_check")),
                        new.checks.join(" and ")
                    ));
                }
                if new.references.is_some() && old.references != new.references {
                    later.push((table.clone(), new.clone()));
                }
            }
        }
        for (table, c) in later {
            self.add_reference(&table, &c);
        }
        for t in &diff.changed {
            for index in &t.created_indexes {
                self.create_index(&t.new.name, index);
            }
        }
    }

    /// SQLite: a column is added or dropped in place when SQLite can, and
    /// otherwise the table is built again.
    fn rebuilding(&mut self, diff: &Diff) {
        let rebuilt: Vec<bool> = diff.changed.iter().map(needs_rebuild).collect();
        self.rename_tables(diff);
        self.rename_columns(diff);
        for (t, rebuilt) in diff.changed.iter().zip(&rebuilt) {
            if *rebuilt {
                continue;
            }
            for (from, _) in &t.renamed_indexes {
                self.drop_index(from);
            }
            for index in &t.dropped_indexes {
                self.drop_index(&index.name);
            }
            for c in &t.dropped {
                self.push(format!(
                    "alter table {} drop column {}",
                    self.q(&t.new.name),
                    self.q(&c.name)
                ));
            }
        }
        self.drop_tables(diff);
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
                    self.create_index(&t.new.name, index);
                }
            }
            for index in &t.created_indexes {
                self.create_index(&t.new.name, index);
            }
        }
    }

    /// The table `t` built again under a new name, its rows copied, the
    /// old one dropped and the new one renamed, then its indexes, which go
    /// with the old table.
    fn rebuild(&mut self, t: &TableDiff) {
        let name = &t.new.name;
        let temporary = format!("__hex_new_{name}");
        self.create_table(&t.new, &[], &temporary);
        let kept: Vec<String> = (t.new.columns.iter())
            .filter(|c| !t.added.iter().any(|a| a.name == c.name))
            .map(|c| self.q(&c.name))
            .collect();
        if !kept.is_empty() {
            let list = kept.join(", ");
            self.push(format!(
                "insert into {} ({list}) select {list} from {}",
                self.q(&temporary),
                self.q(name)
            ));
        }
        self.push(format!("drop table {}", self.q(name)));
        self.push(format!(
            "alter table {} rename to {}",
            self.q(&temporary),
            self.q(name)
        ));
        for index in &t.new.indexes {
            self.create_index(name, index);
        }
    }
}

/// Whether SQLite builds the table of `t` again: for a changed column, and
/// for a column it cannot add or drop in place.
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
    !t.altered.is_empty() || !t.dropped.iter().all(simple_drop) || !t.added.iter().all(simple_add)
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
