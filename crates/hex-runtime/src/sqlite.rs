//! SQLite for `hex/sqlite` (T134, T226, D136, D147), through `rusqlite`
//! with SQLite bundled. `lib/hex/Sqlite.hex` turns these functions into a
//! `Sqlite.t`. A program that does not name `Sqlite` calls none of them,
//! and the linker leaves SQLite out of it.
//!
//! The functions are written with `hex-ffi`, as a `[native]` crate's
//! are: `sqlite_open` is the symbol `hex_export_hex_runtime_sqliteOpen`.
//!
//! A database keeps a few connections and lends one to each call, which
//! is a blocking call (`#[export(blocking)]`). An in-memory database
//! has one connection, since each connection would be a database of its
//! own; a call waits while a transaction holds it.
//!
//! The connections sit in slots, each taken with one atomic flag, and a
//! thread looks first at the slot it had last: a call that finds it free
//! takes no lock, and runs on the connection whose statements and pages
//! this thread used before. Only a call that finds every slot taken waits
//! on a condition variable.
//!
//! Writes take turns, and all run on the connection of the first slot
//! while it is free: a write on another connection makes SQLite throw away
//! every page this one holds. A write takes its turn before a connection,
//! so the ones that wait leave the connections to the calls that read.

use std::cell::{Cell, UnsafeCell};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use hex_ffi::{export, opaque, record, variant, Bytes, Header, HexValue};
use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{ffi, Connection, OpenFlags};

use crate::array::{hex_array_new, DATA};
use crate::object::{hex_alloc_fields, HEADER_SIZE};
use crate::string::{hex_string_new, lossy};

/// An argument: `Sql.value`, whose constructors are these, in this order.
/// SQLite stores a `Bool` as 0 or 1.
#[variant]
pub enum Value {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Blob(Bytes),
    Bool(u8),
}

/// The rows of an answer, `array<array<Sql.value>>` in Hex. The call that
/// reads them runs off the task, so they wait here in two buffers; the
/// Hex values are then made at once, with no value of Rust between.
#[derive(Default)]
pub struct Rows {
    /// Cells in a row.
    width: usize,
    /// As many as `cells` holds: a statement without columns has none.
    count: usize,
    cells: Vec<Part>,
    /// The bytes of the texts and blobs, one after another.
    bytes: Vec<u8>,
}

enum Part {
    Null,
    Int(i64),
    Float(f64),
    /// How many of the bytes that follow, UTF-8 for a text.
    Text(usize),
    Blob(usize),
}

impl Rows {
    fn add(&mut self, value: ValueRef<'_>) {
        let cell = match value {
            ValueRef::Null => Part::Null,
            ValueRef::Integer(n) => Part::Int(n),
            ValueRef::Real(f) => Part::Float(f),
            ValueRef::Text(t) => {
                let text = lossy(t);
                self.bytes.extend_from_slice(text.as_bytes());
                Part::Text(text.len())
            }
            ValueRef::Blob(b) => {
                self.bytes.extend_from_slice(b);
                Part::Blob(b.len())
            }
        };
        self.cells.push(cell);
    }

    /// The cells a row at a time, each with its row, its column, and the
    /// bytes of a text or blob.
    fn each(&self, mut f: impl FnMut(usize, usize, &Part, &[u8])) {
        let mut at = 0;
        for (i, cell) in self.cells.iter().enumerate() {
            let len = match cell {
                Part::Text(len) | Part::Blob(len) => *len,
                _ => 0,
            };
            f(
                i / self.width,
                i % self.width,
                cell,
                &self.bytes[at..at + len],
            );
            at += len;
        }
    }
}

/// A constructor of `Sql.value` with one field, which is `word`.
///
/// # Safety
///
/// `word` must be what the constructor of `tag` holds.
unsafe fn holding(tag: u64, word: u64) -> *mut Header {
    // Only a text has something to release. The two `DropFn`s are one type,
    // as `hex-ffi` and the runtime each write the header down.
    let drop = Value::HEX_DROP
        .filter(|_| tag == 3)
        .map(|f| std::mem::transmute::<hex_ffi::DropFn, crate::object::DropFn>(f));
    let object = hex_alloc_fields(HEADER_SIZE as u64 + 16, drop);
    let fields = object.cast::<u8>().add(HEADER_SIZE).cast::<u64>();
    fields.write(tag);
    fields.add(1).write(word);
    object.cast()
}

impl HexValue for Rows {
    type Abi = *mut Header;
    const OBJECT: bool = true;
    const ELEM: u64 = 8;
    const SLOT: u64 = 8;

    unsafe fn from_abi(_: *mut Header) -> Self {
        unreachable!("rows only go from SQLite to Hex")
    }

