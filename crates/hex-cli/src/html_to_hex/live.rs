//! hx-live expressions as `Htmx.Live` (T244, D193) for `hex html-to-hex`.
//!
//! The converter reads only the forms `Htmx.Live` writes, in a small
//! parser of its own, so that what it prints renders the same attribute
//! again: the bindings `:text`, `:hidden` and `:.class` (and `hx-live:` for
//! `:`), and the actions `toggle` and `take` in `hx-on:<event>`. A state is
//! `class.contains("n")`, `aria.n` or `data.n` (or with `["n"]`), of the
//! element or of `q("...")`; a condition is a state, `!` and
//! parentheses, `(data.n ?? false) !== false` for a data attribute that is
//! there, and `state === json` for a scalar. Anything else, a `data.n`
//! that is read as it is, `:class`, a multiple statement, stays as the
//! converter found it: `Attr.custom`.

use hex_types::css;

use super::string;

/// The constructors of `Htmx.Live.state` that the converter writes by
/// their kind; `At` is written as `Htmx.Live.at`.
pub const STATES: &[(&str, &str)] = &[("class", "Class"), ("aria", "Aria"), ("data", "Data")];

/// The constructors of `Htmx.Live.cond`.
#[cfg(test)]
pub const CONDS: &[&str] = &["Is", "Not", "Equals"];

/// The events of `Htmx.trigger` that `hx-on:<event>` takes, and their
/// constructor; any other event is `Event`.
const EVENTS: &[(&str, &str)] = &[
    ("click", "Click"),
    ("submit", "Submit"),
    ("change", "Change"),
    ("input", "Input"),
    ("load", "Load"),
    ("revealed", "Revealed"),
    ("intersect", "Intersect"),
];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Class,
    Aria,
    Data,
}

impl Kind {
    /// The constructor of `Htmx.Live.state` for it, from `STATES`.
    fn constructor(self) -> &'static str {
        let key = match self {
            Kind::Class => "class",
            Kind::Aria => "aria",
            Kind::Data => "data",
        };
        STATES
            .iter()
            .find(|(k, _)| *k == key)
            .map_or("Class", |(_, c)| c)
    }
}

/// A state, of this element or of another one, as the Hex that writes it.
struct State {
    target: Option<String>,
    kind: Kind,
    name: String,
}

impl State {
    fn hex(&self) -> String {
        let constructor = self.kind.constructor();
        let own = format!("Htmx.Live.{constructor}({})", string(&self.name));
        match &self.target {
            Some(target) => format!("Htmx.Live.at({target}, {own})"),
            None => own,
        }
    }
}

enum Cond {
    Is(State),
    Not(Box<Cond>),
    Equals(State, String),
}

impl Cond {
    fn hex(&self) -> String {
        match self {
            Cond::Is(s) => format!("Htmx.Live.Is({})", s.hex()),
            Cond::Not(c) => format!("Htmx.Live.Not({})", c.hex()),
            Cond::Equals(s, json) => format!("Htmx.Live.Equals({}, {json})", s.hex()),
        }
    }
}

/// Lowercase letters, digits, `-` and `_`: the names of an ARIA state, a
/// data attribute, a bound class and an event.
fn lower_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A class `Htmx.Live` takes: not empty, no whitespace, not starting with
/// a dot.
fn class_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(char::is_whitespace)
}

/// The JavaScript string at the start of `text`, decoded, and what
/// follows it; only the escapes `Json.print` and a person write.
fn js_string(text: &str) -> Option<(String, &str)> {
    let mut chars = text.char_indices();
    let (_, quote) = chars.next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let mut out = String::new();
    while let Some((at, c)) = chars.next() {
        match c {
            c if c == quote => return Some((out, &text[at + c.len_utf8()..])),
            '\n' | '\r' => return None,
            '\\' => match chars.next()?.1 {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                _ => return None,
            },
            c => out.push(c),
        }
    }
    None
}

/// The byte index of the first `pattern` in `text` that is outside a
/// string and outside brackets.
fn find_top(text: &str, pattern: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ if depth == 0 && text[at..].starts_with(pattern) => return Some(at),
            _ => {}
        }
    }
    None
}

/// Whether `text` starts with `(` that closes at its end.
fn parenthesized(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in inner.chars() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    (depth == 0).then_some(inner)
}

