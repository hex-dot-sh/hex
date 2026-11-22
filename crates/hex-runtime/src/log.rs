//! `Log` (D48, D49, D58, T72): one line per entry, in the text format of
//! Go's `slog`, to standard error:
//!
//! ```text
//! time=2026-10-29T10:15:02.123Z level=INFO msg=request method=GET path=/todos
//! ```
//!
//! The stdlib (`lib/hex/Log.hex`) builds the line; this writes it in one
//! piece, so the lines of tasks on different threads never mix, and quotes
//! what needs it.
//!
//! **`Log.collect`** (stdlib §7, T162, D165) keeps the entries of the code
//! it runs, and of the tasks that code starts, instead of writing them:
//! the level, the message and the fields, without the time. Entries the
//! runtime writes itself are kept too. Other tasks keep writing theirs.

use std::sync::{Arc, Mutex};

use hex_ffi::{export, opaque, record, HexOpaque};

use crate::object::Header;
use crate::scope::Overrides;
use crate::string::{bytes, hex_string_new};

/// The `Log.collect` calls running.
static COLLECTING: Overrides = Overrides::new();

/// An entry that `Log.collect` kept.
#[record]
#[derive(Debug, PartialEq, Clone)]
pub struct Kept {
    pub level: String,
    pub msg: String,
    pub keys: Vec<String>,
    pub values: Vec<String>,
}

/// The entries of a `Log.collect`, in the order they were made.
#[derive(Default)]
pub struct Collector(Mutex<Vec<Kept>>);

impl Collector {
    fn keep(&self, entry: Kept) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push(entry);
    }
}

/// The entries as Hex holds them.
#[opaque]
pub struct LogCollector {
    collector: Arc<Collector>,
}

/// An empty collector for `Log.collect`.
#[export]
pub fn log_collector_new() -> LogCollector {
    LogCollector {
        collector: Arc::default(),
    }
}

/// The entries `collector` kept.
#[export]
pub fn log_collected(collector: &LogCollector) -> Vec<Kept> {
    collector
        .collector
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Whether the running code's entries are kept by a `Log.collect`.
#[no_mangle]
pub extern "C" fn hex_log_collecting() -> bool {
    COLLECTING.find::<Collector>().is_some()
}

/// Keeps an entry for the running code's `Log.collect`; gives 1, or 0
/// when there is none.
#[export]
pub fn log_keep(level: &str, msg: &str, keys: Vec<String>, values: Vec<String>) -> i64 {
    let Some(collector) = COLLECTING.find::<Collector>() else {
        return 0;
    };
    collector.keep(Kept {
        level: level.to_string(),
        msg: msg.to_string(),
        keys,
        values,
    });
    1
}

/// Runs `closure`, through `call`, with `collector` keeping the entries
/// of the code it runs and the tasks it starts.
///
/// # Safety
///
/// `collector` must be a live collector, and `closure` a live closure that
/// `call` runs with no arguments and that gives an object.
#[no_mangle]
pub unsafe extern "C" fn hex_log_collect_run(
    collector: *mut Header,
    closure: *mut Header,
    call: u64,
) -> *mut Header {
    // SAFETY: a live collector, held by the caller during the call.
    let collector = unsafe { LogCollector::borrow(collector.cast()) }
        .collector
        .clone();
    // SAFETY: as the caller promised.
    unsafe { COLLECTING.run(collector, closure, call) }
}

/// The wall clock now, as `Time.t` shows it.
#[no_mangle]
pub extern "C" fn hex_log_stamp() -> *mut Header {
    crate::clock::hex_time_text(crate::clock::hex_time_wall())
}

/// `text`, or `text` in quotes with JSON escapes when it is empty or holds
/// a space, `"`, `=` or a control character, as `slog` does (D58): an
/// entry stays one line that can be read back.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_log_quote(text: *const Header) -> *mut Header {
    // SAFETY: a string's bytes are UTF-8.
    let s = unsafe { std::str::from_utf8_unchecked(bytes(&text)) };
    let quoted = quote(s);
    // SAFETY: valid UTF-8 of that length.
    unsafe { hex_string_new(quoted.as_ptr(), quoted.len() as u64) }
}

/// Writes `line` and a line break to standard error, in one piece.
///
/// # Safety
///
/// `line` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_log_write(line: *const Header) {
    let mut out = unsafe { bytes(&line) }.to_vec();
    out.push(b'\n');
    crate::io::write_stderr(&out);
}

/// Writes an entry from the runtime, as `Log` would (T74).
pub fn entry(level: &str, msg: &str, fields: &[(&str, String)]) {
    if let Some(collector) = COLLECTING.find::<Collector>() {
        collector.keep(Kept {
            level: level.to_string(),
            msg: msg.to_string(),
            keys: fields.iter().map(|(key, _)| key.to_string()).collect(),
            values: fields.iter().map(|(_, value)| value.clone()).collect(),
        });
        return;
    }
    let mut line = format!(
        "time={} level={level} msg={}",
        crate::clock::rfc3339(crate::clock::hex_time_wall()),
        quote(msg)
    );
    for (key, value) in fields {
        line.push_str(&format!(" {}={}", quote(key), quote(value)));
    }
    line.push('\n');
    crate::io::write_stderr(line.as_bytes());
}

pub fn quote(s: &str) -> String {
    let needs = s.is_empty()
        || s.chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '=' || c.is_control());
    if !needs {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::quote;

    #[test]
    fn values_are_quoted_only_when_needed() {
        assert_eq!(quote("GET"), "GET");
        assert_eq!(quote("/todos/1"), "/todos/1");
        assert_eq!(quote("1.24ms"), "1.24ms");
        assert_eq!(quote("héllo"), "héllo");
        assert_eq!(quote(""), r#""""#);
        assert_eq!(quote("request done"), r#""request done""#);
        assert_eq!(quote("a=b"), r#""a=b""#);
        assert_eq!(quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote("two\nlines"), r#""two\nlines""#);
        assert_eq!(quote("tab\there"), r#""tab\there""#);
        assert_eq!(quote("back\\slash x"), r#""back\\slash x""#);
        assert_eq!(quote("\u{1}"), r#""\u0001""#);
        // Backslashes alone need no quotes, as in `slog`.
        assert_eq!(quote(r"C:\dir"), r"C:\dir");
    }
}
