//! Reading a JSON text onto a tape, for `Json.parse` (`crate::json`, where
//! the tape is described): one pass over the bytes, without recursion.
//!
//! It reads what the stdlib's parser (`lib/core/Json.hex`) reads, with the
//! same values, or leaves the text to that one: a text that is not JSON,
//! for the line, the column and the message of the error (D48); one that
//! has a key twice in an object; and a number past the largest `float`.
//! Whole numbers are an `int` when they fit, then a `u64` (D209), then a
//! `float`, and at most 128 levels nest.

use std::collections::HashSet;

use crate::json::{BOOLEAN, FIELDS, INTEGER, KIND, KIND_BITS, LIST, NULL, NUMBER, SIDE, TEXT};
use crate::json::{DEEPEST, UNSIGNED};

/// The tape of the text a parse reads.
pub struct Tape<'a> {
    pub words: Vec<u64>,
    source: &'a [u8],
    /// The strings that had an escape, one after another.
    side: Vec<u8>,
    /// The keys of the objects that are open, each in short: for finding
    /// one that is there twice.
    keys: Vec<u64>,
}

/// A container being read.
struct Open {
    /// Where it is in the tape.
    at: usize,
    /// Its first key in `keys`.
    first: usize,
    count: u64,
    object: bool,
}

/// Where the first byte of `text` from `from` is that a JSON string cannot
/// hold as it is: `"`, `\` or a control character; or the length of `text`.
#[inline(always)]
pub fn plain_end(text: &[u8], from: usize) -> usize {
    let mut i = from;
    while let Some(chunk) = text.get(i..i + 8) {
        let found = special(u64::from_le_bytes(chunk.try_into().expect("8 bytes")));
        if found != 0 {
            return i + found.trailing_zeros() as usize / 8;
        }
        i += 8;
    }
    // The last bytes, with spaces after them.
    let rest = &text[i..];
    let at = |i: usize| u64::from(rest[i]) << (i * 8);
    let word = match rest.len() {
        0 => return i,
        n @ 4.. => {
            let half = |i: usize| {
                u64::from(u32::from_le_bytes(
                    rest[i..i + 4].try_into().expect("4 bytes"),
                ))
            };
            half(0) | half(n - 4) << ((n - 4) * 8)
        }
        3 => at(0) | at(1) | at(2),
        2 => at(0) | at(1),
        _ => at(0),
    };
    let spaces = (ONES * 32) & (u64::MAX << (rest.len() * 8));
    match special(word | spaces) {
        0 => text.len(),
        found => i + found.trailing_zeros() as usize / 8,
    }
}

const ONES: u64 = 0x0101_0101_0101_0101;

/// The high bit of each byte of `word` that is `"`, `\` or a control
/// character. One above such a byte may be set too.
#[inline]
fn special(word: u64) -> u64 {
    const HIGHS: u64 = ONES << 7;
    let quote = word ^ (ONES * b'"' as u64);
    let slash = word ^ (ONES * b'\\' as u64);
    ((quote.wrapping_sub(ONES) & !quote)
        | (slash.wrapping_sub(ONES) & !slash)
        | (word.wrapping_sub(ONES * 32) & !word))
        & HIGHS
}

impl<'a> Tape<'a> {
    /// A tape for `source`, which must be UTF-8, written in `words`.
    pub fn new(source: &'a [u8], mut words: Vec<u64>) -> Tape<'a> {
        words.clear();
        // A value takes 4 bytes of text or so.
        words.reserve(source.len() / 4 + 8);
        Tape {
            words,
            source,
            side: Vec::new(),
            keys: Vec::new(),
        }
    }

    /// Reads the text; `false`, and an empty tape, when the stdlib's parser
    /// has to.
    pub fn read(&mut self) -> bool {
        if self.document().is_none() {
            self.words.clear();
            return false;
        }
        for part in self.side.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.words.push(u64::from_ne_bytes(word));
        }
        true
    }

