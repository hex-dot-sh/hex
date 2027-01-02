//! `hex db`: the migrations of a package's schemas (T183; D102, D140
//! points 6, 7 and 11).
//!
//! A schema is `Postgres.schema("name", [tables])` or `Sqlite.schema` at
//! the top of a module of the package. Its migrations are numbered SQL
//! files in `migrations/<name>/`, beside `snapshot.json`, the tables they
//! add up to.
//!
//! - `generate` compares each schema with its snapshot
//!   (`hex_types::query::migrate`) and writes the next file and the new
//!   snapshot. A table or column gone beside a new one may be a rename,
//!   which is asked in a terminal or given with `--rename old=new`; a
//!   change that loses data is asked too, or given with `--allow-loss`.
//!   Without a terminal, neither is assumed (D189). `--check` writes
//!   nothing and fails when a schema changed without a migration.
//!   `--name <label>` gives the file its label (`0003_<label>.sql`)
//!   instead of the one made from the first change; with several schemas
//!   changed in one run each file takes it, in its own folder (D189 (d),
//!   T242).
//! - `migrate` runs the files a database has not run, each in a
//!   transaction with the row that records it in `hex_migrations`, under
//!   `<package>/<name>`, as `Query.migrate` does in a program (T228): the
//!   history is read again inside that transaction, under a lock (in
//!   Postgres `pg_advisory_xact_lock`, in SQLite `begin immediate`), so a
//!   file that another run recorded meanwhile is not run again (D190).
//! - `push` makes a development database match the schema without files,
//!   from the tables it pushed last (kept in `hex_push`), or from the
//!   snapshot when the database ran every migration.
//!
//! The database is reached through a small Hex program that `hex db`
//! writes and builds once per dialect in `target/db/`, on the drivers of
//! `hex/postgres` and `hex/sqlite` ([`RUNNER`]).

use std::io::{BufRead, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use hex_codegen::backend::Opt;
use hex_syntax::{Diagnostic, SourceFile};
use hex_types::check::{SchemaDialect, SchemaInfo};
use hex_types::query::dialect::{self, Dialect, Postgres, Sqlite};
use hex_types::query::migrate::{
    self, Diff, Renames, SnapColumn, SnapIndex, SnapReference, SnapTable, Snapshot,
};
use hex_types::{check, resolve_modules, Checked, DefId, Modules, PackageLoader, Resolution};
use serde_json::{json, Value};

use crate::build;
use crate::cli::{self, FAILED};
use crate::package;

const USAGE: &str = "hex db generate [<schema>] [--check] [--name <label>] \
                     [--rename <old>=<new>] [--allow-loss <item>]\n       hex db migrate [<schema>] [--url <url>]\n       \
                     hex db push [<schema>] [--url <url>] [--rename <old>=<new>] \
                     [--allow-loss <item>]";

pub const HELP: &str = "\
hex db - the migrations of the package's schemas

Usage:
  hex db generate [<schema>] [--check] [--name <label>] [--rename <old>=<new>]
                  [--allow-loss <item>]
  hex db migrate [<schema>] [--url <url>]
  hex db push [<schema>] [--url <url>] [--rename <old>=<new>] [--allow-loss <item>]

A schema is `Postgres.schema(\"name\", [tables])` or `Sqlite.schema` at the
top of a module of the package. Its migrations are numbered SQL files in
`migrations/<name>/`, beside `snapshot.json`, the tables they add up to;
commit them all. A file may be edited by hand, for instance to fill a
table.

generate  Compares each schema, or the one named, with its snapshot and
          writes the next migration. A table or column that is gone beside
          a new one may be a rename: in a terminal you are asked, and
          `--rename old=new` says so (`users=accounts`, or
          `users.email=users.mail` for a column). A change that loses data
          (a dropped table or column, a column of another type) is asked
          too, or accepted with `--allow-loss users` or
          `--allow-loss users.age`. Without a terminal neither is assumed.
          It warns of a table in no schema, and of a column that
          references a table without an index.
          --check   Write nothing; fail when a schema changed and no
                    migration says so
          --name    The label of the file, `0003_<label>.sql`, in lowercase
                    letters, digits, `-` and `_`, as `--name add_bio`.
                    Without it the label is made from the first change.
                    When several schemas change in one run each file
                    takes it, in its own folder.
migrate   Runs the migrations a database has not run yet, in order, each in
          a transaction, and records them in its table `hex_migrations` as
          `<package>/<schema>`. Running it again does nothing, and so does
          a migration another run or a program's `Query.migrate` ran
          meanwhile.
push      Makes a development database match the schema without writing
          files, and records what it pushed in `hex_push`.

The URL is `--url`, or `DATABASE_URL`: `postgres://user:password@host/db`
for a Postgres schema, `sqlite:app.db` or `file:app.db` for SQLite. It is
never written in `hex.toml`. `<schema>` may be left out when the package
has one. The database is reached through a program that `hex db` builds
in `target/db/`.
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let options = match Options::parse(args) {
        Ok(options) => options,
        Err(message) => return cli::usage_error("db", &message, USAGE),
    };
    match options.command.as_str() {
        "generate" | "migrate" | "push" => {}
        "" => return cli::usage_error("db", "give a command: generate, migrate or push", USAGE),
        other => {
            return cli::usage_error(
                "db",
                &format!("unknown command `{other}`; the commands are generate, migrate and push"),
                USAGE,
            )
        }
    }
    let package = match load(Path::new(".")) {
        Ok(package) => package,
        Err(status) => return ExitCode::from(status),
    };
    let done = match options.command.as_str() {
        "generate" => generate(&package, &options),
        "migrate" => migrate_command(&package, &options),
        _ => push(&package, &options),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(message)) => cli::usage_error("db", &message, USAGE),
        Err(Failure::Failed(message)) => {
            if !message.is_empty() {
                eprintln!("hex db: {message}");
            }
            ExitCode::from(FAILED)
        }
    }
}

enum Failure {
    /// A wrong command line.
    Usage(String),
    /// What could not be done; empty when it was printed already.
    Failed(String),
}

fn failed(message: impl Into<String>) -> Failure {
    Failure::Failed(message.into())
}

/// The command line of `hex db`.
#[derive(Debug, Default)]
struct Options {
    command: String,
    schema: Option<String>,
    check: bool,
    /// `--name`: the label of the file `generate` writes.
    name: Option<String>,
    url: Option<String>,
    renames: Vec<(String, String)>,
    allowed: Vec<String>,
}

impl Options {
    fn parse(args: &[String]) -> Result<Options, String> {
        let mut options = Options::default();
        let mut rest = args.iter();
        let value = |name: &str, next: Option<&String>, example: &str| match next {
            Some(v) if !v.starts_with("--") => Ok(v.clone()),
            _ => Err(format!("`{name}` needs a value, as in `{name} {example}`")),
        };
        while let Some(arg) = rest.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((flag, v)) if flag.starts_with("--") => (flag, Some(v.to_string())),
                _ => (arg.as_str(), None),
            };
            match flag {
                "--check" if inline.is_none() => options.check = true,
                "--name" => {
                    let v = match inline {
                        Some(v) => v,
                        None => value("--name", rest.next(), "add_bio")?,
                    };
                    if !label_ok(&v) {
                        return Err(format!(
                            "`--name {v}` is not a label: write lowercase letters, digits, `-` \
                             and `_`, as `--name add_bio`"
                        ));
                    }
                    options.name = Some(v);
                }
                "--url" => {
                    let v = match inline {
                        Some(v) => v,
                        None => value("--url", rest.next(), "postgres://localhost/app")?,
                    };
                    options.url = Some(v);
                }
                "--rename" => {
                    let v = match inline {
                        Some(v) => v,
                        None => value("--rename", rest.next(), "users=accounts")?,
                    };
                    let Some((old, new)) = v.split_once('=') else {
                        return Err(format!(
                            "`--rename {v}` names no new name; write `--rename old=new`, as \
                             `--rename users=accounts` or `--rename users.email=users.mail`"
                        ));
                    };
                    options.renames.push((old.to_string(), new.to_string()));
                }
                "--allow-loss" => {
                    let v = match inline {
                        Some(v) => v,
                        None => value("--allow-loss", rest.next(), "users.age")?,
                    };
                    options.allowed.push(v);
                }
                _ if arg.starts_with('-') => return Err(format!("unknown option `{arg}`")),
                _ if options.command.is_empty() => options.command = arg.clone(),
                _ if options.schema.is_none() => options.schema = Some(arg.clone()),
                _ => return Err(format!("unexpected argument `{arg}`")),
            }
        }
        let command = options.command.as_str();
        if options.check && command != "generate" {
            return Err("`--check` is for `hex db generate`".to_string());
        }
        if options.name.is_some() && command != "generate" {
            return Err("`--name` is for `hex db generate`, which writes the file".to_string());
        }
        if options.name.is_some() && options.check {
            return Err("`--check` writes no file, so `--name` has nothing to label".to_string());
        }
        if options.url.is_some() && command == "generate" {
            return Err(
                "`hex db generate` reads no database; `--url` is for migrate and push".into(),
            );
        }
        if command == "migrate" && (!options.renames.is_empty() || !options.allowed.is_empty()) {
            return Err(
                "`hex db migrate` runs the files as written; `--rename` and `--allow-loss` are \
                 for generate and push"
                    .to_string(),
            );
        }
        Ok(options)
    }
}

