//! `hex html-to-hex` (stdlib §5, overview, T130, D101): an HTML snippet,
//! from a file or standard input, as Hex code that builds it with `Html`,
//! `Attr`, `Htmx` and `Alpine`, formatted as `hex fmt` writes it.
//!
//! The parser is small and forgiving, as a pasted snippet often is not a
//! whole document: an element left open is closed at the end of its
//! parent, an end tag nothing opened is dropped, and each of these is
//! reported on standard error with its line. Comments and the doctype are
//! left out; text keeps its characters, with HTML's entities decoded, and
//! text that is only whitespace between elements is dropped.
//!
//! - **Attributes:** each one `Attr` has becomes its function: `class`,
//!   `type_` for `type`, `disabled(true)` for a boolean one, `tabindex(2)`
//!   for a number. One named like an element is written `Attr.title`, and
//!   any other is `Attr.custom`, or `Attr.flag` without a value.
//! - **htmx:** `hx-get`, `hx-post`, `hx-patch` and `hx-delete` become
//!   `Htmx.request` with a route; `hx-target`, `hx-swap`, `hx-trigger` and
//!   the others their typed form when their value has one.
//! - **Alpine (D101):** `x-data` with plain values becomes `Alpine.state`
//!   variables declared before the page; `x-show`, `x-model`, `x-text`,
//!   a toggle or a set on an event, `:class` with one class, and `x-cloak`
//!   their `Alpine` function; anything else `Alpine.unchecked`.

use std::fmt::Write as _;
use std::io::Read as _;
use std::process::ExitCode;

use hex_syntax::format::format;
use hex_syntax::SourceFile;

use crate::cli::{self, FAILED};

pub const HELP: &str = "\
hex html-to-hex - turn HTML into Hex code

Usage: hex html-to-hex [file.html]

Reads HTML from the file, or from standard input, and prints Hex code that
builds it with `Html`, `Attr`, `Htmx` and `Alpine`, to use after `open
Html`. Elements left open are closed and stray end tags dropped, each
with a warning on standard error.
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    if args.len() > 1 || args.iter().any(|a| a.starts_with('-')) {
        return cli::usage_error(
            "html-to-hex",
            "give one HTML file, or none to read standard input",
            "hex html-to-hex [file.html]",
        );
    }
    let html = match args.first() {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("hex: cannot read `{path}`: {e}");
                return ExitCode::from(FAILED);
            }
        },
        None => {
            let mut text = String::new();
            if let Err(e) = std::io::stdin().read_to_string(&mut text) {
                eprintln!("hex: cannot read standard input: {e}");
                return ExitCode::from(FAILED);
            }
            text
        }
    };
    let converted = convert(&html);
    for warning in &converted.warnings {
        eprintln!("warning: {warning}");
    }
    print!("{}", converted.code);
    ExitCode::SUCCESS
}

/// Hex code for an HTML snippet, and what was fixed on the way.
pub struct Converted {
    pub code: String,
    pub warnings: Vec<String>,
}

/// `html` as Hex code: `let view = ...`, after the `Alpine` variables its
/// `x-data` declares.
pub fn convert(html: &str) -> Converted {
    let (nodes, warnings) = parse(html);
    let mut writer = Writer::default();
    let view = writer.nodes_value(&nodes);
    let mut code = String::new();
    for (name, value) in &writer.states {
        let _ = writeln!(
            code,
            "let {} = Alpine.state({}, {value})",
            ident(name),
            string(name)
        );
    }
    let _ = writeln!(code, "let view = {view}");
    let formatted = format(&SourceFile::new("view.hex", code.clone())).unwrap_or(code);
    Converted {
        code: formatted,
        warnings,
    }
}

// Parsing.

/// Attributes as written: names lowercased, values decoded.
type Attributes = Vec<(String, Option<String>)>;

/// An element still open while parsing: name, attributes, children, and
/// the line of its start tag.
type Open = (String, Attributes, Vec<Node>, usize);

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Element {
        name: String,
        attributes: Vec<(String, Option<String>)>,
        children: Vec<Node>,
    },
    Text(String),
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