    fn into_abi(self) -> *mut Header {
        // An array of `count` objects, and where they are.
        let array = |count: usize| {
            let object: *mut Header = hex_array_new(count as u64, 8, true).cast();
            // SAFETY: an array holds the address of its elements there.
            let at = unsafe { *object.cast::<u8>().add(DATA).cast::<*mut *mut Header>() };
            (object, at)
        };
        let (rows, at) = array(self.count);
        let mut row = std::ptr::null_mut();
        self.each(|i, column, cell, bytes| {
            // SAFETY: `i` and `column` are inside the arrays made here, the
            // tags are those of `Value`, and `add` took a text from a `str`.
            unsafe {
                if column == 0 {
                    let (object, cells) = array(self.width);
                    at.add(i).write(object);
                    row = cells;
                }
                let value = match cell {
                    Part::Null => Value::Null.into_abi(),
                    Part::Int(n) => holding(1, *n as u64),
                    Part::Float(f) => holding(2, f.to_bits()),
                    Part::Text(_) => {
                        holding(3, hex_string_new(bytes.as_ptr(), bytes.len() as u64) as u64)
                    }
                    Part::Blob(_) => Value::Blob(Bytes::from(bytes.to_vec())).into_abi(),
                };
                row.add(column).write(value);
            }
        });
        rows
    }

    unsafe fn read_elem(_: *const u8) -> Self {
        unreachable!("rows only go from SQLite to Hex")
    }

    unsafe fn write_elem(ptr: *mut u8, value: Self) {
        ptr.cast::<*mut Header>().write_unaligned(value.into_abi());
    }
}

