//! What `Flag` (`hex/Flag.hex`, D126, T140) needs from the runtime: the
//! program's name for the usage line of `--help`, and the help text a
//! `Help` error carried, so `main` can tell that error from others when it
//! returns it (`Flag.reportMain`).

use std::sync::{Mutex, OnceLock};

use crate::object::Header;
use crate::string::string_of;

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
#[no_mangle]
pub extern "C" fn hex_flag_program() -> *mut Header {
    let name = PROGRAM.get().map_or("program", String::as_str);
    string_of(name.as_bytes())
}

/// `Flag.asked(text)`: remembers the help a `Help` error carries.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_flag_asked(text: *const Header) {
    let text = String::from_utf8_lossy(unsafe { crate::string::bytes(&text) }).into_owned();
    *HELP.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
}

/// `Flag.pending()`: the help remembered, or "".
#[no_mangle]
pub extern "C" fn hex_flag_pending() -> *mut Header {
    let help = HELP.lock().unwrap_or_else(|e| e.into_inner());
    string_of(help.as_deref().unwrap_or("").as_bytes())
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
