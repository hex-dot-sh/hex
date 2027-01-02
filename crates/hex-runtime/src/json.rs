//! `Json.print` (T91, D48): the text of a `Json.t` in one buffer. The
//! stdlib (`lib/core/Json.hex`) builds the value and parses; printing it in
//! Hex made a string for every character it quoted and every value.
//!
//! A value is the compiler's object for a constructor of the stdlib's
//! `node`, in the order declared: `Null`, `Boolean(bool)`, `Integer(int)`,
//! `Number(float)`, `Text(string)`, `List(array<node>)`,
//! `Fields(array<(string, node)>)` and `Unsigned(u64)`: a tag after the
//! header, then the field.
//! A member is a tuple of the key and the value.
//!
//! `Json.parse` reads a text onto a tape (`crate::json_read`), from which
//! the stdlib's readers take the values a type asks for, with no object
//! made for the others. What `Json.toJson` makes is text already, written
//! by the `hex_json_append_*` functions.

use std::cell::Cell;

use crate::array::{len, object_at};
use crate::json_read::{plain_end, Tape};
use crate::object::{hex_inc, Header, HEADER_SIZE};
use crate::string::{bytes, digits, string_of, with_float_text, Writer};

const FIELD: usize = HEADER_SIZE + 8;

unsafe fn tag(object: *const Header) -> u32 {
    crate::object::constructor(object) as u32
}

unsafe fn field<T>(object: *const Header, at: usize) -> T {
    ((object as *const u8).add(FIELD + at) as *const T).read()
}

/// Where JSON is written.
pub trait Out {
    fn push(&mut self, byte: u8);
    fn extend_from_slice(&mut self, text: &[u8]);

    /// Writes `text`, in which nothing needs escaping, between quotes, and
    /// a `:` after it when it is a `key`.
    #[inline]
    fn quoted(&mut self, text: &[u8], key: bool) {
        self.push(b'"');
        self.extend_from_slice(text);
        self.push(b'"');
        if key {
            self.push(b':');
        }
    }
}

impl Out for Vec<u8> {
    fn push(&mut self, byte: u8) {
        Vec::push(self, byte);
    }

    fn extend_from_slice(&mut self, text: &[u8]) {
        Vec::extend_from_slice(self, text);
    }
}

impl Out for Writer {
    #[inline]
    fn push(&mut self, byte: u8) {
        Writer::write(self, &[byte]);
    }

    #[inline]
    fn extend_from_slice(&mut self, text: &[u8]) {
        Writer::write(self, text);
    }

    #[inline]
    fn quoted(&mut self, text: &[u8], key: bool) {
        self.write_quoted(text, key);
    }
}

/// What is left to write, last first.
enum Step {
    Value(*const Header),
    Member(*const Header),
    Raw(&'static [u8]),
}

/// Where a value of a `document` is: `Read(document, at)`.
#[derive(Clone, Copy)]
struct Place<'a> {
    tape: &'a [u64],
    text: &'a [u8],
}

impl<'a> Place<'a> {
    /// The document of the node `read`, and where in its tape the value is.
    ///
    /// # Safety
    ///
    /// `read` must be a live `Read`, kept for as long as the place is used.
    unsafe fn of(read: &'a *const Header) -> (Place<'a>, usize) {
        let document = (*read as *const u8).add(FIELD) as *const *const Header;
        let parts = &*((*document as *const u8).add(FIELD) as *const [*const Header; 2]);
        (
            Place::in_document(&parts[0], &parts[1]),
            field::<u64>(*read, 8) as usize,
        )
    }