/// A package, checked, with its schemas.
struct Loaded {
    name: String,
    res: Resolution,
    checked: Checked,
    files: Vec<SourceFile>,
    /// The package's own schemas, in the order checked.
    schemas: Vec<SchemaInfo>,
}

impl Loaded {
    fn render(&self, diagnostic: &Diagnostic) -> String {
        let files: Vec<&SourceFile> = self.files.iter().collect();
        diagnostic.render_files(&files)
    }

    /// The schema the command line names, or the package's only one.
    fn chosen(&self, options: &Options) -> Result<Vec<&SchemaInfo>, Failure> {
        let names = || {
            let names: Vec<String> = self
                .schemas
                .iter()
                .map(|s| format!("`{}`", s.name))
                .collect();
            names.join(", ")
        };
        if self.schemas.is_empty() {
            return Err(failed(format!(
                "the package `{}` has no schema; write one at the top of a module, as \
                 `pub let schema = Postgres.schema(\"main\", [users])`",
                self.name
            )));
        }
        match &options.schema {
            Some(name) => match self.schemas.iter().find(|s| &s.name == name) {
                Some(schema) => Ok(vec![schema]),
                None => Err(failed(format!(
                    "the package `{}` has no schema `{name}`; its schemas are {}",
                    self.name,
                    names()
                ))),
            },
            None if options.command == "generate" || self.schemas.len() == 1 => {
                Ok(self.schemas.iter().collect())
            }
            None => Err(Failure::Usage(format!(
                "the package has several schemas, so name one: {}",
                names()
            ))),
        }
    }

    fn dialect(schema: &SchemaInfo) -> &'static dyn Dialect {
        match schema.dialect {
            SchemaDialect::Postgres => &Postgres,
            SchemaDialect::Sqlite => &Sqlite,
        }
    }

    /// The tables of `schema` as a snapshot.
    fn snapshot(&self, schema: &SchemaInfo) -> Snapshot {
        let tables: Vec<_> = (schema.tables.iter())
            .filter_map(|t| self.checked.tables.get(t))
            .collect();
        Snapshot::of(Self::dialect(schema), &tables)
    }

    /// Whether `def` is written in this package, not a dependency.
    fn own(&self, def: DefId) -> bool {
        let file = self.res.def(def).file;
        (self.res.files.iter())
            .find(|f| f.id == file)
            .is_some_and(|f| f.path.len() == 1)
            && !self.res.stdlib_files.contains(&file)
    }

    /// A warning at the type `def`.
    fn warn_at(&self, def: DefId, message: String, help: String) {
        match self.res.def(def).span {
            Some(span) => {
                let warning = Diagnostic::warning(message, span).with_help(help);
                eprint!("{}", self.render(&warning));
                eprintln!();
            }
            None => eprintln!("hex db: warning: {message}"),
        }
    }

    /// The tables of the package that no schema lists (D140 point 6).
    fn warn_unlisted(&self) {
        let mut ids: Vec<DefId> = (self.checked.tables.keys())
            .filter(|id| self.own(**id))
            .filter(|id| !self.checked.schemas.iter().any(|s| s.tables.contains(id)))
            .copied()
            .collect();
        ids.sort_by_key(|id| id.0);
        for id in ids {
            let table = &self.checked.tables[&id].name;
            self.warn_at(
                id,
                format!("the table `{table}` is in no schema"),
                "list it in the schema of its database, as `Postgres.schema(\"main\", [..., \
                 table])`, so `hex db generate` writes its migrations"
                    .to_string(),
            );
        }
    }

    /// The columns of `schema` that reference a table and have no index
    /// (D185 (c)).
    fn warn_unindexed(&self, schema: &SchemaInfo, snapshot: &Snapshot) {
        for (table, column) in migrate::unindexed_references(snapshot) {
            let Some(&id) = (schema.tables.iter())
                .find(|id| self.checked.tables.get(id).is_some_and(|t| t.name == table))
            else {
                continue;
            };
            let field = (self.checked.tables[&id].columns.iter())
                .find(|c| c.name == column)
                .map_or(column.clone(), |c| c.field.clone());
            self.warn_at(
                id,
                format!("the column `{table}.{column}` references a table and has no index"),
                format!(
                    "write `@index` on `{field}`: a join on it and a delete of the row it \
                     references read the whole table without one"
                ),
            );
        }
    }
}

/// Reads and checks the package in `dir`: every module of its `src/`.
fn load(dir: &Path) -> Result<Loaded, u8> {
    let Some((name, mounts)) = package::read(dir)? else {
        eprintln!("hex db: run it in a package, a directory with `hex.toml`");
        return Err(cli::USAGE);
    };
    crate::native::write_bindings(dir, &mounts.deps).map_err(|message| {
        eprintln!("hex db: {message}");
        FAILED
    })?;
    let src = dir.join("src");
    let listed = Modules::read(&src);
    let shown = src.strip_prefix(".").unwrap_or(&src);
    let mut misnamed = listed.old_test_errors(shown);
    misnamed.extend(listed.twice_errors(shown));
    if !misnamed.is_empty() {
        for error in &misnamed {
            eprintln!("hex: {error}");
        }
        return Err(FAILED);
    }
    let modules: Vec<Vec<String>> = listed.names().map(|m| vec![m.to_string()]).collect();
    let root = SourceFile::new("<db>", "");
    let mut loader = PackageLoader::new(src.clone(), &mounts);
    let mut res = resolve_modules(&root, &mut loader, &modules);
    let checked = check(
        &hex_syntax::ast::SourceModule {
            doc: None,
            items: Vec::new(),
        },
        &mut res,
    );
    let files: Vec<SourceFile> = std::iter::once(root)
        .chain(res.files.iter().map(|f| f.file.clone()))
        .collect();
    {
        let shown: Vec<&SourceFile> = files.iter().collect();
        let diagnostics: Vec<&Diagnostic> =
            res.diagnostics.iter().chain(&checked.diagnostics).collect();
        let errors = build::report(&diagnostics, &shown);
        if errors > 0 {
            let plural = if errors == 1 { "error" } else { "errors" };
            eprintln!("hex db: could not check the package `{name}` ({errors} {plural})");
            return Err(FAILED);
        }
    }
    let schemas = (checked.schemas.iter())
        .filter(|s| s.package.is_empty())
        .cloned()
        .collect();
    Ok(Loaded {
        name,
        res,
        checked,
        files,
        schemas,
    })
}

/// The folder of the migrations of `schema`.
fn folder(schema: &SchemaInfo) -> PathBuf {
    Path::new("migrations").join(&schema.name)
}

/// The migration files of `dir`, `0001_init.sql` and on, in order: their
/// names without `.sql`, and their paths; the files a build puts in the
/// program too (T228).
fn migration_files(dir: &Path) -> Result<Vec<(String, PathBuf)>, Failure> {
    crate::migrations::files(dir).map_err(failed)
}

