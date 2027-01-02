//! Strings: immutable UTF-8 bytes in an object (§2, D13), or, for a
//! string of at most [`INLINE_MAX`] bytes, in the value itself (D131).
//!
//! Layout of the object: the [`Header`], the length in bytes as a `u64`,
//! then the bytes. A literal is a static object of the same layout in the
//! program's data.
//!
//! A short string is no object: its value, where a longer string has the
//! address of its object, holds the text. The lowest bit is 1, which no
//! address has, as objects are aligned to 8 bytes; the three bits above
//! it are the length; and the seven bytes above the lowest are the text,
//! the first byte lowest, the rest zero. So nothing is allocated for it
//! and nothing counted, two short strings are equal when their values
//! are, and [`bytes`] reads the text out of the variable that holds the
//! value. What makes a string ([`hex_string_new`], [`build`]) makes a
//! short one this way; a string written in parts (a template, an append)
//! may stay an object however short it ends up, so a short text is not
//! always in this form.
//!
//! A string's object may be larger than its text: what its `size` says
//! beyond the bytes is room for more, which a string nothing else holds
//! is appended to in (R17; see [`hex_string_append`]). The text itself
//! never changes while anything else can read it.

use crate::object::{
    count_word, hex_alloc_fields, hex_dec, size_of_object, Header, BARE_NONE, HEADER_SIZE, SHARED,
};
use crate::value::{Own, Text};
use std::sync::atomic::Ordering;

/// Where the bytes of a string start.
pub const STRING_DATA: usize = HEADER_SIZE + 8;

/// The most bytes of a string held in its value (D131).
pub const INLINE_MAX: usize = 7;

// The text of a short string is read from the bytes of its value, the
// lowest first.
#[cfg(target_endian = "big")]
compile_error!("short strings are laid out for a little-endian target");

/// Whether `value` is a short string, held in the value itself, and no
/// object: nothing to count, share or copy.
#[inline]
pub fn is_inline(value: *const Header) -> bool {
    value as usize & 1 != 0
}

/// The value of the short string `text`, as a number, or `None` when
/// `text` is longer than [`INLINE_MAX`] bytes: what the compiler writes
/// for a short literal.
#[inline]
pub fn inline_word(text: &[u8]) -> Option<u64> {
    if text.len() > INLINE_MAX {
        return None;
    }
    let mut word = [0u8; 8];
    word[0] = ((text.len() as u8) << 1) | 1;
    word[1..1 + text.len()].copy_from_slice(text);
    Some(u64::from_le_bytes(word))
}

/// The value of the short string `text`, of at most [`INLINE_MAX`] bytes.
#[inline]
pub fn inline(text: &[u8]) -> *mut Header {
    let word = inline_word(text).expect("a short string");
    word as usize as *mut Header
}

/// A value that is a string: the address of its object, or the short
/// string itself.
pub trait Value: Copy {
    fn address(self) -> *const Header;
}

impl Value for *const Header {
    fn address(self) -> *const Header {
        self
    }
}

impl Value for *mut Header {
    fn address(self) -> *const Header {
        self
    }
}

/// `bytes` as text, each part that is not UTF-8 as U+FFFD. As
/// `String::from_utf8_lossy`, which looks at one byte after another; this
/// looks at whole words while the text is ASCII.
pub(crate) fn lossy(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.into(),
        Err(_) => String::from_utf8_lossy(bytes),
    }
}

/// A new string with a copy of `len` bytes at `bytes`, which must be UTF-8.
///
/// # Safety
///
/// `bytes` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn hex_string_new(bytes: *const u8, len: u64) -> *mut Header {
    if len as usize <= INLINE_MAX {
        return inline(std::slice::from_raw_parts(bytes, len as usize));
    }
    let object = hex_alloc_fields((STRING_DATA as u64) + len, None);
    let base = object as *mut u8;
    (base.add(HEADER_SIZE) as *mut u64).write(len);
    std::ptr::copy_nonoverlapping(bytes, base.add(STRING_DATA), len as usize);
    object
}

/// A new string of `len` bytes, which `fill` writes at the address it is
/// given: in the string's object, or, for a short string, in a buffer
/// its value is then made of.
///
/// # Safety
///
/// `fill` must write `len` bytes of UTF-8 there.
pub unsafe fn build(len: usize, fill: impl FnOnce(*mut u8)) -> *mut Header {
    if len <= INLINE_MAX {
        let mut text = [0u8; INLINE_MAX];
        fill(text.as_mut_ptr());
        return inline(&text[..len]);
    }
    let (object, at) = new_uninit(len);
    fill(at);
    object
}

/// A new string object of `len` bytes, whose bytes the caller writes at
/// the address it also gives.
///
/// # Safety
///
/// The caller must write `len` bytes of UTF-8 there before the string is
/// used.
unsafe fn new_uninit(len: usize) -> (*mut Header, *mut u8) {
    let Some(size) = STRING_DATA.checked_add(len) else {
        crate::panic::panic_message("out of memory", None)
    };
    crate::alloc::refuse_past_memory(size);
    let object = hex_alloc_fields(size as u64, None);
    let base = object as *mut u8;
    (base.add(HEADER_SIZE) as *mut u64).write(len as u64);
    (object, base.add(STRING_DATA))
}

/// A string object with the UTF-8 bytes `text`, however short: as a
/// template leaves one, and for what must be an object, such as a test
/// that counts or shares one.
pub fn string_object(text: &[u8]) -> *mut Header {
    // SAFETY: the bytes are written before the string is given.
    unsafe {
        let (object, at) = new_uninit(text.len());
        std::ptr::copy_nonoverlapping(text.as_ptr(), at, text.len());
        object
    }
}

/// A new string with the UTF-8 bytes `text`.
pub fn string_of(text: &[u8]) -> *mut Header {
    // SAFETY: the slice's bytes, which the caller gives as UTF-8.
    unsafe { hex_string_new(text.as_ptr(), text.len() as u64) }
}

/// The strings `parts` one after the other, in one new string of the size
/// they make (T91).
///
/// # Safety
///
/// Each part must be a live string.
pub unsafe fn joined(parts: &[*const Header]) -> *mut Header {
    let total = parts.iter().map(|p| bytes(p).len()).sum();
    build(total, |mut at| {
        for part in parts {
            let part = bytes(part);
            std::ptr::copy_nonoverlapping(part.as_ptr(), at, part.len());
            at = at.add(part.len());
        }
    })
}

