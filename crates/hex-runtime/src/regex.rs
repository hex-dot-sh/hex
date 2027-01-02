//! `Regex` for `hex/regex` (stdlib §6, T157, D107, D108, D158): JS
//! `RegExp` syntax, run by the `regex` crate in linear time.
//!
//! A pattern is written as JS writes it with the `u` flag, and translated
//! here into the crate's syntax, which differs in small ways: JS's `.`
//! stops at `\r`, `\u2028` and `\u2029` too; `\d`, `\w` and `\b` are ASCII;
//! `[` inside a class is a character; group names may hold `$`. What
//! needs backtracking (a backreference, a lookahead or a lookbehind) is
//! refused with the reason. Every character of the pattern is written
//! out escaped, so nothing of the crate's own syntax gets through.
//!
//! Matching follows JS's `exec` loop: after an empty match the next search
//! starts one character later. Offsets are bytes, as in Hex's `String`
//! (D13). `lib/hex/Regex.hex` builds the matches from them.
//!
//! The functions are written with `hex-ffi`: `regex_compile` is the symbol
//! `hex_export_hex_runtime_regexCompile`. A program that does not name
//! `Regex` calls none of them, and the linker leaves the crate out.

use std::sync::{Arc, Mutex};

use hex_ffi::{export, opaque, variant};
use regex::{CaptureLocations, Regex};

use crate::blocking::with_room;

/// The most groups inside one another: the crate takes no more either.
const DEEPEST: usize = 250;

/// Why `Regex.make` refused a pattern (`Regex.regexError`).
#[variant]
pub enum Problem {
    /// Not a JS pattern.
    InvalidPattern(String),
    /// A JS pattern that cannot run in linear time.
    Unsupported(String),
}

/// A compiled pattern, and the names of its groups.
///
/// `names` also says how many groups there are, as the pattern is written.
/// The crate cannot be asked: `CaptureLocations::len` leaves out the last
/// groups that can never take part in a match, such as `(a){0}`.
#[opaque]
#[derive(Clone)]
pub struct Compiled {
    regex: Regex,
    /// Per group, from group 1: its name, or `""`.
    names: Arc<Vec<String>>,
}

/// The flags of `Regex.make`, as bits.
const IGNORE_CASE: i64 = 1;
const MULTILINE: i64 = 2;
const DOT_ALL: i64 = 4;

/// Compiles `pattern` with the flags in `flags` (bits of `IGNORE_CASE`,
/// `MULTILINE` and `DOT_ALL`).
#[export]
pub fn regex_compile(pattern: &str, flags: i64) -> Result<Compiled, Problem> {
    with_room(|| compile(pattern, flags))
}

/// The most patterns that [`regex_kept`] keeps: those of `@pattern`, which
/// a program writes one by one.
const KEPT: usize = 256;

/// [`regex_compile`] for a pattern that stands in the program and is asked
/// for again and again: compiled the first time only.
#[export]
pub fn regex_kept(pattern: &str) -> Result<Compiled, Problem> {
    static ALL: Mutex<Vec<(String, Compiled)>> = Mutex::new(Vec::new());
    let all = || ALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, found)) = all().iter().find(|(p, _)| p == pattern) {
        return Ok(found.clone());
    }
    let made = with_room(|| compile(pattern, 0))?;
    let mut all = all();
    if all.len() < KEPT {
        all.push((pattern.to_string(), made.clone()));
    }
    Ok(made)
}

/// The names of the groups, from group 1; `""` for a group without one.
#[export]
pub fn regex_names(compiled: &Compiled) -> Vec<String> {
    compiled.names.to_vec()
}

/// Whether `text` holds a match.
#[export]
pub fn regex_test(compiled: &Compiled, text: &str) -> i64 {
    compiled.regex.is_match(text) as i64
}

/// The first match: the start and end of the whole match and of each
/// group, `-1` for a group that did not take part. An empty array when
/// there is none.
#[export]
pub fn regex_exec(compiled: &Compiled, text: &str) -> Vec<i64> {
    let mut locations = compiled.regex.capture_locations();
    let mut out = Vec::new();
    if compiled.regex.captures_read(&mut locations, text).is_some() {
        push_locations(compiled, &locations, &mut out);
    }
    out
}

/// Every match, as `regex_exec` gives one, one after the other.
#[export]
pub fn regex_exec_all(compiled: &Compiled, text: &str) -> Vec<i64> {
    let mut out = Vec::new();
    each_match(compiled, text, |locations| {
        push_locations(compiled, locations, &mut out);
        true
    });
    out
}

/// `text` with the first match (`all == 0`) or every match replaced by
/// `replacement`, whose `$` patterns are read as JS reads them.
#[export]
pub fn regex_replace(compiled: &Compiled, text: &str, replacement: &str, all: i64) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    each_match(compiled, text, |locations| {
        let (start, end) = locations.get(0).unwrap_or((0, 0));
        out.push_str(&text[last..start]);
        substitute(compiled, text, locations, replacement, &mut out);
        last = end;
        all != 0
    });
    out.push_str(&text[last..]);
    out
}

