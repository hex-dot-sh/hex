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

pub mod alloc;
pub mod arena;
pub mod array;
#[cfg(feature = "asan")]
pub mod asan;
pub mod bench;
pub mod blocking;
pub mod bytes;
pub mod channel;
pub mod clock;
pub mod codec;
pub mod compress;
pub mod conns;
pub mod cover;
pub mod crypto;
pub mod date;
pub mod dir;
pub mod entry;
pub mod env;
pub mod file;
pub mod flag;
pub mod fs;
pub mod fuzz;
pub mod hash;
pub mod http;
pub mod io;
pub mod json;
pub mod log;
pub mod markdown;
pub mod net;
pub mod num;
pub mod object;
pub mod once;
pub mod panic;
pub mod process;
#[cfg_attr(windows, path = "windows/prof.rs")]
pub mod prof;
pub mod reactor;
pub mod regex;
pub mod sched;
pub mod scope;
pub mod shared;
pub mod show;
pub mod signal;
pub mod sqlite;
#[cfg(unix)]
mod sqlite_lock;
pub mod stats;
pub mod string;
pub mod task;
pub mod test;
pub mod tls;
pub mod toml;
pub mod unwind;
#[cfg(windows)]
pub(crate) mod windows;
