//! The examples of the lessons, the project and the guides are programs
//! (LRN2, D305 (b)): every ```` ```hex ```` fence in `site/web/content/` is
//! a whole program. It is built with `hex build`, run, and what it prints must
//! be what the fence after it says, if that one is a ```` ```text ```` fence.
//! A `hex ignore` fence is not built, and has a sentence before it (it is the
//! reader's reason); a `hex file=...` fence is a piece of the project
//! (D305 (c)) and is checked by `learn_project`. A `hex run=<id> file=<path>`
//! fence (or `toml run=<id> file=<path>`) is one file of a package the reader
//! runs as a whole (D352): the files of one id are built together, and the
//! next `text` fence is what that build or run prints. `check=<id>` in the
//! place of `run=<id>` is the same package for this test, which the page
//! shows without Run (D356): it may have `rust` fences, the crate of
//! `[native]`, which Run does not build. Any other fence
//! that starts with `hex` is refused, so that a misspelt label does not make
//! an example that nothing checks.
//!
//! A failure names the file, the line of the opening fence and the fence.
//!
//! With `HEX_LEARN_RELEASE=1` every build is `hex build --release` and every
//! test run `hex test -release`: the same examples through LLVM (LRN17).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;
use std::time::{Duration, Instant};

#[path = "common/htmx.rs"]
mod htmx;

/// Builds `libhex_runtime.a` next to the `hex` binary, where `hex build`
/// looks for it, once for all tests.
fn runtime() {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let status = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "hex-runtime"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "building the runtime failed");
    });
}

