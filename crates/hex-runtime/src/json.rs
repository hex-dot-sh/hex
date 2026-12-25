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
//! `Json.parse` (T97, D76) builds those objects here, with `sonic-rs`,
//! whose serde visitor makes each value as it reads it: one object per
//! value, and no other tree first. The compiler passes the drop functions
//! of a `node` with one object field and of a member, as it would use
//! them. When `sonic-rs` refuses the text, the stdlib's parser reads it
//! again for the error D48 describes, which is why the rules here follow
//! that parser's: `int` when the number is whole and fits, `Unsigned` when
//! it is whole and fits a `u64` but not an `int` (D209), a key seen twice
//! keeps its first place and its last value, and at most 128 levels.

use std::cell::Cell;
use std::fmt;

use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};

use crate::array::{len, object_at};
use crate::object::{hex_alloc, hex_dec, DropFn, Header, HEADER_SIZE};
use crate::string::{bytes, string_of};

const TAG: usize = HEADER_SIZE;
const FIELD: usize = HEADER_SIZE + 8;

unsafe fn tag(object: *const Header) -> u32 {
    crate::object::constructor(object) as u32
}

unsafe fn field<T>(object: *const Header, at: usize) -> T {
    ((object as *const u8).add(FIELD + at) as *const T).read()
}

/// What is left to write, last first.
enum Step {
    Value(*const Header),
    Member(*const Header),
    Raw(&'static [u8]),
}

/// `text` as a JSON string: only `"`, `\` and control characters are
/// escaped (D48).
pub fn quote(out: &mut Vec<u8>, text: &[u8]) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push(b'"');
    let mut plain = 0;
    for (i, &b) in text.iter().enumerate() {
        let escaped: &[u8] = match b {
            b'"' => b"\\\"",
            b'\\' => b"\\\\",
            b'\n' => b"\\n",
            b'\r' => b"\\r",
            b'\t' => b"\\t",
            8 => b"\\b",
            12 => b"\\f",
            0..=31 => b"",
            _ => continue,
        };
        out.extend_from_slice(&text[plain..i]);
        plain = i + 1;
        if escaped.is_empty() {
            out.extend_from_slice(b"\\u00");
            out.push(HEX[(b >> 4) as usize]);
            out.push(HEX[(b & 15) as usize]);
        } else {
            out.extend_from_slice(escaped);
        }
    }
    out.extend_from_slice(&text[plain..]);
    out.push(b'"');
}

