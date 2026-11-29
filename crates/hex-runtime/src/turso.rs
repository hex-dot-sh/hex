//! Turso for `hex/turso` (T247, D198): SQLite written again in Rust (the
//! crate `turso`), whose MVCC mode lets transactions write at once
//! (`BEGIN CONCURRENT`). `lib/hex/Turso.hex` turns these functions into a
//! `Turso.t`; the values, answers and failures are those of `Sqlite`
//! ([`crate::sqlite`]). A program that does not name `Turso` calls none of
//! them, and the linker leaves Turso's code out of it.
//!
//! The crate's calls are `Future`s, but its io reads, writes and syncs the
//! file inside `poll` (T246), so each call here is a blocking one
//! (`#[export(blocking)]`) that runs its future to the end with
//! [`block_on`].
//!
//! A database lends a connection to each call, and keeps a few for the
//! next calls; a call opens another when every one is lent, rather than
//! wait. All of them see one database, also in memory. Two modes:
//!
//! - **MVCC** (`PRAGMA journal_mode = 'mvcc'`, the default): a
//!   transaction is `BEGIN CONCURRENT`, and transactions write at once. One
//!   that writes a row another changed since it began fails at that
//!   statement with a conflict, `SQLITE_BUSY_SNAPSHOT`, and the engine
//!   rolls it back; [`Transaction`] remembers it, refuses the statements
//!   after it, and `finish` gives it, so `Sql.transaction` sees it whatever
//!   the transaction's function made of it (D198 P5, P6). A statement
//!   outside a transaction waits for the others through `busy_timeout`.
//! - **WAL** (`~mvcc=false`): one writer at a time, as in SQLite; writers
//!   take turns in order on a queue of the database's, as `Sqlite`'s do,
//!   and a transaction is `BEGIN IMMEDIATE`.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

use hex_ffi::{export, opaque, Bytes};
use turso::{Builder, Connection};

use crate::sqlite::{counted, inserts, path_of, Answer, Failure, Value};

/// Arguments as the crate binds them: by position, or, when a named one is
/// used, each by its placeholder (`?1`, `:name`).
enum Params {
    Positional(Vec<turso::Value>),
    Named(Vec<(String, turso::Value)>),
}

/// Runs `future` on this thread to its end. The default io of `turso` does
/// its work inside `poll`, so a `Pending` comes after the io it waited
/// for has run (`Statement::step` runs it first): polled again at once, or
/// after a short park while it keeps waiting, such as for a busy file.
fn block_on<F: Future>(future: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    thread_local! {
        /// This thread's waker, made once rather than for every call.
        static WAKER: Waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    }
    let mut future = std::pin::pin!(future);
    let waker = WAKER.with(Waker::clone);
    let mut cx = Context::from_waker(&waker);
    let mut pending = 0u32;
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return value,
            Poll::Pending if pending < 64 => {
                pending += 1;
                std::thread::yield_now();
            }
            Poll::Pending => std::thread::park_timeout(Duration::from_micros(200)),
        }
    }
}

/// The text by which the crate tells a write-write conflict: the general
/// `Error` variant, with no code of its own (T246). The test
/// `a_conflict_is_told_by_its_text` fails when an update changes it.
const CONFLICT: &str = "Write-write conflict";

/// The code of a conflict, as SQLite's for a snapshot too old to write
/// (D198 P5).
const BUSY_SNAPSHOT: &str = "SQLITE_BUSY_SNAPSHOT";