/// The snapshot in `dir`, or an empty one before the first migration.
fn read_snapshot(dir: &Path, schema: &SchemaInfo) -> Result<Snapshot, Failure> {
    let path = dir.join("snapshot.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !migration_files(dir)?.is_empty() {
                return Err(failed(format!(
                    "`{}` has migrations and no `snapshot.json`; restore it from version \
                     control, as `hex db generate` compares the schema with it",
                    dir.display()
                )));
            }
            return Ok(Snapshot::default());
        }
        Err(e) => {
            return Err(failed(format!(
                "cannot read `{}`: {}",
                path.display(),
                cli::io_text(&e)
            )))
        }
    };
    let value: Value = serde_json::from_str(&text).map_err(|e| {
        failed(format!(
            "`{}` is not JSON ({e}); restore it from version control",
            path.display()
        ))
    })?;
    snapshot_from_json(&value, schema).map_err(|why| {
        failed(format!(
            "`{}` is not a snapshot of hex db: {why}; restore it from version control",
            path.display()
        ))
    })
}

/// The dialect as `snapshot.json` names it: a stable name, apart
/// from the one messages use.
fn dialect_key(dialect: SchemaDialect) -> &'static str {
    match dialect {
        SchemaDialect::Postgres => "postgres",
        SchemaDialect::Sqlite => "sqlite",
    }
}

/// `snapshot` as `snapshot.json` holds it (D189).
fn snapshot_json(snapshot: &Snapshot, schema: &SchemaInfo) -> Value {
    let tables: Vec<Value> = (snapshot.tables.iter())
        .map(|t| {
            let columns: Vec<Value> = (t.columns.iter())
                .map(|c| {
                    json!({
                        "name": c.name,
                        "type": c.ty,
                        "nullable": c.nullable,
                        "primary": c.primary,
                        "identity": c.identity,
                        "unique": c.unique,
                        "default": c.default,
                        "checks": c.checks,
                        "references": c.references.as_ref().map(|r| json!({
                            "table": r.table,
                            "column": r.column,
                            "onDelete": r.on_delete,
                        })),
                    })
                })
                .collect();
            let indexes: Vec<Value> = (t.indexes.iter())
                .map(|i| json!({"name": i.name, "columns": i.columns, "unique": i.unique}))
                .collect();
            json!({"name": t.name, "columns": columns, "indexes": indexes})
        })
        .collect();
    json!({
        "hexSnapshot": 1,
        "schema": schema.name,
        "dialect": dialect_key(schema.dialect),
        "tables": tables,
    })
}

fn snapshot_from_json(value: &Value, schema: &SchemaInfo) -> Result<Snapshot, String> {
    let string = |v: &Value, key: &str| -> Result<String, String> {
        v.get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or(format!("no string `{key}`"))
    };
    let flag = |v: &Value, key: &str| -> Result<bool, String> {
        v.get(key)
            .and_then(Value::as_bool)
            .ok_or(format!("no `{key}`"))
    };
    let strings = |v: &Value, key: &str| -> Result<Vec<String>, String> {
        (v.get(key)
            .and_then(Value::as_array)
            .ok_or(format!("no `{key}`"))?)
        .iter()
        .map(|s| {
            s.as_str()
                .map(str::to_string)
                .ok_or(format!("`{key}` holds a non-string"))
        })
        .collect()
    };
    let list = |v: &Value, key: &str| -> Result<Vec<Value>, String> {
        v.get(key)
            .and_then(Value::as_array)
            .cloned()
            .ok_or(format!("no `{key}`"))
    };
    if value.get("hexSnapshot").and_then(Value::as_u64) != Some(1) {
        return Err("no `hexSnapshot: 1`".to_string());
    }
    let dialect = string(value, "dialect")?;
    if dialect != dialect_key(schema.dialect) {
        return Err(format!(
            "it is for {dialect} and the schema `{}` is for {}; a schema keeps its dialect, so \
             write a schema of another name for the other database",
            schema.name,
            dialect_key(schema.dialect)
        ));
    }
    let mut tables = Vec::new();
    for t in list(value, "tables")? {
        let mut columns = Vec::new();
        for c in list(&t, "columns")? {
            let references = match c.get("references") {
                Some(Value::Null) | None => None,
                Some(r) => Some(SnapReference {
                    table: string(r, "table")?,
                    column: string(r, "column")?,
                    on_delete: r
                        .get("onDelete")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                }),
            };
            columns.push(SnapColumn {
                name: string(&c, "name")?,
                ty: string(&c, "type")?,
                nullable: flag(&c, "nullable")?,
                primary: flag(&c, "primary")?,
                identity: flag(&c, "identity")?,
                unique: flag(&c, "unique")?,
                default: c.get("default").and_then(Value::as_str).map(str::to_string),
                checks: strings(&c, "checks")?,
                references,
                kind: None,
            });
        }
        let mut indexes = Vec::new();
        for i in list(&t, "indexes")? {
            indexes.push(SnapIndex {
                name: string(&i, "name")?,
                columns: strings(&i, "columns")?,
                unique: flag(&i, "unique")?,
            });
        }
        tables.push(SnapTable {
            name: string(&t, "name")?,
            columns,
            indexes,
        });
    }
    Ok(Snapshot { tables })
}

/// Questions to the person at the terminal: a rename, or a change that
/// loses data.
trait Ask {
    /// Whether there is someone to ask.
    fn can(&self) -> bool;
    fn yes(&mut self, question: &str) -> bool;
}

/// The terminal, when standard input is one.
struct Terminal;

impl Ask for Terminal {
    fn can(&self) -> bool {
        // SAFETY: `isatty` reads the descriptor's state and nothing else.
        unsafe { libc::isatty(0) == 1 }
    }

    fn yes(&mut self, question: &str) -> bool {
        eprint!("{question} [y/N] ");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).is_err() {
            return false;
        }
        matches!(line.trim(), "y" | "Y" | "yes" | "Yes")
    }
}

/// The renames of the command line, as `migrate::Renames`, checked against
/// the snapshot `old` and the schema `new`.
fn given_renames(
    given: &[(String, String)],
    old: &Snapshot,
    new: &Snapshot,
) -> Result<Renames, Failure> {
    let mut renames = Renames::default();
    let mut columns = Vec::new();
    for (from, to) in given {
        match (from.split_once('.'), to.split_once('.')) {
            (None, None) => {
                if old.table(from).is_none() {
                    // A rename of another schema is not this one's.
                    continue;
                }
                if new.table(to).is_none() {
                    return Err(Failure::Usage(format!(
                        "`--rename {from}={to}`: the schema has no table `{to}`"
                    )));
                }
                renames.tables.push((from.clone(), to.clone()));
            }
            (Some((table, column)), target) => {
                let (to_table, to_column) = match target {
                    Some((t, c)) => (Some(t), c),
                    None => (None, to.as_str()),
                };
                columns.push((table.to_string(), column.to_string(), to_table, to_column));
            }
            (None, Some(_)) => {
                return Err(Failure::Usage(format!(
                    "`--rename {from}={to}` renames a table to a column; write \
                     `--rename table.old=table.new` for a column"
                )))
            }
        }
    }
    for (table, column, to_table, to_column) in columns {
        // The table by its old or its new name, which may be the old name of
        // one table and the new name of another: then what follows `=`
        // decides, and the columns the two have.
        let by_old = (renames.tables.iter())
            .find(|(o, _)| *o == table)
            .map_or(table.clone(), |(_, n)| n.clone());
        let by_new = renames.tables.iter().find(|(_, n)| *n == table);
        let mut found = vec![(table.clone(), by_old)];
        found.extend(by_new.cloned());
        found.retain(|(before, _)| old.table(before).is_some());
        if found.is_empty() {
            continue;
        }
        if let Some(t) = to_table {
            found.retain(|(_, now)| t == now || t == table);
            found.sort_by_key(|(_, now)| t != now);
        }
        if found.is_empty() {
            return Err(Failure::Usage(format!(
                "`--rename {table}.{column}={}.{to_column}` moves a column to another table; a \
                 rename keeps its table",
                to_table.unwrap_or_default()
            )));
        }
        let has = |of: &Snapshot, table: &str, column: &str| {
            of.table(table).is_some_and(|t| t.column(column).is_some())
        };
        let fits = |(before, now): &&(String, String)| {
            has(old, before, &column) && has(new, now, to_column)
        };
        let (before, now) = found.iter().find(fits).unwrap_or(&found[0]).clone();
        if !has(old, &before, &column) {
            return Err(Failure::Usage(format!(
                "`--rename {table}.{column}=...`: the table `{before}` has no column `{column}`"
            )));
        }
        if !has(new, &now, to_column) {
            return Err(Failure::Usage(format!(
                "`--rename {table}.{column}=...`: the table `{now}` of the schema has no column \
                 `{to_column}`"
            )));
        }
        renames.columns.push((now, column, to_column.to_string()));
    }
    one_to_one(&renames, old)?;
    Ok(renames)
}

