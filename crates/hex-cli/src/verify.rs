//! `hex verify`: the spec pages of a package's model checks (stdlib §7,
//! Formal models, D267 (o), (w)).
//!
//! It builds the test program as `hex test` does, from every `.test.hex`
//! file, but registers only the `verify...` functions, of the modules
//! named when some are, and runs it with `-verify page` or `-verify json`
//! (see `hex_runtime::test`). Each model check hands the runner its
//! document, the page `Formal.page` writes or its JSON, and the runner
//! writes them to standard output in order: by test file, then in the
//! order of the file. What the checks print, their failures and a line
//! for the package go to standard error. The exit status is 1 when a
//! report has a problem or a check failed, so that it can be a gate.
//!
//! With `--play` (FV23) the program is built with the built-in module
//! `FormalPlay` too, which the compiler then hands every model check to:
//! the program computes each report once and serves a player of each on
//! 127.0.0.1 until it is interrupted (`lib/hex/FormalPlay.hex`).
//!
//! With `--html <folder>` (FV28) it is built with `FormalHtml` instead,
//! which writes one HTML file per model check into that folder, plus
//! `index.html` (`lib/hex/FormalHtml.hex`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use hex_types::suggest::closest;
use hex_types::Modules;

use crate::cli::{self, FAILED};
use crate::package;
use crate::test::{build_tests, Build, Sources};
use crate::workspace::{self, Plan};

const USAGE: &str = "\
hex verify [-p <member>] [--json | --html <folder> | --play [--port <n>]] [--release] [<Module>...]";

/// The port `--play` listens on without `--port`.
const PLAY_PORT: u16 = 4173;

pub const HELP: &str = "\
hex verify - write the spec pages of the package's model checks

Usage: hex verify [-p <member>] [--json] [--release] [<Module>...]
       hex verify --html <folder> [-p <member>] [--release] [<Module>...]
       hex verify --play [--port <n>] [-p <member>] [--release] [<Module>...]

Runs every model check of the package, as `hex test` does: a function
named `verify...` in a `.test.hex` file, which returns the report of
`Formal.verify`. Nothing else runs. Instead of a test log, it writes one
Markdown page per model check to standard output, as `Formal.page` writes
it: the title, the bounds, each rule and whether it holds, each witness,
the warnings, each problem with its trace, and, when `Formal.verify` was
given `~status`, the table and the Mermaid diagram. The pages come by
test file, then in the order of the file. A page is titled with the
`~title` given to `Formal.verify`, or the module and the function's name.

Module names pick the model checks of those modules' test files; a name
whose test file has none is an error. What the checks print, a check
that fails or panics, and a line for the package go to standard error.
The exit status is 1 when a report has a problem or a check failed, and
0 when every rule holds. In the root of a workspace it runs for every
member, or for one with `-p <member>`.

With `--html <folder>`, it writes that folder instead of Markdown. Each
model check is one self-contained HTML file, and `index.html` lists
them. A file is the spec page as HTML, and the graph the run stored:
an accepted action is a link to the stored state it reached, in the
same file, and a rejected one shows its error. Opening the file needs
no server and does not call `step`. A world of more than 35,000 stored
states gets the page without the graph. A check that fails or panics
is listed as unavailable and the others are still written. The exit
status is 1 when a report has a problem or a check failed, as without
`--html`.

With `--play`, it computes each report once and then serves a page for
each model check on 127.0.0.1, until it is interrupted (Ctrl-C): the
address is printed on standard error once it listens. A page shows the
state after a trace, its rules, every action tried with the real `step`
(an accepted one is a link, a rejected one shows its error) and the trace
itself. The trace is in the URL, `/verifyDoor?t=0.2`, each number a
position in `~actions`, so a link can be shared. A check that fails or
panics is listed as unavailable and the others still play. At the root
of a workspace of several members, name the one to play with `-p`.
`--html` is the same: one member at a time.

