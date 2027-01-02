//! SQLite for `hex/sqlite` (T134, T226, D136, D147), through `rusqlite`
//! with SQLite bundled. `lib/hex/Sqlite.hex` turns these functions into a
//! `Sqlite.t`. A program that does not name `Sqlite` calls none of them,
//! and the linker leaves SQLite out of it.
//!
//! The functions are written with `hex-ffi`, as a `[native]` crate's
//! are: `sqlite_open` is the symbol `hex_export_hex_runtime_sqliteOpen`.
//!
//! A database keeps a few connections and lends one to each call. An
//! in-memory database has one connection, since each connection would be a
//! database of its own; a call waits while a transaction holds it.
//!
//! What SQLite does is a blocking call ([`blocking`]), and what a call waits
//! for before it, a connection or its turn to write, it waits for as a task
//! ([`Line`], D429): the one it waits for may be a transaction, which needs
//! a worker for its next statement, and enough calls that wait in a worker
//! left none for it. The turn to write comes before the connection, so the
//! tasks that wait to write hold none.
//!
//! The connections sit in slots, each taken with one atomic flag, and a
//! thread looks first at the slot it had last: a call that finds it free
//! takes no lock, and runs on the connection whose statements and pages
//! this thread used before.
//!
//! Writes take turns, and all run on the connection of the first slot
//! while it is free: a write on another connection makes SQLite throw away
//! every page this one holds. Meanwhile a call that reads leaves that slot
//! to them.

use std::cell::{Cell, RefCell, UnsafeCell};
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use hex_ffi::{export, opaque, record, variant, Bytes, Header, HexValue};
use rusqlite::config::DbConfig;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{ffi, Connection, OpenFlags};

use crate::array::{hex_array_new, DATA};
use crate::blocking::blocking;
use crate::gate::{Line, Waited};
use crate::object::{hex_alloc_fields, HEADER_SIZE};
use crate::scope::Cancel;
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

// SAFETY: it goes to Hex as an array of arrays of `Value`, each of which
// has one reference, and never comes back.
unsafe impl HexValue for Rows {
    type Abi = *mut Header;
    const OBJECT: bool = true;
    const ELEM: u64 = 8;
    const SLOT: u64 = 8;
    // By its name, as `#[record]` asks for it; `lib/hex/Sqlite.hex` says what
    // it is in Hex.
    const SHAPE: u64 = hex_ffi::shape(concat!(env!("CARGO_PKG_NAME"), "::Rows"), &[]);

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

/// What a statement gives: how many rows it `changed`, and the id of the
/// last row it `inserted`, which one in a table `WITHOUT ROWID` has not.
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
    /// The name as the program gave it.
    path: String,
    /// Where the file is, if it is one.
    place: Option<Place>,
    /// Statements the program gave to run on every connection it opens.
    setup: String,
    /// As many as the connections it may open.
    slots: Vec<Slot>,
    closed: AtomicBool,
    /// The calls that wait for a slot.
    lent: Line<Result<usize, Closed>>,
    /// Whether a connection of this database is writing: writers take
    /// turns here, each in its time, rather than in SQLite's busy handler, which
    /// polls with growing sleeps and let some wait past its timeout.
    writing: AtomicBool,
    /// The calls that wait to write.
    writers: Line<()>,
}

impl Shared {
    /// Whether the first slot is the one that writes.
    fn has_writer(&self) -> bool {
        self.slots.len() > 1
    }
}

/// The database was closed while a call waited for a connection.
struct Closed;

/// How long a call waits while the one it waits for goes on, before it
/// fails with SQLITE_BUSY rather than waiting for ever: that may be a
/// transaction of the same task.
const WAIT: Duration = Duration::from_secs(30);

fn busy(what: &str) -> Failure {
    Failure {
        code: "SQLITE_BUSY".to_string(),
        message: format!(
            "{what} for {} s; inside a transaction, use its database",
            WAIT.as_secs()
        ),
    }
}

/// Of a task that was cancelled while it waited: `Sqlite.hex` unwinds.
fn cancelled() -> Failure {
    Failure {
        code: String::new(),
        message: "the task was cancelled".to_string(),
    }
}

/// The turn to write, given back when this is dropped.
struct Writing(Arc<Shared>);

impl Writing {
    /// The turn, if no other call has it.
    fn try_take(shared: &Arc<Shared>) -> Option<Writing> {
        take_turn(shared).map(|()| Writing(shared.clone()))
    }

    /// The turn, once those before are done. Only on the task, never in a
    /// blocking call.
    fn wait(shared: &Arc<Shared>) -> Result<Writing, Failure> {
        if let Some(writing) = Writing::try_take(shared) {
            return Ok(writing);
        }
        match shared.writers.wait(Some(WAIT), || take_turn(shared)) {
            Waited::Given(()) => Ok(Writing(shared.clone())),
            Waited::TooLong => Err(busy("another write to this database has gone on")),
            Waited::Cancelled => Err(cancelled()),
        }
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        self.0.writing.store(false, Ordering::SeqCst);
        self.0.writers.pass(|| take_turn(&self.0));
    }
}

fn take_turn(shared: &Shared) -> Option<()> {
    let took = (shared.writing).compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst);
    took.is_ok().then_some(())
}

/// A slot of the database that this call has, and its connection once it
/// is asked for; given back when this is dropped.
struct Lent {
    shared: Arc<Shared>,
    index: usize,
    connection: Option<Connection>,
}

impl Lent {
    /// A slot, once one is free: the first for a call that `writes`, if it
    /// can have that one. Only on the task, never in a blocking call.
    fn wait(shared: &Arc<Shared>, writes: bool) -> Result<Lent, Failure> {
        let first = writes && shared.has_writer() && try_slot(shared, 0);
        let index = match first.then_some(0).or_else(|| take_slot(shared)) {
            Some(index) => index,
            None => {
                let take = || match shared.closed.load(Ordering::SeqCst) {
                    true => Some(Err(Closed)),
                    false => take_slot(shared).map(Ok),
                };
                // A database in memory has one connection, which a
                // transaction keeps between its statements. That of a file
                // has more, and only one of them writes.
                let most = (shared.slots.len() == 1).then_some(WAIT);
                match shared.lent.wait(most, take) {
                    Waited::Given(Ok(index)) => index,
                    Waited::Given(Err(Closed)) => return Err(closed()),
                    Waited::TooLong => {
                        return Err(busy(
                            "the one connection of this database in memory has been in use",
                        ))
                    }
                    Waited::Cancelled => return Err(cancelled()),
                }
            }
        };
        let lent = Lent {
            shared: shared.clone(),
            index,
            // SAFETY: this call took the slot.
            connection: unsafe { (*shared.slots[index].connection.get()).take() },
        };
        match shared.closed.load(Ordering::SeqCst) {
            true => Err(closed()),
            false => Ok(lent),
        }
    }