fn workdir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("hex-learn-examples-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A fenced block of a Markdown file.
#[derive(Debug, Clone, PartialEq)]
struct Fence {
    /// The text after the backticks of the opening line.
    info: String,
    /// The line of the opening fence, from 1.
    line: usize,
    text: String,
    /// Whether the line before the fence (leaving out blank lines) is prose,
    /// that is, neither a fence nor a heading nor nothing at all.
    after_prose: bool,
}

/// The fences of `markdown`, in order. A fence closes at the next line that
/// starts with three backticks; what is inside is not read as Markdown.
fn fences(markdown: &str) -> Vec<Fence> {
    let mut found = Vec::new();
    let mut open: Option<Fence> = None;
    let mut last_text: Option<&str> = None;
    for (i, line) in markdown.lines().enumerate() {
        if let Some(fence) = open.as_mut() {
            if line.starts_with("```") {
                found.push(open.take().unwrap());
                last_text = Some("```");
            } else {
                fence.text.push_str(line);
                fence.text.push('\n');
            }
            continue;
        }
        if let Some(info) = line.strip_prefix("```") {
            let after_prose = last_text
                .map(|t| !t.starts_with("```") && !t.starts_with('#'))
                .unwrap_or(false);
            open = Some(Fence {
                info: info.trim().to_string(),
                line: i + 1,
                text: String::new(),
                after_prose,
            });
        } else if !line.trim().is_empty() {
            last_text = Some(line);
        }
    }
    if let Some(fence) = open {
        // An unclosed fence is a mistake in the file, and is checked as is
        // so that it fails loudly rather than being skipped.
        found.push(Fence {
            info: format!("{} (never closed)", fence.info),
            ..fence
        });
    }
    found
}

/// What a checked example is, from the label of its fence.
#[derive(Debug, PartialEq)]
enum Kind {
    /// Built and run.
    Program,
    /// Shown as it is; the sentence before says why.
    Ignored,
    /// A piece of the guided project (D305 (c)).
    ProjectFile,
    /// One file of a package the page runs together (D352).
    RunGroup,
    /// Not Hex.
    Other,
    /// Starts with `hex` but is none of the above.
    Unknown,
}

/// `hex run=<id> file=<path>` or `toml run=<id> file=<path>`: one file of a
/// package the page runs as a whole. With `check=<id>` the page only shows
/// the package, and a `rust` fence may be one of its files.
fn run_spec(info: &str) -> Option<(String, String)> {
    let (rest, rust) = match info.strip_prefix("rust ") {
        Some(rest) => (rest, true),
        None => (
            info.strip_prefix("hex ")
                .or_else(|| info.strip_prefix("toml "))?,
            false,
        ),
    };
    let mut id = None;
    let mut path = None;
    for part in rest.split_whitespace() {
        if part.starts_with("run=") || part.starts_with("check=") {
            // Run does not build Rust, so a `rust` fence is `check=` only.
            if rust && part.starts_with("run=") {
                return None;
            }
            let v = part.split_once('=')?.1;
            if v.is_empty() {
                return None;
            }
            id = Some(v.to_string());
        } else if part.starts_with("file=") {
            let v = part.strip_prefix("file=")?;
            if v.is_empty() {
                return None;
            }
            path = Some(v.to_string());
        } else {
            return None;
        }
    }
    match (id, path) {
        (Some(id), Some(path)) => Some((id, path)),
        _ => None,
    }
}

fn kind(info: &str) -> Kind {
    if info == "hex" {
        Kind::Program
    } else if info == "hex ignore" {
        Kind::Ignored
    } else if run_spec(info).is_some() {
        Kind::RunGroup
    } else if info.starts_with("hex file=") {
        Kind::ProjectFile
    } else if info.starts_with("hex ") || info.starts_with("hex(") {
        Kind::Unknown
    } else {
        Kind::Other
    }
}

/// An example of a file: the program, and what it must print.
#[derive(Debug)]
struct Example {
    label: String,
    source: String,
    expected: Option<String>,
}

/// The programs of one file, and the mistakes in how its fences are written.
fn examples_of(label: &str, markdown: &str) -> (Vec<Example>, Vec<String>) {
    let all = fences(markdown);
    let mut examples = Vec::new();
    let mut mistakes = Vec::new();
    for (i, fence) in all.iter().enumerate() {
        let here = format!("{label}:{} (```{})", fence.line, fence.info);
        match kind(&fence.info) {
            Kind::Program => {
                let expected = match all.get(i + 1) {
                    Some(next) if next.info == "text" => Some(next.text.clone()),
                    _ => None,
                };
                examples.push(Example {
                    label: here.clone(),
                    source: fence.text.clone(),
                    expected,
                });
            }
            Kind::Ignored => {
                if !fence.after_prose {
                    mistakes.push(format!(
                        "{here}: a `hex ignore` fence needs a sentence before it that says why it is not run"
                    ));
                }
            }
            Kind::Unknown => mistakes.push(format!(
                "{here}: the label of a fence is `hex` (built and run), `hex ignore`, `hex file=<path>` or `hex run=<id> file=<path>`"
            )),
            Kind::ProjectFile | Kind::RunGroup | Kind::Other => {}
        }
        if fence.info.ends_with("(never closed)") {
            mistakes.push(format!("{here}: the fence is never closed"));
        }
    }
    (examples, mistakes)
}

/// The arguments of a `hex` call, with the release flag of its command when
/// `release` asks for LLVM.
fn backend_args(args: &[&str], release: bool) -> Vec<String> {
    let mut out: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    if release {
        match args.first() {
            Some(&"build") => out.insert(1, "--release".to_string()),
            Some(&"test") => out.insert(1, "-release".to_string()),
            _ => {}
        }
    }
    out
}

/// `backend_args` as `HEX_LEARN_RELEASE=1` asks for it.
fn with_backend(args: &[&str]) -> Vec<String> {
    let release = std::env::var_os("HEX_LEARN_RELEASE").is_some_and(|value| value == "1");
    backend_args(args, release)
}

#[test]
fn the_release_switch_adds_the_flag_of_each_command() {
    assert_eq!(backend_args(&["build", "a.hex"], false), ["build", "a.hex"]);
    assert_eq!(
        backend_args(&["build", "a.hex"], true),
        ["build", "--release", "a.hex"]
    );
    assert_eq!(
        backend_args(&["test", "-v"], true),
        ["test", "-release", "-v"]
    );
    assert_eq!(backend_args(&["doc"], true), ["doc"]);
}

/// Builds and runs `source` in `dir`, as `hex build example.hex` and
/// `./example`; the text the program printed, or what went wrong.
fn run_program(dir: &Path, source: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("example.hex"), source).unwrap();
    if source.contains("Htmx.") {
        // The page says to add the package (D387).
        std::fs::write(dir.join("htmx.hex"), htmx::source()).unwrap();
    }
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(with_backend(&["build", "example.hex"]))
        .current_dir(dir)
        .output()
        .unwrap();
    if !built.status.success() {
        return Err(format!(
            "hex build failed:\n{}",
            String::from_utf8_lossy(&built.stderr)
        ));
    }
    run_binary(dir, "example")
}

