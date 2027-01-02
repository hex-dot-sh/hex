//! Tables that reference each other, and schemas (stdlib §6, D140, D186,
//! T183).
//!
//! - `@Query.Table.references(team)` may name a table declared below it in
//!   the same list of items: the resolver names it after the last item,
//!   and the checker declares that type early when the derive reads it.
//!   Two tables that reference each other are a cycle, and each cycle
//!   needs an optional field, or its first row could never be inserted.
//! - `Postgres.schema("name", [table, ...])` and `Sqlite.schema` are read
//!   when checking, as `hex db` and `hex build` read them without running
//!   the program: the value of a `let` at the top of a module, with its
//!   name a literal and its tables written out, and a name used once in a
//!   package ([`SchemaInfo`]).

use std::collections::HashSet;
use std::rc::Rc;

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use super::{named_in, Checker, CtorPayload, DeclBody};
use crate::query::dialect::{self, Dialect};
use crate::query::table::{Column, ColumnKind, Generated, Table};
use crate::resolve::DefId;
use crate::types::{TyCon, Type};

/// The dialect of a schema: the driver whose `schema` wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaDialect {
    Postgres,
    Sqlite,
}

impl SchemaDialect {
    /// The function that makes a schema of it.
    pub(super) fn function(self) -> &'static str {
        match self {
            SchemaDialect::Postgres => "Postgres.schema",
            SchemaDialect::Sqlite => "Sqlite.schema",
        }
    }

    /// As messages and `snapshot.json` name it.
    pub fn name(self) -> &'static str {
        match self {
            SchemaDialect::Postgres => "Postgres",
            SchemaDialect::Sqlite => "SQLite",
        }
    }

    fn dialect(self) -> &'static dyn Dialect {
        match self {
            SchemaDialect::Postgres => &dialect::Postgres,
            SchemaDialect::Sqlite => &dialect::Sqlite,
        }
    }
}

/// A name that a table's `create table` and `create index` take in the
/// database.
struct Taken {
    name: String,
    /// What has it, as `an index` or `the unique constraint of `email``.
    what: String,
    table: String,
    span: Span,
    index: bool,
    /// Whether it is among the names of tables and indexes, and among those
    /// of constraints. The index of a unique constraint is in both.
    relation: bool,
    constraint: bool,
}

/// Whose the name `name` of a table or an index, or of a column, is in every
/// database of `dialect`: a migration that takes it is refused.
fn keeper(name: &str, column: bool, dialect: SchemaDialect) -> Option<&'static str> {
    let name = &name.to_ascii_lowercase();
    // Its two tables, and the names it uses while a migration runs.
    if name.starts_with("__hex_") || !column && (name == "hex_migrations" || name == "hex_push") {
        return Some("`hex db`");
    }
    let system = ["tableoid", "xmin", "cmin", "xmax", "cmax", "ctid"];
    match dialect {
        SchemaDialect::Postgres if column && system.contains(&name.as_str()) => Some("Postgres"),
        SchemaDialect::Sqlite if !column && name.starts_with("sqlite_") => Some("SQLite"),
        _ => None,
    }
}

/// The names that `t`, listed at `span`, takes in a database of `d` beside
/// its own. SQLite gives a constraint none.
fn names_of(t: &Table, span: Span, d: &dyn Dialect) -> Vec<Taken> {
    let taken = |name: String, what: String, (relation, constraint)| Taken {
        name,
        what,
        table: t.name.clone(),
        span,
        index: false,
        relation,
        constraint,
    };
    let mut out: Vec<Taken> = (t.indexes.iter().chain(&t.unique_keys))
        .map(|i| Taken {
            index: true,
            ..taken(i.name.clone(), "an index".into(), (true, false))
        })
        .collect();
    if !d.alters_columns() {
        return out;
    }
    for c in &t.columns {
        let mut constraint = |what: &str, suffix: &str, kinds| {
            let name = format!("{}_{}_{suffix}", t.name, c.name);
            out.push(taken(name, format!("the {what} of `{}`", c.field), kinds));
        };
        if c.unique && !c.primary {
            constraint("unique constraint", "key", (true, true));
        }
        if c.references.is_some() {
            constraint("reference", "fkey", (false, true));
        }
        if matches!(c.kind, ColumnKind::Enum(_)) {
            constraint("check", "check", (false, true));
        }
        if c.generated == Some(Generated::Identity) {
            constraint("counter", "seq", (true, false));
        }
        if c.primary {
            out.push(taken(
                format!("{}_pkey", t.name),
                "the primary key".into(),
                (true, true),
            ));
        }
    }
    out
}

