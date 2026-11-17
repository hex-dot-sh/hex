//! SQLite for `hex/sqlite` (T134, D86), through `rusqlite` with SQLite
//! bundled. `src/driver.hex` turns these functions into a `Sql.t`.
//!
//! A database keeps a few connections and lends one to each call, which
//! runs off the scheduler (`#[export(blocking)]`). An in-memory database
//! has one connection, since each connection would be a database of its
//! own; a call waits while a transaction holds it.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use hex_ffi::{export, opaque, record, variant, Bytes};
use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{ffi, Connection, OpenFlags};

/// A value of a column or an argument. `Sql.Bool` is sent as `Int`, since
/// SQLite stores booleans as 0 and 1.
#[variant]
pub enum Value {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Blob(Bytes),
}

/// What a statement gives: `changed` rows, and the rowid `inserted` by an
/// `INSERT` or `REPLACE` that changed a row.
#[record]
pub struct Answer {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    pub changed: i64,
    pub inserted: Option<i64>,
}

/// Why a call failed: SQLite's code, such as `SQLITE_CONSTRAINT_UNIQUE`,
/// or `""` when the database could not be reached at all.
#[record]
pub struct Failure {
    pub code: String,
    pub message: String,
}

struct Pool {
    idle: Vec<Connection>,
    /// Connections open, idle or lent.
    open: usize,
    closed: bool,
}

struct Shared {
    path: String,
    flags: OpenFlags,
    /// How many connections it may open.
    most: usize,
    pool: Mutex<Pool>,
    returned: Condvar,
    /// Whether a connection of this database is writing: writers take
    /// turns here, in order, rather than in SQLite's busy handler, which
    /// polls with growing sleeps and let some wait past its timeout.
    writing: Mutex<bool>,
    written: Condvar,
}

/// How long a write waits for the others before it fails with
/// SQLITE_BUSY, rather than waiting forever for a write that never ends
/// (such as a transaction of the same task).
const WRITE_WAIT: Duration = Duration::from_secs(30);