fn failure(e: turso::Error) -> Failure {
    let (code, message) = match e {
        turso::Error::Busy(m) => ("SQLITE_BUSY", m),
        turso::Error::BusySnapshot(m) => (BUSY_SNAPSHOT, m),
        turso::Error::Interrupt(m) => ("SQLITE_INTERRUPT", m),
        turso::Error::Error(m) if m.contains(CONFLICT) => (BUSY_SNAPSHOT, m),
        // SQLite's message, without the stage of Turso's that found it.
        turso::Error::Error(m) => match m.strip_prefix("Parse error: ") {
            Some(rest) => ("SQLITE_ERROR", rest.to_string()),
            None => ("SQLITE_ERROR", m),
        },
        turso::Error::Misuse(m) => ("SQLITE_MISUSE", m),
        turso::Error::Constraint(m) => (constraint(&m), m),
        turso::Error::Readonly(m) => ("SQLITE_READONLY", m),
        turso::Error::DatabaseFull(m) => ("SQLITE_FULL", m),
        turso::Error::NotAdb(m) => ("SQLITE_NOTADB", m),
        turso::Error::Corrupt(m) => ("SQLITE_CORRUPT", m),
        turso::Error::IoError(..) => ("SQLITE_IOERR", e.to_string()),
        other => ("SQLITE_MISUSE", other.to_string()),
    };
    Failure {
        code: code.to_string(),
        message,
    }
}

/// SQLite's extended code of a constraint, from the message, since the
/// crate gives the kind of error alone (T246).
fn constraint(message: &str) -> &'static str {
    let kinds = [
        ("UNIQUE constraint failed", "SQLITE_CONSTRAINT_UNIQUE"),
        ("NOT NULL constraint failed", "SQLITE_CONSTRAINT_NOTNULL"),
        (
            "FOREIGN KEY constraint failed",
            "SQLITE_CONSTRAINT_FOREIGNKEY",
        ),
        ("CHECK constraint failed", "SQLITE_CONSTRAINT_CHECK"),
        (
            "PRIMARY KEY constraint failed",
            "SQLITE_CONSTRAINT_PRIMARYKEY",
        ),
    ];
    (kinds.iter())
        .find(|(text, _)| message.contains(text))
        .map_or("SQLITE_CONSTRAINT", |(_, code)| code)
}

fn closed() -> Failure {
    Failure {
        code: String::new(),
        message: "the database is closed".to_string(),
    }
}

fn again(f: &Failure) -> Failure {
    Failure {
        code: f.code.clone(),
        message: f.message.clone(),
    }
}

fn ended() -> Failure {
    Failure {
        code: String::new(),
        message: "the transaction has ended".to_string(),
    }
}

/// How long a write waits for the others in WAL mode before it fails with
/// SQLITE_BUSY, as `Sqlite`'s does.
const WRITE_WAIT: Duration = Duration::from_secs(30);

struct Shared {
    database: turso::Database,
    /// MVCC (`BEGIN CONCURRENT`), or WAL with one writer at a time.
    mvcc: bool,
    /// As many connections as it keeps when no call has them.
    most: usize,
    /// The connections no call has.
    idle: Mutex<Vec<Connection>>,
    closed: AtomicBool,
    /// In WAL mode, whether a connection of this database writes: writers
    /// take turns here, in order.
    writing: Mutex<bool>,
    written: Condvar,
}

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

/// A database, as `Turso.connect` opens it.
#[opaque]
pub struct Database {
    shared: Arc<Shared>,
}

/// One connection inside a transaction, from `begin`. Dropped without
/// `finish`, it rolls back.
#[opaque]
pub struct Transaction {
    shared: Arc<Shared>,
    held: Mutex<Held>,
    /// Whether foreign keys are off on the connection while it runs, for
    /// a migration (`beginMigration`, T228).
    migration: bool,
}

struct Held {
    /// The connection, until the transaction ends.
    connection: Option<Connection>,
    /// The failure that ended the transaction inside the engine, such as
    /// a conflict: the statements after it are refused with it, and
    /// `finish` gives it.
    lost: Option<Failure>,
}

impl Drop for Transaction {
    fn drop(&mut self) {
        let taken = self.held.get_mut().map(|h| h.connection.take());
        if let Ok(Some(connection)) = taken {
            let _ = block_on(connection.execute_batch("ROLLBACK"));
            if self.migration {
                let _ = block_on(connection.execute_batch(KEYS_ON));
            }
            give_back(&self.shared, connection);
            if !self.shared.mvcc {
                free_writer(&self.shared);
            }
        }
    }
}