/// A selector of `q(...)` as an `Htmx.target`. `q` reads `closest`,
/// `next` and `previous`, `... in this` (a `Find`, T245) and a CSS
/// selector; the other words of hx-live (`first`, `last`, `... in` another
/// element) and of htmx have no constructor.
fn q_target(selector: &str) -> Option<String> {
    let selector = selector.trim();
    // `q` cuts at the last " in ", as its pattern is greedy.
    if let Some((inner, root)) = selector.rsplit_once(" in ") {
        return (root.trim() == "this")
            .then(|| css::selector(inner))
            .flatten()
            .map(|s| format!("Htmx.Find({s})"));
    }
    for (word, constructor) in [
        ("closest", "Closest"),
        ("next", "Next"),
        ("previous", "Previous"),
    ] {
        if let Some(rest) = selector.strip_prefix(word) {
            if rest.starts_with(char::is_whitespace) {
                return Some(format!("Htmx.{constructor}({})", css::selector(rest)?));
            }
        }
    }
    if let Some(id) = selector.strip_prefix('#') {
        if css::valid_id(id) {
            return Some(format!("Htmx.Id({})", string(id)));
        }
    }
    let first = selector.split(' ').next().unwrap_or("");
    if matches!(first, "first" | "last") {
        return None;
    }
    css::selector(selector).map(|s| format!("Htmx.Matches({s})"))
}

/// `q("...").` at the start of `text`, as a target, and the rest.
fn q_prefix(text: &str) -> Option<(Option<String>, &str)> {
    let Some(rest) = text.strip_prefix("q(") else {
        return Some((None, text));
    };
    let (selector, rest) = js_string(rest.trim_start())?;
    let rest = rest.trim_start().strip_prefix(')')?.trim_start();
    let rest = rest.strip_prefix('.')?;
    Some((Some(q_target(&selector)?), rest))
}

/// A name of `aria`, `data` or `class` as it follows the dot or sits in
/// brackets.
fn member(rest: &str) -> Option<String> {
    if let Some(name) = rest.strip_prefix('.') {
        let ident = !name.is_empty()
            && name.starts_with(|c: char| c.is_ascii_lowercase())
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        return ident.then(|| name.to_string());
    }
    let inner = rest.strip_prefix('[')?.strip_suffix(']')?;
    let (name, after) = js_string(inner.trim())?;
    after.trim().is_empty().then_some(name)
}

/// A state as `Htmx.Live` writes it: `class.contains("n")`, `aria.n`,
/// `data.n`, each with `q("...").` in front for another element.
fn state(text: &str) -> Option<State> {
    let (target, rest) = q_prefix(text.trim())?;
    if let Some(args) = rest.strip_prefix("class.contains(") {
        let (name, after) = js_string(args.trim_start())?;
        if after.trim() != ")" || !class_name(&name) {
            return None;
        }
        return Some(State {
            target,
            kind: Kind::Class,
            name,
        });
    }
    let (kind, rest) = if let Some(rest) = rest.strip_prefix("aria") {
        (Kind::Aria, rest)
    } else {
        (Kind::Data, rest.strip_prefix("data")?)
    };
    let name = member(rest)?;
    lower_name(&name).then_some(State { target, kind, name })
}

/// A JSON scalar as a call of `Json`.
fn json(text: &str) -> Option<String> {
    let text = text.trim();
    match text {
        "null" => return Some("Json.null".to_string()),
        "true" | "false" => return Some(format!("Json.bool({text})")),
        _ => {}
    }
    if let Some((s, rest)) = js_string(text) {
        return rest
            .is_empty()
            .then(|| format!("Json.string({})", string(&s)));
    }
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = match digits.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (digits, None),
    };
    let number = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    if !number(whole) || (whole.len() > 1 && whole.starts_with('0')) {
        return None;
    }
    match fraction {
        None => text.parse::<i64>().ok().map(|n| format!("Json.int({n})")),
        Some(f) => number(f).then(|| format!("Json.float({text})")),
    }
}

/// `(state ?? false)` for a data attribute: it is there and not `false`.
fn presence(text: &str) -> Option<State> {
    let inner = parenthesized(text.trim())?;
    let at = find_top(inner, "??")?;
    if inner[at + 2..].trim() != "false" {
        return None;
    }
    state(&inner[..at]).filter(|s| s.kind == Kind::Data)
}

/// A condition as `Htmx.Live` writes it.
fn cond(text: &str) -> Option<Cond> {
    let text = text.trim();
    if let Some(at) = find_top(text, "!==") {
        if text[at + 3..].trim() != "false" {
            return None;
        }
        return Some(Cond::Is(presence(&text[..at])?));
    }
    if let Some(at) = find_top(text, "===") {
        let (left, right) = (&text[..at], &text[at + 3..]);
        if let Some(s) = presence(left) {
            return (right.trim() == "false").then(|| Cond::Not(Box::new(Cond::Is(s))));
        }
        return Some(Cond::Equals(state(left)?, json(right)?));
    }
    if let Some(operand) = text.strip_prefix('!') {
        let operand = operand.trim();
        return Some(Cond::Not(Box::new(match parenthesized(operand) {
            Some(inner) => cond(inner)?,
            None => cond(operand).filter(|c| matches!(c, Cond::Is(_) | Cond::Not(_)))?,
        })));
    }
    if let Some(inner) = parenthesized(text) {
        return cond(inner);
    }
    // A bare state: a class or an ARIA state is a question, and a data
    // attribute read as it is (`""` for one that is there) is not.
    state(text).filter(|s| s.kind != Kind::Data).map(Cond::Is)
}