fn take_writer(shared: &Shared) -> Result<(), Failure> {
    let mut writing = shared.writing.lock().unwrap_or_else(|e| e.into_inner());
    let start = std::time::Instant::now();
    while *writing {
        let left = WRITE_WAIT.saturating_sub(start.elapsed());
        if left.is_zero() {
            return Err(Failure {
                code: "SQLITE_BUSY".to_string(),
                message: format!(
                    "another write to this database has gone on for {} s; \
                     inside a transaction, write through its database",
                    WRITE_WAIT.as_secs()
                ),
            });
        }
        writing = shared
            .written
            .wait_timeout(writing, left)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
    *writing = true;
    Ok(())
}

fn free_writer(shared: &Shared) {
    *shared.writing.lock().unwrap_or_else(|e| e.into_inner()) = false;
    shared.written.notify_one();
}

/// A database, as `Sqlite.Driver.connect` opens it.
#[opaque]
pub struct Database {
    shared: Arc<Shared>,
}

/// One connection inside a transaction, from `begin`. Dropped without
/// `finish`, it rolls back.
#[opaque]
pub struct Transaction {
    shared: Arc<Shared>,
    connection: Mutex<Option<Connection>>,
}

impl Drop for Transaction {
    fn drop(&mut self) {
        let taken = self.connection.get_mut().map(Option::take);
        if let Ok(Some(connection)) = taken {
            let _ = connection.execute_batch("ROLLBACK");
            give_back(&self.shared, connection);
            free_writer(&self.shared);
        }
    }
}

fn closed() -> Failure {
    Failure {
        code: String::new(),
        message: "the database is closed".to_string(),
    }
}

fn failure(e: rusqlite::Error) -> Failure {
    match e {
        rusqlite::Error::SqliteFailure(error, message) => Failure {
            code: code_name(error.extended_code),
            message: message.unwrap_or_else(|| error.to_string()),
        },
        other => Failure {
            code: "SQLITE_MISUSE".to_string(),
            message: other.to_string(),
        },
    }
}

/// The name SQLite gives an (extended) result code, as Turso's
/// `LibsqlError.code` does.
fn code_name(code: i32) -> String {
    let name = match code {
        ffi::SQLITE_CONSTRAINT_UNIQUE => "SQLITE_CONSTRAINT_UNIQUE",
        ffi::SQLITE_CONSTRAINT_PRIMARYKEY => "SQLITE_CONSTRAINT_PRIMARYKEY",
        ffi::SQLITE_CONSTRAINT_NOTNULL => "SQLITE_CONSTRAINT_NOTNULL",
        ffi::SQLITE_CONSTRAINT_FOREIGNKEY => "SQLITE_CONSTRAINT_FOREIGNKEY",
        ffi::SQLITE_CONSTRAINT_CHECK => "SQLITE_CONSTRAINT_CHECK",
        ffi::SQLITE_CONSTRAINT_TRIGGER => "SQLITE_CONSTRAINT_TRIGGER",
        ffi::SQLITE_CONSTRAINT_DATATYPE => "SQLITE_CONSTRAINT_DATATYPE",
        ffi::SQLITE_BUSY_SNAPSHOT => "SQLITE_BUSY_SNAPSHOT",
        ffi::SQLITE_READONLY_DBMOVED => "SQLITE_READONLY_DBMOVED",
        ffi::SQLITE_CANTOPEN_ISDIR => "SQLITE_CANTOPEN_ISDIR",
        _ => match code & 0xff {
            ffi::SQLITE_ERROR => "SQLITE_ERROR",
            ffi::SQLITE_INTERNAL => "SQLITE_INTERNAL",
            ffi::SQLITE_PERM => "SQLITE_PERM",
            ffi::SQLITE_ABORT => "SQLITE_ABORT",
            ffi::SQLITE_BUSY => "SQLITE_BUSY",
            ffi::SQLITE_LOCKED => "SQLITE_LOCKED",
            ffi::SQLITE_NOMEM => "SQLITE_NOMEM",
            ffi::SQLITE_READONLY => "SQLITE_READONLY",
            ffi::SQLITE_INTERRUPT => "SQLITE_INTERRUPT",
            ffi::SQLITE_IOERR => "SQLITE_IOERR",
            ffi::SQLITE_CORRUPT => "SQLITE_CORRUPT",
            ffi::SQLITE_FULL => "SQLITE_FULL",
            ffi::SQLITE_CANTOPEN => "SQLITE_CANTOPEN",
            ffi::SQLITE_PROTOCOL => "SQLITE_PROTOCOL",
            ffi::SQLITE_SCHEMA => "SQLITE_SCHEMA",
            ffi::SQLITE_TOOBIG => "SQLITE_TOOBIG",
            ffi::SQLITE_CONSTRAINT => "SQLITE_CONSTRAINT",
            ffi::SQLITE_MISMATCH => "SQLITE_MISMATCH",
            ffi::SQLITE_MISUSE => "SQLITE_MISUSE",
            ffi::SQLITE_RANGE => "SQLITE_RANGE",
            ffi::SQLITE_NOTADB => "SQLITE_NOTADB",
            _ => return format!("SQLITE_{code}"),
        },
    };
    name.to_string()
}

/// The file of a URL: `file:app.db`, `sqlite:app.db`, `file:///tmp/a.db`,
/// or `:memory:` after either scheme, as Turso's client takes them.
fn path_of(url: &str) -> Result<String, Failure> {
    let rest = match url.find(':') {
        Some(at) => &url[at + 1..],
        None => url,
    };
    let rest = match rest.strip_prefix("//") {
        // `file:///tmp/a.db` and `file://localhost/tmp/a.db`.
        Some(after) if after.starts_with('/') => after,
        Some(after) => match after.strip_prefix("localhost/") {
            Some(path) => &after[after.len() - path.len() - 1..],
            None => after,
        },
        None => rest,
    };
    let rest = rest.split('#').next().unwrap_or("");
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    if path.is_empty() {
        return Err(Failure {
            code: String::new(),
            message: format!(
                "\"{url}\" names no database file; write sqlite:app.db, \
                 or sqlite::memory: for one in memory"
            ),
        });
    }
    if query.is_empty() {
        Ok(path.to_string())
    } else {
        // SQLite reads `?mode=ro` and the like from a `file:` URI.
        Ok(format!("file:{path}?{query}"))
    }
}

fn open_connection(shared: &Shared) -> Result<Connection, Failure> {
    // Not reaching the file is a failure to connect, with no code of its
    // own; SQLite's code goes in the message.
    let connection = Connection::open_with_flags(&shared.path, shared.flags).map_err(|e| {
        let f = failure(e);
        let path = &shared.path;
        let message = f
            .message
            .strip_suffix(&format!(": {path}"))
            .unwrap_or(&f.message);
        Failure {
            code: String::new(),
            message: format!("cannot open {path}: {message} ({})", f.code),
        }
    })?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(failure)?;
    // Enough for an ordinary program's statements. Past this, the least
    // recently used one is prepared again.
    connection.set_prepared_statement_cache_capacity(256);
    Ok(connection)
}

/// A connection of the database's, waiting while all of them are lent.
fn lend(shared: &Shared) -> Result<Connection, Failure> {
    let mut pool = shared.pool.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if pool.closed {
            return Err(closed());
        }
        if let Some(connection) = pool.idle.pop() {
            return Ok(connection);
        }
        if pool.open < shared.most {
            pool.open += 1;
            drop(pool);
            let opened = open_connection(shared);
            if opened.is_err() {
                let mut pool = shared.pool.lock().unwrap_or_else(|e| e.into_inner());
                pool.open -= 1;
                shared.returned.notify_one();
            }
            return opened;
        }
        pool = shared
            .returned
            .wait(pool)
            .unwrap_or_else(|e| e.into_inner());
    }
}