/// `a`, which the caller hands over, with room after its text for `extra`
/// more bytes (R17): `a` itself when nothing else holds it and its memory
/// has the room, else a new string with its bytes, and `a` released. So a
/// string a variable alone holds grows where it is, as in
/// ``s = `${s}ab` ``, and a loop of such appends copies each byte a few
/// times, not once for each append.
///
/// The room is what the object's `size` says beyond its text: a string
/// made for a template has some, and one that outgrew it gets half as
/// much again, or an eighth the first time, when it may be the only
/// append it ever sees.
///
/// # Safety
///
/// `a` must be a live string of which the caller owns a reference; the
/// string returned has the length of `a`, which the caller sets once it
/// has written the bytes.
unsafe fn with_room(a: *mut Header, extra: usize) -> *mut Header {
    let text = bytes(&a);
    let len = text.len();
    let Some(need) = (STRING_DATA + len).checked_add(extra) else {
        crate::panic::panic_message("out of memory", None)
    };
    if is_inline(a) {
        // A short string has no memory to grow in: an object with its
        // text, and room as for a first append.
        let size = need.saturating_add((need / 8).max(16));
        let object = hex_alloc_fields(size as u64, None);
        let base = object as *mut u8;
        (base.add(HEADER_SIZE) as *mut u64).write(len as u64);
        std::ptr::copy_nonoverlapping(text.as_ptr(), base.add(STRING_DATA), len);
        return object;
    }
    let count = count_word(a);
    // As in `hex_is_unique`: the threads that released the other
    // references are done with it.
    let rc = count.load(Ordering::Acquire);
    let mine = rc == 1 || rc == SHARED + 1;
    let size = size_of_object(a) as usize;
    if mine && need <= size {
        if rc != 1 {
            // No other thread can reach it any more.
            count.store(1, Ordering::Relaxed);
            crate::stats::count(|c| crate::stats::bump(&c.unshared, 1));
        }
        return a;
    }
    let size = if !mine {
        need
    } else if size > STRING_DATA + len {
        need.saturating_add(need / 2)
    } else {
        need.saturating_add((need / 8).max(16))
    };
    let object = hex_alloc_fields(size as u64, None);
    let base = object as *mut u8;
    (base.add(HEADER_SIZE) as *mut u64).write(len as u64);
    std::ptr::copy_nonoverlapping(
        (a as *const u8).add(STRING_DATA),
        base.add(STRING_DATA),
        len,
    );
    hex_dec(a);
    object
}

/// `a`, handed over, followed by `text`: in `a` itself where
/// [`with_room`] allows.
///
/// # Safety
///
/// As [`with_room`]; `text` must not be the bytes of `a`.
pub(crate) unsafe fn append_bytes(a: *mut Header, text: &[u8]) -> *mut Header {
    if is_inline(a) {
        let start = bytes(&a);
        if start.len() + text.len() <= INLINE_MAX {
            // Still short: no object.
            let mut all = [0u8; INLINE_MAX];
            all[..start.len()].copy_from_slice(start);
            all[start.len()..start.len() + text.len()].copy_from_slice(text);
            return inline(&all[..start.len() + text.len()]);
        }
    }
    let object = with_room(a, text.len());
    let base = object as *mut u8;
    let len = (base.add(HEADER_SIZE) as *const u64).read() as usize;
    std::ptr::copy_nonoverlapping(text.as_ptr(), base.add(STRING_DATA + len), text.len());
    (base.add(HEADER_SIZE) as *mut u64).write((len + text.len()) as u64);
    object
}

/// Writes at the end of a string, in place where [`with_room`] allows:
/// for what is written in many small pieces, such as JSON.
///
/// `object` is a string that only the writer holds, with room for `room`
/// bytes of text, of which the first `len` are written and UTF-8.
pub(crate) struct Writer {
    object: *mut Header,
    len: usize,
    room: usize,
}

impl Writer {
    /// Goes on after `text`.
    #[inline]
    pub(crate) fn of(text: Own<Text>) -> Writer {
        let a = text.into_raw();
        // SAFETY: a live string, handed over: one with the count 1 is this
        // one's alone, and so is what `with_room` gives.
        unsafe {
            if !is_inline(a) && count_word(a).load(Ordering::Acquire) == 1 {
                return Writer {
                    object: a,
                    len: ((a as *const u8).add(HEADER_SIZE) as *const u64).read() as usize,
                    room: (size_of_object(a) as usize).max(STRING_DATA) - STRING_DATA,
                };
            }
            let object = with_room(a, 32);
            Writer {
                object,
                len: bytes(&object).len(),
                room: size_of_object(object) as usize - STRING_DATA,
            }
        }
    }

    /// Starts a string with room for so many bytes.
    pub(crate) fn with_room(room: u64) -> Writer {
        // SAFETY: a new string, handed over.
        Writer::of(unsafe { Own::from_raw(hex_string_with(room)) })
    }

    /// The last byte of the text.
    #[inline]
    pub(crate) fn last(&self) -> Option<u8> {
        // SAFETY: the writer's string has `len` bytes written.
        (self.len > 0).then(|| unsafe {
            (self.object as *const u8)
                .add(STRING_DATA + self.len - 1)
                .read()
        })
    }

    #[inline]
    pub(crate) fn write(&mut self, text: &str) {
        if text.len() > self.room - self.len {
            self.grow(text.len());
        }
        // SAFETY: the writer's string has room for them, and no one reads
        // it while it is written.
        unsafe {
            let at = (self.object as *mut u8).add(STRING_DATA + self.len);
            copy_short(text.as_bytes(), at);
        }
        self.len += text.len();
    }

    /// Writes `text` between quotes, with a `:` after it when it is a key.
    /// Nothing in it may need escaping.
    #[inline]
    pub(crate) fn write_quoted(&mut self, text: &str, key: bool) {
        if text.len() + 3 > self.room - self.len {
            self.grow(text.len() + 3);
        }
        // SAFETY: as in `write`, with room for three more.
        unsafe {
            let at = (self.object as *mut u8).add(STRING_DATA + self.len);
            at.write(b'"');
            copy_short(text.as_bytes(), at.add(1));
            at.add(text.len() + 1).write(b'"');
            at.add(text.len() + 2).write(b':');
        }
        self.len += text.len() + 2 + usize::from(key);
    }

    /// Makes room for `extra` more bytes.
    #[cold]
    #[inline(never)]
    fn grow(&mut self, extra: usize) {
        self.end();
        // SAFETY: the writer's string, whose length is set; the one that
        // takes its place is the writer's too.
        unsafe {
            self.object = with_room(self.object, extra);
            self.room = size_of_object(self.object) as usize - STRING_DATA;
        }
        assert!(extra <= self.room - self.len, "no room");
    }

    /// Gives the string the length of what is written.
    fn end(&mut self) {
        // SAFETY: the length of the writer's string.
        unsafe {
            ((self.object as *mut u8).add(HEADER_SIZE) as *mut u64).write(self.len as u64);
        }
    }

    /// The string.
    pub(crate) fn done(mut self) -> Own<Text> {
        self.end();
        // SAFETY: the writer's string, given away.
        unsafe { Own::from_raw(self.object) }
    }
}

/// Copies `text` to `to`; for a few bytes without a call.
///
/// # Safety
///
/// `to` must have room for them, outside `text`.
#[inline(always)]
unsafe fn copy_short(text: &[u8], to: *mut u8) {
    let (from, n) = (text.as_ptr(), text.len());
    // Two parts of one size, which overlap when `n` is less than both.
    unsafe fn ends<T>(from: *const u8, to: *mut u8, n: usize) {
        let last = n - size_of::<T>();
        let (a, b) = (
            (from as *const T).read_unaligned(),
            (from.add(last) as *const T).read_unaligned(),
        );
        (to as *mut T).write_unaligned(a);
        (to.add(last) as *mut T).write_unaligned(b);
    }
    match n {
        0 => {}
        1 => to.write(*from),
        2..4 => ends::<u16>(from, to, n),
        4..8 => ends::<u32>(from, to, n),
        8..16 => ends::<u64>(from, to, n),
        16..=32 => ends::<u128>(from, to, n),
        _ => std::ptr::copy_nonoverlapping(from, to, n),
    }
}