/// The nodes of `html`, and the warnings for what was fixed.
fn parse(html: &str) -> (Vec<Node>, Vec<String>) {
    let bytes = html.as_bytes();
    let line_of = |at: usize| html[..at].matches('\n').count() + 1;
    // The open elements: name, attributes, children, and the line of the
    // start tag.
    let mut stack: Vec<Open> = vec![(String::new(), Vec::new(), Vec::new(), 0)];
    let mut warnings = Vec::new();
    let mut text = String::new();
    let mut at = 0;
    let flush = |text: &mut String, stack: &mut Vec<Open>| {
        if !text.is_empty() {
            let decoded = decode(text);
            stack
                .last_mut()
                .expect("the root")
                .2
                .push(Node::Text(decoded));
            text.clear();
        }
    };
    while at < bytes.len() {
        if bytes[at] != b'<' {
            let next = html[at..].find('<').map_or(bytes.len(), |n| at + n);
            text.push_str(&html[at..next]);
            at = next;
            continue;
        }
        let rest = &html[at..];
        if rest.starts_with("<!--") {
            flush(&mut text, &mut stack);
            at = rest.find("-->").map_or(bytes.len(), |n| at + n + 3);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            flush(&mut text, &mut stack);
            at = rest.find('>').map_or(bytes.len(), |n| at + n + 1);
            continue;
        }
        if let Some(end) = rest.strip_prefix("</") {
            let close = end.find('>').unwrap_or(end.len());
            let name = end[..close].trim().to_ascii_lowercase();
            if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                text.push('<');
                at += 1;
                continue;
            }
            flush(&mut text, &mut stack);
            match stack.iter().rposition(|(n, ..)| *n == name) {
                Some(open) if open > 0 => {
                    while stack.len() > open {
                        let (n, attributes, children, line) = stack.pop().expect("open");
                        if stack.len() > open {
                            warnings.push(format!(
                                "<{n}> on line {line} was not closed; it ends before </{name}>"
                            ));
                        }
                        stack.last_mut().expect("the root").2.push(Node::Element {
                            name: n,
                            attributes,
                            children,
                        });
                    }
                }
                _ => warnings.push(format!(
                    "</{name}> on line {} closes nothing; it is left out",
                    line_of(at)
                )),
            }
            at = (at + 2 + close + 1).min(bytes.len());
            continue;
        }
        // A start tag.
        let Some((name, attributes, self_closing, used)) = start_tag(rest) else {
            text.push('<');
            at += 1;
            continue;
        };
        flush(&mut text, &mut stack);
        let line = line_of(at);
        at += used;
        if VOID.contains(&name.as_str()) || self_closing {
            stack.last_mut().expect("the root").2.push(Node::Element {
                name,
                attributes,
                children: Vec::new(),
            });
            continue;
        }
        if name == "script" || name == "style" {
            // Text up to its own end tag, as it is.
            let end = format!("</{name}");
            let close = html[at..]
                .to_ascii_lowercase()
                .find(&end)
                .map_or(bytes.len(), |n| at + n);
            let inner = &html[at..close];
            let children = if inner.is_empty() {
                Vec::new()
            } else {
                vec![Node::Text(inner.to_string())]
            };
            stack.last_mut().expect("the root").2.push(Node::Element {
                name,
                attributes,
                children,
            });
            at = html[close..]
                .find('>')
                .map_or(bytes.len(), |n| close + n + 1);
            continue;
        }
        stack.push((name, attributes, Vec::new(), line));
    }
    flush(&mut text, &mut stack);
    while stack.len() > 1 {
        let (name, attributes, children, line) = stack.pop().expect("open");
        warnings.push(format!("<{name}> on line {line} was not closed"));
        stack.last_mut().expect("the root").2.push(Node::Element {
            name,
            attributes,
            children,
        });
    }
    let (_, _, nodes, _) = stack.pop().expect("the root");
    (drop_blank(nodes), warnings)
}