    /// The document of a tape and the text it was read from.
    ///
    /// # Safety
    ///
    /// Both must be live, and kept for as long as the place is used.
    unsafe fn in_document(tape: &'a *const Header, text: &'a *const Header) -> Place<'a> {
        Place {
            tape: std::slice::from_raw_parts(
                crate::array::data(*tape) as *const u64,
                len(*tape) as usize,
            ),
            text: bytes(text),
        }
    }

    fn string(&self, at: usize) -> &'a [u8] {
        let (start, len) = (
            self.tape[at + 1] as usize,
            (self.tape[at] >> KIND_BITS) as usize,
        );
        let from = if self.tape[at] & SIDE == 0 {
            self.text
        } else {
            self.side()
        };
        &from[start..start + len]
    }

    /// The text of the strings that had an escape: the words of the tape
    /// after those of the document's value.
    fn side(&self) -> &'a [u8] {
        let end = match self.tape[0] & KIND {
            LIST | FIELDS => self.tape[1] as usize,
            _ => 2,
        };
        let words = &self.tape[end..];
        // SAFETY: the bytes of the words.
        unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), words.len() * 8) }
    }

    /// Writes the value at `at`, which ends before the next one.
    fn write(&self, out: &mut impl Out, at: usize) {
        // The containers that are open: where each ends, and its bracket.
        let mut open: Vec<(usize, u8)> = Vec::new();
        let mut at = at;
        // Whether the next value is the first in its container, or follows
        // its key.
        let mut first = true;
        loop {
            while let Some(&(end, close)) = open.last() {
                if at < end {
                    break;
                }
                out.push(close);
                open.pop();
                first = false;
            }
            if open.is_empty() && !first {
                return;
            }
            if !first {
                out.push(b',');
            }
            if let Some((_, b'}')) = open.last() {
                quote_as(out, self.string(at), true);
                at += 2;
            }
            first = false;
            let (word, value) = (self.tape[at], self.tape[at + 1]);
            match word & KIND {
                NULL => out.extend_from_slice(b"null"),
                BOOLEAN if value != 0 => out.extend_from_slice(b"true"),
                BOOLEAN => out.extend_from_slice(b"false"),
                INTEGER => write_int(out, value as i64),
                UNSIGNED => out.extend_from_slice(digits(value, false, &mut [0; 20])),
                NUMBER => write_float(out, f64::from_bits(value), false),
                TEXT => quote(out, self.string(at)),
                kind => {
                    let (bracket, close) = if kind == LIST {
                        (b'[', b']')
                    } else {
                        (b'{', b'}')
                    };
                    out.push(bracket);
                    open.push((value as usize, close));
                    first = true;
                }
            }
            at += 2;
        }
    }
}

fn write_int(out: &mut impl Out, n: i64) {
    out.extend_from_slice(digits(n.unsigned_abs(), n < 0, &mut [0; 20]));
}

/// A `float` as JSON. NaN and the infinities have no JSON form (reference
/// §8) and are `null`, but in the text of a `Written` (`written`), from
/// which the value may be read again, they are a byte no JSON text has.
fn write_float(out: &mut impl Out, x: f64, written: bool) {
    if x.is_finite() {
        with_float_text(x, |text| out.extend_from_slice(text));
    } else if !written {
        out.extend_from_slice(b"null");
    } else if x.is_nan() {
        out.push(WRITTEN_NAN);
    } else if x > 0.0 {
        out.push(WRITTEN_INFINITY);
    } else {
        out.push(WRITTEN_NEGATIVE);
    }
}

const WRITTEN_NAN: u8 = 1;
const WRITTEN_INFINITY: u8 = 2;
const WRITTEN_NEGATIVE: u8 = 3;

/// Whether the text of a `Written` has a number JSON has no form for.
fn unprintable(text: &[u8]) -> bool {
    memchr::memchr3(WRITTEN_NAN, WRITTEN_INFINITY, WRITTEN_NEGATIVE, text).is_some()
}

/// `text` as a JSON string: only `"`, `\` and control characters are
/// escaped (D48).
#[inline]
pub fn quote(out: &mut impl Out, text: &[u8]) {
    quote_as(out, text, false);
}

/// [`quote`], with a `:` after it when it is a `key`.
#[inline]
fn quote_as(out: &mut impl Out, text: &[u8], key: bool) {
    let end = plain_end(text, 0);
    if end == text.len() {
        out.quoted(text, key);
    } else {
        escape(out, text, end);
        if key {
            out.push(b':');
        }
    }
}