    #[inline(always)]
    fn push(&mut self, kind: u64, value: u64) {
        if self.words.capacity() - self.words.len() < 2 {
            self.grow();
        }
        // SAFETY: there is room for two more.
        unsafe {
            let len = self.words.len();
            let end = self.words.as_mut_ptr().add(len);
            end.write(kind);
            end.add(1).write(value);
            self.words.set_len(len + 2);
        }
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self) {
        self.words.reserve(self.words.len() / 2 + 8);
    }

    /// Where the first byte from `i` is that is no space.
    #[inline]
    fn spaces(&self, mut i: usize) -> usize {
        while let Some(b' ' | b'\n' | b'\r' | b'\t') = self.source.get(i) {
            i += 1;
        }
        i
    }

    fn document(&mut self) -> Option<()> {
        let source = self.source;
        let mut open: Vec<Open> = Vec::new();
        let mut i = 0;
        loop {
            i = self.spaces(i);
            match *source.get(i)? {
                b'"' => i = self.string(i + 1)?,
                b'-' | b'0'..=b'9' => i = self.number(i)?,
                b't' => i = self.word(i, b"true", BOOLEAN, 1)?,
                b'f' => i = self.word(i, b"false", BOOLEAN, 0)?,
                b'n' => i = self.word(i, b"null", NULL, 0)?,
                bracket @ (b'{' | b'[') => {
                    if open.len() >= DEEPEST as usize {
                        return None;
                    }
                    let object = bracket == b'{';
                    let container = Open {
                        at: self.words.len(),
                        first: self.keys.len(),
                        count: 0,
                        object,
                    };
                    self.push(if object { FIELDS } else { LIST }, 0);
                    i = self.spaces(i + 1);
                    if *source.get(i)? == if object { b'}' } else { b']' } {
                        self.close(&container)?;
                        i += 1;
                    } else {
                        if object {
                            i = self.key(i, &container)?;
                        }
                        open.push(container);
                        continue;
                    }
                }
                _ => return None,
            }
            // A value ended: on to the next, past what ends with it.
            loop {
                i = self.spaces(i);
                let Some(container) = open.last_mut() else {
                    return (i == source.len()).then_some(());
                };
                container.count += 1;
                match (*source.get(i)?, container.object) {
                    (b',', false) => {
                        i += 1;
                        break;
                    }
                    (b',', true) => {
                        i = self.spaces(i + 1);
                        i = self.key(i, open.last().expect("an open object"))?;
                        break;
                    }
                    (b'}', true) | (b']', false) => {
                        let container = open.pop().expect("an open container");
                        self.close(&container)?;
                        i += 1;
                    }
                    _ => return None,
                }
            }
        }
    }

    /// Ends `container`; `None` if it has a key twice.
    fn close(&mut self, container: &Open) -> Option<()> {
        if self.keys.len() - container.first > FEW_KEYS && self.twice(container) {
            return None;
        }
        self.keys.truncate(container.first);
        self.words[container.at] |= container.count << KIND_BITS;
        self.words[container.at + 1] = self.words.len() as u64;
        Some(())
    }

    fn word(&mut self, i: usize, word: &[u8], kind: u64, value: u64) -> Option<usize> {
        if !self.source[i..].starts_with(word) {
            return None;
        }
        self.push(kind, value);
        Some(i + word.len())
    }

    /// The key at `i` and the `:` after it.
    #[inline]
    fn key(&mut self, i: usize, object: &Open) -> Option<usize> {
        if *self.source.get(i)? != b'"' {
            return None;
        }
        let i = self.string(i + 1)?;
        if self.seen(object) {
            return None;
        }
        let i = self.spaces(i);
        (*self.source.get(i)? == b':').then_some(i + 1)
    }

    /// The string whose text starts at `start`; where what follows it is.
    #[inline(always)]
    fn string(&mut self, start: usize) -> Option<usize> {
        let end = plain_end(self.source, start);
        match *self.source.get(end)? {
            b'"' => {
                self.push(TEXT | ((end - start) as u64) << KIND_BITS, start as u64);
                Some(end + 1)
            }
            b'\\' => self.escaped(start, end),
            _ => None,
        }
    }

