//! `hex dev`: builds and runs a program, and on every save rebuilds and
//! restarts it, so its state in memory starts fresh (overview, T54).
//!
//! The files watched are the `.hex` files under the module root, the
//! directory of the file built (D14), polled about every 200 ms; hidden
//! directories and `target` are skipped. For a package that directory is
//! `src/` (D45). A change stops the running program, rebuilds, and starts
//! it again; when the build fails, its errors are printed and `hex dev`
//! waits for the next change. Arguments after `--` go to the program. The
//! binary is built into a temporary directory, not the working directory.
//!
//! **Reload** (T178, D196): `hex dev` itself serves a small event stream on
//! a port of its own on `127.0.0.1` (see [`Reload`]) and gives the program
//! its address in `HEX_DEV_RELOAD`, which makes `Http.serve` put a script
//! in the pages `Http.html` sends. Each time a program is started, every
//! page connected to the stream is told to reload, and the page waits
//! until its own address answers again. No other program has the endpoint.
//!
//! **The end:** however `hex dev` ends, the program ends with it, and the
//! temporary directory is removed (see [`guard`]).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use hex_codegen::backend::Opt;

use crate::cli;
use crate::package;

pub mod guard;

const USAGE: &str = "hex dev [<file.hex>] [-- program arguments...]";

pub const HELP: &str = "\
hex dev - run a program, and rebuild and restart it on every save

Usage: hex dev [<file.hex>] [-- program arguments...]

Builds the program and runs it with the arguments after `--`. The `.hex`
files next to the program are watched, which are its modules; when one
changes, the program is stopped, rebuilt and started again, so its state
in memory starts fresh. When the build fails, its errors are shown and
`hex dev` waits for the next change. Stop it with Ctrl-C.

With no file, in a directory that has `hex.toml`, the program is
`src/main.hex`, and `src/` is watched with the folders in it. A `[native]`
crate is watched too, so a change to its Rust or C sources rebuilds the
program, and so are the files it reads with `Fs.embedText` and
`Fs.embedBytes`.

The pages a program sends with `Http.html` reload by themselves after each
rebuild: `hex dev` gives the program the address of a small event stream
of its own in `HEX_DEV_RELOAD`, and `Http.serve` adds a script that
listens to it. A program started any other way has neither.
";

/// How often the files are looked at.
const POLL: Duration = Duration::from_millis(200);

/// What the watched files looked like: each one's last change and size.
pub type Snapshot = BTreeMap<PathBuf, (Option<SystemTime>, u64)>;

/// How a file that is not there looks, and how no file does whose state
/// when the build read it is not known.
const MISSING: (Option<SystemTime>, u64) = (None, u64::MAX);
const UNKNOWN: (Option<SystemTime>, u64) = (None, u64::MAX - 1);

/// The `.hex` files under `root`, as they are now.
#[cfg(test)]
pub fn snapshot(root: &Path) -> Snapshot {
    snapshot_all(&[root.to_path_buf()])
}

/// The `.hex` files under every directory in `roots`.
#[cfg(test)]
pub fn snapshot_all(roots: &[PathBuf]) -> Snapshot {
    snapshot_dev(roots, &[], &[], true)
}

/// `.hex` files under `roots`, plus Rust and C sources under `native_dirs`, and
/// the files of `embedded`, which the last build read with `Fs.embedText`
/// and `Fs.embedBytes` (T447): one that is not there yet is a change when
/// it comes. Without `below`, the roots are the folder of a file that is
/// in no package: only the files in it are its modules, and no folder
/// below is read, as that folder may be any.
fn snapshot_dev(
    roots: &[PathBuf],
    native_dirs: &[PathBuf],
    embedded: &[PathBuf],
    below: bool,
) -> Snapshot {
    let mut files = Snapshot::new();
    for path in embedded {
        let seen = match std::fs::metadata(path) {
            Ok(meta) => (meta.modified().ok(), meta.len()),
            Err(_) => MISSING,
        };
        files.insert(path.clone(), seen);
    }
    for root in roots {
        walk(root, &mut files, false, below);
        // The migrations a build puts in the program (T228), in
        // `migrations/` beside a package's `src/`.
        if below && root.ends_with("src") {
            if let Some(package) = root.parent() {
                walk_sql(&package.join("migrations"), &mut files);
            }
        }
    }
    for dir in native_dirs {
        walk(dir, &mut files, true, true);
    }
    files
}

