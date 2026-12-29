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
//! the name of the test, and of its subtest, at that depth. With `-bench
//! pattern` (`.` for all), the benchmarks whose name has it run after the
//! tests, one at a time, each `-benchtime` long (see [`crate::bench`]).
//!
//! `Test.golden(name, output)` (T163, D166) compares `output` with the file
//! `testdata/<name>.golden` beside the test's file, byte for byte, and
//! fails the test, which goes on, when it differs or is missing. With
//! `-update` it writes the file instead and the test passes. `Test.serial()`
//! holds a lock until the test ends, so tests that call it run one at a
//! time while the others go on (see [`hex_test_serial`]).
//!
//! A fuzz target (T138) is a test too: each input kept in
//! `testdata/fuzz/<name>/` beside its file runs as a subtest named after
//! the file. With `-fuzz pattern`, the one target whose name has it then
//! runs on generated inputs until one fails, or for `-fuzztime`; the
//! failing input is shrunk and kept there (see [`crate::fuzz`]).
//!
//! With `-verify page` or `-verify json`, which `hex verify` gives (stdlib
//! §7, D267 (o)), the program is one whose only tests are model checks:
//! what each prints is kept, not written, and each hands the runner its
//! document ([`hex_test_document`]), its page or its JSON, which the
//! runner writes to standard output in the order the checks were declared.
//! A check that fails or panics has no document: it is reported on
//! standard error, with a line for the package at the end.

use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::bench::{parse_benchtime, BenchTime};
use crate::fuzz::{self as inputs, Rng, Schema, Source};
use crate::object::{hex_dec, hex_inc, hex_share, Header};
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
    /// `Some` while the case runs: `Console.log` appends here instead of
    /// standard output (T112), and the runner prints it with the case's
    /// result when it fails or with `-v` (FV33, D340 (b)). An example
    /// compares it with its `// Output:` instead.
    capture: Mutex<Option<Vec<u8>>>,
    /// The lines printed with `Test.logAlways`, also in `capture`: shown
    /// when the case passes too (D267 (p)).
    kept: Mutex<Vec<u8>>,
    /// Whether the test holds the serial lock (`Test.serial`, D166). A
    /// subtest shares the flag of the test it is in, which releases it.
    serial: Arc<AtomicBool>,
    /// Under `hex verify`: the place of the model check, and the document
    /// it handed over, with whether its report has a problem.
    place: Mutex<Option<String>>,
    document: Mutex<Option<(String, bool)>>,
}

impl Case {
    fn new(name: String) -> Arc<Case> {
        Case::with_serial(name, Arc::new(AtomicBool::new(false)))
    }

    /// A subtest `name` of `parent`.
    fn child(name: String, parent: &Case) -> Arc<Case> {
        Case::with_serial(name, parent.serial.clone())
    }

    fn with_serial(name: String, serial: Arc<AtomicBool>) -> Arc<Case> {
        Arc::new(Case {
            name,
            lines: Mutex::new(Vec::new()),
            failed: AtomicBool::new(false),
            subtests: Mutex::new(Vec::new()),
            capture: Mutex::new(None),
            kept: Mutex::new(Vec::new()),
            serial,
            place: Mutex::new(None),
            document: Mutex::new(None),
        })
    }

