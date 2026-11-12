//! The runner of `hex test` (stdlib §7, D42, D48, D49, T76).
//!
//! The compiler writes a `hex_main` that registers each test function
//! with [`hex_test_add`], then calls [`hex_test_main`]. Every test runs on
//! a task of its own, all at once, in a scope that carries its [`Case`],
//! so `Test.equal` and the others find the test they belong to, also from
//! tasks the test starts. `Test.run` runs a subtest on the same task, in a
//! scope of its own inside the test's.
//!
//! A test fails on a failed check, an `Error` it returns, or a panic. An
//! example is the same, and also fails when what it printed differs from
//! its `// Output:` comment (T112). A failed `Test.equal` or a
//! `Test.fatal` stops the test: the stdlib unwinds, as
//! for a cancellation, to the boundary the test runs in. Like `go test`,
//! only failures are printed, then one line for the package (D48.8); `-v`
//! prints every test. The order is the order the tests were declared in,
//! whichever finishes first.
//!
//! The arguments, which `hex test` gives: `-package name`, `-v`, and
//! `-run pattern`, where each `/`-separated part of the pattern must be in
//! the name of the test, and of its subtest, at that depth.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::object::{hex_dec, hex_share, Header};
use crate::scope::Cancel;
use crate::string::bytes;
use crate::task::Waker;
use crate::unwind::{enter, take_failure, Entry};

/// A test or a subtest, and how it went.
pub struct Case {
    /// The full name: `testSplit`, or `testSplit/one`.
    name: String,
    /// What it printed about its failures, each line indented once.
    lines: Mutex<Vec<String>>,
    failed: AtomicBool,
    subtests: Mutex<Vec<Arc<Case>>>,
    /// `Some` while an example is running: `Console.log` appends here
    /// instead of standard output (T112).
    capture: Mutex<Option<Vec<u8>>>,
}

impl Case {
    fn new(name: String) -> Arc<Case> {
        Arc::new(Case {
            name,
            lines: Mutex::new(Vec::new()),
            failed: AtomicBool::new(false),
            subtests: Mutex::new(Vec::new()),
            capture: Mutex::new(None),
        })
    }

    /// Records a failure, written as `lines`.
    fn fail(&self, lines: impl IntoIterator<Item = String>) {
        self.failed.store(true, Ordering::Release);
        let mut own = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        own.extend(lines.into_iter().map(|line| format!("    {line}")));
    }

    fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    fn subtests(&self) -> Vec<Arc<Case>> {
        self.subtests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

struct Registered {
    name: String,
    closure: *mut Header,
    call: Entry,
    /// Expected output and the place of `// Output:`, for an example.
    example: Option<(String, String)>,
}

// SAFETY: each closure is shared (D41) as it is registered.
unsafe impl Send for Registered {}

static TESTS: Mutex<Vec<Registered>> = Mutex::new(Vec::new());

/// # Safety
///
/// `s` must be a live string.
unsafe fn text(s: *const Header) -> String {
    String::from_utf8_lossy(unsafe { bytes(s) }).into_owned()
}

/// Registers the test `name`, which `call` runs `closure`, a `() => unit`
/// the stdlib made, for. Takes over both.
///
/// # Safety
///
/// `name` must be a live string, `closure` a live closure that `call`
/// runs with no arguments.
#[no_mangle]
pub unsafe extern "C" fn hex_test_add(name: *const Header, closure: *mut Header, call: u64) {
    unsafe { hex_share(closure) };
    // SAFETY: the compiler gives the address of a function of `Entry`'s
    // convention.
    let call: Entry = unsafe { std::mem::transmute::<u64, Entry>(call) };
    // Taken over, as every argument is.
    let name = unsafe {
        let text = text(name);
        hex_dec(name.cast_mut());
        text
    };
    TESTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Registered {
            name,
            closure,
            call,
            example: None,
        });
}

/// Registers the example `name`. After it runs, what it printed with
/// `Console.log` is compared with `output`; `at` is the `// Output:` line
/// (T112). Takes over the strings and the closure.
///
/// # Safety
///
/// `name`, `output` and `at` must be live strings, `closure` a live
/// closure that `call` runs with no arguments.
#[no_mangle]
pub unsafe extern "C" fn hex_test_add_example(
    name: *const Header,
    closure: *mut Header,
    call: u64,
    output: *const Header,
    at: *const Header,
) {
    unsafe { hex_share(closure) };
    let call: Entry = unsafe { std::mem::transmute::<u64, Entry>(call) };
    let owned = |object: *const Header| unsafe {
        let text = text(object);
        hex_dec(object.cast_mut());
        text
    };
    let (name, output, at) = (owned(name), owned(output), owned(at));
    TESTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Registered {
            name,
            closure,
            call,
            example: Some((output, at)),
        });
}

