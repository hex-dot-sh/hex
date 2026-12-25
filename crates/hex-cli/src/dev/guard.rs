//! What ends the program of a `hex dev` that is gone. `hex dev` can be
//! killed, or closed with its terminal, without a chance to stop the program
//! it runs, which then went on by itself: a server kept its port, and a loop
//! its core.
//!
//! So `hex dev` starts a second `hex`, the guard, and holds one end of a pipe
//! to it, over which it says which program runs. However `hex dev` ends, the
//! system closes that pipe; the guard then stops the program and removes the
//! folder it was built in.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

/// The command of the guard. It is `hex dev`'s own, and in no help.
pub const COMMAND: &str = "dev-guard";
/// The folder `hex dev` builds in, for the guard.
const FOLDER: &str = "HEX_DEV_GUARD";

pub struct Guard(Child);

impl Guard {
    /// Starts the guard of the folder `out`. `None` when it cannot start:
    /// `hex dev` works without it.
    pub fn start(out: &Path) -> Option<Guard> {
        let mut command = Command::new(std::env::current_exe().ok()?);
        command
            .arg(COMMAND)
            .env(FOLDER, out)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Ctrl-C is for `hex dev` and the program, not for the guard.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        command.spawn().ok().map(Guard)
    }

    /// The program that runs from now on, or `None` once it has ended.
    pub fn watch(&mut self, program: Option<u32>) {
        if let Some(pipe) = &mut self.0.stdin {
            let _ = writeln!(pipe, "{}", program.unwrap_or(0));
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        // `wait` closes the pipe first, which ends the guard.
        let _ = self.0.wait();
    }
}

/// `hex dev-guard`: `None` when it is not `hex dev` that runs it.
pub fn run() -> Option<ExitCode> {
    let out = PathBuf::from(std::env::var_os(FOLDER)?);
    let mut program = 0;
    for line in BufReader::new(std::io::stdin()).lines() {
        let Ok(line) = line else { break };
        program = line.parse().unwrap_or(0);
    }
    if program > 0 {
        stop(program);
    }
    let _ = std::fs::remove_dir_all(&out);
    Some(ExitCode::SUCCESS)
}

/// Stops the process `pid`. Ctrl-C reached it too, so it has a moment to end
/// by itself; then it is asked, and then killed.
#[cfg(unix)]
fn stop(pid: i32) {
    let ends_within = |time: Duration| {
        let start = Instant::now();
        // SAFETY: signal 0 only asks whether the process is there.
        while unsafe { libc::kill(pid, 0) } == 0 {
            if start.elapsed() >= time {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    };
    for (time, signal) in [
        (Duration::from_millis(500), libc::SIGTERM),
        (Duration::from_secs(2), libc::SIGKILL),
    ] {
        if ends_within(time) {
            return;
        }
        // SAFETY: a signal to the program `hex dev` started, still running.
        unsafe { libc::kill(pid, signal) };
    }
}

#[cfg(not(unix))]
fn stop(_pid: i32) {}
