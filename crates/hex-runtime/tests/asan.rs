//! That AddressSanitizer sees errors on the stack of a task, in what the
//! runtime allocates and in what it uses again (D421): each is made on
//! purpose, in a child process. Only in the build of `scripts/asan.sh`.
#![cfg(feature = "asan")]

use std::process::Command;

/// Run by the test below: the probe `HEX_ASAN_PROBE` names, on a task.
#[test]
#[ignore]
fn probe_child() {
    // SAFETY: null is no array of arguments.
    let probe = || unsafe { hex_runtime::asan::probe(std::ptr::null_mut()) };
    hex_runtime::sched::run(1, probe).unwrap();
}

#[test]
fn errors_made_on_purpose_are_reported() {
    for (probe, error) in [
        ("use-after-free", "heap-use-after-free"),
        ("double-free", "attempting double-free"),
        ("past-the-end", "heap-buffer-overflow"),
        ("after-release-in-arena", "heap-use-after-free"),
        ("after-arena", "heap-use-after-free"),
        ("finished-task-stack", "use-after-poison"),
    ] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "probe_child", "--ignored", "--nocapture"])
            .env("HEX_ASAN_PROBE", probe)
            // The last value counts: to standard error, not to the file
            // that holds the reports of errors nobody made on purpose.
            .env("ASAN_OPTIONS", options("log_path=stderr"))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(&format!("AddressSanitizer: {error}")),
            "{probe} was not seen:\n{stderr}"
        );
        assert!(!output.status.success());
    }
}

/// The options this process has, and `more`.
fn options(more: &str) -> String {
    let given = std::env::var("ASAN_OPTIONS").unwrap_or_default();
    format!("{given}:{more}")
}