/// Foreign keys on again after a migration; `foreign_keys` cannot change
/// inside a transaction.
const KEYS_ON: &str = "PRAGMA foreign_keys = ON";

fn open_connection(shared: &Shared) -> Result<Connection, Failure> {
    let connection = shared.database.connect().map_err(failure)?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(failure)?;
    // As `Sqlite`'s: references and `on delete` hold (D181).
    block_on(connection.execute_batch(KEYS_ON)).map_err(failure)?;
    Ok(connection)
}

/// A connection of the database's: an idle one, or a new one when every
/// one is lent. A call never waits here for another to give one back: the
/// task that holds one in a transaction may need this worker to go on,
/// as a task that sleeps inside its transaction does (T247), and with
/// every worker waiting for a connection none would come back.
fn lend(shared: &Shared) -> Result<Connection, Failure> {
    let idle = {
        let mut idle = shared.idle.lock().unwrap_or_else(|e| e.into_inner());
        if shared.closed.load(Ordering::SeqCst) {
            return Err(closed());
        }
        idle.pop()
    };
    match idle {
        Some(connection) => Ok(connection),
        None => open_connection(shared),
    }
}

/// Keeps `connection` for the next call, unless as many are kept already.
fn give_back(shared: &Shared, connection: Connection) {
    let mut idle = shared.idle.lock().unwrap_or_else(|e| e.into_inner());
    if !shared.closed.load(Ordering::SeqCst) && idle.len() < shared.most {
        idle.push(connection);
    }
}

