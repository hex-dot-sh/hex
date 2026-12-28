//! Work on every function of a program, on as many threads as the machine
//! has (D402). What a function becomes may depend on the rest of the
//! program only through what `run` captures, so the result is the same on
//! any number of threads.

use std::sync::{Mutex, PoisonError};

use crate::ir::{FuncId, Function};

/// The stack of a thread that walks the IR: as much as `hex` itself runs
/// on, since the passes recurse as deep as the code they work on (D240).
/// Only what is used is ever real memory.
pub(crate) const DEEP_STACK: usize = 1 << 30;

/// How many functions a thread takes at a time. A program with no more
/// than this starts no thread.
const CHUNK: usize = 256;

/// How many threads a build works on (T451, D383, D402): as many as the
/// machine runs at once, or `HEX_BUILD_THREADS` when it is a number above
/// 0. Not documented for users; the tests compare builds on one thread
/// and on many, and a Linux machine with little memory can use fewer.
pub fn count() -> usize {
    std::env::var("HEX_BUILD_THREADS")
        .ok()
        .and_then(|n| n.trim().parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
}

/// Calls `run` with each function, in no order.
pub(crate) fn each(functions: &mut [Function], run: impl Fn(FuncId, &mut Function) + Sync) {
    each_on(count(), functions, |i, function| {
        run(FuncId(i as u32), function);
    });
}

/// Calls `run` with each of `items` and its number, in no order, on up to
/// `threads` threads.
pub(crate) fn each_on<T: Send>(
    threads: usize,
    items: &mut [T],
    run: impl Fn(usize, &mut T) + Sync,
) {
    let threads = threads.min(items.len().div_ceil(CHUNK));
    let chunks = Mutex::new(items.chunks_mut(CHUNK).enumerate());
    let work = || loop {
        // In a statement of its own, so the lock is not held while `run`
        // works.
        let next = chunks.lock().unwrap_or_else(PoisonError::into_inner).next();
        let Some((chunk, items)) = next else {
            break;
        };
        for (i, item) in items.iter_mut().enumerate() {
            run(chunk * CHUNK + i, item);
        }
    };
    std::thread::scope(|scope| {
        // This thread works too, so one that cannot start (a limit on
        // address space) only makes the build slower.
        for _ in 1..threads {
            let started = std::thread::Builder::new()
                .name("hex-functions".to_string())
                .stack_size(DEEP_STACK)
                .spawn_scoped(scope, work);
            if started.is_err() {
                break;
            }
        }
        work();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_is_worked_on_once_with_its_own_number() {
        for count in [0, 1, CHUNK, CHUNK + 1, 5 * CHUNK + 7] {
            for threads in [1, 2, 8] {
                let mut items: Vec<Vec<usize>> = vec![Vec::new(); count];
                each_on(threads, &mut items, |i, item| item.push(i));
                for (i, item) in items.iter().enumerate() {
                    assert_eq!(item, &[i]);
                }
            }
        }
    }
}