    /// Lets go of the serial lock, if the test took it: called when the
    /// test, not a subtest, ends.
    fn release_serial(&self) {
        if self.serial.swap(false, Ordering::AcqRel) {
            serial_release();
        }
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
static BENCHES: Mutex<Vec<Registered>> = Mutex::new(Vec::new());

/// A fuzz target: what the compiler registered with `Fuzz.register`.
struct FuzzTarget {
    name: String,
    /// The description of its values (see [`crate::fuzz`]).
    schema: String,
    /// The directory of its test file: `testdata/fuzz/` is there.
    dir: String,
    arity: usize,
    /// A `string => unit` that runs the target on an input.
    closure: *mut Header,
    call: Entry,
}

// SAFETY: as for `Registered`.
unsafe impl Send for FuzzTarget {}
unsafe impl Sync for FuzzTarget {}

impl FuzzTarget {
    fn corpus_dir(&self) -> std::path::PathBuf {
        std::path::Path::new(&self.dir)
            .join("testdata")
            .join("fuzz")
            .join(&self.name)
    }
}

static FUZZES: Mutex<Vec<Arc<FuzzTarget>>> = Mutex::new(Vec::new());

/// Registers the fuzz target `name` (T138). Takes over the strings and
/// the closure.
///
/// # Safety
///
/// The strings must be live, `closure` a live `string => unit` closure
/// that `call` runs with the input.
#[no_mangle]
pub unsafe extern "C" fn hex_test_add_fuzz(
    name: *const Header,
    schema: *const Header,
    dir: *const Header,
    arity: i64,
    closure: *mut Header,
    call: u64,
) {
    unsafe { hex_share(closure) };
    let call: Entry = unsafe { std::mem::transmute::<u64, Entry>(call) };
    let owned = |object: *const Header| unsafe {
        let text = text(object);
        hex_dec(object.cast_mut());
        text
    };
    let (name, schema, dir) = (owned(name), owned(schema), owned(dir));
    FUZZES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Arc::new(FuzzTarget {
            name,
            schema,
            dir,
            arity: arity.max(1) as usize,
            closure,
            call,
        }));
}

/// Runs `target` on `input`, in `case`'s scope on this task. With
/// `quiet`, what it prints is dropped, as for the many runs of fuzzing.
fn run_input(case: &Arc<Case>, target: &FuzzTarget, input: &str, quiet: bool) {
    let scope = Cancel::with_context(case.clone());
    scope.run(|| {
        // What it prints is kept for its result (FV33), or dropped.
        *case.capture.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vec::new());
        // SAFETY: the call takes over a reference to the closure, which
        // stays registered, and the new string.
        let finished = unsafe {
            let text = crate::string::hex_string_new(input.as_ptr(), input.len() as u64);
            hex_inc(target.closure);
            enter(target.call, target.closure as usize, text as usize)
        };
        if quiet {
            case.capture
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
        }
        if finished.is_some() {
            return;
        }
        match take_failure() {
            Some(failure) => case.fail(failure.text.lines().map(str::to_string)),
            None if case.failed() => {}
            None => case.fail(["the run was cancelled".to_string()]),
        }
    });
    case.release_serial();
}

/// Runs the inputs kept for `target`, each as a subtest of `case`.
fn run_corpus(case: &Arc<Case>, target: &FuzzTarget, pattern: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(target.corpus_dir()) else {
        return;
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    for path in files {
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let child = Case::new(format!("{}/{file}", case.name));
        if !wanted(pattern, &child.name) {
            continue;
        }
        case.subtests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(child.clone());
        let read = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))
            .and_then(|text| inputs::corpus_input(&text, target.arity));
        match read {
            Ok(input) => run_input(&child, target, &input, false),
            Err(problem) => child.fail([format!("{}: {problem}", path.display())]),
        }
    }
}

/// # Safety
///
/// `s` must be a live string.
unsafe fn text(s: *const Header) -> String {
    String::from_utf8_lossy(unsafe { bytes(&s) }).into_owned()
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

/// Registers the benchmark `name`, which `call` runs `closure` for (T137).
/// Takes over both.
///
/// # Safety
///
/// As for [`hex_test_add`].
#[no_mangle]
pub unsafe extern "C" fn hex_test_add_bench(name: *const Header, closure: *mut Header, call: u64) {
    unsafe { hex_share(closure) };
    let call: Entry = unsafe { std::mem::transmute::<u64, Entry>(call) };
    let name = unsafe {
        let text = text(name);
        hex_dec(name.cast_mut());
        text
    };
    BENCHES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Registered {
            name,
            closure,
            call,
            example: None,
        });
}

/// Appends `bytes` and a newline to what the running test printed.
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
    bench: Option<String>,
    benchtime: BenchTime,
    fuzz: Option<String>,
    /// How long fuzzing runs; until stopped without it.
    fuzztime: Option<BenchTime>,
    /// `-update`: `Test.golden` writes its files (D166).
    update: bool,
    /// `-coverprofile`: where a program built with `-cover` writes its
    /// counters (T164).
    coverprofile: Option<String>,
    /// `-verify page`, `-verify json` or `-verify html`: the program runs
    /// for `hex verify`, as [`VERIFY_PAGE`], [`VERIFY_JSON`] or
    /// [`VERIFY_HTML`].
    verify: i64,
}

/// What `-verify` asks for: the page of each model check, one JSON
/// document, or static HTML written by the program itself. Model checks
/// read it with `Test.verifyMode`; 0 is `hex test`. `html` is not a mode
/// they read: the pages are files, and a failure is a test failure.
const VERIFY_PAGE: i64 = 1;
const VERIFY_JSON: i64 = 2;
const VERIFY_HTML: i64 = 3;

static VERIFY: AtomicI64 = AtomicI64::new(0);

