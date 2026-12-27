//! What a crate of a game does: numbers, values and errors across the
//! bridge, threads, and calls to libraries of Windows.

use hex_ffi::{export, opaque};

#[export]
pub fn double_wide(value: i128, times: u8) -> i128 {
    value * i128::from(times)
}

#[export]
pub fn mix(a: f64, b: i64, c: f32, d: i64, e: f64, f: u8) -> f64 {
    a + b as f64 + f64::from(c) + d as f64 + e + f64::from(f)
}

#[export]
pub fn parse_all(texts: Vec<String>) -> Result<Vec<i64>, String> {
    texts
        .iter()
        .map(|text| text.parse().map_err(|e| format!("{text}: {e}")))
        .collect()
}

/// Work on threads of its own, off the scheduler.
#[export(blocking)]
pub fn sum_on_threads(threads: i64) -> i64 {
    let started: Vec<_> = (0..threads)
        .map(|n| std::thread::spawn(move || n * n))
        .collect();
    started.into_iter().map(|t| t.join().unwrap()).sum()
}

/// More stack than a task has at the start.
#[export]
pub fn deep(levels: i64) -> i64 {
    let frame = std::hint::black_box([levels as u8; 9000]);
    if levels == 0 {
        0
    } else {
        deep(levels - 1) + i64::from(frame[8999] == levels as u8)
    }
}

#[export]
pub fn fail(message: &str) -> i64 {
    panic!("{message}")
}

#[opaque]
pub struct Screen {
    width: i64,
}

#[export]
pub fn open_screen(width: i64) -> Screen {
    Screen { width }
}

#[export]
pub fn width_of(screen: &Screen) -> i64 {
    screen.width
}

impl Drop for Screen {
    fn drop(&mut self) {
        println!("screen {} closed", self.width);
    }
}

/// 32 bits a pixel in a bitmap in memory, as everywhere else.
#[export]
pub fn bits_of_a_pixel() -> i32 {
    system::bits_of_a_pixel()
}

#[cfg(not(windows))]
mod system {
    pub fn bits_of_a_pixel() -> i32 {
        32
    }
}

#[cfg(windows)]
mod system {
    use std::ffi::c_void;

    // Linked by name, as older crates do.
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateBitmap(w: i32, h: i32, planes: u32, bits: u32, data: *const c_void)
            -> *mut c_void;
        fn GetObjectW(object: *mut c_void, size: i32, to: *mut Bitmap) -> i32;
        fn DeleteObject(object: *mut c_void) -> i32;
    }

    // Through an import library that rustc makes, as newer ones do.
    #[link(name = "winmm", kind = "raw-dylib")]
    extern "system" {
        fn timeGetTime() -> u32;
    }

    #[repr(C)]
    #[derive(Default)]
    struct Bitmap {
        kind: i32,
        width: i32,
        height: i32,
        width_bytes: i32,
        planes: u16,
        bits_pixel: u16,
        bits: usize,
    }

    pub fn bits_of_a_pixel() -> i32 {
        let mut found = Bitmap::default();
        // SAFETY: a bitmap this function makes and deletes, read into a
        // `BITMAP` of the size given.
        unsafe {
            let bitmap = CreateBitmap(4, 4, 1, 32, std::ptr::null());
            GetObjectW(bitmap, size_of::<Bitmap>() as i32, &mut found);
            DeleteObject(bitmap);
            if timeGetTime() == 0 {
                return -1;
            }
        }
        i32::from(found.bits_pixel)
    }
}