/// What to compare with after a build that began at `start`: the files as
/// they were `before` it, so that one saved, added or removed meanwhile is
/// a change, but as they are `now` for what the build itself writes, a
/// crate's `native.hex` (T108) and `Cargo.lock`, and for the `embedded`
/// files it only just named. Of those, one saved since `start` is a change
/// too, as the build may have read it before. The files named in `dropped`
/// are embedded no more.
fn after_build(
    before: &Snapshot,
    now: &Snapshot,
    embedded: &[PathBuf],
    dropped: &[PathBuf],
    start: SystemTime,
) -> Snapshot {
    let written = |path: &Path| {
        path.file_name()
            .is_some_and(|name| name == "native.hex" || name == "Cargo.lock")
    };
    let mut seen = before.clone();
    // A dropped one that is a source as well is still in `now`.
    seen.retain(|path, _| !written(path) && (now.contains_key(path) || !dropped.contains(path)));
    for (path, state) in now {
        if written(path) {
            seen.insert(path.clone(), *state);
        } else if embedded.contains(path) && !before.contains_key(path) {
            let saved = state.0.is_some_and(|at| at >= start);
            seen.insert(path.clone(), if saved { UNKNOWN } else { *state });
        }
    }
    seen
}

/// The `.sql` files under `dir`.
fn walk_sql(dir: &Path, files: &mut Snapshot) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            walk_sql(&path, files);
        } else if path.extension().is_some_and(|e| e == "sql") {
            files.insert(path, (meta.modified().ok(), meta.len()));
        }
    }
}

fn walk(dir: &Path, files: &mut Snapshot, code: bool, below: bool) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            if below && !name.starts_with('.') && name != "target" {
                walk(&path, files, code, below);
            }
        } else if path.extension().is_some_and(|e| e == "hex")
            || (code
                && (name == "Cargo.toml"
                    || name == "Cargo.lock"
                    || path.extension().is_some_and(is_native)))
        {
            files.insert(path, (meta.modified().ok(), meta.len()));
        }
    }
}

/// Whether a native crate is built from files with this ending: Rust, or what
/// its `build.rs` hands to a compiler of C.
fn is_native(extension: &std::ffi::OsStr) -> bool {
    const ALL: [&str; 10] = ["rs", "c", "h", "cc", "hh", "cpp", "hpp", "cxx", "m", "mm"];
    ALL.iter().any(|one| extension == *one)
}

/// What is in the sources of native crates, as a hash of each.
type Contents = BTreeMap<PathBuf, u64>;

/// The contents of those of `files` that a `build.rs` may write.
fn contents(files: &Snapshot) -> Contents {
    let native = files.keys().filter(|path| is_of_crate(path));
    native
        .filter_map(|path| Some((path.clone(), content(path)?)))
        .collect()
}

fn is_of_crate(path: &Path) -> bool {
    path.extension().is_some_and(is_native)
}

fn content(path: &Path) -> Option<u64> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    std::fs::read(path).ok()?.hash(&mut hash);
    Some(hash.finish())
}

/// Whether `now` differs from `seen` only by sources of native crates that
/// were written again with what was in them before the last build: a
/// `build.rs` that makes a header does so at each build, and each was a
/// change for the next one, without an end (D500).
fn is_written_again(seen: &Snapshot, now: &Snapshot, before: &Contents) -> bool {
    seen.keys().eq(now.keys())
        && (now
            .iter()
            .filter(|(path, state)| seen.get(*path) != Some(state)))
        .all(|(path, _)| {
            is_of_crate(path)
                && before
                    .get(path)
                    .is_some_and(|was| content(path) == Some(*was))
        })
}

/// The event stream that tells pages to reload (T178, D196): a server on a
/// port of its own on `127.0.0.1`, kept for as long as `hex dev` runs, so
/// a page stays connected while the program is rebuilt and restarted.
///
/// A page connects to `/events?build=N`, with the number of the program
/// that sent it. When a later program is running now, the page is told to
/// `reload` at once (it connected late); otherwise it is kept, and told so
/// when the next program is started. The page of a program that has just
/// been started may be here before that is known.
pub struct Reload {
    port: u16,
    state: Arc<Mutex<ReloadState>>,
}

#[derive(Default)]
struct ReloadState {
    /// The number of the program started last, 0 before the first.
    build: u64,
    /// The pages waiting for the next program, each with the number of its own.
    pages: Vec<(u64, TcpStream)>,
}

