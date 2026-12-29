//! What `Flag` (`hex/Flag.hex`, D126, T140) needs from the runtime: the
//! program's name for the usage line of `--help`, and the help text a
//! `Help` error carried, so `main` can tell that error from others when it
//! returns it (`Flag.reportMain`).

use std::sync::{Mutex, OnceLock};

use crate::value::{abi, text, Own, Text};

static PROGRAM: OnceLock<String> = OnceLock::new();
static HELP: Mutex<Option<String>> = Mutex::new(None);

/// Keeps the program's name: `argv[0]` without its directory, and on
/// Windows without `.exe`.
pub fn set_program(argv0: &str) {
    let name = argv0.rsplit('/').next().unwrap_or(argv0);
    #[cfg(windows)]
    let name = {
        let name = name.rsplit('\\').next().unwrap_or(name);
        name.strip_suffix(".exe").unwrap_or(name)
    };
    let _ = PROGRAM.set(name.to_string());
}

/// `Flag.program()`.
#[abi]
pub fn hex_flag_program() -> Own<Text> {
    let name = PROGRAM.get().map_or("program", String::as_str);
    text(name)
}

/// `Flag.asked(text)`: remembers the help a `Help` error carries.
#[abi]
pub fn hex_flag_asked(text: &str) {
    *HELP.lock().unwrap_or_else(|e| e.into_inner()) = Some(text.to_string());
}

/// `Flag.pending()`: the help remembered, or "".
#[abi]
pub fn hex_flag_pending() -> Own<Text> {
    let help = HELP.lock().unwrap_or_else(|e| e.into_inner());
    text(help.as_deref().unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_name_leaves_out_its_directory() {
        set_program("./target/debug/todo-api");
        assert_eq!(PROGRAM.get().map(String::as_str), Some("todo-api"));
    }
}
