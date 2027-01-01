//! The monitor's rest (D486).

use std::sync::Arc;

use super::*;
use crate::sync::atomic::AtomicUsize;
use crate::sync::model;

/// A worker gets something to do as the monitor is about to rest: the monitor
/// sees it, or is woken. It rested for a second instead, and the task in the
/// slot of a busy worker waited for as long.
#[test]
fn what_comes_as_the_monitor_goes_to_rest_is_seen() {
    model(None, || {
        let looks = Arc::new(Looks::new());
        let slot = Arc::new(AtomicUsize::new(0));
        let worker = {
            let (looks, slot) = (looks.clone(), slot.clone());
            loom::thread::spawn(move || {
                slot.swap(1, Ordering::SeqCst);
                looks.end_rest();
            })
        };
        let waits = || slot.load(Ordering::SeqCst) == 1;
        while !waits() {
            looks.rest(waits);
        }
        worker.join().unwrap();
    });
}