/// The placeholders of a statement, as SQLite numbers them: the largest
/// number, and the names (`:a`, `@a`, `$a`) in order. Quoted text and
/// comments hold none. The crate gives no count of its own (T246), and an
/// argument missing must be `SQLITE_RANGE`, as in `Sqlite`.
fn placeholders(sql: &str) -> (usize, Vec<String>) {
    let bytes = sql.as_bytes();
    let (mut most, mut names) = (0usize, Vec::<(String, usize)>::new());
    let mut i = 0;
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80;
    while i < bytes.len() {
        match bytes[i] {
            quote @ (b'\'' | b'"' | b'`') => {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == quote {
                        // A quote written twice stays inside.
                        if bytes.get(i + 1) == Some(&quote) {
                            i += 2;
                            continue;
                        }
                        break;
                    }
                    i += 1;
                }
                i += 1;
            }
            b'[' => {
                while i < bytes.len() && bytes[i] != b']' {
                    i += 1;
                }
                i += 1;
            }
            b'-' if bytes.get(i + 1) == Some(&b'-') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < bytes.len() && !(bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/')) {
                    i += 1;
                }
                i += 2;
            }
            b'?' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                most = match sql[start..i].parse::<usize>() {
                    Ok(n) => most.max(n),
                    Err(_) => most + 1,
                };
            }
            b':' | b'@' | b'$' if bytes.get(i + 1).is_some_and(|&c| word(c)) => {
                let start = i;
                i += 1;
                while i < bytes.len() && word(bytes[i]) {
                    i += 1;
                }
                let name = &sql[start..i];
                if !names.iter().any(|(n, _)| n == name) {
                    most += 1;
                    names.push((name.to_string(), most));
                }
            }
            c if word(c) => {
                // A word such as `a$b` or `x:y`'s left side: no placeholder
                // starts inside it.
                while i < bytes.len() && (word(bytes[i]) || bytes[i] == b'$') {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    (most, names.into_iter().map(|(n, _)| n).collect())
}

fn stored(value: Value) -> turso::Value {
    match value {
        Value::Null => turso::Value::Null,
        Value::Int(n) => turso::Value::Integer(n),
        Value::Float(f) => turso::Value::Real(f),
        Value::Text(s) => turso::Value::Text(s),
        Value::Blob(b) => turso::Value::Blob(b.as_slice().to_vec()),
    }
}

fn read(value: turso::Value) -> Value {
    match value {
        turso::Value::Null => Value::Null,
        turso::Value::Integer(n) => Value::Int(n),
        turso::Value::Real(f) => Value::Float(f),
        turso::Value::Text(t) => Value::Text(t),
        turso::Value::Blob(b) => Value::Blob(Bytes::from(b)),
    }
}

/// The arguments of a statement as the crate binds them: each positional
/// one by its number, and each named one the statement uses by its
/// placeholder. A named argument the statement does not use is left out,
/// as `Sqlite` does.
fn bound(
    sql: &str,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
) -> Result<Params, Failure> {
    let (wanted, written) = placeholders(sql);
    let given = args.len();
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
    let positional = args.into_iter().take(wanted).map(stored);
    let mut used = Vec::new();
    for (name, value) in names.iter().zip(named) {
        let at = [":", "@", "$"]
            .iter()
            .map(|sigil| format!("{sigil}{name}"))
            .find(|p| written.contains(p));
        if let Some(at) = at {
            used.push((at, stored(value)));
        }
    }
    if used.is_empty() {
        return Ok(Params::Positional(positional.collect()));
    }
    let mut params: Vec<_> = (positional.enumerate())
        .map(|(i, value)| (format!("?{}", i + 1), value))
        .collect();
    params.append(&mut used);
    Ok(Params::Named(params))
}

fn run(connection: &Connection, sql: &str, params: Params) -> Result<Answer, Failure> {
    block_on(async {
        let mut statement = connection.prepare_cached(sql).await?;
        let columns = statement.column_names();
        let width = columns.len();
        let mut rows = Vec::new();
        if width == 0 {
            // A statement that gives no rows, as most writes: run to the
            // end without reading rows.
            match params {
                Params::Positional(p) => statement.execute(p).await?,
                Params::Named(p) => statement.execute(p).await?,
            };
        } else {
            let mut found = match params {
                Params::Positional(p) => statement.query(p).await?,
                Params::Named(p) => statement.query(p).await?,
            };
            while let Some(row) = found.next().await? {
                let mut values = Vec::with_capacity(width);
                for i in 0..width {
                    values.push(read(row.get_value(i)?));
                }
                rows.push(values);
            }
        }
        let changed = statement.n_change() as i64;
        let inserted = (changed > 0 && inserts(sql)).then(|| connection.last_insert_rowid());
        Ok(Answer {
            columns,
            rows,
            changed,
            inserted,
        })
    })
    .map_err(failure)
}

/// Whether a statement only reads: it starts with `SELECT`, `VALUES`,
/// `EXPLAIN` or `PRAGMA`, or with `WITH` and writes nothing after. In WAL
/// mode the others take the turn to write first; one taken for a read
/// waits for its turn, and a write taken for a read waits in the
/// crate's busy handler instead.
fn reads(sql: &str) -> bool {
    let mut words = sql
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase);
    match words.next().as_deref() {
        Some("select" | "values" | "explain" | "pragma") => true,
        Some("with") => {
            !words.any(|w| matches!(w.as_str(), "insert" | "update" | "delete" | "replace"))
        }
        _ => false,
    }
}

/// Runs a statement outside a transaction.
fn run_outside(
    shared: &Shared,
    connection: &Connection,
    sql: &str,
    params: Params,
) -> Result<Answer, Failure> {
    if shared.mvcc || reads(sql) {
        return run(connection, sql, params);
    }
    // In WAL mode a write takes its turn and the write lock first, as
    // `Sqlite`'s does.
    take_writer(shared)?;
    let answer = block_on(connection.execute_batch("BEGIN IMMEDIATE"))
        .map_err(failure)
        .and_then(|()| {
            let answer = run(connection, sql, params);
            let ended = match answer {
                Ok(_) => block_on(connection.execute_batch("COMMIT")).map_err(failure),
                Err(_) => Ok(()),
            };
            if answer.is_err() || ended.is_err() {
                let _ = block_on(connection.execute_batch("ROLLBACK"));
            }
            ended.and(answer)
        });
    free_writer(shared);
    answer
}