/// `a`, handed over, followed by the strings `parts`, which are borrowed
/// and none of which is `a`.
unsafe fn appended(a: *mut Header, parts: &[*const Header]) -> *mut Header {
    let extra: usize = parts.iter().map(|p| bytes(p).len()).sum();
    if is_inline(a) && bytes(&a).len() + extra <= INLINE_MAX {
        // Still short: no object.
        let mut all = [0u8; INLINE_MAX];
        let mut len = 0;
        for part in std::iter::once(&(a as *const Header)).chain(parts) {
            let part = bytes(part);
            all[len..len + part.len()].copy_from_slice(part);
            len += part.len();
        }
        return inline(&all[..len]);
    }
    let object = with_room(a, extra);
    let base = object as *mut u8;
    let len = (base.add(HEADER_SIZE) as *const u64).read() as usize;
    let mut at = base.add(STRING_DATA + len);
    for part in parts {
        let part = bytes(part);
        std::ptr::copy_nonoverlapping(part.as_ptr(), at, part.len());
        at = at.add(part.len());
    }
    (base.add(HEADER_SIZE) as *mut u64).write((len + extra) as u64);
    object
}

/// `a` followed by `b`, as [`crate::show::hex_string_concat`] gives, but
/// taking over `a`: the compiler calls it where `a` is used for the last
/// time, so that a string nothing else holds grows in place (R17).
///
/// # Safety
///
/// `a` and `b` must be live strings, and not the same variable's; the
/// caller owns a reference to `a`.
#[no_mangle]
pub unsafe extern "C" fn hex_string_append(a: *mut Header, b: *const Header) -> *mut Header {
    appended(a, &[b])
}

/// The same for two more strings.
///
/// # Safety
///
/// As [`hex_string_append`].
#[no_mangle]
pub unsafe extern "C" fn hex_string_append3(
    a: *mut Header,
    b: *const Header,
    c: *const Header,
) -> *mut Header {
    appended(a, &[b, c])
}

/// The same for three more strings.
///
/// # Safety
///
/// As [`hex_string_append`].
#[no_mangle]
pub unsafe extern "C" fn hex_string_append4(
    a: *mut Header,
    b: *const Header,
    c: *const Header,
    d: *const Header,
) -> *mut Header {
    appended(a, &[b, c, d])
}

/// A new, empty string with room for `room` bytes: what a template of
/// many parts, or with numbers in it, is written into (R17).
#[no_mangle]
pub extern "C" fn hex_string_with(room: u64) -> *mut Header {
    let Some(size) = (STRING_DATA as u64).checked_add(room) else {
        crate::panic::panic_message("out of memory", None)
    };
    // SAFETY: a size beyond the header, and the length written: zero.
    unsafe {
        let object = hex_alloc_fields(size, None);
        ((object as *mut u8).add(HEADER_SIZE) as *mut u64).write(0);
        object
    }
}

/// A new string with the text of `a`, which is borrowed, and room for
/// `room` more bytes: the start of a template whose first part is a
/// string.
///
/// # Safety
///
/// `a` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_start(a: *const Header, room: u64) -> *mut Header {
    let text = bytes(&a);
    let Some(size) = ((STRING_DATA + text.len()) as u64).checked_add(room) else {
        crate::panic::panic_message("out of memory", None)
    };
    let object = hex_alloc_fields(size, None);
    let base = object as *mut u8;
    (base.add(HEADER_SIZE) as *mut u64).write(text.len() as u64);
    std::ptr::copy_nonoverlapping(text.as_ptr(), base.add(STRING_DATA), text.len());
    object
}

/// [`hex_string_start`] taking over `a`, where it is used for the last
/// time: `a` itself when nothing else holds it and it has the room.
///
/// # Safety
///
/// `a` must be a live string of which the caller owns a reference.
#[no_mangle]
pub unsafe extern "C" fn hex_string_reserve(a: *mut Header, room: u64) -> *mut Header {
    with_room(a, usize::try_from(room).unwrap_or(usize::MAX))
}

/// The numbers below 100, in two digits each.
const PAIRS: [[u8; 2]; 100] = {
    let mut pairs = [[0; 2]; 100];
    let mut i = 0;
    while i < 100 {
        pairs[i] = [b'0' + (i / 10) as u8, b'0' + (i % 10) as u8];
        i += 1;
    }
    pairs
};

/// The decimal digits of `n`, with a `-` before them if `negative`.
pub(crate) fn digits(mut n: u64, negative: bool, buffer: &mut [u8; 20]) -> &str {
    let mut at = buffer.len();
    while n >= 100 {
        let pair = (n % 100) as usize;
        n /= 100;
        at -= 2;
        buffer[at..at + 2].copy_from_slice(&PAIRS[pair]);
    }
    if n >= 10 {
        at -= 2;
        buffer[at..at + 2].copy_from_slice(&PAIRS[n as usize]);
    } else {
        at -= 1;
        buffer[at] = b'0' + n as u8;
    }
    if negative {
        at -= 1;
        buffer[at] = b'-';
    }
    // SAFETY: digits and a `-`.
    unsafe { std::str::from_utf8_unchecked(&buffer[at..]) }
}

/// The text of a float as `Show` writes it (D6), without a string on the
/// way for the usual lengths.
pub(crate) fn with_float_text<F, R>(x: F, then: impl FnOnce(&str) -> R) -> R
where
    F: zmij::Float + std::fmt::Debug + Into<f64> + Copy,
{
    // Where `Debug` writes no exponent, `zmij` writes the same digits, and
    // several times faster (`short_floats_are_written_as_debug_does`).
    // It writes one for a large `f32` sooner.
    let end = if size_of::<F>() == 4 { 1e7 } else { 1e16 };
    let value: f64 = x.into();
    if (1e-4..end).contains(&value.abs()) {
        let mut buffer = zmij::Buffer::new();
        let text = buffer.format_finite(x);
        // A number just between two such texts, as 1138699350921950.25 is:
        // `zmij` takes the even one, `Debug` the larger. Its last bit
        // stands for one decimal more than the text has.
        let bits = value.to_bits();
        let mantissa = bits & ((1 << 52) - 1) | 1 << 52;
        let last_bit = (bits >> 52 & 0x7FF) as i32 - 1075 + mantissa.trailing_zeros() as i32;
        let point = text.rfind('.').unwrap_or(text.len());
        if -last_bit != (text.len() - point) as i32 {
            return then(text);
        }
    }
    long_float_text(x, then)
}

#[cold]
fn long_float_text<R>(x: impl std::fmt::Debug, then: impl FnOnce(&str) -> R) -> R {
    use std::fmt::Write;
    struct Short([u8; 40], usize);
    impl Write for Short {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            let end = self.1 + s.len();
            let room = self.0.get_mut(self.1..end).ok_or(std::fmt::Error)?;
            room.copy_from_slice(s.as_bytes());
            self.1 = end;
            Ok(())
        }
    }
    let mut short = Short([0; 40], 0);
    let text = match write!(short, "{x:?}") {
        Ok(()) => std::str::from_utf8(&short.0[..short.1]).expect("ASCII"),
        Err(_) => return then(&crate::show::float_text(format!("{x:?}"))),
    };
    match text {
        "inf" => then("Infinity"),
        "-inf" => then("-Infinity"),
        _ => then(text),
    }
}

