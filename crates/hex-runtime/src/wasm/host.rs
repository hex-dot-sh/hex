//! What the page gives a program: the functions of the import module `hex`,
//! which `hex build` writes in the JavaScript beside the program
//! (`crates/hex-cli/src/browser.js`). A program that does not need one of
//! them does not import it.

#[link(wasm_import_module = "hex")]
extern "C" {
    /// Writes the `len` bytes of UTF-8 at `text` to the console: as
    /// `console.log` when `stream` is 1, `console.error` when it is 2.
    fn write(stream: u32, text: *const u8, len: usize);
    /// Milliseconds since 1970-01-01 UTC.
    fn now() -> f64;
    /// Milliseconds since the page was opened, which never goes back.
    fn monotonic() -> f64;
    /// Fills the `len` bytes at `out` with secure random bytes.
    fn random(out: *mut u8, len: usize);
    /// The offset of local time from UTC at the UTC time `ms`, in
    /// milliseconds, east positive.
    fn local_offset(ms: f64) -> f64;
    /// Writes the name of the time zone at `name`, as the browser writes
    /// it, to the `cap` bytes at `out`; its length, or -1 when there is no
    /// such zone.
    fn zone_name(name: *const u8, len: usize, out: *mut u8, cap: usize) -> i32;
    /// The offset from UTC of a zone that `zone_name` found, as
    /// `local_offset` gives it.
    fn zone_offset(name: *const u8, len: usize, ms: f64) -> f64;
    /// Writes `x` as one of [`Digits`] at `out`, which has 128 bytes, more
    /// than any of them is; its length.
    #[link_name = "digits"]
    fn hex_digits(x: f64, form: u32, places: i32, out: *mut u8) -> usize;
    /// The number that the text at `text` writes.
    #[link_name = "number"]
    fn hex_number(text: *const u8, len: usize) -> f64;
    /// Makes the text at `text` one of capital or small letters, which
    /// `take` then writes, and gives its length.
    fn change_case(text: *const u8, len: usize, capital: u32) -> usize;
    fn take(out: *mut u8);
}

/// The forms in which JavaScript writes a number.
#[derive(Clone, Copy)]
pub enum Digits {
    /// `toString()`.
    Shortest,
    /// `toFixed(places)`, 0 to 100.
    Fixed,
    /// `toPrecision(places)`, 1 to 100.
    Precision,
    /// `toExponential(places)`, 0 to 100, or the shortest for -1.
    Exponential,
}

pub fn print(stream: u32, text: &[u8]) {
    // SAFETY: the page only reads the bytes, during the call.
    unsafe { write(stream, text.as_ptr(), text.len()) }
}

/// Nanoseconds since 1970-01-01 UTC.
pub fn wall() -> i64 {
    // SAFETY: takes and changes nothing.
    nanoseconds(unsafe { now() })
}

/// Nanoseconds since the page was opened.
pub fn since_start() -> i64 {
    // SAFETY: takes and changes nothing.
    nanoseconds(unsafe { monotonic() })
}

/// A browser gives microseconds at best, in a `f64` whose last digits are
/// noise.
fn nanoseconds(ms: f64) -> i64 {
    (ms * 1e3).round() as i64 * 1_000
}

pub fn fill(out: &mut [u8]) {
    // SAFETY: the page writes only these bytes, during the call.
    unsafe { random(out.as_mut_ptr(), out.len()) }
}

pub fn offset_here(ms: i64) -> i64 {
    // SAFETY: takes and changes nothing.
    unsafe { local_offset(ms as f64) as i64 }
}

/// The name of the zone `name` as the browser writes it, if it has one.
pub fn zone(name: &str) -> Option<String> {
    let mut out = [0u8; 64];
    // SAFETY: the page reads the name and writes at most the bytes of `out`.
    let len = unsafe { zone_name(name.as_ptr(), name.len(), out.as_mut_ptr(), out.len()) };
    let written = out.get(..usize::try_from(len).ok()?)?;
    Some(String::from_utf8_lossy(written).into_owned())
}

pub fn offset_in(zone: &str, ms: i64) -> i64 {
    // SAFETY: the page only reads the name, during the call.
    unsafe { zone_offset(zone.as_ptr(), zone.len(), ms as f64) as i64 }
}

/// The bytes of a text that the page wrote, all of them ASCII.
const DIGITS: usize = 128;

pub fn digits(x: f64, form: Digits, places: i32) -> String {
    let mut out = [0u8; DIGITS];
    // SAFETY: the page writes at most the bytes of `out`.
    let len = unsafe { hex_digits(x, form as u32, places, out.as_mut_ptr()) };
    // ASCII, as said.
    out[..len.min(DIGITS)]
        .iter()
        .map(|b| char::from(*b))
        .collect()
}

pub fn number(text: &str) -> f64 {
    // SAFETY: the page only reads the text, during the call.
    unsafe { hex_number(text.as_ptr(), text.len()) }
}

pub fn in_case(text: &str, capital: bool) -> String {
    // SAFETY: the page reads the text, and then writes as many bytes as it
    // said, which are UTF-8.
    unsafe {
        let len = change_case(text.as_ptr(), text.len(), u32::from(capital));
        let mut out = vec![0u8; len];
        take(out.as_mut_ptr());
        String::from_utf8_unchecked(out)
    }
}