    /// A string whose first `\` is at `i`.
    #[inline(never)]
    fn escaped(&mut self, start: usize, mut i: usize) -> Option<usize> {
        let source = self.source;
        let from = self.side.len();
        let mut plain = start;
        loop {
            self.side.extend_from_slice(&source[plain..i]);
            match *source.get(i)? {
                b'"' => break,
                b'\\' => {}
                _ => return None,
            }
            i += 2;
            let byte = match *source.get(i - 1)? {
                b @ (b'"' | b'\\' | b'/') => b,
                b'n' => b'\n',
                b't' => b'\t',
                b'r' => b'\r',
                b'b' => 8,
                b'f' => 12,
                b'u' => {
                    let mut code = self.hex(i)?;
                    i += 4;
                    if (0xD800..0xDC00).contains(&code) {
                        if source.get(i..i + 2)? != b"\\u" {
                            return None;
                        }
                        let low = self.hex(i + 2)?;
                        if !(0xDC00..0xE000).contains(&low) {
                            return None;
                        }
                        code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                        i += 6;
                    }
                    // `None` for the second half of a pair on its own.
                    let c = char::from_u32(code)?;
                    self.side
                        .extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                    plain = i;
                    i = plain_end(source, i);
                    continue;
                }
                _ => return None,
            };
            self.side.push(byte);
            plain = i;
            i = plain_end(source, i);
        }
        let len = (self.side.len() - from) as u64;
        self.push(TEXT | SIDE | len << KIND_BITS, from as u64);
        Some(i + 1)
    }

    /// The four hexadecimal digits at `i`.
    fn hex(&self, i: usize) -> Option<u32> {
        let mut code = 0;
        for &b in self.source.get(i..i + 4)? {
            code = code << 4 | (b as char).to_digit(16)?;
        }
        Some(code)
    }

    /// The number at `start`.
    #[inline]
    fn number(&mut self, start: usize) -> Option<usize> {
        let source = self.source;
        let negative = source[start] == b'-';
        let first = start + usize::from(negative);
        let mut i = first;
        // The digits, as a whole number; wrong past 19 of them.
        let mut digits: u64 = 0;
        while let Some(b @ b'0'..=b'9') = source.get(i) {
            digits = digits.wrapping_mul(10).wrapping_add(u64::from(b - b'0'));
            i += 1;
        }
        let whole = i - first;
        if whole == 0 || (whole > 1 && source[first] == b'0') {
            return None;
        }
        if !matches!(source.get(i), Some(b'.' | b'e' | b'E')) {
            if whole <= 19 {
                if !negative {
                    let kind = if digits <= i64::MAX as u64 {
                        INTEGER
                    } else {
                        UNSIGNED
                    };
                    self.push(kind, digits);
                    return Some(i);
                }
                if digits <= 1 << 63 {
                    self.push(INTEGER, digits.wrapping_neg());
                    return Some(i);
                }
            } else if let Ok(digits) = self.text(start, i).parse::<u64>() {
                self.push(UNSIGNED, digits);
                return Some(i);
            }
            return self.float(start, i);
        }
        let mut exponent: i64 = 0;
        let mut count = whole;
        if source[i] == b'.' {
            i += 1;
            let from = i;
            while let Some(b @ b'0'..=b'9') = source.get(i) {
                digits = digits.wrapping_mul(10).wrapping_add(u64::from(b - b'0'));
                i += 1;
            }
            if i == from {
                return None;
            }
            count += i - from;
            exponent = -((i - from) as i64);
        }
        if let Some(b'e' | b'E') = source.get(i) {
            i += 1;
            let minus = source.get(i) == Some(&b'-');
            if let Some(b'+' | b'-') = source.get(i) {
                i += 1;
            }
            let from = i;
            let mut written: i64 = 0;
            while let Some(b @ b'0'..=b'9') = source.get(i) {
                written = (written * 10 + i64::from(b - b'0')).min(1 << 40);
                i += 1;
            }
            if i == from {
                return None;
            }
            exponent += if minus { -written } else { written };
        }
        // Both numbers are exact as a `float`, so that one operation on
        // them rounds once, as it should (Clinger).
        const POWERS: [f64; 23] = [
            1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
            1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
        ];
        if count <= 19 && digits <= 1 << 53 && exponent.unsigned_abs() <= 22 {
            let power = POWERS[exponent.unsigned_abs() as usize];
            let value = if exponent < 0 {
                digits as f64 / power
            } else {
                digits as f64 * power
            };
            let value = if negative { -value } else { value };
            self.push(NUMBER, value.to_bits());
            return Some(i);
        }
        self.float(start, i)
    }