Options:
  --json           Write one JSON document instead of the pages, for
                   programs to read; its shape is in the spec (stdlib,
                   section 7, Formal models), with `version: 1`
  --html <folder>  Write each spec page as HTML into the folder, with
                   the explored graph when the run stored at most
                   35,000 states
  --play           Serve a player of each model check on 127.0.0.1
  --port <n>       The port --play listens on: 4173 when left out; 0 asks
                   the system for a free one
  --release        Build with LLVM, as `hex build --release` does, rather
                   than with Cranelift
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    match workspace::plan("verify", args, true) {
        Err(status) => status,
        Ok(Plan::Here { args, .. }) => run_here(&args, true).status,
        Ok(Plan::Members { folders, args, .. }) => {
            let several = folders.len() > 1;
            // A player runs until it is interrupted, and `--html` writes
            // one folder: one member at a time.
            if several && args.iter().any(|arg| arg == "--play" || arg == "-play") {
                return usage("`--play` serves one package: name a member with `-p <member>`");
            }
            if several && args.iter().any(|arg| arg == "--html" || arg == "-html") {
                return usage("`--html` writes one package: name a member with `-p <member>`");
            }
            let mut found = Found::default();
            let status = workspace::each(&folders, |name| {
                if several {
                    eprintln!("==> {name}");
                }
                // One member need not have every module named: a name is
                // wrong when no member has it.
                let run = run_here(&args, !several);
                found.matched.extend(run.found.matched);
                found.available.extend(run.found.available);
                run.status
            });
            match unknown(&found, &names(&args)) {
                Some(message) if several => {
                    eprint!("{message}");
                    ExitCode::from(cli::USAGE)
                }
                _ => status,
            }
        }
    }
}

/// The modules of the model checks one run found: those named that have
/// some, and all that have some.
#[derive(Default)]
struct Found {
    matched: BTreeSet<String>,
    available: BTreeSet<String>,
}

struct Run {
    status: ExitCode,
    found: Found,
}

impl Run {
    fn status(status: ExitCode) -> Run {
        Run {
            status,
            found: Found::default(),
        }
    }
}

/// The module names among `args`: not an option, nor the port of
/// `--port`.
fn names(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--port" || arg == "-port" || arg == "--html" || arg == "-html" {
            rest.next();
        } else if !arg.starts_with('-') {
            out.push(arg.clone());
        }
    }
    out
}

/// What is said about the names of `wanted` that no test file with model
/// checks has, if any.
fn unknown(found: &Found, wanted: &[String]) -> Option<String> {
    let missing: Vec<&String> = (wanted.iter())
        .filter(|name| !found.matched.contains(*name))
        .collect();
    let first = missing.first()?;
    let names: Vec<String> = missing.iter().map(|name| format!("`{name}`")).collect();
    let what = if missing.len() == 1 {
        format!("module {}", names[0])
    } else {
        format!("modules {}", names.join(", "))
    };
    let available: Vec<&str> = found.available.iter().map(String::as_str).collect();
    let help = if available.is_empty() {
        "no test file of this package has a function named `verify...`".to_string()
    } else {
        let list = available
            .iter()
            .map(|name| format!("`{name}`"))
            .collect::<Vec<_>>()
            .join(", ");
        match closest(first, available.iter().copied()) {
            Some(near) => {
                format!("did you mean `{near}`? The modules with model checks are {list}")
            }
            None => format!("the modules with model checks are {list}"),
        }
    };
    Some(format!(
        "hex verify: no model checks in {what}\n  = help: {help}\n"
    ))
}