/// Runs the program `name` built in `dir` and gives what it printed; a program
/// of a lesson ends by itself.
fn run_binary(dir: &Path, name: &str) -> Result<String, String> {
    let mut child = Command::new(dir.join(name))
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A lesson's program ends by itself; one that does not is a mistake in
    // the lesson, not a reason to hang the suite.
    let start = Instant::now();
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            return Err(
                "the program did not end in 20 seconds (an example is a program that ends)".into(),
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        return Err(format!(
            "the program exited with {}:\n{}{}",
            out.status,
            stdout,
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(stdout)
}

/// What the page says of the output, and what the program printed, compared
/// without the line ends at the end of the text.
fn same_output(expected: &str, printed: &str) -> bool {
    expected.trim_end() == printed.trim_end()
}

/// Checks every example of `files` (label, text): the mistakes in the fences,
/// and each program built, run and compared. Returns the failures, and how
/// many programs it ran.
fn check(files: &[(String, String)], work: &Path) -> (Vec<String>, usize) {
    let mut failures = Vec::new();
    let mut all = Vec::new();
    for (label, text) in files {
        let (examples, mistakes) = examples_of(label, text);
        failures.extend(mistakes);
        all.extend(examples);
    }
    let next = AtomicUsize::new(0);
    let results = std::sync::Mutex::new(Vec::new());
    // A few at a time: each is a `hex build`, which is most of the time.
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(example) = all.get(i) else { break };
                let outcome = run_program(&work.join(format!("e{i}")), &example.source);
                let failure = match (outcome, &example.expected) {
                    (Err(why), _) => Some(format!("{}: {why}", example.label)),
                    (Ok(printed), Some(expected)) if !same_output(expected, &printed) => {
                        Some(format!(
                            "{}: the program printed\n{}but the page says\n{}",
                            example.label,
                            indent(&printed),
                            indent(expected)
                        ))
                    }
                    _ => None,
                };
                if let Some(failure) = failure {
                    results.lock().unwrap().push((i, failure));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort();
    failures.extend(results.into_iter().map(|(_, failure)| failure));
    (failures, all.len())
}

fn indent(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        out.push_str("    | ");
        out.push_str(line);
        out.push('\n');
    }
    if out.is_empty() {
        out.push_str("    | (nothing)\n");
    }
    out
}

/// The Markdown files under `dir`, as (path from the site, text), in order.
fn markdown_files(dir: &Path, site: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            found.extend(markdown_files(&path, site));
        } else if path.extension().is_some_and(|e| e == "md") {
            let label = path
                .strip_prefix(site)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            found.push((label, std::fs::read_to_string(&path).unwrap()));
        }
    }
    found
}

/// A step of the guided project: the files its fences write (path, text), in
/// order, and the outputs it promises for the program of that step.
struct Step {
    label: String,
    files: Vec<(String, String)>,
    /// (line, what the program must print): from the fences ```` ```text run ````.
    runs: Vec<(usize, String)>,
}

/// The path a fence writes, from a label such as `hex file=src/a.hex` or
/// `toml file=hex.toml`.
fn written_path(info: &str) -> Option<&str> {
    let (language, path) = info.split_once(" file=")?;
    (!language.contains(' ') && !path.trim().is_empty()).then(|| path.trim())
}

fn step_of(label: &str, markdown: &str) -> Step {
    let mut step = Step {
        label: label.to_string(),
        files: Vec::new(),
        runs: Vec::new(),
    };
    for fence in fences(markdown) {
        if let Some(path) = written_path(&fence.info) {
            step.files.push((path.to_string(), fence.text.clone()));
        } else if fence.info == "text run" {
            step.runs.push((fence.line, fence.text.clone()));
        }
    }
    step
}

/// The name of the package in a `hex.toml`.
fn package_name(toml: &str) -> Option<String> {
    toml.lines()
        .find_map(|l| l.strip_prefix("name = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .map(str::to_string)
}

fn hex(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(with_backend(args))
        .current_dir(dir)
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() {
        Ok(said)
    } else {
        Err(format!("hex {} failed:\n{said}", args.join(" ")))
    }
}

/// Files under `dir` (path from `dir`, text) that the project is made of:
/// not the build output, the program, or the notes about the folder.
fn project_files(dir: &Path, skip: &[&str]) -> std::collections::BTreeMap<String, String> {
    fn walk(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "target" {
                    walk(root, &path, out);
                }
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, text);
            }
        }
    }
    let mut all = std::collections::BTreeMap::new();
    walk(dir, dir, &mut all);
    all.retain(|path, _| !skip.contains(&path.as_str()));
    all
}