/// That each of `renames` has a name of its own to go from and to, which
/// nothing that stays has: the one that has it would be taken for the
/// renamed one, and is dropped in a migration of its own.
fn one_to_one(renames: &Renames, old: &Snapshot) -> Result<(), Failure> {
    let check =
        |shown: &str, of: &str, pairs: &[(&String, &String)], has: &dyn Fn(&str) -> bool| {
            for (i, (from, to)) in pairs.iter().enumerate() {
                let flag = format!("`--rename {of}{from}={of}{to}`");
                if let Some((f, t)) = pairs[..i].iter().find(|(f, t)| (f == from) != (t == to)) {
                    return Err(Failure::Usage(format!(
                        "{flag} and `--rename {of}{f}={of}{t}` name one {shown} twice"
                    )));
                }
                if has(to) && !pairs.iter().any(|(f, _)| f == to) {
                    return Err(Failure::Usage(format!(
                        "{flag}: the migrations have a {shown} `{of}{to}` already; drop it in a \
                     migration of its own first"
                    )));
                }
            }
            Ok(())
        };
    let tables: Vec<_> = renames.tables.iter().map(|(f, t)| (f, t)).collect();
    check("table", "", &tables, &|name| old.table(name).is_some())?;
    let mut done: Vec<&String> = Vec::new();
    for (table, ..) in &renames.columns {
        if done.contains(&table) {
            continue;
        }
        done.push(table);
        let before = (renames.tables.iter())
            .find(|(_, now)| now == table)
            .map_or(table, |(before, _)| before);
        let columns: Vec<_> = (renames.columns.iter())
            .filter(|(t, ..)| t == table)
            .map(|(_, f, t)| (f, t))
            .collect();
        let has = |name: &str| (old.table(before)).is_some_and(|t| t.column(name).is_some());
        check("column", &format!("{table}."), &columns, &has)?;
    }
    Ok(())
}

/// The renames and the changes from `old` to `new`, with each rename and
/// each loss settled: by the command line, or by asking.
fn settle(
    old: &Snapshot,
    new: &Snapshot,
    options: &Options,
    ask: &mut dyn Ask,
) -> Result<Diff, Failure> {
    let mut renames = given_renames(&options.renames, old, new)?;
    let can_ask = ask.can();
    let unmatched = migrate::unmatched(old, new, &renames);
    let mut hidden = Vec::new();
    if !unmatched.dropped_tables.is_empty() && !unmatched.created_tables.is_empty() {
        let mut taken: Vec<String> = Vec::new();
        for gone in &unmatched.dropped_tables {
            for made in &unmatched.created_tables {
                if taken.contains(made) {
                    continue;
                }
                if can_ask && ask.yes(&format!("Is the table `{gone}` renamed to `{made}`?")) {
                    renames.tables.push((gone.clone(), made.clone()));
                    taken.push(made.clone());
                    break;
                }
            }
        }
        if !can_ask {
            hidden.push(format!(
                "tables {} are gone and {} are new",
                listed(&unmatched.dropped_tables),
                listed(&unmatched.created_tables)
            ));
        }
    }
    let unmatched = migrate::unmatched(old, new, &renames);
    for (table, gone, added) in &unmatched.columns {
        if gone.is_empty() || added.is_empty() {
            continue;
        }
        let mut taken: Vec<&String> = Vec::new();
        for g in gone {
            for a in added {
                if taken.contains(&a) {
                    continue;
                }
                if can_ask && ask.yes(&format!("Is the column `{table}.{g}` renamed to `{a}`?")) {
                    renames.columns.push((table.clone(), g.clone(), a.clone()));
                    taken.push(a);
                    break;
                }
            }
        }
        if !can_ask {
            hidden.push(format!(
                "in `{table}`, columns {} are gone and {} are new",
                listed(gone),
                listed(added)
            ));
        }
    }
    let diff = migrate::diff(old, new, &renames);
    let mut refused = Vec::new();
    for loss in diff.losses() {
        if options.allowed.contains(&loss.item) {
            continue;
        }
        let what = capitalized(&loss.what);
        if can_ask && ask.yes(&format!("{what}. Go on?")) {
            continue;
        }
        refused.push(loss);
    }
    if !refused.is_empty() {
        let mut message = String::from("a change loses data, and it was not accepted:\n");
        for loss in &refused {
            message.push_str(&format!("  - it {}\n", loss.what));
        }
        let items: Vec<String> = refused
            .iter()
            .map(|l| format!("--allow-loss {}", l.item))
            .collect();
        message.push_str(&format!("accept it with `{}`", items.join(" ")));
        if !hidden.is_empty() {
            message.push_str(&format!(
                ", or if it is a rename, say so with `--rename old=new` ({})",
                hidden.join("; ")
            ));
        }
        if !can_ask {
            message.push_str("; without a terminal, hex db asks nothing");
        }
        return Err(failed(message));
    }
    Ok(diff)
}