fn give_back(shared: &Shared, connection: Connection) {
    let mut pool = shared.pool.lock().unwrap_or_else(|e| e.into_inner());
    if pool.closed {
        pool.open -= 1;
        drop(pool);
        drop(connection);
        return;
    }
    pool.idle.push(connection);
    drop(pool);
    shared.returned.notify_one();
}

/// An argument as SQLite binds it, borrowed: a statement that ran into a
/// lock may run again with the same arguments.
fn stored(value: &Value) -> ToSqlOutput<'_> {
    ToSqlOutput::Borrowed(match value {
        Value::Null => ValueRef::Null,
        Value::Int(n) => ValueRef::Integer(*n),
        Value::Float(f) => ValueRef::Real(*f),
        Value::Text(s) => ValueRef::Text(s.as_bytes()),
        Value::Blob(b) => ValueRef::Blob(b.as_slice()),
    })
}

fn read(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) => Value::Int(n),
        ValueRef::Real(f) => Value::Float(f),
        ValueRef::Text(t) => Value::Text(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Value::Blob(Bytes::from(b.to_vec())),
    }
}

/// Whether `sql` starts with `INSERT` or `REPLACE`, after spaces and
/// comments.
fn inserts(sql: &str) -> bool {
    let mut rest = sql.trim_start();
    loop {
        if let Some(after) = rest.strip_prefix("--") {
            rest = after.split_once('\n').map(|(_, r)| r).unwrap_or("");
        } else if let Some(after) = rest.strip_prefix("/*") {
            rest = after.split_once("*/").map(|(_, r)| r).unwrap_or("");
        } else {
            break;
        }
        rest = rest.trim_start();
    }
    let word: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    word.eq_ignore_ascii_case("insert") || word.eq_ignore_ascii_case("replace")
}

/// `1 argument`, `2 arguments`; `1 was`, `2 were`.
fn counted(n: usize, word: &str) -> String {
    match (n, word) {
        (1, _) => format!("1 {word}"),
        (_, "was") => format!("{n} were"),
        _ => format!("{n} {word}s"),
    }
}

