//! Objects that go back to the pool of another thread (D425, D521). Objects
//! of a model are blocks of their own, so these use the slabs themselves.

use super::*;
use crate::sync::model;

/// What goes to another thread.
struct Sent(*mut Pool, Vec<*mut u8>);

// SAFETY: the pool's remote list is all that the other thread uses of it,
// and it has the objects alone.
unsafe impl Send for Sent {}

fn pool() -> *mut Pool {
    Box::into_raw(Box::new(Pool::new(false)))
}

/// The objects in use of the pool's slabs, as they count them; the pool and
/// its slabs are gone then.
unsafe fn in_use(pool: *mut Pool) -> u32 {
    trim(pool);
    let mut count = 0;
    for class in 0..CLASSES {
        let mut slab = (*pool).slabs[class];
        while !slab.is_null() {
            count += (*slab).used;
            slab = (*slab).next;
        }
    }
    drop(Box::from_raw(pool));
    count
}

/// Two threads give objects back while their pool's thread takes them: none
/// is lost, and none comes twice.
#[test]
fn what_others_free_comes_back_once() {
    model(3, || {
        let own = pool();
        // SAFETY: each object is given back once, by who has it.
        unsafe {
            let mut made: Vec<_> = (0..3).map(|_| take_from(own, 48)).collect();
            // Of another slab.
            made.push(take_from(own, 64));
            let parts = [made.split_off(2), made];
            let threads = parts.map(|part| {
                let sent = Sent(own, part);
                loom::thread::spawn(move || {
                    let Sent(_, part) = { sent };
                    let mine = pool();
                    for object in part {
                        give_to(mine, object);
                    }
                    send_leaving(mine);
                    drop(Box::from_raw(mine));
                })
            });
            collect(own);
            for thread in threads {
                thread.join().unwrap();
            }
            assert_eq!(in_use(own), 0);
        }
    });
}