    /// The connection, opened when the slot is first used.
    fn connection(&mut self) -> Result<&mut Connection, Failure> {
        let connection = match &mut self.connection {
            Some(connection) => connection,
            none => none.insert(another_connection(&self.shared)?),
        };
        // Set for each call: after it gave up once, SQLite would not ask it
        // again before the next statement has run, and refused a script at
        // once that came after a transaction that was cut (D498).
        connection.busy_handler(Some(look_again)).map_err(failure)?;
        Ok(connection)
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        let shared = &self.shared;
        if !shared.closed.load(Ordering::SeqCst) {
            // SAFETY: this call has the slot still.
            unsafe { *shared.slots[self.index].connection.get() = self.connection.take() };
        }
        free_slot(shared, self.index);
        // `close` may have looked at this slot while it was taken.
        if shared.closed.load(Ordering::SeqCst) {
            close_idle(shared);
        }
    }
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
    /// The connection and the turn to write, until it ends.
    held: Mutex<Option<Held>>,
    /// Whether foreign keys are off on the connection while it runs, for
    /// a migration (`beginMigration`, T228): checked before it commits,
    /// and as `keys` says again once it ends.
    migration: bool,
    /// Whether the connection checked foreign keys before the migration.
    keys: bool,
    end: Arc<End>,
}

/// What SQLite did since `begin`: something in the transaction only when a
/// statement did it, also when another transaction is open by now
/// (`rollback; begin`).
#[derive(Default)]
struct End {
    /// Whether it committed or rolled back.
    passed: AtomicBool,
    /// Whether it committed, so that something is kept.
    kept: AtomicBool,
}

/// What a transaction has. The connection goes back before the turn.
struct Held {
    lent: Lent,
    _writing: Writing,
}

