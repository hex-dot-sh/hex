//! CSS selectors as `Htmx.Css` (stdlib §5, T245, D194, D195): the Hex that
//! builds a selector written as a string, and a target of htmx as
//! `Htmx.target`. `Htmx` takes no selector as a string, so the checker
//! suggests this form when a string is given where `Htmx.Css.t` or
//! `Htmx.target` is expected.
//!
//! Only what `Htmx.Css` can say is read: elements `Html` has a function for
//! and custom elements, classes, ids, attributes with or without `=`, and
//! the descendant and child combinators and lists. A name may have CSS
//! escapes (`.md\3a flex`, as `Htmx.Css` writes it). Pseudo-classes, `*`,
//! `+`, `~` and other attribute operators give `None`.

/// The elements of `Html`, in its order: each is the constructor of
/// `Htmx.Css.t` with its first letter in capitals (a test compares both
/// lists with `lib/hex`).
const ELEMENTS: &[&str] = &[
    "html",
    "head",
    "body",
    "title",
    "meta",
    "link",
    "base",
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
    "hr",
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
    "br",
    "wbr",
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
    "img",
    "picture",
    "source",
    "video",
    "audio",
    "track",
    "iframe",
    "embed",
    "canvas",
    "table",
    "caption",
    "colgroup",
    "col",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "th",
    "td",
    "form",
    "label",
    "input",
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

/// The constructors of `Htmx.Css.t` that are not elements. The
/// pseudo-classes and pseudo-elements (D289 (a)) are not read by
/// `selector` yet: a selector with one still gives `None`.
#[cfg(test)]
const SELECTOR_CONSTRUCTORS: &[&str] = &[
    "Class",
    "Id",
    "Attribute",
    "AttributeIs",
    "And",
    "Descendant",
    "Child",
    "Any",
    "Custom",
    "Root",
    "Universal",
    "Hover",
    "Focus",
    "FocusVisible",
    "FocusWithin",
    "Active",
    "Visited",
    "Checked",
    "Disabled",
    "FirstChild",
    "LastChild",
    "NthChild",
    "Not",
    "Has",
    "Before",
    "After",
    "Placeholder",
    "Selection",
    "Marker",
    "Backdrop",
];

/// The words of htmx's extended selectors with a constructor of
/// `Htmx.target` that takes a selector; `this` is `This`, `#id` is `Id`,
/// and any other selector is `Matches`.
const TARGET_WORDS: &[(&str, &str)] = &[
    ("closest", "Closest"),
    ("find", "Find"),
    ("next", "Next"),
    ("previous", "Previous"),
];

/// The constructor of `Htmx.Css.t` for an element: `li` is `Li`.
fn element_constructor(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// The Hex of a CSS selector as a value of `Htmx.Css.t`, or `None` when
/// `Htmx.Css` cannot say it.
pub fn selector(text: &str) -> Option<String> {
    let parts = split_list(text)?;
    let mut list = Vec::new();
    for part in &parts {
        list.push(complex(part)?);
    }
    match list.len() {
        0 => None,
        1 => list.pop(),
        _ => Some(format!("Htmx.Css.Any([{}])", list.join(", "))),
    }
}

/// The Hex of a target as htmx reads it (`this`, `#id`, `closest li`,
/// `.alert`) as a value of `Htmx.target`, or `None`.
pub fn target(text: &str) -> Option<String> {
    let text = text.trim();
    if text == "this" {
        return Some("Htmx.This".to_string());
    }
    if let Some(id) = text.strip_prefix('#') {
        if valid_id(id) {
            return Some(format!("Htmx.Id({})", string(id)));
        }
    }
    for (word, constructor) in TARGET_WORDS {
        if let Some(rest) = text.strip_prefix(word) {
            if rest.starts_with(char::is_whitespace) {
                // htmx cuts a target at its commas: `closest a, b` is two
                // targets, which one constructor cannot hold.
                let parts = split_list(rest)?;
                if parts.len() != 1 {
                    return None;
                }
                return Some(format!("Htmx.{constructor}({})", selector(rest)?));
            }
        }
    }
    // htmx reads these words itself, and `Htmx.target` has none of them.
    let first = text.split(|c: char| c.is_whitespace() || c == ',').next();
    let words = ["findAll", "window", "document", "host", "global"];
    if first.is_some_and(|w| words.contains(&w)) {
        return None;
    }
    Some(format!("Htmx.Matches({})", selector(text)?))
}

/// Whether `#id` is an id that `Htmx.Id` takes: a letter, then letters,
/// digits, `-` and `_`.
fn valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphabetic())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Hex's string literal of `text`.
fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The selectors of a list, cut at the commas outside brackets and quotes;
/// `None` for an empty one.
fn split_list(text: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut bracket = false;
    for c in text.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') if bracket => quote = Some(c),
            (None, '[') => bracket = true,
            (None, ']') => bracket = false,
            (None, ',') if !bracket => {
                parts.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    parts.push(current);
    let parts: Vec<String> = parts.iter().map(|p| p.trim().to_string()).collect();
    if parts.iter().any(String::is_empty) || quote.is_some() || bracket {
        return None;
    }
    Some(parts)
}

/// Compound selectors joined by ` ` and `>`, left to right.
fn complex(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut result = None;
    let mut combinator = None;
    loop {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
            combinator.get_or_insert("Descendant");
        }
        if i == chars.len() {
            break;
        }
        if chars[i] == '>' {
            if result.is_none() || combinator == Some("Child") {
                return None;
            }
            combinator = Some("Child");
            i += 1;
            continue;
        }
        let (part, next) = compound(&chars, i)?;
        i = next;
        result = Some(match (result, combinator.take()) {
            (None, _) => part,
            (Some(outer), Some(c)) => format!("Htmx.Css.{c}({outer}, {part})"),
            (Some(_), None) => return None,
        });
    }
    if combinator == Some("Child") {
        return None;
    }
    result
}

/// One compound selector from `start`: an element, then classes, ids and
/// attributes; and where it ends.
fn compound(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut i = start;
    let mut parts = Vec::new();
    if chars.get(i).is_some_and(|c| c.is_ascii_alphabetic()) {
        let (name, next) = ident(chars, i);
        let name = name?;
        i = next;
        let lower = name.to_ascii_lowercase();
        if ELEMENTS.contains(&lower.as_str()) {
            parts.push(format!("Htmx.Css.{}", element_constructor(&lower)));
        } else if custom_element(&name) {
            parts.push(format!("Htmx.Css.Custom({})", string(&name)));
        } else {
            return None;
        }
    }
    while let Some(&c) = chars.get(i) {
        match c {
            '.' | '#' => {
                let (name, next) = ident(chars, i + 1);
                if !css_ident(chars, i + 1) {
                    return None;
                }
                let name = name?;
                let constructor = if c == '.' { "Class" } else { "Id" };
                parts.push(format!("Htmx.Css.{constructor}({})", string(&name)));
                i = next;
            }
            '[' => {
                let (part, next) = attribute(chars, i + 1)?;
                parts.push(part);
                i = next;
            }
            c if c.is_whitespace() || c == '>' => break,
            _ => return None,
        }
    }
    match parts.len() {
        0 => None,
        1 => Some((parts.pop()?, i)),
        _ => Some((format!("Htmx.Css.And([{}])", parts.join(", ")), i)),
    }
}

/// `[name]` or `[name=value]` from after `[`, with the value bare or in
/// quotes.
fn attribute(chars: &[char], start: usize) -> Option<(String, usize)> {
    let (name, mut i) = ident(chars, start);
    if !css_ident(chars, start) {
        return None;
    }
    let name = name?;
    match chars.get(i)? {
        ']' => Some((format!("Htmx.Css.Attribute({})", string(&name)), i + 1)),
        '=' => {
            i += 1;
            let value = match chars.get(i)? {
                q @ ('"' | '\'') => {
                    let end = chars[i + 1..].iter().position(|c| c == q)? + i + 1;
                    let quoted = chars[i + 1..end].to_vec();
                    let (value, stop) = unescape(&quoted, 0, |_| true);
                    if stop != quoted.len() {
                        return None;
                    }
                    i = end + 1;
                    value?
                }
                _ => {
                    let (value, next) = ident(chars, i);
                    if !css_ident(chars, i) {
                        return None;
                    }
                    i = next;
                    value?
                }
            };
            if chars.get(i) != Some(&']') {
                return None;
            }
            let hex = format!(
                "Htmx.Css.AttributeIs({}, {})",
                string(&name),
                string(&value)
            );
            Some((hex, i + 1))
        }
        _ => None,
    }
}

/// The name from `start`: letters, digits, `-`, `_`, characters past
/// ASCII and escapes; and where it ends. `None` for a name that is empty
/// or has an escape CSS does not read.
fn ident(chars: &[char], start: usize) -> (Option<String>, usize) {
    let (name, end) = unescape(chars, start, |c| {
        c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii()
    });
    (name.filter(|n| !n.is_empty()), end)
}

/// The characters from `start` that `keep` takes, with escapes read: `\`
/// and one to six hex digits, ending with one optional space, is that code
/// point; `\` and another character is that character. Where it stops;
/// `None` for an escape that names no character.
fn unescape(chars: &[char], start: usize, keep: impl Fn(char) -> bool) -> (Option<String>, usize) {
    let mut out = String::new();
    let mut i = start;
    while let Some(&c) = chars.get(i) {
        if c == '\\' {
            let digits: String = chars[i + 1..]
                .iter()
                .take(6)
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            if digits.is_empty() {
                match chars.get(i + 1) {
                    Some(&next) if next != '\n' => out.push(next),
                    _ => return (None, i),
                }
                i += 2;
                continue;
            }
            let code = u32::from_str_radix(&digits, 16).ok();
            match code.and_then(char::from_u32).filter(|&c| c != '\0') {
                Some(decoded) => out.push(decoded),
                None => return (None, i),
            }
            i += 1 + digits.len();
            if chars.get(i).is_some_and(|c| c.is_whitespace()) {
                i += 1;
            }
        } else if keep(c) {
            out.push(c);
            i += 1;
        } else {
            break;
        }
    }
    (Some(out), i)
}

/// Whether CSS reads the name at `start` as a name: it does not start
/// with a digit, with `-` and a digit, or with `-` alone. An escape is
/// read as it is: `\32 x` is the name `2x`.
fn css_ident(chars: &[char], start: usize) -> bool {
    let at = |i: usize| chars.get(start + i).copied();
    let ends = |c: Option<char>| {
        !c.is_some_and(|c| {
            c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '\\' || !c.is_ascii()
        })
    };
    match (at(0), at(1)) {
        (None, _) => false,
        (Some(c), _) if c.is_ascii_digit() => false,
        (Some('-'), next) if ends(next) => false,
        (Some('-'), Some(c)) => !c.is_ascii_digit(),
        _ => true,
    }
}

/// Whether `name` is a custom element's name as `Htmx.Css.Custom` takes
/// it: a lowercase letter, then lowercase letters, digits and `-`, with a
/// `-` in it.
fn custom_element(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.contains('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_syntax::ast::{Item, ItemKind, PatternKind, TypeBody, Visibility};
    use hex_syntax::SourceFile;
    use std::collections::BTreeSet;

    #[test]
    fn tables_follow_the_library() {
        // T210, T245: the elements and the constructors of a selector are
        // written here a second time, in Rust; they are those of
        // `lib/hex/Html.hex`.
        let path = format!("{}/../../lib/hex/Html.hex", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).expect("the library file");
        let parsed = hex_syntax::parse(&SourceFile::new(&path, text));
        assert!(parsed.diagnostics.is_empty(), "Html.hex does not parse");
        let items = &parsed.module.items;

        let not_elements = [
            "text", "raw", "fragment", "node", "nodes", "toString", "render", "renderTo", "css",
        ];
        let elements: BTreeSet<&str> = items
            .iter()
            .filter(|item| item.visibility == Visibility::Public)
            .filter_map(|item| match &item.kind {
                ItemKind::Let(binding) => match &binding.pattern.kind {
                    PatternKind::Var(name) => Some(name.text.as_str()),
                    _ => None,
                },
                ItemKind::LetDecl { name, .. } => Some(name.text.as_str()),
                _ => None,
            })
            .filter(|name| !not_elements.contains(name))
            .collect();
        assert_eq!(elements, ELEMENTS.iter().copied().collect());

        fn module<'a>(items: &'a [Item], wanted: &str) -> &'a [Item] {
            items
                .iter()
                .find_map(|item| match &item.kind {
                    ItemKind::Module { name, items } if name.text == wanted => Some(&items[..]),
                    _ => None,
                })
                .expect("the module")
        }
        let constructors: BTreeSet<String> = module(module(items, "Css"), "Selector")
            .iter()
            .find_map(|item| match &item.kind {
                ItemKind::Type(types) => types.defs.iter().find_map(|def| match &def.body {
                    TypeBody::Variant(all) if def.name.text == "t" => {
                        Some(all.iter().map(|c| c.name.text.clone()).collect())
                    }
                    _ => None,
                }),
                _ => None,
            })
            .expect("the type `Html.Css.Selector.t`");
        let written: BTreeSet<String> = ELEMENTS
            .iter()
            .map(|e| element_constructor(e))
            .chain(SELECTOR_CONSTRUCTORS.iter().map(|c| c.to_string()))
            .collect();
        assert_eq!(constructors, written);
    }

    #[test]
    fn selectors_read_as_htmx_css() {
        let cases = [
            ("li", "Htmx.Css.Li"),
            ("FORM", "Htmx.Css.Form"),
            ("my-card", "Htmx.Css.Custom(\"my-card\")"),
            (".alert", "Htmx.Css.Class(\"alert\")"),
            ("#main", "Htmx.Css.Id(\"main\")"),
            ("[disabled]", "Htmx.Css.Attribute(\"disabled\")"),
            ("[name=csrf]", "Htmx.Css.AttributeIs(\"name\", \"csrf\")"),
            (
                "[title='a, b']",
                "Htmx.Css.AttributeIs(\"title\", \"a, b\")",
            ),
            (
                "form.search",
                "Htmx.Css.And([Htmx.Css.Form, Htmx.Css.Class(\"search\")])",
            ),
            ("nav a", "Htmx.Css.Descendant(Htmx.Css.Nav, Htmx.Css.A)"),
            ("ul>li", "Htmx.Css.Child(Htmx.Css.Ul, Htmx.Css.Li)"),
            (
                "nav ul > li",
                "Htmx.Css.Child(Htmx.Css.Descendant(Htmx.Css.Nav, Htmx.Css.Ul), Htmx.Css.Li)",
            ),
            (
                ".a, #b",
                "Htmx.Css.Any([Htmx.Css.Class(\"a\"), Htmx.Css.Id(\"b\")])",
            ),
            // The escapes `Htmx.Css` writes, and others CSS reads.
            (".md\\3a flex", "Htmx.Css.Class(\"md:flex\")"),
            (".w-1\\2f 2", "Htmx.Css.Class(\"w-1/2\")"),
            (".\\32xl", "Htmx.Css.Class(\"2xl\")"),
            (".md\\:flex", "Htmx.Css.Class(\"md:flex\")"),
            (".a\\22 b\\5c c", "Htmx.Css.Class(\"a\\\"b\\\\c\")"),
            (
                "[title=\"a\\20in\\20 b\"]",
                "Htmx.Css.AttributeIs(\"title\", \"a in b\")",
            ),
            ("[hx-on\\3a click]", "Htmx.Css.Attribute(\"hx-on:click\")"),
        ];
        for (css, hex) in cases {
            assert_eq!(selector(css).as_deref(), Some(hex), "{css}");
        }
    }

    #[test]
    fn what_htmx_css_cannot_say_is_none() {
        for css in [
            "",
            "a:hover",
            "input:checked",
            "*",
            "a + b",
            "a ~ b",
            "[href^=x]",
            ".2x",
            "svg",
            "card",
            "a >",
            "> a",
            "a,",
            "[a=\"x]",
            ".a..b",
            "é-ü",
            ".a\\",
            ".\\0 x",
            ".-",
            ".-2x",
        ] {
            assert_eq!(selector(css), None, "{css}");
        }
    }

    #[test]
    fn targets_read_as_htmx_target() {
        let cases = [
            ("this", "Htmx.This"),
            ("#list", "Htmx.Id(\"list\")"),
            ("closest li", "Htmx.Closest(Htmx.Css.Li)"),
            ("find .status", "Htmx.Find(Htmx.Css.Class(\"status\"))"),
            ("next  tr", "Htmx.Next(Htmx.Css.Tr)"),
            ("previous h2", "Htmx.Previous(Htmx.Css.H2)"),
            (".alert", "Htmx.Matches(Htmx.Css.Class(\"alert\"))"),
            ("body", "Htmx.Matches(Htmx.Css.Body)"),
            (
                "#a b",
                "Htmx.Matches(Htmx.Css.Descendant(Htmx.Css.Id(\"a\"), Htmx.Css.B))",
            ),
        ];
        for (text, hex) in cases {
            assert_eq!(target(text).as_deref(), Some(hex), "{text}");
        }
        for text in [
            "next",
            "window",
            "closest a, b",
            "findAll li",
            "#1st",
            "global .x",
        ] {
            assert_eq!(target(text), None, "{text}");
        }
    }
}
