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

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use super::Checker;
use crate::resolve::DefId;
use crate::types::{TyCon, Type};

/// The dialect of a schema: the driver whose `schema` wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaDialect {
    Postgres,
    Sqlite,
    /// `Turso.schema` (T247): SQLite's SQL, migrations and snapshot, on
    /// Turso (D201).
    Turso,
}

impl SchemaDialect {
    /// As messages and `snapshot.json` name it.
    pub fn name(self) -> &'static str {
        match self {
            SchemaDialect::Postgres => "Postgres",
            SchemaDialect::Sqlite => "SQLite",
            SchemaDialect::Turso => "Turso",
        }
    }

    /// Whether its SQL is SQLite's: `Sqlite.schema` and `Turso.schema`.
    pub fn is_sqlite(self) -> bool {
        matches!(self, SchemaDialect::Sqlite | SchemaDialect::Turso)
    }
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

impl Checker<'_> {
    /// Remembers the type items of `items`, so a table above one of them
    /// reads it (D186).
    pub(super) fn note_later_types(&mut self, items: &[Item]) {
        for item in items {
            let ItemKind::Type(type_item) = &item.kind else {
                continue;
            };
            if type_item.each(&item.decorators).all(|(_, d)| d.is_empty()) {
                continue;
            }
            for def in &type_item.defs {
                if let Some(&id) = self.res.bindings.get(&def.name.span) {
                    let entry = (type_item.clone(), item.decorators.clone());
                    self.later_types.insert(id, entry);
                }
            }
        }
    }

    /// The type `target`, declared below the item being checked, declared
    /// now so a derive can read it; its own item declares it again, with
    /// its reports (D186).
    pub(super) fn declare_later(&mut self, target: DefId) -> Option<(TypeDef, Vec<Decorator>)> {
        let (type_item, decorators) = self.later_types.get(&target).cloned()?;
        let reported = self.out.diagnostics.len();
        self.type_item(&type_item, &decorators);
        self.out.diagnostics.truncate(reported);
        for (def, decorators) in type_item.each(&decorators) {
            if let Some(&id) = self.res.bindings.get(&def.name.span) {
                let entry = (def.clone(), decorators.to_vec());
                self.type_items.insert(id, entry);
            }
        }
        self.type_items.get(&target).cloned()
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

    /// Whether `callee` is `Postgres.schema`, `Sqlite.schema` or
    /// `Turso.schema`, and which.
    pub(super) fn schema_function(&self, callee: &Expr) -> Option<SchemaDialect> {
        if self.is_stdlib(callee, "Postgres", "schema") {
            Some(SchemaDialect::Postgres)
        } else if self.is_stdlib(callee, "Sqlite", "schema") {
            Some(SchemaDialect::Sqlite)
        } else if self.is_stdlib(callee, "Turso", "schema") {
            Some(SchemaDialect::Turso)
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
    pub(super) fn schema_call(&mut self, span: Span, dialect: SchemaDialect, args: &[&Expr]) {
        let function = match dialect {
            SchemaDialect::Postgres => "Postgres.schema",
            SchemaDialect::Sqlite => "Sqlite.schema",
            SchemaDialect::Turso => "Turso.schema",
        };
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
        if !self.schema_names_once(&name, &tables) {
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
    /// point 2).
    fn schema_names_once(&mut self, name: &str, tables: &[(DefId, Span)]) -> bool {
        let mut seen_tables: Vec<(&str, Span)> = Vec::new();
        let mut seen_indexes: Vec<(&str, &str, Span)> = Vec::new();
        let mut reports = Vec::new();
        for (table, span) in tables {
            let Some(t) = self.out.tables.get(table) else {
                continue;
            };
            if let Some((_, first)) = seen_tables.iter().find(|(n, _)| *n == t.name) {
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
            seen_tables.push((&t.name, *span));
            for index in t.indexes.iter().chain(&t.unique_keys) {
                if let Some((_, other, first)) =
                    seen_indexes.iter().find(|(n, _, _)| *n == index.name)
                {
                    reports.push(
                        Diagnostic::error(
                            format!(
                                "the index \"{}\" of \"{}\" has the name of one of \"{other}\"",
                                index.name, t.name
                            ),
                            *span,
                        )
                        .with_label("an index of this table")
                        .with_secondary(*first, "the table with the first")
                        .with_help(
                            "an index's name is used once in a database: write another as the \
                             last argument of `@index` or `@unique`",
                        ),
                    );
                    continue;
                }
                seen_indexes.push((&index.name, &t.name, *span));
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
            ["Postgres", "Sqlite", "Turso"]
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