/// The start tag at the start of `text`: its name, attributes, whether it
/// ends with `/>`, and how long it is; `None` when it is not one.
fn start_tag(text: &str) -> Option<(String, Attributes, bool, usize)> {
    let bytes = text.as_bytes();
    let mut at = 1;
    let name_start = at;
    while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'-') {
        at += 1;
    }
    if at == name_start || !bytes[name_start].is_ascii_alphabetic() {
        return None;
    }
    let name = text[name_start..at].to_ascii_lowercase();
    let mut attributes = Vec::new();
    loop {
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= bytes.len() {
            return Some((name, attributes, false, at));
        }
        if bytes[at] == b'>' {
            return Some((name, attributes, false, at + 1));
        }
        if text[at..].starts_with("/>") {
            return Some((name, attributes, true, at + 2));
        }
        if bytes[at] == b'/' {
            at += 1;
            continue;
        }
        let start = at;
        while at < bytes.len()
            && !bytes[at].is_ascii_whitespace()
            && !matches!(bytes[at], b'=' | b'>' | b'"' | b'\'')
            && !text[at..].starts_with("/>")
        {
            at += 1;
        }
        if at == start {
            // A stray quote: skip it.
            at += 1;
            continue;
        }
        let attribute = text[start..at].to_ascii_lowercase();
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at < bytes.len() && bytes[at] == b'=' {
            at += 1;
            while at < bytes.len() && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            let value = if at < bytes.len() && matches!(bytes[at], b'"' | b'\'') {
                let quote = bytes[at] as char;
                let close = text[at + 1..]
                    .find(quote)
                    .map_or(bytes.len(), |n| at + 1 + n);
                let value = &text[at + 1..close.min(text.len())];
                at = (close + 1).min(bytes.len());
                value
            } else {
                let start = at;
                while at < bytes.len() && !bytes[at].is_ascii_whitespace() && bytes[at] != b'>' {
                    at += 1;
                }
                &text[start..at]
            };
            attributes.push((attribute, Some(decode(value))));
        } else {
            attributes.push((attribute, None));
        }
    }
}

/// Text that is only whitespace between elements is left out, at every
/// level but inside `pre`, `textarea`, `script` and `style`.
fn drop_blank(nodes: Vec<Node>) -> Vec<Node> {
    nodes
        .into_iter()
        .filter(|n| !matches!(n, Node::Text(t) if t.trim().is_empty()))
        .map(|n| match n {
            Node::Element {
                name,
                attributes,
                children,
            } => {
                let children = if matches!(name.as_str(), "pre" | "textarea" | "script" | "style") {
                    children
                } else {
                    drop_blank(children)
                };
                Node::Element {
                    name,
                    attributes,
                    children,
                }
            }
            text => text,
        })
        .collect()
}

