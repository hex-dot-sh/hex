//! `Json.print` (T91, D48): the text of a `Json.t` in one buffer. The
//! stdlib (`lib/core/Json.hex`) builds the value and parses; printing it in
//! Hex made a string for every character it quoted and every value.
//!
//! A value is an object of the stdlib's `node`, which [`crate::node`]
//! reads and makes.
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

use crate::node::{self, DropMember, DropNode, Drops, Json, Node, View};
use crate::value::{abi, text, Own, Text};

/// What is left to write, last first.
enum Step<'a> {
    Value(Node<'a>),
    Member(&'a str, Node<'a>),
    Raw(&'static str),
}

/// `text` as a JSON string: only `"`, `\` and control characters are
/// escaped (D48).
pub fn quote(out: &mut String, text: &str) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let special = |b: u8| b < 32 || b == b'"' || b == b'\\';
    out.push('"');
    // Most strings have nothing to escape, and are written whole.
    let mut rest = text;
    while let Some(at) = rest.bytes().position(special) {
        out.push_str(&rest[..at]);
        match rest.as_bytes()[at] {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            8 => out.push_str("\\b"),
            12 => out.push_str("\\f"),
            b => {
                out.push_str("\\u00");
                out.push(char::from(HEX[(b >> 4) as usize]));
                out.push(char::from(HEX[(b & 15) as usize]));
            }
        }
        rest = &rest[at + 1..];
    }
    out.push_str(rest);
    out.push('"');
}

/// The compact text of `json`, a `Json.t` (`Json.print`, D48).
#[abi]
pub fn hex_json_print(json: Node<'_>) -> Own<Text> {
    let mut out = String::with_capacity(64);
    // A stack of its own, so nesting as deep as memory allows writes.
    let mut steps = vec![Step::Value(json)];
    while let Some(step) = steps.pop() {
        let value = match step {
            Step::Raw(text) => {
                out.push_str(text);
                continue;
            }
            Step::Member(key, value) => {
                quote(&mut out, key);
                out.push(':');
                value
            }
            Step::Value(value) => value,
        };
        match value.view() {
            View::Null => out.push_str("null"),
            View::Boolean(value) => out.push_str(if value { "true" } else { "false" }),
            View::Integer(value) => out.push_str(&value.to_string()),
            View::Unsigned(value) => out.push_str(&value.to_string()),
            // NaN and infinities have no JSON form (reference §8).
            View::Number(x) if x.is_finite() => {
                out.push_str(&crate::show::float_text(format!("{x:?}")));
            }
            View::Number(_) => out.push_str("null"),
            View::Text(text) => quote(&mut out, text),
            View::List(items) => {
                out.push('[');
                write_later(&mut steps, "]", items.map(Step::Value));
            }
            View::Fields(members) => {
                out.push('{');
                let members = members.map(|(key, value)| Step::Member(key, value));
                write_later(&mut steps, "}", members);
            }
        }
    }
    text(&out)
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

/// Reads one value at `depth`: what `sonic-rs` calls for each value.
#[derive(Clone, Copy)]
struct Value {
    drops: Drops,
    depth: u32,
}

impl<'de> DeserializeSeed<'de> for Value {
    type Value = Own<Json>;

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Own<Json>, D::Error> {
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
    type Value = Own<Json>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Own<Json>, E> {
        Ok(node::null())
    }

    fn visit_bool<E>(self, value: bool) -> Result<Own<Json>, E> {
        Ok(node::boolean(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Own<Json>, E> {
        Ok(node::integer(value))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Own<Json>, E> {
        // Whole, but not an `int`: `Unsigned`, as the stdlib's parser
        // makes when `Int.parse` fails and `U64.parse` does not (D209).
        Ok(match i64::try_from(value) {
            Ok(value) => node::integer(value),
            Err(_) => node::unsigned(value),
        })
    }

    fn visit_f64<E>(self, value: f64) -> Result<Own<Json>, E> {
        if value == 0.0 {
            // Maybe a negative zero, whose sign `sonic-rs` drops: see
            // `negative_zero`.
            ZERO.with(|z| z.set(true));
        }
        Ok(node::number(value))
    }

    fn visit_str<E>(self, value: &str) -> Result<Own<Json>, E> {
        Ok(self.drops.text(text(value)))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Own<Json>, A::Error> {
        let item = self.deeper()?;
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0));
        while let Some(value) = seq.next_element_seed(item)? {
            items.push(value);
        }
        Ok(self.drops.list(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Own<Json>, A::Error> {
        let item = self.deeper()?;
        let mut members: Vec<(Own<Text>, Own<Json>)> = Vec::new();
        // Past a few members, where each key is, to find one seen before.
        let mut places: Option<std::collections::HashMap<String, usize>> = None;
        while let Some(key) = map.next_key_seed(Key)? {
            let value = map.next_value_seed(item)?;
            let text: &str = &key;
            let seen = match &places {
                Some(places) => places.get(text).copied(),
                None => members.iter().position(|(k, _)| **k == *text),
            };
            match seen {
                // The first place, the last value (D48).
                Some(place) => members[place] = (key, value),
                None => {
                    if let Some(places) = &mut places {
                        places.insert(text.to_string(), members.len());
                    }
                    members.push((key, value));
                    if places.is_none() && members.len() > 8 {
                        let found = members
                            .iter()
                            .enumerate()
                            .map(|(i, (k, _))| (k.to_string(), i))
                            .collect();
                        places = Some(found);
                    }
                }
            }
        }
        Ok(self.drops.fields(members))
    }
}

/// Reads a key of an object as a string.
struct Key;

impl<'de> DeserializeSeed<'de> for Key {
    type Value = Own<Text>;

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Own<Text>, D::Error> {
        d.deserialize_str(self)
    }
}

impl<'de> Visitor<'de> for Key {
    type Value = Own<Text>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a key")
    }

    fn visit_str<E>(self, value: &str) -> Result<Own<Text>, E> {
        Ok(text(value))
    }
}

/// The value of the JSON text `text`, a `node`, built with the drop
/// functions `node` (for `Text`, `List` and `Fields`) and `member`; then
/// [`hex_json_parsed`] is `true`. When `sonic-rs` refuses the text, it
/// gives `Null` and [`hex_json_parsed`] is `false`, and the stdlib's parser
/// reads the text again for the error (T97, D76).
#[abi]
pub fn hex_json_parse(text: &str, node: DropNode, member: DropMember) -> Own<Json> {
    let value = Value {
        drops: Drops::new(node, member),
        depth: 0,
    };
    ZERO.with(|z| z.set(false));
    let mut de = sonic_rs::Deserializer::from_slice(text.as_bytes());
    let parsed = value
        .deserialize(&mut de)
        .and_then(|json| de.end().map(|()| json))
        .ok()
        .filter(|_| !(ZERO.with(Cell::get) && negative_zero(text.as_bytes())));
    PARSED.with(|p| p.set(parsed.is_some()));
    parsed.unwrap_or_else(node::null)
}

/// Whether the last [`hex_json_parse`] of this task read its text.
#[abi]
pub fn hex_json_parsed() -> bool {
    PARSED.with(Cell::get)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::testing::drops;
    use crate::object::{live_objects, test_lock};

    /// `text` parsed and printed, or `None` when the stdlib's parser
    /// must read it; no object is left either way.
    fn parsed(text: &str) -> Option<String> {
        let _lock = test_lock();
        let live = live_objects();
        let printed = {
            let (node, member) = drops();
            let json = hex_json_parse(text, node, member);
            let ok = hex_json_parsed();
            let printed = hex_json_print(json.borrow().into());
            ok.then(|| printed.to_string())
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
}