/// What `examples/learn-notes/` has that no step shows (it is written by
/// `hex db generate`, and the test below runs that with `--check`), or by
/// `hex add`).
const NOT_SHOWN: &[&str] = &["README.md", "migrations/notes/snapshot.json", "hex.lock"];

/// Builds the package of each step from the fences of the steps up to it (a
/// later fence of a path replaces an earlier one), runs `hex test` where the
/// package has tests, and runs the program where the step says what it
/// prints. The package of the last step must be the folder `examples`, file
/// for file. Returns the failures.
fn check_project(steps: &[Step], examples: &Path, work: &Path) -> Vec<String> {
    let mut failures = Vec::new();
    let mut state = std::collections::BTreeMap::new();
    let mut packages = Vec::new();
    for step in steps {
        for (path, text) in &step.files {
            state.insert(path.clone(), text.clone());
        }
        packages.push(state.clone());
    }
    let results = std::sync::Mutex::new(Vec::new());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(step) = steps.get(i) else { break };
                let files = &packages[i];
                let dir = work.join(format!("step{}", i + 1));
                let _ = std::fs::remove_dir_all(&dir);
                for (path, text) in files {
                    let at = dir.join(path);
                    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                    std::fs::write(at, text).unwrap();
                }
                let mut said = Vec::new();
                let built = hex(&dir, &["build"]);
                if let Err(why) = &built {
                    said.push(format!("{}: {why}", step.label));
                }
                if built.is_ok() && files.keys().any(|p| p.ends_with(".test.hex")) {
                    if let Err(why) = hex(&dir, &["test"]) {
                        said.push(format!("{}: {why}", step.label));
                    }
                }
                if built.is_ok() {
                    let name = files
                        .get("hex.toml")
                        .and_then(|t| package_name(t))
                        .unwrap_or_default();
                    for (line, expected) in &step.runs {
                        match run_binary(&dir, &name) {
                            Err(why) => said.push(format!("{}:{line}: {why}", step.label)),
                            Ok(printed) if !same_output(expected, &printed) => said.push(format!(
                                "{}:{line}: the program printed\n{}but the page says\n{}",
                                step.label,
                                indent(&printed),
                                indent(expected)
                            )),
                            Ok(_) => {}
                        }
                    }
                }
                if !said.is_empty() {
                    results.lock().unwrap().push((i, said.join("\n")));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort();
    failures.extend(results.into_iter().map(|(_, said)| said));

    // The last step is the folder.
    let shown = packages.last().cloned().unwrap_or_default();
    let folder = project_files(examples, NOT_SHOWN);
    for (path, text) in &folder {
        match shown.get(path) {
            None => failures.push(format!(
                "{} has {path}, and no step writes it with a ```` ```<language> file={path} ```` fence",
                examples.display()
            )),
            Some(page) if page != text => failures.push(format!(
                "the last step writes {path} differently from {}:\n{}\nversus\n{}",
                examples.display(),
                indent(page),
                indent(text)
            )),
            Some(_) => {}
        }
    }
    for path in shown.keys() {
        if !folder.contains_key(path) {
            failures.push(format!(
                "a step writes {path}, and {} does not have it",
                examples.display()
            ));
        }
    }
    failures
}

/// The files of one `run=` group, and what the page says that program prints.
struct Group {
    label: String,
    id: String,
    files: Vec<(String, String)>,
    expected: Option<String>,
}

/// The `run=` groups of one file. A group is the fences that share an id,
/// and it ends at the next `text` fence, which is what running it prints.
fn groups_of(label: &str, markdown: &str) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut open: Option<Group> = None;
    for fence in fences(markdown) {
        if let Some((id, path)) = run_spec(&fence.info) {
            if open.as_ref().is_some_and(|g| g.id != id) {
                groups.push(open.take().unwrap());
            }
            let group = open.get_or_insert_with(|| Group {
                label: format!("{label}:{} (```{})", fence.line, fence.info),
                id: id.clone(),
                files: Vec::new(),
                expected: None,
            });
            group.files.push((path, fence.text.clone()));
        } else if fence.info == "text" {
            if let Some(mut group) = open.take() {
                group.expected = Some(fence.text.clone());
                groups.push(group);
            }
        }
    }
    if let Some(group) = open {
        groups.push(group);
    }
    groups
}