impl Drop for Transaction {
    fn drop(&mut self) {
        let held = self.held.get_mut().map(Option::take);
        if let Ok(Some(mut held)) = held {
            if let Ok(connection) = held.lent.connection() {
                let _ = connection.execute_batch("ROLLBACK");
                if self.migration {
                    restore_keys(connection, self.keys);
                }
            }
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
        // SQLite speaks of a readonly database then.
        rusqlite::Error::SqliteFailure(error, _)
            if error.extended_code == ffi::SQLITE_READONLY_DBMOVED =>
        {
            Failure {
                code: code_name(error.extended_code),
                message: MOVED.to_string(),
            }
        }
        rusqlite::Error::SqliteFailure(error, message) => Failure {
            code: code_name(error.extended_code),
            message: message.unwrap_or_else(|| error.to_string()),
        },
        // A statement SQLite does not take, when it says where.
        rusqlite::Error::SqlInputError { error, msg, .. } => Failure {
            code: code_name(error.extended_code),
            message: msg,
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
    // SQLite ends the name in a URI at `%00`, and gives each connection a
    // database of its own when it has none.
    if path.is_empty() || !query.is_empty() && path.starts_with("%00") {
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

thread_local! {
    /// The scope of the task that this thread runs a statement for.
    static ASKER: RefCell<Option<Cancel>> = const { RefCell::new(None) };
}

/// While it lives, this thread runs a statement for the task of a scope.
struct Asker(Option<Cancel>);

impl Asker {
    /// Never put into a function that lets a task wait, which may go on in
    /// another thread; nor is `drop`.
    #[inline(never)]
    fn new(is: Option<Cancel>) -> Asker {
        Asker(ASKER.replace(is))
    }
}

impl Drop for Asker {
    #[inline(never)]
    fn drop(&mut self) {
        ASKER.set(self.0.take());
    }
}

/// [`blocking`] for a statement, which stops waiting for the lock of another
/// program when the task is cancelled, as by a `Task.timeout` (D497). Not for
/// the end of a transaction, which is made also then.
fn asking<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    let scope = Cancel::running();
    blocking(move || {
        let _asker = Asker::new(scope);
        work()
    })
}

/// SQLite's busy handler, called when another program has the file's lock,
/// and after `looks` calls: whether to look again. It waits as that of
/// `sqlite3_busy_timeout` does, for five seconds in all.
fn look_again(looks: i32) -> bool {
    const PAUSES: [u64; 12] = [1, 2, 5, 10, 15, 20, 25, 25, 25, 50, 50, 100];
    const MOST: u64 = 5_000;
    // After 60 the five seconds are over.
    let looks = usize::try_from(looks).unwrap_or(0).min(100);
    let pause = |look: usize| PAUSES[look.min(PAUSES.len() - 1)];
    let waited = (0..looks).map(pause).sum::<u64>();
    let cancelled = || ASKER.with_borrow(|scope| scope.as_ref().is_some_and(Cancel::is_cancelled));
    if waited >= MOST || cancelled() {
        return false;
    }
    std::thread::sleep(Duration::from_millis(pause(looks).min(MOST - waited)));
    !cancelled()
}

/// The file of a database, for the connections after the first one. Each is
/// opened by its name when it is first needed, which may be long after that
/// one: a native crate may have the program work in another folder by then,
/// or the folder was moved and another one is in its place. Rows went into
/// two files (D496, D498).
struct Place {
    /// The name from the root, as SQLite has it. All connections have this
    /// one: SQLite keeps what they share by the name that the first one
    /// gave it, and removed the file of another database when the last one
    /// had a newer name.
    name: String,
    /// What the URL asks of SQLite, as `mode=ro`.
    asked: String,
    /// Which file it is. Windows does not say.
    #[cfg(unix)]
    file: Option<crate::held::unix::Mark>,
}

impl Place {
    /// That of the database that `first` has open, which was `path` to open.
    /// Nothing for one in memory, or whose name is no text.
    fn of(first: &Connection, path: &str) -> Option<Place> {
        let whole = first.path().filter(|name| !name.is_empty())?;
        if !std::path::Path::new(whole).exists() {
            return None;
        }
        let uri = path.strip_prefix("file:").unwrap_or("");
        let uri = uri.split('#').next().unwrap_or("");
        Some(Place {
            name: whole.to_string(),
            asked: uri.split_once('?').map_or("", |(_, asked)| asked).into(),
            #[cfg(unix)]
            file: crate::held::unix::Mark::of(&std::ffi::CString::new(whole).ok()?),
        })
    }

    /// Whether its name is still that of the file.
    fn is_there(&self) -> bool {
        #[cfg(unix)]
        if let (Some(file), Ok(name)) = (self.file, std::ffi::CString::new(&*self.name)) {
            return file.has(&name);
        }
        true
    }

    /// What another connection opens.
    fn again(&self) -> String {
        if self.asked.is_empty() {
            return self.name.clone();
        }
        let mut uri = String::from("file:");
        // `C:\a.db` of Windows is `/C:/a.db` in a URI.
        if cfg!(windows) {
            uri.push('/');
        }
        for byte in self.name.bytes() {
            match byte {
                b'\\' if cfg!(windows) => uri.push('/'),
                b'%' | b'?' | b'#' | 0x80.. => uri.push_str(&format!("%{byte:02X}")),
                _ => uri.push(char::from(byte)),
            }
        }
        format!("{uri}?{}", self.asked)
    }
}

/// Whether the database in memory that `first` has open, which was `path` to
/// open, is there for its other connections by its name.
fn is_shared(first: &Connection, path: &str) -> bool {
    let query = path.split_once('?').map_or("", |(_, query)| query);
    // Of two, SQLite takes the last one.
    let mut caches = query.split('&').filter(|asked| asked.starts_with("cache="));
    // One of `vfs=memdb` has a name; it is shared if that begins so.
    caches.next_back() == Some("cache=shared")
        || first.path().is_some_and(|name| name.starts_with('/'))
}

/// A further connection to the database of `shared`.
fn another_connection(shared: &Shared) -> Result<Connection, Failure> {
    let Some(place) = &shared.place else {
        return open_connection(&shared.path, &shared.path, &shared.setup);
    };
    // Before SQLite makes a file of that name, and after, as it may have been
    // moved just now.
    if !place.is_there() {
        return Err(moved(shared));
    }
    let connection = open_connection(&place.again(), &shared.path, &shared.setup)?;
    match place.is_there() {
        true => Ok(connection),
        false => Err(moved(shared)),
    }
}

/// Why a connection cannot look for what stands beside its database
/// (`sqlite_files`).
const MOVED: &str = "the database was moved, replaced or deleted while the program had it open";

fn moved(shared: &Shared) -> Failure {
    Failure {
        code: String::new(),
        message: format!("cannot open {} again: {MOVED}", shared.path),
    }
}

/// Opens `file`, which is `path` in messages, and runs `setup` on it.
fn open_connection(file: &str, path: &str, setup: &str) -> Result<Connection, Failure> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    #[cfg(unix)]
    {
        crate::sqlite_lock::install();
        crate::sqlite_files::watch();
    }
    // Not reaching the file is a failure to connect, with no code of its
    // own; SQLite's code goes in the message.
    let mut connection = Connection::open_with_flags(file, flags).map_err(|e| {
        let f = failure(e);
        let message = f
            .message
            .strip_suffix(&format!(": {file}"))
            .unwrap_or(&f.message);
        Failure {
            code: String::new(),
            message: format!("cannot open {path}: {message} ({})", f.code),
        }
    })?;
    connection.busy_handler(Some(look_again)).map_err(failure)?;
    // SQLite checks foreign keys only on a connection that asks, so that
    // `references` and `on delete` hold as they do in Postgres (D181).
    connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(failure)?;
    // SQLite takes `"name"` for the text `name` when no column is called so,
    // and a query of a table without that column (a migration that has not
    // run) gave the name in each row for its value. It is an error, as in
    // Postgres.
    for quoted in [
        DbConfig::SQLITE_DBCONFIG_DQS_DML,
        DbConfig::SQLITE_DBCONFIG_DQS_DDL,
    ] {
        connection.set_db_config(quoted, false).map_err(failure)?;
    }
    connection
        .create_scalar_function(
            "last_insert_rowid",
            0,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_INNOCUOUS,
            |call| {
                // SAFETY: only asked for its last id.
                let last = unsafe { call.get_connection()? }.last_insert_rowid();
                Ok(if last == *NO_ROW { BEFORE.get() } else { last })
            },
        )
        .map_err(failure)?;
    // Enough for an ordinary program's statements. Past this, the least
    // recently used one is prepared again.
    connection.set_prepared_statement_cache_capacity(256);
    if !setup.is_empty() {
        connection.execute_batch(setup).map_err(failure)?;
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
/// writes last of all while a call writes. Not inlined: a task may be on
/// another thread after a wait, so no caller keeps the address of this
/// thread's `LAST`.
#[inline(never)]
fn take_slot(shared: &Shared) -> Option<usize> {
    let count = shared.slots.len();
    let start = LAST.with(Cell::get) % count;
    let spared = shared.has_writer() && shared.writing.load(Ordering::Relaxed);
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
    !slot.load(Ordering::SeqCst)
        && slot
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
}

fn free_slot(shared: &Shared, index: usize) {
    shared.slots[index].taken.store(false, Ordering::SeqCst);
    shared.lent.pass(|| take_slot(shared).map(Ok));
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
/// lock may run again with the same arguments. SQLite has no NaN, and would
/// store NULL for it without a word.
fn stored(value: &Value) -> Result<ToSqlOutput<'_>, Failure> {
    Ok(ToSqlOutput::Borrowed(match value {
        Value::Null => ValueRef::Null,
        Value::Int(n) => ValueRef::Integer(*n),
        Value::Float(f) if f.is_nan() => {
            return Err(Failure {
                code: "SQLITE_MISMATCH".to_string(),
                message: "an argument is NaN, which SQLite cannot store".to_string(),
            })
        }
        Value::Float(f) => ValueRef::Real(*f),
        Value::Text(s) => ValueRef::Text(s.as_bytes()),
        Value::Blob(b) => ValueRef::Blob(b.as_slice()),
        Value::Bool(b) => ValueRef::Integer(i64::from(*b != 0)),
    }))
}

/// Whether `sql` changes tables and not their rows. A virtual table has
/// tables of its own, and SQLite counts the rows it puts in them.
fn changes_tables(sql: &str) -> bool {
    starts_with(sql, &["create", "drop", "alter"])
}

/// Whether `sql` is sure to write, from its first word. Others may too,
/// such as `WITH ... INSERT`: SQLite tells once one is prepared.
fn writes(sql: &str) -> bool {
    starts_with(sql, &["insert", "update", "delete", "replace"])
}

/// Whether the first word of `sql`, after spaces and comments, is one of
/// `words`.
fn starts_with(mut sql: &str, words: &[&str]) -> bool {
    let word = loop {
        let rest = sql.trim_start();
        let after = if let Some(line) = rest.strip_prefix("--") {
            line.split_once('\n')
        } else if let Some(comment) = rest.strip_prefix("/*") {
            comment.split_once("*/")
        } else {
            break rest.split(|c: char| !c.is_ascii_alphabetic()).next();
        };
        sql = after.map_or("", |(_, after)| after);
    };
    let word = word.unwrap_or_default();
    words.iter().any(|w| word.eq_ignore_ascii_case(w))
}

/// What a connection says its last inserted row is while a statement runs
/// that has inserted none. SQLite keeps the id of the last one on the
/// connection, and the row of this statement may have the same: that of the
/// first row of a table, after the first one of another. No program knows
/// this number, so it is no row's.
static NO_ROW: LazyLock<i64> =
    LazyLock::new(|| RandomState::new().hash_one("no row") as i64 | i64::MIN);

thread_local! {
    /// The id that `last_insert_rowid()` gives in a statement that has
    /// inserted no row, which is that of the statement before.
    static BEFORE: Cell<i64> = const { Cell::new(0) };
}

/// Forgets the last inserted row of a connection, until this is dropped.
struct Forgotten<'a>(&'a Connection, i64);

impl<'a> Forgotten<'a> {
    fn of(connection: &'a Connection) -> Self {
        let before = connection.last_insert_rowid();
        BEFORE.set(before);
        set_last(connection, *NO_ROW);
        Forgotten(connection, before)
    }

    /// The row inserted since: by the statement itself, as SQLite puts back
    /// what a trigger changes.
    fn since(&self) -> Option<i64> {
        let last = self.0.last_insert_rowid();
        (last != *NO_ROW).then_some(last)
    }
}

impl Drop for Forgotten<'_> {
    fn drop(&mut self) {
        if self.since().is_none() {
            set_last(self.0, self.1);
        }
    }
}

fn set_last(connection: &Connection, id: i64) {
    // SAFETY: the connection is open, and this thread has it.
    unsafe { ffi::sqlite3_set_last_insert_rowid(connection.handle(), id) }
}

/// `1 argument`, `2 arguments`; `1 was`, `2 were`.
pub(crate) fn counted(n: usize, word: &str) -> String {
    match (n, word) {
        (1, _) => format!("1 {word}"),
        (_, "was") => format!("{n} were"),
        _ => format!("{n} {word}s"),
    }
}

/// A statement and its arguments.
struct Asked {
    sql: String,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
}

/// Why a statement outside a transaction did not run.
enum Stopped {
    /// Another call has the turn to write, and this one writes.
    NoTurn,
    /// While reading, before it wrote anything.
    Reading(Failure),
    Writing(Failure),
}

/// How a blocking call for a statement ended.
enum Ran {
    Done(Result<Answer, Failure>),
    /// It needs the turn to write, and has done nothing yet.
    NeedsTurn(Asked),
}

/// Runs a statement outside a transaction, in a blocking call.
fn run(mut lent: Lent, turn: Option<Writing>, asked: Asked) -> Ran {
    let shared = lent.shared.clone();
    let ran = match lent.connection() {
        Ok(connection) => run_outside(&shared, connection, &asked, turn.is_some())
            .and_then(|answer| alone(connection, Ok(answer)).map_err(Stopped::Writing)),
        Err(f) => Err(Stopped::Writing(f)),
    };
    // The connection first, so the next to write finds it.
    drop(lent);
    let had_turn = turn.is_some();
    drop(turn);
    match ran {
        Ok(answer) => Ran::Done(Ok(answer)),
        Err(Stopped::NoTurn) => Ran::NeedsTurn(asked),
        // Reading takes SQLite's shared lock, and so does preparing, which
        // reads the schema on a new connection. While other connections
        // write one after another, SQLite's busy handler can find the file
        // locked each time it looks, until its time ends: a connection
        // opened while tasks wrote got SQLITE_BUSY so. Such a read waits for
        // the turn to write, when no write of this database holds the file,
        // and runs again; it has changed nothing yet.
        Err(Stopped::Reading(f)) if f.code == "SQLITE_BUSY" && !had_turn => Ran::NeedsTurn(asked),
        Err(Stopped::Reading(f) | Stopped::Writing(f)) => Ran::Done(Err(f)),
    }
}

/// Runs a statement outside a transaction; `held` says whether this call
/// has the turn to write already.
fn run_outside(
    shared: &Arc<Shared>,
    connection: &Connection,
    asked: &Asked,
    held: bool,
) -> Result<Answer, Stopped> {
    // Prepared once per connection and kept: the same text is parsed and
    // checked against the schema only the first time it runs here.
    let mut statement = cached(connection, &asked.sql).map_err(Stopped::Reading)?;
    if statement.readonly() {
        return run_prepared(connection, &mut statement, asked).map_err(Stopped::Reading);
    }
    // A write takes the write lock first. Otherwise it starts as a reader,
    // and SQLite refuses the reader's upgrade at once while another
    // connection writes, without asking the busy handler: with tasks
    // writing one file, some got SQLITE_BUSY.
    let _turn = match held {
        true => None,
        false => Some(Writing::try_take(shared).ok_or(Stopped::NoTurn)?),
    };
    control(connection, "BEGIN IMMEDIATE")
        .and_then(|()| {
            let answer = run_prepared(connection, &mut statement, asked);
            let ended = match answer {
                Ok(_) => control(connection, "COMMIT"),
                Err(_) => Ok(()),
            };
            if answer.is_err() || ended.is_err() {
                let _ = connection.execute_batch("ROLLBACK");
            }
            ended.and(answer)
        })
        .map_err(Stopped::Writing)
}

/// Runs `BEGIN IMMEDIATE` or `COMMIT`, prepared once per connection.
fn control(connection: &Connection, sql: &str) -> Result<(), Failure> {
    cached(connection, sql)?.raw_execute().map_err(failure)?;
    Ok(())
}

/// What a statement or a script outside a transaction gave. One that left a
/// transaction open is rolled back, and is an error: `begin`, or a script
/// with it whose next statement failed. Another call may be lent the
/// connection next, and what it writes would be lost with that transaction
/// (D430).
fn alone<T>(connection: &Connection, done: Result<T, Failure>) -> Result<T, Failure> {
    if connection.is_autocommit() {
        return done;
    }
    let _ = connection.execute_batch("ROLLBACK");
    done.and(Err(Failure {
        code: "SQLITE_MISUSE".to_string(),
        message: "the statement left a transaction open, which was rolled back; \
                  use Sql.transaction"
            .to_string(),
    }))
}

/// The statement for `sql` on `connection`, taken from its cache when this
/// text has run here before. Dropping it puts the statement back.
fn cached<'a>(
    connection: &'a Connection,
    sql: &str,
) -> Result<rusqlite::CachedStatement<'a>, Failure> {
    connection.prepare_cached(sql).map_err(failure)
}

/// The numbers of the placeholders such as `?1` in `sql`, in order: not of
/// what looks like one in a string, a quoted name or a comment.
fn numbered(sql: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = sql;
    while let Some(at) = rest.find(['?', '\'', '"', '`', '[', '-', '/']) {
        let after = &rest[at + 1..];
        let (skip, end) = match rest.as_bytes()[at] {
            b'?' => {
                let digits = after.bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 {
                    found.push(&rest[at..=at + digits]);
                }
                rest = &after[digits..];
                continue;
            }
            b'[' => (0, "]"),
            b'-' if after.starts_with('-') => (1, "\n"),
            b'/' if after.starts_with('*') => (1, "*/"),
            b'-' | b'/' => {
                rest = after;
                continue;
            }
            // One written twice in a string begins another at once.
            _ => (0, &rest[at..at + 1]),
        };
        rest = (after[skip..].split_once(end)).map_or("", |(_, after)| after);
    }
    found
}

/// Gives `statement` its values: `named` for the placeholders with one of
/// the `names`, and `args` for the others, in order. SQLite counts them all
/// together, so the `?` after two names is its third (D480).
fn bind(statement: &mut rusqlite::Statement<'_>, asked: &Asked) -> Result<(), Failure> {
    let Asked {
        sql,
        args,
        names,
        named,
    } = asked;
    let refused = |message: String| {
        Err(Failure {
            code: "SQLITE_RANGE".to_string(),
            message,
        })
    };
    let fits = |wanted: usize| match args.len() == wanted {
        true => Ok(()),
        false => refused(format!(
            "the statement takes {}, and {} given",
            counted(wanted, "argument"),
            counted(args.len(), "was")
        )),
    };
    if names.is_empty() {
        fits(statement.parameter_count())?;
        for (i, value) in args.iter().enumerate() {
            statement
                .raw_bind_parameter(i + 1, stored(value)?)
                .map_err(failure)?;
        }
        return Ok(());
    }
    let after_a_name = |number: &str| {
        refused(format!(
            "`{number}` stands after a placeholder with a name, which SQLite counts too; write `?`"
        ))
    };
    // `?1` after a first `:name` is that one, and has its name.
    for number in numbered(sql) {
        let at = number[1..].parse().unwrap_or(0);
        if statement.parameter_name(at) != Some(number) {
            return after_a_name(number);
        }
    }
    let mut wanted = 0;
    let mut mixed = false;
    for at in 1..=statement.parameter_count() {
        let name = statement.parameter_name(at).map(str::to_string);
        let value = match name.as_deref() {
            // `?`, or a number between those of `?1` and `?3`.
            None => {
                wanted += 1;
                args.get(wanted - 1)
            }
            Some(name) if name.starts_with('?') => {
                if mixed {
                    return after_a_name(name);
                }
                wanted += 1;
                args.get(wanted - 1)
            }
            // `:name`, `@name` or `$name`.
            Some(name) => {
                mixed = true;
                let found = names.iter().position(|given| *given == name[1..]);
                let Some(found) = found.and_then(|i| named.get(i)) else {
                    return refused(format!("no value was given for `{name}`"));
                };
                Some(found)
            }
        };
        if let Some(value) = value {
            statement
                .raw_bind_parameter(at, stored(value)?)
                .map_err(failure)?;
        }
    }
    // A named argument the statement does not use is left out, so one
    // record's `toSql` serves every statement about it.
    fits(wanted)
}

fn run_prepared(
    connection: &Connection,
    statement: &mut rusqlite::Statement<'_>,
    asked: &Asked,
) -> Result<Answer, Failure> {
    let sql = &asked.sql;
    bind(statement, asked)?;
    let named = |statement: &rusqlite::Statement<'_>| -> Vec<String> {
        statement.column_names().map(String::from).collect()
    };
    let mut columns = Vec::new();
    let mut rows = Rows::default();
    // Both are of the last statement that set them, which this one may not.
    let (changes, last) = (connection.total_changes(), Forgotten::of(connection));
    {
        let mut found = statement.raw_query();
        while let Some(row) = found.next().map_err(failure)? {
            // Not before the first step: SQLite prepares a kept statement
            // again in it when a table has changed since, and `select *`
            // may then have other columns.
            if rows.count == 0 {
                columns = named(row.as_ref());
                rows.width = columns.len();
            }
            for i in 0..rows.width {
                rows.add(row.get_ref(i).map_err(failure)?);
            }
            rows.count += 1;
        }
    }
    if rows.count == 0 {
        columns = named(statement);
    }
    let (changed, inserted) = if connection.total_changes() == changes {
        (0, last.since())
    } else if changes_tables(sql) {
        (0, None)
    } else {
        (connection.changes() as i64, last.since())
    };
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
    // The first connection is opened now, so a bad path or `setup`
    // fails here.
    let first = open_connection(&path, &path, &setup)?;
    let place = Place::of(&first, &path);
    let text = first.path().is_some();
    let most = if text && place.is_none() && !is_shared(&first, &path) {
        1
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 8)
    };
    let mut shared = Shared {
        path,
        place,
        setup,
        slots: (0..most)
            .map(|_| Slot {
                taken: AtomicBool::new(false),
                connection: UnsafeCell::new(None),
            })
            .collect(),
        closed: AtomicBool::new(false),
        lent: Line::default(),
        writing: AtomicBool::new(false),
        writers: Line::default(),
    };
    *shared.slots[0].connection.get_mut() = Some(first);
    Ok(Database {
        shared: Arc::new(shared),
    })
}

