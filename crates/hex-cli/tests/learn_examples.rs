//! The examples of the lessons, the project and the guides are programs
//! (LRN2, D305 (b)): every ```` ```hex ```` fence in `site/web/content/` is
//! a whole program. It is built with `hex build`, run, and what it prints must
//! be what the fence after it says, if that one is a ```` ```text ```` fence.
//! A `hex ignore` fence is not built, and has a sentence before it (it is the
//! reader's reason); a `hex file=...` fence is a piece of the project
//! (D305 (c), LRN9) and is checked by the test of that task. Any other fence
//! that starts with `hex` is refused, so that a misspelt label does not make
//! an example that nothing checks.
//!
//! A failure names the file, the line of the opening fence and the fence.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;
use std::time::{Duration, Instant};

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
    /// Not Hex.
    Other,
    /// Starts with `hex` but is none of the above.
    Unknown,
}

fn kind(info: &str) -> Kind {
    if info == "hex" {
        Kind::Program
    } else if info == "hex ignore" {
        Kind::Ignored
    } else if info.starts_with("hex file=") {
        Kind::ProjectFile
    } else if info.starts_with("hex ") || info.starts_with("hex(") {
        Kind::Unknown
    } else {
        Kind::Other
    }
}

/// An example of a file: the program, and what it must print.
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
                "{here}: the label of a fence is `hex` (built and run), `hex ignore` or `hex file=<path>`"
            )),
            Kind::ProjectFile | Kind::Other => {}
        }
        if fence.info.ends_with("(never closed)") {
            mistakes.push(format!("{here}: the fence is never closed"));
        }
    }
    (examples, mistakes)
}

/// Builds and runs `source` in `dir`, as `hex build example.hex` and
/// `./example`; the text the program printed, or what went wrong.
fn run_program(dir: &Path, source: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("example.hex"), source).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["build", "example.hex"])
        .current_dir(dir)
        .output()
        .unwrap();
    if !built.status.success() {
        return Err(format!(
            "hex build failed:\n{}",
            String::from_utf8_lossy(&built.stderr)
        ));
    }
    let mut child = Command::new(dir.join("example"))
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

#[test]
fn learn_examples() {
    runtime();
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/web");
    let files = markdown_files(&site.join("content"), &site);
    let (failures, ran) = check(&files, &workdir("content"));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // The content has programs: a site whose lessons were all removed
    // would otherwise pass for having nothing to check.
    assert!(ran >= 1, "no ```hex fence under site/web/content/");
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