fn run_here(args: &[String], strict: bool) -> Run {
    let mut json = false;
    let mut release = false;
    let mut play = false;
    let mut html: Option<String> = None;
    let mut port: Option<u16> = None;
    let mut wanted: Vec<String> = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--json" | "-json" => json = true,
            "--play" | "-play" => play = true,
            "--html" | "-html" => {
                let Some(dir) = rest.next() else {
                    return Run::status(usage("`--html` needs a folder"));
                };
                if dir.starts_with('-') {
                    return Run::status(usage("`--html` needs a folder"));
                }
                html = Some(dir.clone());
            }
            "--port" | "-port" => {
                let Some(text) = rest.next() else {
                    return Run::status(usage("`--port` needs a port number"));
                };
                match text.parse::<u16>() {
                    Ok(n) => port = Some(n),
                    Err(_) => {
                        return Run::status(usage(&format!(
                            "`--port` takes a port number from 0 to 65535, not `{text}`"
                        )))
                    }
                }
            }
            // The test program built with LLVM, as `hex test -release`.
            "--release" | "-release" => release = true,
            name if !name.starts_with('-') => {
                if !wanted.contains(&name.to_string()) {
                    wanted.push(name.to_string());
                }
            }
            _ => return Run::status(usage(&format!("unknown argument `{arg}`"))),
        }
    }
    if play && json {
        return Run::status(usage(
            "`--play` serves pages and `--json` writes a document: give one",
        ));
    }
    if html.is_some() && (play || json) {
        return Run::status(usage(
            "`--html` writes a folder: give it without `--json` or `--play`",
        ));
    }
    if port.is_some() && !play {
        return Run::status(usage("`--port` goes with `--play`"));
    }
    let play = play.then(|| port.unwrap_or(PLAY_PORT));
    let pkg = match package::load_library(Path::new(".")) {
        Ok(Some(pkg)) => pkg,
        Ok(None) => return Run::status(usage("run it in a directory with `hex.toml`")),
        Err(status) => return Run::status(ExitCode::from(status)),
    };
    // `src`, not `./src`: places read `src/x.test.hex:3:5` (D48.8).
    let src = pkg
        .main
        .parent()
        .map(|dir| dir.strip_prefix(".").unwrap_or(dir).to_path_buf())
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("src"));
    let listed = Modules::read(&src);
    let mut misnamed = listed.old_test_errors(&src);
    misnamed.extend(listed.twice_errors(&src));
    misnamed.extend(listed.hidden_test_errors(&src, &pkg.mounts));
    if !misnamed.is_empty() {
        for error in &misnamed {
            eprintln!("hex: {error}");
        }
        return Run::status(ExitCode::from(FAILED));
    }
    // Every module with a test file: which have model checks is known
    // once they are resolved.
    let modules: Vec<Vec<String>> = listed.tested().map(|m| vec![m.to_string()]).collect();
    let name = pkg.name.as_str();
    let mut found = Found::default();
    if !modules.is_empty() {
        let natives = match crate::native::prepare(
            Path::new("."),
            &pkg.mounts.deps,
            false,
            hex_codegen::target::Target::host(),
        ) {
            Ok(natives) => natives,
            Err(message) => {
                eprintln!("hex: {message}");
                return Run::status(ExitCode::from(FAILED));
            }
        };
        let temp = match cli::TempDir::new("hex-verify") {
            Ok(temp) => temp,
            Err(e) => {
                eprintln!(
                    "hex verify: cannot create a temporary directory: {}",
                    cli::io_text(&e)
                );
                return Run::status(ExitCode::from(FAILED));
            }
        };
        let binary = temp.path().join(name);
        // The player is a built-in module of its own, which only this
        // build loads; the compiler hands it the model checks when it is
        // there.
        let player = ["FormalPlay".to_string()];
        let pages = ["FormalHtml".to_string()];
        let library: &[String] = if play.is_some() {
            &player
        } else if html.is_some() {
            &pages
        } else {
            &[]
        };
        let sources = Sources {
            src: &src,
            modules: &modules,
            library,
        };
        let build = Build {
            cover: None,
            release,
            purpose: if play.is_some() {
                "play"
            } else if html.is_some() {
                "html"
            } else {
                "verify"
            },
        };
        let mut refused = None;
        let built = build_tests(
            &sources,
            name,
            &binary,
            &pkg.mounts,
            &natives,
            build,
            &mut |res| {
                found = keep_model_checks(res, &wanted);
                if strict {
                    if let Some(message) = unknown(&found, &wanted) {
                        refused = Some(message);
                        return false;
                    }
                }
                !res.verifies.is_empty()
            },
        );
        match built {
            Err(status) => return Run::status(ExitCode::from(status)),
            Ok(false) => {}
            Ok(true) => {
                let status = match play {
                    Some(port) => run_player(&binary, name, port),
                    None => match html {
                        Some(dir) => run_html(&binary, name, &dir),
                        None => run_checks(&binary, name, json),
                    },
                };
                let _ = std::fs::remove_file(&binary);
                return Run { status, found };
            }
        }
        if let Some(message) = refused {
            eprint!("{message}");
            return Run {
                status: ExitCode::from(cli::USAGE),
                found,
            };
        }
    } else if strict && !wanted.is_empty() {
        if let Some(message) = unknown(&found, &wanted) {
            eprint!("{message}");
            return Run::status(ExitCode::from(cli::USAGE));
        }
    }
    if wanted.is_empty() {
        eprintln!(
            "hex verify: no model checks in {name}: no test file has a function named `verify...`"
        );
        // A program reading the JSON still gets a document.
        if json {
            let package = serde_json::to_string(name).unwrap_or_default();
            println!("{{\"version\":1,\"package\":{package},\"checks\":[]}}");
        }
    }
    Run {
        status: ExitCode::SUCCESS,
        found,
    }
}