fn options() -> Options {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-v" => options.verbose = true,
            "-update" => options.update = true,
            "-run" => options.run = args.next(),
            "-bench" => options.bench = args.next(),
            "-fuzz" => options.fuzz = args.next(),
            "-fuzztime" => {
                options.fuzztime = args.next().as_deref().and_then(parse_benchtime);
            }
            "-benchtime" => {
                if let Some(time) = args.next().as_deref().and_then(parse_benchtime) {
                    options.benchtime = time;
                }
            }
            "-package" => options.package = args.next().unwrap_or_default(),
            "-coverprofile" => options.coverprofile = args.next(),
            "-verify" => {
                options.verify = match args.next().as_deref() {
                    Some("json") => VERIFY_JSON,
                    Some("html") => VERIFY_HTML,
                    _ => VERIFY_PAGE,
                }
            }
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
    UPDATE.store(options.update, Ordering::Release);
    VERIFY.store(options.verify, Ordering::Release);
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
            case.release_serial();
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
    let fuzzes: Vec<Arc<FuzzTarget>> =
        std::mem::take(&mut *FUZZES.lock().unwrap_or_else(|e| e.into_inner()));
    let mut fuzz_cases = Vec::new();
    // `hex verify` runs model checks only.
    let corpus: &[Arc<FuzzTarget>] = if options.verify != 0 { &[] } else { &fuzzes };
    for target in corpus {
        if !wanted(options.run.as_deref(), &target.name) {
            continue;
        }
        let case = Case::new(target.name.clone());
        cases.push(case.clone());
        fuzz_cases.push((target.clone(), case.clone()));
        left.fetch_add(1, Ordering::AcqRel);
        let name = target.name.clone();
        let (left, waiter, target, options) = (
            left.clone(),
            waiter.clone(),
            target.clone(),
            options.clone(),
        );
        let spawned = crate::sched::spawn(move || {
            run_corpus(&case, &target, options.run.as_deref());
            let waiter = waiter.lock().unwrap_or_else(|e| e.into_inner());
            if left.fetch_sub(1, Ordering::AcqRel) == 1 {
                if let Some(waker) = *waiter {
                    waker.wake();
                }
            }
        });
        if spawned.is_err() {
            eprintln!("hex test: cannot start a task for {name}");
            return 1;
        }
    }
    crate::scope::park_until(|| left.load(Ordering::Acquire) == 0);
    drop(waiter.lock().unwrap_or_else(|e| e.into_inner()));
    if options.verify == VERIFY_HTML {
        release_fuzzes(fuzzes);
        // The pages are files. A report with a problem, or a check that
        // failed, is a failure of the one test that wrote them.
        let (text, failed, _) = failures(&cases, false);
        crate::io::write_stderr(text.as_bytes());
        return i32::from(failed > 0);
    }
    if options.verify != 0 {
        release_fuzzes(fuzzes);
        return documents(&options, &cases);
    }
    if let Some(pattern) = options.fuzz.as_deref() {
        if let Err(problem) = run_fuzz(pattern, &options, &fuzzes, &mut fuzz_cases, &mut cases) {
            eprintln!("hex test: {problem}");
            release_fuzzes(fuzzes);
            return 1;
        }
    }
    release_fuzzes(fuzzes);
    let (failures, failed, subtests) = failures(&cases, options.verbose);
    crate::io::write_stdout(failures.as_bytes());
    crate::io::write_stdout(updated_report().as_bytes());
    let (benches, benches_failed) = run_benches(&options);
    let mut line = summary(
        &options.package,
        (cases.len(), failed, subtests),
        (benches, benches_failed),
        started.elapsed().as_secs_f64(),
    );
    // With `-cover` (T164): a line for each function, and the share of
    // statements run at the end of the package line, as in Go.
    let mut unwritten = false;
    if let Some(coverage) = crate::cover::measured() {
        crate::io::write_stdout(coverage.report().as_bytes());
        if let Some(path) = &options.coverprofile {
            if let Err(e) = std::fs::write(path, coverage.profile()) {
                eprintln!("hex test: cannot write the coverage profile `{path}`: {e}");
                unwritten = true;
            }
        }
        line.pop();
        line.push_str(&format!("  {}\n", coverage.summary()));
    }
    crate::io::write_stdout(line.as_bytes());
    i32::from(failed + benches_failed > 0 || unwritten)
}