/// `text` split at each match, with the groups of each match in between
/// (`""` for a group that did not take part), as JS's `split`.
#[export]
pub fn regex_split(compiled: &Compiled, text: &str) -> Vec<String> {
    let regex = &compiled.regex;
    let mut locations = regex.capture_locations();
    if text.is_empty() {
        return if regex.captures_read_at(&mut locations, text, 0).is_some() {
            Vec::new()
        } else {
            vec![String::new()]
        };
    }
    let mut out = Vec::new();
    // `p` is where the next piece starts, `q` where the search does.
    let (mut p, mut q) = (0, 0);
    while q < text.len() {
        let Some(found) = regex.captures_read_at(&mut locations, text, q) else {
            break;
        };
        let (start, end) = (found.start(), found.end());
        if start >= text.len() {
            break;
        }
        if end == p {
            // An empty match where the last piece ended: one character on.
            q = next_char(text, start);
            continue;
        }
        out.push(text[p..start].to_string());
        for group in 1..=compiled.names.len() {
            out.push(
                locations
                    .get(group)
                    .map_or(String::new(), |(s, e)| text[s..e].to_string()),
            );
        }
        p = end;
        q = p;
    }
    out.push(text[p..].to_string());
    out
}

/// The byte after the character at `at`, or past the end.
fn next_char(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

fn push_locations(compiled: &Compiled, locations: &CaptureLocations, out: &mut Vec<i64>) {
    for group in 0..=compiled.names.len() {
        match locations.get(group) {
            Some((start, end)) => out.extend([start as i64, end as i64]),
            None => out.extend([-1, -1]),
        }
    }
}

/// Calls `found` with each match, as JS's `exec` loop finds them, until
/// it returns `false`.
fn each_match(compiled: &Compiled, text: &str, mut found: impl FnMut(&CaptureLocations) -> bool) {
    let mut locations = compiled.regex.capture_locations();
    let mut at = 0;
    while at <= text.len() {
        let Some(m) = compiled.regex.captures_read_at(&mut locations, text, at) else {
            break;
        };
        if !found(&locations) {
            break;
        }
        at = if m.start() == m.end() {
            next_char(text, m.end())
        } else {
            m.end()
        };
    }
}

/// Writes `replacement` for one match, reading `$$`, `$&`, `` $` ``,
/// `$'`, `$1`–`$99` and `$<name>` as JS's `GetSubstitution` does.
fn substitute(
    compiled: &Compiled,
    text: &str,
    locations: &CaptureLocations,
    replacement: &str,
    out: &mut String,
) {
    let (start, end) = locations.get(0).unwrap_or((0, 0));
    let groups = compiled.names.len();
    let group = |n: usize, out: &mut String| {
        if let Some((s, e)) = locations.get(n) {
            out.push_str(&text[s..e]);
        }
    };
    let named = compiled.names.iter().any(|name| !name.is_empty());
    let bytes = replacement.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some(offset) = replacement[i..].find('$') else {
            out.push_str(&replacement[i..]);
            break;
        };
        out.push_str(&replacement[i..i + offset]);
        i += offset;
        let next = bytes.get(i + 1).copied();
        match next {
            Some(b'$') => {
                out.push('$');
                i += 2;
            }
            Some(b'&') => {
                out.push_str(&text[start..end]);
                i += 2;
            }
            Some(b'`') => {
                out.push_str(&text[..start]);
                i += 2;
            }
            Some(b'\'') => {
                out.push_str(&text[end..]);
                i += 2;
            }
            Some(d @ b'0'..=b'9') => {
                let one = (d - b'0') as usize;
                let two = bytes
                    .get(i + 2)
                    .filter(|b| b.is_ascii_digit())
                    .map(|b| one * 10 + (b - b'0') as usize);
                if let Some(n) = two.filter(|n| (1..=groups).contains(n)) {
                    group(n, out);
                    i += 3;
                } else if (1..=groups).contains(&one) {
                    group(one, out);
                    i += 2;
                } else {
                    out.push('$');
                    i += 1;
                }
            }
            Some(b'<') if named => match replacement[i + 2..].find('>') {
                Some(close) => {
                    let name = &replacement[i + 2..i + 2 + close];
                    if let Some(n) = compiled.names.iter().position(|g| g == name) {
                        group(n + 1, out);
                    }
                    i += close + 3;
                }
                None => {
                    out.push('$');
                    i += 1;
                }
            },
            _ => {
                out.push('$');
                i += 1;
            }
        }
    }
}

fn compile(pattern: &str, flags: i64) -> Result<Compiled, Problem> {
    let translated = translate(pattern, flags)?;
    match regex::RegexBuilder::new(&translated.source).build() {
        Ok(regex) => Ok(Compiled {
            regex,
            names: Arc::new(translated.names),
        }),
        Err(regex::Error::CompiledTooBig(limit)) => Err(Problem::Unsupported(format!(
            "the pattern is too big: compiled, it would take more than {} MB. \
             A counted repeat such as {{1000}} copies what it repeats; \
             repeat less, or match in steps",
            limit / (1 << 20)
        ))),
        Err(error) => Err(Problem::InvalidPattern(syntax_message(&error))),
    }
}

