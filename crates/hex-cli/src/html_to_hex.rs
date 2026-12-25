//! `hex html-to-hex` (stdlib §5, overview, T130, D101): an HTML snippet,
//! from a file or standard input, as Hex code that builds it with `Html`,
//! `Attr` and `Htmx`, formatted as `hex fmt` writes it.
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
//! - **htmx 4 (T210):** `hx-target`, `hx-swap`, `hx-trigger`, `hx-sync`,
//!   `hx-include` and the others become their typed form when their value
//!   has one, inside `Htmx.inherited` and `Htmx.append` for `:inherited`
//!   and `:append`, and `<hx-partial>` becomes `Htmx.partial`. `hx-get`,
//!   `hx-post`, `hx-action` and the other requests stay `Attr.custom`:
//!   their route is a constructor of the program's `@deriving(Http.Route)`
//!   type, which a snippet does not name (T172). So do `hx-status`,
//!   `hx-config`, `hx-vals` and `hx-headers`. The tables of names are
//!   checked against `lib/hex` by a test.
//! - **Extensions (T211):** `hx-sse:close`, `hx-multipart:close`,
//!   `hx-preload`, `hx-targets`, `hx-pending`, `hx-history`, `hx-head`,
//!   `hx-live`, `hx-ws:send` (T214) and the swaps `upsert` and `download`
//!   become the functions of `Htmx.Sse` and the other modules;
//!   `hx-sse:connect`, `hx-multipart:connect` and `hx-ws:connect` name a
//!   route, and stay `Attr.custom`.
//! - **`hx-live` (T244):** a binding (`:text`, `:hidden`, `:.class`, or
//!   `hx-live:` for `:`) and an action (`hx-on:<event>="toggle(...)"` or
//!   `take(...)`) written the way `Htmx.Live` writes it become `Htmx.Live`
//!   (`text`, `hidden`, `class`, `toggle`, `take`, with `Class`, `Aria`,
//!   `Data` and `at`); any other expression stays `Attr.custom`, and
//!   `hx-live` itself is `Htmx.Live.unchecked`.
//! - **Selectors (T245, D195):** a CSS selector in a target attribute, in
//!   `hx-select` and in `q(...)` and `take` of hx-live becomes `Htmx.Css`
//!   (`Htmx.Matches(Htmx.Css.Class("alert"))` for `.alert`), read by
//!   `hex_types::css`, as the checker reads it; one `Htmx.Css` cannot say
//!   (a pseudo-class, `*`, `+`, `~`) leaves the attribute `Attr.custom`.
//! - **Other libraries (D133):** `x-*`, `@event` and `:name` are not
//!   special: like any attribute `Attr` has no function for, each is
//!   `Attr.custom` with its value, or `Attr.flag` without one.

use std::fmt::Write as _;
use std::io::Read as _;
use std::process::ExitCode;

use hex_syntax::format::format;
use hex_syntax::SourceFile;
use hex_types::css;

use crate::cli::{self, FAILED};

mod live;

pub const HELP: &str = "\
hex html-to-hex - turn HTML into Hex code

Usage: hex html-to-hex [file.html]

Reads HTML from the file, or from standard input, and prints Hex code that
builds it with `Html`, `Attr` and `Htmx`, to use after `open Html`. `Htmx`
is a package: `hex add github.com/hex-dot-sh/htmx`. Elements left open are
closed and stray end tags dropped, each with a warning on standard error.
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
    if converted.code.contains("Htmx.") && !has_htmx() {
        eprintln!("note: `Htmx` is a package: add it with `hex add github.com/hex-dot-sh/htmx`");
    }
    print!("{}", converted.code);
    ExitCode::SUCCESS
}

/// Whether a `hex.toml` of this folder or one above it names the package
/// htmx (D387).
fn has_htmx() -> bool {
    std::env::current_dir().is_ok_and(|dir| {
        dir.ancestors().any(|d| {
            std::fs::read_to_string(d.join("hex.toml")).is_ok_and(|text| {
                text.lines()
                    .any(|l| l.split('=').next().is_some_and(|key| key.trim() == "htmx"))
            })
        })
    })
}

/// Hex code for an HTML snippet, and what was fixed on the way.
pub struct Converted {
    pub code: String,
    pub warnings: Vec<String>,
}

