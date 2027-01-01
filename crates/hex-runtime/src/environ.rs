//! What changes the environment of the process, for native crates (D473).
//!
//! The C library's `setenv` frees or writes over what another thread may be
//! reading. Rust's standard library has a lock against that, but each native
//! crate of a program has a standard library of its own, and so has the
//! runtime: `std::env::set_var` in one of them says nothing to the others.
//! So `hex build` puts the functions here in place of the C library's in
//! every crate. They take away nothing that was there: a text `NAME=value`
//! and an array of them stay in memory for good once they were seen, and one
//! place of the array changes at a time, that of the variable. Whoever reads
//! meanwhile sees the old value or the new one, and every other variable:
//! where one was removed an empty text stays, which is no variable to any
//! reader, until the next one is set there.

use std::collections::BTreeSet;
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, MutexGuard};

/// A place of the array: a text `NAME=value`, or null after the last one.
type Place = AtomicPtr<c_char>;

struct Texts {
    /// Every text set so far, so that one that is set again is not new.
    all: BTreeSet<&'static CStr>,
    /// The array that was made here last, and how many places it has. Those
    /// after the last variable are null.
    array: (*const Place, usize),
}

// SAFETY: the array is never freed, and its places are atomic.
unsafe impl Send for Texts {}

impl Texts {
    const NONE: Texts = Texts {
        all: BTreeSet::new(),
        array: (std::ptr::null(), 0),
    };
}

static TEXTS: Mutex<Texts> = Mutex::new(Texts::NONE);

/// Those of a copy of the program that `fork` made, which sets variables for
/// the program it runs next. Another thread may have been setting one at that
/// moment: it is not in the copy, and never gives [`TEXTS`] back there. What
/// it did to the array is whole at every moment.
static TEXTS_OF_COPY: Mutex<Texts> = Mutex::new(Texts::NONE);

fn texts() -> MutexGuard<'static, Texts> {
    let texts = match crate::system::is_copy() {
        true => &TEXTS_OF_COPY,
        false => &TEXTS,
    };
    texts.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the C library keeps the address of the array.
fn environ() -> &'static AtomicPtr<Place> {
    #[cfg(target_os = "macos")]
    // SAFETY: gives the address of a variable of the C library, which lives
    // as long as the process.
    unsafe {
        AtomicPtr::from_ptr(libc::_NSGetEnviron().cast())
    }
    #[cfg(not(target_os = "macos"))]
    {
        extern "C" {
            static mut environ: *mut Place;
        }
        // SAFETY: a variable of the C library, which lives as long as the
        // process.
        unsafe { AtomicPtr::from_ptr(&raw mut environ) }
    }
}

/// The places of the variables there are, without the null after them.
fn places() -> &'static [Place] {
    let first = environ().load(Ordering::Acquire);
    if first.is_null() {
        return &[];
    }
    let mut len = 0;
    // SAFETY: the array ends in a null, and only who has the lock of
    // [`TEXTS`], as the caller does, changes it. It is never freed.
    unsafe {
        while !(*first.add(len)).load(Ordering::Acquire).is_null() {
            len += 1;
        }
        std::slice::from_raw_parts(first, len)
    }
}

fn text_at(place: &Place) -> &'static [u8] {
    // SAFETY: a text of the environment ends in a 0, and none is freed.
    unsafe { CStr::from_ptr(place.load(Ordering::Acquire)) }.to_bytes()
}

/// Whether the text at `place` is that of the variable `name`.
fn is_of(place: &Place, name: &[u8]) -> bool {
    (text_at(place).strip_prefix(name)).is_some_and(|rest| rest.first() == Some(&b'='))
}

fn set(name: &[u8], value: &[u8], overwrite: bool) {
    let mut texts = texts();
    let places = places();
    let found = places.iter().find(|place| is_of(place, name));
    if found.is_some() && !overwrite {
        return;
    }
    let text = CString::new([name, b"=", value].concat()).expect("two C strings");
    let text: &'static CStr = match texts.all.get(text.as_c_str()) {
        Some(known) => known,
        None => {
            let text: &'static CStr = Box::leak(text.into_boxed_c_str());
            texts.all.insert(text);
            text
        }
    };
    let text = text.as_ptr().cast_mut();
    // Its place, or that of one that was removed.
    if let Some(place) = found.or_else(|| places.iter().find(|p| text_at(p).is_empty())) {
        return place.store(text, Ordering::Release);
    }
    let (array, room) = texts.array;
    // One place stays null.
    if array == places.as_ptr() && places.len() + 1 < room {
        // SAFETY: the array has `room` places.
        return unsafe { &*array.add(places.len()) }.store(text, Ordering::Release);
    }
    // Twice as many places as are needed, so that all the arrays that are
    // left behind take no more than the last one.
    let room = (places.len() + 2) * 2;
    let more = (places.iter().map(|place| place.load(Ordering::Acquire)))
        .chain([text])
        .chain(std::iter::repeat(std::ptr::null_mut()))
        .take(room)
        .map(Place::new);
    let array: &'static mut [Place] = Box::leak(more.collect());
    texts.array = (array.as_ptr(), room);
    environ().store(array.as_mut_ptr(), Ordering::Release);
}

fn unset(name: &[u8]) {
    let _texts = texts();
    // It may be there twice, if the program was started so.
    for place in places().iter().filter(|place| is_of(place, name)) {
        place.store(c"".as_ptr().cast_mut(), Ordering::Release);
    }
}