/// The crate's own message for what the translation let through, which
/// can only be a Unicode property name it does not know.
fn syntax_message(error: &regex::Error) -> String {
    let text = error.to_string();
    let last = text
        .lines()
        .rev()
        .find(|line| line.starts_with("error: "))
        .map(|line| line.trim_start_matches("error: ").to_string());
    last.unwrap_or(text)
}

/// The pattern in the crate's syntax, and the names of its groups.
struct Translated {
    source: String,
    names: Vec<String>,
}

/// The flags in force at a point of the pattern.
#[derive(Clone, Copy)]
struct Flags {
    multiline: bool,
    dot_all: bool,
}

fn translate(pattern: &str, flags: i64) -> Result<Translated, Problem> {
    let mut t = Translator {
        pattern,
        at: 0,
        names: Vec::new(),
        groups: count_groups(pattern),
        depth: 0,
    };
    let mut source = String::new();
    if flags & IGNORE_CASE != 0 {
        source.push_str("(?i)");
    }
    let state = Flags {
        multiline: flags & MULTILINE != 0,
        dot_all: flags & DOT_ALL != 0,
    };
    t.disjunction(state, &mut source)?;
    if let Some(c) = t.peek() {
        // Only an unmatched `)` stops the top level early.
        return Err(t.invalid(t.at, &format!("`{c}` has no `(` to close")));
    }
    Ok(Translated {
        source,
        names: t.names,
    })
}