/// Appends `bytes` and a newline to the running example's output.
/// `false` when this task is not capturing.
pub fn capture_stdout(bytes: &[u8]) -> bool {
    let Some(case) = current() else {
        return false;
    };
    let mut capture = case.capture.lock().unwrap_or_else(|e| e.into_inner());
    let Some(buf) = capture.as_mut() else {
        return false;
    };
    buf.extend_from_slice(bytes);
    buf.push(b'\n');
    true
}

/// The options `hex test` gives the test program.
#[derive(Default)]
struct Options {
    package: String,
    verbose: bool,
    run: Option<String>,
}

fn options() -> Options {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-v" => options.verbose = true,
            "-run" => options.run = args.next(),
            "-package" => options.package = args.next().unwrap_or_default(),
            _ => {}
        }
    }
    options
}

/// Whether the case `name` (`test/sub`) is one `-run` asks for. A part of
/// the pattern past the depth of the name does not rule it out yet: its
/// subtests are filtered as they start.
fn wanted(pattern: Option<&str>, name: &str) -> bool {
    let Some(pattern) = pattern else {
        return true;
    };
    pattern
        .split('/')
        .zip(name.split('/'))
        .all(|(want, part)| part.contains(want))
}

/// Runs every registered test and prints the report; gives the exit
/// status, 0 when every test passed.
#[no_mangle]
pub extern "C" fn hex_test_main() -> i32 {
    let options = Arc::new(options());
    let registered: Vec<Registered> =
        std::mem::take(&mut *TESTS.lock().unwrap_or_else(|e| e.into_inner()));
    let started = Instant::now();
    let mut cases = Vec::new();
    let left = Arc::new(AtomicUsize::new(0));
    let waiter: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(Waker::current()));
    for test in registered {
        if !wanted(options.run.as_deref(), &test.name) {
            // SAFETY: the registered reference, never run.
            unsafe { hex_dec(test.closure) };
            continue;
        }
        let case = Case::new(test.name.clone());
        let case_name = test.name.clone();
        cases.push(case.clone());
        left.fetch_add(1, Ordering::AcqRel);
        let (left, waiter) = (left.clone(), waiter.clone());
        let spawned = crate::sched::spawn(move || {
            let test = test;
            let scope = Cancel::with_context(case.clone());
            scope.run(|| run_case(&case, &test));
            // The last one wakes the runner, with the lock held so it is
            // still waiting.
            let waiter = waiter.lock().unwrap_or_else(|e| e.into_inner());
            if left.fetch_sub(1, Ordering::AcqRel) == 1 {
                if let Some(waker) = *waiter {
                    waker.wake();
                }
            }
        });
        if spawned.is_err() {
            eprintln!("hex test: cannot start a task for {}", case_name);
            return 1;
        }
    }
    crate::scope::park_until(|| left.load(Ordering::Acquire) == 0);
    drop(waiter.lock().unwrap_or_else(|e| e.into_inner()));
    report(&cases, &options, started.elapsed().as_secs_f64())
}