/// `html` as Hex code: `let view = ...`.
pub fn convert(html: &str) -> Converted {
    let (nodes, warnings) = parse(html);
    let writer = Writer;
    let view = writer.nodes_value(&nodes);
    let code = format!("let view = {view}\n");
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

/// The void elements `Html` has a function for: all but `area`, which is
/// `Html.node`.
const VOID_ELEMENTS: &[&str] = &[
    "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr",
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

/// Those with an `int` value, named like an element.
const RENAMED_INTS: &[(&str, &str)] = &[("span", "Attr.span")];

/// Those whose value is `true` or `false`, written out.
const BOOL_ATTRS: &[&str] = &["draggable", "contenteditable", "spellcheck"];

struct Writer;

impl Writer {
    /// One value for several nodes: the node, or a fragment.
    fn nodes_value(&self, nodes: &[Node]) -> String {
        match nodes {
            [one] => self.node(one),
            _ => format!("fragment([{}])", self.list(nodes)),
        }
    }

    fn list(&self, nodes: &[Node]) -> String {
        nodes
            .iter()
            .map(|n| self.node(n))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn node(&self, node: &Node) -> String {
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
                if name == "hx-partial" {
                    if let Some(partial) = htmx_partial(attributes, children.clone()) {
                        return partial;
                    }
                }
                if VOID_ELEMENTS.contains(&name.as_str()) {
                    format!("{name}([{attrs}])")
                } else if ELEMENTS.contains(&name.as_str()) {
                    format!("{name}([{attrs}], [{children}])")
                } else {
                    format!("Html.node({}, [{attrs}], [{children}])", string(name))
                }
            }
        }
    }

    fn attribute(&self, name: &str, value: Option<&str>) -> String {
        let custom = || match value {
            Some(v) => format!("Attr.custom({}, {})", string(name), string(v)),
            None => format!("Attr.flag({}, true)", string(name)),
        };
        if let Some(hex) = value.and_then(|v| live_attribute(name, v)) {
            return hex;
        }
        if let Some(rest) = name.strip_prefix("hx-") {
            return htmx(rest, value).unwrap_or_else(custom);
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
        if let Some((_, hex)) = RENAMED_INTS.iter().find(|(n, _)| *n == name) {
            if let Ok(n) = value.trim().parse::<i64>() {
                return format!("{hex}({n})");
            }
        }
        if BOOL_ATTRS.contains(&name) && matches!(value, "true" | "false") {
            return format!("{name}({value})");
        }
        custom()
    }
}

/// `hx-swap` values and their constructor of `Htmx.swap`; htmx 4's short
/// names (`before`, `prepend`, `append`, `after`) too.
const SWAPS: &[(&str, &str)] = &[
    ("innerhtml", "InnerHTML"),
    ("outerhtml", "OuterHTML"),
    ("beforebegin", "BeforeBegin"),
    ("before", "BeforeBegin"),
    ("afterbegin", "AfterBegin"),
    ("prepend", "AfterBegin"),
    ("beforeend", "BeforeEnd"),
    ("append", "BeforeEnd"),
    ("afterend", "AfterEnd"),
    ("after", "AfterEnd"),
    ("textcontent", "TextContent"),
    ("innermorph", "InnerMorph"),
    ("outermorph", "OuterMorph"),
    ("outersync", "OuterSync"),
    ("delete", "Delete"),
    ("none", "NoSwap"),
    ("upsert", "Upsert"),
    ("download", "Download"),
];

/// `hx-trigger` events with a constructor of `Htmx.trigger`; `every` is
/// `Every` and any other name `Event`.
const TRIGGERS: &[(&str, &str)] = &[
    ("click", "Click"),
    ("submit", "Submit"),
    ("change", "Change"),
    ("input", "Input"),
    ("load", "Load"),
    ("revealed", "Revealed"),
    ("intersect", "Intersect"),
];

/// `hx-sync` strategies and their constructor of `Htmx.sync`.
const SYNCS: &[(&str, &str)] = &[
    ("drop", "Drop"),
    ("abort", "Abort"),
    ("replace", "Replace"),
    ("queue", "QueueFirst"),
    ("queue first", "QueueFirst"),
    ("queue last", "QueueLast"),
    ("queue all", "QueueAll"),
];

/// `hx-<name>` attributes whose value is an `Htmx.target`, and their
/// function.
const HTMX_TARGETS: &[(&str, &str)] = &[
    ("target", "target"),
    ("indicator", "indicator"),
    ("include", "include_"),
    ("targets", "Targets.all"),
];

/// `hx-<name>` attributes that are `true` or `false`, and their function.
const HTMX_FLAGS: &[(&str, &str)] = &[
    ("push-url", "pushUrl"),
    ("boost", "boost"),
    ("swap-oob", "swapOob"),
    ("validate", "validate"),
];

/// `hx-<name>` attributes whose value is a string, and their function;
/// they keep their spaces.
const HTMX_STRINGS: &[(&str, &str)] = &[("confirm", "confirm"), ("live", "Live.unchecked")];

/// `hx-<name>` attributes of the extensions whose value is an event name,
/// and their function.
const HTMX_EVENTS: &[(&str, &str)] = &[
    ("sse:close", "Sse.close"),
    ("multipart:close", "Multipart.close"),
];

/// `hx-<name>` attributes of the extensions with one value, and the
/// function that writes it.
const HTMX_FIXED: &[(&str, &str, &str)] = &[
    ("history", "false", "HistoryCache.exclude"),
    ("head", "merge", "Head.merge"),
    ("head", "append", "Head.append"),
    ("head", "re-eval", "Head.reEval"),
    ("ws:send", "", "Ws.send"),
];

/// `hx-preload` events with a constructor of `Htmx.Preload.event`; any
/// other name is `Event`.
const PRELOAD_EVENTS: &[(&str, &str)] = &[
    ("mousedown", "Mousedown"),
    ("mouseover", "Mouseover"),
    ("focus", "Focus"),
];

/// The functions of `Htmx` that the converter does not write, and why: a
/// request names a route of the program, which a snippet does not name
/// (T172), and the rest stay `Attr.custom`, as their values are written
/// for people more than for a converter. `script` (T243) is a whole tag,
/// not an attribute: a `<script>` stays `script(...)`.
#[cfg(test)]
const HTMX_NOT_CONVERTED: &[&str] = &[
    "request",
    "action",
    "method",
    "status",
    "config",
    "vals",
    "headers",
    "script",
    // T211: the tag of each extension, the connections, which name a
    // route, and `HX-Download`, a header of an answer.
    "Sse.script",
    "Sse.connect",
    "Multipart.script",
    "Multipart.connect",
    "Preload.script",
    "HistoryCache.script",
    "Head.script",
    "Targets.script",
    "Download.script",
    "Download.file",
    "Pending.script",
    "Upsert.script",
    "Live.script",
    // T214: the WebSocket's tag and connection, and its messages, which
    // are no attributes.
    "Ws.script",
    "Ws.connect",
    "Ws.message",
    "Ws.read",
    // T232: a component's variable, whose attribute is `data-live-*` and
    // is read back as a `Data`, and the components, which are no
    // attributes.
    "Live.var",
    "Component.make",
    "Component.name",
    "Component.render",
    "Component.mount",
    "Component.config",
];

/// The `hx-live` bindings (`:text`, `:hidden`, `:.class`, also
/// `hx-live:...`) and the actions `hx-on:<event>="toggle(...)"` and `take`
/// that `Htmx.Live` writes (T244).
fn live_attribute(name: &str, value: &str) -> Option<String> {
    if let Some(event) = name.strip_prefix("hx-on:") {
        return live::action(event, value);
    }
    let binding = name
        .strip_prefix("hx-live:")
        .or_else(|| name.strip_prefix(':'))?;
    live::binding(binding, value)
}

/// An `hx-swap` value as a constructor of `Htmx.swap`, without modifiers.
fn htmx_swap(text: &str) -> Option<String> {
    let lower = text.trim().to_ascii_lowercase();
    SWAPS
        .iter()
        .find(|(value, _)| *value == lower)
        .map(|(_, constructor)| format!("Htmx.{constructor}"))
}

/// The `Htmx` function for `hx-<name>`, when its value has a typed form.
/// `:inherited` and `:append` after the name become `Htmx.inherited` and
/// `Htmx.append` around it.
fn htmx(name: &str, value: Option<&str>) -> Option<String> {
    if let Some(base) = name.strip_suffix(":inherited:append") {
        return htmx(base, value).map(|a| format!("Htmx.inherited(Htmx.append({a}))"));
    }
    if let Some(base) = name.strip_suffix(":inherited") {
        return htmx(base, value).map(|a| format!("Htmx.inherited({a})"));
    }
    if let Some(base) = name.strip_suffix(":append") {
        return htmx(base, value).map(|a| format!("Htmx.append({a})"));
    }
    if name == "preload" {
        return preload(value.unwrap_or("").trim());
    }
    // `hx-ws:send` is read for being there, as `<form hx-ws:send>`.
    let value = match (name, value) {
        ("ws:send", None) => "",
        (_, value) => value?,
    };
    let trimmed = value.trim();
    let flag = |text: &str| match text {
        "true" => Some("true"),
        "false" => Some("false"),
        _ => None,
    };
    if let Some((_, function)) = HTMX_TARGETS.iter().find(|(n, _)| *n == name) {
        return Some(format!("Htmx.{function}({})", css::target(trimmed)?));
    }
    if let Some((_, function)) = HTMX_FLAGS.iter().find(|(n, _)| *n == name) {
        return Some(format!("Htmx.{function}({})", flag(trimmed)?));
    }
    if let Some((_, function)) = HTMX_STRINGS.iter().find(|(n, _)| *n == name) {
        return Some(format!("Htmx.{function}({})", string(value)));
    }
    if let Some((_, function)) = HTMX_EVENTS.iter().find(|(n, _)| *n == name) {
        return event_name(trimmed).then(|| format!("Htmx.{function}({})", string(trimmed)));
    }
    if let Some((_, _, function)) = HTMX_FIXED
        .iter()
        .find(|(n, v, _)| *n == name && *v == trimmed)
    {
        return Some(format!("Htmx.{function}()"));
    }
    match name {
        "swap" => Some(format!("Htmx.swap({})", htmx_swap(trimmed)?)),
        "select" => Some(format!("Htmx.select({})", css::selector(trimmed)?)),
        "pending" => {
            let target = css::target(trimmed)?;
            let id = target.strip_prefix("Htmx.Id(")?.strip_suffix(')')?;
            Some(format!("Htmx.Pending.show({id})"))
        }
        "sync" => {
            let (selector, strategy) = match trimmed.rsplit_once(':') {
                Some((selector, strategy)) => (selector, strategy),
                None => ("this", trimmed),
            };
            let strategy = strategy.trim();
            let (_, constructor) = SYNCS.iter().find(|(s, _)| *s == strategy)?;
            Some(format!(
                "Htmx.sync({}, Htmx.{constructor})",
                css::target(selector)?
            ))
        }
        "trigger" => {
            let mut words = trimmed.split_whitespace();
            let event = words.next()?;
            let constructor = match TRIGGERS.iter().find(|(e, _)| *e == event) {
                Some((_, constructor)) => format!("Htmx.{constructor}"),
                None if event == "every" => format!("Htmx.Every({})", duration(words.next()?)?),
                None if event
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '-') =>
                {
                    format!("Htmx.Event({})", string(event))
                }
                None => return None,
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
        _ => None,
    }
}

/// Whether `text` is an event name as `Htmx.Sse.close` and the others take
/// it: not empty, without spaces or commas.
fn event_name(text: &str) -> bool {
    !text.is_empty() && !text.contains([' ', ',', '\t', '\n'])
}

/// `hx-preload` as `Htmx.Preload.on`: htmx's own events (no value), or
/// one event, each with or without a `timeout`.
fn preload(text: &str) -> Option<String> {
    let (events, timeout) = match text.rsplit_once(" timeout:") {
        Some((events, timeout)) => (events.trim(), Some(duration(timeout.trim())?)),
        None => (text, None),
    };
    let event = match events {
        "" | "mousedown, touchstart" => None,
        e => Some(match PRELOAD_EVENTS.iter().find(|(name, _)| *name == e) {
            Some((_, constructor)) => format!("Htmx.Preload.{constructor}"),
            None if event_name(e) => format!("Htmx.Preload.Event({})", string(e)),
            None => return None,
        }),
    };
    if events.is_empty() && timeout.is_some() {
        return None;
    }
    let args: Vec<String> = event
        .map(|e| format!("~event={e}"))
        .into_iter()
        .chain(timeout.map(|d| format!("~timeout={d}")))
        .collect();
    Some(format!("Htmx.Preload.on({})", args.join(", ")))
}

/// `<hx-partial>` as `Htmx.partial`, when its attributes are a target and
/// at most a swap that have a typed form.
fn htmx_partial(attributes: &[(String, Option<String>)], children: String) -> Option<String> {
    let mut target = None;
    let mut swap = None;
    for (name, value) in attributes {
        let value = value.as_deref()?;
        match name.as_str() {
            "hx-target" if target.is_none() => target = Some(css::target(value)?),
            "hx-swap" if swap.is_none() => swap = Some(htmx_swap(value)?),
            _ => return None,
        }
    }
    let target = target?;
    Some(match swap {
        Some(swap) => format!("Htmx.partial({target}, ~swap={swap}, [{children}])"),
        None => format!("Htmx.partial({target}, [{children}])"),
    })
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
#[path = "../tests/common/htmx.rs"]
mod htmx;

#[cfg(test)]
mod tests {
    use super::*;
    use hex_syntax::ast::{ItemKind, PatternKind, TypeBody, Visibility};
    use std::collections::{BTreeMap, BTreeSet};

    /// The `pub` items of a file of `lib/hex`, or of the package htmx: values by their path in the
    /// module (`Standard.id`), and the constructors of each variant type.
    struct Items {
        values: BTreeSet<String>,
        constructors: BTreeMap<String, BTreeSet<String>>,
    }

    fn pub_items(module: &str) -> Items {
        let path = format!("{}/../../lib/hex/{module}.hex", env!("CARGO_MANIFEST_DIR"));
        let text = match module {
            // The package (D387).
            "Htmx" => htmx::source().to_string(),
            _ => std::fs::read_to_string(&path).expect("the library file"),
        };
        let parsed = hex_syntax::parse(&SourceFile::new(&path, text));
        assert!(parsed.diagnostics.is_empty(), "{module}.hex does not parse");
        let mut items = Items {
            values: BTreeSet::new(),
            constructors: BTreeMap::new(),
        };
        fn walk(prefix: &str, list: &[hex_syntax::ast::Item], into: &mut Items) {
            for item in list {
                if item.visibility != Visibility::Public {
                    continue;
                }
                match &item.kind {
                    ItemKind::Let(binding) => {
                        if let PatternKind::Var(name) = &binding.pattern.kind {
                            into.values.insert(format!("{prefix}{}", name.text));
                        }
                    }
                    ItemKind::LetDecl { name, .. } => {
                        into.values.insert(format!("{prefix}{}", name.text));
                    }
                    ItemKind::Type(types) => {
                        for def in &types.defs {
                            if let TypeBody::Variant(constructors) = &def.body {
                                into.constructors.insert(
                                    format!("{prefix}{}", def.name.text),
                                    constructors.iter().map(|c| c.name.text.clone()).collect(),
                                );
                            }
                        }
                    }
                    ItemKind::Module { name, items } => {
                        walk(&format!("{prefix}{}.", name.text), items, into);
                    }
                    _ => {}
                }
            }
        }
        walk("", &parsed.module.items, &mut items);
        items
    }

    fn set(names: impl IntoIterator<Item = String>) -> BTreeSet<String> {
        names.into_iter().collect()
    }

    #[test]
    fn tables_follow_the_library() {
        // T210: the converter keeps the vocabulary of `Html`, `Attr` and
        // `Htmx` a second time, in Rust. Each name it writes must be a
        // `pub` item of `lib/hex`, and each item must be written by it or
        // listed as left out, so that the two do not drift apart.
        let html = pub_items("Html");
        let not_elements = [
            "text", "raw", "fragment", "node", "nodes", "toString", "render", "renderTo", "css",
        ];
        let elements = set(html
            .values
            .iter()
            .filter(|n| !n.contains('.') && !not_elements.contains(&n.as_str()))
            .cloned());
        let written = set(ELEMENTS.iter().chain(VOID_ELEMENTS).map(|e| e.to_string()));
        assert_eq!(elements, written, "the elements of `Html.hex`");
        // T245: `Htmx.Css` has a constructor for each of them (D195).
        let selector_elements = set(css::ELEMENTS.iter().map(|e| e.to_string()));
        assert_eq!(elements, selector_elements, "the elements of `Htmx.Css`");

        let attr = pub_items("Attr");
        let standard = set(attr
            .values
            .iter()
            .filter_map(|n| n.strip_prefix("Standard."))
            .map(str::to_string));
        // `data` and `aria` take the rest of the name; `classList` has no
        // HTML of its own.
        let attrs_not_converted = ["classList"];
        let written = set(STRING_ATTRS
            .iter()
            .chain(INT_ATTRS)
            .chain(FLAG_ATTRS)
            .copied()
            .chain(RENAMED_ATTRS.iter().map(|(_, hex)| *hex))
            .chain(RENAMED_FLAGS.iter().map(|(_, hex)| *hex))
            .chain(RENAMED_INTS.iter().map(|(_, hex)| *hex))
            .chain(BOOL_ATTRS.iter().copied())
            .chain(["data", "aria"])
            .chain(attrs_not_converted)
            .map(|n| n.strip_prefix("Attr.").unwrap_or(n).to_string()));
        assert_eq!(standard, written, "the attributes of `Attr.Standard`");

        // The functions of `Htmx` and of its extensions (T211); those of
        // `Htmx.Request` and `Htmx.Response` read and write headers, which
        // a snippet of HTML does not have.
        let htmx = pub_items("Htmx");
        let functions = set(htmx
            .values
            .iter()
            .filter(|n| {
                *n != "version" && !n.starts_with("Request.") && !n.starts_with("Response.")
            })
            .cloned());
        let written = set(HTMX_TARGETS
            .iter()
            .chain(HTMX_FLAGS)
            .chain(HTMX_STRINGS)
            .chain(HTMX_EVENTS)
            .map(|(_, f)| *f)
            .chain(HTMX_FIXED.iter().map(|(_, _, f)| *f))
            .chain([
                "swap",
                "sync",
                "trigger",
                "partial",
                "inherited",
                "append",
                "select",
            ])
            .chain(["Preload.on", "Pending.show"])
            .chain([
                "Live.at",
                "Live.class",
                "Live.hidden",
                "Live.text",
                "Live.toggle",
                "Live.take",
            ])
            .chain(HTMX_NOT_CONVERTED.iter().copied())
            .map(str::to_string));
        assert_eq!(functions, written, "the functions of `Htmx.hex`");
        let constructors = |table: &[(&str, &str)], more: &[&str]| {
            set(table
                .iter()
                .map(|(_, c)| c.to_string())
                .chain(more.iter().map(|c| c.to_string())))
        };
        assert_eq!(htmx.constructors["swap"], constructors(SWAPS, &[]));
        assert_eq!(
            htmx.constructors["target"],
            constructors(css::TARGET_WORDS, &["This", "Id", "Matches"])
        );
        // T257: `Htmx.Css` is `include Html.Css.Selector` (D275).
        assert_eq!(
            html.constructors["Css.Selector.t"],
            set(css::ELEMENTS
                .iter()
                .map(|e| css::element_constructor(e))
                .chain(css::SELECTOR_CONSTRUCTORS.iter().map(|c| c.to_string())))
        );
        assert_eq!(
            htmx.constructors["Live.state"],
            constructors(live::STATES, &["At", "Var"])
        );
        assert_eq!(
            htmx.constructors["Live.cond"],
            live::CONDS.iter().map(|c| c.to_string()).collect()
        );
        assert_eq!(
            htmx.constructors["trigger"],
            constructors(TRIGGERS, &["Every", "Event"])
        );
        assert_eq!(htmx.constructors["sync"], constructors(SYNCS, &[]));
        assert_eq!(
            htmx.constructors["Preload.event"],
            constructors(PRELOAD_EVENTS, &["Event"])
        );
    }

    /// The Hex that `Writer` gives for one attribute.
    fn attribute(name: &str, value: Option<&str>) -> String {
        Writer.attribute(name, value)
    }

    #[test]
    fn hx_live_expressions_become_htmx_live() {
        // T244: what `Htmx.Live` writes (the lines of the e2e test
        // `htmx_live_and_selectors`) is read back as the call that wrote
        // it; each also with `hx-live:` for `:`.
        let live = |name: &str, value: &str, hex: &str| {
            assert_eq!(attribute(name, Some(value)), hex, "{name}={value}");
            if let Some(bound) = name.strip_prefix(':') {
                let long = format!("hx-live:{bound}");
                assert_eq!(attribute(&long, Some(value)), hex, "{long}={value}");
            }
        };
        live(
            ":text",
            "data.count",
            "Htmx.Live.text(Htmx.Live.Data(\"count\"))",
        );
        live(
            ":text",
            "data[\"first-name\"]",
            "Htmx.Live.text(Htmx.Live.Data(\"first-name\"))",
        );
        live(
            ":text",
            "aria.valuenow",
            "Htmx.Live.text(Htmx.Live.Aria(\"valuenow\"))",
        );
        live(
            ":text",
            "class.contains(\"done\")",
            "Htmx.Live.text(Htmx.Live.Class(\"done\"))",
        );
        live(
            ":text",
            "q(\"#cart\").data.count",
            "Htmx.Live.text(Htmx.Live.at(Htmx.Id(\"cart\"), Htmx.Live.Data(\"count\")))",
        );
        live(
            ":text",
            "q('[data-cart]').data.count",
            "Htmx.Live.text(Htmx.Live.at(Htmx.Matches(Htmx.Css.Attribute(\"data-cart\")), Htmx.Live.Data(\"count\")))",
        );
        live(
            ":text",
            "q(\".count in this\").data.n",
            "Htmx.Live.text(Htmx.Live.at(Htmx.Find(Htmx.Css.Class(\"count\")), Htmx.Live.Data(\"n\")))",
        );
        live(
            ":text",
            "q(\"closest .w-1\\\\2f 2\").data.n",
            "Htmx.Live.text(Htmx.Live.at(Htmx.Closest(Htmx.Css.Class(\"w-1/2\")), Htmx.Live.Data(\"n\")))",
        );
        live(
            ":hidden",
            "(data.open ?? false) === false",
            "Htmx.Live.hidden(Htmx.Live.Not(Htmx.Live.Is(Htmx.Live.Data(\"open\"))))",
        );
        live(
            ":hidden",
            "(data.open ?? false) !== false",
            "Htmx.Live.hidden(Htmx.Live.Is(Htmx.Live.Data(\"open\")))",
        );
        live(
            ":hidden",
            "!aria.expanded",
            "Htmx.Live.hidden(Htmx.Live.Not(Htmx.Live.Is(Htmx.Live.Aria(\"expanded\"))))",
        );
        live(
            ":hidden",
            "!!class.contains(\"a\")",
            "Htmx.Live.hidden(Htmx.Live.Not(Htmx.Live.Not(Htmx.Live.Is(Htmx.Live.Class(\"a\")))))",
        );
        live(
            ":hidden",
            "!(data.count === 0)",
            "Htmx.Live.hidden(Htmx.Live.Not(Htmx.Live.Equals(Htmx.Live.Data(\"count\"), Json.int(0))))",
        );
        live(
            ":hidden",
            "q(\"closest li\").class.contains(\"done\")",
            "Htmx.Live.hidden(Htmx.Live.Is(Htmx.Live.at(Htmx.Closest(Htmx.Css.Li), Htmx.Live.Class(\"done\"))))",
        );
        live(
            ":.is-busy",
            "data.state === \"busy\"",
            "Htmx.Live.class(\"is-busy\", Htmx.Live.Equals(Htmx.Live.Data(\"state\"), Json.string(\"busy\")))",
        );
        live(
            ":.empty",
            "data.count === null",
            "Htmx.Live.class(\"empty\", Htmx.Live.Equals(Htmx.Live.Data(\"count\"), Json.null))",
        );
        live(
            ":.on",
            "data.ratio === -1.5",
            "Htmx.Live.class(\"on\", Htmx.Live.Equals(Htmx.Live.Data(\"ratio\"), Json.float(-1.5)))",
        );
        live(
            "hx-on:click",
            "toggle(\".open\")",
            "Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Class(\"open\"))",
        );
        live(
            "hx-on:click",
            "toggle('aria-expanded');",
            "Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Aria(\"expanded\"))",
        );
        live(
            "hx-on:change",
            "toggle(\"data-view\", [\"grid\",\"list\",\"table\"])",
            "Htmx.Live.toggle(~on=Htmx.Change, Htmx.Live.Data(\"view\"), ~values=[\"grid\", \"list\", \"table\"])",
        );
        live(
            "hx-on:click",
            "toggle('data-view', 'grid', 'list')",
            "Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Data(\"view\"), ~values=[\"grid\", \"list\"])",
        );
        live(
            "hx-on:click",
            "toggle('data-open', 'on|')",
            "Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Data(\"open\"), ~values=[\"on\", \"\"])",
        );
        live(
            "hx-on:toolbar:open",
            "q(\"#menu\").toggle(\"aria-expanded\")",
            "Htmx.Live.toggle(~on=Htmx.Event(\"toolbar:open\"), Htmx.Live.at(Htmx.Id(\"menu\"), Htmx.Live.Aria(\"expanded\")))",
        );
        live(
            "hx-on::after-swap",
            "take('.active')",
            "Htmx.Live.take(~on=Htmx.Event(\":after-swap\"), Htmx.Live.Class(\"active\"))",
        );
        live(
            "hx-on:revealed",
            "take(\"data-current\", \"nav a\")",
            "Htmx.Live.take(~on=Htmx.Revealed, Htmx.Live.Data(\"current\"), ~among=Htmx.Css.Descendant(Htmx.Css.Nav, Htmx.Css.A))",
        );
        live(
            "hx-on:click",
            "q(\"#first\").take(\".active\", \".tab\")",
            "Htmx.Live.take(~on=Htmx.Click, Htmx.Live.at(Htmx.Id(\"first\"), Htmx.Live.Class(\"active\")), ~among=Htmx.Css.Class(\"tab\"))",
        );
        // Text with quotes and backslashes is read as the string it is.
        live(
            ":hidden",
            "data.name === \"a\\\"b\\\\c'd\"",
            "Htmx.Live.hidden(Htmx.Live.Equals(Htmx.Live.Data(\"name\"), Json.string(\"a\\\"b\\\\c'd\")))",
        );
    }

    #[test]
    fn other_expressions_stay_as_they_were() {
        // What `Htmx.Live` does not write stays `Attr.custom`, so that
        // nothing the page does changes.
        let custom = |name: &str, value: &str| {
            assert_eq!(
                attribute(name, Some(value)),
                format!("Attr.custom({}, {})", string(name), string(value)),
                "{name}={value}"
            );
        };
        // Read as it is, `data` is not a question: a data attribute that
        // is there reads as `""`.
        custom(":hidden", "data.open");
        custom(":hidden", "!data.open");
        custom(":hidden", "aria.expanded && data.open");
        custom(":hidden", "!aria.expanded === 1");
        custom(":hidden", "!(aria.expanded) === false");
        custom(":hidden", "(data.open ?? false) !== true");
        custom(":hidden", "(class.contains(\"a\") ?? false) !== false");
        custom(":text", "q('#a').value");
        custom(":text", "data.count + 1");
        custom(":text", "data.myKey");
        custom(":text", "q(\"first .x\").data.count");
        custom(":text", "q(\"next\").data.count");
        custom(":text", "q(\".a in .b\").data.count");
        custom(":text", "q(\"input:checked in this\").data.count");
        custom(":text", "q(\"window\").data.count");
        custom(":text", "class.active");
        custom(":.Active", "aria.expanded");
        custom(":.a b", "aria.expanded");
        custom(":.x", "data.a === [1]");
        custom(":.x", "data.a === 01");
        custom(":.x", "data.a === 1e3");
        custom(":class", "{ 'active': open }");
        custom(":html", "data.count");
        custom("hx-on:click", "foo()");
        custom("hx-on:click", "toggle('.a'); go()");
        custom("hx-on:click", "toggle('hidden')");
        custom("hx-on:click", "toggle('.a b')");
        custom("hx-on:click", "toggle('data-View')");
        custom("hx-on:click", "toggle('data-view', 'grid')");
        custom("hx-on:click", "toggle('data-view', 'a', 3)");
        custom("hx-on:click", "toggle(name)");
        custom("hx-on:click", "take('.a', 'next .tab')");
        custom("hx-on:click", "take('.a', '')");
        custom("hx-on:click", "take('.a', 'a:hover')");
        custom("hx-on:click", "take('.a', document.body)");
        custom("hx-on:Click", "toggle('.a')");
        // `hx-live` itself, the effect, is `unchecked`.
        assert_eq!(
            attribute("hx-live", Some("this.hidden = !data.open")),
            "Htmx.Live.unchecked(\"this.hidden = !data.open\")"
        );
        // Without a value there is nothing to read.
        assert_eq!(attribute(":hidden", None), "Attr.flag(\":hidden\", true)");
    }

    #[test]
    fn selectors_in_htmx_attributes_are_htmx_css() {
        // T245 (D195): a CSS selector in a target attribute and in
        // `hx-select` is `Htmx.Css`; one it cannot say stays as written.
        let hex = |name: &str, value: &str| attribute(name, Some(value));
        assert_eq!(
            hex("hx-target", ".alert > p"),
            "Htmx.target(Htmx.Matches(Htmx.Css.Child(Htmx.Css.Class(\"alert\"), Htmx.Css.P)))"
        );
        assert_eq!(
            hex("hx-indicator", ".spinner"),
            "Htmx.indicator(Htmx.Matches(Htmx.Css.Class(\"spinner\")))"
        );
        assert_eq!(
            hex("hx-include", "[name=csrf], #token"),
            "Htmx.include_(Htmx.Matches(Htmx.Css.Any([Htmx.Css.AttributeIs(\"name\", \"csrf\"), Htmx.Css.Id(\"token\")])))"
        );
        assert_eq!(
            hex("hx-targets", " .alert-box "),
            "Htmx.Targets.all(Htmx.Matches(Htmx.Css.Class(\"alert-box\")))"
        );
        assert_eq!(
            hex("hx-sync", "form.search:abort"),
            "Htmx.sync(Htmx.Matches(Htmx.Css.And([Htmx.Css.Form, Htmx.Css.Class(\"search\")])), Htmx.Abort)"
        );
        assert_eq!(
            hex("hx-sync", "closest .md\\3ax:abort"),
            "Htmx.sync(Htmx.Closest(Htmx.Css.Class(\"md:x\")), Htmx.Abort)"
        );
        assert_eq!(
            hex("hx-target", "#a b"),
            "Htmx.target(Htmx.Matches(Htmx.Css.Descendant(Htmx.Css.Id(\"a\"), Htmx.Css.B)))"
        );
        assert_eq!(
            hex("hx-target", "body"),
            "Htmx.target(Htmx.Matches(Htmx.Css.Body))"
        );
        assert_eq!(
            hex("hx-target", "closest :is(form, dialog)"),
            "Attr.custom(\"hx-target\", \"closest :is(form, dialog)\")"
        );
        assert_eq!(
            hex("hx-select", "#main"),
            "Htmx.select(Htmx.Css.Id(\"main\"))"
        );
        assert_eq!(
            hex("hx-select", "tbody > tr"),
            "Htmx.select(Htmx.Css.Child(Htmx.Css.Tbody, Htmx.Css.Tr))"
        );
        for (name, value) in [
            ("hx-target", "input:checked"),
            ("hx-target", "closest *"),
            ("hx-target", "closest a, b"),
            ("hx-select", "li + li"),
            ("hx-include", "[name^=x]"),
        ] {
            assert_eq!(
                hex(name, value),
                format!("Attr.custom({}, {})", string(name), string(value)),
                "{name}={value}"
            );
        }
        // Words of htmx without a constructor stay as written, and so does
        // a value that is not a selector.
        for word in [
            "next",
            "previous",
            "window",
            "host",
            "findAll .x",
            "document",
        ] {
            assert_eq!(
                hex("hx-target", word),
                format!("Attr.custom(\"hx-target\", {})", string(word)),
                "{word}"
            );
        }
        assert_eq!(
            hex("hx-target", "   "),
            "Attr.custom(\"hx-target\", \"   \")"
        );
        // `hx-pending` names an id, not a selector.
        assert_eq!(
            hex("hx-pending", ".sending"),
            "Attr.custom(\"hx-pending\", \".sending\")"
        );
    }

    #[test]
    fn entities_and_strings() {
        assert_eq!(
            decode("a &amp; b &lt;c&gt; &#65;&#x42; &bogus; &"),
            "a & b <c> AB &bogus; &"
        );
        assert_eq!(string("say \"hi\"\n\\"), "\"say \\\"hi\\\"\\n\\\\\"");
    }
}
