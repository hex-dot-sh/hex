//! Runtime linked into every Hex binary.
//! M1: objects with reference counts, strings and arrays, buffered Console
//! output, files as text, panic (exit status 101, D7), and `hex_start`,
//! which the C `main` the compiler writes calls with the program's
//! `hex_main` (D8).
//! M2: green-thread scheduler, Task, Shared, Channel.
//!
//! Every function the compiled code calls is `extern "C"` and starts with
//! `hex_`. Tasks run on several threads (T64), but reference counts are not
//! atomic yet (T65), so tasks must not share objects until then.

pub mod array;
pub mod blocking;
pub mod entry;
pub mod fs;
pub mod hash;
pub mod io;
pub mod num;
pub mod object;
pub mod panic;
pub mod reactor;
pub mod sched;
pub mod show;
pub mod string;
pub mod task;