/// Runs a statement; `shared` is the database's, unless the statement is
/// part of a transaction, which already holds the turn to write.
fn run(
    shared: Option<&Shared>,
    connection: &Connection,
    sql: &str,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
) -> Result<Answer, Failure> {
    let Some(shared) = shared else {
        let mut statement = cached(connection, sql)?;
        return run_prepared(connection, &mut statement, sql, &args, &names, &named);
    };
    // Reading takes SQLite's shared lock, and so does preparing, which
    // reads the schema on a new connection. While other connections write
    // one after another, SQLite's busy handler can find the file locked
    // each time it looks, until `busy_timeout` ends: a connection opened
    // while tasks wrote got SQLITE_BUSY so. Such a read waits for the turn
    // to write, when no write of this database holds the file, and runs
    // again; it has changed nothing yet.
    match run_outside(shared, connection, sql, &args, &names, &named, false) {
        Err(Stopped::Reading(f)) if f.code == "SQLITE_BUSY" => {
            take_writer(shared)?;
            let answer = run_outside(shared, connection, sql, &args, &names, &named, true);
            free_writer(shared);
            answer.map_err(Stopped::failure)
        }
        answer => answer.map_err(Stopped::failure),
    }
}

/// Where a statement outside a transaction failed: while reading, before
/// it wrote anything, or while writing.
enum Stopped {
    Reading(Failure),
    Writing(Failure),
}

impl Stopped {
    fn failure(self) -> Failure {
        match self {
            Stopped::Reading(f) | Stopped::Writing(f) => f,
        }
    }
}

/// Runs a statement outside a transaction; `held` says whether this call
/// holds the turn to write already.
fn run_outside(
    shared: &Shared,
    connection: &Connection,
    sql: &str,
    args: &[Value],
    names: &[String],
    named: &[Value],
    held: bool,
) -> Result<Answer, Stopped> {
    // Prepared once per connection and kept: the same text is parsed and
    // checked against the schema only the first time it runs here.
    let mut statement = cached(connection, sql).map_err(Stopped::Reading)?;
    if statement.readonly() {
        return run_prepared(connection, &mut statement, sql, args, names, named)
            .map_err(Stopped::Reading);
    }
    // A write takes the write lock first. Otherwise it starts as a reader,
    // and SQLite refuses the reader's upgrade at once while another
    // connection writes, without waiting for `busy_timeout`: with tasks
    // writing one file, some got SQLITE_BUSY.
    if !connection.is_autocommit() {
        return run_prepared(connection, &mut statement, sql, args, names, named)
            .map_err(Stopped::Writing);
    }
    if !held {
        take_writer(shared).map_err(Stopped::Writing)?;
    }
    let answer = connection
        .execute_batch("BEGIN IMMEDIATE")
        .map_err(failure)
        .and_then(|()| {
            let answer = run_prepared(connection, &mut statement, sql, args, names, named);
            let ended = match answer {
                Ok(_) => connection.execute_batch("COMMIT").map_err(failure),
                Err(_) => Ok(()),
            };
            if answer.is_err() || ended.is_err() {
                let _ = connection.execute_batch("ROLLBACK");
            }
            ended.and(answer)
        });
    if !held {
        free_writer(shared);
    }
    answer.map_err(Stopped::Writing)
}

/// The statement for `sql` on `connection`, taken from its cache when this
/// text has run here before. Dropping it puts the statement back.
fn cached<'a>(
    connection: &'a Connection,
    sql: &str,
) -> Result<rusqlite::CachedStatement<'a>, Failure> {
    connection.prepare_cached(sql).map_err(failure)
}