/// Under `hex verify`: writes the document of each model check to
/// standard output, in order, and reports on standard error each that
/// failed, with what it printed, and a line for the package. Gives the
/// exit status, 1 when a report has a problem or a check failed.
fn documents(options: &Options, cases: &[Arc<Case>]) -> i32 {
    let mut written = Vec::new();
    let mut report = String::new();
    let (mut problems, mut failed) = (0, 0);
    for case in cases {
        let document = case
            .document
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some((text, problem)) = &document {
            written.push(text.clone());
            problems += usize::from(*problem);
        }
        if !failed_deep(case) && document.is_some() {
            continue;
        }
        failed += 1;
        if !failed_deep(case) {
            case.fail(["the model check gave no report".to_string()]);
        }
        let place = case.place.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // What it printed goes under the failure, indented, not above it
        // as under `hex test`.
        let printed = case
            .capture
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_default();
        let mut out = String::new();
        write_case(&mut out, case, false);
        if let Some(place) = place {
            out = out.replacen(
                &format!("--- FAIL: {}\n", case.name),
                &format!("--- FAIL: {} ({place})\n", case.name),
                1,
            );
        }
        report.push_str(&out);
        if !printed.is_empty() {
            report.push_str("    printed:\n");
            for line in String::from_utf8_lossy(&printed).lines() {
                report.push_str(&format!("      {line}\n"));
            }
        }
    }
    let stdout = if options.verify == VERIFY_JSON {
        format!(
            "{{\"version\":1,\"package\":{},\"checks\":[{}]}}\n",
            json_string(&options.package),
            written.join(",")
        )
    } else {
        written.join("\n")
    };
    crate::io::write_stdout(stdout.as_bytes());
    let plural = |n: usize| {
        if n == 1 {
            "model check"
        } else {
            "model checks"
        }
    };
    let total = cases.len();
    let line = if problems + failed == 0 {
        format!(
            "ok    {}  {total} {}, no problems\n",
            options.package,
            plural(total)
        )
    } else {
        let mut parts = Vec::new();
        if problems > 0 {
            parts.push(format!("{problems} with problems"));
        }
        if failed > 0 {
            parts.push(format!("{failed} failed"));
        }
        format!(
            "FAIL  {}  {total} {}: {}\n",
            options.package,
            plural(total),
            parts.join(", ")
        )
    };
    report.push_str(&line);
    crate::io::write_stderr(report.as_bytes());
    i32::from(problems + failed > 0)
}

/// `text` as a JSON string.
fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `Test.verifyMode(at)`: what `hex verify` asks for, 0 under `hex test`.
/// A model check calls it as it starts, and its place is kept for a
/// failure.
///
/// # Safety
///
/// `at` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_test_verify_mode(at: *const Header) -> i64 {
    let mode = VERIFY.load(Ordering::Acquire);
    if mode != 0 {
        if let Some(case) = current() {
            *case.place.lock().unwrap_or_else(|e| e.into_inner()) = Some(unsafe { text(at) });
        }
    }
    mode
}

/// `Test.document(text, problem)`: the document of the running model
/// check under `hex verify`, and whether its report has a problem.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_test_document(document: *const Header, problem: bool) {
    if let Some(case) = current() {
        let text = unsafe { text(document) };
        *case.document.lock().unwrap_or_else(|e| e.into_inner()) = Some((text, problem));
    }
}

/// `Test.logAlways(text)`: `Console.log`, but a test that passes shows it
/// too (D267 (p), FV33): the line with the bounds of `Formal.verify`.
/// Outside a test it is `Console.log`.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_test_log_always(text: *const Header) {
    let bytes = crate::string::bytes(&text);
    if let Some(case) = current() {
        let mut capture = case.capture.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(buf) = capture.as_mut() {
            buf.extend_from_slice(bytes);
            buf.push(b'\n');
            let mut kept = case.kept.lock().unwrap_or_else(|e| e.into_inner());
            kept.extend_from_slice(bytes);
            kept.push(b'\n');
            return;
        }
    }
    crate::io::hex_console_log_string(std::str::from_utf8_unchecked(bytes))
}

/// `Test.subtestFailure(name)`: what the last subtest `name` of the running
/// test failed with, a line each, or an empty string when it passed or
/// there is none. `hex verify --play` runs each model check as a subtest
/// and lists one that failed with this (stdlib §7).
///
/// # Safety
///
/// `name` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_test_subtest_failure(name: *const Header) -> *mut Header {
    let mut out = String::new();
    if let Some(case) = current() {
        let full = format!("{}/{}", case.name, unsafe { text(name) });
        if let Some(child) = case.subtests().into_iter().rev().find(|c| c.name == full) {
            if child.failed() {
                let lines = child.lines.lock().unwrap_or_else(|e| e.into_inner());
                let lines: Vec<&str> = lines.iter().map(|line| line.trim()).collect();
                out = lines.join("\n");
                if out.is_empty() {
                    out = "the model check failed".to_string();
                }
            }
        }
    }
    // SAFETY: valid UTF-8 of that length.
    unsafe { crate::string::hex_string_new(out.as_ptr(), out.len() as u64) }
}

/// Lets go of the registered closures of the fuzz targets.
fn release_fuzzes(fuzzes: Vec<Arc<FuzzTarget>>) {
    for target in fuzzes {
        // SAFETY: the reference `hex_test_add_fuzz` kept, once.
        unsafe { hex_dec(target.closure) };
    }
}