/// Runs the closure of `case` on this task, in its scope.
fn run_case(case: &Case, test: &Registered) {
    if test.example.is_some() {
        *case.capture.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vec::new());
    }
    // SAFETY: the call takes over the closure's reference.
    let finished = unsafe { enter(test.call, test.closure as usize, 0) };
    if finished.is_some() {
        if let Some((want, at)) = &test.example {
            let got = {
                let bytes = case
                    .capture
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take()
                    .unwrap_or_default();
                String::from_utf8_lossy(&bytes).into_owned()
            };
            if normalize(&got) != normalize(want) {
                case.fail(diff_report(at, "output", &got, want));
            }
        }
        return;
    }
    match take_failure() {
        Some(failure) => case.fail(failure.text.lines().map(str::to_string)),
        // A failed check stops the test without a panic; anything else
        // that unwinds without one is a cancellation.
        None if case.failed() => {}
        None => case.fail(["the test was cancelled".to_string()]),
    }
}

fn report(cases: &[Arc<Case>], options: &Options, seconds: f64) -> i32 {
    let mut out = String::new();
    let mut failed = 0;
    let mut subtests = 0;
    for case in cases {
        if case.failed() || case.subtests().iter().any(|s| failed_deep(s)) {
            failed += 1;
        }
        subtests += count(case);
        write_case(&mut out, case, options.verbose);
    }
    let tests = cases.len();
    let plural = |n: usize, word: &str| {
        if n == 1 {
            format!("{n} {word}")
        } else {
            format!("{n} {word}s")
        }
    };
    let detail = if subtests > 0 {
        format!(" ({})", plural(subtests, "subtest"))
    } else {
        String::new()
    };
    let name = &options.package;
    if failed > 0 {
        let of = if tests == 1 { "test" } else { "tests" };
        out.push_str(&format!(
            "FAIL  {name}  {failed} of {tests} {of} failed{detail}  {seconds:.2}s\n"
        ));
    } else {
        out.push_str(&format!(
            "ok    {name}  {}{detail}  {seconds:.2}s\n",
            plural(tests, "test")
        ));
    }
    crate::io::write_stdout(out.as_bytes());
    i32::from(failed > 0)
}

fn failed_deep(case: &Case) -> bool {
    case.failed() || case.subtests().iter().any(|s| failed_deep(s))
}

fn count(case: &Case) -> usize {
    case.subtests().iter().map(|s| 1 + count(s)).sum()
}

/// The report of `case` and its subtests: each failure under its name, and
/// with `verbose` each pass too.
fn write_case(out: &mut String, case: &Case, verbose: bool) {
    let own = case.lines.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !own.is_empty() {
        out.push_str(&format!("--- FAIL: {}\n", case.name));
        for line in own {
            out.push_str(&line);
            out.push('\n');
        }
    } else if verbose && !failed_deep(case) {
        out.push_str(&format!("--- PASS: {}\n", case.name));
    }
    for sub in case.subtests() {
        write_case(out, &sub, verbose);
    }
}

/// The case the running code belongs to.
fn current() -> Option<Arc<Case>> {
    crate::scope::context::<Case>()
}

/// A failed `Test.equal` at `at`: records it and gives `true`, after which
/// the stdlib stops the test; `false` outside a test (D48.8).
///
/// # Safety
///
/// The arguments must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_test_unequal(
    got: *const Header,
    want: *const Header,
    at: *const Header,
) -> bool {
    let Some(case) = current() else {
        return false;
    };
    let (got, want, at) = unsafe { (text(got), text(want), text(at)) };
    case.fail(diff_report(&at, "Test.equal", &got, &want));
    true
}

/// `got` and `want` as `Test.equal` prints them. A trailing newline does
/// not count: `Console.log` always writes one (T112). Nor do spaces at
/// the end of a line, which editors remove from the comment.
fn normalize(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    let text = lines.join("\n");
    let trimmed = text.trim_end_matches('\n');
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}\n")
    }
}