/// A number as `Show` writes it (D6).
#[no_mangle]
pub extern "C" fn hex_show_i64(n: i64) -> *mut Header {
    string_of(digits(n.unsigned_abs(), n < 0, &mut [0; 20]).as_bytes())
}

#[no_mangle]
pub extern "C" fn hex_show_u64(n: u64) -> *mut Header {
    string_of(digits(n, false, &mut [0; 20]).as_bytes())
}

#[no_mangle]
pub extern "C" fn hex_show_f64(x: f64) -> *mut Header {
    with_float_text(x, |text| string_of(text.as_bytes()))
}

#[no_mangle]
pub extern "C" fn hex_show_f32(x: f32) -> *mut Header {
    with_float_text(x, |text| string_of(text.as_bytes()))
}

/// `a` followed by `b`, borrowing both.
///
/// # Safety
///
/// `a` and `b` must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_concat(a: *const Header, b: *const Header) -> *mut Header {
    joined(&[a, b])
}

/// `a`, `b` and `c` one after the other, for a template of three parts
/// (T91), borrowing them.
///
/// # Safety
///
/// Each must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_concat3(
    a: *const Header,
    b: *const Header,
    c: *const Header,
) -> *mut Header {
    joined(&[a, b, c])
}

/// The same for four parts.
///
/// # Safety
///
/// Each must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_concat4(
    a: *const Header,
    b: *const Header,
    c: *const Header,
    d: *const Header,
) -> *mut Header {
    joined(&[a, b, c, d])
}

/// `a`, handed over, followed by the number as `Show` writes it, written
/// straight after the text rather than made into a string first (R17).
///
/// # Safety
///
/// `a` must be a live string of which the caller owns a reference.
#[no_mangle]
pub unsafe extern "C" fn hex_string_append_i64(a: *mut Header, n: i64) -> *mut Header {
    append_bytes(a, digits(n.unsigned_abs(), n < 0, &mut [0; 20]).as_bytes())
}

/// # Safety
///
/// As [`hex_string_append_i64`].
#[no_mangle]
pub unsafe extern "C" fn hex_string_append_u64(a: *mut Header, n: u64) -> *mut Header {
    append_bytes(a, digits(n, false, &mut [0; 20]).as_bytes())
}

/// # Safety
///
/// As [`hex_string_append_i64`].
#[no_mangle]
pub unsafe extern "C" fn hex_string_append_f64(a: *mut Header, x: f64) -> *mut Header {
    with_float_text(x, |text| append_bytes(a, text.as_bytes()))
}

/// # Safety
///
/// As [`hex_string_append_i64`].
#[no_mangle]
pub unsafe extern "C" fn hex_string_append_f32(a: *mut Header, x: f32) -> *mut Header {
    with_float_text(x, |text| append_bytes(a, text.as_bytes()))
}

/// # Safety
///
/// As [`hex_string_append_i64`].
#[no_mangle]
pub unsafe extern "C" fn hex_string_append_bool(a: *mut Header, b: bool) -> *mut Header {
    append_bytes(a, if b { b"true" } else { b"false" })
}

/// The character itself, as in `${c}` (D6).
///
/// # Safety
///
/// As [`hex_string_append_i64`].
#[no_mangle]
pub unsafe extern "C" fn hex_string_append_char(a: *mut Header, c: u32) -> *mut Header {
    let c = char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER);
    append_bytes(a, c.encode_utf8(&mut [0; 4]).as_bytes())
}

/// The length of `object` in bytes (`String.length`, D13).
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_length(object: *const Header) -> i64 {
    bytes(&object).len() as i64
}

/// Whether two strings have the same bytes.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_eq(a: *const Header, b: *const Header) -> bool {
    // The same object, or the same short string; two short strings that
    // differ are not equal, without a look at their bytes (D131).
    std::ptr::eq(a, b) || (!(is_inline(a) && is_inline(b)) && bytes(&a) == bytes(&b))
}

/// -1, 0 or 1 as `a` sorts before, with or after `b`: byte by byte, which
/// for UTF-8 is the order of the characters.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_compare(a: *const Header, b: *const Header) -> i64 {
    bytes(&a).cmp(bytes(&b)) as i64
}

unsafe fn text<V: Value>(object: &V) -> &str {
    std::str::from_utf8_unchecked(bytes(object))
}

fn string(text: &str) -> *mut Header {
    // SAFETY: valid UTF-8 of that length.
    unsafe { hex_string_new(text.as_ptr(), text.len() as u64) }
}

/// White space as JS's `trim` takes it: Unicode's, but with U+FEFF (a byte
/// order mark) and without U+0085 (next line).
fn is_space(c: char) -> bool {
    c.is_whitespace() && c != '\u{85}' || c == '\u{FEFF}'
}

/// `object` without the white space at either end (`String.trim`).
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_trim(object: *const Header) -> *mut Header {
    string(text(&object).trim_matches(is_space))
}

/// The parts of `object` between the places `sep` occurs, empty ones
/// included, so joining them with `sep` gives `object` back
/// (`String.split`, stdlib §8). An empty `sep` splits into characters.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_split(
    object: *const Header,
    sep: *const Header,
) -> *mut Header {
    let (whole, sep) = (text(&object), text(&sep));
    let parts: Vec<*mut Header> = if sep.is_empty() {
        whole
            .chars()
            .map(|c| string(c.encode_utf8(&mut [0; 4])))
            .collect()
    } else {
        whole.split(sep).map(string).collect()
    };
    crate::array::of_objects(&parts)
}

/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_starts_with(
    object: *const Header,
    prefix: *const Header,
) -> bool {
    bytes(&object).starts_with(bytes(&prefix))
}

/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_ends_with(
    object: *const Header,
    suffix: *const Header,
) -> bool {
    bytes(&object).ends_with(bytes(&suffix))
}

/// The characters of `object`, as an `array<char>` (`String.chars`).
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_chars(object: *const Header) -> *mut Header {
    let chars: Vec<u32> = text(&object).chars().map(u32::from).collect();
    let array = crate::array::hex_array_new(chars.len() as u64, 4, false);
    if !chars.is_empty() {
        std::ptr::copy_nonoverlapping(
            chars.as_ptr(),
            crate::array::data(array) as *mut u32,
            chars.len(),
        );
    }
    array
}

/// An index of `String.slice`, as JS reads it: from the end when
/// negative, and clamped to `0..=len` (D92).
fn index_in(index: i64, len: i64) -> i64 {
    if index < 0 {
        (len + index).max(0)
    } else {
        index.min(len)
    }
}

/// Why `String.slice(object, start, end)` cannot be taken, if it cannot:
/// a bound cuts a character, also one of an empty range (D486).
unsafe fn slice_problem(object: *const Header, start: i64, end: i64) -> Option<String> {
    let whole = text(&object);
    let len = whole.len() as i64;
    let (from, to) = (index_in(start, len) as usize, index_in(end, len) as usize);
    for at in [from, to] {
        if !whole.is_char_boundary(at) {
            return Some(format!(
                "slice {from}..{to} cuts the character at byte {at}"
            ));
        }
    }
    None
}