/// Runs `f` on a task of its own and waits for it.
fn on_task(f: impl FnOnce() + Send + 'static) -> Result<(), String> {
    let finished = Arc::new(AtomicBool::new(false));
    let waiter: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(Waker::current()));
    let (done, wake) = (finished.clone(), waiter.clone());
    crate::sched::spawn(move || {
        f();
        let waiter = wake.lock().unwrap_or_else(|e| e.into_inner());
        done.store(true, Ordering::Release);
        if let Some(waker) = *waiter {
            waker.wake();
        }
    })
    .map_err(|_| "cannot start a task".to_string())?;
    crate::scope::park_until(|| finished.load(Ordering::Acquire));
    drop(waiter.lock().unwrap_or_else(|e| e.into_inner()));
    Ok(())
}

/// `-fuzz pattern`: runs the one target whose name has the pattern on
/// generated inputs, until one fails or `-fuzztime` is over. A failure is
/// shrunk, kept in `testdata/fuzz/`, and reported under the target's case.
fn run_fuzz(
    pattern: &str,
    options: &Options,
    fuzzes: &[Arc<FuzzTarget>],
    fuzz_cases: &mut Vec<(Arc<FuzzTarget>, Arc<Case>)>,
    cases: &mut Vec<Arc<Case>>,
) -> Result<(), String> {
    let matching: Vec<&Arc<FuzzTarget>> = fuzzes
        .iter()
        .filter(|t| pattern == "." || t.name.contains(pattern))
        .collect();
    let target = match matching[..] {
        [one] => one.clone(),
        [] => return Err(format!("no fuzz target matches `-fuzz {pattern}`")),
        _ => {
            let names: Vec<&str> = matching.iter().map(|t| t.name.as_str()).collect();
            return Err(format!(
                "`-fuzz {pattern}` matches {}; name one of them",
                names.join(", ")
            ));
        }
    };
    let schema = Schema::parse(&target.schema)
        .map_err(|e| format!("the description of {} is broken: {e}", target.name))?;
    let case = match fuzz_cases.iter().find(|(t, _)| t.name == target.name) {
        Some((_, case)) => case.clone(),
        None => {
            let case = Case::new(target.name.clone());
            cases.push(case.clone());
            fuzz_cases.push((target.clone(), case.clone()));
            case
        }
    };
    let deadline = options.fuzztime;
    let outcome: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let (found, reported) = (outcome.clone(), case.clone());
    on_task(move || {
        *found.lock().unwrap_or_else(|e| e.into_inner()) =
            fuzz_loop(&target, &schema, deadline, &reported);
    })?;
    if let Some(line) = outcome.lock().unwrap_or_else(|e| e.into_inner()).take() {
        crate::io::write_stdout(line.as_bytes());
    }
    Ok(())
}

/// Generates inputs for `target` until one fails or `deadline` is over.
/// Gives the line to print when none failed; a failure goes in `case`.
fn fuzz_loop(
    target: &FuzzTarget,
    schema: &Schema,
    deadline: Option<BenchTime>,
    case: &Arc<Case>,
) -> Option<String> {
    let seed = std::env::var("HEX_FUZZ_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64)
        });
    let mut rng = Rng::new(seed);
    let started = Instant::now();
    let mut shown = Instant::now();
    let mut runs: u64 = 0;
    let fails = |input: &str| {
        let trial = Case::new(target.name.clone());
        run_input(&trial, target, input, true);
        trial.failed()
    };
    loop {
        match deadline {
            Some(BenchTime::Count(n)) if runs >= n => break,
            Some(BenchTime::Time(d)) if started.elapsed() >= d => break,
            _ => {}
        }
        let mut source = Source::random(Rng::new(rng.draw()));
        let values = inputs::generate(schema, &mut source);
        runs += 1;
        if fails(&inputs::input_text(&values)) {
            let best = inputs::shrink(
                schema,
                source.used(),
                std::time::Duration::from_secs(30),
                &mut |input: &str| fails(input),
            );
            let values = inputs::generate(schema, &mut Source::replay(best));
            run_input(case, target, &inputs::input_text(&values), true);
            if !case.failed() {
                case.fail(["the input that failed passes when run again".to_string()]);
            }
            let file = inputs::corpus_file(&values);
            let path = target.corpus_dir().join(inputs::corpus_name(&file));
            let saved = std::fs::create_dir_all(target.corpus_dir())
                .and_then(|()| std::fs::write(&path, &file));
            let mut lines = vec![format!(
                "input after {runs} runs, shrunk: {}",
                values.join(", ")
            )];
            lines.push(match saved {
                Ok(()) => format!("kept as {}; `hex test` runs it from now on", path.display()),
                Err(e) => format!("cannot keep it as {}: {e}", path.display()),
            });
            case.fail(lines);
            return None;
        }
        if shown.elapsed() >= std::time::Duration::from_secs(3) {
            shown = Instant::now();
            let seconds = started.elapsed().as_secs_f64();
            eprintln!(
                "fuzz: {seconds:.0}s, {runs} runs ({:.0}/s)",
                runs as f64 / seconds.max(0.001)
            );
        }
    }
    Some(format!("{}  {runs} runs, no failure\n", target.name))
}