/// The Hex for the binding `:<name>="<expression>"`, when `Htmx.Live` has
/// one that writes it.
pub fn binding(name: &str, expression: &str) -> Option<String> {
    match name {
        "text" => Some(format!("Htmx.Live.text({})", state(expression)?.hex())),
        "hidden" => Some(format!("Htmx.Live.hidden({})", cond(expression)?.hex())),
        _ => {
            let class = name.strip_prefix('.')?;
            lower_name(class).then(|| {
                cond(expression).map(|c| format!("Htmx.Live.class({}, {})", string(class), c.hex()))
            })?
        }
    }
}

/// The `hx-on:<event>` of `Htmx.trigger` as Hex.
fn event(name: &str) -> Option<String> {
    if let Some((_, constructor)) = EVENTS.iter().find(|(e, _)| *e == name) {
        return Some(format!("Htmx.{constructor}"));
    }
    let ok = !name.is_empty()
        && name.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '-' | '_' | '.')
        });
    ok.then(|| format!("Htmx.Event({})", string(name)))
}

/// The arguments of a call: strings, and arrays of strings.
fn arguments(text: &str) -> Option<Vec<Vec<String>>> {
    let mut rest = text.trim();
    let mut out = Vec::new();
    while !rest.is_empty() {
        if let Some(list) = rest.strip_prefix('[') {
            let mut items = Vec::new();
            let mut list = list.trim_start();
            loop {
                if let Some(after) = list.strip_prefix(']') {
                    rest = after.trim_start();
                    break;
                }
                let (item, after) = js_string(list)?;
                items.push(item);
                list = after.trim_start();
                list = list.strip_prefix(',').map_or(list, str::trim_start);
            }
            out.push(items);
        } else {
            let (item, after) = js_string(rest)?;
            out.push(vec![item]);
            rest = after.trim_start();
        }
        match rest.strip_prefix(',') {
            Some(after) => rest = after.trim_start(),
            None if rest.is_empty() => {}
            None => return None,
        }
    }
    Some(out)
}

/// The Hex for `hx-on:<event>="toggle(...)"` or `take(...)`, when
/// `Htmx.Live.toggle` or `take` writes it.
pub fn action(event_name: &str, expression: &str) -> Option<String> {
    let on = event(event_name)?;
    let expression = expression.trim();
    let expression = expression.strip_suffix(';').unwrap_or(expression).trim();
    let (target, call) = q_prefix(expression)?;
    let (function, args) = if let Some(args) = call.strip_prefix("toggle(") {
        ("toggle", args)
    } else {
        ("take", call.strip_prefix("take(")?)
    };
    let args = arguments(args.trim_end().strip_suffix(')')?)?;
    let (name, rest) = args.split_first()?;
    let [name] = name.as_slice() else {
        return None;
    };
    let (kind, own) = if let Some(class) = name.strip_prefix('.') {
        (Kind::Class, class)
    } else if let Some(aria) = name.strip_prefix("aria-") {
        (Kind::Aria, aria)
    } else {
        (Kind::Data, name.strip_prefix("data-")?)
    };
    let valid = match kind {
        Kind::Class => class_name(own),
        _ => lower_name(own),
    };
    if !valid {
        return None;
    }
    let state = State {
        target,
        kind,
        name: own.to_string(),
    }
    .hex();
    let extra = if function == "toggle" {
        // A list of values: as separate strings, one array, or one string
        // with `|` between them, which hx-live splits and trims.
        let values: Vec<String> = match rest {
            [] => Vec::new(),
            [one] if one.len() == 1 && one[0].contains('|') => {
                one[0].split('|').map(|v| v.trim().to_string()).collect()
            }
            [one] if one.len() > 1 => one.clone(),
            many if many.iter().all(|a| a.len() == 1) => {
                many.iter().map(|a| a[0].clone()).collect()
            }
            _ => return None,
        };
        match values.len() {
            0 => String::new(),
            1 => return None,
            _ => {
                let items: Vec<String> = values.iter().map(|v| string(v)).collect();
                format!(", ~values=[{}]", items.join(", "))
            }
        }
    } else {
        match rest {
            [] => String::new(),
            [one] if one.len() == 1 => format!(", ~among={}", css::selector(&one[0])?),
            _ => return None,
        }
    };
    Some(format!("Htmx.Live.{function}(~on={on}, {state}{extra})"))
}
