//! `Json.print` (T91, D48): the text of a `Json.t` in one buffer. The
//! stdlib (`lib/core/Json.hex`) builds the value and parses; printing it in
//! Hex made a string for every character it quoted and every value.
//!
//! A value is an object of the stdlib's `node`, which [`crate::node`]
//! reads.
//!
//! `Json.parse` reads a text onto a tape (`crate::json_read`), from which
//! the stdlib's readers take the values a type asks for, with no object
//! made for the others. What `Json.toJson` makes is text already, written
//! by the `hex_json_append_*` functions.

use std::cell::Cell;

use crate::json_read::{plain_end, Tape};
pub use crate::node::WRITTEN_TAG;
use crate::node::{bytes_of, Node, View};
pub(crate) use crate::node::{BOOLEAN, FIELDS, INTEGER, LIST, NULL, NUMBER, TEXT, UNSIGNED};
use crate::string::{digits, with_float_text, Writer};
use crate::value::{abi, text, Array, Own, Text};

/// Where JSON is written.
pub trait Out {
    /// Writes a character of ASCII.
    fn push(&mut self, byte: u8);
    fn push_str(&mut self, text: &str);

    /// Writes `text`, in which nothing needs escaping, between quotes, and
    /// a `:` after it when it is a `key`.
    #[inline]
    fn quoted(&mut self, text: &str, key: bool) {
        self.push(b'"');
        self.push_str(text);
        self.push(b'"');
        if key {
            self.push(b':');
        }
    }
}

impl Out for String {
    fn push(&mut self, byte: u8) {
        String::push(self, char::from(byte));
    }

    fn push_str(&mut self, text: &str) {
        String::push_str(self, text);
    }
}

impl Out for Writer {
    #[inline]
    fn push(&mut self, byte: u8) {
        self.write(char::from(byte).encode_utf8(&mut [0; 4]));
    }

    #[inline]
    fn push_str(&mut self, text: &str) {
        self.write(text);
    }

    #[inline]
    fn quoted(&mut self, text: &str, key: bool) {
        self.write_quoted(text, key);
    }
}

/// What is left to write, last first.
enum Step<'a> {
    Value(Node<'a>),
    Member(&'a str, Node<'a>),
    Raw(&'static str),
}

/// The tape of a document and the text it was read from.
#[derive(Clone, Copy)]
struct Document<'a> {
    tape: &'a [i64],
    text: &'a str,
}

impl<'a> Document<'a> {
    fn word(&self, at: usize) -> u64 {
        self.tape[at] as u64
    }

    fn string(&self, at: usize) -> &'a str {
        let (word, start) = (self.word(at), self.word(at + 1) as usize);
        let end = start + (word >> KIND_BITS) as usize;
        if word & SIDE == 0 {
            &self.text[start..end]
        } else {
            std::str::from_utf8(&self.side()[start..end]).expect("UTF-8")
        }
    }

    /// The text of the strings that had an escape: the words of the tape
    /// after those of the document's value.
    fn side(&self) -> &'a [u8] {
        let end = match self.word(0) & KIND {
            LIST | FIELDS => self.word(1) as usize,
            _ => 2,
        };
        bytes_of(&self.tape[end..])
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
            let (word, value) = (self.word(at), self.word(at + 1));
            match word & KIND {
                NULL => out.push_str("null"),
                BOOLEAN => out.push_str(if value != 0 { "true" } else { "false" }),
                INTEGER => write_int(out, value as i64),
                UNSIGNED => out.push_str(digits(value, false, &mut [0; 20])),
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
    out.push_str(digits(n.unsigned_abs(), n < 0, &mut [0; 20]));
}

