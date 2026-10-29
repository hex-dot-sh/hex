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