/// The bytes of `name`, or -1 with `EINVAL` where no variable has that name.
///
/// # Safety
///
/// `name` is null or a C string, which lives as long as the result is used.
unsafe fn checked<'a>(name: *const c_char) -> Result<&'a [u8], c_int> {
    if !name.is_null() {
        // SAFETY: a C string, as the caller promises.
        let name = unsafe { CStr::from_ptr(name) }.to_bytes();
        if !name.is_empty() && !name.contains(&b'=') {
            return Ok(name);
        }
    }
    // SAFETY: the calling thread's own `errno`.
    unsafe {
        #[cfg(target_os = "macos")]
        let errno = libc::__error();
        #[cfg(not(target_os = "macos"))]
        let errno = libc::__errno_location();
        *errno = libc::EINVAL;
    }
    Err(-1)
}

/// In place of the C library's `setenv` in a native crate.
///
/// # Safety
///
/// `name` and `value` are C strings.
#[no_mangle]
pub unsafe extern "C" fn hex_setenv(
    name: *const c_char,
    value: *const c_char,
    overwrite: c_int,
) -> c_int {
    // SAFETY: a C string, as the caller promises.
    match unsafe { checked(name) } {
        Ok(name) => {
            // SAFETY: a C string, as the caller promises.
            let value = unsafe { CStr::from_ptr(value) }.to_bytes();
            set(name, value, overwrite != 0);
            0
        }
        Err(status) => status,
    }
}

/// In place of the C library's `unsetenv` in a native crate.
///
/// # Safety
///
/// `name` is a C string.
#[no_mangle]
pub unsafe extern "C" fn hex_unsetenv(name: *const c_char) -> c_int {
    // SAFETY: a C string, as the caller promises.
    match unsafe { checked(name) } {
        Ok(name) => {
            unset(name);
            0
        }
        Err(status) => status,
    }
}

/// In place of the C library's `putenv` in a native crate: `text` is copied,
/// and one without a `=` removes the variable.
///
/// # Safety
///
/// `text` is a C string.
#[no_mangle]
pub unsafe extern "C" fn hex_putenv(text: *const c_char) -> c_int {
    // SAFETY: a C string, as the caller promises.
    let bytes = unsafe { CStr::from_ptr(text) }.to_bytes();
    match bytes.iter().position(|b| *b == b'=') {
        Some(at) => set(&bytes[..at], &bytes[at + 1..], true),
        None => unset(bytes),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(text: &str) -> CString {
        CString::new(text).unwrap()
    }

    fn get(name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    #[test]
    fn a_variable_is_set_changed_and_removed() {
        let set = |name: &str, value: &str, overwrite| unsafe {
            hex_setenv(c(name).as_ptr(), c(value).as_ptr(), overwrite)
        };
        let unset = |name: &str| unsafe { hex_unsetenv(c(name).as_ptr()) };
        assert_eq!(set("HEX_ENVIRON", "one", 1), 0);
        assert_eq!(get("HEX_ENVIRON").as_deref(), Some("one"));
        assert_eq!(set("HEX_ENVIRON", "two", 0), 0);
        assert_eq!(get("HEX_ENVIRON").as_deref(), Some("one"));
        assert_eq!(set("HEX_ENVIRON", "", 1), 0);
        assert_eq!(get("HEX_ENVIRON").as_deref(), Some(""));
        // More than the first array has room for, and one of them at a time
        // is gone again.
        let names: Vec<String> = (0..300).map(|i| format!("HEX_ENVIRON_{i}")).collect();
        for name in &names {
            assert_eq!(set(name, name, 1), 0);
        }
        for (i, name) in names.iter().enumerate() {
            assert_eq!(unset(name), 0);
            assert_eq!(get(name), None);
            assert!(names[i + 1..].iter().all(|n| get(n).as_ref() == Some(n)));
        }
        assert_eq!(unset("HEX_ENVIRON"), 0);
        assert_eq!(unset("HEX_ENVIRON"), 0);
        assert_eq!(get("HEX_ENVIRON"), None);
        for wrong in ["", "A=B"] {
            assert_eq!(set(wrong, "x", 1), -1);
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::EINVAL)
            );
            assert_eq!(unset(wrong), -1);
        }
        unsafe {
            assert_eq!(hex_putenv(c("HEX_ENVIRON=a=b").as_ptr()), 0);
            assert_eq!(get("HEX_ENVIRON").as_deref(), Some("a=b"));
            assert_eq!(hex_putenv(c("HEX_ENVIRON").as_ptr()), 0);
        }
        assert_eq!(get("HEX_ENVIRON"), None);
    }

    #[test]
    fn what_reads_meanwhile_sees_whole_values() {
        // As from another crate: past the lock of the standard library here.
        let stop = std::sync::atomic::AtomicBool::new(false);
        let path = std::env::var_os("PATH");
        assert!(path.is_some());
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for k in 0..20_000_usize {
                    let name = c(&format!("HEX_MANY_{}", k % 200));
                    let value = c(&"abcdefgh".repeat(k % 40));
                    unsafe {
                        hex_setenv(name.as_ptr(), value.as_ptr(), 1);
                        if k % 3 == 0 {
                            hex_unsetenv(c(&format!("HEX_MANY_{}", k * 7 % 200)).as_ptr());
                        }
                    }
                }
                stop.store(true, Ordering::Release);
            });
            while !stop.load(Ordering::Acquire) {
                // One that nothing changes is always there.
                assert_eq!(std::env::var_os("PATH"), path);
                assert_eq!(std::env::vars_os().filter(|(n, _)| n == "PATH").count(), 1);
                for (name, value) in std::env::vars_os() {
                    let value = value.to_string_lossy();
                    if name.to_string_lossy().starts_with("HEX_MANY_") {
                        assert_eq!(value, "abcdefgh".repeat(value.len() / 8));
                    }
                }
            }
        });
    }
}