/// A `float` as JSON. NaN and the infinities have no JSON form (reference
/// §8) and are `null`, but in the text of a `Written` (`written`), from
/// which the value may be read again, they are a byte no JSON text has.
fn write_float(out: &mut impl Out, x: f64, written: bool) {
    if x.is_finite() {
        with_float_text(x, |text| out.push_str(text));
    } else if !written {
        out.push_str("null");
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

/// Where the text of a `Written` has a number JSON has no form for.
fn unprintable(text: &str) -> Option<usize> {
    memchr::memchr3(
        WRITTEN_NAN,
        WRITTEN_INFINITY,
        WRITTEN_NEGATIVE,
        text.as_bytes(),
    )
}

/// `text` as a JSON string: only `"`, `\` and control characters are
/// escaped (D48).
#[inline]
pub fn quote(out: &mut impl Out, text: &str) {
    quote_as(out, text, false);
}

/// [`quote`], with a `:` after it when it is a `key`.
#[inline]
fn quote_as(out: &mut impl Out, text: &str, key: bool) {
    let end = plain_end(text.as_bytes(), 0);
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
fn escape(out: &mut impl Out, text: &str, first: usize) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push(b'"');
    let mut plain = 0;
    let mut next = first;
    loop {
        let i = next;
        out.push_str(&text[plain..i]);
        let Some(&b) = text.as_bytes().get(i) else {
            break;
        };
        let escaped = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            8 => "\\b",
            12 => "\\f",
            _ => "",
        };
        plain = i + 1;
        next = plain_end(text.as_bytes(), plain);
        if escaped.is_empty() {
            out.push_str("\\u00");
            out.push(HEX[(b >> 4) as usize]);
            out.push(HEX[(b & 15) as usize]);
        } else {
            out.push_str(escaped);
        }
    }
    out.push(b'"');
}

/// The compact text of `json`, a `Json.t` (`Json.print`, D48).
#[abi]
pub fn hex_json_print(json: Node<'_>) -> Own<Text> {
    // The text of a `Written` is the value's, unless a number in it prints
    // as `null`.
    if let Some(text) = json.written().filter(|text| unprintable(text).is_none()) {
        return text;
    }
    let mut out = String::with_capacity(64);
    write(&mut out, json, false);
    text(&out)
}

/// Writes `json`; `written` as for [`write_float`].
fn write(out: &mut impl Out, json: Node<'_>, written: bool) {
    // A stack of its own, so nesting as deep as memory allows writes.
    let mut steps = Vec::new();
    let mut next = Some(Step::Value(json));
    while let Some(step) = next.take().or_else(|| steps.pop()) {
        let value = match step {
            Step::Raw(text) => {
                out.push_str(text);
                continue;
            }
            Step::Member(key, value) => {
                quote_as(out, key, true);
                value
            }
            Step::Value(value) => value,
        };
        match value.view() {
            View::Null => out.push_str("null"),
            View::Boolean(value) => out.push_str(if value { "true" } else { "false" }),
            View::Integer(value) => write_int(out, value),
            View::Unsigned(value) => out.push_str(digits(value, false, &mut [0; 20])),
            View::Number(value) => write_float(out, value, written),
            View::Text(text) => quote(out, text),
            View::List(items) => {
                out.push(b'[');
                write_later(&mut steps, "]", items.map(Step::Value));
            }
            View::Fields(members) => {
                out.push(b'{');
                let members = members.map(|(key, value)| Step::Member(key, value));
                write_later(&mut steps, "}", members);
            }
            View::Written(text) => {
                let mut rest = text;
                while let Some(at) = unprintable(rest).filter(|_| !written) {
                    out.push_str(&rest[..at]);
                    out.push_str("null");
                    rest = &rest[at + 1..];
                }
                out.push_str(rest);
            }
            View::Read(tape, text, at) => Document { tape, text }.write(out, at),
        }
    }
}

/// Puts `items`, with commas between them, and then `close` on `steps`.
fn write_later<'a>(
    steps: &mut Vec<Step<'a>>,
    close: &'static str,
    items: impl DoubleEndedIterator<Item = Step<'a>> + ExactSizeIterator,
) {
    steps.push(Step::Raw(close));
    for (i, item) in items.enumerate().rev() {
        steps.push(item);
        if i > 0 {
            steps.push(Step::Raw(","));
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

// The tape of a document (`lib/core/Json.hex`, `document`): two words for
// each value, in the order of the text, and for each key of an object,
// just before its value. The first word is the value's kind, one of the
// tags of `node`, and above `KIND_BITS` the length of a string or the count
// of a container; the second is the number, where the string starts, or
// where in the tape the container ends. The strings that had an escape are
// written one after another behind the last value, and the kind of each has
// `SIDE` set: it starts that many bytes after it.
pub(crate) const KIND: u64 = 7;
pub(crate) const SIDE: u64 = 8;
pub(crate) const KIND_BITS: u32 = 4;

/// The tape of the JSON text `text`, as the module's `document` holds it.
/// Empty when the stdlib's parser has to read the text, also for the error
/// (`crate::json_read`, T97).
#[abi]
pub fn hex_json_parse(text: &str) -> Own<Array<i64>> {
    // The words of the last text's tape, to write this one's in.
    let mut tape = Tape::new(text.as_bytes(), WORDS.with(Cell::take));
    tape.read();
    let made = crate::value::numbers(&tape.words);
    if tape.words.capacity() <= WORDS_KEPT {
        WORDS.with(|words| words.set(tape.words));
    }
    made
}

/// The `float` whose bits are `bits`.
#[abi]
pub fn hex_json_float(bits: i64) -> f64 {
    f64::from_bits(bits as u64)
}

/// Where the key `key` of the object at `object` in the document of `tape`
/// and `text` is, looking at `cursor` first, where it is when the keys come
/// in the order they are asked for; -1 when there is none. `cursor` is one
/// of its keys, its end or less than 0.
#[abi]
pub fn hex_json_place(tape: &[i64], text: &str, object: i64, cursor: i64, key: &str) -> i64 {
    let document = Document { tape, text };
    let end = tape[object as usize + 1];
    if cursor >= 0 && cursor < end && document.string(cursor as usize) == key {
        return cursor;
    }
    let (mut at, end) = (object as usize + 2, end as usize);
    while at < end {
        if document.string(at) == key {
            return at as i64;
        }
        at = match document.word(at + 2) & KIND {
            LIST | FIELDS => document.word(at + 3) as usize,
            _ => at + 4,
        };
    }
    -1
}

/// The string at `at` in the document of `tape` and `text`.
#[abi]
pub fn hex_json_piece(tape: &[i64], text: &str, at: i64) -> Own<Text> {
    crate::value::text(Document { tape, text }.string(at as usize))
}

/// A text with the bracket `open`, and room for what is written after it.
#[abi]
pub fn hex_json_append_open(open: i64) -> Own<Text> {
    let mut out = Writer::with_room(ROOM);
    out.push(open as u8);
    out.done()
}

/// The room a `Written` starts with: most small records fit.
const ROOM: u64 = 160;

/// `text`, and `key` and a `:` after it, with a `,` before them if
/// something was written in this object.
#[abi]
pub fn hex_json_append_key(text: Own<Text>, key: &str) -> Own<Text> {
    let mut out = after(text);
    quote_as(&mut out, key, true);
    out.done()
}

/// `text`, and the value `json` after it, which a `,` parts from an item
/// before it.
#[abi]
pub fn hex_json_append_value(text: Own<Text>, json: Node<'_>) -> Own<Text> {
    let mut out = after(text);
    write(&mut out, json, true);
    out.done()
}

/// Goes on after `text`, in an object or an array: with a `,`, except right
/// after a bracket that opens one, or the `:` of a key. No value ends with
/// one of those.
#[inline]
fn after(text: Own<Text>) -> Writer {
    let mut out = Writer::of(text);
    if !matches!(out.last(), Some(b'{' | b'[' | b':')) {
        out.push(b',');
    }
    out
}

/// `text`, and the bracket `open` after it: a container inside another
/// (`hex_codegen::json`).
#[abi]
pub fn hex_json_append_begin(text: Own<Text>, open: i64) -> Own<Text> {
    let mut out = after(text);
    out.push(open as u8);
    out.done()
}

/// As [`hex_json_append_value`], for an `int` with no node around it.
#[abi]
pub fn hex_json_append_int(text: Own<Text>, x: i64) -> Own<Text> {
    let mut out = after(text);
    write_int(&mut out, x);
    out.done()
}

/// For a `float`.
#[abi]
pub fn hex_json_append_float(text: Own<Text>, x: f64) -> Own<Text> {
    let mut out = after(text);
    write_float(&mut out, x, true);
    out.done()
}

/// For a `bool`.
#[abi]
pub fn hex_json_append_bool(text: Own<Text>, x: bool) -> Own<Text> {
    let mut out = after(text);
    out.push_str(if x { "true" } else { "false" });
    out.done()
}

/// For a `string`.
#[abi]
pub fn hex_json_append_string(text: Own<Text>, x: &str) -> Own<Text> {
    let mut out = after(text);
    quote(&mut out, x);
    out.done()
}

/// `text`, and the bracket `close` after it.
#[abi]
pub fn hex_json_append_close(text: Own<Text>, close: i64) -> Own<Text> {
    let mut out = Writer::of(text);
    out.push(close as u8);
    out.done()
}

/// The characters of `chars` from `start` to `end`, as a string: for the
/// parser, which collects characters (T91).
#[abi]
pub fn hex_chars_string(chars: &[u32], start: i64, end: i64) -> Own<Text> {
    let chars = &chars[start as usize..end.max(start) as usize];
    let mut out = String::with_capacity(chars.len());
    out.extend((chars.iter()).map(|c| char::from_u32(*c).unwrap_or(char::REPLACEMENT_CHARACTER)));
    text(&out)
}

/// The document of `tape` and `text` printed, for the parser's tests.
#[cfg(test)]
pub(crate) fn printed(tape: &[u64], text: &str) -> String {
    let tape: Vec<i64> = tape.iter().map(|word| *word as i64).collect();
    let mut out = String::new();
    Document { tape: &tape, text }.write(&mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock};

    fn quoted(text: &str) -> String {
        let mut out = String::new();
        quote(&mut out, text);
        out
    }

    #[test]
    fn quoting_escapes_only_what_json_needs() {
        assert_eq!(quoted("plain é ✓"), "\"plain é ✓\"");
        assert_eq!(quoted("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(quoted("\n\r\t\u{8}\u{c}"), "\"\\n\\r\\t\\b\\f\"");
        assert_eq!(quoted("\u{1}\u{1f}/"), "\"\\u0001\\u001f/\"");
    }

    #[test]
    fn a_text_is_written_piece_by_piece() {
        let _lock = test_lock();
        let live = live_objects();
        {
            let (name, long) = ("name", "a \"quoted\" text, é");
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
            let end = hex_json_append_close(text.borrow().to_own(), b'}' as i64);
            let want = "{\"name\":\"a \\\"quoted\\\" text, é\",\"a \\\"quoted\\\" text, é\":\
                        [[],-9223372036854775808,0.5,\u{1},true]";
            assert_eq!(&*text, want);
            assert_eq!(*end, *format!("{want}}}"));
        }
        assert_eq!(live_objects(), live, "an object is left");
    }

    #[test]
    fn a_key_is_found_in_any_order() {
        let _lock = test_lock();
        let text = r#"{"id": 1, "a list": [1, {"id": 2}], "k\u0041": 3, "": 4}"#;
        let tape = hex_json_parse(text);
        let place = |key: &str, cursor| hex_json_place(&tape, text, 0, cursor, key);
        assert_eq!(place("id", 2), 2);
        let list = place("a list", 6);
        assert_eq!(list, 6);
        assert_eq!(place("id", list), 2);
        assert_eq!(place("kA", 2), place("kA", -1));
        assert_eq!(place("", 2), place("kA", 2) + 4);
        assert_eq!(place("none", 2), -1);
        assert_eq!(&*hex_json_piece(&tape, text, place("kA", 2)), "kA");
    }
}