/// Whether `-bench` asks for the benchmark `name`: `.` or an empty
/// pattern asks for all, as in `go test -bench .`.
fn bench_wanted(pattern: &str, name: &str) -> bool {
    pattern.is_empty() || pattern == "." || name.contains(pattern)
}

/// Runs the benchmarks `-bench` asks for, one at a time, printing a line
/// for each as it ends; gives how many ran and how many failed.
fn run_benches(options: &Options) -> (usize, usize) {
    let registered: Vec<Registered> =
        std::mem::take(&mut *BENCHES.lock().unwrap_or_else(|e| e.into_inner()));
    let (wanted, unwanted): (Vec<Registered>, Vec<Registered>) =
        registered.into_iter().partition(|bench| {
            options
                .bench
                .as_deref()
                .is_some_and(|pattern| bench_wanted(pattern, &bench.name))
        });
    for bench in unwanted {
        // SAFETY: the registered reference, never run.
        unsafe { hex_dec(bench.closure) };
    }
    if wanted.is_empty() {
        return (0, 0);
    }
    crate::stats::enable_quietly();
    let width = wanted.iter().map(|b| b.name.len()).max().unwrap_or(0);
    let count = wanted.len();
    let mut failed = 0;
    for bench in wanted {
        let case = Case::new(bench.name.clone());
        let name = bench.name.clone();
        crate::bench::begin(options.benchtime);
        let finished = Arc::new(AtomicBool::new(false));
        let waiter: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(Waker::current()));
        let (done, wake, ran) = (finished.clone(), waiter.clone(), case.clone());
        let spawned = crate::sched::spawn(move || {
            let bench = bench;
            let scope = Cancel::with_context(ran.clone());
            scope.run(|| run_case(&ran, &bench));
            ran.release_serial();
            let waiter = wake.lock().unwrap_or_else(|e| e.into_inner());
            done.store(true, Ordering::Release);
            if let Some(waker) = *waiter {
                waker.wake();
            }
        });
        if spawned.is_err() {
            eprintln!("hex test: cannot start a task for {name}");
            return (count, count);
        }
        crate::scope::park_until(|| finished.load(Ordering::Acquire));
        drop(waiter.lock().unwrap_or_else(|e| e.into_inner()));
        let measure = crate::bench::end();
        let mut out = String::new();
        match measure {
            Some(m) if !case.failed() => out.push_str(&crate::bench::line(&name, width, &m)),
            _ => {
                failed += 1;
                if !case.failed() {
                    case.fail(["the benchmark did not call Bench.loop".to_string()]);
                }
                write_case(&mut out, &case, false);
            }
        }
        crate::io::write_stdout(out.as_bytes());
    }
    (count, failed)
}

/// Runs the closure of `case` on this task, in its scope.
fn run_case(case: &Case, test: &Registered) {
    // What a test prints is kept and printed with its result (FV33, D340
    // (b)); an example compares it with its output, and a model check
    // under `hex verify` has it in its document.
    *case.capture.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vec::new());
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

/// The report of the tests' failures, with `verbose` their passes too;
/// how many tests failed, and how many subtests ran.
fn failures(cases: &[Arc<Case>], verbose: bool) -> (String, usize, usize) {
    let mut out = String::new();
    let mut failed = 0;
    let mut subtests = 0;
    for case in cases {
        if case.failed() || case.subtests().iter().any(|s| failed_deep(s)) {
            failed += 1;
        }
        subtests += count(case);
        write_case(&mut out, case, verbose);
    }
    (out, failed, subtests)
}

/// The last line: the package, and how its tests and benchmarks went.
fn summary(
    name: &str,
    (tests, failed, subtests): (usize, usize, usize),
    (benches, benches_failed): (usize, usize),
    seconds: f64,
) -> String {
    let plural = |n: usize, word: &str| {
        if n == 1 {
            format!("{n} {word}")
        } else {
            format!("{n} {word}s")
        }
    };
    let mut text = if failed > 0 {
        let of = if tests == 1 { "test" } else { "tests" };
        format!("{failed} of {tests} {of} failed")
    } else {
        plural(tests, "test")
    };
    if subtests > 0 {
        text.push_str(&format!(" ({})", plural(subtests, "subtest")));
    }
    if benches_failed > 0 {
        let of = if benches == 1 {
            "benchmark"
        } else {
            "benchmarks"
        };
        text.push_str(&format!(", {benches_failed} of {benches} {of} failed"));
    } else if benches > 0 {
        text.push_str(&format!(", {}", plural(benches, "benchmark")));
    }
    let status = if failed + benches_failed > 0 {
        "FAIL"
    } else {
        "ok  "
    };
    format!("{status}  {name}  {text}  {seconds:.2}s\n")
}

