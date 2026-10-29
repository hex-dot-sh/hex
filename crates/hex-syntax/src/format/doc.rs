//! The layout documents `hex fmt` builds and how they are printed, after
//! Wadler's "A prettier printer" and Prettier's printer.
//!
//! A [`group`] is printed on one line when it fits in the width, and
//! otherwise with each of its [`line`]s as a new line. Two kinds of group
//! differ in what a forced new line inside them does: a [`group`] then
//! never fits on one line, as for a block of several statements, while a
//! [`hug`] only has to fit up to that new line, so a call can keep a
//! closure whose body spans several lines: `xs->Array.forEach(x => {`.

use std::rc::Rc;

/// The width that lines are kept within (D18). Comments at the end of a
/// line do not count.
pub const WIDTH: usize = 80;

#[derive(Clone, Debug)]
pub struct Doc(Rc<Node>);

impl Doc {
    /// Whether it prints nothing at all, as an empty list of lines.
    pub fn is_empty_concat(&self) -> bool {
        matches!(&self.0.kind, Kind::Concat(docs) if docs.is_empty())
    }
}

#[derive(Debug)]
struct Node {
    kind: Kind,
    /// Printing it surely starts a new line.
    newline: bool,
    /// It holds a [`break_parent`] not yet inside a group.
    breaks: bool,
}

#[derive(Debug)]
enum Kind {
    Text(String),
    /// A space, or nothing when `soft`, on one line; otherwise a new line.
    Line {
        soft: bool,
    },
    /// Always a new line.
    Hard,
    /// Makes the innermost group around it break.
    BreakParent,
    /// Text kept for the end of the line, such as a trailing comment.
    LineSuffix(String),
    Concat(Vec<Doc>),
    /// Indents the new lines inside by two spaces.
    Nest(Doc),
    Group {
        doc: Doc,
        broken: bool,
        /// Counts as broken when the groups around it check whether they
        /// fit, so they fit up to its first line: the last argument of a
        /// call, `f(a, {`.
        expand: bool,
    },
    /// The first when the innermost group breaks, the second when not.
    IfBreak(Doc, Doc),
}

fn node(kind: Kind, newline: bool, breaks: bool) -> Doc {
    Doc(Rc::new(Node {
        kind,
        newline,
        breaks,
    }))
}

pub fn text(text: impl Into<String>) -> Doc {
    let text = text.into();
    // A block comment can span lines.
    let newline = text.contains('\n');
    node(Kind::Text(text), newline, false)
}

pub fn line() -> Doc {
    node(Kind::Line { soft: false }, false, false)
}

pub fn softline() -> Doc {
    node(Kind::Line { soft: true }, false, false)
}

pub fn hard() -> Doc {
    node(Kind::Hard, true, false)
}

pub fn break_parent() -> Doc {
    node(Kind::BreakParent, false, true)
}

pub fn line_suffix(text: impl Into<String>) -> Doc {
    node(Kind::LineSuffix(text.into()), false, false)
}

pub fn concat(docs: Vec<Doc>) -> Doc {
    let newline = docs.iter().any(|d| d.0.newline);
    let breaks = docs.iter().any(|d| d.0.breaks);
    node(Kind::Concat(docs), newline, breaks)
}

pub fn nest(doc: Doc) -> Doc {
    let (newline, breaks) = (doc.0.newline, doc.0.breaks);
    node(Kind::Nest(doc), newline, breaks)
}

/// A group that breaks when anything inside starts a new line.
pub fn group(doc: Doc) -> Doc {
    let broken = doc.0.newline || doc.0.breaks;
    node(
        Kind::Group {
            doc,
            broken,
            expand: false,
        },
        broken,
        false,
    )
}

/// A group that only has to fit up to the first new line inside it.
pub fn hug(doc: Doc) -> Doc {
    let broken = doc.0.breaks;
    let newline = broken || doc.0.newline;
    node(
        Kind::Group {
            doc,
            broken,
            expand: false,
        },
        newline,
        false,
    )
}

/// `doc`, with its last group marked to expand (see [`Kind::Group`]).
pub fn expand(doc: Doc) -> Doc {
    match &doc.0.kind {
        Kind::Group {
            doc: inner, broken, ..
        } => node(
            Kind::Group {
                doc: inner.clone(),
                broken: *broken,
                expand: true,
            },
            doc.0.newline,
            doc.0.breaks,
        ),
        Kind::Concat(docs) if !docs.is_empty() => {
            let mut docs = docs.clone();
            let last = docs.pop().expect("not empty");
            docs.push(expand(last));
            concat(docs)
        }
        _ => doc,
    }
}

pub fn if_break(broken: Doc, flat: Doc) -> Doc {
    let newline = broken.0.newline && flat.0.newline;
    let breaks = broken.0.breaks || flat.0.breaks;
    node(Kind::IfBreak(broken, flat), newline, breaks)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Flat,
    Break,
}

