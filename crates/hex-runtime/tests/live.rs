//! Live objects are counted only when asked (T195): the count is what
//! `HEX_LEAK_CHECK` reports, and a program run without it pays nothing
//! for it. This file is one test, in a process of its own, because the
//! count is turned on once and for the whole process.

use hex_runtime::entry::finish;
use hex_runtime::object::{
    count_live_objects, hex_alloc, hex_dec, live_objects, Header, HEADER_SIZE,
};

fn object() -> *mut Header {
    // SAFETY: a header alone, with nothing to drop.
    unsafe { hex_alloc(HEADER_SIZE as u64, None) }
}

struct Handle(*mut Header);
// SAFETY: the test hands each object to one thread.
unsafe impl Send for Handle {}

#[test]
fn live_objects_are_counted_once_asked() {
    // Not asked yet: objects come and go without being counted, and the
    // leak check has nothing to report.
    let before = object();
    assert_eq!(live_objects(), 0);
    unsafe { hex_dec(before) };
    assert_eq!(live_objects(), 0);

    count_live_objects();
    let made: Vec<Handle> = (0..3).map(|_| Handle(object())).collect();
    assert_eq!(live_objects(), 3);

    // One freed by another thread than made it is counted out all the same.
    let mut made = made.into_iter();
    let first = made.next().unwrap();
    std::thread::spawn(move || {
        let first = first;
        unsafe { hex_dec(first.0) }
    })
    .join()
    .unwrap();
    assert_eq!(live_objects(), 2);

    // Two are left: the leak check says so, and turns a status of 0
    // into 1; without the check the status stands.
    assert_eq!(finish(0, false), 0);
    assert_eq!(finish(0, true), 1);
    assert_eq!(finish(7, true), 7);

    for left in made {
        unsafe { hex_dec(left.0) };
    }
    assert_eq!(live_objects(), 0);
    assert_eq!(finish(0, true), 0);
}