/// `text` as a JSON string, whose first byte to escape is at `first`.
#[inline(never)]
fn escape(out: &mut impl Out, text: &[u8], first: usize) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push(b'"');
    let mut plain = 0;
    let mut next = first;
    loop {
        let i = next;
        out.extend_from_slice(&text[plain..i]);
        let Some(&b) = text.get(i) else { break };
        let escaped: &[u8] = match b {
            b'"' => b"\\\"",
            b'\\' => b"\\\\",
            b'\n' => b"\\n",
            b'\r' => b"\\r",
            b'\t' => b"\\t",
            8 => b"\\b",
            12 => b"\\f",
            _ => b"",
        };
        plain = i + 1;
        next = plain_end(text, plain);
        if escaped.is_empty() {
            out.extend_from_slice(b"\\u00");
            out.push(HEX[(b >> 4) as usize]);
            out.push(HEX[(b & 15) as usize]);
        } else {
            out.extend_from_slice(escaped);
        }
    }
    out.push(b'"');
}

/// The compact text of `json`, a `Json.t` (`Json.print`, D48).
///
/// # Safety
///
/// `json` must be a live object of the stdlib's `node`.
#[no_mangle]
pub unsafe extern "C" fn hex_json_print(json: *const Header) -> *mut Header {
    if tag(json) as u64 == WRITTEN {
        // Its text is the value's, unless a number in it prints as `null`.
        let text = field::<*mut Header>(json, 0);
        if !unprintable(bytes(&text)) {
            hex_inc(text);
            return text;
        }
    }
    let mut out = Vec::with_capacity(64);
    write(&mut out, json, false);
    string_of(&out)
}

/// Writes `json`; `written` as for [`write_float`].
unsafe fn write(out: &mut impl Out, json: *const Header, written: bool) {
    // A stack of its own, so nesting as deep as memory allows writes.
    let mut steps = Vec::new();
    let mut next = Some(Step::Value(json));
    while let Some(step) = next.take().or_else(|| steps.pop()) {
        let value = match step {
            Step::Raw(text) => {
                out.extend_from_slice(text);
                continue;
            }
            Step::Member(pair) => {
                quote_as(out, bytes(&field::<*const Header>(pair, 0)), true);
                field::<*const Header>(pair, 8)
            }
            Step::Value(value) => value,
        };
        match tag(value) as u64 {
            NULL => out.extend_from_slice(b"null"),
            BOOLEAN => {
                let text: &[u8] = if field::<u8>(value, 0) != 0 {
                    b"true"
                } else {
                    b"false"
                };
                out.extend_from_slice(text);
            }
            INTEGER => write_int(out, field::<i64>(value, 0)),
            UNSIGNED => {
                out.extend_from_slice(digits(field::<u64>(value, 0), false, &mut [0; 20]));
            }
            NUMBER => write_float(out, field::<f64>(value, 0), written),
            TEXT => quote(out, bytes(&field::<*const Header>(value, 0))),
            tag @ (LIST | FIELDS) => {
                let items = field::<*const Header>(value, 0);
                let (open, close): (u8, &'static [u8]) = if tag == LIST {
                    (b'[', b"]")
                } else {
                    (b'{', b"}")
                };
                out.push(open);
                steps.push(Step::Raw(close));
                for i in (0..len(items)).rev() {
                    let item = object_at(items, i);
                    steps.push(if tag == LIST {
                        Step::Value(item)
                    } else {
                        Step::Member(item)
                    });
                    if i > 0 {
                        steps.push(Step::Raw(b","));
                    }
                }
            }
            WRITTEN => {
                let text = field::<*const Header>(value, 0);
                let text = bytes(&text);
                if written || !unprintable(text) {
                    out.extend_from_slice(text);
                    continue;
                }
                for &b in text {
                    if (WRITTEN_NAN..=WRITTEN_NEGATIVE).contains(&b) {
                        out.extend_from_slice(b"null");
                    } else {
                        out.push(b);
                    }
                }
            }
            READ => {
                let (place, at) = Place::of(&value);
                place.write(out, at);
            }
            _ => unreachable!("a node that prints"),
        }
    }
}