fn listed(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    quoted.join(", ")
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Whether `name` can label a migration file: lowercase letters, digits,
/// `-` and `_`, as a schema's name, which is a folder's (D189 (d)).
fn label_ok(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A short name for a migration: `init`, or what it does first, as
/// `add_users_bio`, with `_and_more` when it does more.
fn label(diff: &Diff, first: bool) -> String {
    if first {
        return "init".to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    for t in &diff.created {
        parts.push(format!("create_{}", t.name));
    }
    for t in &diff.dropped {
        parts.push(format!("drop_{}", t.name));
    }
    for t in &diff.changed {
        let name = &t.new.name;
        if t.renamed_from.is_some() {
            parts.push(format!("rename_{name}"));
        }
        for (_, to) in &t.renamed_columns {
            parts.push(format!("rename_{name}_{to}"));
        }
        for c in &t.added {
            parts.push(format!("add_{name}_{}", c.name));
        }
        for c in &t.dropped {
            parts.push(format!("drop_{name}_{}", c.name));
        }
        for (_, c) in &t.altered {
            parts.push(format!("change_{name}_{}", c.name));
        }
        if !t.created_indexes.is_empty()
            || !t.dropped_indexes.is_empty()
            || !t.renamed_indexes.is_empty()
        {
            parts.push(format!("index_{name}"));
        }
    }
    let mut out: String = (parts.first().map_or("change", String::as_str).chars())
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    if parts.len() > 1 {
        out.push_str("_and_more");
    }
    out
}

/// Waits until no other `hex db generate` writes migrations of this package,
/// and keeps others waiting while it is held. `None` where the file system
/// has no locks, or gives no file.
fn only_one() -> Option<std::fs::File> {
    let dir = Path::new("target").join("db");
    std::fs::create_dir_all(&dir).ok()?;
    let file = std::fs::File::create(dir.join("generate.lock")).ok()?;
    if let Err(std::fs::TryLockError::WouldBlock) = file.try_lock() {
        eprintln!("hex db: waiting for another `hex db generate` in this package");
        file.lock().ok()?;
    }
    Some(file)
}

fn generate(package: &Loaded, options: &Options) -> Result<(), Failure> {
    let schemas = package.chosen(options)?;
    package.warn_unlisted();
    let mut changed = Vec::new();
    // From the snapshot that is read to the one that is written: two at once
    // gave two migrations one number, and one of the two snapshots was lost.
    let _alone = match options.check {
        true => None,
        false => only_one(),
    };
    for schema in schemas {
        let dir = folder(schema);
        let old = read_snapshot(&dir, schema)?;
        let new = package.snapshot(schema);
        package.warn_unindexed(schema, &new);
        if options.check {
            if !migrate::diff(&old, &new, &Renames::default()).is_empty() {
                changed.push(schema.name.clone());
            }
            continue;
        }
        let diff = settle(&old, &new, options, &mut Terminal)?;
        if diff.is_empty() {
            println!("{}: no changes", dir.display());
            continue;
        }
        for warning in diff.warnings() {
            eprintln!("hex db: warning: {warning}");
        }
        let files = migration_files(&dir)?;
        let number = files
            .last()
            .and_then(|(name, _)| name[..4].parse::<u32>().ok())
            .map_or(1, |n| n + 1);
        let label = match &options.name {
            Some(name) => name.clone(),
            None => label(&diff, files.is_empty()),
        };
        let name = format!("{number:04}_{label}");
        let sql = migrate::write(Loaded::dialect(schema), &diff);
        let text = format!(
            "-- Migration {name} of the schema \"{}\" ({}), written by `hex db generate`.\n\
             -- It may be edited, for instance to fill a table.\n\n{sql}",
            schema.name,
            schema.dialect.name()
        );
        let path = dir.join(format!("{name}.sql"));
        let write = |path: &Path, text: &str| {
            std::fs::write(path, text).map_err(|e| {
                failed(format!(
                    "cannot write `{}`: {}",
                    path.display(),
                    cli::io_text(&e)
                ))
            })
        };
        std::fs::create_dir_all(&dir).map_err(|e| {
            failed(format!(
                "cannot create `{}`: {}",
                dir.display(),
                cli::io_text(&e)
            ))
        })?;
        let snapshot =
            serde_json::to_string_pretty(&snapshot_json(&new, schema)).unwrap_or_default();
        // Both under other names first: with a full disk there is neither or
        // both. A migration without its snapshot would be written twice.
        let both = [
            (path.clone(), text),
            (dir.join("snapshot.json"), format!("{snapshot}\n")),
        ];
        let partial = |path: &Path| path.with_extension("partial");
        let written = (both.iter()).try_for_each(|(path, text)| write(&partial(path), text));
        let written = written.and_then(|()| {
            both.iter().try_for_each(|(path, _)| {
                std::fs::rename(partial(path), path).map_err(|e| {
                    let (path, why) = (path.display(), cli::io_text(&e));
                    failed(format!("cannot write `{path}`: {why}"))
                })
            })
        });
        if written.is_err() {
            for (path, _) in &both {
                let _ = std::fs::remove_file(partial(path));
            }
        }
        written?;
        println!("wrote {}", path.display());
    }
    if !changed.is_empty() {
        let mut message = String::new();
        for name in &changed {
            message.push_str(&format!(
                "the schema `{name}` changed, and no migration says so; run `hex db generate \
                 {name}` and commit `migrations/{name}/`\n"
            ));
        }
        return Err(failed(message.trim_end().to_string()));
    }
    if options.check {
        println!("every schema matches its migrations");
    }
    Ok(())
}

/// The URL of the database: `--url`, or `DATABASE_URL`, whose scheme fits
/// the dialect of `schema`.
fn url_for(schema: &SchemaInfo, options: &Options) -> Result<String, Failure> {
    let url = match (&options.url, std::env::var("DATABASE_URL")) {
        (Some(url), _) => url.clone(),
        (None, Ok(url)) if !url.is_empty() => url,
        _ => {
            return Err(Failure::Usage(
                "give the database's URL with `--url`, or in `DATABASE_URL`".to_string(),
            ))
        }
    };
    let scheme = url.split(':').next().unwrap_or_default().to_string();
    let found = match scheme.as_str() {
        "postgres" | "postgresql" => SchemaDialect::Postgres,
        "sqlite" | "file" => SchemaDialect::Sqlite,
        _ => {
            return Err(failed(format!(
                "`{scheme}:` is no URL of a database hex db knows: a Postgres URL starts with \
                 `postgres://`, a SQLite one with `sqlite:` or `file:`"
            )))
        }
    };
    if found != schema.dialect {
        let want = match schema.dialect {
            SchemaDialect::Postgres => "`postgres://user:password@host/database`",
            SchemaDialect::Sqlite => "`sqlite:app.db` or `file:app.db`",
        };
        return Err(failed(format!(
            "the schema `{}` is for {}, and the URL (`{scheme}:...`) is a {} one; give the URL \
             of a {} database, as {want}",
            schema.name,
            schema.dialect.name(),
            found.name(),
            schema.dialect.name()
        )));
    }
    Ok(url)
}

/// What a database holds for a schema: the migrations it ran, and the
/// snapshot of its last push.
struct History {
    ran: Vec<String>,
    pushed: Option<String>,
}

/// `<package>/<schema>`, as `hex_migrations` names a schema (D140 point
/// 11).
fn key(package: &Loaded, schema: &SchemaInfo) -> String {
    format!("{}/{}", package.name, schema.name)
}

fn history_table(dialect: SchemaDialect) -> &'static str {
    match dialect {
        SchemaDialect::Postgres => {
            "create table if not exists \"hex_migrations\" (\n  \"schema\" text not null,\n  \
             \"name\" text not null,\n  \"applied_at\" timestamptz not null default now(),\n  \
             primary key (\"schema\", \"name\")\n);\n"
        }
        SchemaDialect::Sqlite => {
            "create table if not exists \"hex_migrations\" (\n  \"schema\" text not null,\n  \
             \"name\" text not null,\n  \"applied_at\" text not null default \
             (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),\n  primary key (\"schema\", \"name\")\n);\n"
        }
    }
}

/// The lock that `hex db` and `Query.migrate` (`lib/hex/Query.hex`) take
/// in Postgres in each transaction that changes tables (D190): one per
/// database, numbered by the text "hex_migr", held until the transaction
/// ends. SQLite's transactions hold the database's write lock already.
const MIGRATION_LOCK: &str = "select pg_advisory_xact_lock(7522551103845132146)";

const PUSH_TABLE: &str = "create table if not exists \"hex_push\" (\n  \"schema\" text not null \
                          primary key,\n  \"snapshot\" text not null\n);\n";

fn read_history(runner: &Runner, key: &str) -> Result<History, Failure> {
    let k = dialect::string(key);
    let out = runner.run(&[
        ("run", history_table(runner.dialect).to_string()),
        (
            "rows",
            format!(
                "select \"name\" from \"hex_migrations\" where \"schema\" = {k} order by \"name\""
            ),
        ),
        (
            "rows?",
            format!("select \"snapshot\" from \"hex_push\" where \"schema\" = {k}"),
        ),
    ])?;
    let ran = out.get(1).cloned().unwrap_or_default();
    let pushed = out.get(2).and_then(|rows| rows.first().cloned());
    Ok(History { ran, pushed })
}

fn migrate_command(package: &Loaded, options: &Options) -> Result<(), Failure> {
    let [schema] = package.chosen(options)?[..] else {
        unreachable!("one schema")
    };
    let url = url_for(schema, options)?;
    let dir = folder(schema);
    let files = migration_files(&dir)?;
    if files.is_empty() {
        return Err(failed(format!(
            "the schema `{}` has no migrations in `{}`; write the first with `hex db generate {}`",
            schema.name,
            dir.display(),
            schema.name
        )));
    }
    let old = read_snapshot(&dir, schema)?;
    if !migrate::diff(&old, &package.snapshot(schema), &Renames::default()).is_empty() {
        eprintln!(
            "hex db: warning: the schema `{}` changed since its last migration; run `hex db \
             generate {}` for a migration of the change",
            schema.name, schema.name
        );
    }
    let runner = Runner::new(schema.dialect, url)?;
    let key = key(package, schema);
    let history = read_history(&runner, &key)?;
    if history.pushed.is_some() {
        return Err(failed(format!(
            "this database's tables of `{}` were made by `hex db push`, not by its migrations; \
             migrate a database that push never touched",
            schema.name
        )));
    }
    let names: Vec<&String> = files.iter().map(|(n, _)| n).collect();
    let unknown: Vec<&String> = (history.ran.iter())
        .filter(|n| !names.contains(n))
        .collect();
    if !unknown.is_empty() {
        let unknown: Vec<String> = unknown.iter().map(|n| format!("`{n}`")).collect();
        return Err(failed(format!(
            "the database ran {} of `{}`, which `{}` does not have; it is newer than these \
             files",
            unknown.join(", "),
            key,
            dir.display()
        )));
    }
    let pending: Vec<&(String, PathBuf)> = (files.iter())
        .filter(|(n, _)| !history.ran.contains(n))
        .collect();
    if let (Some(first), Some(last)) = (pending.first(), history.ran.last()) {
        if &first.0 < last {
            return Err(failed(format!(
                "the database ran `{last}` but not `{}`, which comes before it; migrations run \
                 in order, so number the new file after `{last}`",
                first.0
            )));
        }
    }
    if pending.is_empty() {
        println!("{}: up to date", dir.display());
        return Ok(());
    }
    let mut sections = Vec::new();
    for (name, path) in &pending {
        let sql = std::fs::read_to_string(path).map_err(|e| {
            failed(format!(
                "cannot read `{}`: {}",
                path.display(),
                cli::io_text(&e)
            ))
        })?;
        // Run unless another run recorded it while this one waited for the
        // lock (D190). With the names of the files that are here, split by
        // what no name has.
        let here: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
        let head = format!("migrate\t{key}\t{name}\t{}", here.join("/"));
        sections.push((head, sql));
    }
    let done = runner.run_all(&sections);
    for (i, (name, _)) in pending.iter().take(done.done).enumerate() {
        let file = Path::new(&dir).join(format!("{name}.sql"));
        match done.rows.get(i).and_then(|rows| rows.first()) {
            Some(skipped) if skipped == "skipped" => {
                println!("{}: another run applied it", file.display())
            }
            _ => println!("applied {}", file.display()),
        }
    }
    match done.error {
        Some(message) if done.unsure => Err(failed(format!(
            "`{}` was cut short, and may have been kept or not: {message}; run `hex db migrate` \
             again, which runs it unless it was kept",
            pending[done.done].0
        ))),
        Some(message) if done.ended => Err(failed(format!(
            "`{}` failed, and a part of it may have been kept: {message}\nThe migration has a \
             `commit` or `rollback` of its own, and `hex db` runs each in one transaction: take \
             it out, and undo what was kept before you run it again",
            pending[done.done].0
        ))),
        Some(message) if done.cut => Err(failed(format!(
            "`{}` was cut short, and nothing of it was kept unless it has a `commit` of its own: \
             {message}",
            pending[done.done].0
        ))),
        Some(message) => Err(failed(format!(
            "`{}` failed, and nothing of it was kept: {message}",
            pending[done.done].0
        ))),
        None => Ok(()),
    }
}

fn push(package: &Loaded, options: &Options) -> Result<(), Failure> {
    let [schema] = package.chosen(options)?[..] else {
        unreachable!("one schema")
    };
    let url = url_for(schema, options)?;
    let dir = folder(schema);
    let runner = Runner::new(schema.dialect, url)?;
    let key = key(package, schema);
    let history = read_history(&runner, &key)?;
    let old = match &history.pushed {
        Some(text) => {
            let value: Value = serde_json::from_str(text)
                .map_err(|e| failed(format!("the snapshot in `hex_push` is not JSON: {e}")))?;
            snapshot_from_json(&value, schema)
                .map_err(|why| failed(format!("the snapshot in `hex_push` is not one: {why}")))?
        }
        None if history.ran.is_empty() => Snapshot::default(),
        None => {
            let files = migration_files(&dir)?;
            let all = files.iter().all(|(n, _)| history.ran.contains(n))
                && history.ran.len() == files.len();
            if !all {
                return Err(failed(format!(
                    "this database ran some of the migrations of `{key}` and not all; run `hex \
                     db migrate {}` first",
                    schema.name
                )));
            }
            read_snapshot(&dir, schema)?
        }
    };
    let new = package.snapshot(schema);
    let diff = settle(&old, &new, options, &mut Terminal)?;
    if diff.is_empty() {
        println!("`{}` is up to date", schema.name);
        return Ok(());
    }
    for warning in diff.warnings() {
        eprintln!("hex db: warning: {warning}");
    }
    let snapshot = serde_json::to_string(&snapshot_json(&new, schema)).unwrap_or_default();
    let k = dialect::string(&key);
    let sql = format!(
        "{}delete from \"hex_push\" where \"schema\" = {k};\ninsert into \"hex_push\" \
         (\"schema\", \"snapshot\") values ({k}, {});\n",
        migrate::write(Loaded::dialect(schema), &diff),
        dialect::string(&snapshot)
    );
    // Not if another push or migration came between, as while this one
    // waited for an answer: the change starts at what the tables were, and a
    // SQLite table made again has only the columns it knows (D479).
    let before = history.pushed.unwrap_or_default();
    let head = format!("push\t{key}\t{}\t{before}", history.ran.join(","));
    let done = runner.run_all(&[(head, sql)]);
    if let Some(message) = done.error {
        return Err(failed(match done.unsure {
            true => format!(
                "the push was cut short, and may have been kept or not: {message}; run `hex db \
                 push {}` again, which does what is left",
                schema.name
            ),
            false => message,
        }));
    }
    if done.rows.first().is_some_and(|rows| !rows.is_empty()) {
        return Err(failed(format!(
            "another `hex db push` or a migration changed this database while this push was being \
             made, and nothing was changed now; run `hex db push {}` again",
            schema.name
        )));
    }
    println!("pushed `{}`", schema.name);
    Ok(())
}

/// The program that runs SQL on a database for `hex db`: the drivers of
/// `hex/postgres` and `hex/sqlite`, with no SQL client of hex's own. A job
/// is a line that none of its sections holds, and the sections, split by that
/// line: each is `run` (statements in one transaction), `migrate` and `push`
/// (the same, with what the history has to say first), `rows` (a select
/// whose rows it prints, a line `row` and the values split by tabs) or
/// `rows?` (one that may fail). It prints `done` after each, and stops at
/// the first `error`.
const RUNNER: &str = r#"// The runner of `hex db` (T183), written and built by hex: it runs the
// job in HEX_DB_JOB on the database at HEX_DB_URL.

let lite = IS_LITE

let connect = (url: string): result<DRIVER.t, Sql.sqlError> => DRIVER.connect(url)

let text = (v: Sql.value): string =>
  switch v {
  | Sql.Null => ""
  | Sql.Int(n) => `${n}`
  | Sql.Float(f) => `${f}`
  | Sql.Text(s) => s
  | Sql.Blob(_) => ""
  | Sql.Bool(b) => if b { "1" } else { "0" }
  }

let rows = (db: Sql.t<'d>, sql: string): result<unit, Sql.sqlError> => {
  let found = try Sql.execute(db, sql, [])
  for row in found.rows {
    Console.log(`row\t${row->Array.map(text)->Array.join("\t")}`)
  }
  Ok()
}

// A transaction for statements that change tables (T228, D190): in
// SQLite with foreign keys off on its connection and checked before it
// commits (`beginMigration`), in Postgres under the lock that
// `Query.migrate` takes too.
let changing = (
  db: Sql.t<'d>,
  f: Sql.t<'d> => result<'a, Sql.sqlError>,
): result<'a, Sql.sqlError> => {
  let begin = switch db.beginMigration {
  | Some(begin) => begin
  | None => db.begin
  }
  let (tx, finish) = try begin()
  let done = if lite {
    f(tx)
  } else {
    switch Sql.executeMultiple(tx, "LOCK") {
    | Ok() => f(tx)
    | Error(e) => Error(e)
    }
  }
  switch done {
  | Ok(v) => {
    let ended = finish(true)
    // The answer to the `commit` did not come: it may be kept or not.
    switch ended {
    | Error(Sql.Connection(_)) => Console.log("unsure")
    | _ => ()
    }
    try ended
    Ok(v)
  }
  | Error(e) => {
    // Lost in the middle: also after a `commit` in the text, perhaps.
    switch e {
    | Sql.Connection(_) => Console.log("cut")
    | _ => ()
    }
    // A statement ended the transaction: what came before it, or after,
    // may be kept.
    switch finish(false) {
    | Error(Sql.Database({code})) if code == "25P01" || code == "SQLITE_MISUSE" =>
      Console.log("ended")
    | _ => ()
    }
    Error(e)
  }
  }
}

let run = (db: Sql.t<'d>, sql: string): result<unit, Sql.sqlError> =>
  changing(db, tx => Sql.executeMultiple(tx, sql))

// One migration, `migrate\t<schema>\t<name>\t<files>` and its SQL, and the row that
// records it, unless `hex_migrations` has it: another run recorded it while
// this one waited for the lock. A push, a later migration or one that is not
// among `<files>` that came between is an error: this migration starts at
// what the tables were, and a SQLite table made again has only the columns it
// knows (D480, D481). The row is
// a statement of its own, as in
// `Query.migrate`: the text of a file may end in the middle of a comment, or
// without a `;`. Prints `row\tran` or `row\tskipped`.
let migrateOne = (db: Sql.t<'d>, head: string, sql: string): result<unit, Sql.sqlError> => {
  let parts = head->String.split("\t")
  let key = parts->Array.at(1)->Option.getOr("")
  let name = parts->Array.at(2)->Option.getOr("")
  let files = parts->Array.at(3)->Option.getOr("")->String.split("/")
  let (one, two) = if lite { ("?", "?") } else { ("$1", "$2") }
  let find = `select "name" from "hex_migrations" where "schema" = ${one} order by "name"`
  let pushes = `select count(*) from "hex_push" where "schema" = ${one}`
  let refused = (message: string): Sql.sqlError =>
    Sql.Database({code: "HEX_MIGRATION", message})
  let record = `insert into "hex_migrations" ("schema", "name") values (${one}, ${two})`
  let row = [Sql.Text(key), Sql.Text(name)]
  changing(db, tx => {
    let found = try Sql.execute(tx, find, [Sql.Text(key)])
    let ran = found.rows->Array.map(row => row->Array.map(text)->Array.join(""))
    if ran->Array.includes(name) {
      Console.log("row\tskipped")
    } else {
      switch ran->Array.find(one => !(files->Array.includes(one))) {
      | Some(other) =>
        return Error(refused(`the database ran ${other} meanwhile, which these files do not have`))
      | None => ()
      }
      switch ran->Array.at(-1) {
      | Some(last) if name < last =>
        return Error(refused(`the database ran ${last} meanwhile, which comes after it`))
      | _ => ()
      }
      try Sql.executeMultiple(tx, `PUSHES`)
      let pushed = try Sql.execute(tx, pushes, [Sql.Text(key)])
      if pushed.rows != [[Sql.Int(0)]] {
        return Error(refused("`hex db push` changed this database meanwhile"))
      }
      try Sql.executeMultiple(tx, sql)
      let _ = try Sql.execute(tx, record, row)
      Console.log("row\tran")
    }
    Ok()
  })
}

// A push, `push\t<schema>\t<migrations that ran>\t<snapshot of the last push>`
// and its SQL, unless the database no longer says the same: another run
// came between. Prints `row\tchanged` then, and changes nothing.
let pushOne = (db: Sql.t<'d>, head: string, sql: string): result<unit, Sql.sqlError> => {
  let parts = head->String.split("\t")
  let key = parts->Array.at(1)->Option.getOr("")
  let one = if lite { "?" } else { "$1" }
  let names = (sql: string, tx: Sql.t<'d>): result<string, Sql.sqlError> => {
    let found = try Sql.execute(tx, sql, [Sql.Text(key)])
    Ok(found.rows->Array.map(row => row->Array.map(text)->Array.join(""))->Array.join(","))
  }
  changing(db, tx => {
    try Sql.executeMultiple(tx, `PUSHES`)
    let ran = try names(
      `select "name" from "hex_migrations" where "schema" = ${one} order by "name"`,
      tx,
    )
    let pushed = try names(`select "snapshot" from "hex_push" where "schema" = ${one}`, tx)
    if Some(ran) == parts->Array.at(2) && Some(pushed) == parts->Array.at(3) {
      Sql.executeMultiple(tx, sql)
    } else {
      Console.log("row\tchanged")
      Ok()
    }
  })
}

let section = (db: Sql.t<'d>, part: string): result<unit, Sql.sqlError> => {
  let lines = part->String.split("\n")
  let sql = lines->Array.slice(1, lines->Array.length)->Array.join("\n")
  let head = lines->Array.at(0)->Option.getOr("")
  if head->String.startsWith("migrate\t") {
    return migrateOne(db, head, sql)
  }
  if head->String.startsWith("push\t") {
    return pushOne(db, head, sql)
  }
  switch head {
  | "run" => run(db, sql)
  | "rows" => rows(db, sql)
  | "rows?" => {
    let _ = rows(db, sql)
    Ok()
  }
  | other => Error(Sql.Connection(`no job \"${other}\"`))
  }
}

pub let main = (_args: array<string>): result<unit, string> => {
  let url = Env.get("HEX_DB_URL")->Option.getOr("")
  let path = Env.get("HEX_DB_JOB")->Option.getOr("")
  let job = switch Fs.readText(path) {
  | Ok(job) => job
  | Error(_) => return Error("cannot read the job")
  }
  switch connect(url) {
  | Error(e) => Console.log(`error\t${Sql.message(e)}`)
  | Ok(db) => {
    let mut failed = false
    let lines = job->String.split("\n")
    let next = lines->Array.at(0)->Option.getOr("")
    let sections = lines->Array.slice(1, lines->Array.length)->Array.join("\n")
    for part in sections->String.split(`\n${next}\n`) {
      if !failed {
        switch section(db, part) {
        | Ok() => Console.log("done")
        | Error(e) => {
          Console.log(`error\t${Sql.message(e)}`)
          failed = true
        }
        }
      }
    }
    Sql.close(db)
  }
  }
  Ok()
}
"#;

/// The runner, built for one dialect, and the URL it connects to.
struct Runner {
    dialect: SchemaDialect,
    binary: PathBuf,
    url: String,
}

/// How far a job went: the sections done, and the error that stopped it.
struct Ran {
    done: usize,
    rows: Vec<Vec<String>>,
    error: Option<String>,
    /// Whether the section that failed may have been kept: the connection
    /// was lost while it was committed.
    unsure: bool,
    /// Whether a statement of the section that failed ended its
    /// transaction: a part of it may have been kept.
    ended: bool,
    /// Whether the connection was lost before the section was committed.
    cut: bool,
}

impl Runner {
    /// Builds the runner for `dialect` in `target/db/<dialect>/`, unless
    /// the one there was built from the same source by the same `hex`.
    fn new(dialect: SchemaDialect, url: String) -> Result<Runner, Failure> {
        let (lite, driver) = match dialect {
            SchemaDialect::Postgres => ("false", "Postgres"),
            SchemaDialect::Sqlite => ("true", "Sqlite"),
        };
        let source = RUNNER
            .replace("IS_LITE", lite)
            .replace("DRIVER", driver)
            .replace("LOCK", MIGRATION_LOCK)
            .replace("PUSHES", PUSH_TABLE);
        let dir = Path::new("target").join("db").join(dialect_key(dialect));
        let path = dir.join("hexdb.hex");
        let binary = dir.join("hexdb");
        let stamp_path = dir.join("hexdb.stamp");
        let hex = std::env::current_exe()
            .ok()
            .and_then(|exe| std::fs::metadata(exe).ok())
            .and_then(|m| m.modified().ok())
            .map(|t| format!("{t:?}"))
            .unwrap_or_default();
        let stamp = format!(
            "{}\n{hex}\n{}",
            env!("CARGO_PKG_VERSION"),
            stamp_of(&source)
        );
        std::fs::create_dir_all(&dir).map_err(|e| {
            failed(format!(
                "cannot create `{}`: {}",
                dir.display(),
                cli::io_text(&e)
            ))
        })?;
        // One at a time: another `hex db` in this package may be writing the
        // program just now. Where the file system has no locks, as before.
        let lock = std::fs::File::create(dir.join("lock"));
        let _held = lock.and_then(|file| file.lock().map(|()| file));
        let fresh = binary.is_file()
            && std::fs::read_to_string(&stamp_path).is_ok_and(|s| s == stamp)
            && std::fs::read_to_string(&path).is_ok_and(|s| s == source);
        if !fresh {
            let written = std::fs::write(&path, &source)
                .and_then(|()| std::fs::remove_file(&stamp_path).or(Ok(())));
            if let Err(e) = written {
                return Err(failed(format!(
                    "cannot write `{}`: {}",
                    path.display(),
                    cli::io_text(&e)
                )));
            }
            build::build_into(&path, Opt::None, &dir).map_err(|_| {
                failed(format!(
                    "could not build the program that reaches the database, `{}`",
                    path.display()
                ))
            })?;
            let _ = std::fs::write(&stamp_path, &stamp);
        }
        Ok(Runner {
            dialect,
            binary,
            url,
        })
    }

    /// Runs `sections`, and gives the rows of each, or the error of the
    /// first that failed.
    fn run<K: AsRef<str>>(&self, sections: &[(K, String)]) -> Result<Vec<Vec<String>>, Failure> {
        let ran = self.run_all(sections);
        match ran.error {
            Some(message) => Err(failed(message)),
            None => Ok(ran.rows),
        }
    }

    fn run_all<K: AsRef<str>>(&self, sections: &[(K, String)]) -> Ran {
        let job: Vec<String> = (sections.iter())
            .map(|(kind, sql)| format!("{}\n{sql}", kind.as_ref()))
            .collect();
        let fail = |message: String| Ran {
            done: 0,
            rows: Vec::new(),
            error: Some(message),
            unsure: false,
            ended: false,
            cut: false,
        };
        let temp = match cli::TempDir::new("hex-db") {
            Ok(temp) => temp,
            Err(e) => {
                return fail(format!(
                    "cannot create a temporary directory: {}",
                    cli::io_text(&e)
                ))
            }
        };
        let job_path = temp.path().join("job.sql");
        let mut next = "--hex:next".to_string();
        while job.iter().any(|section| section.contains(&next)) {
            next.push('+');
        }
        let job = format!("{next}\n{}", job.join(&format!("\n{next}\n")));
        if let Err(e) = std::fs::write(&job_path, job) {
            return fail(format!("cannot write the job: {}", cli::io_text(&e)));
        }
        let binary = std::fs::canonicalize(&self.binary).unwrap_or(self.binary.clone());
        // The URL goes in the environment, where `ps` does not show it.
        let mut command = Command::new(&binary);
        command
            .env("HEX_DB_URL", &self.url)
            .env("HEX_DB_JOB", &job_path);
        let output = command.output();
        let output = match output {
            Ok(output) => output,
            Err(e) => {
                return fail(format!(
                    "cannot run `{}`: {}",
                    binary.display(),
                    cli::io_text(&e)
                ))
            }
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut ran = Ran {
            done: 0,
            rows: vec![Vec::new()],
            error: None,
            unsure: false,
            ended: false,
            cut: false,
        };
        let mut lines = stdout.split('\n');
        while let Some(line) = lines.next() {
            if let Some(row) = line.strip_prefix("row\t") {
                let first = row.split('\t').next().unwrap_or_default().to_string();
                if let Some(rows) = ran.rows.last_mut() {
                    rows.push(first);
                }
            } else if line == "unsure" {
                ran.unsure = true;
            } else if line == "ended" {
                ran.ended = true;
            } else if line == "cut" {
                ran.cut = true;
            } else if line == "done" {
                ran.done += 1;
                ran.rows.push(Vec::new());
            } else if let Some(message) = line.strip_prefix("error\t") {
                let rest: Vec<&str> = lines.collect();
                let message = format!("{message}\n{}", rest.join("\n"));
                ran.error = Some(message.trim_end().to_string());
                break;
            }
        }
        if ran.error.is_none() && (!output.status.success() || ran.done < sections.len()) {
            let stderr = String::from_utf8_lossy(&output.stderr);
            ran.error = Some(format!(
                "the program that reaches the database stopped: {}",
                stderr.trim()
            ));
            ran.unsure = true;
        }
        ran.rows.pop();
        ran
    }
}

/// A number that changes with `text`, to tell a runner built from it.
fn stamp_of(text: &str) -> u64 {
    // FNV-1a: the same in every run, unlike std's hasher.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers from a list, and records the questions.
    struct Script {
        answers: Vec<bool>,
        asked: Vec<String>,
    }

    impl Ask for Script {
        fn can(&self) -> bool {
            true
        }

        fn yes(&mut self, question: &str) -> bool {
            self.asked.push(question.to_string());
            if self.answers.is_empty() {
                false
            } else {
                self.answers.remove(0)
            }
        }
    }

    fn column(name: &str) -> SnapColumn {
        SnapColumn {
            name: name.into(),
            ty: "text".into(),
            nullable: true,
            primary: false,
            identity: false,
            unique: false,
            default: None,
            checks: Vec::new(),
            references: None,
            kind: None,
        }
    }

    fn table(name: &str, columns: &[&str]) -> SnapTable {
        SnapTable {
            name: name.into(),
            columns: columns.iter().map(|c| column(c)).collect(),
            indexes: Vec::new(),
        }
    }

    #[test]
    fn a_terminal_is_asked_about_renames_and_losses() {
        let old = Snapshot {
            tables: vec![
                table("users", &["id", "email", "age"]),
                table("posts", &["id"]),
            ],
        };
        let new = Snapshot {
            tables: vec![table("users", &["id", "mail"]), table("articles", &["id"])],
        };
        // `posts` is `articles`; `email` is `mail`; dropping `age` is fine.
        let mut ask = Script {
            answers: vec![true, true, true],
            asked: Vec::new(),
        };
        let diff = settle(&old, &new, &Options::default(), &mut ask)
            .ok()
            .unwrap();
        assert_eq!(
            ask.asked,
            [
                "Is the table `posts` renamed to `articles`?",
                "Is the column `users.email` renamed to `mail`?",
                "Drops the column `users.age` and its values. Go on?",
            ]
        );
        assert_eq!(diff.changed.len(), 2);
        assert!(diff.dropped.is_empty() && diff.created.is_empty());
        // No to each: the loss is refused, so nothing is written.
        let mut ask = Script {
            answers: Vec::new(),
            asked: Vec::new(),
        };
        let Err(Failure::Failed(message)) = settle(&old, &new, &Options::default(), &mut ask)
        else {
            panic!("refused");
        };
        assert!(
            message.contains("--allow-loss posts --allow-loss users.email"),
            "{message}"
        );
        assert_eq!(ask.asked.len(), 6, "{:?}", ask.asked);
    }

    #[test]
    fn options() {
        let args = |line: &str| -> Vec<String> { line.split(' ').map(String::from).collect() };
        let o =
            Options::parse(&args("generate main --rename a=b --allow-loss=t.c --check")).unwrap();
        assert_eq!(
            (o.command.as_str(), o.schema.as_deref()),
            ("generate", Some("main"))
        );
        assert_eq!(o.renames, [("a".to_string(), "b".to_string())]);
        assert_eq!(o.allowed, ["t.c"]);
        assert!(o.check);
        assert!(Options::parse(&args("migrate --check")).is_err());
        assert!(Options::parse(&args("generate --url x")).is_err());
        assert!(Options::parse(&args("push --rename ab")).is_err());
        assert!(Options::parse(&args("migrate --url")).is_err());
    }

    #[test]
    fn a_label_is_lowercase_letters_digits_dash_and_underscore() {
        let args = |line: &str| -> Vec<String> { line.split(' ').map(String::from).collect() };
        let o = Options::parse(&args("generate --name add_bio-2")).unwrap();
        assert_eq!(o.name.as_deref(), Some("add_bio-2"));
        let o = Options::parse(&args("generate main --name=init")).unwrap();
        assert_eq!(o.name.as_deref(), Some("init"));
        for bad in ["Add_Bio", "add bio", "add.bio", "añadir", "a/b", ""] {
            let given = vec!["generate".to_string(), format!("--name={bad}")];
            let message = Options::parse(&given).unwrap_err();
            assert!(
                message.contains("lowercase letters, digits, `-` and `_`"),
                "{bad}: {message}"
            );
        }
        assert!(Options::parse(&args("generate --name")).is_err());
        assert!(Options::parse(&args("migrate --name x")).is_err());
        assert!(Options::parse(&args("push --name x")).is_err());
        assert!(Options::parse(&args("generate --check --name x")).is_err());
    }

    #[test]
    fn labels() {
        let old = Snapshot {
            tables: vec![table("users", &["id"])],
        };
        let new = Snapshot {
            tables: vec![table("users", &["id", "bio"])],
        };
        let diff = migrate::diff(&old, &new, &Renames::default());
        assert_eq!(label(&diff, false), "add_users_bio");
        assert_eq!(label(&diff, true), "init");
        let more = Snapshot {
            tables: vec![table("users", &["id", "bio", "age"])],
        };
        let diff = migrate::diff(&old, &more, &Renames::default());
        assert_eq!(label(&diff, false), "add_users_bio_and_more");
    }
}