fn run_prepared(
    connection: &Connection,
    statement: &mut rusqlite::Statement<'_>,
    sql: &str,
    args: &[Value],
    names: &[String],
    named: &[Value],
) -> Result<Answer, Failure> {
    let wanted = statement.parameter_count();
    let given = args.len();
    for (i, value) in args.iter().enumerate() {
        if i >= wanted {
            break;
        }
        statement
            .raw_bind_parameter(i + 1, stored(value))
            .map_err(failure)?;
    }
    if given != wanted && names.is_empty() {
        return Err(Failure {
            code: "SQLITE_RANGE".to_string(),
            message: format!(
                "the statement takes {}, and {} given",
                counted(wanted, "argument"),
                counted(given, "was")
            ),
        });
    }
    for (name, value) in names.iter().zip(named) {
        let at = [":", "@", "$"].iter().find_map(|sigil| {
            statement
                .parameter_index(&format!("{sigil}{name}"))
                .ok()
                .flatten()
        });
        // A named argument the statement does not use is left out, so one
        // record's `toSql` serves every statement about it.
        if let Some(at) = at {
            statement
                .raw_bind_parameter(at, stored(value))
                .map_err(failure)?;
        }
    }
    let columns: Vec<String> = statement.column_names().map(String::from).collect();
    let width = columns.len();
    let mut rows = Vec::new();
    {
        let mut found = statement.raw_query();
        while let Some(row) = found.next().map_err(failure)? {
            let mut values = Vec::with_capacity(width);
            for i in 0..width {
                values.push(read(row.get_ref(i).map_err(failure)?));
            }
            rows.push(values);
        }
    }
    let changed = if statement.readonly() {
        0
    } else {
        connection.changes() as i64
    };
    let inserted = (changed > 0 && inserts(sql)).then(|| connection.last_insert_rowid());
    Ok(Answer {
        columns,
        rows,
        changed,
        inserted,
    })
}

/// Opens the database at `url` (`sqlite:` or `file:`), creating its file.
#[export(blocking)]
pub fn connect(url: String) -> Result<Database, Failure> {
    let path = path_of(&url)?;
    let memory = path == ":memory:";
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let most = if memory {
        1
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 8)
    };
    let shared = Shared {
        path,
        flags,
        most,
        pool: Mutex::new(Pool {
            idle: Vec::new(),
            open: 1,
            closed: false,
        }),
        returned: Condvar::new(),
        writing: Mutex::new(false),
        written: Condvar::new(),
    };
    // The first connection is opened now, so a bad path fails here.
    let first = open_connection(&shared)?;
    shared.pool.lock().unwrap().idle.push(first);
    Ok(Database {
        shared: Arc::new(shared),
    })
}

/// Runs one statement with positional `args`, and `named` values for the
/// `:name`, `@name` or `$name` placeholders in `names`.
#[export(blocking)]
pub fn execute(
    db: &Database,
    sql: String,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
) -> Result<Answer, Failure> {
    let connection = lend(&db.shared)?;
    let answer = run(Some(&db.shared), &connection, &sql, args, names, named);
    give_back(&db.shared, connection);
    answer
}

/// Runs statements separated by `;`, with no arguments.
#[export(blocking)]
pub fn execute_multiple(db: &Database, sql: String) -> Result<i64, Failure> {
    let connection = lend(&db.shared)?;
    let done = take_writer(&db.shared).and_then(|()| {
        let done = connection.execute_batch(&sql).map_err(failure);
        free_writer(&db.shared);
        done
    });
    give_back(&db.shared, connection);
    done.map(|()| 0)
}

/// A connection inside `BEGIN IMMEDIATE`, as Turso's write transaction.
#[export(blocking)]
pub fn begin(db: &Database) -> Result<Transaction, Failure> {
    let connection = lend(&db.shared)?;
    if let Err(f) = take_writer(&db.shared) {
        give_back(&db.shared, connection);
        return Err(f);
    }
    if let Err(e) = connection.execute_batch("BEGIN IMMEDIATE") {
        give_back(&db.shared, connection);
        free_writer(&db.shared);
        return Err(failure(e));
    }
    Ok(Transaction {
        shared: db.shared.clone(),
        connection: Mutex::new(Some(connection)),
    })
}