/// A schema of the program (D140 point 6).
#[derive(Clone, Debug, PartialEq)]
pub struct SchemaInfo {
    /// Its name, also the folder of its migrations: `tenant`.
    pub name: String,
    pub dialect: SchemaDialect,
    /// The types of its tables, in the order written.
    pub tables: Vec<DefId>,
    /// The file that writes it.
    pub file: u32,
    /// The package of that file: `""` for the program's own, or the name a
    /// dependency is mounted as.
    pub package: String,
    /// The name, as written.
    pub span: Span,
    /// The call of `Postgres.schema` or `Sqlite.schema`, which the code
    /// generator builds as the schema's value with its migrations (T228).
    pub call: Span,
    /// How `hex_migrations` names it, `<package>/<name>` (D140 point 11),
    /// and its migrations, `0001_init` and its SQL on, in order: what
    /// `hex build` reads from `migrations/<name>/` of its package and puts
    /// in the program (D140 point 8, T228). Empty until then.
    pub key: String,
    pub migrations: Vec<(String, String)>,
}

/// Whether `name` can name a schema: lowercase letters, digits, `-` and
/// `_` (D140 point 6), as the folder of its migrations.
fn schema_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A reference of one table of a list to another (D186).
struct Edge {
    from: usize,
    to: usize,
    optional: bool,
    field: String,
    /// The type named in `@references(...)`.
    span: Span,
}

/// Where `body` names a type.
fn types_named(body: &TypeBody, out: &mut Vec<Span>) {
    let entries = |entries: &[RecordEntry], out: &mut Vec<Span>| {
        for entry in entries {
            match entry {
                RecordEntry::Field(field) => named_in(&field.ty, out),
                RecordEntry::Spread(spread) => named_in(&spread.ty, out),
            }
        }
    };
    match body {
        TypeBody::Alias(ty) => named_in(ty, out),
        TypeBody::Record(fields) => entries(fields, out),
        TypeBody::Variant(ctors) => {
            for ctor in ctors {
                match &ctor.payload {
                    None => {}
                    Some(Payload::Tuple(types)) => types.iter().for_each(|ty| named_in(ty, out)),
                    Some(Payload::Record(fields)) => entries(fields, out),
                }
            }
        }
    }
}

