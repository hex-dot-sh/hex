use std::cell::RefCell;

use hex_ffi::{export, record, Bytes, Callback};

#[record]
pub struct Event {
    pub name: String,
    pub times: i64,
    pub tags: Vec<String>,
    pub loud: bool,
}

#[link(wasm_import_module = "bells")]
extern "C" {
    fn show_text(address: *const u8, length: usize);
    fn read_event(address: *mut u8);
}

thread_local! {
    static LISTENER: RefCell<Option<Callback<Event>>> = const { RefCell::new(None) };
}

#[export]
pub fn show(text: &str) {
    unsafe { show_text(text.as_ptr(), text.len()) }
}

/// Calls `listener` with the next event.
#[export]
pub fn on_event(listener: Callback<Event>) {
    LISTENER.set(Some(listener));
}

/// The page has an event of `length` bytes: a name, then its tags.
#[no_mangle]
pub extern "C" fn bells_event(length: usize, times: i32) {
    let mut text = vec![0; length];
    unsafe { read_event(text.as_mut_ptr()) };
    let text = String::from_utf8(text).expect("the page sends UTF-8");
    let mut words = text.split(' ').map(str::to_string);
    if let Some(listener) = LISTENER.take() {
        listener.call(Event {
            name: words.next().unwrap_or_default(),
            times: times.into(),
            tags: words.collect(),
            loud: times > 1,
        });
    }
}

/// Not in the program: not named after the crate.
#[no_mangle]
pub extern "C" fn other_entry() {}

#[export]
pub fn every_kind(
    a: Callback<f64>,
    b: Callback<i128>,
    c: Callback<bool>,
    d: Callback<Vec<Option<u8>>>,
) {
    a.call(1.5);
    b.call(i128::MIN);
    c.call(true);
    d.call(vec![Some(1), None]);
}

#[export]
pub fn twice(bytes: &[u8]) -> Bytes {
    [bytes, bytes].concat().into()
}

#[export(blocking)]
pub fn join(words: Vec<String>) -> String {
    words.join(" and ")
}