/// What a statement gives: `changed` rows, and the rowid `inserted` by an
/// `INSERT` or `REPLACE` that changed a row.
#[record]
pub struct Answer {
    pub columns: Vec<String>,
    pub rows: Rows,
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

/// A place for one connection of a database.
struct Slot {
    /// Whether a call holds the slot: only that call touches
    /// `connection`.
    taken: AtomicBool,
    /// The connection, while no call has it out; `None` before the slot
    /// is first used, and after `close`.
    connection: UnsafeCell<Option<Connection>>,
}

// SAFETY: `connection` is read and written only by the one call that set
// `taken`, and a `Connection` may move between threads.
unsafe impl Sync for Slot {}

thread_local! {
    /// The slot this thread's last call used, of whatever database.
    static LAST: Cell<usize> = const { Cell::new(0) };
}

struct Shared {
    path: String,
    flags: OpenFlags,
    /// Statements the program gave to run on every connection it opens.
    setup: String,
    /// As many as the connections it may open.
    slots: Vec<Slot>,
    closed: AtomicBool,
    /// Calls waiting for a slot, or about to.
    waiting: AtomicUsize,
    wait: Mutex<()>,
    returned: Condvar,
    /// Whether a connection of this database is writing: writers take
    /// turns here, in order, rather than in SQLite's busy handler, which
    /// polls with growing sleeps and let some wait past its timeout.
    writing: Mutex<bool>,
    written: Condvar,
    /// Calls that hold the turn to write or wait for it: meanwhile a call
    /// that reads leaves the first slot to them.
    writers: AtomicUsize,
    /// Whether a connection once came back inside a transaction, which a
    /// program began with `BEGIN` as a statement of its own. Its next
    /// statements belong on that connection, so from then on a write runs
    /// on the slot its thread had last, as a read does.
    by_hand: AtomicBool,
}

impl Shared {
    /// Whether the first slot is the one that writes.
    fn has_writer(&self) -> bool {
        self.slots.len() > 1 && !self.by_hand.load(Ordering::SeqCst)
    }
}

/// How long a write waits for the others before it fails with
/// SQLITE_BUSY, rather than waiting forever for a write that never ends
/// (such as a transaction of the same task).
const WRITE_WAIT: Duration = Duration::from_secs(30);

fn take_writer(shared: &Shared) -> Result<(), Failure> {
    shared.writers.fetch_add(1, Ordering::Relaxed);
    let taken = wait_to_write(shared);
    if taken.is_err() {
        shared.writers.fetch_sub(1, Ordering::Relaxed);
    }
    taken
}

fn wait_to_write(shared: &Shared) -> Result<(), Failure> {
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
    shared.writers.fetch_sub(1, Ordering::Relaxed);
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
    /// The connection, and the slot it goes back to.
    connection: Mutex<Option<(usize, Connection)>>,
    /// Whether foreign keys are off on the connection while it runs, for
    /// a migration (`beginMigration`, T228): checked before it commits,
    /// and as `keys` says again once it ends.
    migration: bool,
    /// Whether the connection checked foreign keys before the migration.
    keys: bool,
}

impl Drop for Transaction {
    fn drop(&mut self) {
        let taken = self.connection.get_mut().map(Option::take);
        if let Ok(Some((slot, connection))) = taken {
            let _ = connection.execute_batch("ROLLBACK");
            if self.migration {
                restore_keys(&connection, self.keys);
            }
            give_back(&self.shared, slot, connection);
            free_writer(&self.shared);
        }
    }
}

/// Foreign keys as they were before a migration; `foreign_keys` cannot
/// change inside a transaction, so it is set after the transaction ends.
fn restore_keys(connection: &Connection, keys: bool) {
    let _ = connection.pragma_update(None, "foreign_keys", keys);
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
pub(crate) fn path_of(url: &str) -> Result<String, Failure> {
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
    #[cfg(unix)]
    crate::sqlite_lock::install();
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
    // SQLite checks foreign keys only on a connection that asks, so that
    // `references` and `on delete` hold as they do in Postgres (D181).
    connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(failure)?;
    // Enough for an ordinary program's statements. Past this, the least
    // recently used one is prepared again.
    connection.set_prepared_statement_cache_capacity(256);
    if !shared.setup.is_empty() {
        connection.execute_batch(&shared.setup).map_err(failure)?;
        if !connection.is_autocommit() {
            return Err(Failure {
                code: "SQLITE_ERROR".to_string(),
                message: "`setup` leaves a transaction open; end it with `COMMIT`".to_string(),
            });
        }
    }
    Ok(connection)
}

/// Takes a free slot, this thread's last one first, and the one that
/// writes last of all while a call writes.
fn take_slot(shared: &Shared) -> Option<usize> {
    let count = shared.slots.len();
    let start = LAST.with(Cell::get) % count;
    let spared = shared.has_writer() && shared.writers.load(Ordering::Relaxed) > 0;
    let found = (0..count)
        .map(|step| (start + step) % count)
        .filter(|index| !(spared && *index == 0))
        .find(|index| try_slot(shared, *index))
        .or_else(|| (spared && try_slot(shared, 0)).then_some(0))?;
    LAST.with(|last| last.set(found));
    Some(found)
}

fn try_slot(shared: &Shared, index: usize) -> bool {
    let slot = &shared.slots[index].taken;
    // Looked at before it is written: a taken slot's cache line stays
    // with the thread that has it.
    !slot.load(Ordering::Relaxed)
        && slot
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
}

fn free_slot(shared: &Shared, index: usize) {
    shared.slots[index].taken.store(false, Ordering::SeqCst);
    // Sequentially consistent with the waiter, which counts itself and
    // then looks at the slots again: one of the two sees the other.
    if shared.waiting.load(Ordering::SeqCst) > 0 {
        let _guard = shared.wait.lock().unwrap_or_else(|e| e.into_inner());
        shared.returned.notify_one();
    }
}

/// A connection of the database's and its slot, waiting while all of them
/// are lent.
fn lend(shared: &Shared) -> Result<(usize, Connection), Failure> {
    let index = match take_slot(shared) {
        Some(index) => index,
        None => {
            let mut guard = shared.wait.lock().unwrap_or_else(|e| e.into_inner());
            shared.waiting.fetch_add(1, Ordering::SeqCst);
            let index = loop {
                if let Some(index) = take_slot(shared) {
                    break index;
                }
                if shared.closed.load(Ordering::SeqCst) {
                    shared.waiting.fetch_sub(1, Ordering::SeqCst);
                    return Err(closed());
                }
                // The timeout is a safety net; a returned slot notifies.
                guard = shared
                    .returned
                    .wait_timeout(guard, Duration::from_millis(100))
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            };
            shared.waiting.fetch_sub(1, Ordering::SeqCst);
            index
        }
    };
    connection_of(shared, index)
}

/// The turn to write, and a connection and its slot to write on.
fn lend_writer(shared: &Shared) -> Result<(usize, Connection), Failure> {
    if shared.slots.len() == 1 {
        // A transaction keeps the only connection: a write waits for that
        // one as a read does, for as long as the transaction goes on.
        let (slot, connection) = lend(shared)?;
        return match take_writer(shared) {
            Ok(()) => Ok((slot, connection)),
            Err(f) => {
                give_back(shared, slot, connection);
                Err(f)
            }
        };
    }
    // The turn first. No call waits for it with a slot in hand, so the one
    // that has it gets a slot.
    take_writer(shared)?;
    let lent = match shared.has_writer() && try_slot(shared, 0) {
        true => connection_of(shared, 0),
        false => lend(shared),
    };
    if lent.is_err() {
        free_writer(shared);
    }
    lent
}

/// The connection of a slot this call took, opened on the slot's first
/// use; the slot is free again when there is none.
fn connection_of(shared: &Shared, index: usize) -> Result<(usize, Connection), Failure> {
    if shared.closed.load(Ordering::SeqCst) {
        free_slot(shared, index);
        return Err(closed());
    }
    // SAFETY: this call took the slot.
    let kept = unsafe { (*shared.slots[index].connection.get()).take() };
    let connection = match kept {
        Some(connection) => connection,
        // The slot's first use.
        None => match open_connection(shared) {
            Ok(connection) => connection,
            Err(failure) => {
                free_slot(shared, index);
                return Err(failure);
            }
        },
    };
    Ok((index, connection))
}

fn give_back(shared: &Shared, index: usize, connection: Connection) {
    if !connection.is_autocommit() {
        shared.by_hand.store(true, Ordering::SeqCst);
        LAST.with(|last| last.set(index));
    }
    if shared.closed.load(Ordering::SeqCst) {
        drop(connection);
    } else {
        // SAFETY: this call holds the slot still.
        unsafe { *shared.slots[index].connection.get() = Some(connection) };
    }
    free_slot(shared, index);
    // `close` may have looked at this slot while it was taken.
    if shared.closed.load(Ordering::SeqCst) {
        close_idle(shared);
    }
}

/// Closes the connections no call has out.
fn close_idle(shared: &Shared) {
    for (index, slot) in shared.slots.iter().enumerate() {
        if slot
            .taken
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            // SAFETY: taken just now.
            let kept = unsafe { (*slot.connection.get()).take() };
            drop(kept);
            free_slot(shared, index);
        }
    }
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
        Value::Bool(b) => ValueRef::Integer(i64::from(*b != 0)),
    })
}

