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
//! A fuzz target (T138) is a test too: each input kept in
//! `testdata/fuzz/<name>/` beside its file runs as a subtest named after
//! the file. With `-fuzz pattern`, the one target whose name has it then
//! runs on generated inputs until one fails, or for `-fuzztime`; the
//! failing input is shrunk and kept there (see [`crate::fuzz`]).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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
        if quiet {
            *case.capture.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vec::new());
        }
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
    bench: Option<String>,
    benchtime: BenchTime,
    fuzz: Option<String>,
    /// How long fuzzing runs; until stopped without it.
    fuzztime: Option<BenchTime>,
}

fn options() -> Options {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-v" => options.verbose = true,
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
    let fuzzes: Vec<Arc<FuzzTarget>> =
        std::mem::take(&mut *FUZZES.lock().unwrap_or_else(|e| e.into_inner()));
    let mut fuzz_cases = Vec::new();
    for target in &fuzzes {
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
    let (benches, benches_failed) = run_benches(&options);
    let line = summary(
        &options.package,
        (cases.len(), failed, subtests),
        (benches, benches_failed),
        started.elapsed().as_secs_f64(),
    );
    crate::io::write_stdout(line.as_bytes());
    i32::from(failed + benches_failed > 0)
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