/// The panic message for a slice that [`hex_string_slice`] refused.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_slice_message(
    object: *const Header,
    start: i64,
    end: i64,
) -> *mut Header {
    string(&slice_problem(object, start, end).unwrap_or_default())
}

/// The bytes from `start` to `end` of `object` (`String.slice` and
/// `String.unsafeSlice`), or, when a bound cuts a character,
/// [`BARE_NONE`]: a value that no string is and that counting ignores, as
/// the `None` of an `option<string>`. The check and the copy are one call
/// (T254). `String.slice` returns that value; `String.unsafeSlice` panics
/// with [`hex_string_slice_message`] for the value that is not a string.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_slice(
    object: *const Header,
    start: i64,
    end: i64,
) -> *mut Header {
    let whole = bytes(&object);
    let len = whole.len() as i64;
    let (from, to) = (index_in(start, len) as usize, index_in(end, len) as usize);
    // The bytes after a character's first are 0b10xxxxxx: a boundary is
    // the end or a byte that is not one of them (`is_char_boundary`).
    let boundary = |at: usize| at == whole.len() || (whole[at] as i8) >= -0x40;
    if !(boundary(from) && boundary(to)) {
        return BARE_NONE as *mut Header;
    }
    let part = &whole[from..to.max(from)];
    hex_string_new(part.as_ptr(), part.len() as u64)
}

/// `String.trimStart`.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_trim_start(object: *const Header) -> *mut Header {
    string(text(&object).trim_start_matches(is_space))
}

/// `String.trimEnd`.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_trim_end(object: *const Header) -> *mut Header {
    string(text(&object).trim_end_matches(is_space))
}

/// The byte offset of the first `part` in `object`, or -1.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_index_of(object: *const Header, part: *const Header) -> i64 {
    let (whole, part) = (text(&object), text(&part));
    // One byte, as `Html` escaping looks for (T260): `memchr`, without the
    // setup of a substring search. Such a byte is ASCII, which UTF-8 never
    // uses inside a longer character, so where it is found is a character
    // boundary, as `find` gives.
    if let [byte] = part.as_bytes() {
        return memchr::memchr(*byte, whole.as_bytes()).map_or(-1, |at| at as i64);
    }
    // Longer: `memmem`, which looks for the rarest bytes of the part with
    // vector instructions. It finds the same place as `find`: the first
    // one, and the empty part at 0. A valid UTF-8 part found in valid
    // UTF-8 starts at a character boundary (T254).
    memchr::memmem::find(whole.as_bytes(), part.as_bytes()).map_or(-1, |at| at as i64)
}

/// The byte offset of the last `part` in `object`, or -1.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_last_index_of(
    object: *const Header,
    part: *const Header,
) -> i64 {
    text(&object).rfind(text(&part)).map_or(-1, |at| at as i64)
}

/// `object` with the first `pattern` replaced by `with`, taken as it is
/// (D93).
///
/// # Safety
///
/// All three must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_replace(
    object: *const Header,
    pattern: *const Header,
    with: *const Header,
) -> *mut Header {
    string(&text(&object).replacen(text(&pattern), text(&with), 1))
}

/// `object` with every `pattern` replaced by `with`; an empty pattern
/// matches between every two characters and at both ends, as in JS.
///
/// # Safety
///
/// All three must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_replace_all(
    object: *const Header,
    pattern: *const Header,
    with: *const Header,
) -> *mut Header {
    let (whole, pattern, with) = (text(&object), text(&pattern), bytes(&with));
    if !pattern.is_empty() && with.len() <= pattern.len() {
        // No longer than `object`, which is in memory already; and
        // `str::replace` has a fast path for one byte in place of another.
        return string(&whole.replace(pattern, std::str::from_utf8_unchecked(with)));
    }
    // A longer result can be far larger than the strings it comes from,
    // and the `String` of `str::replace` aborts the process when it cannot
    // grow (B6): it grows here with `try_reserve`, and a size too big to
    // allocate is out of memory. An empty pattern matches at every
    // character boundary, ends included. It starts with room for one
    // replacement, which is what escaping text usually needs.
    let mut out = Vec::new();
    put(&mut out, &[], whole.len().saturating_add(with.len()));
    let mut last = 0;
    for (start, _) in whole.match_indices(pattern) {
        put(&mut out, &whole.as_bytes()[last..start], with.len());
        out.extend_from_slice(with);
        last = start + pattern.len();
    }
    put(&mut out, &whole.as_bytes()[last..], 0);
    string_of(&out)
}

/// Appends `part` to `out`, with room for `more` bytes after it, as `Vec`
/// grows but with `out of memory` where `Vec` would abort the process.
fn put(out: &mut Vec<u8>, part: &[u8], more: usize) {
    let need = part.len().saturating_add(more);
    if out.capacity() - out.len() < need && out.try_reserve(need).is_err() {
        crate::panic::panic_message("out of memory", None)
    }
    out.extend_from_slice(part);
}

/// `String.toUpperCase`: Unicode's full mapping, so `"ß"` gives `"SS"`.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_upper(object: *const Header) -> *mut Header {
    string(&text(&object).to_uppercase())
}

/// `String.toLowerCase`, with a final sigma as `ς`.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_lower(object: *const Header) -> *mut Header {
    string(&text(&object).to_lowercase())
}

/// `object` `count` times; the caller checked that `count` is not negative.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_repeat(object: *const Header, count: i64) -> *mut Header {
    // Not `str::repeat`, which panics inside this `extern "C"` function
    // when the size overflows, and aborts (R7): `String.repeat` checks
    // that first, and a size too big to allocate is out of memory.
    let part = bytes(&object);
    // Nothing, however often: no round for each time.
    let count = match part {
        [] => 0,
        _ => usize::try_from(count).unwrap_or(0),
    };
    let Some(total) = part.len().checked_mul(count) else {
        crate::panic::panic_message("out of memory", None)
    };
    let (repeated, mut at) = new_uninit(total);
    for _ in 0..count {
        std::ptr::copy_nonoverlapping(part.as_ptr(), at, part.len());
        at = at.add(part.len());
    }
    repeated
}

/// `object` padded with `pad`, repeated and cut, to `length` characters
/// (D93): at the start for `padStart`, at the end for `padEnd`. Unchanged
/// when it is that long already or `pad` is empty.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_pad(
    object: *const Header,
    length: i64,
    pad: *const Header,
    at_start: bool,
) -> *mut Header {
    let (whole, pad) = (text(&object), text(&pad));
    let have = whole.chars().count() as i64;
    if have >= length || pad.is_empty() {
        return string(whole);
    }
    // The fill is `pad` whole `times`, then its first `rest` characters,
    // sized before anything is made (B6): a length too big to allocate is
    // `out of memory` (D214), as for `String.repeat`, where collecting
    // into a Rust `String` aborted the process.
    let want = (length - have) as u64;
    let chars = pad.chars().count() as u64;
    let (times, rest) = (want / chars, (want % chars) as usize);
    let cut = pad.char_indices().nth(rest).map_or(pad.len(), |(at, _)| at);
    let Some(total) = (pad.len() as u64)
        .checked_mul(times)
        .and_then(|fill| fill.checked_add((cut + whole.len()) as u64))
        .and_then(|total| usize::try_from(total).ok())
    else {
        crate::panic::panic_message("out of memory", None)
    };
    build(total, |mut at| {
        let mut put = |part: &[u8]| {
            std::ptr::copy_nonoverlapping(part.as_ptr(), at, part.len());
            at = at.add(part.len());
        };
        if !at_start {
            put(whole.as_bytes());
        }
        for _ in 0..times {
            put(pad.as_bytes());
        }
        put(&pad.as_bytes()[..cut]);
        if at_start {
            put(whole.as_bytes());
        }
    })
}