/// `doc` as text, within [`WIDTH`] where it can be.
pub fn render(doc: &Doc, width: usize) -> String {
    let mut out = String::new();
    let mut column = 0usize;
    let mut suffixes: Vec<String> = Vec::new();
    let mut stack: Vec<(usize, Mode, Doc)> = vec![(0, Mode::Break, doc.clone())];
    let newline = |out: &mut String, column: &mut usize, suffixes: &mut Vec<String>, indent| {
        for suffix in suffixes.drain(..) {
            out.push_str(&suffix);
        }
        let trimmed = out.trim_end_matches(' ').len();
        out.truncate(trimmed);
        out.push('\n');
        out.push_str(&" ".repeat(indent));
        *column = indent;
    };
    while let Some((indent, mode, doc)) = stack.pop() {
        match &doc.0.kind {
            Kind::Text(s) => {
                out.push_str(s);
                column = match s.rfind('\n') {
                    Some(i) => s[i + 1..].chars().count(),
                    None => column + s.chars().count(),
                };
            }
            Kind::Line { soft } => match mode {
                Mode::Flat if *soft => {}
                Mode::Flat => {
                    out.push(' ');
                    column += 1;
                }
                Mode::Break => newline(&mut out, &mut column, &mut suffixes, indent),
            },
            Kind::Hard => newline(&mut out, &mut column, &mut suffixes, indent),
            Kind::BreakParent => {}
            Kind::LineSuffix(s) => suffixes.push(s.clone()),
            Kind::Concat(docs) => {
                for d in docs.iter().rev() {
                    stack.push((indent, mode, d.clone()));
                }
            }
            Kind::Nest(d) => stack.push((indent + 2, mode, d.clone())),
            Kind::Group {
                doc,
                broken,
                expand,
            } => {
                // A group that expands was taken as broken by the groups
                // around it, so it checks for itself whether it fits.
                let mode = if *broken {
                    Mode::Break
                } else if (mode == Mode::Flat && !*expand)
                    || fits(doc, &stack, width.saturating_sub(column) as isize)
                {
                    Mode::Flat
                } else {
                    Mode::Break
                };
                stack.push((indent, mode, doc.clone()));
            }
            Kind::IfBreak(broken, flat) => {
                let d = if mode == Mode::Break { broken } else { flat };
                stack.push((indent, mode, d.clone()));
            }
        }
    }
    for suffix in suffixes {
        out.push_str(&suffix);
    }
    let trimmed = out.trim_end().len();
    out.truncate(trimmed);
    out.push('\n');
    out
}

/// Whether `doc`, on one line, and what follows it up to the next new line
/// fit in `room` columns.
fn fits(doc: &Doc, rest: &[(usize, Mode, Doc)], mut room: isize) -> bool {
    let mut todo: Vec<(Mode, Doc)> = vec![(Mode::Flat, doc.clone())];
    let mut next = rest.len();
    loop {
        let (mode, doc) = match todo.pop() {
            Some(item) => item,
            None if next == 0 => return true,
            None => {
                next -= 1;
                (rest[next].1, rest[next].2.clone())
            }
        };
        match &doc.0.kind {
            Kind::Text(s) => {
                let first = s.split('\n').next().unwrap_or("");
                room -= first.chars().count() as isize;
                if room < 0 {
                    return false;
                }
                if s.contains('\n') {
                    return true;
                }
            }
            Kind::Line { soft } => match mode {
                Mode::Break => return true,
                Mode::Flat if !soft => room -= 1,
                Mode::Flat => {}
            },
            Kind::Hard => return true,
            Kind::BreakParent | Kind::LineSuffix(_) => {}
            Kind::Concat(docs) => {
                for d in docs.iter().rev() {
                    todo.push((mode, d.clone()));
                }
            }
            Kind::Nest(d) => todo.push((mode, d.clone())),
            Kind::Group {
                doc,
                broken,
                expand,
            } => {
                let mode = if *broken || *expand {
                    Mode::Break
                } else {
                    mode
                };
                todo.push((mode, doc.clone()));
            }
            Kind::IfBreak(broken, flat) => {
                let d = if mode == Mode::Break { broken } else { flat };
                todo.push((mode, d.clone()));
            }
        }
        if room < 0 {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Doc {
        let mut parts = vec![text("["), softline()];
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                parts.push(text(","));
                parts.push(line());
            }
            parts.push(text(*item));
        }
        parts.push(if_break(text(","), text("")));
        let inner = nest(concat(parts));
        hug(concat(vec![inner, softline(), text("]")]))
    }

    #[test]
    fn groups_break_only_when_they_do_not_fit() {
        assert_eq!(render(&list(&["a", "b"]), 10), "[a, b]\n");
        assert_eq!(
            render(&list(&["aaaa", "bbbb"]), 10),
            "[\n  aaaa,\n  bbbb,\n]\n"
        );
    }

    #[test]
    fn a_hug_fits_up_to_its_first_new_line() {
        let body = concat(vec![
            text("x => {"),
            nest(concat(vec![hard(), text("a")])),
            hard(),
            text("}"),
        ]);
        let call = hug(concat(vec![text("f("), body.clone(), text(")")]));
        assert_eq!(render(&call, 10), "f(x => {\n  a\n})\n");
        let strict = group(concat(vec![text("f("), body, text(")")]));
        assert!(strict.0.newline);
    }

    #[test]
    fn trailing_comments_wait_for_the_end_of_the_line() {
        let doc = concat(vec![text("a"), line_suffix("  // c"), hard(), text("b")]);
        assert_eq!(render(&doc, 80), "a  // c\nb\n");
    }
}
