//! What every command shares: exit statuses, help and command-line errors
//! (T55).

use std::process::ExitCode;

/// Errors in the program, or a build or format that could not be done.
pub const FAILED: u8 = 1;
/// A wrong command line.
pub const USAGE: u8 = 2;

/// Whether `args`, up to a `--`, ask for help.
pub fn wants_help(args: &[String]) -> bool {
    args.iter()
        .take_while(|a| *a != "--")
        .any(|a| a == "--help" || a == "-h")
}

/// Prints `help` for a command that was asked for it.
pub fn help(help: &str) -> ExitCode {
    print!("{help}");
    ExitCode::SUCCESS
}

/// Reports a wrong command line for `command`, with its usage line.
pub fn usage_error(command: &str, message: &str, usage: &str) -> ExitCode {
    eprintln!("hex {command}: {message}");
    eprintln!("usage: {usage}");
    eprintln!("run `hex {command} --help` for more");
    ExitCode::from(USAGE)
}

/// What went wrong with a file, without Rust's `(os error 2)`.
pub fn io_text(e: &std::io::Error) -> String {
    let text = e.to_string();
    match text.find(" (os error") {
        Some(end) => text[..end].to_string(),
        None => text,
    }
}

/// A directory of `hex`'s own under the system's temporary directory
/// (R12): a random name, made only by this process (it fails if the name
/// exists), readable by its owner alone, and removed with what is in it
/// when this is dropped. A name others can guess, made with
/// `create_dir_all`, would let another user of the machine make it first
/// and swap the binary in it before it runs.
pub struct TempDir(std::path::PathBuf);

impl TempDir {
    pub fn new(prefix: &str) -> std::io::Result<TempDir> {
        let base = std::env::temp_dir();
        let mut last = None;
        for _ in 0..16 {
            let path = base.join(format!("{prefix}-{}-{:016x}", std::process::id(), random()));
            match create_private(&path) {
                Ok(()) => return Ok(TempDir(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
                Err(e) => return Err(e),
            }
        }
        Err(last.unwrap_or_else(|| std::io::Error::other("no free name")))
    }

    pub fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Makes the directory `path`, for its owner alone; an error if it exists.
fn create_private(path: &std::path::Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// A number no other process can foresee: std's random hash keys, mixed
/// with the time.
fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_directories_are_private_and_new() {
        let a = TempDir::new("hex-cli-test").unwrap();
        let b = TempDir::new("hex-cli-test").unwrap();
        assert_ne!(a.path(), b.path());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(a.path()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        // A directory that is there already is not taken.
        let taken = a.path().join("taken");
        std::fs::create_dir(&taken).unwrap();
        let again = create_private(&taken).unwrap_err();
        assert_eq!(again.kind(), std::io::ErrorKind::AlreadyExists);
        let kept = a.path().to_path_buf();
        drop(a);
        assert!(!kept.exists());
    }
}