/// The bytes of the string in `value`, which the caller keeps alive: in
/// its object, or, for a short string, in `value` itself, which is why it
/// is given by reference and the bytes last as long as it does (D131).
///
/// # Safety
///
/// `value` must be a live string.
#[inline]
pub unsafe fn bytes<V: Value>(value: &V) -> &[u8] {
    let object = value.address();
    if is_inline(object) {
        let len = (object as usize >> 1) & INLINE_MAX;
        // The seven bytes above the lowest of the value.
        return std::slice::from_raw_parts((value as *const V as *const u8).add(1), len);
    }
    let base = object as *const u8;
    let len = (base.add(HEADER_SIZE) as *const u64).read();
    std::slice::from_raw_parts(base.add(STRING_DATA), len as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, hex_inc, hex_share, live_objects, test_lock};

    /// `String.unsafeSlice` as it was before T254, a check and then a copy, on
    /// `&str`.
    fn slice_reference(text: &str, start: i64, end: i64) -> Option<String> {
        let len = text.len() as i64;
        let (from, to) = (index_in(start, len) as usize, index_in(end, len) as usize);
        (text.is_char_boundary(from) && text.is_char_boundary(to))
            .then(|| text[from..to.max(from)].to_string())
    }

    #[test]
    fn numbers_and_joined_strings_as_d6_writes_them() {
        let _lock = test_lock();
        let live = live_objects();
        let text = |object: *mut Header| {
            // SAFETY: a live string, released once it is read.
            unsafe {
                let text = String::from_utf8(bytes(&object).to_vec()).unwrap();
                hex_dec(object);
                text
            }
        };
        assert_eq!(text(hex_show_i64(-42)), "-42");
        assert_eq!(text(hex_show_u64(u64::MAX)), "18446744073709551615");
        assert_eq!(text(hex_show_f64(1.0)), "1.0");
        assert_eq!(text(hex_show_f64(25.141592653589793)), "25.141592653589793");
        assert_eq!(text(hex_show_f64(1e21)), "1e21");
        assert_eq!(text(hex_show_f64(-0.0)), "-0.0");
        assert_eq!(text(hex_show_f64(f64::NAN)), "NaN");
        assert_eq!(text(hex_show_f64(f64::NEG_INFINITY)), "-Infinity");
        assert_eq!(text(hex_show_f32(1.5)), "1.5");
        let (a, b) = (hex_show_i64(1), string_of(b"a longer string"));
        // SAFETY: live strings.
        unsafe {
            assert_eq!(text(hex_string_concat(a, b)), "1a longer string");
            assert_eq!(text(hex_string_concat3(a, b, a)), "1a longer string1");
            assert_eq!(text(hex_string_concat4(a, a, b, a)), "11a longer string1");
            hex_dec(a);
            hex_dec(b);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn short_floats_are_written_as_debug_does() {
        let text = |x: f64| with_float_text(x, str::to_string);
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        for i in 0..1_000_000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let x = match i % 5 {
                // Any bits; a magnitude where no exponent is written; few
                // decimals; few bits after the point, where two texts may be
                // as near; and a whole number.
                0 => f64::from_bits(seed),
                1 => f64::from_bits(seed % (70 << 52) + (1005 << 52)),
                2 => (seed % 1_000_000) as f64 / 1000.0,
                3 => (seed >> 11) as f64 / (1_u64 << (seed % 60)) as f64,
                _ => (seed >> (seed % 64)) as f64,
            };
            if x.is_finite() {
                assert_eq!(text(x), format!("{x:?}"));
                assert_eq!(text(-x), format!("{:?}", -x));
            }
            let x = f32::from_bits(seed as u32);
            if x.is_finite() {
                let short = with_float_text(x, str::to_string);
                assert_eq!(short, format!("{x:?}"));
            }
        }
        for x in [
            0.0,
            -0.0,
            1e-4,
            9.999999999999999e-5,
            1e16,
            9999999999999998.0,
        ] {
            assert_eq!(text(x), format!("{x:?}"));
        }
    }

    #[test]
    fn slices_and_searches_agree_with_the_plain_functions() {
        let _lock = test_lock();
        let live = live_objects();
        let long = format!("{}needle{}", "abcdefghij".repeat(100), "xyz".repeat(10));
        let texts = [
            "",
            "a",
            "héllo",
            "1234567",
            "12345678",
            "日本語のテキストです、日本語",
            "a😀b😀c",
            &long,
        ];
        let indexes = [
            -100, -9, -8, -7, -3, -2, -1, 0, 1, 2, 3, 4, 7, 8, 9, 15, 100, 1100,
        ];
        unsafe {
            for text in texts {
                let object = string(text);
                for &start in &indexes {
                    for &end in &indexes {
                        let made = hex_string_slice(object, start, end);
                        match slice_reference(text, start, end) {
                            Some(part) => assert_eq!(owned(made), part, "{text:?} {start} {end}"),
                            None => {
                                assert_eq!(
                                    made, BARE_NONE as *mut Header,
                                    "{text:?} {start} {end}"
                                );
                                let message = owned(hex_string_slice_message(object, start, end));
                                assert!(message.contains("cuts the character"), "{message}");
                            }
                        }
                    }
                }
                let parts = [
                    "",
                    "a",
                    "é",
                    "llo",
                    "needle",
                    "xyz",
                    "zzzz",
                    "10",
                    "ab",
                    "😀",
                    "😀b",
                    "のテ",
                    "語",
                    "jneedlex",
                    "abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijneedle",
                    "xyzxyzxyzxyzxyzxyzxyzxyzxyzxyzx",
                ];
                for part in parts {
                    let needle = string(part);
                    let expected = text.find(part).map_or(-1, |at| at as i64);
                    assert_eq!(
                        hex_string_index_of(object, needle),
                        expected,
                        "{text:?} {part:?}"
                    );
                    hex_dec(needle);
                }
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn copies_the_bytes() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let text = "héllo, wörld";
            let s = hex_string_new(text.as_ptr(), text.len() as u64);
            assert_eq!(bytes(&s), text.as_bytes());
            assert_eq!(hex_string_length(s), 14);
            assert_eq!((*s).size, (STRING_DATA + text.len()) as u64);
            hex_dec(s);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn a_short_string_is_held_in_its_value() {
        // D131: up to seven bytes are in the value, with nothing
        // allocated, counted or shared, and read as any other string.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            for text in ["", "a", "héllo", "1234567"] {
                let s = hex_string_new(text.as_ptr(), text.len() as u64);
                assert!(is_inline(s), "{text}");
                assert_eq!(live_objects(), live, "{text}");
                assert_eq!(bytes(&s), text.as_bytes());
                assert_eq!(hex_string_length(s), text.len() as i64);
                hex_inc(s);
                hex_share(s);
                hex_dec(s);
                hex_dec(s);
                assert!(!crate::object::hex_is_unique(s));
                // The same text in an object is the same string.
                let object = string_object(text.as_bytes());
                assert!(!is_inline(object));
                assert!(hex_string_eq(s, object) && hex_string_eq(object, s));
                assert_eq!(hex_string_compare(s, object), 0);
                assert_eq!(
                    crate::hash::hex_hash_string(super::text(&s)),
                    crate::hash::hex_hash_string(super::text(&object))
                );
                hex_dec(object);
            }
            let a = hex_string_new("abc".as_ptr(), 3);
            let b = hex_string_new("abd".as_ptr(), 3);
            assert!(!hex_string_eq(a, b));
            assert_eq!(hex_string_compare(a, b), -1);
            // Eight bytes are an object.
            let long = hex_string_new("12345678".as_ptr(), 8);
            assert!(!is_inline(long));
            // An append that stays short makes no object; one that does
            // not makes an object with the text of both.
            let abcd = hex_string_append(a, hex_string_new("d".as_ptr(), 1));
            assert!(is_inline(abcd));
            assert_eq!(bytes(&abcd), b"abcd");
            let grown = hex_string_append(abcd, long);
            assert!(!is_inline(grown));
            assert_eq!(bytes(&grown), b"abcd12345678");
            hex_dec(grown);
            hex_dec(long);
            // The parts of a longer string that are short are values too.
            let comma = hex_string_new(",".as_ptr(), 1);
            let list = string_object(b"ab,cdefghijkl,");
            let parts = hex_string_split(list, comma);
            assert!(is_inline(crate::array::object_at(parts, 0)));
            assert!(!is_inline(crate::array::object_at(parts, 1)));
            assert!(is_inline(crate::array::object_at(parts, 2)));
            assert_eq!(strings_of(parts), ["ab", "cdefghijkl", ""]);
            hex_dec(list);
        }
        assert_eq!(live_objects(), live);
    }

    fn owned(object: *mut Header) -> String {
        let s = unsafe { text(&object) }.to_string();
        unsafe { hex_dec(object) };
        s
    }

    fn strings_of(array: *mut Header) -> Vec<String> {
        let parts = (0..unsafe { crate::array::len(array) })
            .map(|i| unsafe { text(&crate::array::object_at(array, i)) }.to_string())
            .collect();
        unsafe { hex_dec(array) };
        parts
    }

    #[test]
    fn trimming_takes_the_white_space_of_js() {
        let _lock = test_lock();
        // What JS's `trim` removes: the control characters 9 to 13, U+FEFF
        // and Unicode's space separators, and nothing else.
        let spaces: String = (0..=char::MAX as u32)
            .filter_map(char::from_u32)
            .filter(|c| is_space(*c))
            .collect();
        assert_eq!(
            spaces,
            "\t\n\u{b}\u{c}\r \u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\
             \u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\
             \u{205f}\u{3000}\u{feff}"
        );
        unsafe {
            let s = string("\u{feff}\u{85} a \u{85}\u{feff}");
            assert_eq!(owned(hex_string_trim(s)), "\u{85} a \u{85}");
            assert_eq!(owned(hex_string_trim_start(s)), "\u{85} a \u{85}\u{feff}");
            assert_eq!(owned(hex_string_trim_end(s)), "\u{feff}\u{85} a \u{85}");
            hex_dec(s);
        }
    }

    #[test]
    fn the_string_module() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let s = string("  héllo, wörld \n");
            let comma = string(",");
            let empty = string("");
            assert_eq!(owned(hex_string_trim(s)), "héllo, wörld");
            assert_eq!(
                strings_of(hex_string_split(s, comma)),
                ["  héllo", " wörld \n"]
            );
            assert_eq!(strings_of(hex_string_split(comma, comma)), ["", ""]);
            assert_eq!(strings_of(hex_string_split(empty, comma)), [""]);
            let he = string("hé");
            assert_eq!(strings_of(hex_string_split(he, empty)), ["h", "é"]);
            let prefix = string("  h");
            assert!(hex_string_starts_with(s, prefix));
            hex_dec(prefix);
            assert!(hex_string_ends_with(s, empty));
            assert!(!hex_string_ends_with(comma, s));
            let chars = hex_string_chars(he);
            assert_eq!(crate::array::len(chars), 2);
            assert_eq!(
                (crate::array::data(chars) as *const u32).add(1).read(),
                'é' as u32
            );
            hex_dec(chars);
            // "hé" is `h`, then `é` in two bytes.
            assert_eq!(owned(hex_string_slice(he, 0, 1)), "h");
            assert_eq!(owned(hex_string_slice(he, 1, 3)), "é");
            assert_eq!(hex_string_slice(he, 0, 2), BARE_NONE as *mut Header);
            assert_eq!(
                owned(hex_string_slice_message(he, 0, 2)),
                "slice 0..2 cuts the character at byte 2"
            );
            // As in JS: negative from the end, clamped, empty backwards.
            assert_eq!(owned(hex_string_slice(he, 1, 9)), "é");
            assert_eq!(owned(hex_string_slice(he, -2, 3)), "é");
            assert_eq!(owned(hex_string_slice(he, -9, 1)), "h");
            assert_eq!(owned(hex_string_slice(he, 3, 1)), "");
            // Either bound of an empty range may cut a character (D486).
            assert_eq!(hex_string_slice(he, 2, 1), BARE_NONE as *mut Header);
            assert_eq!(hex_string_slice(he, 3, 2), BARE_NONE as *mut Header);
            assert_eq!(hex_string_slice(he, 0, -1), BARE_NONE as *mut Header);
            assert_eq!(
                owned(hex_string_slice_message(he, 0, -1)),
                "slice 0..2 cuts the character at byte 2"
            );
            let ab = string("añb");
            let checks = [(&ab, 0, -1, "añ"), (&ab, -1, 9, "b")];
            for (text, start, end, part) in checks {
                assert_eq!(owned(hex_string_slice(*text, start, end)), part);
            }
            let x = string("x");
            let pairs = [
                (hex_string_trim_start(s), "héllo, wörld \n"),
                (hex_string_trim_end(s), "  héllo, wörld"),
                (hex_string_upper(ab), "AÑB"),
                (hex_string_replace(s, comma, x), "  héllox wörld \n"),
                (hex_string_repeat(x, 3), "xxx"),
                (hex_string_repeat(x, 0), ""),
                (hex_string_repeat(empty, i64::MAX), ""),
                (hex_string_pad(x, 3, he, true), "héx"),
                (hex_string_pad(x, 4, he, false), "xhéh"),
                (hex_string_pad(ab, 2, x, true), "añb"),
                (hex_string_pad(x, 3, empty, true), "x"),
                (hex_string_replace_all(he, empty, x), "xhxéx"),
            ];
            for (made, expected) in pairs {
                assert_eq!(owned(made), expected);
            }
            let csv = string("a,b,,c");
            let pair = string(",,");
            assert_eq!(hex_string_index_of(csv, pair), 3);
            assert_eq!(hex_string_last_index_of(csv, comma), 4);
            assert_eq!(hex_string_index_of(csv, x), -1);
            assert_eq!(hex_string_index_of(csv, empty), 0);
            assert_eq!(hex_string_last_index_of(csv, empty), 6);
            // Byte offsets (D13): `ö` is after the two bytes of `é`.
            let o = string("ö");
            assert_eq!(hex_string_index_of(s, o), 11);
            // One byte (T260): after `é`, in bytes; and not found.
            assert_eq!(hex_string_index_of(s, comma), 8);
            assert_eq!(hex_string_index_of(he, x), -1);
            assert_eq!(hex_string_index_of(csv, comma), 1);
            for object in [csv, pair, o] {
                hex_dec(object);
            }
            hex_dec(x);
            hex_dec(ab);
            for object in [s, comma, empty, he] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn pads_and_replacements_are_sized_before_they_are_written() {
        // B6: the result is sized first, then written into one string,
        // so the bytes written must be the size exactly: a pad cut after
        // characters of 1, 2 and 3 bytes, short results in the value and
        // long ones in an object, and replacements that remove, grow, and
        // match at both ends.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let ab = string("ab");
            let pad = string("éx€");
            let dash = string("-");
            let empty = string("");
            let long = string("a long text, past seven bytes");
            let with = string("<->");
            let cases = [
                (hex_string_pad(ab, 7, pad, true), "éx€éxab".to_string()),
                (hex_string_pad(ab, 7, pad, false), "abéx€éx".to_string()),
                (hex_string_pad(ab, 3, pad, false), "abé".to_string()),
                (hex_string_pad(ab, 5, pad, true), "éx€ab".to_string()),
                (
                    hex_string_pad(ab, 20, pad, true),
                    format!("{}ab", "éx€".repeat(6)),
                ),
                (hex_string_pad(ab, 9, dash, false), "ab-------".to_string()),
                (
                    hex_string_pad(long, 31, dash, true),
                    "--a long text, past seven bytes".to_string(),
                ),
                (hex_string_pad(ab, i64::MIN, pad, true), "ab".to_string()),
                (
                    hex_string_replace_all(long, ab, with),
                    "a long text, past seven bytes".to_string(),
                ),
                (
                    hex_string_replace_all(long, string("a"), empty),
                    " long text, pst seven bytes".to_string(),
                ),
                (
                    hex_string_replace_all(long, string(" "), with),
                    "a<->long<->text,<->past<->seven<->bytes".to_string(),
                ),
                (
                    hex_string_replace_all(dash, dash, long),
                    "a long text, past seven bytes".to_string(),
                ),
                (
                    hex_string_replace_all(string("--a--"), dash, with),
                    "<-><->a<-><->".to_string(),
                ),
                (
                    hex_string_replace_all(empty, empty, with),
                    "<->".to_string(),
                ),
                (
                    hex_string_replace_all(pad, empty, dash),
                    "-é-x-€-".to_string(),
                ),
            ];
            for (made, expected) in cases {
                assert_eq!(owned(made), expected);
            }
            for object in [ab, pad, dash, empty, long, with] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn equal_bytes_are_equal_strings() {
        let _lock = test_lock();
        unsafe {
            let a = hex_string_new("GET".as_ptr(), 3);
            let b = hex_string_new("GET".as_ptr(), 3);
            let c = hex_string_new("GE".as_ptr(), 2);
            assert!(hex_string_eq(a, b));
            assert!(hex_string_eq(a, a));
            assert!(!hex_string_eq(a, c));
            assert_eq!(hex_string_compare(a, b), 0);
            assert_eq!(hex_string_compare(c, a), -1);
            assert_eq!(hex_string_compare(a, c), 1);
            hex_dec(a);
            hex_dec(b);
            hex_dec(c);
        }
    }

    #[test]
    fn a_string_nothing_else_holds_grows_in_place() {
        // R17: appending to a string the caller alone holds writes in it
        // while it has the room, and gives it more than it asked for when
        // it has none, so a loop of appends does not copy it every time.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let part = string("ab");
            let mut s = string("");
            let mut moves = 0;
            for i in 1..=10_000 {
                let before = s;
                s = hex_string_append(s, part);
                moves += usize::from(s != before);
                assert_eq!(bytes(&s).len(), 2 * i);
            }
            assert!(moves < 40, "{moves} copies for 10000 appends");
            assert!(text(&s).bytes().step_by(2).all(|b| b == b'a'));
            assert_eq!((*s).rc, 1);
            // With room asked for first, the parts after it all fit.
            let t = hex_string_start(part, 30);
            let u = hex_string_append4(t, part, s, part);
            assert_ne!(u, t);
            hex_dec(u);
            let t = hex_string_reserve(hex_string_with(0), 40);
            let mut u = hex_string_append3(t, part, part);
            u = hex_string_append_i64(u, i64::MIN);
            u = hex_string_append_u64(u, u64::MAX);
            u = hex_string_append_bool(u, false);
            u = hex_string_append_char(u, 'é' as u32);
            assert_eq!(u, t);
            assert_eq!(
                text(&u),
                "abab-922337203685477580818446744073709551615falseé"
            );
            u = hex_string_append_f64(u, -0.0);
            u = hex_string_append_f64(u, 1e21);
            u = hex_string_append_f64(u, f64::NEG_INFINITY);
            u = hex_string_append_f32(u, 0.1);
            u = hex_string_append_f64(u, f64::NAN);
            u = hex_string_append_i64(u, 0);
            assert!(
                text(&u).ends_with("é-0.01e21-Infinity0.1NaN0"),
                "{}",
                text(&u)
            );
            for object in [part, s, u] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn a_string_something_else_holds_is_copied() {
        // A literal, a string with another reference, and one another
        // thread may still hold are left as they are.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let part = string("!");
            let held = hex_string_reserve(string("held"), 64);
            hex_inc(held);
            let copy = hex_string_append(held, part);
            assert_ne!(copy, held);
            assert_eq!((text(&held), text(&copy)), ("held", "held!"));
            assert_eq!((*held).rc, 1);
            // The size they make, with no room kept.
            assert_eq!((*copy).size, (STRING_DATA + 5) as u64);

            hex_share(held);
            hex_inc(held);
            let copy2 = hex_string_append_i64(held, 7);
            assert_ne!(copy2, held);
            assert_eq!((text(&held), text(&copy2)), ("held", "held7"));
            // The last reference to a shared one: its owner's again.
            let same = hex_string_append(held, part);
            assert_eq!(same, held);
            assert_eq!((text(&same), (*same).rc), ("held!", 1));

            static LITERAL: StaticString = StaticString {
                header: Header {
                    rc: crate::object::STATIC_RC,
                    size: (STRING_DATA + 8) as u64,
                    drop: None,
                },
                len: 2,
                bytes: *b"hi      ",
            };
            let literal = &LITERAL as *const StaticString as *mut Header;
            let hi = hex_string_append(literal, part);
            assert_eq!(text(&hi), "hi!");
            assert_eq!(text(&literal), "hi");
            let hi2 = hex_string_reserve(literal, 3);
            assert_ne!(hi2, literal);
            assert_eq!(text(&hi2), "hi");
            for object in [part, copy, copy2, same, hi, hi2] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[repr(C)]
    struct StaticString {
        header: Header,
        len: u64,
        bytes: [u8; 8],
    }
    // SAFETY: never changed: its count says it is a literal.
    unsafe impl Sync for StaticString {}
}