/// Runs one statement with positional `args`, and `named` values for the
/// `:name`, `@name` or `$name` placeholders in `names`.
#[export]
pub fn sqlite_execute(
    db: &Database,
    sql: String,
    args: Vec<Value>,
    names: Vec<String>,
    named: Vec<Value>,
) -> Result<Answer, Failure> {
    // One that is sure to write waits for its turn at once, unless a
    // transaction may keep the only connection: then it waits for that.
    let mut turn = match db.shared.has_writer() && writes(&sql) {
        true => Some(Writing::wait(&db.shared)?),
        false => None,
    };
    let mut asked = Asked {
        sql,
        args,
        names,
        named,
    };
    loop {
        let lent = Lent::wait(&db.shared, turn.is_some())?;
        asked = match asking(move || run(lent, turn, asked)) {
            Some(Ran::Done(answer)) => return answer,
            Some(Ran::NeedsTurn(asked)) => asked,
            None => return Err(cancelled()),
        };
        turn = Some(Writing::wait(&db.shared)?);
    }
}

/// Runs statements separated by `;`, with no arguments.
#[export]
pub fn sqlite_execute_multiple(db: &Database, sql: String) -> Result<i64, Failure> {
    let turn = Writing::wait(&db.shared)?;
    let mut lent = Lent::wait(&db.shared, true)?;
    asking(move || {
        let done =
            (lent.connection()).and_then(|c| alone(c, c.execute_batch(&sql).map_err(failure)));
        drop(lent);
        drop(turn);
        done.map(|()| 0)
    })
    .unwrap_or_else(|| Err(cancelled()))
}