fn within<T>(
    tx: &Transaction,
    f: impl FnOnce(&Connection) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let held = tx.connection.lock().unwrap_or_else(|e| e.into_inner());
    match held.as_ref() {
        Some(connection) => f(connection),
        None => Err(Failure {
            code: String::new(),
            message: "the transaction has ended".to_string(),
        }),
    }
}

#[export(blocking)]
pub fn tx_execute(
    tx: &Transaction,
    sql: String,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
) -> Result<Answer, Failure> {
    within(tx, |connection| {
        run(None, connection, &sql, args, names, named)
    })
}

#[export(blocking)]
pub fn tx_execute_multiple(tx: &Transaction, sql: String) -> Result<i64, Failure> {
    within(tx, |connection| {
        connection.execute_batch(&sql).map_err(failure)?;
        Ok(0)
    })
}

/// Commits (`commit` is 1) or rolls back the transaction, and gives its
/// connection back.
#[export(blocking)]
pub fn finish(tx: &Transaction, commit: i64) -> Result<i64, Failure> {
    let taken = tx
        .connection
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some(connection) = taken else {
        return Err(Failure {
            code: String::new(),
            message: "the transaction has ended".to_string(),
        });
    };
    let sql = if commit == 1 { "COMMIT" } else { "ROLLBACK" };
    let done = connection.execute_batch(sql).map_err(failure);
    if done.is_err() && commit == 1 {
        let _ = connection.execute_batch("ROLLBACK");
    }
    give_back(&tx.shared, connection);
    free_writer(&tx.shared);
    done.map(|()| 0)
}

/// Closes the idle connections; the others close when they come back.
#[export]
pub fn close(db: &Database) -> i64 {
    let mut pool = db.shared.pool.lock().unwrap_or_else(|e| e.into_inner());
    pool.closed = true;
    let idle = std::mem::take(&mut pool.idle);
    pool.open -= idle.len();
    drop(pool);
    db.shared.returned.notify_all();
    drop(idle);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(url: &str) -> String {
        path_of(url).unwrap_or_else(|f| panic!("{}", f.message))
    }

    #[test]
    fn paths_of_urls() {
        assert_eq!(path("sqlite:app.db"), "app.db");
        assert_eq!(path("file:app.db"), "app.db");
        assert_eq!(path("file:///tmp/a.db"), "/tmp/a.db");
        assert_eq!(path("file://localhost/tmp/a.db"), "/tmp/a.db");
        assert_eq!(path("sqlite::memory:"), ":memory:");
        assert_eq!(path("file:data/x.db?mode=ro"), "file:data/x.db?mode=ro");
        assert!(path_of("sqlite:").is_err());
    }

    #[test]
    fn a_statement_run_again_uses_the_new_arguments() {
        let db = connect("sqlite::memory:".into()).unwrap_or_else(|f| panic!("{}", f.message));
        let ran = |sql: &str, args: Vec<Value>| {
            execute(&db, sql.into(), args, vec![], vec![])
                .unwrap_or_else(|f| panic!("{}", f.message))
        };
        let insert = "INSERT INTO t (id, n) VALUES (?, ?)";
        let select = "SELECT n FROM t WHERE id = ?";
        ran("CREATE TABLE t (id INTEGER PRIMARY KEY, n INTEGER)", vec![]);
        for (id, n) in [(1, 10), (2, 20)] {
            ran(insert, vec![Value::Int(id), Value::Int(n)]);
        }
        // The second run must not keep the first run's bound id.
        let rows = |id: i64| ran(select, vec![Value::Int(id)]).rows;
        assert!(matches!(rows(1).as_slice(), [row] if matches!(row.as_slice(), [Value::Int(10)])));
        assert!(matches!(rows(2).as_slice(), [row] if matches!(row.as_slice(), [Value::Int(20)])));
        assert!(rows(3).is_empty());
    }

    #[test]
    fn statements_that_insert() {
        assert!(inserts("insert into t values (1)"));
        assert!(inserts("  -- note\n /* x */ REPLACE INTO t VALUES (1)"));
        assert!(!inserts("update t set a = 1"));
        assert!(!inserts("insertion"));
    }
}