/// Opens the database at `url` (`sqlite:` or `file:`, as `Sqlite`'s),
/// creating its file, in MVCC mode when `mvcc` is 1 and WAL mode
/// otherwise.
#[export(blocking)]
pub fn turso_open(url: String, mvcc: i64) -> Result<Database, Failure> {
    let path = path_of(&url)?;
    let (path, read_only) = match path.strip_prefix("file:").and_then(|p| p.split_once('?')) {
        Some((file, query)) => {
            let mut read_only = false;
            for pair in query.split('&') {
                match pair {
                    "mode=ro" => read_only = true,
                    "mode=rw" | "mode=rwc" => read_only = false,
                    _ => {
                        return Err(Failure {
                            code: String::new(),
                            message: format!(
                                "\"{url}\" asks for `{pair}`, which Turso does not take; \
                                 its URL takes `?mode=ro` alone"
                            ),
                        })
                    }
                }
            }
            (file.to_string(), read_only)
        }
        None => (path, false),
    };
    let built = block_on(Builder::new_local(&path).read_only(read_only).build());
    let database = built.map_err(|e| {
        // Turso locks the file for the process that opens it (D202).
        if matches!(&e, turso::Error::Error(m) if m.contains("locked by another process")) {
            return Failure {
                code: String::new(),
                message: format!(
                    "cannot open {path}: another program has it open; Turso lets one \
                     program open a file at a time"
                ),
            };
        }
        let (code, message) = match e {
            turso::Error::IoError(..) => (
                "SQLITE_CANTOPEN".to_string(),
                "unable to open database file".to_string(),
            ),
            other => {
                let f = failure(other);
                (f.code, f.message)
            }
        };
        Failure {
            code: String::new(),
            message: format!("cannot open {path}: {message} ({code})"),
        }
    })?;
    let most = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 8);
    let shared = Shared {
        database,
        mvcc: mvcc == 1,
        most,
        idle: Mutex::new(Vec::new()),
        closed: AtomicBool::new(false),
        writing: Mutex::new(false),
        written: Condvar::new(),
    };
    // The first connection sets the mode, which the file keeps: a file in
    // the other mode changes to this one, keeping its rows.
    let first = open_connection(&shared)?;
    let mode = if shared.mvcc { "'mvcc'" } else { "'wal'" };
    if !read_only {
        block_on(first.pragma_update("journal_mode", mode)).map_err(failure)?;
        // A new database's first page is made by the first transaction,
        // here, before any other connection: in turso 0.8.4 two connections
        // whose first transactions began at once could both make it, and
        // the second failed an assertion (`! self.db_initialized()`), as
        // tasks that migrated a new database did on Linux (T247).
        block_on(first.execute_batch("BEGIN IMMEDIATE; COMMIT")).map_err(failure)?;
    }
    shared
        .idle
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(first);
    Ok(Database {
        shared: Arc::new(shared),
    })
}

/// Runs one statement with positional `args`, and `named` values for the
/// `:name`, `@name` or `$name` placeholders in `names`.
#[export(blocking)]
pub fn turso_execute(
    db: &Database,
    sql: String,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
) -> Result<Answer, Failure> {
    let params = bound(&sql, args, names, named)?;
    let connection = lend(&db.shared)?;
    let answer = run_outside(&db.shared, &connection, &sql, params);
    give_back(&db.shared, connection);
    answer
}

