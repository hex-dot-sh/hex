//! `Toml` for `hex/toml` (stdlib §6, T158, D107, D159): TOML 1.1, read and
//! written by the `toml` crate.
//!
//! A value crosses the boundary flat, in the order of the text: a scalar
//! is one `Item`; `Array(n)` is followed by its `n` values, and `Table(n)`
//! by `n` pairs of a `Key` and a value. `lib/hex/Toml.hex` builds the
//! `Toml.t` from them, and writes them for `stringify`. Keys keep the order
//! of the document. A date or time keeps the text it was written with,
//! which is also what `Datetime` accepts, except that seconds TOML 1.1
//! lets go are written out (`07:32` is `07:32:00`).
//!
//! The functions are written with `hex-ffi`: `toml_parse` is the symbol
//! `hex_export_hex_runtime_tomlParse`. A program that does not name `Toml`
//! calls none of them, and the linker leaves the crate out.

use hex_ffi::{export, record, variant};
use toml::value::Datetime;
use toml::{Table, Value};

use crate::blocking::with_room;

/// One step of a TOML value, as described in the module comment.
#[variant]
pub enum Item {
    Str(String),
    Int(i64),
    Float(f64),
    /// `true` is 1 and `false` is 0: a bool does not cross the boundary.
    Bool(i64),
    /// A date and time with an offset, such as `1979-05-27T07:32:00Z`.
    Offset(String),
    /// A date and time without one, such as `1979-05-27T07:32:00`.
    Local(String),
    /// A date, such as `1979-05-27`.
    Day(String),
    /// A time, such as `07:32:00`.
    Clock(String),
    /// A key of the table whose pairs follow.
    Key(String),
    /// An array of this many values, which follow.
    Array(i64),
    /// A table of this many pairs, which follow.
    Table(i64),
}

/// Why a text is not TOML (`Toml.parseError`): where, counted from 1 in
/// characters, and what is wrong.
#[record]
pub struct Problem {
    pub line: i64,
    pub column: i64,
    pub message: String,
}

/// Reads `text` as a TOML document: the items of its root table.
#[export]
pub fn toml_parse(text: &str) -> Result<Vec<Item>, Problem> {
    // The crate recurses, as far as it lets values nest.
    with_room(|| match text.parse::<Table>() {
        Ok(table) => {
            let mut out = Vec::new();
            push_table(&table, &mut out);
            Ok(out)
        }
        Err(e) => {
            let at = e.span().map_or(0, |s| s.start).min(text.len());
            Err(problem(text, at, e.message()))
        }
    })
}

/// The root table of `items`, written as a TOML document. A key given
/// twice in one table is an error naming it. The crate recurses, with some
/// 1 KB of stack for each level; `flatten` in `lib/hex/Toml.hex` limits them.
#[export]
pub fn toml_stringify(items: Vec<Item>) -> Result<String, String> {
    with_room(|| {
        let mut at = 0;
        match pull(&items, &mut at)? {
            Value::Table(table) if at == items.len() => Ok(table.to_string()),
            Value::Table(_) => Err("more values than the table holds".to_string()),
            _ => Err("the root is not a table".to_string()),
        }
    })
}

/// `text` as the date or time it names, in one item; an error says why
/// it is none.
#[export]
pub fn toml_datetime(text: &str) -> Result<Item, String> {
    match text.parse::<Datetime>() {
        Ok(value) => Ok(datetime_item(&value)),
        Err(e) => Err(e.to_string()),
    }
}

/// Line and column of byte `at` of `text`.
fn problem(text: &str, at: usize, message: &str) -> Problem {
    let before = &text[..text.floor_char_boundary(at)];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |last| last.chars().count())
        + 1;
    Problem {
        line: line as i64,
        column: column as i64,
        message: message.to_string(),
    }
}

fn datetime_item(value: &Datetime) -> Item {
    // TOML 1.1 lets the seconds go: `07:32` is written out as `07:32:00`.
    let mut whole = *value;
    if let Some(time) = whole.time.as_mut() {
        time.second.get_or_insert(0);
    }
    let text = whole.to_string();
    match (
        value.date.is_some(),
        value.time.is_some(),
        value.offset.is_some(),
    ) {
        (_, true, true) => Item::Offset(text),
        (true, true, false) => Item::Local(text),
        (true, false, _) => Item::Day(text),
        _ => Item::Clock(text),
    }
}

fn push_table(table: &Table, out: &mut Vec<Item>) {
    out.push(Item::Table(table.len() as i64));
    for (key, value) in table {
        out.push(Item::Key(key.clone()));
        push_value(value, out);
    }
}

