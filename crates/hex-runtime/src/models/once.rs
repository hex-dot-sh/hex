//! A value two tasks compute at once (D425).

use super::*;
use crate::object::{hex_alloc, hex_inc, HEADER_SIZE};
use crate::sync::{model, objects};

/// The value of slot `id`, as compiled code asks for it.
fn value(id: i64) -> usize {
    if !hex_once_ready(id) {
        // SAFETY: a new object, which this takes over.
        return unsafe {
            let new = hex_alloc(HEADER_SIZE as u64, None);
            objects::changed(new as usize);
            hex_once_put(id, new)
        } as usize;
    }
    let value = hex_once_get(id);
    // SAFETY: an object of the slot.
    unsafe { hex_inc(value) };
    value as usize
}

#[test]
fn two_tasks_get_the_same_value() {
    model(None, || {
        // The chunk is there: what makes it would order the value, too.
        value(0);
        let other = loom::thread::spawn(|| value(1));
        let mine = value(1);
        assert_eq!(other.join().unwrap(), mine);
        assert_eq!(value(1), mine);
        crate::object::release_immortals();
    });
}

/// Two slots of one chunk, which both threads make.
#[test]
fn a_chunk_made_twice_loses_no_value() {
    model(None, || {
        let other = loom::thread::spawn(|| value(0));
        let mine = value(1);
        let first = other.join().unwrap();
        assert_ne!(first, mine);
        assert_eq!((value(0), value(1)), (first, mine));
        crate::object::release_immortals();
    });
}