/// Runs statements separated by `;`, with no arguments.
#[export(blocking)]
pub fn turso_execute_multiple(db: &Database, sql: String) -> Result<i64, Failure> {
    let connection = lend(&db.shared)?;
    let done = if db.shared.mvcc {
        block_on(connection.execute_batch(&sql)).map_err(failure)
    } else {
        take_writer(&db.shared).and_then(|()| {
            let done = block_on(connection.execute_batch(&sql)).map_err(failure);
            free_writer(&db.shared);
            done
        })
    };
    give_back(&db.shared, connection);
    done.map(|()| 0)
}

/// A connection inside a transaction: `BEGIN CONCURRENT` in MVCC mode,
/// `BEGIN IMMEDIATE` in WAL mode.
#[export(blocking)]
pub fn turso_begin(db: &Database) -> Result<Transaction, Failure> {
    begin(db, false)
}

/// [`turso_begin`] for a migration (T228): foreign keys off on its
/// connection until it ends, and checked before it commits, as `Sqlite`'s.
#[export(blocking)]
pub fn turso_begin_migration(db: &Database) -> Result<Transaction, Failure> {
    begin(db, true)
}

fn begin(db: &Database, migration: bool) -> Result<Transaction, Failure> {
    let shared = &db.shared;
    let connection = lend(shared)?;
    if !shared.mvcc {
        if let Err(f) = take_writer(shared) {
            give_back(shared, connection);
            return Err(f);
        }
    }
    let start = match (migration, shared.mvcc) {
        (true, _) => "PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE",
        (false, true) => "BEGIN CONCURRENT",
        (false, false) => "BEGIN IMMEDIATE",
    };
    if let Err(e) = block_on(connection.execute_batch(start)) {
        if migration {
            let _ = block_on(connection.execute_batch(KEYS_ON));
        }
        give_back(shared, connection);
        if !shared.mvcc {
            free_writer(shared);
        }
        return Err(failure(e));
    }
    Ok(Transaction {
        shared: shared.clone(),
        held: Mutex::new(Held {
            connection: Some(connection),
            lost: None,
        }),
        migration,
    })
}

/// Runs `f` on the transaction's connection. A failure after which the
/// engine holds no transaction any more, such as a conflict, is kept: the
/// statements after it are refused with it.
fn within<T>(
    tx: &Transaction,
    f: impl FnOnce(&Connection) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let mut held = tx.held.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(lost) = &held.lost {
        return Err(again(lost));
    }
    let Some(connection) = &held.connection else {
        return Err(ended());
    };
    let answer = f(connection);
    if let Err(failure) = &answer {
        if failure.code == BUSY_SNAPSHOT || connection.is_autocommit().unwrap_or(false) {
            held.lost = Some(again(failure));
        }
    }
    answer
}

#[export(blocking)]
pub fn turso_tx_execute(
    tx: &Transaction,
    sql: String,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
) -> Result<Answer, Failure> {
    let params = bound(&sql, args, names, named)?;
    within(tx, |connection| run(connection, &sql, params))
}

#[export(blocking)]
pub fn turso_tx_execute_multiple(tx: &Transaction, sql: String) -> Result<i64, Failure> {
    within(tx, |connection| {
        block_on(connection.execute_batch(&sql)).map_err(failure)?;
        Ok(0)
    })
}

/// The references of a migration that name no row, as `PRAGMA
/// foreign_key_check` finds them.
fn broken_references(connection: &Connection) -> Result<Vec<String>, Failure> {
    let answer = run(
        connection,
        "PRAGMA foreign_key_check",
        Params::Positional(Vec::new()),
    )?;
    Ok((answer.rows.iter())
        .map(|row| {
            let text = |i: usize| match row.get(i) {
                Some(Value::Text(s)) => s.clone(),
                _ => String::new(),
            };
            let at = match row.get(1) {
                Some(Value::Int(id)) => format!(" row {id}"),
                _ => String::new(),
            };
            format!("{}{at} references {}", text(0), text(2))
        })
        .collect())
}