/// How many capturing groups the pattern has, for telling a
/// backreference from a number that names no group.
fn count_groups(pattern: &str) -> usize {
    let bytes = pattern.as_bytes();
    let (mut count, mut i, mut class) = (0, 0, false);
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'[' => class = true,
            b']' => class = false,
            b'(' if !class => {
                let rest = &pattern[i + 1..];
                if !rest.starts_with('?')
                    || (rest.starts_with("?<")
                        && !rest.starts_with("?<=")
                        && !rest.starts_with("?<!"))
                {
                    count += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    count
}

struct Translator<'a> {
    pattern: &'a str,
    /// The byte the translation has reached.
    at: usize,
    names: Vec<String>,
    groups: usize,
    /// How many groups the place it reads is inside.
    depth: usize,
}

/// A character class item, as the crate writes it inside `[...]`.
enum ClassItem {
    Char(char),
    /// A set such as `\d`, already written as a nested class.
    Set(String),
}

const SPACE: &str = "\\t\\n\\x0B\\x0C\\r \\x{A0}\\x{1680}\\x{2000}-\\x{200A}\\x{2028}\\x{2029}\\x{202F}\\x{205F}\\x{3000}\\x{FEFF}";

impl<'a> Translator<'a> {
    fn peek(&self) -> Option<char> {
        self.pattern[self.at..].chars().next()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.pattern[self.at..].chars().nth(n)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.at += c.len_utf8();
            true
        } else {
            false
        }
    }

    fn rest(&self) -> &'a str {
        &self.pattern[self.at..]
    }

    fn invalid(&self, at: usize, what: &str) -> Problem {
        Problem::InvalidPattern(format!("{what} (at index {at})"))
    }

    fn unsupported(&self, at: usize, what: &str, instead: &str) -> Problem {
        Problem::Unsupported(format!(
            "{what} at index {at} needs backtracking, and Hex regexes run in \
             linear time (RE2); {instead}"
        ))
    }

    fn disjunction(&mut self, flags: Flags, out: &mut String) -> Result<(), Problem> {
        loop {
            self.alternative(flags, out)?;
            if !self.eat('|') {
                return Ok(());
            }
            out.push('|');
        }
    }

    fn alternative(&mut self, flags: Flags, out: &mut String) -> Result<(), Problem> {
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                return Ok(());
            }
            self.term(flags, out)?;
        }
        Ok(())
    }

    fn term(&mut self, flags: Flags, out: &mut String) -> Result<(), Problem> {
        let start = self.at;
        let c = self.bump().unwrap_or('\0');
        let mut atom = String::new();
        let mut quantifiable = true;
        match c {
            '^' => {
                atom.push_str(if flags.multiline { "(?mR:^)" } else { "\\A" });
                quantifiable = false;
            }
            '$' => {
                atom.push_str(if flags.multiline { "(?mR:$)" } else { "\\z" });
                quantifiable = false;
            }
            '.' => atom.push_str(if flags.dot_all {
                "[\\x{0}-\\x{10FFFF}]"
            } else {
                "[^\\n\\r\\x{2028}\\x{2029}]"
            }),
            '(' => self.group(start, flags, &mut atom)?,
            '[' => self.class(start, &mut atom)?,
            '\\' => match self.peek() {
                Some('b') => {
                    self.bump();
                    atom.push_str("(?-u:\\b)");
                    quantifiable = false;
                }
                Some('B') => {
                    self.bump();
                    atom.push_str("(?-u:\\B)");
                    quantifiable = false;
                }
                _ => match self.escape(start, false)? {
                    ClassItem::Char(c) => push_char(c, &mut atom),
                    ClassItem::Set(set) => atom.push_str(&set),
                },
            },
            '*' | '+' | '?' => {
                return Err(self.invalid(start, &format!("`{c}` has nothing to repeat")));
            }
            '{' => {
                return Err(self.invalid(
                    start,
                    "`{` has nothing to repeat; write `\\{` for the character",
                ));
            }
            '}' | ']' => {
                return Err(self.invalid(
                    start,
                    &format!("a lone `{c}`; write `\\{c}` for the character"),
                ));
            }
            c => push_char(c, &mut atom),
        }
        let quantifier = self.quantifier()?;
        match quantifier {
            Some(q) if !quantifiable => Err(self.invalid(
                start,
                &format!(
                    "`{}` cannot be repeated with `{q}`",
                    &self.pattern[start..start + 1 + (c == '\\') as usize]
                ),
            )),
            Some(q) => {
                out.push_str("(?:");
                out.push_str(&atom);
                out.push(')');
                out.push_str(&q);
                Ok(())
            }
            None => {
                out.push_str(&atom);
                Ok(())
            }
        }
    }

    /// A quantifier after an atom, in the crate's syntax.
    fn quantifier(&mut self) -> Result<Option<String>, Problem> {
        let start = self.at;
        let mut q = match self.peek() {
            Some(c @ ('*' | '+' | '?')) => {
                self.bump();
                c.to_string()
            }
            Some('{') => {
                self.bump();
                let Some(min) = self.number() else {
                    return Err(self.invalid(
                        start,
                        "`{` has nothing to repeat; write `\\{` for the character",
                    ));
                };
                let max = if self.eat(',') {
                    if self.peek() == Some('}') {
                        None
                    } else {
                        match self.number() {
                            Some(max) => Some(max),
                            None => return Err(self.invalid(start, "an unfinished `{` repeat")),
                        }
                    }
                } else {
                    Some(min.clone())
                };
                if !self.eat('}') {
                    return Err(self.invalid(start, "an unfinished `{` repeat"));
                }
                let big = |n: &str| n.parse::<u32>().is_err();
                if big(&min) || max.as_deref().is_some_and(big) {
                    return Err(Problem::Unsupported(format!(
                        "the repeat at index {start} is too big; Hex counts repeats up to {}",
                        u32::MAX
                    )));
                }
                if let Some(max) = &max {
                    if min.parse::<u32>().unwrap_or(0) > max.parse::<u32>().unwrap_or(0) {
                        return Err(self.invalid(
                            start,
                            &format!("the repeat {{{min},{max}}} has its numbers out of order"),
                        ));
                    }
                }
                match max {
                    Some(max) if max == min => format!("{{{min}}}"),
                    Some(max) => format!("{{{min},{max}}}"),
                    None => format!("{{{min},}}"),
                }
            }
            _ => return Ok(None),
        };
        if self.eat('?') {
            q.push('?');
        }
        Ok(Some(q))
    }

    fn number(&mut self) -> Option<String> {
        let digits: String = self
            .rest()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if digits.is_empty() {
            return None;
        }
        self.at += digits.len();
        // Leading zeros do not change the count.
        let trimmed = digits.trim_start_matches('0');
        Some(if trimmed.is_empty() {
            "0".to_string()
        } else {
            trimmed.to_string()
        })
    }

    fn group(&mut self, start: usize, flags: Flags, out: &mut String) -> Result<(), Problem> {
        let mut inner = flags;
        if self.eat('?') {
            let rest = self.rest();
            if rest.starts_with('=') || rest.starts_with('!') {
                return Err(self.unsupported(
                    start,
                    &format!("the lookahead `(?{}`", &rest[..1]),
                    "match the text that follows as part of the pattern, \
                     or check it in Hex after the match",
                ));
            }
            if rest.starts_with("<=") || rest.starts_with("<!") {
                return Err(self.unsupported(
                    start,
                    &format!("the lookbehind `(?{}`", &rest[..2]),
                    "match the text before as part of the pattern, \
                     or check it in Hex after the match",
                ));
            }
            if self.eat(':') {
                out.push_str("(?:");
            } else if self.eat('<') {
                let name = self.group_name(start)?;
                if self.names.contains(&name) {
                    return Err(
                        self.invalid(start, &format!("the group name `{name}` is used twice"))
                    );
                }
                self.names.push(name);
                out.push('(');
            } else {
                out.push_str(&self.modifiers(start, &mut inner)?);
            }
        } else {
            self.names.push(String::new());
            out.push('(');
        }
        self.depth += 1;
        if self.depth > DEEPEST {
            return Err(Problem::Unsupported(format!(
                "the group at index {start} is inside {DEEPEST} others; \
                 Hex regexes nest at most {DEEPEST} groups"
            )));
        }
        self.disjunction(inner, out)?;
        self.depth -= 1;
        if !self.eat(')') {
            return Err(self.invalid(start, "this `(` is never closed"));
        }
        out.push(')');
        Ok(())
    }

    /// `(?ims-ims:` (ES2025): `i` goes to the crate, `m` and `s` change
    /// how `^`, `$` and `.` are translated inside.
    fn modifiers(&mut self, start: usize, flags: &mut Flags) -> Result<String, Problem> {
        let bad = |t: &Self| {
            t.invalid(start, "`(?` starts a group the pattern does not know; JS knows `(?:`, `(?<name>`, `(?=`, `(?!`, `(?<=`, `(?<!` and flags such as `(?i:`")
        };
        let mut seen = String::new();
        let (mut on, mut off) = (String::new(), String::new());
        let mut removing = false;
        loop {
            match self.bump() {
                Some(c @ ('i' | 'm' | 's')) => {
                    if seen.contains(c) {
                        return Err(self.invalid(start, &format!("the flag `{c}` is given twice")));
                    }
                    seen.push(c);
                    if removing {
                        off.push(c)
                    } else {
                        on.push(c)
                    }
                }
                Some('-') if !removing => removing = true,
                Some(':') => break,
                _ => return Err(bad(self)),
            }
        }
        if seen.is_empty() {
            return Err(bad(self));
        }
        if on.contains('m') {
            flags.multiline = true;
        }
        if off.contains('m') {
            flags.multiline = false;
        }
        if on.contains('s') {
            flags.dot_all = true;
        }
        if off.contains('s') {
            flags.dot_all = false;
        }
        Ok(match (on.contains('i'), off.contains('i')) {
            (true, _) => "(?i:".to_string(),
            (_, true) => "(?-i:".to_string(),
            _ => "(?:".to_string(),
        })
    }

    fn group_name(&mut self, start: usize) -> Result<String, Problem> {
        let mut name = String::new();
        loop {
            match self.bump() {
                Some('>') if !name.is_empty() => return Ok(name),
                Some(c)
                    if (name.is_empty() && (c.is_alphabetic() || c == '$' || c == '_'))
                        || (!name.is_empty()
                            && (c.is_alphanumeric()
                                || matches!(c, '$' | '_' | '\u{200C}' | '\u{200D}'))) =>
                {
                    name.push(c)
                }
                _ => {
                    return Err(self.invalid(
                        start,
                        "a group name is a letter, `$` or `_`, then letters, digits, `$` or `_`, and `>`",
                    ));
                }
            }
        }
    }

    /// The escape after a `\` at `start`, outside a class or in one.
    fn escape(&mut self, start: usize, in_class: bool) -> Result<ClassItem, Problem> {
        let Some(c) = self.bump() else {
            return Err(self.invalid(start, "the pattern ends with a lone `\\`"));
        };
        Ok(match c {
            'd' => ClassItem::Set("[0-9]".into()),
            'D' => ClassItem::Set("[^0-9]".into()),
            'w' => ClassItem::Set("[0-9A-Za-z_]".into()),
            'W' => ClassItem::Set("[^0-9A-Za-z_]".into()),
            's' => ClassItem::Set(format!("[{SPACE}]")),
            'S' => ClassItem::Set(format!("[^{SPACE}]")),
            'p' | 'P' => {
                let open = self.at;
                if !self.eat('{') {
                    return Err(self.invalid(
                        start,
                        &format!("`\\{c}` needs a property in braces, such as `\\{c}{{L}}`"),
                    ));
                }
                let name: String = self.rest().chars().take_while(|&ch| ch != '}').collect();
                if !self.rest()[name.len()..].starts_with('}')
                    || name.is_empty()
                    || !name
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '=')
                {
                    return Err(self.invalid(
                        open,
                        &format!("`\\{c}{{` needs a property name and `}}`, such as `\\{c}{{L}}`"),
                    ));
                }
                self.at += name.len() + 1;
                ClassItem::Set(format!("\\{c}{{{name}}}"))
            }
            'f' => ClassItem::Char('\x0C'),
            'n' => ClassItem::Char('\n'),
            'r' => ClassItem::Char('\r'),
            't' => ClassItem::Char('\t'),
            'v' => ClassItem::Char('\x0B'),
            'b' if in_class => ClassItem::Char('\x08'),
            '-' if in_class => ClassItem::Char('-'),
            'c' => match self.peek() {
                Some(letter) if letter.is_ascii_alphabetic() => {
                    self.bump();
                    ClassItem::Char(char::from(letter as u8 % 32))
                }
                _ => return Err(self.invalid(start, "`\\c` needs a letter, such as `\\cJ`")),
            },
            '0' if !self.peek().is_some_and(|d| d.is_ascii_digit()) => ClassItem::Char('\0'),
            '0'..='9' => {
                let digits: String = std::iter::once(c)
                    .chain(self.rest().chars().take_while(char::is_ascii_digit))
                    .collect();
                self.at += digits.len() - 1;
                let n: usize = digits.parse().unwrap_or(usize::MAX);
                if !in_class && c != '0' && n <= self.groups {
                    return Err(self.unsupported(
                        start,
                        &format!("the backreference `\\{digits}`"),
                        "capture the group and compare its text in Hex after the match",
                    ));
                }
                return Err(self.invalid(
                    start,
                    &format!(
                        "`\\{digits}` names no group; write `\\x{:02X}` for a character code",
                        n.min(255)
                    ),
                ));
            }
            'k' => {
                if self.rest().starts_with('<') && self.rest().contains('>') {
                    let end = self.rest().find('>').unwrap_or(0);
                    let reference = format!("\\k{}", &self.rest()[..=end]);
                    return Err(self.unsupported(
                        start,
                        &format!("the backreference `{reference}`"),
                        "capture the group and compare its text in Hex after the match",
                    ));
                }
                return Err(self.invalid(start, "`\\k` needs a group name, such as `\\k<year>`"));
            }
            'x' => {
                let hex: String = self.rest().chars().take(2).collect();
                if hex.len() != 2 || !hex.chars().all(|h| h.is_ascii_hexdigit()) {
                    return Err(self.invalid(start, "`\\x` needs two hex digits, such as `\\x41`"));
                }
                self.at += 2;
                ClassItem::Char(char::from(u8::from_str_radix(&hex, 16).unwrap_or(0)))
            }
            'u' => ClassItem::Char(self.unicode_escape(start)?),
            '^' | '$' | '\\' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|'
            | '/' => ClassItem::Char(c),
            _ => {
                return Err(self.invalid(
                    start,
                    &format!("`\\{c}` is not an escape; write `{c}` for the character itself"),
                ));
            }
        })
    }

    /// `\uXXXX`, a surrogate pair of them, or `\u{X...}`.
    fn unicode_escape(&mut self, start: usize) -> Result<char, Problem> {
        let code = if self.eat('{') {
            let hex: String = self.rest().chars().take_while(|&h| h != '}').collect();
            if hex.is_empty()
                || !hex.chars().all(|h| h.is_ascii_hexdigit())
                || !self.rest()[hex.len()..].starts_with('}')
            {
                return Err(self.invalid(
                    start,
                    "`\\u{` needs hex digits and `}`, such as `\\u{1F600}`",
                ));
            }
            self.at += hex.len() + 1;
            u32::from_str_radix(&hex, 16).unwrap_or(u32::MAX)
        } else {
            let first = self.four_hex(start)?;
            if (0xD800..0xDC00).contains(&first)
                && self.rest().starts_with("\\u")
                && self.rest()[2..]
                    .chars()
                    .take(4)
                    .all(|h| h.is_ascii_hexdigit())
            {
                let save = self.at;
                self.at += 2;
                let second = self.four_hex(start)?;
                if (0xDC00..0xE000).contains(&second) {
                    0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                } else {
                    self.at = save;
                    first
                }
            } else {
                first
            }
        };
        match char::from_u32(code) {
            Some(c) => Ok(c),
            None if code <= 0x10FFFF => Err(self.invalid(
                start,
                "a lone surrogate cannot be in a Hex string, which is UTF-8",
            )),
            None => Err(self.invalid(start, "`\\u{...}` is past U+10FFFF, the last character")),
        }
    }

    fn four_hex(&mut self, start: usize) -> Result<u32, Problem> {
        let hex: String = self.rest().chars().take(4).collect();
        if hex.len() != 4 || !hex.chars().all(|h| h.is_ascii_hexdigit()) {
            return Err(self.invalid(
                start,
                "`\\u` needs four hex digits, such as `\\u00E9`, or `\\u{...}`",
            ));
        }
        self.at += 4;
        Ok(u32::from_str_radix(&hex, 16).unwrap_or(0))
    }

    /// A class `[...]` whose `[` was at `start`.
    fn class(&mut self, start: usize, out: &mut String) -> Result<(), Problem> {
        let negated = self.eat('^');
        let mut items = String::new();
        let mut empty = true;
        loop {
            let at = self.at;
            let first = match self.bump() {
                None => return Err(self.invalid(start, "this `[` is never closed")),
                Some(']') => break,
                Some('\\') => self.escape(at, true)?,
                Some(c) => ClassItem::Char(c),
            };
            empty = false;
            if self.peek() == Some('-') && self.peek_at(1).is_some_and(|c| c != ']') {
                self.bump();
                let at_end = self.at;
                let last = match self.bump() {
                    Some('\\') => self.escape(at_end, true)?,
                    Some(c) => ClassItem::Char(c),
                    None => return Err(self.invalid(start, "this `[` is never closed")),
                };
                match (first, last) {
                    (ClassItem::Char(a), ClassItem::Char(b)) => {
                        if a > b {
                            return Err(self.invalid(
                                at,
                                &format!(
                                    "the range `{}` is out of order",
                                    &self.pattern[at..self.at]
                                ),
                            ));
                        }
                        push_char(a, &mut items);
                        items.push('-');
                        push_char(b, &mut items);
                    }
                    _ => {
                        return Err(self.invalid(at, &format!(
                            "the range `{}` has a set such as `\\d` at an end; write `\\-` for a `-`",
                            &self.pattern[at..self.at]
                        )));
                    }
                }
            } else {
                match first {
                    ClassItem::Char(c) => push_char(c, &mut items),
                    ClassItem::Set(set) => items.push_str(&set),
                }
            }
        }
        match (empty, negated) {
            // `[]` matches nothing, and `[^]` any character.
            (true, false) => out.push_str("[^\\x{0}-\\x{10FFFF}]"),
            (true, true) => out.push_str("[\\x{0}-\\x{10FFFF}]"),
            (false, _) => {
                out.push('[');
                if negated {
                    out.push('^');
                }
                out.push_str(&items);
                out.push(']');
            }
        }
        Ok(())
    }
}