/// A path a fence may write: relative, and with no `..`.
fn safe_rel(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && Path::new(path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// `0.12s` at the end of a test summary is how long it took, which moves.
fn normalize_duration(text: &str) -> String {
    let mut out = String::new();
    for line in text.trim_end().lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let timed = parts.last().is_some_and(|last| {
            let body = last.strip_suffix('s').unwrap_or("");
            !body.is_empty()
                && body.contains('.')
                && body.chars().all(|c| c.is_ascii_digit() || c == '.')
        });
        if timed {
            out.push_str(&parts[..parts.len() - 1].join(" "));
            out.push_str(" 0.00s\n");
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn command_output(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(with_backend(args))
        .current_dir(dir)
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), said)
}

/// Builds one `run=` group the way Run does, and checks what the page says.
/// A page that starts with `error:` must fail to build with that text. A
/// package with tests must pass `hex test` (the time on the summary may
/// differ). Anything else is run, and its stdout is the page's text.
fn check_one_group(group: &Group, dir: &Path) -> Option<String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let mut files: Vec<(String, String)> = Vec::new();
    for (path, text) in &group.files {
        if !safe_rel(path) {
            return Some(format!("`{path}` is not a path a lesson may write"));
        }
        if let Some(found) = files.iter_mut().find(|(p, _)| p == path) {
            found.1.clone_from(text);
        } else {
            files.push((path.clone(), text.clone()));
        }
    }
    let has_toml = files.iter().any(|(p, _)| p == "hex.toml");
    let has_src = files.iter().any(|(p, _)| p.starts_with("src/"));
    if has_src && !has_toml {
        files.push((
            "hex.toml".to_string(),
            "[package]\nname = \"play\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n".to_string(),
        ));
    }
    for (path, text) in &files {
        let at = dir.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    let has_main = files.iter().any(|(p, _)| p == "src/main.hex");
    let has_tests = files.iter().any(|(p, _)| p.ends_with(".test.hex"));
    let expects_error = group
        .expected
        .as_deref()
        .is_some_and(|e| e.trim_start().starts_with("error:"));
    // A library is tests and modules, with no program. `hex test` builds it;
    // `hex build` asks for `src/main.hex`.
    if has_tests && !has_main && !expects_error {
        let verbose = files.iter().any(|(_, t)| t.contains("Test.run("));
        let args: &[&str] = if verbose { &["test", "-v"] } else { &["test"] };
        let (ok, said) = command_output(dir, args);
        if !ok {
            return Some(format!("hex {} failed:\n{said}", args.join(" ")));
        }
        return group.expected.as_deref().and_then(|expected| {
            (!same_output(&normalize_duration(expected), &normalize_duration(&said))).then(|| {
                format!(
                    "the tests printed\n{}but the page says\n{}",
                    indent(&said),
                    indent(expected)
                )
            })
        });
    }
    let (built, said) = command_output(dir, &["build"]);
    if expects_error {
        if built {
            return Some("the page shows a compile error, and the package built".into());
        }
        return (!same_output(group.expected.as_deref().unwrap_or(""), &said)).then(|| {
            format!(
                "the build printed\n{}but the page says\n{}",
                indent(&said),
                indent(group.expected.as_deref().unwrap_or(""))
            )
        });
    }
    if !built {
        return Some(format!("hex build failed:\n{said}"));
    }
    if has_tests {
        let verbose = files.iter().any(|(_, t)| t.contains("Test.run("));
        let args: &[&str] = if verbose { &["test", "-v"] } else { &["test"] };
        let (ok, said) = command_output(dir, args);
        if !ok {
            return Some(format!("hex {} failed:\n{said}", args.join(" ")));
        }
        return group.expected.as_deref().and_then(|expected| {
            (!same_output(&normalize_duration(expected), &normalize_duration(&said))).then(|| {
                format!(
                    "the tests printed\n{}but the page says\n{}",
                    indent(&said),
                    indent(expected)
                )
            })
        });
    }
    let name = files
        .iter()
        .find(|(p, _)| p == "hex.toml")
        .and_then(|(_, t)| package_name(t))
        .unwrap_or_else(|| "program".to_string());
    match run_binary(dir, &name) {
        Err(why) => Some(why),
        Ok(printed) => group.expected.as_deref().and_then(|expected| {
            (!same_output(expected, &printed)).then(|| {
                format!(
                    "the program printed\n{}but the page says\n{}",
                    indent(&printed),
                    indent(expected)
                )
            })
        }),
    }
}

/// Checks every `run=` group of `files`. Returns the failures, and how many
/// groups it built.
fn check_groups(files: &[(String, String)], work: &Path) -> (Vec<String>, usize) {
    let mut groups = Vec::new();
    for (label, text) in files {
        groups.extend(groups_of(label, text));
    }
    let mut failures = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        if let Some(why) = check_one_group(group, &work.join(format!("g{i}"))) {
            failures.push(format!("{}: {why}", group.label));
        }
    }
    (failures, groups.len())
}

#[test]
fn a_check_group_may_have_rust() {
    assert_eq!(
        run_spec("rust check=w file=native/src/lib.rs"),
        Some(("w".to_string(), "native/src/lib.rs".to_string()))
    );
    assert_eq!(
        run_spec("hex check=w file=src/main.hex"),
        Some(("w".to_string(), "src/main.hex".to_string()))
    );
    // Run does not build Rust.
    assert_eq!(run_spec("rust run=w file=native/src/lib.rs"), None);
    assert!(matches!(
        kind("hex check=w file=src/main.hex"),
        Kind::RunGroup
    ));
}

#[test]
fn learn_examples() {
    runtime();
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/web");
    let files = markdown_files(&site.join("content"), &site);
    let (failures, ran) = check(&files, &workdir("content"));
    let (group_failures, groups) = check_groups(&files, &workdir("groups"));
    let mut all = failures;
    all.extend(group_failures);
    assert!(all.is_empty(), "{}", all.join("\n"));
    // The content has programs: a site whose lessons were all removed
    // would otherwise pass for having nothing to check.
    assert!(ran >= 1, "no ```hex fence under site/web/content/");
    assert!(groups >= 1, "no ```hex run= fence under site/web/content/");
}

#[test]
fn learn_examples_name_the_file_the_line_and_the_fence() {
    runtime();
    let good = "# A\n\nText.\n\n```hex\npub let main = (_a: array<string>): result<unit, Error.t> => {\n  Console.log(\"hi\")\n  Ok()\n}\n```\n\n```text\nhi\n```\n";
    let wrong_output = good.replace("\nhi\n```\n", "\nho\n```\n");
    let broken = "# B\n\nText.\n\n```hex\npub let main = 1 +\n```\n";
    let unlabelled =
        "# C\n\nText.\n\n```hex ignroe\nlet x = 1\n```\n\n```hex ignore\nlet y = 2\n```\n";
    let files = vec![
        ("content/learn/01-good.md".to_string(), good.to_string()),
        ("content/learn/02-wrong.md".to_string(), wrong_output),
        ("content/learn/03-broken.md".to_string(), broken.to_string()),
        (
            "content/learn/04-labels.md".to_string(),
            unlabelled.to_string(),
        ),
    ];
    let (failures, ran) = check(&files, &workdir("failures"));
    assert_eq!(ran, 3, "{failures:?}");
    let all = failures.join("\n");
    // The good one passes; the other three each say where they are.
    assert!(!all.contains("01-good.md"), "{all}");
    assert!(
        all.contains("content/learn/02-wrong.md:5 (```hex): the program printed\n    | hi\nbut the page says\n    | ho"),
        "{all}"
    );
    assert!(
        all.contains("content/learn/03-broken.md:5 (```hex): hex build failed"),
        "{all}"
    );
    assert!(
        all.contains("content/learn/04-labels.md:5 (```hex ignroe): the label of a fence is"),
        "{all}"
    );
    // `hex ignore` after prose is fine; here it follows a fence.
    assert!(
        all.contains("content/learn/04-labels.md:9 (```hex ignore): a `hex ignore` fence needs a sentence before it"),
        "{all}"
    );
}

#[test]
fn fences_are_read_with_their_lines() {
    let text = "# T\n\n```hex\na\n```\nprose\n```text\nb\n```\n\n```hex file=src/a.hex\nc\n```\n";
    let found = fences(text);
    assert_eq!(
        found
            .iter()
            .map(|f| (f.info.as_str(), f.line, f.text.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("hex", 3, "a\n"),
            ("text", 7, "b\n"),
            ("hex file=src/a.hex", 11, "c\n")
        ]
    );
    assert_eq!(
        found.iter().map(|f| f.after_prose).collect::<Vec<_>>(),
        vec![false, true, false]
    );
    // The first `hex` fence expects the next fence only if it is `text`:
    // here it is (after a line of prose, which does not matter).
    let (examples, mistakes) = examples_of("x.md", text);
    assert!(mistakes.is_empty(), "{mistakes:?}");
    assert_eq!(examples.len(), 1);
    assert_eq!(examples[0].expected.as_deref(), Some("b\n"));
}

#[test]
fn a_run_group_is_one_program() {
    let text = "# T\n\n```hex run=g file=src/a.hex\nlet a = 1\n```\n\n```hex run=g file=src/main.hex\nlet b = 2\n```\n\n```text\nok\n```\n";
    let groups = groups_of("x.md", text);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].id, "g");
    assert_eq!(
        groups[0].files,
        vec![
            ("src/a.hex".to_string(), "let a = 1\n".to_string()),
            ("src/main.hex".to_string(), "let b = 2\n".to_string()),
        ]
    );
    assert_eq!(groups[0].expected.as_deref(), Some("ok\n"));
    let (examples, mistakes) = examples_of("x.md", text);
    assert!(examples.is_empty(), "{examples:?}");
    assert!(mistakes.is_empty(), "{mistakes:?}");
}