thread_local! {
    /// Room for the words of this thread's next tape.
    static WORDS: Cell<Vec<u64>> = const { Cell::new(Vec::new()) };
}

/// The most words a thread keeps room for between parses.
const WORDS_KEPT: usize = 8 << 10;

/// How deep values may nest, as the stdlib's parser allows (D48).
pub(crate) const DEEPEST: u32 = 128;

/// The tags of `node`, in the order the stdlib declares them.
pub(crate) const NULL: u64 = 0;
pub(crate) const BOOLEAN: u64 = 1;
pub(crate) const INTEGER: u64 = 2;
pub(crate) const NUMBER: u64 = 3;
pub(crate) const TEXT: u64 = 4;
pub(crate) const LIST: u64 = 5;
pub(crate) const FIELDS: u64 = 6;
pub(crate) const UNSIGNED: u64 = 7;

/// A text of no value: where the constructors of `node` that hold text
/// are, after `Unread` (8), which never gets here.
const WRITTEN: u64 = WRITTEN_TAG as u64;
/// For the compiler (`hex_codegen::json`).
pub const WRITTEN_TAG: u32 = 9;
const READ: u64 = 10;

// The tape of a document (`lib/core/Json.hex`, `document`): two words for
// each value, in the order of the text, and for each key of an object,
// just before its value. The first word is the value's kind, one of the
// tags above, and above `KIND_BITS` the length of a string or the count of
// a container; the second is the number, where the string starts, or
// where in the tape the container ends. The strings that had an escape are
// written one after another behind the last value, and the kind of each has
// `SIDE` set: it starts that many bytes after it.
pub(crate) const KIND: u64 = 7;
pub(crate) const SIDE: u64 = 8;
pub(crate) const KIND_BITS: u32 = 4;

/// The tape of the JSON text `text`, an `array<int>`, as the module's
/// `document` holds it. Empty when the stdlib's parser has to read the
/// text, also for the error (`crate::json_read`, T97).
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_json_parse(text: *const Header) -> *mut Header {
    // The words of the last text's tape, to write this one's in.
    let mut tape = Tape::new(bytes(&text), WORDS.with(Cell::take));
    tape.read();
    let made = crate::array::of_words(&tape.words);
    if tape.words.capacity() <= WORDS_KEPT {
        WORDS.with(|words| words.set(tape.words));
    }
    made
}

/// The `float` whose bits are `bits`.
#[no_mangle]
pub extern "C" fn hex_json_float(bits: i64) -> f64 {
    f64::from_bits(bits as u64)
}

/// Where the key `key` of the object at `object` in the document of `tape`
/// and `text` is, looking at `cursor` first, where it is when the keys come
/// in the order they are asked for; -1 when there is none.
///
/// # Safety
///
/// `tape` must be one that [`hex_json_parse`] made of `text`, both live,
/// and `key` a live string; an object must be at `object`, and `cursor` be
/// one of its keys, its end or less than 0.
#[no_mangle]
pub unsafe extern "C" fn hex_json_place(
    tape: *const Header,
    text: *const Header,
    object: i64,
    cursor: i64,
    key: *const Header,
) -> i64 {
    let (place, key) = (Place::in_document(&tape, &text), bytes(&key));
    let end = place.tape[object as usize + 1] as usize;
    if cursor >= 0 && (cursor as usize) < end && place.string(cursor as usize) == key {
        return cursor;
    }
    let mut at = object as usize + 2;
    while at < end {
        if place.string(at) == key {
            return at as i64;
        }
        at = match place.tape[at + 2] & KIND {
            LIST | FIELDS => place.tape[at + 3] as usize,
            _ => at + 4,
        };
    }
    -1
}