fn failed_deep(case: &Case) -> bool {
    case.failed() || case.subtests().iter().any(|s| failed_deep(s))
}

fn count(case: &Case) -> usize {
    case.subtests().iter().map(|s| 1 + count(s)).sum()
}

/// The report of `case` and its subtests: each failure under its name,
/// after what the case printed, and with `verbose` each pass too. A case
/// that passed shows only what it printed with `Test.logAlways` (FV33).
fn write_case(out: &mut String, case: &Case, verbose: bool) {
    let printed = match verbose || failed_deep(case) {
        true => case
            .capture
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_default(),
        false => std::mem::take(&mut *case.kept.lock().unwrap_or_else(|e| e.into_inner())),
    };
    out.push_str(&String::from_utf8_lossy(&printed));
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
    let child = Case::child(full, &parent);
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

/// `-update` was given (D166).
static UPDATE: AtomicBool = AtomicBool::new(false);

/// The golden files `-update` wrote, to tell the user at the end.
static UPDATED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// One `updated <path>` line for each golden file `-update` wrote.
fn updated_report() -> String {
    let updated = UPDATED.lock().unwrap_or_else(|e| e.into_inner());
    updated.iter().map(|p| format!("updated {p}\n")).collect()
}

/// The file of the golden `name` for a test whose call is at `at`
/// (`src/Report.test.hex:12:3`): `testdata/<name>.golden` in the folder of
/// that file. The name must stay inside `testdata/`.
fn golden_path(name: &str, at: &str) -> Result<std::path::PathBuf, String> {
    let bad = name.is_empty()
        || name.starts_with('/')
        || name.contains('\\')
        || name.split('/').any(|part| part.is_empty() || part == "..");
    if bad {
        return Err(format!(
            "`{name}` is not a name for a golden file: use a name such as \"report\" or \"api/list\", \
             which is kept as testdata/<name>.golden"
        ));
    }
    // `file:line:col`: the file is what is left of the last two colons.
    let file = at.rsplitn(3, ':').last().unwrap_or("");
    let dir = std::path::Path::new(file)
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    Ok(dir.join("testdata").join(format!("{name}.golden")))
}

/// Where `got` and `want` first differ, as the lines the report shows:
/// the line number, then the line each has (`None` past its end).
fn first_difference<'a>(
    got: &'a str,
    want: &'a str,
) -> Option<(usize, Option<&'a str>, Option<&'a str>)> {
    let (mut got_lines, mut want_lines) = (got.split('\n'), want.split('\n'));
    let mut line = 1;
    loop {
        match (got_lines.next(), want_lines.next()) {
            (None, None) => return None,
            (g, w) if g == w => line += 1,
            (g, w) => return Some((line, g, w)),
        }
    }
}

/// The lines of a failed golden: where, what the files say, and what to do.
fn golden_lines(
    at: &str,
    name: &str,
    path: &std::path::Path,
    got: &str,
    want: Option<&str>,
) -> Vec<String> {
    let file = path.display();
    let Some(want) = want else {
        return vec![
            format!("{at}: Test.golden(\"{name}\"): there is no golden file {file}"),
            format!(
                "  run `hex test -update` to write it from the output, which has {} line(s)",
                got.lines().count()
            ),
        ];
    };
    let quoted = |line: Option<&str>, end: &str| match line {
        Some(line) => format!("{line:?}"),
        None => format!("<{end}>"),
    };
    let mut lines = vec![format!("{at}: Test.golden(\"{name}\") differs from {file}")];
    match first_difference(got, want) {
        Some((number, g, w)) => {
            lines.push(format!("  first difference at line {number}:"));
            lines.push(format!("  got:  {}", quoted(g, "end of output")));
            lines.push(format!("  want: {}", quoted(w, "end of file")));
            match (g, w) {
                (Some(""), None) => {
                    lines.push("  the output ends with a newline the file lacks".to_string())
                }
                (None, Some("")) => {
                    lines.push("  the file ends with a newline the output lacks".to_string())
                }
                _ => {}
            }
        }
        None => lines.push("  the bytes differ where the text does not".to_string()),
    }
    lines.push("  run `hex test -update` to write the output as the new golden file".to_string());
    lines
}