/// What a connection to the event stream is answered with.
const EVENTS_HEAD: &str = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\
cache-control: no-store\r\naccess-control-allow-origin: *\r\n\
connection: keep-alive\r\n\r\nretry: 150\n\n";

impl Reload {
    /// Starts serving on a free port of `127.0.0.1`.
    pub fn start() -> std::io::Result<Reload> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let state = Arc::new(Mutex::new(ReloadState::default()));
        let accepting = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let state = Arc::clone(&accepting);
                std::thread::spawn(move || page_connected(stream, &state));
            }
        });
        Ok(Reload { port, state })
    }

    /// The number the next program gets.
    pub fn next_build(&self) -> u64 {
        lock(&self.state).build + 1
    }

    /// The address the program with number `build` is given.
    pub fn address(&self, build: u64) -> String {
        format!("http://127.0.0.1:{}/events?build={build}", self.port)
    }

    /// The program with number `build` was started: tells the pages
    /// waiting to reload.
    pub fn started(&self, build: u64) {
        let mut state = lock(&self.state);
        state.build = build;
        (state.pages)
            .retain_mut(|(of, page)| *of >= build || page.write_all(b"data: reload\n\n").is_ok());
    }
}

fn lock(state: &Mutex<ReloadState>) -> std::sync::MutexGuard<'_, ReloadState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads a page's request, and answers it as [`Reload`] says.
fn page_connected(mut stream: TcpStream, state: &Mutex<ReloadState>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    let deadline = Instant::now() + Duration::from_secs(5);
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        if head.len() > 8192 || Instant::now() > deadline {
            return;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
        }
    }
    let text = String::from_utf8_lossy(&head);
    let target = text
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("GET "))
        .and_then(|rest| rest.split(' ').next())
        .unwrap_or("");
    let Some(query) = target.strip_prefix("/events?") else {
        let _ = stream.write_all(
            b"HTTP/1.1 404 Not Found\r\naccess-control-allow-origin: *\r\n\
              content-length: 0\r\nconnection: close\r\n\r\n",
        );
        return;
    };
    let build = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("build="))
        .and_then(|n| n.parse::<u64>().ok());
    // Lock around the answer, so a program started meanwhile finds this
    // page in the list or the page finds the new number.
    let mut state = lock(state);
    if stream.write_all(EVENTS_HEAD.as_bytes()).is_err() {
        return;
    }
    let build = build.unwrap_or(0);
    if build < state.build {
        let _ = stream.write_all(b"data: reload\n\n");
    }
    let _ = stream.set_read_timeout(None);
    // Each page that was left had its descriptor until the next change, and at
    // some 250 of them the files could not be read any more (D510).
    state.pages.retain(|(_, page)| is_open(page));
    state.pages.push((build, stream));
}