/// A connection inside `BEGIN IMMEDIATE`, as Turso's write transaction.
#[export]
pub fn sqlite_begin(db: &Database) -> Result<Transaction, Failure> {
    begin(db, false)
}

/// [`sqlite_begin`] for a migration (T228): foreign keys off on its
/// connection until it ends, so that a table built again keeps the rows
/// that reference it, and checked before it commits, as SQLite's
/// documentation for changing a table says. `BEGIN IMMEDIATE` holds the
/// database's write lock, so no other connection or process writes, nor
/// runs a migration, until it ends (D190).
#[export]
pub fn sqlite_begin_migration(db: &Database) -> Result<Transaction, Failure> {
    begin(db, true)
}

fn begin(db: &Database, migration: bool) -> Result<Transaction, Failure> {
    let writing = Writing::wait(&db.shared)?;
    let mut held = Held {
        lent: Lent::wait(&db.shared, true)?,
        _writing: writing,
    };
    asking(move || {
        let start = match migration {
            true => "PRAGMA foreign_keys = OFF; BEGIN IMMEDIATE",
            false => "BEGIN IMMEDIATE",
        };
        let connection = held.lent.connection()?;
        // On unless the program turned them off.
        let keys = !migration
            || connection
                .pragma_query_value(None, "foreign_keys", |row| row.get(0))
                .unwrap_or(true);
        if let Err(e) = connection.execute_batch(start) {
            if migration {
                restore_keys(connection, keys);
            }
            return Err(failure(e));
        }
        let end = Arc::new(End::default());
        let watched = watch_end(connection, &end);
        let tx = Transaction {
            held: Mutex::new(Some(held)),
            migration,
            keys,
            end,
        };
        watched.map(|()| tx)
    })
    .unwrap_or_else(|| Err(cancelled()))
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

fn ended() -> Failure {
    Failure {
        code: String::new(),
        message: "the transaction has ended".to_string(),
    }
}

/// Notes in `end` when a transaction on `connection` ends. The next one
/// that begins on it takes the place of this one here.
fn watch_end(connection: &mut Connection, end: &Arc<End>) -> Result<(), Failure> {
    let committed = end.clone();
    let commit = move || {
        committed.kept.store(true, Ordering::Relaxed);
        committed.passed.store(true, Ordering::Relaxed);
        // It may commit.
        false
    };
    let rolled_back = end.clone();
    let rollback = move || rolled_back.passed.store(true, Ordering::Relaxed);
    connection.commit_hook(Some(commit)).map_err(failure)?;
    connection.rollback_hook(Some(rollback)).map_err(failure)
}

fn within<T>(
    tx: &Transaction,
    f: impl FnOnce(&Connection) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let mut held = tx.held.lock().unwrap_or_else(|e| e.into_inner());
    let connection = held.as_mut().ok_or_else(ended)?.lent.connection()?;
    // What runs after a `commit`, or after a failure for which SQLite rolled
    // all of it back (a full disk, `or rollback`), would run outside the
    // transaction and be kept (D430), or in another one, which is told as
    // this one (`rollback; begin`, D479).
    still_inside(tx, connection)?;
    let done = f(connection)?;
    still_inside(tx, connection)?;
    Ok(done)
}

fn still_inside(tx: &Transaction, connection: &Connection) -> Result<(), Failure> {
    match connection.is_autocommit() || tx.end.passed.load(Ordering::Relaxed) {
        false => Ok(()),
        true => Err(Failure {
            code: "SQLITE_MISUSE".to_string(),
            message: "a statement ended the transaction, or failed and rolled it back".to_string(),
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
    let asked = Asked {
        sql,
        args,
        names,
        named,
    };
    within(tx, |connection| {
        let mut statement = cached(connection, &asked.sql)?;
        run_prepared(connection, &mut statement, &asked)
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
    let taken = tx.held.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut held = taken.ok_or_else(ended)?;
    // Before what is done here.
    let kept = tx.end.kept.load(Ordering::Relaxed);
    let done = finish(tx, held.lent.connection()?, commit);
    drop(held);
    if commit == 0 && kept {
        return Err(Failure {
            code: "SQLITE_MISUSE".to_string(),
            message: "a statement committed the transaction, so a part of it was kept".to_string(),
        });
    }
    done.map(|()| 0)
}

/// The end of `tx` on its connection.
fn finish(tx: &Transaction, connection: &Connection, commit: i64) -> Result<(), Failure> {
    let inside = still_inside(tx, connection);
    // A migration's references are checked before it commits (T228).
    let broken = match (tx.migration, commit == 1) {
        (true, true) => broken_references(connection),
        _ => Ok(Vec::new()),
    };
    let done = match broken {
        // Nothing is left to roll back.
        _ if connection.is_autocommit() && commit == 0 => Ok(()),
        // What is open is rolled back below.
        _ if commit == 1 && inside.is_err() => inside,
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
        restore_keys(connection, tx.keys);
    }
    done
}

/// Closes the idle connections; the others close when they come back.
#[export]
pub fn sqlite_close(db: &Database) -> i64 {
    db.shared.closed.store(true, Ordering::SeqCst);
    close_idle(&db.shared);
    // The calls that wait for a connection learn it is closed.
    db.shared.lent.pass(|| Some(Err(Closed)));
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
        for nameless in ["sqlite:", "file:?cache=shared", "sqlite:%00?cache=shared"] {
            assert!(path_of(nameless).is_err(), "{nameless}");
        }
    }

    #[test]
    fn a_further_connection_is_to_the_same_file() {
        // Attack round 39 (D498): another file had taken the name, and rows
        // went there.
        let folder = std::env::temp_dir().join(format!("hex-test-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let name = |inside: &str| folder.join(inside).to_str().unwrap().to_string();
        std::fs::create_dir_all(name("a %41 ü#")).unwrap();
        let file = name("a %41 ü#/x.db");
        let asked = file.replace('%', "%25").replace('#', "%23");
        for url in [
            format!("file:{asked}?mode=rwc"),
            format!("file:{asked}?cache=private"),
        ] {
            let db = sqlite_open(url, String::new()).unwrap_or_else(|f| panic!("{}", f.message));
            let made = "create table if not exists t (n integer)".to_string();
            sqlite_execute_multiple(&db, made).unwrap_or_else(|f| panic!("{}", f.message));
            let is = db.shared.place.as_ref().unwrap();
            let id = |name: &str| std::fs::canonicalize(name).unwrap();
            assert!(is.is_there());
            assert_eq!(id(&is.name), id(&file));
            let other = another_connection(&db.shared).unwrap_or_else(|f| panic!("{}", f.message));
            assert_eq!(id(other.path().unwrap()), id(&file));
            other.execute_batch("insert into t values (1)").unwrap();
        }
        #[cfg(unix)]
        {
            std::fs::write(name("other.db"), "").unwrap();
            // Another file with that name.
            let db = sqlite_open(format!("sqlite:{}", name("other.db")), String::new());
            let db = db.unwrap_or_else(|f| panic!("{}", f.message));
            std::fs::rename(name("other.db"), name("moved.db")).unwrap();
            for there in [false, true] {
                if there {
                    std::fs::write(name("other.db"), "").unwrap();
                }
                let message = another_connection(&db.shared).err().unwrap().message;
                assert!(message.contains("was moved, replaced"), "{message}");
                assert_eq!(std::path::Path::new(&name("other.db")).exists(), there);
            }
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[cfg(unix)]
    #[test]
    fn a_transaction_ends_in_its_file_when_that_is_moved() {
        // SQLite removed its journal by the old name, which was that of the
        // next database there, and left its own for the next one that opened
        // the file, which took back what was told as kept (D498).
        let folder = std::env::temp_dir().join(format!("hex-test-moved-{}", std::process::id()));
        let away = folder.with_extension("away");
        let _ = std::fs::remove_dir_all(&folder);
        let _ = std::fs::remove_dir_all(&away);
        let all = |db: &Database| {
            let sql = "select n from t".to_string();
            let rows = sqlite_execute(db, sql, Vec::new(), Vec::new(), Vec::new());
            rows.map(|answer| answer.rows.count).map_err(|f| f.message)
        };
        let run = |db: &Database, sql: &str| {
            let done = sqlite_execute_multiple(db, sql.to_string());
            done.unwrap_or_else(|f| panic!("{}", f.message));
        };
        let file = folder.join("a.db");
        let url = format!("sqlite:{}", file.to_str().unwrap());
        let open =
            || sqlite_open(url.clone(), String::new()).unwrap_or_else(|f| panic!("{}", f.message));
        for (log, commit, dropped) in [
            (false, 1, false),
            (false, 0, false),
            (false, 0, true),
            (true, 1, false),
        ] {
            std::fs::create_dir_all(&folder).unwrap();
            let db = open();
            if log {
                run(&db, "pragma journal_mode = wal");
            }
            run(&db, "create table t (n integer); insert into t values (1)");
            let tx = sqlite_begin(&db).unwrap_or_else(|f| panic!("{}", f.message));
            let insert = || sqlite_tx_execute_multiple(&tx, "insert into t values (2)".to_string());
            assert!(insert().is_ok());
            std::fs::rename(&folder, &away).unwrap();
            std::fs::create_dir(&folder).unwrap();
            let other = Connection::open(&file).unwrap();
            let half = "create table t (n); begin; insert into t values (7)";
            other.execute_batch(half).unwrap();
            let journal = folder.join("a.db-journal");
            assert!(journal.exists());
            assert!(insert().is_ok());
            match dropped {
                true => drop(tx),
                false => assert!(sqlite_finish(&tx, commit).is_ok()),
            }
            assert!(journal.exists());
            other.execute_batch("commit").unwrap();
            drop(other);
            if !log {
                assert!(all(&db).is_err_and(|message| message.contains("was moved")));
            }
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::rename(&away, &folder).unwrap();
            let rows = if commit == 1 { 3 } else { 1 };
            assert_eq!(all(&db), Ok(rows));
            sqlite_close(&db);
            assert_eq!(all(&open()), Ok(rows));
            let _ = std::fs::remove_dir_all(&folder);
        }
    }

    #[test]
    fn a_database_in_memory_is_one_for_all_its_connections() {
        // Attack round 38 (D496): only `:memory:` by itself was.
        for url in [
            "sqlite::memory:",
            "file::memory:?a=1",
            "file:b?mode=memory",
            "file:/b?mode=memory",
            "file:b?vfs=memdb",
            "file:b?mode=memory&cache=shared",
            "file:/hex-test-b?vfs=memdb",
        ] {
            let db =
                sqlite_open(url.into(), String::new()).unwrap_or_else(|f| panic!("{}", f.message));
            let made = "create table t (n integer)".to_string();
            sqlite_execute_multiple(&db, made).unwrap_or_else(|f| panic!("{}", f.message));
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        for _ in 0..20 {
                            let insert = "insert into t values (1)".to_string();
                            sqlite_execute_multiple(&db, insert)
                                .unwrap_or_else(|f| panic!("{url}: {}", f.message));
                        }
                    });
                }
            });
        }
    }

    #[test]
    fn a_cancelled_task_does_not_wait_for_another_programs_lock() {
        // Attack round 37 (D497): a time limit of 100 ms came after 10 s, as
        // nothing reached SQLite while it waited.
        let folder = std::env::temp_dir().join(format!("hex-test-lock-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.db");
        // Before SQLite is first used, as everywhere.
        #[cfg(unix)]
        crate::sqlite_lock::install();
        let other = Connection::open(&file).unwrap();
        let script = "create table t (n); begin exclusive";
        other.execute_batch(script).unwrap();
        let url = format!("sqlite:{}", file.display());
        let times = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let out = times.clone();
        let ended = crate::sched::run(2, move || {
            let db = sqlite_open(url, String::new()).unwrap_or_else(|f| panic!("{}", f.message));
            let (select, insert) = ("select * from t", "insert into t values (1)");
            for sql in [select, insert] {
                let start = std::time::Instant::now();
                let scope = Cancel::default();
                let limit = {
                    let scope = scope.clone();
                    crate::reactor::after(Duration::from_millis(100), move || scope.cancel())
                };
                let sql = sql.to_string();
                let none = || (Vec::new(), Vec::new(), Vec::new());
                let (args, names, named) = none();
                let answer = scope.run(|| sqlite_execute(&db, sql, args, names, named));
                limit.stop();
                assert!(answer.is_err());
                out.lock().unwrap().push(start.elapsed());
            }
        });
        drop(other);
        let _ = std::fs::remove_dir_all(&folder);
        ended.unwrap();
        let took = times.lock().unwrap();
        assert_eq!(took.len(), 2);
        assert!(took.iter().all(|t| *t < Duration::from_secs(2)), "{took:?}");
    }

    #[test]
    fn a_script_waits_after_a_transaction_that_was_cut() {
        // Attack round 39 (D498): it was refused at once.
        let folder = std::env::temp_dir().join(format!("hex-test-next-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.db");
        #[cfg(unix)]
        crate::sqlite_lock::install();
        let other = Connection::open(&file).unwrap();
        let script = "create table t (n); begin exclusive";
        other.execute_batch(script).unwrap();
        let url = format!("sqlite:{}", file.display());
        let ended = crate::sched::run(1, move || {
            let db = sqlite_open(url, String::new()).unwrap_or_else(|f| panic!("{}", f.message));
            let scope = Cancel::default();
            let cut = scope.clone();
            let limit = crate::reactor::after(Duration::from_millis(50), move || cut.cancel());
            assert!(scope.run(|| sqlite_begin(&db)).is_err());
            limit.stop();
            let free = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                other.execute_batch("rollback").unwrap();
            });
            let insert = "insert into t values (1)".to_string();
            let answer = sqlite_execute_multiple(&db, insert);
            free.join().unwrap();
            answer.unwrap_or_else(|f| panic!("{}", f.message));
        });
        let _ = std::fs::remove_dir_all(&folder);
        ended.unwrap();
    }

    #[test]
    fn it_looks_again_for_five_seconds() {
        assert!(look_again(0) && look_again(1));
        // 1 + 2 + 5 + 10 + 15 + 20 + 3 * 25 + 2 * 50, and 48 times 100.
        assert!(!look_again(60) && !look_again(i32::MAX - 1));
    }

    #[test]
    fn numbers_are_found_outside_texts_and_comments() {
        let sql =
            "select ?1, '?2 it''s ?3', \"?4\", `?5`, [?6], ? -- ?7\n, ?08 /* ?9 '*/ - ?10 / ?";
        assert_eq!(numbered(sql), ["?1", "?08", "?10"]);
        assert_eq!(numbered("select '?1"), [""; 0]);
        assert_eq!(numbered("select 1 /* é ?1"), [""; 0]);
    }

    #[test]
    fn a_number_that_is_the_placeholder_of_a_name_is_refused() {
        // Attack round 25 (D481): it took the value of the name.
        let db = sqlite_open("sqlite::memory:".into(), String::new())
            .unwrap_or_else(|f| panic!("{}", f.message));
        let ran = |sql: &str, args: Vec<Value>| {
            let n = Value::Text("n".into());
            sqlite_execute(&db, sql.into(), args, vec!["n".into()], vec![n])
                .map(|answer| answer.rows.list())
                .map_err(|f| f.message)
        };
        let refused = "`?1` stands after a placeholder with a name, which SQLite counts too; \
                       write `?`";
        assert_eq!(ran("select :n, ?1", vec![]).err().unwrap(), refused);
        assert_eq!(
            ran("select :n, ?1", vec![Value::Int(1)]).err().unwrap(),
            refused
        );
        assert!(ran("select ?1, :n, ?1", vec![Value::Int(1)]).is_ok());
        assert!(ran("select :n, '?1'", vec![]).is_ok());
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
    fn the_columns_are_those_of_the_table_now() {
        let db = sqlite_open("sqlite::memory:".into(), String::new())
            .unwrap_or_else(|f| panic!("{}", f.message));
        let ran = |sql: &str| {
            let done = sqlite_execute(&db, sql.into(), vec![], vec![], vec![]);
            let done = done.unwrap_or_else(|f| panic!("{sql}: {}", f.message));
            let widths: Vec<usize> = done.rows.list().iter().map(|r| r.len()).collect();
            (done.columns.join(" "), widths)
        };
        let all = "select * from t";
        for (change, columns, rows) in [
            ("create table t (a int, b int)", "a b", 0),
            ("insert into t values (1, 2)", "a b", 1),
            ("alter table t add column c int", "a b c", 1),
            ("alter table t drop column a", "b c", 1),
            ("delete from t", "b c", 0),
            ("alter table t rename column b to d", "d c", 0),
        ] {
            ran(change);
            let width = columns.split(' ').count();
            assert_eq!(
                ran(all),
                (columns.to_string(), vec![width; rows]),
                "{change}"
            );
        }
    }

    #[test]
    fn the_id_and_the_count_are_of_the_statement() {
        let db = sqlite_open("sqlite::memory:".into(), String::new())
            .unwrap_or_else(|f| panic!("{}", f.message));
        let ran = |sql: &str| {
            let done = sqlite_execute(&db, sql.into(), vec![], vec![], vec![]);
            let done = done.unwrap_or_else(|f| panic!("{sql}: {}", f.message));
            (done.changed, done.inserted)
        };
        ran("create table users (id integer primary key, email text unique, n int)");
        ran("create table orders (id integer primary key, n int)");
        ran("create table log (id integer primary key, what text)");
        ran("create table keys (k text primary key) without rowid");
        ran("create trigger t after update on users begin insert into log values (null, 'u'); end");
        ran("create trigger k after insert on keys begin insert into log values (null, 'k'); end");
        ran("create view v as select n from orders");
        ran("create trigger v instead of insert on v begin insert into orders (n) values (new.n); end");

        assert_eq!(ran("insert into users (email) values ('a')"), (1, Some(1)));
        // The same id again, in another table.
        assert_eq!(ran("insert into orders (n) values (1)"), (1, Some(1)));
        // An update, whose trigger inserts row 1 of a third table.
        let upsert =
            "insert into users (email) values ('a') on conflict (email) do update set n = 2";
        assert_eq!(ran(upsert), (1, None));
        assert_eq!(
            ran("insert into orders values (7, 1), (8, 1)"),
            (2, Some(8))
        );
        assert_eq!(ran(upsert), (1, None));
        assert_eq!(ran("insert into users (email) values ('b')"), (1, Some(2)));
        assert_eq!(
            ran("insert into users (email) values ('b') on conflict do nothing"),
            (0, None)
        );
        assert_eq!(ran("insert into keys values ('x')"), (1, None));
        assert_eq!(ran("insert into v values (5)"), (0, None));
        assert_eq!(
            ran("with x(n) as (select 5) insert into orders (n) select n from x"),
            (1, Some(10))
        );
        assert_eq!(ran("replace into orders values (10, 2)"), (1, Some(10)));
        for sql in [
            "create table if not exists users (id int)",
            "create table fresh (id int)",
            "create index i on orders (n)",
            "alter table fresh add column z int",
            "drop table fresh",
            "select 1",
            "update users set n = 1 where n = 100",
        ] {
            assert_eq!(ran(sql), (0, None), "{sql}");
        }
        assert_eq!(ran("delete from orders"), (5, None));

        // The last id is the connection's: a statement that inserts nothing
        // keeps it, and one that asks for it gets it.
        let last = || {
            let done = sqlite_execute(&db, LAST.into(), vec![], vec![], vec![]);
            match done.unwrap_or_else(|f| panic!("{}", f.message)).rows.list()[0][0] {
                Value::Int(id) => id,
                _ => panic!("no id"),
            }
        };
        const LAST: &str = "select last_insert_rowid()";
        assert_eq!(last(), 10);
        ran("insert into orders values (20, 1)");
        assert_eq!(
            ran("insert into keys values (last_insert_rowid())"),
            (1, None)
        );
        assert_eq!(last(), 20);
        let two = "insert into orders (n) values (last_insert_rowid()), (last_insert_rowid())";
        assert_eq!(ran(two), (2, Some(22)));
        let ns = sqlite_execute(
            &db,
            "select n from orders where id > 20".into(),
            vec![],
            vec![],
            vec![],
        );
        let ns = ns.unwrap_or_else(|f| panic!("{}", f.message)).rows.list();
        assert!(matches!(
            (&ns[0][0], &ns[1][0]),
            (Value::Int(20), Value::Int(21))
        ));
        let failed = "insert into orders values (last_insert_rowid(), 1)";
        assert!(sqlite_execute(&db, failed.into(), vec![], vec![], vec![]).is_err());
        assert_eq!(last(), 22);

        // A virtual table keeps its rows in tables of its own.
        assert_eq!(
            ran("/* a */ -- b\n Create virtual table notes using fts5(body)"),
            (0, None)
        );
        assert_eq!(ran("insert into users (id) values (30)"), (1, Some(30)));
        assert_eq!(
            ran("insert into notes (rowid, body) values (30, 'a')"),
            (1, Some(30))
        );
        assert_eq!(ran("insert into notes (body) values ('b')"), (1, Some(31)));
        assert_eq!(ran("drop table notes"), (0, None));
        // An update whose trigger inserts in the same table.
        ran("create trigger s after update on orders begin insert into orders (n) values (0); end");
        let upsert = "insert into orders (id) values (20) on conflict (id) do update set n = 2";
        assert_eq!(ran(upsert), (1, None));
    }

    #[test]
    fn statements_that_write() {
        assert!(writes("insert into t values (1)"));
        assert!(writes("  -- note\n /* x */ REPLACE INTO t VALUES (1)"));
        assert!(writes("/* x */ Update t set a = 1"));
        assert!(!writes("insertion"));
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
        assert!(!db.0.shared.writing.load(Ordering::SeqCst));
    }

    #[test]
    fn every_connection_runs_the_setup() {
        let db = File::set_up("setup", "PRAGMA synchronous = OFF; PRAGMA cache_size = 77");
        let shared = &db.0.shared;
        // All of them out at once, so that each is opened.
        let all: Vec<_> = (0..shared.slots.len())
            .map(|_| Lent::wait(shared, false).unwrap_or_else(|f| panic!("{}", f.message)))
            .collect();
        for mut lent in all {
            let connection = (lent.connection()).unwrap_or_else(|f| panic!("{}", f.message));
            let of = |name: &str| -> i64 {
                connection
                    .pragma_query_value(None, name, |row| row.get(0))
                    .expect("a pragma")
            };
            assert_eq!(
                (of("synchronous"), of("cache_size"), of("foreign_keys")),
                (0, 77, 1)
            );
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