/// Writes `c` so the crate reads it as that character, in a class or out.
fn push_char(c: char, out: &mut String) {
    if c.is_ascii_alphanumeric() {
        out.push(c);
    } else {
        out.push_str(&format!("\\x{{{:X}}}", c as u32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(pattern: &str) -> String {
        match translate(pattern, 0) {
            Ok(t) => t.source,
            Err(Problem::InvalidPattern(m) | Problem::Unsupported(m)) => panic!("{m}"),
        }
    }

    fn problem(pattern: &str) -> String {
        match compile(pattern, 0) {
            Ok(_) => panic!("{pattern} compiled"),
            Err(Problem::InvalidPattern(m)) => format!("invalid: {m}"),
            Err(Problem::Unsupported(m)) => format!("unsupported: {m}"),
        }
    }

    #[test]
    fn a_pattern_of_the_program_is_compiled_once() {
        let first = regex_kept("^(?<a>x)\\d+$").ok().unwrap();
        let again = regex_kept("^(?<a>x)\\d+$").ok().unwrap();
        assert!(Arc::ptr_eq(&first.names, &again.names));
        assert_eq!(regex_names(&again), ["a"]);
        assert_eq!(regex_test(&again, "x12"), 1);
        assert!(regex_kept("(").is_err());
    }

    fn compiled(pattern: &str, flags: i64) -> Compiled {
        match compile(pattern, flags) {
            Ok(c) => c,
            Err(Problem::InvalidPattern(m) | Problem::Unsupported(m)) => panic!("{m}"),
        }
    }

    #[test]
    fn every_character_is_written_escaped() {
        assert_eq!(source("a.b"), "a[^\\n\\r\\x{2028}\\x{2029}]b");
        assert_eq!(source("[[&&]"), "[\\x{5B}\\x{26}\\x{26}]");
        assert_eq!(source("^a$"), "\\Aa\\z");
        assert_eq!(source("(?<y>\\d)+"), "(?:([0-9]))+");
    }

    #[test]
    fn what_cannot_be_linear_is_refused_with_why() {
        assert!(problem("(a)\\1").starts_with("unsupported: the backreference `\\1` at index 3"));
        assert!(problem("(?<y>a)\\k<y>").contains("`\\k<y>`"));
        assert!(problem("a(?=b)").starts_with("unsupported: the lookahead `(?=` at index 1"));
        assert!(problem("(?<!a)b").starts_with("unsupported: the lookbehind `(?<!`"));
        assert!(problem("\\1(a)").starts_with("unsupported"));
        assert!(problem("\\3(a)").starts_with("invalid: `\\3` names no group"));
        assert!(problem("a{4294967296}").starts_with("unsupported"));
        assert!(problem("(?:a{1000}){1000}").starts_with("unsupported: the pattern is too big"));
    }

    #[test]
    fn what_js_refuses_with_u_is_refused() {
        for (pattern, why) in [
            ("a{", "nothing to repeat"),
            ("a}", "lone `}`"),
            ("]", "lone `]`"),
            ("*", "nothing to repeat"),
            ("a**", "nothing to repeat"),
            ("^*", "cannot be repeated"),
            ("(a", "never closed"),
            ("a)", "no `(`"),
            ("[a", "never closed"),
            ("[z-a]", "out of order"),
            ("[\\d-z]", "has a set"),
            ("\\a", "not an escape"),
            ("\\-", "not an escape"),
            ("\\x4", "two hex digits"),
            ("\\uD800", "lone surrogate"),
            ("\\u{110000}", "past U+10FFFF"),
            ("(?<a>x)(?<a>y)", "used twice"),
            ("(?<1a>x)", "group name"),
            ("(?x:a)", "does not know"),
            ("(?ii:a)", "twice"),
            ("a{2,1}", "out of order"),
            ("\\p{Nope}", "invalid"),
            ("\\", "lone `\\`"),
        ] {
            let got = problem(pattern);
            assert!(got.contains(why), "{pattern}: {got}");
        }
    }

    #[test]
    fn matches_follow_js() {
        let re = compiled("a*", 0);
        assert_eq!(regex_exec_all(&re, "baaab"), [0, 0, 1, 4, 4, 4, 5, 5]);
        assert_eq!(regex_replace(&re, "baaab", "-", 1), "-b--b-");
        let re = compiled("(?:)", 0);
        assert_eq!(regex_split(&re, "abc"), ["a", "b", "c"]);
        assert_eq!(regex_split(&re, ""), Vec::<String>::new());
        let re = compiled("(-)|(\\+)", 0);
        assert_eq!(regex_split(&re, "a-b+c"), ["a", "-", "", "b", "", "+", "c"]);
        let re = compiled("é|.", 0);
        assert_eq!(regex_exec_all(&compiled("", 0), "é"), [0, 0, 2, 2]);
        assert_eq!(regex_replace(&re, "éa", "[$&]", 1), "[é][a]");
    }

    #[test]
    fn replacements_read_dollar_patterns_as_js() {
        let re = compiled("(?<y>\\d+)-(\\d+)", 0);
        let r = |with: &str| regex_replace(&re, "x 12-34 y", with, 0);
        assert_eq!(r("$2-$1"), "x 34-12 y");
        assert_eq!(r("$<y>|$&|$`|$'|$$"), "x 12|12-34|x | y|$ y");
        assert_eq!(r("$0 $3 $10 $<z> $<y"), "x $0 $3 120  $<y y");
        let plain = compiled("b", 0);
        assert_eq!(regex_replace(&plain, "abc", "$<x>", 0), "a$<x>c");
    }

    #[test]
    fn a_last_group_that_never_matches_counts() {
        for pattern in ["(b)(a){0}", "(b)(?<n>a){0,0}", "(b)(a[])?", "(b)|(a)[]"] {
            let re = compiled(pattern, 0);
            assert_eq!(regex_exec(&re, "xb"), [1, 2, 1, 2, -1, -1], "{pattern}");
            assert_eq!(
                regex_exec_all(&re, "bxb"),
                [0, 1, 0, 1, -1, -1, 2, 3, 2, 3, -1, -1],
                "{pattern}"
            );
            assert_eq!(regex_replace(&re, "xby", "[$2$1$3]", 0), "x[b$3]y");
            assert_eq!(regex_split(&re, "xby"), ["x", "b", "", "y"], "{pattern}");
        }
        let named = compiled("(b)(?<n>a){0}", 0);
        assert_eq!(regex_replace(&named, "xby", "[$<n>]", 0), "x[]y");
        // No group takes part at all.
        let none = compiled("x(?:(a)|c){0}", 0);
        assert_eq!(regex_exec(&none, "x"), [0, 1, -1, -1]);
    }

    #[test]
    fn differences_from_js() {
        // A group in a repeat keeps what it last captured; JS clears it
        // at each pass, and drops a pass that matched nothing: Node gives
        // `undefined` for both.
        assert_eq!(regex_exec(&compiled("(?:(a)|b)+", 0), "ab"), [0, 2, 0, 1]);
        assert_eq!(regex_exec(&compiled("(a*)+", 0), "b"), [0, 0, 0, 0]);
        // With `ignoreCase`, `\P{Lu}` is what is left without the upper
        // case letters and their lower case; JS asks whether either case
        // is no upper case letter (Node: `true` for `a` and for `A`).
        // `[^\p{Lu}]` matches neither in both.
        let re = compiled("\\P{Lu}", IGNORE_CASE);
        assert_eq!((regex_test(&re, "a"), regex_test(&re, "A")), (0, 0));
        assert_eq!(regex_test(&re, "1"), 1);
        // With `multiline`, lines end at `\n`, `\r` and `\r\n`; JS also
        // ends them at U+2028 and U+2029, and sees a line between `\r`
        // and `\n` (Node: `[4]` and `[2, 3, 4]`).
        assert_eq!(
            regex_exec_all(&compiled("^a", MULTILINE), "x\u{2028}a"),
            Vec::<i64>::new()
        );
        assert_eq!(
            regex_exec_all(&compiled("^$", MULTILINE), "a\r\n\r\nb"),
            [3, 3]
        );
    }

    #[test]
    fn flags_change_the_translation() {
        let re = compiled("^b.", MULTILINE | DOT_ALL);
        assert_eq!(regex_exec_all(&re, "a\nb\n"), [2, 4]);
        let re = compiled("(?i:a)b", 0);
        assert_eq!(regex_test(&re, "Ab"), 1);
        assert_eq!(regex_test(&re, "AB"), 0);
        let re = compiled("\\bé", IGNORE_CASE);
        assert_eq!(regex_test(&re, "É"), 0);
        assert_eq!(regex_test(&compiled("[]", 0), "a"), 0);
        assert_eq!(regex_test(&compiled("[^]", 0), "\n"), 1);
    }
}
