//! Reference counts on two threads (D425).

use super::*;
use crate::sync::{model, objects};

/// An object that goes to another thread.
#[derive(Clone, Copy)]
struct Sent(*mut Header);

// SAFETY: it is shared first.
unsafe impl Send for Sent {}

impl Sent {
    fn get(self) -> *mut Header {
        self.0
    }
}

/// Drops the object in the field of this one.
unsafe extern "C" fn drop_field(object: *mut Header, mode: u64) {
    let field = *payload(object).cast::<*mut Header>();
    if mode == SHARE {
        hex_share(field);
    } else {
        hex_dec(field);
    }
}

/// An object that holds another.
unsafe fn holder() -> *mut Header {
    let object = hex_alloc(HEADER_SIZE as u64 + 8, Some(drop_field));
    let field = hex_alloc(HEADER_SIZE as u64, None);
    payload(object).cast::<*mut Header>().write(field);
    objects::changed(object as usize);
    objects::changed(field as usize);
    object
}

/// Each thread uses the object, then lets it go: the last one frees it,
/// after the other's use.
#[test]
fn the_last_of_two_threads_frees_it() {
    model(None, || {
        // SAFETY: live objects, a reference for each thread.
        unsafe {
            let object = Sent(holder());
            hex_share(object.get());
            hex_inc(object.get());
            let other = loom::thread::spawn(move || {
                hex_inc(object.get());
                hex_dec(object.get());
                hex_dec(object.get());
            });
            hex_dec(object.get());
            other.join().unwrap();
        }
        assert_eq!(objects::live(), 0);
    });
}

/// The owner changes the object once the other thread let it go, and
/// counts it without atomics from then on.
#[test]
fn an_object_let_go_by_the_others_is_changed_in_place() {
    model(None, || {
        // SAFETY: as above.
        unsafe {
            let object = Sent(holder());
            hex_share(object.get());
            hex_inc(object.get());
            let other = loom::thread::spawn(move || {
                // A use, then the end of it.
                assert!(is_shared(object.get()));
                hex_dec(object.get());
            });
            if hex_is_unique(object.get()) {
                objects::changed(object.get() as usize);
                hex_inc(object.get());
                hex_dec(object.get());
                // To another thread again.
                hex_share(object.get());
            }
            other.join().unwrap();
            hex_dec(object.get());
        }
        assert_eq!(objects::live(), 0);
    });
}

/// Two threads that hold the object's field each on their own.
#[test]
fn what_a_shared_object_holds_is_shared() {
    model(None, || {
        // SAFETY: as above; the field is live while its holder is.
        unsafe {
            let object = Sent(holder());
            hex_share(object.get());
            let field = Sent(*payload(object.get()).cast::<*mut Header>());
            hex_inc(field.get());
            let other = loom::thread::spawn(move || hex_dec(field.get()));
            hex_dec(object.get());
            other.join().unwrap();
        }
        assert_eq!(objects::live(), 0);
    });
}