fn push_value(value: &Value, out: &mut Vec<Item>) {
    match value {
        Value::String(s) => out.push(Item::Str(s.clone())),
        Value::Integer(n) => out.push(Item::Int(*n)),
        Value::Float(f) => out.push(Item::Float(*f)),
        Value::Boolean(b) => out.push(Item::Bool(*b as i64)),
        Value::Datetime(d) => out.push(datetime_item(d)),
        Value::Array(values) => {
            out.push(Item::Array(values.len() as i64));
            for v in values {
                push_value(v, out);
            }
        }
        Value::Table(table) => push_table(table, out),
    }
}

/// The value that starts at `items[*at]`; `*at` moves past it.
fn pull(items: &[Item], at: &mut usize) -> Result<Value, String> {
    let item = items
        .get(*at)
        .ok_or_else(|| "a value is missing".to_string())?;
    *at += 1;
    Ok(match item {
        Item::Str(s) => Value::String(s.clone()),
        Item::Int(n) => Value::Integer(*n),
        Item::Float(f) => Value::Float(*f),
        Item::Bool(b) => Value::Boolean(*b != 0),
        Item::Offset(t) | Item::Local(t) | Item::Day(t) | Item::Clock(t) => {
            Value::Datetime(t.parse::<Datetime>().map_err(|e| e.to_string())?)
        }
        Item::Key(_) => return Err("a key where a value belongs".to_string()),
        Item::Array(n) => {
            let mut values = Vec::new();
            for _ in 0..*n {
                values.push(pull(items, at)?);
            }
            Value::Array(values)
        }
        Item::Table(n) => {
            let mut table = Table::new();
            for _ in 0..*n {
                let Some(Item::Key(key)) = items.get(*at) else {
                    return Err("a value where a key belongs".to_string());
                };
                *at += 1;
                let value = pull(items, at)?;
                if table.insert(key.clone(), value).is_some() {
                    return Err(key.clone());
                }
            }
            Value::Table(table)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(text: &str) -> Vec<Item> {
        toml_parse(text).ok().expect("valid toml")
    }

    #[test]
    fn an_error_points_at_its_line_and_column() {
        let e = toml_parse("a = 1\nb = \n").err().expect("invalid");
        assert_eq!(e.line, 2);
        assert!(e.column >= 1);
        let e = toml_parse("a = 1\nb = ?").err().expect("invalid");
        assert_eq!((e.line, e.column), (2, 5));
        // Columns count characters, not bytes.
        let e = toml_parse("\"é\" = ?").err().expect("invalid");
        assert_eq!((e.line, e.column), (1, 7));
    }

    #[test]
    fn keys_keep_the_order_of_the_document() {
        let all = items("z = 1\na = 2\n[m]\nq = 3\n");
        let keys: Vec<&str> = all
            .iter()
            .filter_map(|i| match i {
                Item::Key(k) => Some(k.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(keys, ["z", "a", "m", "q"]);
    }

    #[test]
    fn a_table_writes_back_to_what_it_was() {
        let text = "title = \"x\"\nn = 3\nlist = [1, 2]\n\n[owner]\nborn = 1979-05-27\n";
        let written = toml_stringify(items(text)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(items(&written).len(), items(text).len());
        assert_eq!(toml_stringify(items(&written)).ok(), Some(written));
    }

    #[test]
    fn stringify_refuses_what_is_not_a_table() {
        assert!(toml_stringify(vec![Item::Int(1)]).is_err());
        let twice = vec![
            Item::Table(2),
            Item::Key("a".into()),
            Item::Int(1),
            Item::Key("a".into()),
            Item::Int(2),
        ];
        assert_eq!(toml_stringify(twice).err().as_deref(), Some("a"));
    }

    #[test]
    fn a_datetime_is_sorted_into_its_kind() {
        assert!(matches!(
            toml_datetime("1979-05-27T07:32:00Z"),
            Ok(Item::Offset(_))
        ));
        assert!(matches!(
            toml_datetime("1979-05-27 07:32:00"),
            Ok(Item::Local(_))
        ));
        assert!(matches!(toml_datetime("1979-05-27"), Ok(Item::Day(_))));
        assert!(matches!(toml_datetime("07:32:00"), Ok(Item::Clock(_))));
        assert!(toml_datetime("1979-13-27").is_err());
        assert!(matches!(toml_datetime("07:32"), Ok(Item::Clock(t)) if t == "07:32:00"));
    }
}