/// Whether `sql` starts with `INSERT` or `REPLACE`, after spaces and
/// comments.
pub(crate) fn inserts(sql: &str) -> bool {
    starts_with(sql, &["insert", "replace"])
}

/// Whether `sql` is sure to write, from its first word. Others may too,
/// such as `WITH ... INSERT`: SQLite tells once one is prepared.
fn writes(sql: &str) -> bool {
    starts_with(sql, &["insert", "update", "delete", "replace"])
}

/// Whether the first word of `sql`, after spaces and comments, is one of
/// `words`.
fn starts_with(sql: &str, words: &[&str]) -> bool {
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
    let end = rest
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    words
        .iter()
        .any(|word| rest[..end].eq_ignore_ascii_case(word))
}

/// `1 argument`, `2 arguments`; `1 was`, `2 were`.
pub(crate) fn counted(n: usize, word: &str) -> String {
    match (n, word) {
        (1, _) => format!("1 {word}"),
        (_, "was") => format!("{n} were"),
        _ => format!("{n} {word}s"),
    }
}

/// Runs a statement outside a transaction.
fn run(
    shared: &Shared,
    sql: &str,
    args: &[Value],
    names: &[String],
    named: &[Value],
) -> Result<Answer, Failure> {
    if !(shared.has_writer() && writes(sql)) {
        let (slot, connection) = lend(shared)?;
        let answer = run_reading(&connection, sql, args, names, named);
        give_back(shared, slot, connection);
        if let Some(answer) = answer {
            return answer;
        }
    }
    let (slot, connection) = lend_writer(shared)?;
    let answer = run_writing(&connection, sql, args, names, named);
    give_back(shared, slot, connection);
    free_writer(shared);
    answer
}

/// Runs a statement without the turn to write, or gives `None` when it
/// needs the turn; it has changed nothing then.
///
/// Reading takes SQLite's shared lock, and so does preparing, which reads
/// the schema on a new connection. While other connections write one after
/// another, SQLite's busy handler can find the file locked each time it
/// looks, until `busy_timeout` ends: a connection opened while tasks wrote
/// got SQLITE_BUSY so. Such a read waits for the turn to write, when no
/// write of this database holds the file, and runs again.
fn run_reading(
    connection: &Connection,
    sql: &str,
    args: &[Value],
    names: &[String],
    named: &[Value],
) -> Option<Result<Answer, Failure>> {
    let busy = |f: &Failure| f.code == "SQLITE_BUSY";
    // Prepared once per connection and kept: the same text is parsed and
    // checked against the schema only the first time it runs here.
    let mut statement = match cached(connection, sql) {
        Ok(statement) => statement,
        Err(f) if busy(&f) => return None,
        Err(f) => return Some(Err(f)),
    };
    // A program's own `BEGIN` has the connection in a transaction.
    if !statement.readonly() && !connection.is_autocommit() {
        return Some(run_prepared(
            connection,
            &mut statement,
            sql,
            args,
            names,
            named,
        ));
    }
    if !statement.readonly() {
        return None;
    }
    match run_prepared(connection, &mut statement, sql, args, names, named) {
        Err(f) if busy(&f) => None,
        answer => Some(answer),
    }
}

/// Runs a statement in this call's turn to write. A write takes the write
/// lock first. Otherwise it starts as a reader, and SQLite refuses the
/// reader's upgrade at once while another connection writes, without
/// waiting for `busy_timeout`: with tasks writing one file, some got
/// SQLITE_BUSY.
fn run_writing(
    connection: &Connection,
    sql: &str,
    args: &[Value],
    names: &[String],
    named: &[Value],
) -> Result<Answer, Failure> {
    let mut statement = cached(connection, sql)?;
    if statement.readonly() || !connection.is_autocommit() {
        return run_prepared(connection, &mut statement, sql, args, names, named);
    }
    control(connection, "BEGIN IMMEDIATE")?;
    let answer = run_prepared(connection, &mut statement, sql, args, names, named);
    let ended = match answer {
        Ok(_) => control(connection, "COMMIT"),
        Err(_) => Ok(()),
    };
    if answer.is_err() || ended.is_err() {
        let _ = connection.execute_batch("ROLLBACK");
    }
    ended.and(answer)
}