/// Commits (`commit` is 1) or rolls back the transaction, and gives its
/// connection back. A transaction the engine ended, as a conflict does,
/// gives that failure either way, so that `Sql.transaction` sees it.
#[export(blocking)]
pub fn turso_finish(tx: &Transaction, commit: i64) -> Result<i64, Failure> {
    let (taken, lost) = {
        let mut held = tx.held.lock().unwrap_or_else(|e| e.into_inner());
        (held.connection.take(), held.lost.take())
    };
    let Some(connection) = taken else {
        return Err(ended());
    };
    let done = if let Some(lost) = lost {
        let _ = block_on(connection.execute_batch("ROLLBACK"));
        Err(lost)
    } else {
        let broken = match (tx.migration, commit == 1) {
            (true, true) => broken_references(&connection),
            _ => Ok(Vec::new()),
        };
        let done = match broken {
            Ok(broken) if broken.is_empty() => {
                let sql = if commit == 1 { "COMMIT" } else { "ROLLBACK" };
                block_on(connection.execute_batch(sql)).map_err(failure)
            }
            Ok(broken) => Err(Failure {
                code: "SQLITE_CONSTRAINT_FOREIGNKEY".to_string(),
                message: format!("a reference names no row: {}", broken.join("; ")),
            }),
            Err(f) => Err(f),
        };
        if done.is_err() && commit == 1 {
            let _ = block_on(connection.execute_batch("ROLLBACK"));
        }
        done
    };
    if tx.migration {
        let _ = block_on(connection.execute_batch(KEYS_ON));
    }
    give_back(&tx.shared, connection);
    if !tx.shared.mvcc {
        free_writer(&tx.shared);
    }
    done.map(|()| 0)
}