/// The string at `at` in the document of `tape` and `text`.
///
/// # Safety
///
/// As [`hex_json_place`], with a string at `at`.
#[no_mangle]
pub unsafe extern "C" fn hex_json_piece(
    tape: *const Header,
    text: *const Header,
    at: i64,
) -> *mut Header {
    string_of(Place::in_document(&tape, &text).string(at as usize))
}

/// A text with the bracket `open`, and room for what is written after it.
#[no_mangle]
pub extern "C" fn hex_json_append_open(open: i64) -> *mut Header {
    // SAFETY: a new string, handed over.
    unsafe {
        let mut out = Writer::of(crate::string::hex_string_with(ROOM));
        out.push(open as u8);
        out.done()
    }
}

/// The room a `Written` starts with: most small records fit.
const ROOM: u64 = 160;

/// `text`, handed over, and `key` and a `:` after it, with a `,` before
/// them if something was written in this object.
///
/// # Safety
///
/// Both must be live strings; the caller owns a reference to `text`.
#[no_mangle]
pub unsafe extern "C" fn hex_json_append_key(text: *mut Header, key: *const Header) -> *mut Header {
    let mut out = Writer::of(text);
    comma(&mut out);
    quote_as(&mut out, bytes(&key), true);
    out.done()
}

/// `text`, handed over, and the value `json` after it, which a `,` parts
/// from an item before it.
///
/// # Safety
///
/// `text` must be a live string the caller owns a reference to, and `json`
/// a live node.
#[no_mangle]
pub unsafe extern "C" fn hex_json_append_value(
    text: *mut Header,
    json: *const Header,
) -> *mut Header {
    let mut out = after(text);
    write(&mut out, json, true);
    out.done()
}

/// Goes on after `text`, in an object or an array.
#[inline]
unsafe fn after(text: *mut Header) -> Writer {
    let mut out = Writer::of(text);
    comma(&mut out);
    out
}

/// `text`, handed over, and the bracket `open` after it: a container
/// inside another (`hex_codegen::json`).
///
/// # Safety
///
/// As [`hex_json_append_close`].
#[no_mangle]
pub unsafe extern "C" fn hex_json_append_begin(text: *mut Header, open: i64) -> *mut Header {
    let mut out = after(text);
    out.push(open as u8);
    out.done()
}

/// As [`hex_json_append_value`], for an `int` with no node around it.
///
/// # Safety
///
/// As [`hex_json_append_close`], and so for the next ones.
#[no_mangle]
pub unsafe extern "C" fn hex_json_append_int(text: *mut Header, x: i64) -> *mut Header {
    let mut out = after(text);
    write_int(&mut out, x);
    out.done()
}

/// For a `float`.
///
/// # Safety
///
/// As [`hex_json_append_int`].
#[no_mangle]
pub unsafe extern "C" fn hex_json_append_float(text: *mut Header, x: f64) -> *mut Header {
    let mut out = after(text);
    write_float(&mut out, x, true);
    out.done()
}

/// For a `bool`.
///
/// # Safety
///
/// As [`hex_json_append_int`].
#[no_mangle]
pub unsafe extern "C" fn hex_json_append_bool(text: *mut Header, x: bool) -> *mut Header {
    let mut out = after(text);
    out.extend_from_slice(if x { b"true" } else { b"false" });
    out.done()
}

/// For a `string`.
///
/// # Safety
///
/// As [`hex_json_append_int`]; `x` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_json_append_string(
    text: *mut Header,
    x: *const Header,
) -> *mut Header {
    let mut out = after(text);
    quote(&mut out, bytes(&x));
    out.done()
}

/// `text`, handed over, and the bracket `close` after it.
///
/// # Safety
///
/// As [`hex_json_append_key`].
#[no_mangle]
pub unsafe extern "C" fn hex_json_append_close(text: *mut Header, close: i64) -> *mut Header {
    let mut out = Writer::of(text);
    out.push(close as u8);
    out.done()
}

/// A `,`, except right after a bracket that opens an object or an array,
/// or the `:` of a key: no value ends with one of those.
#[inline]
fn comma(out: &mut Writer) {
    if !matches!(out.last(), Some(b'{' | b'[' | b':')) {
        out.push(b',');
    }
}