/// Whether the browser still has the page of `stream`, which sends nothing after
/// its request.
fn is_open(stream: &TcpStream) -> bool {
    let waits = |e: std::io::Error| e.kind() == std::io::ErrorKind::WouldBlock;
    stream.set_nonblocking(true).is_ok()
        && stream.peek(&mut [0]).map_or_else(waits, |n| n > 0)
        && stream.set_nonblocking(false).is_ok()
}

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let (ours, program_args) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[][..]),
    };
    if let Some(option) = ours.iter().find(|a| a.starts_with('-')) {
        return usage(&format!("unknown option `{option}`"));
    }
    let (path, name, mounts) = match ours {
        [] => match package::load(Path::new(".")) {
            Ok(Some(pkg)) => (pkg.main, Some(pkg.name), pkg.mounts),
            Ok(None) => {
                return usage(
                    "give one file to run, as in `hex dev main.hex`, \
                     or run it in a directory with `hex.toml`",
                );
            }
            Err(status) => return ExitCode::from(status),
        },
        [file] => {
            let path = PathBuf::from(file);
            if !path.is_file() {
                return usage(&format!("`{file}` is not a file"));
            }
            (path, None, hex_types::loader::Mounts::default())
        }
        _ => return usage("give one file to run, as in `hex dev main.hex`"),
    };
    let root = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let temp = match cli::TempDir::new("hex-dev") {
        Ok(temp) => temp,
        Err(e) => {
            eprintln!(
                "hex dev: cannot create a temporary directory: {}",
                cli::io_text(&e)
            );
            return ExitCode::from(cli::FAILED);
        }
    };
    let out = temp.path().to_path_buf();
    eprintln!(
        "hex dev: watching `{}`; press Ctrl-C to stop",
        root.display()
    );
    // A file in no package has the files beside it for modules: its
    // folder is not walked every poll, as the `src/` of a package is.
    let below = name.is_some() || !crate::build::alone(&path);
    let mut watch = vec![root.clone()];
    for dep in &mounts.deps {
        watch.push(dep.src.clone());
    }
    let native_dirs = if name.is_some() {
        crate::native::crate_dirs(root.parent().unwrap_or(Path::new(".")), &mounts.deps)
    } else {
        Vec::new()
    };
    // Without it the pages just do not reload, as the files still do.
    let reload = match Reload::start() {
        Ok(reload) => Some(reload),
        Err(e) => {
            eprintln!(
                "hex dev: pages will not reload: cannot listen: {}",
                cli::io_text(&e)
            );
            None
        }
    };
    let guard = guard::Guard::start(&out);
    let mut dev = Dev {
        path,
        name,
        mounts,
        out,
        args: program_args.to_vec(),
        child: None,
        reload,
        guard,
    };
    // Before the first build, so that a file saved while it runs is a
    // change.
    let mut embedded = Vec::new();
    let mut seen = snapshot_dev(&watch, &native_dirs, &embedded, below);
    loop {
        let start = SystemTime::now();
        let before = contents(&seen);
        dev.restart();
        // The program may read other files than the one before it.
        let dropped = std::mem::replace(&mut embedded, crate::embeds::wanted());
        let now = snapshot_dev(&watch, &native_dirs, &embedded, below);
        seen = after_build(&seen, &now, &embedded, &dropped, start);
        loop {
            std::thread::sleep(POLL);
            dev.check_exit();
            let now = snapshot_dev(&watch, &native_dirs, &embedded, below);
            let is_change = now != seen && !is_written_again(&seen, &now, &before);
            seen = now;
            if is_change {
                break;
            }
        }
        // An editor may save in several writes: wait until the files are
        // still for one poll.
        loop {
            std::thread::sleep(POLL);
            let now = snapshot_dev(&watch, &native_dirs, &embedded, below);
            if now == seen {
                break;
            }
            seen = now;
        }
        eprintln!("hex dev: change detected; rebuilding");
    }
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("dev", message, USAGE)
}

/// The program being developed, and its running process.
struct Dev {
    path: PathBuf,
    /// Set for a package, whose binary is `[package].name`. A file build is
    /// named after the file.
    name: Option<String>,
    mounts: hex_types::loader::Mounts,
    out: PathBuf,
    args: Vec<String>,
    child: Option<Child>,
    reload: Option<Reload>,
    /// Stops the program should `hex dev` be killed.
    guard: Option<guard::Guard>,
}

impl Dev {
    /// Stops the program if it runs, rebuilds it, and starts it again.
    fn restart(&mut self) {
        self.stop();
        let started = Instant::now();
        let binary = match &self.name {
            Some(name) => {
                crate::build::build_named(&self.path, Opt::None, &self.out, name, &self.mounts)
            }
            None => crate::build::build_into(&self.path, Opt::None, &self.out),
        };
        let binary = match binary {
            Ok(binary) => binary,
            Err(_) => {
                eprintln!("hex dev: the build failed; waiting for a change");
                return;
            }
        };
        eprintln!("hex dev: built in {} ms", started.elapsed().as_millis());
        let mut command = Command::new(&binary);
        command.args(&self.args);
        let build = self.reload.as_ref().map(|reload| {
            let build = reload.next_build();
            command.env("HEX_DEV_RELOAD", reload.address(build));
            build
        });
        match command.spawn() {
            Ok(child) => {
                if let Some(guard) = &mut self.guard {
                    guard.watch(Some(child.id()));
                }
                self.child = Some(child);
                if let (Some(reload), Some(build)) = (&self.reload, build) {
                    reload.started(build);
                }
            }
            Err(e) => eprintln!(
                "hex dev: cannot start `{}`: {}",
                binary.display(),
                cli::io_text(&e)
            ),
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
            self.ended();
        }
    }

    /// The program is no more, and its number may become another's.
    fn ended(&mut self) {
        if let Some(guard) = &mut self.guard {
            guard.watch(None);
        }
    }

