//! Between the program and the page: changes go out through `web/rows.js`,
//! and events come in through `rows_event`.

use std::cell::RefCell;

use hex_ffi::{export, record, Callback};

/// What happened to the element `target`, and the text in it.
#[record]
pub struct Event {
    pub target: String,
    pub value: String,
}

#[link(wasm_import_module = "rows")]
extern "C" {
    fn set_text(path: *const u8, path_length: usize, text: *const u8, length: usize);
    fn set_html(path: *const u8, path_length: usize, html: *const u8, length: usize);
    fn read_event(address: *mut u8);
}

thread_local! {
    static LISTENER: RefCell<Option<Callback<Event>>> = const { RefCell::new(None) };
}

/// Changes the text at `path`: the number of each child on the way to it.
#[export]
pub fn show_text(path: &str, text: &str) {
    unsafe { set_text(path.as_ptr(), path.len(), text.as_ptr(), text.len()) }
}

/// Puts `html` in the place of what is at `path`.
#[export]
pub fn show_html(path: &str, html: &str) {
    unsafe { set_html(path.as_ptr(), path.len(), html.as_ptr(), html.len()) }
}

/// Calls `listener` with the next event, once.
#[export]
pub fn next_event(listener: Callback<Event>) {
    LISTENER.set(Some(listener));
}

/// The page has an event: `target` bytes of its name, then its text, `length`
/// bytes together.
#[no_mangle]
pub extern "C" fn rows_event(target: usize, length: usize) {
    let mut bytes = vec![0; length];
    unsafe { read_event(bytes.as_mut_ptr()) };
    let mut name = String::from_utf8(bytes).expect("the page sends UTF-8");
    let value = name.split_off(target);
    if let Some(listener) = LISTENER.take() {
        listener.call(Event {
            target: name,
            value,
        });
    }
}
