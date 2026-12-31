//! `hex dev` end to end (T54): it runs the program, rebuilds and restarts
//! it on a save, and survives a compile error. Every wait has a time limit.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Once;
use std::time::{Duration, Instant};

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

/// Kills `hex dev` when the test ends, even when it fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The lines `read` gives, sent to the receiver as they come.
fn lines(read: impl std::io::Read + Send + 'static) -> Receiver<String> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(read).lines() {
            let Ok(line) = line else { return };
            if send.send(line).is_err() {
                return;
            }
        }
    });
    receive
}

/// Waits for a line containing `text`, and returns the lines before it.
fn wait_for(lines: &Receiver<String>, text: &str) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match lines.recv_timeout(left) {
            Ok(line) if line.contains(text) => return seen,
            Ok(line) => seen.push(line),
            Err(_) => panic!("no line with {text:?} in time; saw {seen:#?}"),
        }
    }
}

fn program(message: &str) -> String {
    format!(
        "pub let main = (args: array<string>): result<unit, Error.t> => {{\n  \
         Console.log(`{message} ${{args}}`)\n  Ok()\n}}\n"
    )
}

/// A program that never ends by itself, so `hex dev` has to stop it. It
/// writes to standard error, which the runtime does not hold back.
fn forever(message: &str) -> String {
    format!(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
         Console.error(\"{message}\")\n  while true {{}}\n  Ok()\n}}\n"
    )
}

fn save(path: &Path, text: &str) {
    // A new size, so the change shows even within one tick of the clock.
    std::fs::write(path, text).unwrap();
}

#[test]
fn rebuilds_and_restarts_on_save() {
    runtime();
    let dir = std::env::temp_dir().join(format!("hex-dev-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("app.hex");
    save(&file, &program("first"));

    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["dev", "app.hex", "--", "--port", "8080"])
        .current_dir(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("hex runs");
    let stdout = lines(child.stdout.take().unwrap());
    let stderr = lines(child.stderr.take().unwrap());
    let _running = Running(child);

    wait_for(&stdout, r#"first ["--port", "8080"]"#);
    wait_for(&stderr, "exited with status 0");

    save(&file, &forever("running forever"));
    wait_for(&stderr, "change detected");
    wait_for(&stderr, "running forever");

    save(&file, &program("second, longer"));
    wait_for(&stderr, "change detected");
    wait_for(&stdout, r#"second, longer ["--port", "8080"]"#);

    // A compile error is shown, and `hex dev` goes on.
    save(&file, "pub let main = (args: array<string>) => nope\n");
    let errors = wait_for(&stderr, "the build failed");
    assert!(
        errors
            .iter()
            .any(|l| l.contains("cannot find value `nope`")),
        "{errors:#?}"
    );
    save(&file, &program("third"));
    wait_for(&stdout, "third");

    // Nothing is built into the working directory.
    assert!(!dir.join("app").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A server with a page and a fragment, on `port`, that says `message`.
fn web(message: &str, port: u16) -> String {
    format!(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
         let page = Html.html([], [\n    \
         Html.head([], [Html.title([], [Html.text(\"t\")])]),\n    \
         Html.body([], [Html.p([], [Html.text(\"{message}\")])]),\n  ])\n  \
         let app = Http.router()\n    \
         ->Http.get(\"/\", _ => Ok(Http.html(page)))\n    \
         ->Http.get(\"/part\", _ => Ok(Http.html(Html.p([], [Html.text(\"{message}\")]))))\n  \
         Console.error(\"serving\")\n  \
         try Http.serve(app, ~port={port})->Error.context(\"serve\")\n  Ok()\n}}\n"
    )
}

/// A port no one listens on now, for the server of a test, which binds it
/// only once it is built. The system hands out ports from 32768 (Linux) or
/// 49152 (macOS) when asked for any, as `hex dev` does for its reload
/// server, so one from there could be taken by then: this is from below,
/// and each call gives another.
fn free_port() -> u16 {
    use std::sync::atomic::{AtomicU32, Ordering};
    const FIRST: u32 = 20_000;
    const COUNT: u32 = 12_000;
    static NEXT: AtomicU32 = AtomicU32::new(0);
    for _ in 0..COUNT {
        // Another process that runs these tests starts somewhere else.
        let at = std::process::id().wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed));
        let port = (FIRST + at % COUNT) as u16;
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
    panic!("no free port from {FIRST} on");
}

/// What `GET path` on `port` answers, head and body, once the server is
/// up (it is tried for up to a minute).
fn get(port: u16, path: &str) -> String {
    use std::io::{Read, Write};
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", port)) {
            let request = format!("GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n");
            if stream.write_all(request.as_bytes()).is_ok() {
                let mut answer = Vec::new();
                if stream.read_to_end(&mut answer).is_ok() && !answer.is_empty() {
                    return String::from_utf8_lossy(&answer).into_owned();
                }
            }
        }
        assert!(Instant::now() < deadline, "nothing answers on port {port}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The address of the event stream, from the page: `"http://...",`.
fn events_address(page: &str) -> String {
    let start = page
        .find("new EventSource(\"")
        .expect("the script is there")
        + 17;
    let end = page[start..].find('"').unwrap() + start;
    page[start..end].to_string()
}

/// A connection to the event stream: its answer's head has been read.
fn listen(address: &str) -> std::net::TcpStream {
    use std::io::{Read, Write};
    let rest = address.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut stream = std::net::TcpStream::connect(host).unwrap();
    write!(stream, "GET /{path} HTTP/1.1\r\nhost: {host}\r\n\r\n").unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut head = String::new();
    let mut byte = [0u8; 1];
    while !head.ends_with("retry: 150\n\n") {
        stream.read_exact(&mut byte).expect("the head arrives");
        head.push(byte[0] as char);
    }
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
    assert!(head.contains("content-type: text/event-stream"), "{head}");
    assert!(head.contains("access-control-allow-origin: *"), "{head}");
    stream
}

/// Whether `stream` gives `data: reload` within `wait`. A read that comes
/// back early without data (a timeout or a signal, as under an emulator
/// with a busy machine) is tried again until `wait` is over; a closed
/// stream or another error says why on standard error.
fn reloads(stream: &mut std::net::TcpStream, wait: Duration) -> bool {
    use std::io::{ErrorKind, Read};
    let mut got = String::new();
    let mut buffer = [0u8; 64];
    let deadline = Instant::now() + wait;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        stream.set_read_timeout(Some(left)).unwrap();
        match stream.read(&mut buffer) {
            Ok(0) => {
                eprintln!("reloads: the stream closed; got {got:?}");
                return false;
            }
            Ok(n) => {
                got.push_str(&String::from_utf8_lossy(&buffer[..n]));
                if got.contains("data: reload\n\n") {
                    return true;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(e) => {
                eprintln!("reloads: {e}; got {got:?}");
                return false;
            }
        }
    }
}

#[test]
fn pages_reload_after_a_rebuild() {
    // T178 (D196): the program is given the stream's address, its pages
    // carry the script, and a save makes the stream say `reload`.
    runtime();
    let dir = std::env::temp_dir().join(format!("hex-dev-reload-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("app.hex");
    let port = free_port();
    save(&file, &web("first text", port));

    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["dev", "app.hex"])
        .current_dir(&dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("hex runs");
    let stderr = lines(child.stderr.take().unwrap());
    let _stdout = lines(child.stdout.take().unwrap());
    let _running = Running(child);
    let built = wait_for(&stderr, "serving");
    let first_build = built
        .iter()
        .find(|l| l.contains("hex dev: built in"))
        .expect("the build time is said");
    eprintln!("first build: {first_build}");

    // The page has the script, as the last thing in `body`.
    let page = get(port, "/");
    assert!(page.contains("first text"), "{page}");
    let script = page.find("<script>").expect("the script is in the page");
    assert!(
        page.find("first text").unwrap() < script && script < page.find("</body>").unwrap(),
        "{page}"
    );
    assert!(page.contains("</script></body></html>"), "{page}");
    let address = events_address(&page);
    assert!(
        address.starts_with("http://127.0.0.1:") && address.ends_with("/events?build=1"),
        "{address}"
    );
    // A fragment is not a page: no script.
    let part = get(port, "/part");
    assert!(
        part.contains("first text") && !part.contains("EventSource"),
        "{part}"
    );

    // This page is current: nothing is said until the next program runs.
    let mut current = listen(&address);
    assert!(!reloads(&mut current, Duration::from_millis(500)));

    let saved = Instant::now();
    save(&file, &web("second text", port));
    assert!(reloads(&mut current, Duration::from_secs(60)), "no reload");
    let told = saved.elapsed();
    let rebuilt = wait_for(&stderr, "serving");
    let line = rebuilt.iter().find(|l| l.contains("hex dev: built in"));
    eprintln!("rebuild: {line:?}, save to reload: {told:?}");

    // The page that comes next is the new program's, with the next number.
    let page = get(port, "/");
    assert!(page.contains("second text"), "{page}");
    assert!(events_address(&page).ends_with("/events?build=2"), "{page}");
    // A page of the first program that connects late is told at once.
    let mut late = listen(&address);
    assert!(reloads(&mut late, Duration::from_secs(10)));
    // The new page's stream is quiet, and the endpoint is only for events.
    let mut next = listen(&events_address(&page));
    assert!(!reloads(&mut next, Duration::from_millis(300)));
    let other = {
        use std::io::{Read, Write};
        let host = address
            .strip_prefix("http://")
            .and_then(|r| r.split('/').next())
            .unwrap();
        let mut stream = std::net::TcpStream::connect(host).unwrap();
        stream
            .write_all(b"GET /other HTTP/1.1\r\nhost: x\r\n\r\n")
            .unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    };
    assert!(other.starts_with("HTTP/1.1 404"), "{other}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn programs_not_run_by_hex_dev_have_no_script() {
    // T178: `hex build` and `--release` put nothing in a page, and have no
    // endpoint; the variable `hex dev` sets is what asks for the script.
    runtime();
    let dir = std::env::temp_dir().join(format!("hex-dev-plain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut flags: Vec<(&str, &[&str])> = vec![("debug", &[])];
    if cfg!(feature = "llvm") {
        flags.push(("release", &["--release"]));
    }
    for (name, flags) in flags {
        let port = free_port();
        let file = dir.join(format!("{name}.hex"));
        save(&file, &web("plain text", port));
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .args(flags)
            .arg(&file)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        let mut child = Command::new(dir.join(name))
            .env_remove("HEX_DEV_RELOAD")
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let page = get(port, "/");
        assert!(page.contains("plain text"), "{name}: {page}");
        assert!(
            !page.contains("<script") && !page.contains("EventSource"),
            "{name}: {page}"
        );
        let _ = child.kill();
        let _ = child.wait();
        // With the variable set by hand, a build that was run by hand
        // adds the script: it is the variable that asks, not the build.
        if name == "debug" {
            let port = free_port();
            save(&file, &web("asked text", port));
            let again = Command::new(env!("CARGO_BIN_EXE_hex"))
                .arg("build")
                .arg(&file)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(again.status.success());
            let mut child = Command::new(dir.join(name))
                .env(
                    "HEX_DEV_RELOAD",
                    "http://127.0.0.1:1/events?build=\"</script>",
                )
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let page = get(port, "/");
            let _ = child.kill();
            let _ = child.wait();
            // The text of the address cannot end the script.
            assert!(page.contains("EventSource"), "{page}");
            assert_eq!(page.matches("</script>").count(), 1, "{page}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
fn alive(pid: i32) -> bool {
    // In a container nobody may wait for a process that has ended, which
    // then stays as a zombie: `Z`.
    let state = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    let state = String::from_utf8(state.stdout).unwrap();
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

/// Starts `hex dev` on a program that never ends, sends `hex dev` `signal`,
/// and checks that the program and its folder are gone in time.
#[cfg(unix)]
fn ends_with_hex_dev(name: &str, signal: i32) {
    runtime();
    let dir = std::env::temp_dir().join(format!("hex-dev-end-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tmp")).unwrap();
    let file = dir.join("app.hex");
    save(&file, &forever("started"));
    let mut dev = Running(
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("dev")
            .arg(&file)
            // Where `hex dev` puts the binary, so the test can look there.
            .env("TMPDIR", dir.join("tmp"))
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let errors = lines(dev.0.stderr.take().unwrap());
    wait_for(&errors, "started");
    let found = Command::new("pgrep")
        .args(["-P", &dev.0.id().to_string(), "-f", "hex-dev-[^/]*/app$"])
        // Elsewhere an argument of any process that is not UTF-8 ends it.
        .env("LC_ALL", "C")
        .output()
        .expect("pgrep runs");
    let found = String::from_utf8(found.stdout).unwrap();
    let pid: i32 = found.trim().parse().expect("one program runs");
    assert!(alive(pid));
    // SAFETY: the process is this test's child, not yet waited for.
    assert_eq!(unsafe { libc::kill(dev.0.id() as i32, signal) }, 0);
    dev.0.wait().unwrap();
    let left = || {
        std::fs::read_dir(dir.join("tmp"))
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("hex-dev")
            })
            .count()
    };
    let start = Instant::now();
    while alive(pid) || left() > 0 {
        if start.elapsed() > Duration::from_secs(20) {
            let (running, left) = (alive(pid), left());
            // SAFETY: the program this test started.
            unsafe { libc::kill(pid, libc::SIGKILL) };
            panic!("{name}: the program runs: {running}, folders left: {left}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_killed_hex_dev_leaves_no_program() {
    ends_with_hex_dev("kill", libc::SIGKILL);
}

#[cfg(unix)]
#[test]
fn a_terminated_hex_dev_leaves_no_program() {
    ends_with_hex_dev("term", libc::SIGTERM);
}
