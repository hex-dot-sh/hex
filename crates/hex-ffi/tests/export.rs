//! The generated C entry, linked the way a user's crate is.

use hex_ffi::{export, release, HexValue};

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
    assert_eq!(hex_runtime::object::live_objects(), before);
}

fn hex_ffi_test_lock() -> std::sync::MutexGuard<'static, ()> {
    // The unit tests lock the same process-global counter. This test crate
    // is its own process, so its own lock is enough.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poison| poison.into_inner())
}
