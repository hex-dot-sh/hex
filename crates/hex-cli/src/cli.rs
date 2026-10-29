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
