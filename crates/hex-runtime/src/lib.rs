//! Runtime linked into every Hex binary.
//! M1: objects with reference counts, strings and arrays, buffered Console
//! output, files as text, panic (exit status 101, D7), and `hex_start`,
//! which the C `main` the compiler writes calls with the program's
//! `hex_main` (D8).
//! M2: green-thread scheduler, reference counts across threads, io and
//! timers, unwinding a panicking task (D22), Task, Shared, Channel.
//!
//! Every function the compiled code calls is `extern "C"` and starts with
//! `hex_`, except `hex_unwind`, which takes the `tail` convention, and
//! `hex_raise`, which is `extern "C-unwind"` (see [`unwind`]). Tasks run on several threads (T64); objects one task hands
//! to another are shared first, which makes their counts atomic (T65).
//!
//! `unsafe` is allowed only in the modules marked below, each with why it
//! needs it (D422). Any other module works with the types of [`value`], and
//! writes a function that compiled code calls as a safe one with `#[abi]`.
//! `tests/unsafe_code.rs` keeps the list; a module goes on it only when it
//! has to.

#![deny(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::undocumented_unsafe_blocks))]

#[allow(unsafe_code, reason = "the allocator of Hex objects")]
pub mod alloc;
#[cfg(all(unix, any(test, not(feature = "loom"))))]
mod apart;
#[allow(
    unsafe_code,
    reason = "the arenas of tasks: raw memory and the objects in it"
)]
pub mod arena;
#[allow(
    unsafe_code,
    reason = "the layout of `array`, whose buffer arrays share"
)]
pub mod array;
#[cfg(feature = "asan")]
#[allow(
    unsafe_code,
    reason = "tells AddressSanitizer of stacks and freed memory, and makes errors for it to find"
)]
pub mod asan;
pub mod bench;
#[allow(
    unsafe_code,
    reason = "runs a closure on another thread while the task that lent it waits"
)]
pub mod blocking;
#[allow(
    unsafe_code,
    reason = "the layout of `bytes`, whose buffer slices share"
)]
pub mod bytes;
#[allow(unsafe_code, reason = "holds Hex objects between tasks")]
pub mod channel;
pub mod clock;
pub mod codec;
#[allow(
    unsafe_code,
    reason = "says that brotli's state, which only its owner uses, can change threads"
)]
pub mod compress;
pub mod conns;
#[allow(
    unsafe_code,
    reason = "reads the counters that compiled code keeps at an address it gives"
)]
pub mod cover;
pub mod crypto;
pub mod date;
pub mod dir;
#[allow(
    unsafe_code,
    reason = "what the C `main` calls: its arguments, and the program's functions"
)]
pub mod entry;
pub mod env;
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "changes the array of variables that the C library reads"
)]
pub mod environ;
pub mod file;
pub mod flag;
pub mod fs;
pub mod fuzz;
pub mod gate;
pub mod hash;
#[allow(
    unsafe_code,
    reason = "the functions with which SQLite opens and closes its files"
)]
mod held;
pub mod http;
pub mod io;
pub mod json;
mod json_read;
pub mod log;
#[cfg(unix)]
#[allow(unsafe_code, reason = "the functions with which SQLite maps files")]
mod mapped;
pub mod markdown;
pub mod net;
#[allow(unsafe_code, reason = "the layout of a `Json.t`")]
mod node;
pub mod note;
pub mod num;
#[allow(
    unsafe_code,
    reason = "the header of every object, and its reference count"
)]
pub mod object;
#[allow(
    unsafe_code,
    reason = "a table that threads read without a lock while it grows"
)]
pub mod once;
#[allow(unsafe_code, reason = "called by compiled code that never returns")]
pub mod panic;
#[allow(unsafe_code, reason = "the memory of small Hex objects")]
pub mod pool;
pub mod process;
#[cfg_attr(windows, path = "windows/prof.rs")]
#[allow(unsafe_code, reason = "walks the stack in a signal handler")]
pub mod prof;
mod queue;
pub mod reactor;
pub mod regex;
mod rest;
#[allow(unsafe_code, reason = "switches between the stacks of tasks")]
pub mod sched;
#[allow(
    unsafe_code,
    reason = "holds the objects a scope hands from task to task"
)]
pub mod scope;
#[allow(unsafe_code, reason = "the cells of `Shared`, read without a lock")]
pub mod shared;
pub mod show;
#[allow(unsafe_code, reason = "signal handlers")]
pub mod signal;
#[allow(
    unsafe_code,
    reason = "lends a connection to the task that holds its place"
)]
pub mod sqlite;
#[cfg(unix)]
#[allow(unsafe_code, reason = "replaces SQLite's functions for its files")]
mod sqlite_files;
#[cfg(unix)]
#[allow(unsafe_code, reason = "replaces SQLite's functions for locks")]
mod sqlite_lock;
#[allow(unsafe_code, reason = "functions of SQLite for native crates")]
pub mod sqlite_shared;
#[allow(unsafe_code, reason = "a flag that compiled code reads by its name")]
pub mod stats;
#[allow(
    unsafe_code,
    reason = "the layout of `string`, short ones in the value itself"
)]
pub mod string;
mod sync;
#[allow(unsafe_code, reason = "calls to the operating system")]
mod system;
#[allow(unsafe_code, reason = "the stacks of tasks, and switching to them")]
pub mod task;
pub mod test;
pub mod tls;
pub mod toml;
#[allow(unsafe_code, reason = "unwinds compiled code")]
pub mod unwind;
#[allow(
    unsafe_code,
    reason = "Hex values as safe types, which the other files use"
)]
pub mod value;
#[cfg(windows)]
#[allow(unsafe_code, reason = "calls to Windows")]
pub(crate) mod windows;