    fn text(&self, start: usize, end: usize) -> &'a str {
        // A number is ASCII.
        std::str::from_utf8(&self.source[start..end]).expect("digits")
    }

    /// The number from `start` to `end`, however it is written.
    #[cold]
    fn float(&mut self, start: usize, end: usize) -> Option<usize> {
        let value: f64 = self.text(start, end).parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        self.push(NUMBER, value.to_bits());
        Some(end)
    }

    fn string_at(&self, at: usize) -> &[u8] {
        let (word, start) = (self.words[at], self.words[at + 1] as usize);
        let from = if word & SIDE == 0 {
            self.source
        } else {
            &self.side
        };
        &from[start..start + (word >> KIND_BITS) as usize]
    }

    /// Whether the key just read, the last in the tape, is a key of
    /// `object` already; of one with many keys, `close` looks at them all.
    #[inline]
    fn seen(&mut self, object: &Open) -> bool {
        let last = self.words.len() - 2;
        let short = short(self.string_at(last));
        let before = &self.keys[object.first..];
        let found = before.len() < FEW_KEYS
            && before.contains(&short)
            && self
                .keys_of(object.at)
                .filter(|k| *k == self.string_at(last))
                .count()
                > 1;
        self.keys.push(short);
        found
    }

    /// Whether an object with many keys, which ends here, has one twice.
    #[cold]
    fn twice(&mut self, object: &Open) -> bool {
        let keys = &mut self.keys[object.first..];
        keys.sort_unstable();
        if keys.windows(2).all(|pair| pair[0] != pair[1]) {
            return false;
        }
        // Two that are the same in short.
        let mut seen = HashSet::new();
        !self.keys_of(object.at).all(|key| seen.insert(key))
    }

    /// The keys the object at `object` has so far.
    fn keys_of(&self, object: usize) -> impl Iterator<Item = &[u8]> {
        let mut at = object + 2;
        std::iter::from_fn(move || {
            if at >= self.words.len() {
                return None;
            }
            let key = self.string_at(at);
            at = match self.words.get(at + 2).map(|word| word & KIND) {
                Some(LIST | FIELDS) => self.words[at + 3] as usize,
                _ => at + 4,
            };
            Some(key)
        })
    }
}

/// The most keys of an object that are compared with each new one.
const FEW_KEYS: usize = 32;