/// `text` with HTML's common entities and numeric references decoded.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest[1..].find(';').map(|n| n + 1).filter(|n| *n <= 32);
        let decoded = end.and_then(|end| {
            let entity = &rest[1..end];
            let c = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                "copy" => Some('©'),
                "mdash" => Some('—'),
                "ndash" => Some('–'),
                "hellip" => Some('…'),
                _ => {
                    let number = entity.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)
                }
            }?;
            Some((c, end + 1))
        });
        match decoded {
            Some((c, used)) => {
                out.push(c);
                rest = &rest[used..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// Writing Hex.

/// Hex's string literal of `text`.
fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\u{d}"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

const KEYWORDS: &[&str] = &[
    "and", "as", "break", "continue", "downto", "else", "false", "for", "if", "impl", "in",
    "include", "let", "module", "mut", "opaque", "open", "pub", "rec", "return", "self", "switch",
    "to", "trait", "true", "type", "where", "while",
];

/// A Hex name for the JavaScript name `name`: as it is, or with `_` after
/// a keyword.
fn ident(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.starts_with(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit()) {
        out.insert(0, 'v');
    }
    if KEYWORDS.contains(&out.as_str()) {
        out.push('_');
    }
    out
}

/// Whether `text` is a plain JavaScript name.
fn js_name(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty()
        && text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

/// The Hex value of a plain JavaScript literal: `true`, `3`, `1.5`, `'a'`.
fn literal(text: &str) -> Option<String> {
    let text = text.trim();
    if text == "true" || text == "false" {
        return Some(text.to_string());
    }
    if let Some(inner) = text
        .strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .or_else(|| text.strip_prefix('"').and_then(|t| t.strip_suffix('"')))
    {
        if !inner.contains(['\'', '"', '\\']) {
            return Some(string(inner));
        }
        return None;
    }
    if text.parse::<i64>().is_ok() {
        return Some(text.to_string());
    }
    if text.parse::<f64>().is_ok() && text.contains('.') {
        return Some(text.to_string());
    }
    None
}

/// The elements `Html` has a function for: name, and whether it takes no
/// children.
const ELEMENTS: &[&str] = &[
    "html",
    "head",
    "body",
    "title",
    "script",
    "style",
    "noscript",
    "template",
    "main",
    "header",
    "footer",
    "nav",
    "section",
    "article",
    "aside",
    "address",
    "search",
    "hgroup",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "div",
    "p",
    "pre",
    "blockquote",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "figure",
    "figcaption",
    "details",
    "summary",
    "dialog",
    "a",
    "span",
    "em",
    "strong",
    "small",
    "b",
    "i",
    "u",
    "s",
    "mark",
    "sub",
    "sup",
    "code",
    "kbd",
    "samp",
    "abbr",
    "q",
    "cite",
    "time",
    "del",
    "ins",
    "picture",
    "video",
    "audio",
    "iframe",
    "canvas",
    "table",
    "caption",
    "colgroup",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "th",
    "td",
    "form",
    "label",
    "button",
    "select",
    "option",
    "optgroup",
    "textarea",
    "fieldset",
    "legend",
    "datalist",
    "output",
    "progress",
    "meter",
];

/// The attributes of `Attr.Standard` with a string value.
const STRING_ATTRS: &[&str] = &[
    "id",
    "class",
    "lang",
    "dir",
    "role",
    "slot",
    "href",
    "src",
    "alt",
    "rel",
    "target",
    "download",
    "hreflang",
    "loading",
    "poster",
    "srcset",
    "sizes",
    "crossorigin",
    "integrity",
    "charset",
    "content",
    "name",
    "action",
    "method",
    "enctype",
    "value",
    "placeholder",
    "autocomplete",
    "min",
    "max",
    "step",
    "pattern",
    "wrap",
    "accept",
    "formaction",
    "list",
    "inputmode",
    "headers",
    "scope",
    "datetime",
];

/// Those with an `int` value.
const INT_ATTRS: &[&str] = &[
    "tabindex",
    "width",
    "height",
    "minlength",
    "maxlength",
    "size",
    "rows",
    "cols",
    "colspan",
    "rowspan",
];

/// Those that are there or not.
const FLAG_ATTRS: &[&str] = &[
    "hidden",
    "controls",
    "autoplay",
    "loop",
    "muted",
    "disabled",
    "checked",
    "selected",
    "readonly",
    "required",
    "multiple",
    "autofocus",
    "novalidate",
];

/// Attributes named like an element, or written with `_`: in Hex.
const RENAMED_ATTRS: &[(&str, &str)] = &[
    ("title", "Attr.title"),
    ("style", "Attr.style"),
    ("form", "Attr.form"),
    ("label", "Attr.label"),
    ("cite", "Attr.cite"),
    ("summary", "Attr.summary"),
    ("type", "type_"),
    ("for", "for_"),
    ("as", "as_"),
    ("http-equiv", "httpEquiv"),
];

const RENAMED_FLAGS: &[(&str, &str)] =
    &[("open", "open_"), ("async", "async_"), ("defer", "defer")];

#[derive(Default)]
struct Writer {
    /// The `Alpine` variables `x-data` declared: name and Hex value.
    states: Vec<(String, String)>,
}

impl Writer {
    /// One value for several nodes: the node, or a fragment.
    fn nodes_value(&mut self, nodes: &[Node]) -> String {
        match nodes {
            [one] => self.node(one),
            _ => format!("fragment([{}])", self.list(nodes)),
        }
    }

    fn list(&mut self, nodes: &[Node]) -> String {
        nodes
            .iter()
            .map(|n| self.node(n))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn node(&mut self, node: &Node) -> String {
        match node {
            Node::Text(text) => format!("text({})", string(text)),
            Node::Element {
                name,
                attributes,
                children,
            } => {
                let attrs = attributes
                    .iter()
                    .map(|(n, v)| self.attribute(n, v.as_deref()))
                    .collect::<Vec<_>>()
                    .join(", ");
                let children = self.list(children);
                if VOID.contains(&name.as_str()) {
                    format!("{name}([{attrs}])")
                } else if ELEMENTS.contains(&name.as_str()) {
                    format!("{name}([{attrs}], [{children}])")
                } else {
                    format!("Html.node({}, [{attrs}], [{children}])", string(name))
                }
            }
        }
    }

    fn attribute(&mut self, name: &str, value: Option<&str>) -> String {
        let custom = || match value {
            Some(v) => format!("Attr.custom({}, {})", string(name), string(v)),
            None => format!("Attr.flag({}, true)", string(name)),
        };
        if let Some(rest) = name.strip_prefix("hx-") {
            return htmx(rest, value).unwrap_or_else(custom);
        }
        if name.starts_with("x-") || name.starts_with('@') || name.starts_with(':') {
            return self.alpine(name, value).unwrap_or_else(|| {
                format!(
                    "Alpine.unchecked({}, {})",
                    string(name),
                    string(value.unwrap_or(""))
                )
            });
        }
        if let Some(rest) = name.strip_prefix("data-") {
            return format!("data({}, {})", string(rest), string(value.unwrap_or("")));
        }
        if let Some(rest) = name.strip_prefix("aria-") {
            return format!("aria({}, {})", string(rest), string(value.unwrap_or("")));
        }
        if FLAG_ATTRS.contains(&name) {
            return format!("{name}(true)");
        }
        if let Some((_, hex)) = RENAMED_FLAGS.iter().find(|(n, _)| *n == name) {
            return format!("{hex}(true)");
        }
        let Some(value) = value else {
            return custom();
        };
        if STRING_ATTRS.contains(&name) {
            return format!("{name}({})", string(value));
        }
        if let Some((_, hex)) = RENAMED_ATTRS.iter().find(|(n, _)| *n == name) {
            return format!("{hex}({})", string(value));
        }
        if INT_ATTRS.contains(&name) {
            if let Ok(n) = value.trim().parse::<i64>() {
                return format!("{name}({n})");
            }
        }
        custom()
    }

    /// The `Alpine` function for a directive, when there is one.
    fn alpine(&mut self, name: &str, value: Option<&str>) -> Option<String> {
        let value = value.unwrap_or("").trim();
        let event = name
            .strip_prefix("x-on:")
            .or_else(|| name.strip_prefix('@'));
        let class = name == ":class" || name == "x-bind:class";
        match name {
            "x-cloak" => return Some("Alpine.cloak".to_string()),
            "x-show" if js_name(value) => return Some(format!("Alpine.show({})", ident(value))),
            "x-model" if js_name(value) => return Some(format!("Alpine.model({})", ident(value))),
            "x-text" if js_name(value) => return Some(format!("Alpine.text({})", ident(value))),
            "x-data" => return self.state(value),
            _ => {}
        }
        if let Some(event) = event {
            let on = if event == "click" {
                String::new()
            } else {
                format!(", ~on={}", string(event))
            };
            let (left, right) = value.split_once('=')?;
            let (left, right) = (left.trim(), right.trim());
            if !js_name(left) || right.starts_with('=') {
                return None;
            }
            if right.strip_prefix('!').is_some_and(|r| r.trim() == left) {
                return Some(format!("Alpine.toggle({}{on})", ident(left)));
            }
            return Some(format!(
                "Alpine.set({}, {}{on})",
                ident(left),
                literal(right)?
            ));
        }
        if class {
            // `{ 'active': open }`, one class.
            let inner = value.strip_prefix('{')?.strip_suffix('}')?.trim();
            let (key, var) = inner.split_once(':')?;
            let key = key.trim().trim_matches(|c| c == '\'' || c == '"');
            if key.is_empty() || !js_name(var) || inner.contains(',') {
                return None;
            }
            return Some(format!(
                "Alpine.class({}, {})",
                string(key),
                ident(var.trim())
            ));
        }
        None
    }

    /// `x-data="{ open: false, query: '' }"`: each variable declared for
    /// the page, and `Alpine.data` with them; `None` for anything else.
    fn state(&mut self, value: &str) -> Option<String> {
        let inner = value.strip_prefix('{')?.strip_suffix('}')?.trim();
        let mut declared = Vec::new();
        if !inner.is_empty() {
            for field in inner.split(',') {
                let (name, initial) = field.split_once(':')?;
                let name = name.trim();
                if !js_name(name) {
                    return None;
                }
                declared.push((name.to_string(), literal(initial)?));
            }
        }
        let names: Vec<String> = declared
            .iter()
            .map(|(n, _)| format!("Alpine.declare({})", ident(n)))
            .collect();
        self.states.extend(declared);
        Some(format!("Alpine.data([{}])", names.join(", ")))
    }
}

/// The `Htmx` function for `hx-<name>`, when its value has a typed form.
fn htmx(name: &str, value: Option<&str>) -> Option<String> {
    let value = value?;
    let trimmed = value.trim();
    let target = |text: &str| -> Option<String> {
        let text = text.trim();
        if text == "this" {
            return Some("Htmx.This".to_string());
        }
        if let Some(id) = text.strip_prefix('#') {
            let ok = id.starts_with(|c: char| c.is_ascii_alphabetic())
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            return ok.then(|| format!("Htmx.Id({})", string(id)));
        }
        for (word, constructor) in [
            ("closest ", "Closest"),
            ("find ", "Find"),
            ("next ", "Next"),
            ("previous ", "Previous"),
        ] {
            if let Some(selector) = text.strip_prefix(word) {
                return Some(format!("Htmx.{constructor}({})", string(selector.trim())));
            }
        }
        None
    };
    let flag = |text: &str| match text {
        "true" => Some("true"),
        "false" => Some("false"),
        _ => None,
    };
    match name {
        "get" | "post" | "patch" | "delete" => (trimmed.starts_with('/')
            && !trimmed.contains(['?', '#']))
        .then(|| format!("Htmx.request(Http.Route.{name}({}))", string(trimmed))),
        "target" => Some(format!("Htmx.target({})", target(trimmed)?)),
        "indicator" => Some(format!("Htmx.indicator({})", target(trimmed)?)),
        "swap" => {
            let constructor = match trimmed.to_ascii_lowercase().as_str() {
                "innerhtml" => "InnerHTML",
                "outerhtml" => "OuterHTML",
                "beforebegin" => "BeforeBegin",
                "afterbegin" => "AfterBegin",
                "beforeend" => "BeforeEnd",
                "afterend" => "AfterEnd",
                "delete" => "Delete",
                "none" => "NoSwap",
                _ => return None,
            };
            Some(format!("Htmx.swap(Htmx.{constructor})"))
        }
        "trigger" => {
            let mut words = trimmed.split_whitespace();
            let event = words.next()?;
            let constructor = match event {
                "click" => "Htmx.Click".to_string(),
                "submit" => "Htmx.Submit".to_string(),
                "change" => "Htmx.Change".to_string(),
                "input" => "Htmx.Input".to_string(),
                "load" => "Htmx.Load".to_string(),
                "revealed" => "Htmx.Revealed".to_string(),
                "intersect" => "Htmx.Intersect".to_string(),
                "every" => format!("Htmx.Every({})", duration(words.next()?)?),
                other
                    if other
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '-') =>
                {
                    format!("Htmx.Event({})", string(other))
                }
                _ => return None,
            };
            match words.next() {
                None => Some(format!("Htmx.trigger({constructor})")),
                Some(delay) => {
                    let d = duration(delay.strip_prefix("delay:")?)?;
                    words
                        .next()
                        .is_none()
                        .then(|| format!("Htmx.trigger({constructor}, ~delay={d})"))
                }
            }
        }
        "select" => Some(format!("Htmx.select({})", string(trimmed))),
        "confirm" => Some(format!("Htmx.confirm({})", string(value))),
        "push-url" => Some(format!("Htmx.pushUrl({})", flag(trimmed)?)),
        "boost" => Some(format!("Htmx.boost({})", flag(trimmed)?)),
        "swap-oob" => Some(format!("Htmx.swapOob({})", flag(trimmed)?)),
        _ => None,
    }
}

/// `300ms` or `2s` as a `Duration.t`.
fn duration(text: &str) -> Option<String> {
    if let Some(ms) = text.strip_suffix("ms") {
        return ms
            .parse::<u64>()
            .ok()
            .map(|n| format!("Duration.milliseconds({n})"));
    }
    let s = text.strip_suffix('s')?;
    s.parse::<u64>()
        .ok()
        .map(|n| format!("Duration.seconds({n})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_and_strings() {
        assert_eq!(
            decode("a &amp; b &lt;c&gt; &#65;&#x42; &bogus; &"),
            "a & b <c> AB &bogus; &"
        );
        assert_eq!(string("say \"hi\"\n\\"), "\"say \\\"hi\\\"\\n\\\\\"");
        assert_eq!(ident("open"), "open_");
        assert_eq!(ident("isOpen"), "isOpen");
    }
}