impl Checker<'_> {
    /// Remembers the type items of `items`, and of the modules in it, so a
    /// table above one of them reads it (D186).
    pub(super) fn note_later_types(&mut self, items: &[Item]) {
        for item in items {
            let type_item = match &item.kind {
                ItemKind::Type(type_item) => type_item,
                ItemKind::Module { items, .. } => {
                    self.note_later_types(items);
                    continue;
                }
                _ => continue,
            };
            let entry = Rc::new((type_item.clone(), item.decorators.clone()));
            for def in &type_item.defs {
                if let Some(&id) = self.res.bindings.get(&def.name.span) {
                    self.later_types.insert(id, entry.clone());
                }
            }
        }
    }

    /// The type `target` with its decorators, for a derive to read: when it
    /// is declared below the item being checked, it is declared now, with
    /// the types it names, until [`Checker::undeclare`] (D186). Their own
    /// items declare them for good, with their reports: what was worked out
    /// here knows nothing of the types and the names between them.
    pub(super) fn declared_or_later(&mut self, target: DefId) -> Option<(TypeDef, Vec<Decorator>)> {
        if let Some(found) = self.type_items.get(&target) {
            return Some(found.clone());
        }
        let item = self.later_types.get(&target).cloned()?;
        let reported = self.out.diagnostics.len();
        self.declare_early(target);
        self.out.diagnostics.truncate(reported);
        let (type_item, decorators) = &*item;
        let found = (type_item.each(decorators))
            .find(|(def, _)| self.res.bindings.get(&def.name.span) == Some(&target))
            .map(|(def, decorators)| (def.clone(), decorators.to_vec()));
        found
    }

    /// Declares the item of `target` after those of the types it names, if
    /// they are not declared yet.
    fn declare_early(&mut self, target: DefId) {
        // An item, and whether what it names was looked at.
        let mut next = vec![(target, false)];
        let mut begun = HashSet::new();
        while let Some((id, ready)) = next.pop() {
            if self.out.types.contains_key(&id) {
                continue;
            }
            let Some(item) = self.later_types.get(&id).cloned() else {
                continue;
            };
            let (type_item, decorators) = &*item;
            if ready {
                self.type_item(type_item, decorators);
                for def in &type_item.defs {
                    let Some(&id) = self.res.bindings.get(&def.name.span) else {
                        continue;
                    };
                    self.early.push(id);
                    if let Some(DeclBody::Variant(ctors)) =
                        self.out.types.get(&id).map(|decl| &decl.body)
                    {
                        let records = (ctors.iter())
                            .filter(|ctor| matches!(ctor.payload, CtorPayload::Record))
                            .map(|ctor| ctor.id);
                        self.early.extend(records);
                    }
                }
                continue;
            }
            if !begun.insert(id) {
                continue;
            }
            next.push((id, true));
            let mut names = Vec::new();
            for def in &type_item.defs {
                types_named(&def.body, &mut names);
            }
            let named = (names.iter()).filter_map(|span| self.res.uses.get(span));
            next.extend(named.map(|id| (*id, false)));
        }
    }

    /// Takes back the types declared early after the first `kept`.
    pub(super) fn undeclare(&mut self, kept: usize) {
        for id in self.early.split_off(kept) {
            let Some(decl) = self.out.types.remove(&id) else {
                continue;
            };
            if let DeclBody::Record(fields) = &decl.body {
                for field in fields {
                    if let Some(owners) = self.fields.get_mut(&field.name) {
                        owners.retain(|owner| *owner != id);
                    }
                }
            }
            self.inline_records.remove(&id);
            self.subst.transparent.remove(&TyCon::Named(id));
            self.unmark(id);
        }
    }

    /// The cycles of references among the tables of `items`, each of which
    /// needs an optional field (D186). A table that references itself is
    /// no cycle between tables, and stays allowed (D179).
    pub(super) fn reference_cycles(&mut self, items: &[Item]) {
        let mut tables: Vec<(DefId, &TypeDef)> = Vec::new();
        for item in items {
            if let ItemKind::Type(type_item) = &item.kind {
                for def in &type_item.defs {
                    if let Some(&id) = self.res.bindings.get(&def.name.span) {
                        if self.out.tables.contains_key(&id) {
                            tables.push((id, def));
                        }
                    }
                }
            }
        }
        if tables.len() < 2 {
            return;
        }
        let mut edges: Vec<Edge> = Vec::new();
        for (from, (id, def)) in tables.iter().enumerate() {
            let TypeBody::Record(entries) = &def.body else {
                continue;
            };
            for entry in entries {
                let RecordEntry::Field(field) = entry else {
                    continue;
                };
                for decorator in &field.decorators {
                    if decorator.name.last().text != "references"
                        || !self.res.attribute_uses.contains_key(&decorator.span)
                    {
                        continue;
                    }
                    let Some(ExprKind::Var(path)) = decorator
                        .args
                        .as_ref()
                        .and_then(|a| a.first())
                        .map(|a| &a.kind)
                    else {
                        continue;
                    };
                    let Some(target) = self.res.uses.get(&path.last().span) else {
                        continue;
                    };
                    let Some(to) = tables.iter().position(|(t, _)| t == target) else {
                        continue;
                    };
                    if to == from {
                        continue;
                    }
                    let optional = (self.out.tables[id].columns.iter())
                        .find(|c| c.field == field.name.text)
                        .is_some_and(|c| c.nullable);
                    edges.push(Edge {
                        from,
                        to,
                        optional,
                        field: field.name.text.clone(),
                        span: path.span,
                    });
                }
            }
        }
        // A cycle without an optional field is a cycle of required edges.
        let required: Vec<&Edge> = edges.iter().filter(|e| !e.optional).collect();
        let mut reported: Vec<usize> = Vec::new();
        for start in 0..tables.len() {
            if reported.contains(&start) {
                continue;
            }
            let Some(cycle) = cycle_from(start, &required) else {
                continue;
            };
            reported.extend(cycle.iter().map(|e| e.from));
            let names: Vec<String> = (cycle.iter())
                .map(|e| format!("`{}`", tables[e.from].1.name.text))
                .collect();
            let listed = match names.as_slice() {
                [a, b] => format!("{a} and {b}"),
                [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
                [] => String::new(),
            };
            let first = cycle[0];
            let mut diagnostic = Diagnostic::error(
                format!("the tables {listed} reference each other, and no field of the cycle is optional"),
                first.span,
            )
            .with_label(format!(
                "`{}` of `{}` references `{}`",
                first.field, tables[first.from].1.name.text, tables[first.to].1.name.text
            ));
            for edge in &cycle[1..] {
                diagnostic = diagnostic.with_secondary(
                    edge.span,
                    format!(
                        "`{}` of `{}` references `{}`",
                        edge.field, tables[edge.from].1.name.text, tables[edge.to].1.name.text
                    ),
                );
            }
            let fields: Vec<String> = cycle.iter().map(|e| format!("`{}`", e.field)).collect();
            let fields = match fields.as_slice() {
                [a, b] => format!("{a} or {b}"),
                [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
                [] => String::new(),
            };
            self.report(diagnostic.with_help(format!(
                "make {fields} optional, as `{}?: ...`: the first row of one table is inserted \
                 before the row it references exists",
                first.field
            )));
        }
    }

    /// Whether `callee` is `Postgres.schema` or `Sqlite.schema`,
    /// and which.
    pub(super) fn schema_function(&self, callee: &Expr) -> Option<SchemaDialect> {
        if self.is_stdlib(callee, "Postgres", "schema") {
            Some(SchemaDialect::Postgres)
        } else if self.is_stdlib(callee, "Sqlite", "schema") {
            Some(SchemaDialect::Sqlite)
        } else {
            None
        }
    }

    /// The tables of a schema, `[users, orders]`, the second argument of
    /// `Postgres.schema`: each one checked on its own, since their rows
    /// differ, and each a table. Gives the type of the array, an array of
    /// the first table's, which the function takes (D140 point 6).
    pub(super) fn schema_tables(&mut self, value: &Expr) -> Option<Type> {
        let ExprKind::Array(items) = &value.kind else {
            return None;
        };
        let mut first = None;
        for item in items {
            let ty = self.maybe_hinted(item, None);
            first.get_or_insert(ty);
        }
        let element = first.unwrap_or_else(|| self.subst.fresh());
        let ty = Type::Con(TyCon::Array, vec![element]);
        self.out.expr_types.insert(value.span, ty.clone());
        Some(ty)
    }

    /// Checks a call of `Postgres.schema` or `Sqlite.schema` at `span`,
    /// with its arguments, and records the schema (D140 point 6).
    /// `left_out` is the first `_` or `...` among them.
    pub(super) fn schema_call(
        &mut self,
        span: Span,
        dialect: SchemaDialect,
        args: &[&Expr],
        left_out: Option<Span>,
    ) {
        let function = dialect.function();
        let example = format!("pub let schema = {function}(\"main\", [users, orders])");
        if self.top_let != Some(span) {
            self.report(
                Diagnostic::error(
                    "a schema is the value of a `let` at the top of a module",
                    span,
                )
                .with_label("not the whole value of a module's `let`")
                .with_help(format!(
                    "write `{example}` at the top of a file: `hex db` and `hex build` read \
                         schemas without running the program"
                )),
            );
            return;
        }
        let [name_arg, tables_arg] = args else {
            // Only here are the tables looked at one by one. A call that
            // gives too few or too many is reported as any other.
            if let Some(at) = left_out {
                self.report(
                    Diagnostic::error("a schema is made with its name and its tables", at)
                        .with_label("left out")
                        .with_help(format!(
                            "write both, as in `{example}`: `hex db` reads them without running \
                             the program"
                        )),
                );
            }
            return;
        };
        let name = match &name_arg.kind {
            ExprKind::String(text) if schema_name_ok(text) => text.clone(),
            ExprKind::String(text) => {
                self.report(
                    Diagnostic::error(format!("\"{text}\" cannot name a schema"), name_arg.span)
                        .with_label("not a name of lowercase letters, digits, `-` and `_`")
                        .with_help(
                            "a schema's name is the folder of its migrations, \
                             `migrations/<name>/`: write one such as \"main\" or \"tenant\"",
                        ),
                );
                return;
            }
            _ => {
                self.report(
                    Diagnostic::error("a schema's name is written as a string", name_arg.span)
                        .with_label("not a string literal")
                        .with_help(format!(
                            "write the name itself, as in `{example}`: `hex db` reads it \
                             without running the program"
                        )),
                );
                return;
            }
        };
        let ExprKind::Array(items) = &tables_arg.kind else {
            self.report(
                Diagnostic::error("a schema's tables are written out", tables_arg.span)
                    .with_label("not an array of tables")
                    .with_help(format!(
                        "list the tables themselves, as in `{example}`: `hex db` reads them \
                         without running the program"
                    )),
            );
            return;
        };
        if items.is_empty() {
            self.report(
                Diagnostic::error(
                    format!("the schema \"{name}\" has no tables"),
                    tables_arg.span,
                )
                .with_label("an empty list")
                .with_help(format!("list its tables, as in `{example}`")),
            );
            return;
        }
        let mut tables: Vec<(DefId, Span)> = Vec::new();
        let mut ok = true;
        for item in items {
            let table = match &item.kind {
                ExprKind::Var(path) => (self.res.uses.get(&path.last().span))
                    .and_then(|id| self.out.derived_values.get(id))
                    .filter(|(_, function)| function == "tableOf")
                    .map(|(ty, _)| *ty),
                _ => None,
            };
            let Some(table) = table else {
                self.report(
                    Diagnostic::error("a schema lists tables", item.span)
                        .with_label("not the table of a type with `@deriving(Query.Table)`")
                        .with_help(
                            "write the value the derive names after the table, as `users` for \
                             `@name(\"users\") type user`",
                        ),
                );
                ok = false;
                continue;
            };
            if let Some((_, first)) = tables.iter().find(|(t, _)| *t == table) {
                self.report(
                    Diagnostic::error(
                        format!("the schema \"{name}\" lists a table twice"),
                        item.span,
                    )
                    .with_label("again")
                    .with_secondary(*first, "first here")
                    .with_help("remove one of them"),
                );
                ok = false;
                continue;
            }
            tables.push((table, item.span));
        }
        if !ok {
            return;
        }
        if !self.schema_names_once(&name, dialect, &tables) {
            return;
        }
        let package = self.package_key(self.file);
        if let Some(first) =
            (self.out.schemas.iter()).find(|s| s.name == name && s.package == package)
        {
            let first = first.span;
            self.report(
                Diagnostic::error(
                    format!("the schema \"{name}\" is named twice in this package"),
                    name_arg.span,
                )
                .with_label("a second schema of this name")
                .with_secondary(first, "the first")
                .with_help(format!(
                    "a schema's name is the folder of its migrations, `migrations/{name}/`: \
                     give each schema of a package its own"
                )),
            );
            return;
        }
        self.out.schemas.push(SchemaInfo {
            name,
            dialect,
            tables: tables.into_iter().map(|(t, _)| t).collect(),
            file: self.file,
            package,
            span: name_arg.span,
            call: span,
            key: String::new(),
            migrations: Vec::new(),
        });
    }

    /// Whether the tables of the schema `name` have names of their own, and
    /// so do their indexes, which a database keeps one of per schema (D187
    /// point 2), and their constraints. Postgres names a constraint after
    /// its table and column, which two may share (`a.b_c` and `a_b.c`): it
    /// then gives the second another name, which no migration would find.
    fn schema_names_once(
        &mut self,
        name: &str,
        dialect: SchemaDialect,
        tables: &[(DefId, Span)],
    ) -> bool {
        let d = dialect.dialect();
        let mut listed: Vec<(&Table, Span)> = Vec::new();
        let mut reports = Vec::new();
        for (table, span) in tables {
            let Some(t) = self.out.tables.get(table) else {
                continue;
            };
            if let Some((_, first)) = listed.iter().find(|(o, _)| d.same_name(&o.name, &t.name)) {
                reports.push(
                    Diagnostic::error(
                        format!("the schema \"{name}\" has two tables named \"{}\"", t.name),
                        *span,
                    )
                    .with_label("a second table of that name")
                    .with_secondary(*first, "the first")
                    .with_help("give one of them another name with `@name(\"...\")`"),
                );
                continue;
            }
            let kept = |what: &str, name: &str, column: bool, help: &str| {
                let by = keeper(name, column, dialect)?;
                let message = format!("the name \"{name}\" of {what} is {by}'s own");
                Some(
                    Diagnostic::error(message, *span)
                        .with_label("this table")
                        .with_help(help),
                )
            };
            let help = "give the table another with `@name(\"...\")`";
            reports.extend(kept("a table", &t.name, false, help));
            for i in t.indexes.iter().chain(&t.unique_keys) {
                let help = "write another as the last argument of `@index` or `@unique`";
                reports.extend(kept("an index", &i.name, false, help));
            }
            for c in &t.columns {
                let help = "give the column another with `@column(\"...\")`";
                reports.extend(kept("a column", &c.name, true, help));
            }
            // Two of one name are an error of the derive; a database may
            // take more names for one.
            for (i, c) in t.columns.iter().enumerate() {
                let same = |o: &&Column| o.name != c.name && d.same_name(&o.name, &c.name);
                if let Some(other) = t.columns[..i].iter().find(same) {
                    reports.push(
                        Diagnostic::error(
                            format!(
                                "`{}` and `{}` of \"{}\" are one column in {}",
                                other.field,
                                c.field,
                                t.name,
                                dialect.name()
                            ),
                            *span,
                        )
                        .with_label(format!("\"{}\" and \"{}\"", other.name, c.name))
                        .with_help("name one of them with `@column(\"...\")`"),
                    );
                }
            }
            listed.push((t, *span));
        }
        let mut seen: Vec<Taken> = (listed.iter())
            .map(|(t, span)| Taken {
                name: t.name.clone(),
                what: "the table".into(),
                table: t.name.clone(),
                span: *span,
                index: false,
                relation: true,
                constraint: false,
            })
            .collect();
        for (t, span) in &listed {
            for taken in names_of(t, *span, d) {
                let clash = seen.iter().find(|o| {
                    d.same_name(&o.name, &taken.name)
                        && (o.relation && taken.relation || o.constraint && taken.constraint)
                });
                if let Some(first) = clash {
                    reports.push(clash_report(&taken, first));
                    continue;
                }
                seen.push(taken);
            }
        }
        let ok = reports.is_empty();
        for report in reports {
            self.report(report);
        }
        ok
    }

    /// Why a schema of one dialect is not one of another, as `Query.migrate`
    /// takes a database and a schema of one dialect (T228): the help names
    /// the database the schema migrates.
    pub(super) fn schema_help(&mut self, expected: &Type, found: &Type) -> Option<String> {
        let [expected, found] = self.show(&[expected, found]).try_into().ok()?;
        let driver = |shown: &str| {
            let inner = shown
                .strip_prefix("Query.schema<")?
                .strip_suffix(".dialect>")?;
            ["Postgres", "Sqlite"]
                .contains(&inner)
                .then(|| inner.to_string())
        };
        let (wanted, given) = (driver(&expected)?, driver(&found)?);
        Some(format!(
            "a schema of `{given}.schema` migrates a `{given}.t`: run it on a database from \
             `{given}.connect`, or write the schema with `{wanted}.schema` for a `{wanted}.t`"
        ))
    }

    /// The package of `file`: `""` for the program's own files, or the
    /// name its dependency is mounted as.
    pub(super) fn package_key(&self, file: u32) -> String {
        match self.res.files.iter().find(|f| f.id == file) {
            Some(loaded) if loaded.path.len() > 1 => loaded.path[0].clone(),
            _ => String::new(),
        }
    }
}

/// The report of `taken`, whose name `first` has.
fn clash_report(taken: &Taken, first: &Taken) -> Diagnostic {
    let (name, table, other) = (&taken.name, &taken.table, &first.table);
    let message = if taken.index && first.index {
        format!("the index \"{name}\" of \"{table}\" has the name of one of \"{other}\"")
    } else if first.what == "the table" {
        format!(
            "{} in \"{table}\" has the name of a table, \"{name}\"",
            taken.what
        )
    } else {
        format!(
            "{} in \"{table}\" and {} in \"{other}\" are both named \"{name}\"",
            taken.what, first.what
        )
    };
    let help = if taken.index {
        "an index's name is used once in a database: write another as the last argument of \
         `@index` or `@unique`"
    } else if first.index {
        "the database makes this name from the table and the column: write another for the \
         index, as the last argument of `@index` or `@unique`"
    } else {
        "Postgres makes this name from the table and the column: name one of the tables with \
         `@name(\"...\")`, or one of the columns with `@column(\"...\")`"
    };
    let report = Diagnostic::error(message, taken.span)
        .with_label(if taken.index {
            "an index of this table"
        } else {
            "in this table"
        })
        .with_help(help);
    if taken.span == first.span {
        return report;
    }
    let label = if taken.index && first.index {
        "the table with the first"
    } else {
        "the first"
    };
    report.with_secondary(first.span, label)
}

/// A cycle of `edges` through `start`, in order, if there is one.
fn cycle_from<'e>(start: usize, edges: &[&'e Edge]) -> Option<Vec<&'e Edge>> {
    // A depth-first walk that remembers its path.
    fn walk<'e>(
        at: usize,
        start: usize,
        edges: &[&'e Edge],
        path: &mut Vec<&'e Edge>,
        seen: &mut Vec<usize>,
    ) -> bool {
        for edge in edges.iter().filter(|e| e.from == at) {
            path.push(edge);
            if edge.to == start {
                return true;
            }
            if !seen.contains(&edge.to) {
                seen.push(edge.to);
                if walk(edge.to, start, edges, path, seen) {
                    return true;
                }
            }
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    let mut seen = vec![start];
    walk(start, start, edges, &mut path, &mut seen).then_some(path)
}