/// The length of `key` and its first and last bytes, mixed.
#[inline]
fn short(key: &[u8]) -> u64 {
    let word = |at: usize| u64::from_le_bytes(key[at..at + 8].try_into().expect("8 bytes"));
    let (first, last) = match key.len() {
        n @ 8.. => (word(0), word(n - 8)),
        n @ 4..8 => {
            let half =
                |at: usize| u32::from_le_bytes(key[at..at + 4].try_into().expect("4 bytes")) as u64;
            (half(0), half(n - 4))
        }
        n @ 1.. => (
            u64::from(key[0]) | u64::from(key[n / 2]) << 8,
            u64::from(key[n - 1]),
        ),
        0 => (0, 0),
    };
    (first ^ last.rotate_left(29) ^ key.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::printed;

    /// `text` read and printed, or `None` when the stdlib's parser must
    /// read it.
    fn read(text: &str) -> Option<String> {
        let mut tape = Tape::new(text.as_bytes(), Vec::new());
        tape.read().then(|| printed(&tape.words, text.as_bytes()))
    }

    fn same(text: &str) {
        assert_eq!(read(text).as_deref(), Some(text));
    }

    #[test]
    fn values_are_read() {
        assert_eq!(
            read(" {\"a\": [1, -2, 3.5,\ttrue, false,\r\nnull, \"xé\"] , \"b\": { }, \"c\": [ ]} "),
            Some(r#"{"a":[1,-2,3.5,true,false,null,"xé"],"b":{},"c":[]}"#.to_string())
        );
        for text in [
            "1",
            "\"\"",
            "\"text\"",
            "true",
            "null",
            "[]",
            "{}",
            "[[],[[]],{}]",
        ] {
            same(text);
        }
    }

    #[test]
    fn whole_numbers_are_an_int_then_a_u64_then_a_float() {
        same("[9223372036854775807,9223372036854775808,18446744073709551615]");
        same("[-9223372036854775808,0,-1]");
        let read_all = |texts: &[(&str, &str)]| {
            for (text, want) in texts {
                assert_eq!(read(text).as_deref(), Some(*want), "{text}");
            }
        };
        read_all(&[
            ("18446744073709551616", "1.8446744073709552e19"),
            ("-9223372036854775809", "-9.223372036854776e18"),
            ("-0", "0"),
            ("-0.0", "-0.0"),
            ("-0e5", "-0.0"),
            ("1e2", "100.0"),
            ("9007199254740993.0", "9007199254740992.0"),
            ("0.1e-400", "0.0"),
            ("2.2250738585072011e-308", "2.225073858507201e-308"),
        ]);
    }

    #[test]
    fn strings_with_escapes_are_read() {
        assert_eq!(
            read(
                r#"{"\u0041\n": "a\"\\\/\b\f\r\tz", "b": "\ud83d\ude00", "c": ["plain", "\u00e9"]}"#
            ),
            Some(r#"{"A\n":"a\"\\/\b\f\r\tz","b":"😀","c":["plain","é"]}"#.to_string())
        );
    }

    #[test]
    fn what_the_stdlib_parser_must_read_is_refused() {
        // Errors, for their message (D48).
        for text in [
            "",
            " ",
            "[1,]",
            "[,1]",
            "[1 2]",
            "[1",
            "[",
            "{",
            "{\"a\"",
            "{\"a\":",
            "{\"a\":1",
            "{\"a\":1,}",
            "{\"a\" 1}",
            "{1:1}",
            "{\"a\":1]",
            "[1}",
            "[01]",
            "-",
            "-a",
            "1.",
            ".5",
            "1e",
            "1e+",
            "+1",
            "nul",
            "nulll",
            "True",
            "[1] 2",
            "\"",
            "\"a",
            "\"\\",
            "\"\\\"",
            "\"\\x\"",
            "\"\\u12\"",
            "\"\\u12g4\"",
            "\"\n\"",
            "\"\u{1}\"",
            r#""\ud800""#,
            r#""\ud800\u0041""#,
            r#""\udc00""#,
            r#""\ud800x""#,
            "1e999",
            "\u{a0}1",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn an_object_with_a_key_twice_is_refused() {
        assert_eq!(read(r#"{"k": 1, "j": [{"k": 1}], "k": 3}"#), None);
        assert_eq!(read(r#"{"k": 1, "\u006b": 3}"#), None);
        same(r#"{"k":{"k":{"k":1}},"j":[{"k":1},{"k":2}]}"#);
        // Many keys are looked at together, at the end; these are the same
        // in short, as their first and last bytes and lengths are.
        let object = |last: usize| {
            let keys: Vec<String> = (0..=last)
                .map(|i| format!(r#""12345678{:02}12345678":{{"a":{i}}}"#, i % 90))
                .collect();
            format!("{{{}}}", keys.join(","))
        };
        same(&object(20));
        same(&object(89));
        assert_eq!(read(&object(90)), None);
    }

    #[test]
    fn values_nest_128_levels_deep() {
        let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        same(&deep(128));
        assert_eq!(read(&deep(129)), None);
        let objects = |n: usize| format!("{}1{}", r#"{"a":"#.repeat(n), "}".repeat(n));
        same(&objects(128));
        assert_eq!(read(&objects(129)), None);
    }

    /// Numbers that look random, and are the same each time.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }

        fn value(&mut self, depth: usize, out: &mut String) {
            match self.below(if depth == 0 { 5 } else { 8 }) {
                0 => out.push_str(["null", "true", "false"][self.below(3)]),
                1 => out.push_str(&(self.next() as i64 >> self.below(64)).to_string()),
                2 => {
                    let x = f64::from_bits(self.next());
                    out.push_str(&format!("{:?}", if x.is_finite() { x } else { 0.5 }));
                }
                3 => out.push_str(&format!(
                    "{}.{}e{}",
                    self.below(99),
                    self.below(9999),
                    self.below(40)
                )),
                4 => self.string(out),
                5 | 6 => {
                    out.push('[');
                    for i in 0..self.below(5) {
                        out.push_str(if i > 0 { ", " } else { "" });
                        self.value(depth - 1, out);
                    }
                    out.push(']');
                }
                _ => {
                    out.push('{');
                    for i in 0..self.below(5) {
                        out.push_str(if i > 0 { "," } else { " " });
                        out.push_str(&format!("\"{i}"));
                        self.string(&mut String::new());
                        out.push_str("\": ");
                        self.value(depth - 1, out);
                    }
                    out.push('}');
                }
            }
        }

        fn string(&mut self, out: &mut String) {
            const PARTS: &[&str] = &[
                "a",
                "bc",
                "é",
                "✓",
                "😀",
                " ",
                "\\n",
                "\\\"",
                "\\\\",
                "\\u00e9",
                "\\ud83d\\ude00",
                "long enough to",
            ];
            out.push('"');
            for _ in 0..self.below(7) {
                out.push_str(PARTS[self.below(PARTS.len())]);
            }
            out.push('"');
        }
    }

    #[test]
    fn texts_are_read_as_sonic_rs_reads_them() {
        let mut random = Random(0x2545_F491_4F6C_DD1D);
        let (mut read_ones, mut refused) = (0, 0);
        for round in 0..20_000 {
            let mut text = String::new();
            random.value(4, &mut text);
            if round % 2 == 1 {
                // A byte changed, removed or put in somewhere.
                let mut bytes = text.into_bytes();
                let at = random.below(bytes.len());
                let byte = b"\"\\{}[],:0-.eE nu\n"[random.below(17)];
                match random.below(3) {
                    0 => bytes[at] = byte,
                    1 => drop(bytes.remove(at)),
                    _ => bytes.insert(at, byte),
                }
                let Ok(changed) = String::from_utf8(bytes) else {
                    continue;
                };
                text = changed;
            }
            if text.contains("-0") {
                // `sonic-rs` drops the sign of a zero.
                continue;
            }
            let theirs = sonic_rs::from_str::<sonic_rs::Value>(&text);
            match read(&text) {
                None => {
                    refused += 1;
                    assert!(theirs.is_err() || round % 2 == 1, "{text}");
                }
                Some(ours) => {
                    read_ones += 1;
                    let theirs = theirs.unwrap_or_else(|e| panic!("{text}: {e}"));
                    let again: sonic_rs::Value = sonic_rs::from_str(&ours).expect("JSON");
                    assert_eq!(again, theirs, "{text}");
                }
            }
        }
        assert!(
            read_ones > 10_000 && refused > 2_000,
            "{read_ones}, {refused}"
        );
    }

    #[test]
    fn numbers_are_read_as_rust_reads_them() {
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        for _ in 0..200_000 {
            let digits = random.next() >> random.below(64);
            let text = match random.below(3) {
                0 => format!("{digits}.{}", random.next() >> random.below(64)),
                1 => format!("{digits}e{}", random.below(60) as i64 - 30),
                _ => format!("0.{}e{}", digits, random.below(60) as i64 - 30),
            };
            let mut tape = Tape::new(text.as_bytes(), Vec::new());
            assert!(tape.read(), "{text}");
            let want: f64 = text.parse().unwrap();
            assert_eq!(f64::from_bits(tape.words[1]), want, "{text}");
        }
    }
}
