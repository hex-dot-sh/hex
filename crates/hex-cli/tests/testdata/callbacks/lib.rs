use std::cell::RefCell;
use std::sync::Mutex;

use hex_ffi::{export, record, Callback};

#[record]
pub struct Event {
    pub name: String,
    pub at: i64,
}

static KEPT: Mutex<Vec<Callback<String>>> = Mutex::new(Vec::new());

thread_local! {
    static HERE: RefCell<i64> = const { RefCell::new(0) };
}

#[export]
pub fn on_ring(each: Callback<String>) {
    KEPT.lock().unwrap().push(each);
}

#[export]
pub fn ring(name: &str) -> i64 {
    let kept = std::mem::take(&mut *KEPT.lock().unwrap());
    for each in &kept {
        each.call(name.to_string());
    }
    let count = kept.len() as i64;
    KEPT.lock().unwrap().extend(kept);
    count
}

/// Whether the task is on the thread it was on after each call.
#[export]
pub fn stays(each: Callback<i64>, times: i64) -> bool {
    let thread = std::thread::current().id();
    HERE.with(|here| {
        let mut here = here.borrow_mut();
        (0..times).all(|n| {
            each.call(n);
            *here += 1;
            thread == std::thread::current().id()
        })
    })
}

#[export]
pub fn every_kind(
    a: Callback<f64>,
    b: Callback<i128>,
    c: Callback<bool>,
    d: Callback<Event>,
    e: Callback<Vec<Option<u8>>>,
) {
    a.call(1.5);
    b.call(i128::MIN);
    c.call(true);
    d.call(Event {
        name: "door".to_string(),
        at: 7,
    });
    e.call(vec![Some(1), None]);
}

#[export]
pub fn forget_all() {
    KEPT.lock().unwrap().clear();
}

#[export]
pub fn caught(each: Callback<bool>) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| each.call(true))).is_err()
}

#[export(blocking)]
pub fn too_far(each: Callback<bool>) {
    each.call(true);
}