/// Keeps in `res` the model checks of the modules `wanted` (all when it
/// is empty) and nothing else the test program would run, and says which
/// modules have model checks.
fn keep_model_checks(res: &mut hex_types::Resolution, wanted: &[String]) -> Found {
    let module_of = |res: &hex_types::Resolution, id| {
        let file = res.def(id).file;
        (res.files.iter())
            .find(|f| f.id == file)
            .map(|f| f.path.join("."))
            .unwrap_or_default()
    };
    let mut found = Found::default();
    for &id in &res.verifies {
        let module = module_of(res, id);
        if wanted.contains(&module) {
            found.matched.insert(module.clone());
        }
        found.available.insert(module);
    }
    let mut kept: Vec<_> = (res.verifies.iter().copied())
        .filter(|&id| wanted.is_empty() || wanted.contains(&module_of(res, id)))
        .collect();
    // In a fixed order: by test file, then as they are in the file. The
    // files are loaded as the modules need each other.
    let place = |id| {
        let def = res.def(id);
        let file = (res.files.iter())
            .find(|f| f.id == def.file)
            .map(|f| f.file.name().to_string())
            .unwrap_or_default();
        (file, def.span.map_or(0, |span| span.start))
    };
    kept.sort_by_cached_key(|&id| place(id));
    res.verifies = kept;
    res.tests.clear();
    res.examples.clear();
    res.doc_examples.clear();
    res.benches.clear();
    res.fuzzes.clear();
    found
}

/// Runs the model checks of the program `binary`; its standard output is
/// the document.
fn run_checks(binary: &Path, name: &str, json: bool) -> ExitCode {
    let mode = if json { "json" } else { "page" };
    let status = Command::new(binary)
        .args(["-package", name, "-verify", mode])
        .status();
    match status {
        Ok(status) => match status.code() {
            Some(0) => ExitCode::SUCCESS,
            Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(FAILED)),
            None => {
                eprintln!("hex: the test program did not end by itself: {status}");
                ExitCode::from(FAILED)
            }
        },
        Err(e) => {
            eprintln!("hex: cannot run the model checks: {}", cli::io_text(&e));
            ExitCode::from(FAILED)
        }
    }
}

/// Runs the program `binary` so it writes HTML pages into `dir`.
fn run_html(binary: &Path, name: &str, dir: &str) -> ExitCode {
    let status = Command::new(binary)
        .args(["-package", name, "-verify", "html"])
        .env("HEX_VERIFY_HTML", dir)
        .env("HEX_VERIFY_HTML_NAME", name)
        .status();
    match status {
        Ok(status) => match status.code() {
            Some(0) => ExitCode::SUCCESS,
            Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(FAILED)),
            None => {
                eprintln!("hex: the test program did not end by itself: {status}");
                ExitCode::from(FAILED)
            }
        },
        Err(e) => {
            eprintln!("hex: cannot write the pages: {}", cli::io_text(&e));
            ExitCode::from(FAILED)
        }
    }
}

/// Runs the player of the program `binary` on `port` until it is
/// interrupted; it prints its address on standard error.
fn run_player(binary: &Path, name: &str, port: u16) -> ExitCode {
    let status = Command::new(binary)
        .args(["-package", name, "-verify", "play"])
        .env("HEX_VERIFY_PLAY_PORT", port.to_string())
        .env("HEX_VERIFY_PLAY_NAME", name)
        .status();
    match status {
        Ok(status) => match status.code() {
            Some(0) => ExitCode::SUCCESS,
            Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(FAILED)),
            None => ExitCode::from(FAILED),
        },
        Err(e) => {
            eprintln!("hex: cannot run the player: {}", cli::io_text(&e));
            ExitCode::from(FAILED)
        }
    }
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("verify", message, USAGE)
}
