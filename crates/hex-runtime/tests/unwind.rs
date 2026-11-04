//! Entering Hex code and panics during unwinding (D22, T67a). Unwinding
//! itself needs compiled Hex code; the e2e tests of `hex-cli` cover it.

use std::process::Command;
use std::sync::{Arc, Mutex};

use hex_runtime::panic::record;
use hex_runtime::sched::run;
use hex_runtime::unwind::{current_header, enter, take_failure};

extern "C" fn twice(x: usize, plus: usize) -> u64 {
    // Uses callee-saved registers, which `hex_enter` must give back.
    let mut total = 0u64;
    for i in 0..x as u64 {
        total = total.wrapping_add(i * 2 + 1);
    }
    total - (x as u64 * x as u64) + 2 * x as u64 + plus as u64
}

#[test]
fn enter_calls_and_returns() {
    let got = Arc::new(Mutex::new(None));
    let g = got.clone();
    run(2, move || {
        let header = current_header().expect("on a task");
        let values: Vec<u64> = (0..8).collect();
        // SAFETY: `twice` takes an integer and runs on this task.
        let result = unsafe { enter(twice, 20, 2) };
        // SAFETY: the running task's header.
        let entry = unsafe { (*header).entry };
        let sum: u64 = values.iter().sum();
        *g.lock().unwrap() = Some((result, entry, sum, take_failure()));
    })
    .unwrap();
    assert_eq!(*got.lock().unwrap(), Some((Some(42), 0, 28, None)));
}

/// Runs this test binary again with `HEX_UNWIND_CHILD` set to `case`.
fn child(case: &str) -> (i32, String) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_cases", "--nocapture"])
        .env("HEX_UNWIND_CHILD", case)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.code().unwrap_or(-1), stderr)
}

/// The child side of the tests below; does nothing in a normal run.
#[test]
fn child_cases() {
    let Ok(case) = std::env::var("HEX_UNWIND_CHILD") else {
        return;
    };
    run(1, move || {
        let header = current_header().expect("on a task");
        match case.as_str() {
            "twice" => {
                // As if inside `hex_enter`, which Rust code cannot unwind.
                // SAFETY: the running task's header.
                unsafe { (*header).entry = 1 };
                record("first", Some(("main.hex", 1, 2)));
                record("second", Some(("main.hex", 3, 4)));
            }
            _ => record("outside", None),
        }
    })
    .unwrap();
    std::process::exit(0);
}

#[test]
fn a_panic_while_unwinding_ends_the_program() {
    let (status, stderr) = child("twice");
    assert_eq!(status, 101);
    assert!(
        stderr.contains(
            "panic: first\n  at main.hex:1:2\npanic while unwinding: second\n  at main.hex:3:4\n"
        ),
        "{stderr}"
    );
}

#[test]
fn a_panic_outside_hex_code_ends_the_program() {
    let (status, stderr) = child("outside");
    assert_eq!(status, 101);
    assert!(stderr.contains("panic: outside\n"), "{stderr}");
}