/// `Test.golden(name, output)` at `at`: compares `output` with the golden
/// file and records a failure when it differs or is missing; with
/// `-update`, writes it instead. `false` outside a test (D166).
///
/// # Safety
///
/// The arguments must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_test_golden(
    name: *const Header,
    output: *const Header,
    at: *const Header,
) -> bool {
    let (name, at) = unsafe { (text(name), text(at)) };
    let output = unsafe { bytes(&output).to_vec() };
    let Some(case) = current() else {
        return false;
    };
    let path = match golden_path(&name, &at) {
        Ok(path) => path,
        Err(problem) => {
            case.fail(message_lines(&at, &problem));
            return true;
        }
    };
    let got = String::from_utf8_lossy(&output).into_owned();
    let want = match std::fs::read(&path) {
        Ok(want) if want == output => return true,
        Ok(want) => Some(want),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            let at_path = path.display();
            case.fail(message_lines(&at, &format!("cannot read {at_path}: {e}")));
            return true;
        }
    };
    if UPDATE.load(Ordering::Acquire) {
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, &output));
        match written {
            Ok(()) => {
                UPDATED
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(path.display().to_string());
            }
            Err(e) => {
                let at_path = path.display();
                case.fail(message_lines(&at, &format!("cannot write {at_path}: {e}")));
            }
        }
        return true;
    }
    let want = want.map(|w| String::from_utf8_lossy(&w).into_owned());
    case.fail(golden_lines(&at, &name, &path, &got, want.as_deref()));
    true
}

/// A task waiting for the serial lock.
struct SerialWaiting {
    /// Set, with the lock's state locked, when the lock is handed over.
    woken: AtomicBool,
    waker: Option<Waker>,
}

/// The lock of `Test.serial`: whether a test holds it, and the tests
/// waiting, in the order they came.
struct SerialState {
    held: bool,
    queue: VecDeque<Arc<SerialWaiting>>,
}

static SERIAL: Mutex<SerialState> = Mutex::new(SerialState {
    held: false,
    queue: VecDeque::new(),
});

fn serial_state() -> std::sync::MutexGuard<'static, SerialState> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lets the next serial test in, or frees the lock when none waits. The
/// lock passes straight to the one woken, so no other can take it first.
fn serial_release() {
    let mut state = serial_state();
    match state.queue.pop_front() {
        Some(next) => {
            next.woken.store(true, Ordering::Release);
            if let Some(waker) = next.waker {
                waker.wake();
            }
        }
        None => state.held = false,
    }
}

/// `Test.serial()`: waits for the serial lock, without holding up a
/// worker, and keeps it until the test ends. A test that holds it already
/// goes on. `false` outside a test (D166).
#[no_mangle]
pub extern "C" fn hex_test_serial() -> bool {
    let Some(case) = current() else {
        return false;
    };
    if case.serial.load(Ordering::Acquire) {
        return true;
    }
    let waiting = {
        let mut state = serial_state();
        if !state.held {
            state.held = true;
            case.serial.store(true, Ordering::Release);
            return true;
        }
        let waiting = Arc::new(SerialWaiting {
            woken: AtomicBool::new(false),
            waker: Waker::current(),
        });
        state.queue.push_back(waiting.clone());
        waiting
    };
    let woken = if waiting.waker.is_some() {
        crate::scope::park_until(|| waiting.woken.load(Ordering::Acquire))
    } else {
        while !waiting.woken.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
        true
    };
    // The waker wakes this task with the state locked: taking the lock
    // waits for that, so the task cannot end while it is being woken.
    let mut state = serial_state();
    if woken {
        case.serial.store(true, Ordering::Release);
    } else if waiting.woken.load(Ordering::Acquire) {
        // Cancelled just as the lock came: hand it on.
        drop(state);
        serial_release();
    } else {
        state.queue.retain(|w| !Arc::ptr_eq(w, &waiting));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{first_difference, golden_path, wanted};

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

    #[test]
    fn golden_files_are_beside_the_test_file() {
        let path = |name, at| golden_path(name, at).map(|p| p.display().to_string());
        assert_eq!(
            path("report", "src/Report.test.hex:12:3"),
            Ok("src/testdata/report.golden".to_string())
        );
        assert_eq!(
            path("api/list", "src/net/Http.test.hex:1:1"),
            Ok("src/net/testdata/api/list.golden".to_string())
        );
        assert_eq!(
            path("x", "Top.test.hex:1:1"),
            Ok("testdata/x.golden".to_string())
        );
        for bad in ["", "/etc/passwd", "../x", "a/../b", "a//b", "a\\b"] {
            assert!(path(bad, "src/A.test.hex:1:1").is_err(), "{bad}");
        }
    }

    #[test]
    fn the_first_line_that_differs() {
        assert_eq!(first_difference("a\nb", "a\nb"), None);
        assert_eq!(
            first_difference("a\nB\nc", "a\nb\nc"),
            Some((2, Some("B"), Some("b")))
        );
        assert_eq!(first_difference("a\n", "a"), Some((2, Some(""), None)));
        assert_eq!(first_difference("a", "a\n"), Some((2, None, Some(""))));
        assert_eq!(first_difference("a", "a\nb"), Some((2, None, Some("b"))));
    }
}