/// The compact text of `json`, a `Json.t` (`Json.print`, D48).
///
/// # Safety
///
/// `json` must be a live object of the stdlib's `node`.
#[no_mangle]
pub unsafe extern "C" fn hex_json_print(json: *const Header) -> *mut Header {
    let mut out = Vec::with_capacity(64);
    // A stack of its own, so nesting as deep as memory allows writes.
    let mut steps = vec![Step::Value(json)];
    while let Some(step) = steps.pop() {
        let value = match step {
            Step::Raw(text) => {
                out.extend_from_slice(text);
                continue;
            }
            Step::Member(pair) => {
                quote(&mut out, bytes(&field::<*const Header>(pair, 0)));
                out.push(b':');
                field::<*const Header>(pair, 8)
            }
            Step::Value(value) => value,
        };
        match tag(value) {
            0 => out.extend_from_slice(b"null"),
            1 => {
                let text: &[u8] = if field::<u8>(value, 0) != 0 {
                    b"true"
                } else {
                    b"false"
                };
                out.extend_from_slice(text);
            }
            2 => out.extend_from_slice(field::<i64>(value, 0).to_string().as_bytes()),
            7 => out.extend_from_slice(field::<u64>(value, 0).to_string().as_bytes()),
            3 => {
                // NaN and infinities have no JSON form (reference §8).
                let x = field::<f64>(value, 0);
                if x.is_finite() {
                    out.extend_from_slice(crate::show::float_text(format!("{x:?}")).as_bytes());
                } else {
                    out.extend_from_slice(b"null");
                }
            }
            4 => quote(&mut out, bytes(&field::<*const Header>(value, 0))),
            tag @ (5 | 6) => {
                let items = field::<*const Header>(value, 0);
                let (open, close): (u8, &'static [u8]) =
                    if tag == 5 { (b'[', b"]") } else { (b'{', b"}") };
                out.push(open);
                steps.push(Step::Raw(close));
                for i in (0..len(items)).rev() {
                    let item = object_at(items, i);
                    steps.push(if tag == 5 {
                        Step::Value(item)
                    } else {
                        Step::Member(item)
                    });
                    if i > 0 {
                        steps.push(Step::Raw(b","));
                    }
                }
            }
            _ => unreachable!("a node"),
        }
    }
    string_of(&out)
}

thread_local! {
    /// Whether the last [`hex_json_parse`] of this thread read the text.
    static PARSED: Cell<bool> = const { Cell::new(false) };
    /// Whether the parse running on this thread met a `float` zero.
    static ZERO: Cell<bool> = const { Cell::new(false) };
}

/// Whether `text` has a number that is a negative zero, as `-0`, `-0.0` or
/// `-0e5`. `sonic-rs` gives each as `0.0`, while the stdlib's parser keeps
/// `-0` an `int` and the others `-0.0` (D48), so such a text is read by
/// that parser. A `-` in a string may look like one: then that parser
/// reads it, with the same result.
fn negative_zero(text: &[u8]) -> bool {
    let mut rest = text;
    while let Some(at) = rest.iter().position(|&b| b == b'-') {
        let number = &rest[at + 1..];
        let mantissa = number
            .iter()
            .take_while(|b| b.is_ascii_digit() || **b == b'.')
            .copied();
        let mut digits = 0;
        let mut zero = true;
        for b in mantissa {
            if b.is_ascii_digit() {
                digits += 1;
                zero &= b == b'0';
            }
        }
        if digits > 0 && zero {
            return true;
        }
        rest = number;
    }
    false
}

/// How deep values may nest, as the stdlib's parser allows (D48).
const DEEPEST: u32 = 128;

/// The stack a level of nesting may need at most, with room to spare: an
/// unoptimized build of `sonic-rs` takes several kilobytes a level.
const STACK_MARGIN: usize = 64 << 10;

/// The tags of `node`, in the order the stdlib declares them.
const NULL: u64 = 0;
const BOOLEAN: u64 = 1;
const INTEGER: u64 = 2;
const NUMBER: u64 = 3;
const TEXT: u64 = 4;
const LIST: u64 = 5;
const FIELDS: u64 = 6;
const UNSIGNED: u64 = 7;

/// A reference this parse owns, released if the parse fails.
struct Owned(*mut Header);

impl Owned {
    fn into_raw(self) -> *mut Header {
        let raw = self.0;
        std::mem::forget(self);
        raw
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: a reference this parse made and still holds.
        unsafe { hex_dec(self.0) }
    }
}

/// The drop functions of the objects a parse makes.
#[derive(Clone, Copy)]
struct Drops {
    /// A `node` whose field is an object, as `Text`, `List` and `Fields`.
    node: DropFn,
    /// A member, a tuple of two objects.
    member: DropFn,
}

/// A new object with tag `tag` and the 8-byte fields `fields`, as the
/// compiler builds a constructor.
fn object(tag: u64, fields: &[u64], drop: Option<DropFn>) -> Owned {
    if fields.is_empty() {
        // A constructor without fields is its value (D132).
        return Owned(crate::object::no_fields(tag) as usize as *mut Header);
    }
    let size = FIELD + 8 * fields.len();
    // SAFETY: room for the tag and the fields after the header, and `drop`
    // releases what the compiler says those fields hold.
    unsafe {
        let object = hex_alloc(size as u64, drop);
        let base = object as *mut u8;
        (base.add(TAG) as *mut u64).write(tag);
        for (i, field) in fields.iter().enumerate() {
            (base.add(FIELD + 8 * i) as *mut u64).write(*field);
        }
        Owned(object)
    }
}

/// A `node` whose field is the object `field`, which it takes over.
fn holding(tag: u64, field: Owned, drops: Drops) -> Owned {
    object(tag, &[field.into_raw() as u64], Some(drops.node))
}

/// Reads one value at `depth`: what `sonic-rs` calls for each value.
#[derive(Clone, Copy)]
struct Value {
    drops: Drops,
    depth: u32,
}

impl<'de> DeserializeSeed<'de> for Value {
    type Value = Owned;

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Owned, D::Error> {
        d.deserialize_any(self)
    }
}

impl Value {
    fn deeper<E: de::Error>(self) -> Result<Value, E> {
        if self.depth >= DEEPEST {
            return Err(E::custom("nested more than 128 levels deep"));
        }
        // `sonic-rs` recurses on the task's stack, which compiled code's
        // checks do not cover: short of room, the stdlib's parser, which
        // checks, reads the text instead.
        if crate::task::stack_room() < STACK_MARGIN {
            return Err(E::custom("short of stack"));
        }
        Ok(Value {
            depth: self.depth + 1,
            ..self
        })
    }
}

impl<'de> Visitor<'de> for Value {
    type Value = Owned;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Owned, E> {
        Ok(object(NULL, &[], None))
    }

    fn visit_bool<E>(self, value: bool) -> Result<Owned, E> {
        Ok(object(BOOLEAN, &[u64::from(value)], None))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Owned, E> {
        Ok(object(INTEGER, &[value as u64], None))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Owned, E> {
        // Whole, but not an `int`: `Unsigned`, as the stdlib's parser
        // makes when `Int.parse` fails and `U64.parse` does not (D209).
        Ok(match i64::try_from(value) {
            Ok(value) => object(INTEGER, &[value as u64], None),
            Err(_) => object(UNSIGNED, &[value], None),
        })
    }

    fn visit_f64<E>(self, value: f64) -> Result<Owned, E> {
        if value == 0.0 {
            // Maybe a negative zero, whose sign `sonic-rs` drops: see
            // `negative_zero`.
            ZERO.with(|z| z.set(true));
        }
        Ok(object(NUMBER, &[value.to_bits()], None))
    }

    fn visit_str<E>(self, value: &str) -> Result<Owned, E> {
        Ok(holding(
            TEXT,
            Owned(string_of(value.as_bytes())),
            self.drops,
        ))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Owned, A::Error> {
        let item = self.deeper()?;
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0));
        while let Some(value) = seq.next_element_seed(item)? {
            items.push(value);
        }
        Ok(holding(LIST, array(items), self.drops))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Owned, A::Error> {
        let item = self.deeper()?;
        let mut members: Vec<(Owned, Owned)> = Vec::new();
        // Past a few members, where each key is, to find one seen before.
        let mut places: Option<std::collections::HashMap<Vec<u8>, usize>> = None;
        while let Some(key) = map.next_key_seed(Key)? {
            let value = map.next_value_seed(item)?;
            // SAFETY: the keys are live strings.
            let text = unsafe { bytes(&key.0) };
            let seen = match &places {
                Some(places) => places.get(text).copied(),
                None => members
                    .iter()
                    .position(|(k, _)| unsafe { bytes(&k.0) } == text),
            };
            match seen {
                // The first place, the last value (D48).
                Some(place) => members[place] = (key, value),
                None => {
                    if let Some(places) = &mut places {
                        places.insert(text.to_vec(), members.len());
                    }
                    members.push((key, value));
                    if places.is_none() && members.len() > 8 {
                        let found = members
                            .iter()
                            .enumerate()
                            .map(|(i, (k, _))| (unsafe { bytes(&k.0) }.to_vec(), i))
                            .collect();
                        places = Some(found);
                    }
                }
            }
        }
        let pairs = members
            .into_iter()
            .map(|(key, value)| {
                let fields = [key.into_raw() as u64, value.into_raw() as u64];
                object(0, &fields, Some(self.drops.member))
            })
            .collect();
        Ok(holding(FIELDS, array(pairs), self.drops))
    }
}

/// An array of objects that takes over `items`.
fn array(items: Vec<Owned>) -> Owned {
    let raw: Vec<*mut Header> = items.into_iter().map(Owned::into_raw).collect();
    Owned(crate::array::of_objects(&raw))
}

/// Reads a key of an object as a string.
struct Key;

impl<'de> DeserializeSeed<'de> for Key {
    type Value = Owned;

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Owned, D::Error> {
        d.deserialize_str(self)
    }
}

impl<'de> Visitor<'de> for Key {
    type Value = Owned;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a key")
    }

    fn visit_str<E>(self, value: &str) -> Result<Owned, E> {
        Ok(Owned(string_of(value.as_bytes())))
    }
}

/// The value of the JSON text `text`, a `node`, built with the drop
/// functions `node` (for `Text`, `List` and `Fields`) and `member`; then
/// [`hex_json_parsed`] is `true`. When `sonic-rs` refuses the text, it
/// gives `Null` and [`hex_json_parsed`] is `false`, and the stdlib's parser
/// reads the text again for the error (T97, D76).
///
/// # Safety
///
/// `text` must be a live string, and `node` and `member` the addresses of
/// the drop functions the compiler uses for an object of one object field
/// and of two.
#[no_mangle]
pub unsafe extern "C" fn hex_json_parse(
    text: *const Header,
    node: u64,
    member: u64,
) -> *mut Header {
    let node = std::mem::transmute::<usize, DropFn>(node as usize);
    let member = std::mem::transmute::<usize, DropFn>(member as usize);
    let value = Value {
        drops: Drops { node, member },
        depth: 0,
    };
    let source = bytes(&text);
    ZERO.with(|z| z.set(false));
    let mut de = sonic_rs::Deserializer::from_slice(source);
    let parsed = value
        .deserialize(&mut de)
        .and_then(|json| de.end().map(|()| json))
        .ok()
        .filter(|_| !(ZERO.with(Cell::get) && negative_zero(source)));
    PARSED.with(|p| p.set(parsed.is_some()));
    match parsed {
        Some(json) => json.into_raw(),
        None => object(NULL, &[], None).into_raw(),
    }
}

/// Whether the last [`hex_json_parse`] of this task read its text.
#[no_mangle]
pub extern "C" fn hex_json_parsed() -> bool {
    PARSED.with(Cell::get)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock, RELEASE};
    use crate::string::hex_string_new;

    /// The compiler's drop functions, for the tests: release the fields.
    unsafe extern "C" fn drop_one(object: *mut Header, mode: u64) {
        if mode == RELEASE {
            hex_dec(field::<*mut Header>(object, 0));
        }
    }

    unsafe extern "C" fn drop_two(object: *mut Header, mode: u64) {
        if mode == RELEASE {
            hex_dec(field::<*mut Header>(object, 0));
            hex_dec(field::<*mut Header>(object, 8));
        }
    }

    /// `text` parsed and printed, or `None` when the stdlib's parser
    /// must read it; no object is left either way.
    fn parsed(text: &str) -> Option<String> {
        let _lock = test_lock();
        let live = live_objects();
        let printed = unsafe {
            let source = hex_string_new(text.as_ptr(), text.len() as u64);
            let json = hex_json_parse(
                source,
                drop_one as *const () as u64,
                drop_two as *const () as u64,
            );
            let ok = hex_json_parsed();
            let printed = hex_json_print(json);
            let shown = String::from_utf8(bytes(&printed).to_vec()).unwrap();
            for object in [source, json, printed] {
                hex_dec(object);
            }
            ok.then_some(shown)
        };
        assert_eq!(live_objects(), live, "{text}: an object is left");
        printed
    }

    #[test]
    fn values_are_built_as_the_stdlib_declares_them() {
        let text = r#" {"a": [1, -2, 3.5, true, false, null, "xé"], "b": {}, "c": []} "#;
        assert_eq!(
            parsed(text).as_deref(),
            Some(r#"{"a":[1,-2,3.5,true,false,null,"xé"],"b":{},"c":[]}"#)
        );
        // Whole numbers past `int` are `Unsigned` while they fit a `u64`
        // (D209), and `float`s past that, as `Int.parse` and `U64.parse`
        // fail.
        assert_eq!(
            parsed(
                "[9223372036854775807, 9223372036854775808, 18446744073709551615, \
                 18446744073709551616]"
            )
            .as_deref(),
            Some(
                "[9223372036854775807,9223372036854775808,18446744073709551615,\
                 1.8446744073709552e19]"
            )
        );
    }

    #[test]
    fn a_key_seen_twice_keeps_its_first_place_and_its_last_value() {
        assert_eq!(
            parsed(r#"{"k": 1, "j": 2, "k": 3}"#).as_deref(),
            Some(r#"{"k":3,"j":2}"#)
        );
        // Past eight members, the places are looked up in a map.
        let many: Vec<String> = (0..30).map(|i| format!(r#""k{}": {i}"#, i % 12)).collect();
        let want: Vec<String> = (0..12)
            .map(|i| format!(r#""k{i}":{}"#, i + 24 - if i < 6 { 0 } else { 12 }))
            .collect();
        assert_eq!(
            parsed(&format!("{{{}}}", many.join(","))),
            Some(format!("{{{}}}", want.join(",")))
        );
    }

    #[test]
    fn what_the_stdlib_parser_must_read_is_refused() {
        // Errors, for their message (D48).
        for text in [
            "",
            "[1,]",
            "[01]",
            r#""\ud800""#,
            "nul",
            "[1] 2",
            "{\"a\" 1}",
        ] {
            assert_eq!(parsed(text), None, "{text}");
        }
        // Negative zeros, whose sign `sonic-rs` drops.
        for text in ["-0", "-0.0", "[1, -0e5]"] {
            assert_eq!(parsed(text), None, "{text}");
        }
        // A `-0` in a string is read again too, with the same result; a
        // zero that is not negative is not.
        assert_eq!(parsed(r#"["a-0", 0.0]"#), None);
        assert_eq!(parsed("[0.0, -1.5]").as_deref(), Some("[0.0,-1.5]"));
    }

    #[test]
    fn values_nest_128_levels_deep() {
        // Outside a task nothing checks the stack, and an unoptimized
        // `sonic-rs` takes more than 16 KB a level: a big stack here. In a
        // task, `stack_room` hands deep texts to the stdlib's parser.
        let check = || {
            let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
            assert_eq!(parsed(&deep(128)), Some(deep(128)));
            assert_eq!(parsed(&deep(129)), None);
            let objects = |n: usize| format!("{}1{}", r#"{"a":"#.repeat(n), "}".repeat(n));
            assert_eq!(parsed(&objects(128)), Some(objects(128)));
            assert_eq!(parsed(&objects(129)), None);
        };
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(check)
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn negative_zeros_are_found() {
        // Not JSON, but read again all the same: the stdlib's parser says so.
        for text in ["-0", "-0.0", "-0e5", "[-00.000]", r#""a-0b""#, "-.0"] {
            assert!(negative_zero(text.as_bytes()), "{text}");
        }
        for text in ["0", "-1", "-0.5", "-10", "2024-10-05", "-", "-e0"] {
            assert!(!negative_zero(text.as_bytes()), "{text}");
        }
    }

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
}