/// Closes the idle connections; the others close when they come back.
#[export]
pub fn turso_close(db: &Database) -> i64 {
    let mut idle = db.shared.idle.lock().unwrap_or_else(|e| e.into_inner());
    db.shared.closed.store(true, Ordering::SeqCst);
    idle.clear();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(url: &str, mvcc: bool) -> Database {
        turso_open(url.into(), mvcc as i64).unwrap_or_else(|f| panic!("{}", f.message))
    }

    fn ok(db: &Database, sql: &str) -> Answer {
        turso_execute(db, sql.into(), vec![], vec![], vec![])
            .unwrap_or_else(|f| panic!("{sql}: {}", f.message))
    }

    #[test]
    fn placeholders_as_sqlite_numbers_them() {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(placeholders("select ?, ?"), (2, vec![]));
        assert_eq!(placeholders("select ?3, ?"), (4, vec![]));
        assert_eq!(
            placeholders("select :a, @b, :a, $c"),
            (3, names(&[":a", "@b", "$c"]))
        );
        assert_eq!(placeholders("select ?, :a, ?"), (3, names(&[":a"])));
        assert_eq!(
            placeholders("select '?', \"?\", `:x`, [@y], 'it''s ?' -- ?\n /* :z */ , ?"),
            (1, vec![])
        );
        assert_eq!(placeholders("select a$b"), (0, vec![]));
    }

    #[test]
    fn statements_that_read() {
        assert!(reads("select 1"));
        assert!(reads("  WITH t AS (select 1) select * from t"));
        assert!(!reads("with t as (select 1) insert into u select * from t"));
        assert!(!reads("insert into t values (1)"));
    }

    #[test]
    fn a_conflict_is_told_by_its_text() {
        // D198 P5: the crate tells a write-write conflict only by the text
        // of its general error. An update that changes it fails here.
        let path =
            std::env::temp_dir().join(format!("hex-turso-conflict-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let database = block_on(Builder::new_local(path.to_str().unwrap()).build()).unwrap();
        let a = database.connect().unwrap();
        let b = database.connect().unwrap();
        block_on(a.pragma_update("journal_mode", "'mvcc'")).unwrap();
        block_on(a.execute_batch(
            "create table t (id integer primary key, n integer); insert into t values (1, 0)",
        ))
        .unwrap();
        block_on(a.execute_batch("BEGIN CONCURRENT")).unwrap();
        block_on(b.execute_batch("BEGIN CONCURRENT")).unwrap();
        block_on(a.execute("update t set n = n + 1 where id = 1", ())).unwrap();
        let second = block_on(b.execute("update t set n = n + 1 where id = 1", ()));
        assert!(
            matches!(&second, Err(turso::Error::Error(m)) if m == CONFLICT),
            "{second:?}"
        );
        drop((a, b, database));
        for end in ["", "-wal", "-log", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", path.display()));
        }
    }

    #[test]
    fn a_conflict_ends_the_transaction() {
        let dir = std::env::temp_dir().join(format!("hex-turso-tx-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let db = open(&format!("file:{}/a.db", dir.display()), true);
        ok(&db, "create table t (id integer primary key, n integer)");
        ok(&db, "insert into t values (1, 0)");
        let first = turso_begin(&db).unwrap_or_else(|f| panic!("{}", f.message));
        let second = turso_begin(&db).unwrap_or_else(|f| panic!("{}", f.message));
        let bump = || "update t set n = n + 1 where id = 1".to_string();
        turso_tx_execute(&first, bump(), vec![], vec![], vec![])
            .unwrap_or_else(|f| panic!("{}", f.message));
        let lost = turso_tx_execute(&second, bump(), vec![], vec![], vec![]).err();
        assert_eq!(lost.map(|f| f.code).as_deref(), Some(BUSY_SNAPSHOT));
        // Refused after it, and given by `finish` whether it commits or not.
        let after = turso_tx_execute(&second, "select 1".into(), vec![], vec![], vec![]).err();
        assert_eq!(after.map(|f| f.code).as_deref(), Some(BUSY_SNAPSHOT));
        let finished = turso_finish(&second, 0).err();
        assert_eq!(finished.map(|f| f.code).as_deref(), Some(BUSY_SNAPSHOT));
        turso_finish(&first, 1).unwrap_or_else(|f| panic!("{}", f.message));
        let n = ok(&db, "select n from t").rows;
        assert!(matches!(n[0].as_slice(), [Value::Int(1)]));
        turso_close(&db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn foreign_keys_hold() {
        let db = open("sqlite::memory:", true);
        ok(&db, "create table a (id integer primary key)");
        ok(&db, "create table b (id integer primary key, a integer references a (id) on delete cascade)");
        ok(&db, "insert into a values (1)");
        ok(&db, "insert into b values (1, 1)");
        let missing = turso_execute(
            &db,
            "insert into b values (2, 9)".into(),
            vec![],
            vec![],
            vec![],
        )
        .err();
        assert_eq!(
            missing.map(|f| f.code).as_deref(),
            Some("SQLITE_CONSTRAINT_FOREIGNKEY")
        );
        ok(&db, "delete from a where id = 1");
        assert!(matches!(
            ok(&db, "select count(*) from b").rows[0].as_slice(),
            [Value::Int(0)]
        ));
    }
}

#[cfg(test)]
mod race {
    use super::*;

    #[test]
    fn a_new_database_written_at_once() {
        // Eight threads begin the first transactions of a new database at
        // once, in each mode; without the transaction `turso_open` runs,
        // turso 0.8.4 panicked within a few rounds on Linux.
        for round in 0..1000 {
            let start = Arc::new(std::sync::Barrier::new(8));
            let db = turso_open("sqlite::memory:".into(), (round % 2) as i64)
                .unwrap_or_else(|f| panic!("{}", f.message));
            let db = Arc::new(db);
            let threads: Vec<_> = (0..8)
                .map(|t| {
                    let (db, start) = (db.clone(), start.clone());
                    std::thread::spawn(move || {
                        start.wait();
                        let sql = format!("create table if not exists t{t} (x)");
                        turso_execute(&db, sql, vec![], vec![], vec![])
                            .unwrap_or_else(|f| panic!("{}", f.message));
                    })
                })
                .collect();
            for t in threads {
                t.join().unwrap();
            }
        }
    }
}
