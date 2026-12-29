//! The generated C entry, linked the way a user's crate is.

use std::sync::atomic::{AtomicUsize, Ordering};

use hex_ffi::{export, opaque, record, release, variant, Bytes, HexValue};

#[export]
pub fn slugify(title: String) -> String {
    title.to_lowercase()
}

#[export]
pub fn resize_image(bytes: Vec<u8>, width: u32) -> Result<Vec<u8>, String> {
    if width == 0 {
        Err(String::from("width must be positive"))
    } else {
        Ok(bytes)
    }
}

#[export]
pub fn length(title: &str) -> i64 {
    title.len() as i64
}

#[export]
pub fn sum_bytes(data: &[u8]) -> i64 {
    data.iter().map(|byte| *byte as i64).sum()
}

#[export]
pub fn echo_bytes(data: &[u8]) -> Bytes {
    Bytes::from(data.to_vec())
}

#[test]
fn exported_entries_copy_and_do_not_leak() {
    let _lock = hex_ffi_test_lock();
    let before = hex_runtime::object::live_objects();

    let title = String::from("Hello").into_abi();
    let out = unsafe { hex_export_hex_ffi_slugify(title) };
    let text = unsafe { String::from_abi(out) };
    unsafe {
        release(title);
        release(out);
    }
    assert_eq!(text, "hello");
    assert_eq!(slugify(String::from("AB")), "ab");

    let bytes = vec![1u8, 2, 3].into_abi();
    let denied = unsafe { hex_export_hex_ffi_resizeImage(bytes, 0) };
    let error = unsafe { Result::<Vec<u8>, String>::from_abi(denied) };
    unsafe { release(denied) };
    assert_eq!(error, Err(String::from("width must be positive")));
    let resized = unsafe { hex_export_hex_ffi_resizeImage(bytes, 2) };
    let image = unsafe { Result::<Vec<u8>, String>::from_abi(resized) };
    unsafe {
        release(resized);
        release(bytes);
    }
    assert_eq!(image, Ok(vec![1, 2, 3]));

    let word = String::from("héllo").into_abi();
    let len = unsafe { hex_export_hex_ffi_length(word) };
    unsafe { release(word) };
    assert_eq!(len, 6);

    let mut raw = vec![1u8, 2, 3];
    let ptr = raw.as_mut_ptr();
    let buffer = Bytes::from(raw).into_abi();
    assert_eq!(unsafe { hex_ffi::bytes_of(&buffer) }.as_ptr(), ptr);
    let during = hex_runtime::object::live_objects();
    let sum = unsafe { hex_export_hex_ffi_sumBytes(buffer) };
    assert_eq!(sum, 6);
    // Borrowing `&[u8]` does not allocate another object.
    assert_eq!(hex_runtime::object::live_objects(), during);
    let echoed = unsafe { hex_export_hex_ffi_echoBytes(buffer) };
    let echoed_bytes = unsafe { Bytes::from_abi(echoed) };
    assert_eq!(echoed_bytes.as_slice(), &[1, 2, 3]);
    unsafe {
        release(echoed);
        release(buffer);
    }
    assert_eq!(hex_runtime::object::live_objects(), before);
}

#[record]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[record]
pub struct Named {
    pub name: String,
}

#[variant]
pub enum Shape {
    Circle(f64),
    Square(f64),
}

#[opaque]
pub struct Ticket {
    label: String,
}

static DROPS: AtomicUsize = AtomicUsize::new(0);

impl Drop for Ticket {
    fn drop(&mut self) {
        let _ = self.label.len();
        DROPS.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn records_variants_and_opaque_round_trip_without_leaks() {
    let _lock = hex_ffi_test_lock();
    let before = hex_runtime::object::live_objects();
    let point = Point { x: 3.0, y: -0.0 }.into_abi();
    let back = unsafe { Point::from_abi(point) };
    unsafe { release(point) };
    assert_eq!(back.x.to_bits(), 3.0f64.to_bits());
    assert_eq!(back.y.to_bits(), (-0.0f64).to_bits());

    let named = Named {
        name: String::from("ada"),
    }
    .into_abi();
    let back = unsafe { Named::from_abi(named) };
    unsafe { release(named) };
    assert_eq!(back.name, "ada");

    let circle = Shape::Circle(2.5).into_abi();
    assert_eq!(unsafe { hex_ffi::tag_of(circle) }, 0);
    let back = unsafe { Shape::from_abi(circle) };
    unsafe { release(circle) };
    assert!(matches!(back, Shape::Circle(r) if r == 2.5));
    let square = Shape::Square(4.0).into_abi();
    assert_eq!(unsafe { hex_ffi::tag_of(square) }, 1);
    unsafe { release(square) };

    let drops = DROPS.load(Ordering::Relaxed);
    let ticket = Ticket {
        label: String::from("cat"),
    }
    .into_abi();
    assert_eq!(DROPS.load(Ordering::Relaxed), drops);
    unsafe { release(ticket) };
    assert_eq!(DROPS.load(Ordering::Relaxed), drops + 1);
    assert_eq!(hex_runtime::object::live_objects(), before);
}

fn hex_ffi_test_lock() -> std::sync::MutexGuard<'static, ()> {
    // The unit tests lock the same process-global counter. This test crate
    // is its own process, so its own lock is enough.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // Live objects are counted only when asked, before the first is made.
    hex_runtime::object::count_live_objects();
    LOCK.lock().unwrap_or_else(|poison| poison.into_inner())
}