/// The characters of `chars` from `start` to `end`, as a string: for the
/// parser, which collects characters (T91).
///
/// # Safety
///
/// `chars` must be a live array of `char`, and `start..end` within it.
#[no_mangle]
pub unsafe extern "C" fn hex_chars_string(
    chars: *const Header,
    start: i64,
    end: i64,
) -> *mut Header {
    let data = crate::array::data(chars) as *const u32;
    let mut out = Vec::with_capacity((end - start).max(0) as usize);
    for i in start..end {
        let c = char::from_u32(data.add(i as usize).read()).unwrap_or(char::REPLACEMENT_CHARACTER);
        out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }
    string_of(&out)
}

/// The document of `tape` and `text` printed, for the parser's tests.
#[cfg(test)]
pub(crate) fn printed(tape: &[u64], text: &[u8]) -> String {
    let mut out = Vec::new();
    Place { tape, text }.write(&mut out, 0);
    String::from_utf8(out).expect("UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, hex_inc, live_objects, test_lock};
    use crate::string::hex_string_new;

    fn quoted(text: &str) -> String {
        let mut out = Vec::new();
        quote(&mut out, text.as_bytes());
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn quoting_escapes_only_what_json_needs() {
        assert_eq!(quoted("plain é ✓"), "\"plain é ✓\"");
        assert_eq!(quoted("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(quoted("\n\r\t\u{8}\u{c}"), "\"\\n\\r\\t\\b\\f\"");
        assert_eq!(quoted("\u{1}\u{1f}/"), "\"\\u0001\\u001f/\"");
    }

    unsafe fn string(text: &str) -> *mut Header {
        hex_string_new(text.as_ptr(), text.len() as u64)
    }

    #[test]
    fn a_text_is_written_piece_by_piece() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let (name, long) = (string("name"), string("a \"quoted\" text, é"));
            let mut text = hex_json_append_open(b'{' as i64);
            text = hex_json_append_key(text, name);
            text = hex_json_append_string(text, long);
            text = hex_json_append_key(text, long);
            text = hex_json_append_begin(text, b'[' as i64);
            text = hex_json_append_begin(text, b'[' as i64);
            text = hex_json_append_close(text, b']' as i64);
            text = hex_json_append_int(text, i64::MIN);
            text = hex_json_append_float(text, 0.5);
            text = hex_json_append_float(text, f64::NAN);
            text = hex_json_append_bool(text, true);
            text = hex_json_append_close(text, b']' as i64);
            // One that something else holds is copied, not written in.
            hex_inc(text);
            let end = hex_json_append_close(text, b'}' as i64);
            let want = "{\"name\":\"a \\\"quoted\\\" text, é\",\"a \\\"quoted\\\" text, é\":\
                        [[],-9223372036854775808,0.5,\u{1},true]";
            assert_eq!(std::str::from_utf8(bytes(&(text as *const _))), Ok(want));
            assert_eq!(
                std::str::from_utf8(bytes(&(end as *const _))),
                Ok(&*format!("{want}}}"))
            );
            for object in [name, long, text, end] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live, "an object is left");
    }

    #[test]
    fn a_key_is_found_in_any_order() {
        let _lock = test_lock();
        unsafe {
            let text = string(r#"{"id": 1, "a list": [1, {"id": 2}], "k\u0041": 3, "": 4}"#);
            let tape = hex_json_parse(text);
            let place = |key: &str, cursor| {
                let key = string(key);
                let at = hex_json_place(tape, text, 0, cursor, key);
                hex_dec(key);
                at
            };
            assert_eq!(place("id", 2), 2);
            let list = place("a list", 6);
            assert_eq!(list, 6);
            assert_eq!(place("id", list), 2);
            assert_eq!(place("kA", 2), place("kA", -1));
            assert_eq!(place("", 2), place("kA", 2) + 4);
            assert_eq!(place("none", 2), -1);
            hex_dec(tape);
            hex_dec(text);
        }
    }
}
