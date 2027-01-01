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
//! In the browser (`wasm32-unknown-unknown`, D390) a program is one thread
//! without tasks, files or sockets. The modules that need none of them are
//! the same there, those in `wasm/` take the place of the ones they are
//! named after, and the others do not exist.

pub mod array;
pub mod bytes;
pub mod calendar;
pub mod codec;
pub mod hash;
pub mod json;
pub mod logline;
pub mod num;
pub mod object;
pub mod once;
pub mod panic;
pub mod random;
pub mod show;
pub mod stats;
pub mod string;

#[cfg_attr(target_family = "wasm", path = "wasm/alloc.rs")]
pub mod alloc;
#[cfg_attr(target_family = "wasm", path = "wasm/arena.rs")]
pub mod arena;
#[cfg_attr(target_family = "wasm", path = "wasm/blocking.rs")]
pub mod blocking;
#[cfg_attr(target_family = "wasm", path = "wasm/callback.rs")]
pub mod callback;
#[cfg_attr(target_family = "wasm", path = "wasm/clock.rs")]
pub mod clock;
#[cfg_attr(target_family = "wasm", path = "wasm/crypto.rs")]
pub mod crypto;
#[cfg_attr(target_family = "wasm", path = "wasm/date.rs")]
pub mod date;
#[cfg_attr(target_family = "wasm", path = "wasm/decimal.rs")]
pub mod decimal;
#[cfg_attr(target_family = "wasm", path = "wasm/entry.rs")]
pub mod entry;
#[cfg_attr(target_family = "wasm", path = "wasm/io.rs")]
pub mod io;
#[cfg_attr(target_family = "wasm", path = "wasm/json_parse.rs")]
pub mod json_parse;
#[cfg_attr(target_family = "wasm", path = "wasm/log.rs")]
pub mod log;
#[cfg_attr(target_family = "wasm", path = "wasm/prof.rs")]
#[cfg_attr(windows, path = "windows/prof.rs")]
pub mod prof;
#[cfg_attr(target_family = "wasm", path = "wasm/shared.rs")]
pub mod shared;
#[cfg_attr(target_family = "wasm", path = "wasm/unwind.rs")]
pub mod unwind;

#[cfg(target_family = "wasm")]
#[path = "wasm/host.rs"]
pub mod host;

#[cfg(not(target_family = "wasm"))]
pub mod bench;
#[cfg(not(target_family = "wasm"))]
pub mod channel;
#[cfg(not(target_family = "wasm"))]
pub mod compress;
#[cfg(not(target_family = "wasm"))]
pub mod conns;
#[cfg(not(target_family = "wasm"))]
pub mod cover;
#[cfg(not(target_family = "wasm"))]
pub mod dir;
#[cfg(not(target_family = "wasm"))]
pub mod env;
#[cfg(not(target_family = "wasm"))]
pub mod file;
#[cfg(not(target_family = "wasm"))]
pub mod flag;
#[cfg(not(target_family = "wasm"))]
pub mod fs;
#[cfg(not(target_family = "wasm"))]
pub mod fuzz;
#[cfg(not(target_family = "wasm"))]
pub mod http;
#[cfg(not(target_family = "wasm"))]
pub mod main_thread;
#[cfg(not(target_family = "wasm"))]
pub mod markdown;
#[cfg(not(target_family = "wasm"))]
pub mod net;
#[cfg(not(target_family = "wasm"))]
pub mod process;
#[cfg(not(target_family = "wasm"))]
pub mod reactor;
#[cfg(not(target_family = "wasm"))]
pub mod regex;
#[cfg(not(target_family = "wasm"))]
pub mod sched;
#[cfg(not(target_family = "wasm"))]
pub mod scope;
#[cfg(not(target_family = "wasm"))]
pub mod signal;
#[cfg(not(target_family = "wasm"))]
pub mod sqlite;
#[cfg(unix)]
mod sqlite_lock;
#[cfg(not(target_family = "wasm"))]
pub mod task;
#[cfg(not(target_family = "wasm"))]
pub mod test;
#[cfg(not(target_family = "wasm"))]
pub mod tls;
#[cfg(not(target_family = "wasm"))]
pub mod toml;

#[cfg(windows)]
pub(crate) mod windows;