fn diff_report(at: &str, what: &str, got: &str, want: &str) -> Vec<String> {
    let mut lines = vec![format!("{at}: {what}")];
    let (got_lines, want_lines): (Vec<&str>, Vec<&str>) =
        (got.lines().collect(), want.lines().collect());
    let indent = |label: &str, value: &[&str]| -> Vec<String> {
        let mut out = Vec::new();
        for (i, line) in value.iter().enumerate() {
            if i == 0 {
                out.push(format!("  {label} {line}"));
            } else {
                out.push(format!("        {line}"));
            }
        }
        if value.is_empty() {
            out.push(format!("  {label} "));
        }
        out
    };
    lines.extend(indent("got: ", &got_lines));
    lines.extend(indent("want:", &want_lines));
    // A long line gets a `^` under the first character that differs.
    if got_lines.len() <= 1
        && want_lines.len() <= 1
        && got.chars().count().max(want.chars().count()) > LONG
    {
        let column = got
            .chars()
            .zip(want.chars())
            .take_while(|(a, b)| a == b)
            .count();
        lines.push(format!("        {}^", " ".repeat(column)));
    }
    lines
}

/// The length past which `Test.equal` marks where a line differs.
const LONG: usize = 30;

/// `Test.error(msg)` at `at`: records a failure, and the test goes on.
///
/// # Safety
///
/// The arguments must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_test_error(message: *const Header, at: *const Header) -> bool {
    let Some(case) = current() else {
        return false;
    };
    let (message, at) = unsafe { (text(message), text(at)) };
    case.fail(message_lines(&at, &message));
    true
}

fn message_lines(at: &str, message: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for (i, line) in message.lines().enumerate() {
        if i == 0 {
            lines.push(format!("{at}: {line}"));
        } else {
            lines.push(format!("  {line}"));
        }
    }
    if lines.is_empty() {
        lines.push(format!("{at}:"));
    }
    lines
}

/// An `Error` a test returned, shown as `text`.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_test_returned(error: *const Header) {
    let Some(case) = current() else {
        return;
    };
    let error = unsafe { text(error) };
    // Its own lines are indented already, as `caused by:` is (D7).
    let mut lines = Vec::new();
    for (i, line) in error.lines().enumerate() {
        if i == 0 {
            lines.push(format!("error: {line}"));
        } else {
            lines.push(line.to_string());
        }
    }
    case.fail(lines);
}

/// `Test.run(name, f)`: runs the subtest `name` on this task, through
/// `call`. Takes over the name and the closure; gives `false` outside a
/// test.
///
/// # Safety
///
/// `name` must be a live string, `closure` a live closure that `call`
/// runs with no arguments.
#[no_mangle]
pub unsafe extern "C" fn hex_test_run(
    name: *const Header,
    closure: *mut Header,
    call: u64,
) -> bool {
    // Taken over, as every argument is.
    let name = unsafe {
        let text = text(name);
        hex_dec(name.cast_mut());
        text
    };
    let Some(parent) = current() else {
        unsafe { hex_dec(closure) };
        return false;
    };
    // SAFETY: as in `hex_test_add`.
    let call: Entry = unsafe { std::mem::transmute::<u64, Entry>(call) };
    let full = format!("{}/{name}", parent.name);
    let options = options();
    if !wanted(options.run.as_deref(), &full) {
        unsafe { hex_dec(closure) };
        return true;
    }
    let child = Case::new(full);
    parent
        .subtests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(child.clone());
    let registered = Registered {
        name: String::new(),
        closure,
        call,
        example: None,
    };
    let scope = Cancel::with_context(child.clone());
    scope.run(|| run_case(&child, &registered));
    true
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn run_patterns() {
        assert!(wanted(None, "testA"));
        assert!(wanted(Some("Split"), "testSplit"));
        assert!(!wanted(Some("Split"), "testJoin"));
        assert!(wanted(Some("Split/one"), "testSplit"));
        assert!(wanted(Some("Split/one"), "testSplit/case one"));
        assert!(!wanted(Some("Split/one"), "testSplit/two"));
        assert!(wanted(Some("Split"), "testSplit/two"));
    }
}