/// Runs `BEGIN IMMEDIATE` or `COMMIT`, prepared once per connection.
fn control(connection: &Connection, sql: &str) -> Result<(), Failure> {
    cached(connection, sql)?.raw_execute().map_err(failure)?;
    Ok(())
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
    let mut rows = Rows {
        width,
        ..Rows::default()
    };
    {
        let mut found = statement.raw_query();
        while let Some(row) = found.next().map_err(failure)? {
            for i in 0..width {
                rows.add(row.get_ref(i).map_err(failure)?);
            }
            rows.count += 1;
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
/// Each connection runs `setup` as it opens.
#[export(blocking)]
pub fn sqlite_open(url: String, setup: String) -> Result<Database, Failure> {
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
    let mut shared = Shared {
        path,
        flags,
        setup,
        slots: (0..most)
            .map(|_| Slot {
                taken: AtomicBool::new(false),
                connection: UnsafeCell::new(None),
            })
            .collect(),
        closed: AtomicBool::new(false),
        waiting: AtomicUsize::new(0),
        wait: Mutex::new(()),
        returned: Condvar::new(),
        writing: Mutex::new(false),
        written: Condvar::new(),
        writers: AtomicUsize::new(0),
        by_hand: AtomicBool::new(false),
    };
    // The first connection is opened now, so a bad path or `setup` fails
    // here.
    let first = open_connection(&shared)?;
    *shared.slots[0].connection.get_mut() = Some(first);
    Ok(Database {
        shared: Arc::new(shared),
    })
}

/// Runs one statement with positional `args`, and `named` values for the
/// `:name`, `@name` or `$name` placeholders in `names`.
#[export(blocking)]
pub fn sqlite_execute(
    db: &Database,
    sql: String,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
) -> Result<Answer, Failure> {
    run(&db.shared, &sql, &args, &names, &named)
}

/// Runs statements separated by `;`, with no arguments.
#[export(blocking)]
pub fn sqlite_execute_multiple(db: &Database, sql: String) -> Result<i64, Failure> {
    let (slot, connection) = lend_writer(&db.shared)?;
    let done = connection.execute_batch(&sql).map_err(failure);
    give_back(&db.shared, slot, connection);
    free_writer(&db.shared);
    done.map(|()| 0)
}

/// A connection inside `BEGIN IMMEDIATE`, as Turso's write transaction.
#[export(blocking)]
pub fn sqlite_begin(db: &Database) -> Result<Transaction, Failure> {
    begin(db, false)
}

/// [`sqlite_begin`] for a migration (T228): foreign keys off on its
/// connection until it ends, so that a table built again keeps the rows
/// that reference it, and checked before it commits, as SQLite's
/// documentation for changing a table says. `BEGIN IMMEDIATE` holds the
/// database's write lock, so no other connection or process writes, nor
/// runs a migration, until it ends (D190).
#[export(blocking)]
pub fn sqlite_begin_migration(db: &Database) -> Result<Transaction, Failure> {
    begin(db, true)
}

fn begin(db: &Database, migration: bool) -> Result<Transaction, Failure> {
    let (slot, connection) = lend_writer(&db.shared)?;
    // On unless the program turned them off.
    let keys = !migration
        || connection
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap_or(true);
    let start = match migration {
        true => "PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE",
        false => "BEGIN IMMEDIATE",
    };
    if let Err(e) = connection.execute_batch(start) {
        if migration {
            restore_keys(&connection, keys);
        }
        give_back(&db.shared, slot, connection);
        free_writer(&db.shared);
        return Err(failure(e));
    }
    Ok(Transaction {
        shared: db.shared.clone(),
        connection: Mutex::new(Some((slot, connection))),
        migration,
        keys,
    })
}

/// The references of a migration that name no row, as `PRAGMA
/// foreign_key_check` finds them: `<table> row <rowid> references
/// <parent>`, each.
fn broken_references(connection: &Connection) -> Result<Vec<String>, Failure> {
    let mut statement = connection
        .prepare("PRAGMA foreign_key_check")
        .map_err(failure)?;
    let rows = statement
        .query_map([], |row| {
            let table: String = row.get(0)?;
            let rowid: Option<i64> = row.get(1)?;
            let parent: String = row.get(2)?;
            let at = rowid.map_or(String::new(), |id| format!(" row {id}"));
            Ok(format!("{table}{at} references {parent}"))
        })
        .map_err(failure)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(failure)
}

fn within<T>(
    tx: &Transaction,
    f: impl FnOnce(&Connection) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let held = tx.connection.lock().unwrap_or_else(|e| e.into_inner());
    match held.as_ref() {
        Some((_, connection)) => f(connection),
        None => Err(Failure {
            code: String::new(),
            message: "the transaction has ended".to_string(),
        }),
    }
}

#[export(blocking)]
pub fn sqlite_tx_execute(
    tx: &Transaction,
    sql: String,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
) -> Result<Answer, Failure> {
    within(tx, |connection| {
        let mut statement = cached(connection, &sql)?;
        run_prepared(connection, &mut statement, &sql, &args, &names, &named)
    })
}

#[export(blocking)]
pub fn sqlite_tx_execute_multiple(tx: &Transaction, sql: String) -> Result<i64, Failure> {
    within(tx, |connection| {
        connection.execute_batch(&sql).map_err(failure)?;
        Ok(0)
    })
}

/// Commits (`commit` is 1) or rolls back the transaction, and gives its
/// connection back.
#[export(blocking)]
pub fn sqlite_finish(tx: &Transaction, commit: i64) -> Result<i64, Failure> {
    let taken = tx
        .connection
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some((slot, connection)) = taken else {
        return Err(Failure {
            code: String::new(),
            message: "the transaction has ended".to_string(),
        });
    };
    // A migration's references are checked before it commits (T228).
    let broken = match (tx.migration, commit == 1) {
        (true, true) => broken_references(&connection),
        _ => Ok(Vec::new()),
    };
    let done = match broken {
        Ok(broken) if broken.is_empty() => {
            let sql = if commit == 1 { "COMMIT" } else { "ROLLBACK" };
            connection.execute_batch(sql).map_err(failure)
        }
        Ok(broken) => Err(Failure {
            code: "SQLITE_CONSTRAINT_FOREIGNKEY".to_string(),
            message: format!("a reference names no row: {}", broken.join("; ")),
        }),
        Err(f) => Err(f),
    };
    if done.is_err() && commit == 1 {
        let _ = connection.execute_batch("ROLLBACK");
    }
    if tx.migration {
        restore_keys(&connection, tx.keys);
    }
    give_back(&tx.shared, slot, connection);
    free_writer(&tx.shared);
    done.map(|()| 0)
}

/// Closes the idle connections; the others close when they come back.
#[export]
pub fn sqlite_close(db: &Database) -> i64 {
    db.shared.closed.store(true, Ordering::SeqCst);
    close_idle(&db.shared);
    // The calls that wait for a connection learn it is closed.
    let _guard = db.shared.wait.lock().unwrap_or_else(|e| e.into_inner());
    db.shared.returned.notify_all();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Rows {
        fn list(&self) -> Vec<Vec<Value>> {
            let mut rows: Vec<Vec<Value>> = (0..self.count).map(|_| Vec::new()).collect();
            self.each(|i, _, cell, bytes| {
                rows[i].push(match cell {
                    Part::Null => Value::Null,
                    Part::Int(n) => Value::Int(*n),
                    Part::Float(f) => Value::Float(*f),
                    Part::Text(_) => Value::Text(lossy(bytes).into_owned()),
                    Part::Blob(_) => Value::Blob(Bytes::from(bytes.to_vec())),
                })
            });
            rows
        }
    }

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
        let db = sqlite_open("sqlite::memory:".into(), String::new())
            .unwrap_or_else(|f| panic!("{}", f.message));
        let ran = |sql: &str, args: Vec<Value>| {
            sqlite_execute(&db, sql.into(), args, vec![], vec![])
                .unwrap_or_else(|f| panic!("{}", f.message))
        };
        let insert = "INSERT INTO t (id, n) VALUES (?, ?)";
        let select = "SELECT n FROM t WHERE id = ?";
        ran("CREATE TABLE t (id INTEGER PRIMARY KEY, n INTEGER)", vec![]);
        for (id, n) in [(1, 10), (2, 20)] {
            ran(insert, vec![Value::Int(id), Value::Int(n)]);
        }
        // The second run must not keep the first run's bound id.
        let rows = |id: i64| ran(select, vec![Value::Int(id)]).rows.list();
        assert!(matches!(rows(1).as_slice(), [row] if matches!(row.as_slice(), [Value::Int(10)])));
        assert!(matches!(rows(2).as_slice(), [row] if matches!(row.as_slice(), [Value::Int(20)])));
        assert!(rows(3).is_empty());
    }

    #[test]
    fn foreign_keys_hold() {
        // D181: each connection turns them on, so `on delete cascade` and
        // a missing parent behave as in Postgres.
        let db = sqlite_open("sqlite::memory:".into(), String::new())
            .unwrap_or_else(|f| panic!("{}", f.message));
        let ran = |sql: &str| sqlite_execute(&db, sql.into(), vec![], vec![], vec![]);
        let ok = |sql: &str| {
            ran(sql).unwrap_or_else(|f| panic!("{sql}: {}", f.message));
        };
        ok("create table a (id integer primary key)");
        ok("create table b (id integer primary key, \
            a integer references a (id) on delete cascade)");
        ok("insert into a values (1)");
        ok("insert into b values (1, 1)");
        let missing = ran("insert into b values (2, 9)").err().map(|f| f.code);
        assert_eq!(missing.as_deref(), Some("SQLITE_CONSTRAINT_FOREIGNKEY"));
        ok("delete from a where id = 1");
        let left = ran("select count(*) from b").unwrap_or_else(|f| panic!("{}", f.message));
        assert!(matches!(left.rows.list()[0].as_slice(), [Value::Int(0)]));
    }

    #[test]
    fn a_migration_builds_a_referenced_table_again() {
        // T228: with foreign keys off, dropping a referenced table deletes
        // nothing that references it; they are checked before commit, and
        // on again afterwards.
        let db = sqlite_open("sqlite::memory:".into(), String::new())
            .unwrap_or_else(|f| panic!("{}", f.message));
        let ran = |sql: &str| sqlite_execute(&db, sql.into(), vec![], vec![], vec![]);
        let ok = |sql: &str| {
            ran(sql).unwrap_or_else(|f| panic!("{sql}: {}", f.message));
        };
        ok("create table a (id integer primary key)");
        ok("create table b (id integer primary key, \
            a integer references a (id) on delete cascade)");
        ok("insert into a values (1)");
        ok("insert into b values (1, 1)");
        let rebuild = "create table __hex_new_a (id integer primary key, n integer); \
                       insert into __hex_new_a (id) select id from a; drop table a; \
                       alter table __hex_new_a rename to a";
        let tx = sqlite_begin_migration(&db).unwrap_or_else(|f| panic!("{}", f.message));
        sqlite_tx_execute_multiple(&tx, rebuild.into()).unwrap_or_else(|f| panic!("{}", f.message));
        sqlite_finish(&tx, 1).unwrap_or_else(|f| panic!("{}", f.message));
        let left = ran("select count(*) from b").unwrap_or_else(|f| panic!("{}", f.message));
        assert!(matches!(left.rows.list()[0].as_slice(), [Value::Int(1)]));
        // A reference left without its row: nothing is kept.
        let tx = sqlite_begin_migration(&db).unwrap_or_else(|f| panic!("{}", f.message));
        sqlite_tx_execute_multiple(&tx, "delete from a".into())
            .unwrap_or_else(|f| panic!("{}", f.message));
        let refused = sqlite_finish(&tx, 1).err();
        assert_eq!(
            refused.map(|f| (f.code, f.message)),
            Some((
                "SQLITE_CONSTRAINT_FOREIGNKEY".to_string(),
                "a reference names no row: b row 1 references a".to_string()
            ))
        );
        let kept = ran("select count(*) from a").unwrap_or_else(|f| panic!("{}", f.message));
        assert!(matches!(kept.rows.list()[0].as_slice(), [Value::Int(1)]));
        // On again for the next statement on that connection.
        let missing = ran("insert into b values (2, 9)").err().map(|f| f.code);
        assert_eq!(missing.as_deref(), Some("SQLITE_CONSTRAINT_FOREIGNKEY"));
    }

    #[test]
    fn statements_that_insert() {
        assert!(inserts("insert into t values (1)"));
        assert!(inserts("  -- note\n /* x */ REPLACE INTO t VALUES (1)"));
        assert!(!inserts("update t set a = 1"));
        assert!(!inserts("insertion"));
        assert!(writes("/* x */ Update t set a = 1"));
        assert!(!writes(
            "with x as (select 1) insert into t select * from x"
        ));
        assert!(!writes(""));
    }

    struct File(Database, std::path::PathBuf);

    impl File {
        /// A database in a file of its own, with the table `t`.
        fn new(name: &str) -> File {
            File::set_up(name, "")
        }

        fn set_up(name: &str, setup: &str) -> File {
            let at = std::env::temp_dir().join(format!("hex-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&at);
            std::fs::create_dir(&at).expect("a folder");
            let url = format!("sqlite:{}", at.join("a.db").display());
            let db = sqlite_open(url, setup.into()).unwrap_or_else(|f| panic!("{}", f.message));
            let file = File(db, at);
            file.all("PRAGMA journal_mode = WAL; CREATE TABLE t (n INTEGER)");
            file
        }

        fn all(&self, sql: &str) {
            sqlite_execute_multiple(&self.0, sql.into())
                .unwrap_or_else(|f| panic!("{sql}: {} {}", f.code, f.message));
        }

        /// Runs a statement, and gives the first value of its first row.
        fn ran(&self, sql: &str) -> Option<i64> {
            let answer = sqlite_execute(&self.0, sql.into(), vec![], vec![], vec![])
                .unwrap_or_else(|f| panic!("{sql}: {} {}", f.code, f.message));
            match answer.rows.list().first().map(|row| row.as_slice()) {
                Some([Value::Int(n)]) => Some(*n),
                _ => None,
            }
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            sqlite_close(&self.0);
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    #[test]
    fn a_transaction_begun_by_hand_keeps_its_connection() {
        let db = File::new("by-hand");
        // This thread had another connection last, not the one that writes.
        LAST.with(|last| last.set(2));
        for begin in ["BEGIN", "BEGIN IMMEDIATE"] {
            db.all("DELETE FROM t");
            LAST.with(|last| last.set(2));
            db.ran("SELECT count(*) FROM t");
            db.all(begin);
            db.ran("INSERT INTO t VALUES (1)");
            assert_eq!(db.ran("SELECT count(*) FROM t"), Some(1));
            db.ran("ROLLBACK");
            assert_eq!(db.ran("SELECT count(*) FROM t"), Some(0));
        }
        let db = File::new("by-hand-statement");
        LAST.with(|last| last.set(2));
        db.ran("BEGIN");
        db.ran("INSERT INTO t VALUES (1)");
        db.ran("ROLLBACK");
        assert_eq!(db.ran("SELECT count(*) FROM t"), Some(0));
    }

    #[test]
    fn what_one_call_sets_the_next_write_sees() {
        let db = File::new("one-writer");
        db.all("CREATE TEMP TABLE mine (n INTEGER)");
        db.ran("INSERT INTO mine VALUES (7)");
        // One call at a time: reads are on that connection too.
        assert_eq!(db.ran("SELECT n FROM mine"), Some(7));
    }

    #[test]
    fn writes_take_turns_while_others_read_and_begin() {
        let db = File::new("turns");
        db.ran("INSERT INTO t VALUES (0)");
        std::thread::scope(|s| {
            for _ in 0..12 {
                s.spawn(|| {
                    for _ in 0..100 {
                        db.ran("UPDATE t SET n = n + 1");
                        assert!(db.ran("SELECT n FROM t").is_some());
                        // Found to write only once it is prepared.
                        db.ran("WITH one AS (SELECT 1 AS n) UPDATE t SET n = t.n + one.n FROM one");
                    }
                });
            }
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..50 {
                        let tx = sqlite_begin(&db.0).unwrap_or_else(|f| panic!("{}", f.message));
                        sqlite_tx_execute_multiple(&tx, "UPDATE t SET n = n + 1".into())
                            .unwrap_or_else(|f| panic!("{}", f.message));
                        sqlite_finish(&tx, 1).unwrap_or_else(|f| panic!("{}", f.message));
                    }
                });
            }
        });
        assert_eq!(db.ran("SELECT n FROM t"), Some(12 * 200 + 4 * 50));
        assert_eq!(db.0.shared.writers.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn every_connection_runs_the_setup() {
        let db = File::set_up("setup", "PRAGMA synchronous = OFF; PRAGMA cache_size = 77");
        let shared = &db.0.shared;
        // All of them out at once, so that each is opened.
        let all: Vec<_> = (0..shared.slots.len())
            .map(|_| lend(shared).unwrap_or_else(|f| panic!("{}", f.message)))
            .collect();
        for (slot, connection) in all {
            let of = |name: &str| -> i64 {
                connection
                    .pragma_query_value(None, name, |row| row.get(0))
                    .expect("a pragma")
            };
            assert_eq!(
                (of("synchronous"), of("cache_size"), of("foreign_keys")),
                (0, 77, 1)
            );
            give_back(shared, slot, connection);
        }
    }

    #[test]
    fn a_setup_that_fails_fails_to_open() {
        let open = |setup: &str| {
            sqlite_open("sqlite::memory:".into(), setup.into())
                .err()
                .map(|f| (f.code, f.message))
        };
        assert_eq!(open("PRAGMA cache_size = 10;"), None);
        let (_, message) = open("PRGMA cache_size = 10").expect("a failure");
        assert!(message.contains("PRGMA"), "{message}");
        let (_, message) = open("BEGIN").expect("a failure");
        assert!(message.contains("transaction open"), "{message}");
    }

    #[test]
    fn a_migration_leaves_foreign_keys_as_the_setup_says() {
        for (setup, keys) in [("", 1), ("PRAGMA foreign_keys = OFF", 0)] {
            let db = File::set_up("setup-keys", setup);
            for commit in [1, 0] {
                let tx = sqlite_begin_migration(&db.0).unwrap_or_else(|f| panic!("{}", f.message));
                sqlite_finish(&tx, commit).unwrap_or_else(|f| panic!("{}", f.message));
                assert_eq!(db.ran("PRAGMA foreign_keys"), Some(keys));
            }
            drop(sqlite_begin_migration(&db.0));
            assert_eq!(db.ran("PRAGMA foreign_keys"), Some(keys));
        }
    }
}