#[test]
fn learn_project() {
    runtime();
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/web");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/learn-notes");
    let steps: Vec<Step> = markdown_files(&site.join("content/project"), &site)
        .iter()
        .map(|(label, text)| step_of(label, text))
        .collect();
    assert!(
        steps.iter().any(|s| !s.files.is_empty()),
        "no ```hex file=... fence under site/web/content/project/"
    );
    let work = workdir("project");
    let failures = check_project(&steps, &examples, &work);
    assert!(failures.is_empty(), "{}", failures.join("\n"));

    // The migrations are the ones `hex db generate` writes for the tables:
    // the folder is checked as it is, with its `snapshot.json`.
    let copy = work.join("folder");
    for (path, text) in project_files(&examples, &[]) {
        let at = copy.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    if let Err(why) = hex(&copy, &["db", "generate", "--check"]) {
        panic!("{why}");
    }
}

#[test]
fn learn_project_names_the_step_the_line_and_the_file() {
    runtime();
    let toml = "[package]\nname = \"p\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n";
    let main = "pub let main = (_a: array<string>): result<unit, Error.t> => {\n  Console.log(\"hi\")\n  Ok()\n}\n";
    let good = format!(
        "# One\n\nText.\n\n```toml file=hex.toml\n{toml}```\n\n```hex file=src/main.hex\n{main}```\n\n```text run\nhi\n```\n"
    );
    let wrong = good.replace("\nhi\n```\n", "\nho\n```\n");
    let broken = format!(
        "# Two\n\nText.\n\n```toml file=hex.toml\n{toml}```\n\n```hex file=src/main.hex\npub let main = 1 +\n```\n"
    );
    let folder = workdir("project-folder");
    std::fs::write(folder.join("hex.toml"), toml).unwrap();
    std::fs::create_dir_all(folder.join("src")).unwrap();
    std::fs::write(folder.join("src/main.hex"), main).unwrap();
    std::fs::write(folder.join("src/extra.hex"), "let x = 1\n").unwrap();

    let steps = [step_of("content/project/01-one.md", &good)];
    let all = check_project(&steps, &folder, &workdir("project-good")).join("\n");
    assert!(!all.contains("01-one.md"), "{all}");
    // A file only the folder has is named.
    assert!(
        all.contains("src/extra.hex, and no step writes it"),
        "{all}"
    );

    let steps = [step_of("content/project/01-one.md", &wrong)];
    let all = check_project(&steps, &folder, &workdir("project-wrong")).join("\n");
    assert!(
        all.contains("content/project/01-one.md:19: the program printed\n    | hi\nbut the page says\n    | ho"),
        "{all}"
    );

    let steps = [step_of("content/project/02-two.md", &broken)];
    let all = check_project(&steps, &folder, &workdir("project-broken")).join("\n");
    assert!(
        all.contains("content/project/02-two.md: hex build failed"),
        "{all}"
    );
    assert!(
        all.contains("the last step writes src/main.hex differently"),
        "{all}"
    );
}