    /// Reports the program's exit, once.
    fn check_exit(&mut self) {
        let Some(child) = &mut self.child else {
            return;
        };
        if let Ok(Some(status)) = child.try_wait() {
            let code = status
                .code()
                .map_or("a signal".to_string(), |c| format!("status {c}"));
            eprintln!("hex dev: the program exited with {code}; waiting for a change");
            self.child = None;
            self.ended();
        }
    }
}

impl Drop for Dev {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_dir_all(&self.out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_to_hex_files_are_seen() {
        let dir = std::env::temp_dir().join(format!("hex-dev-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("net")).unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("main.hex"), "let a = 1\n").unwrap();
        std::fs::write(dir.join("net/http.hex"), "let b = 1\n").unwrap();

        let first = snapshot(&dir);
        assert_eq!(first.len(), 2, "{first:?}");
        assert_eq!(snapshot(&dir), first, "nothing changed");

        // Files that are not watched.
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        std::fs::write(dir.join(".git/x.hex"), "x").unwrap();
        std::fs::write(dir.join("target/y.hex"), "x").unwrap();
        assert_eq!(snapshot(&dir), first);

        // A module in a subdirectory changes, a file is added, one removed.
        std::fs::write(dir.join("net/http.hex"), "let b = 22\n").unwrap();
        let changed = snapshot(&dir);
        assert_ne!(changed, first);
        std::fs::write(dir.join("util.hex"), "let c = 1\n").unwrap();
        let added = snapshot(&dir);
        assert_eq!(added.len(), 3);
        std::fs::remove_file(dir.join("util.hex")).unwrap();
        assert_eq!(snapshot(&dir), changed);

        // For a file in no package, only the files beside it are watched.
        let beside = snapshot_dev(std::slice::from_ref(&dir), &[], &[], false);
        assert_eq!(
            beside.keys().collect::<Vec<_>>(),
            [&dir.join("main.hex")],
            "{beside:?}"
        );
        std::fs::write(dir.join("net/http.hex"), "let b = 333\n").unwrap();
        assert_eq!(
            snapshot_dev(std::slice::from_ref(&dir), &[], &[], false),
            beside
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_page_of_the_program_that_starts_now_is_not_reloaded() {
        // It may ask before `hex dev` knows that its program has started.
        let reload = Reload::start().unwrap();
        let page = |build: u64| {
            let mut page = TcpStream::connect(("127.0.0.1", reload.port)).unwrap();
            let ask = format!("GET /events?build={build} HTTP/1.1\r\nhost: x\r\n\r\n");
            page.write_all(ask.as_bytes()).unwrap();
            let mut head = vec![0; EVENTS_HEAD.len()];
            page.read_exact(&mut head).unwrap();
            assert_eq!(head, EVENTS_HEAD.as_bytes());
            page
        };
        let told = |page: &mut TcpStream| {
            let mut said = [0; 14];
            page.read_exact(&mut said).unwrap();
            assert_eq!(&said, b"data: reload\n\n");
        };
        reload.started(1);
        let (mut before, mut early) = (page(1), page(2));
        reload.started(2);
        told(&mut before);
        early.set_nonblocking(true).unwrap();
        let none = early.read(&mut [0; 1]).unwrap_err();
        assert_eq!(none.kind(), std::io::ErrorKind::WouldBlock);
        early.set_nonblocking(false).unwrap();
        reload.started(3);
        told(&mut early);
        told(&mut page(2));
    }

    #[test]
    fn a_page_that_was_left_is_not_kept() {
        // Attack round 50: each had its descriptor until the next change, and at
        // some 250 of them no change was seen any more.
        let reload = Reload::start().unwrap();
        for _ in 0..50 {
            let mut page = TcpStream::connect(("127.0.0.1", reload.port)).unwrap();
            page.write_all(b"GET /events?build=1 HTTP/1.1\r\nhost: x\r\n\r\n")
                .unwrap();
            page.read_exact(&mut vec![0; EVENTS_HEAD.len()]).unwrap();
        }
        // The last ones may not be over yet.
        let pages = lock(&reload.state).pages.len();
        assert!(pages < 10, "{pages}");
    }

    #[test]
    fn a_source_written_again_as_it_was_is_no_change() {
        // Attack round 41: a `build.rs` that makes a header had `hex dev`
        // build without an end.
        let dir = std::env::temp_dir().join(format!("hex-dev-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| dir.join(name);
        for name in ["lib.rs", "made.h", "Native.hex"] {
            std::fs::write(file(name), "1").unwrap();
        }
        let seen = || snapshot_dev(&[], std::slice::from_ref(&dir), &[], true);
        let (first, before) = (seen(), contents(&seen()));
        assert_eq!(before.len(), 2);
        let again = |name: &str, text: &str| {
            std::fs::write(file(name), text).unwrap();
            let later = SystemTime::now() + Duration::from_secs(5);
            let written = std::fs::File::options().append(true).open(file(name));
            written.unwrap().set_modified(later).unwrap();
            let now = seen();
            assert_ne!(now, first);
            is_written_again(&first, &now, &before)
        };
        assert!(again("made.h", "1"));
        assert!(!again("made.h", "2"));
        assert!(again("made.h", "1"));
        assert!(!again("Native.hex", "1"));
        std::fs::remove_file(file("lib.rs")).unwrap();
        assert!(!is_written_again(&first, &seen(), &before));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_saved_during_a_build_is_a_change() {
        let time = |n: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(n);
        let files = |list: &[(&str, u64)]| -> Snapshot {
            (list.iter())
                .map(|(path, n)| (path.into(), (Some(time(*n)), *n)))
                .collect()
        };
        // The build begins at 2.
        let after = |before: &Snapshot, now: &Snapshot, dropped: &[PathBuf]| {
            after_build(before, now, &[PathBuf::from("note.txt")], dropped, time(2))
        };
        let before = files(&[("src/main.hex", 1), ("native/src/lib.rs", 1)]);

        // What the build writes and names is no change.
        let mut now = before.clone();
        now.extend(files(&[
            ("src/native.hex", 3),
            ("native/Cargo.lock", 3),
            ("note.txt", 1),
        ]));
        assert_eq!(after(&before, &now, &[]), now);

        // A file saved, added or removed meanwhile is, and so is one the
        // build only just named.
        for path in ["native/src/lib.rs", "src/new.hex", "note.txt"] {
            let mut saved = now.clone();
            saved.extend(files(&[(path, 3)]));
            assert_ne!(after(&before, &saved, &[]), saved, "{path}");
            // Built again, it is no more.
            assert_eq!(after(&saved, &saved, &[]), saved, "{path}");
        }
        let mut removed = now.clone();
        removed.remove(Path::new("native/src/lib.rs"));
        assert_ne!(after(&before, &removed, &[]), removed);

        // An embedded file not there yet is a change when it comes.
        let mut missing = now.clone();
        missing.insert("note.txt".into(), MISSING);
        assert_eq!(after(&before, &missing, &[]), missing);
        assert_ne!(after(&missing, &now, &[]), now);

        // One the program reads no more is none, a source too or not.
        let dropped = ["old.txt".into(), "src/main.hex".into()];
        let mut read = now.clone();
        read.extend(files(&[("old.txt", 1)]));
        assert_eq!(after(&read, &now, &dropped), now);
    }

    #[test]
    fn a_native_crate_is_seen_with_its_c_files() {
        // Attack round 40: an edit of a file that `build.rs` compiles was not
        // noticed before the next one of a Rust file.
        let dir = std::env::temp_dir().join(format!("hex-dev-c-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        let all = ["build.rs", "src/lib.rs", "src/c.c", "src/c.h"];
        for name in all.into_iter().chain(["notes.md", "target/made.c"]) {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let mut seen = Snapshot::new();
        walk(&dir, &mut seen, true, true);
        let names = all.map(|name| dir.join(name));
        assert!(names.iter().all(|name| seen.contains_key(name)), "{seen:?}");
        assert_eq!(seen.len(), names.len(), "{seen:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrations_of_a_package_are_seen() {
        // T228: a build puts them in the program.
        let dir = std::env::temp_dir().join(format!("hex-dev-sql-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("migrations/main")).unwrap();
        std::fs::write(dir.join("src/main.hex"), "let a = 1\n").unwrap();
        std::fs::write(dir.join("migrations/main/snapshot.json"), "{}").unwrap();
        let src = [dir.join("src")];
        let first = snapshot_all(&src);
        assert_eq!(first.len(), 1, "{first:?}");
        std::fs::write(dir.join("migrations/main/0001_init.sql"), "x").unwrap();
        let added = snapshot_all(&src);
        assert_eq!(added.len(), 2, "{added:?}");
        std::fs::write(dir.join("migrations/main/0001_init.sql"), "xy").unwrap();
        assert_ne!(snapshot_all(&src), added);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
