//! `Markdown` for `hex/markdown` (stdlib §6, DOC3, D192, D212): CommonMark
//! with GitHub's tables, strikethrough, task lists and footnotes, read by
//! `pulldown-cmark`.
//!
//! A document crosses the boundary flat, as `Toml` does: one [`Step`] per
//! block or inline in the order of the text. A container (a paragraph, a
//! list, a link, ...) is its opening step, then its children, then
//! [`Step::End`]; a leaf (text, a code block, an image, ...) is one step.
//! `lib/hex/Markdown.hex` folds the steps into `Markdown.t` with a stack of
//! its own, so neither side recurses on the depth of the document, which
//! runs on a task's stack of 1 MB.
//!
//! What `pulldown-cmark`'s events leave to its HTML writer is done here,
//! so the Hex side only builds: adjacent text is one `Text`; the text of a
//! code block or an HTML block is one string; an image's description is
//! its plain `alt`; the text of an item of a tight list, which comes
//! without a paragraph, is put in one (stdlib §6: "an item's text is a
//! `Paragraph` either way"); a list says whether it is tight; an item says
//! whether it is a task, and whether it is checked; and each heading has
//! its GitHub id, unique within the text (D212 (g)).
//!
//! The functions are written with `hex-ffi`: `markdown_parse` is the
//! symbol `hex_export_hex_runtime_markdownParse`. A program that does not
//! name `Markdown` calls none of them, and the linker leaves the crate out.

use std::collections::{HashMap, HashSet};

use hex_ffi::{export, variant};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

/// One step of a document, as described in the module comment. Every
/// case has a payload, the unused ones `0`, and a bool crosses as `1` or
/// `0`. The cases are those of `step` in `lib/hex/Markdown.hex`, in the
/// same order.
#[variant]
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Opens a `Paragraph`.
    Para(i64),
    /// Opens a `Heading`: its level, 1 to 6, and its id.
    Head(i64, String),
    /// Opens a `BlockQuote`.
    Quote(i64),
    /// Opens a `List`: the number of its first item, or `-1` for a bullet
    /// list, and whether it is tight.
    Items(i64, i64),
    /// Opens an item of a list: `-1` when it is no task, `0` for `[ ]` and
    /// `1` for `[x]`.
    Entry(i64),
    /// A `CodeBlock`: its language (`""` for none), its info string and
    /// its text.
    Fence(String, String, String),
    /// Opens a `Table`, with the alignment of each column: `0` for none,
    /// then `1`, `2` and `3` for left, center and right.
    Grid(Vec<i64>),
    /// Opens a row of a table, `1` for the header row.
    TableRow(i64),
    /// Opens a cell of a row.
    TableCell(i64),
    /// Opens a `FootnoteDefinition`, with its label.
    Note(String),
    /// An `HtmlBlock`.
    Raw(String),
    /// A `Rule`.
    Line(i64),
    /// A `Text`.
    Plain(String),
    /// A `Code` span.
    Span(String),
    /// Opens an `Emphasis`.
    Em(i64),
    /// Opens a `Strong`.
    Bold(i64),
    /// Opens a `Strikethrough`.
    Strike(i64),
    /// Opens a `Link`: its destination and its title (`""` for none).
    Anchor(String, String),
    /// An `Image`: its destination, its title (`""` for none) and its alt.
    Picture(String, String, String),
    /// A `FootnoteReference`, with its label.
    NoteRef(String),
    /// An `InlineHtml`.
    Tag(String),
    /// A `SoftBreak`.
    Soft(i64),
    /// A `HardBreak`.
    Hard(i64),
    /// Closes the container opened last.
    End(i64),
}

/// The dialect of D192 and stdlib §6: CommonMark, and GitHub's tables,
/// strikethrough, task lists and footnotes.
fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
}

/// Reads `text` as Markdown: the steps of its blocks. Every text is
/// Markdown, so this cannot fail.
#[export]
pub fn markdown_parse(text: &str) -> Vec<Step> {
    steps(text)
}

/// The GitHub id of a heading whose text is `text`, as `github-slugger`
/// gives it.
#[export]
pub fn markdown_slug(text: &str) -> String {
    slug(text)
}

/// The id GitHub gives a heading with this text: lower case, every
/// character that is not a letter, a digit, a space, `-` or `_` dropped,
/// and each space a `-`.
pub fn slug(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        if c == ' ' {
            out.push('-');
        } else if c.is_alphanumeric() || c == '-' || c == '_' {
            out.push(c);
        }
    }
    out
}

/// Unique ids, in the order of the headings, as `github-slugger`'s
/// `BananaSlug` gives them: a slug taken before gets `-1`, then `-2`,
/// skipping any id already taken.
#[derive(Default)]
struct Slugger {
    taken: HashSet<String>,
    count: HashMap<String, u64>,
}

impl Slugger {
    fn next(&mut self, text: &str) -> String {
        let base = slug(text);
        let mut id = base.clone();
        while self.taken.contains(&id) {
            let n = self.count.entry(base.clone()).or_insert(0);
            *n += 1;
            id = format!("{base}-{n}");
        }
        self.taken.insert(id.clone());
        id
    }
}

/// What the first pass learns about a container, at the index of the
/// event that opens it. (Plain arrays, not hash maps: a map of the
/// runtime's would share code with others, which then grows programs that
/// do not name `Markdown`.)
#[derive(Clone, Default)]
struct Fact {
    /// A list with an item that holds a paragraph itself: a loose list
    /// (pulldown-cmark leaves out the paragraphs of a tight one).
    loose: bool,
    /// An item with a task marker: whether it is checked.
    checked: Option<bool>,
    /// A heading: its id.
    id: String,
}

fn facts(events: &[Event]) -> Vec<Fact> {
    let mut facts = vec![Fact::default(); events.len()];
    let mut slugger = Slugger::default();
    let mut open: Vec<usize> = Vec::new();
    // The heading being read, and its text so far.
    let mut heading: Option<(usize, String)> = None;
    for (i, event) in events.iter().enumerate() {
        match event {
            Event::Start(tag) => {
                if matches!(tag, Tag::Paragraph) {
                    if let [.., list, item] = open[..] {
                        if matches!(events[item], Event::Start(Tag::Item)) {
                            facts[list].loose = true;
                        }
                    }
                }
                if matches!(tag, Tag::Heading { .. }) {
                    heading = Some((i, String::new()));
                }
                open.push(i);
            }
            Event::End(end) => {
                open.pop();
                if matches!(end, TagEnd::Heading(_)) {
                    if let Some((at, text)) = heading.take() {
                        facts[at].id = slugger.next(&text);
                    }
                }
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some((_, words)) = heading.as_mut() {
                    words.push_str(text);
                }
            }
            Event::TaskListMarker(checked) => {
                let item = open
                    .iter()
                    .rev()
                    .find(|&&at| matches!(events[at], Event::Start(Tag::Item)));
                if let Some(&at) = item {
                    facts[at].checked.get_or_insert(*checked);
                }
            }
            _ => {}
        }
    }
    facts
}

/// The most containers of blocks inside one another, and the most of a
/// paragraph's text, as markdown-it has it: a page of `>` would else make a
/// document that no function can go through, as one calls itself for each
/// level.
const DEEPEST: usize = 100;

/// `events` without the containers deeper than [`DEEPEST`]: what is in them
/// belongs to the last one that is not. A list and its items go together,
/// as neither is something without the other.
fn flatter(events: Vec<Event>) -> Vec<Event> {
    /// An open container.
    enum Open {
        Blocks,
        Text,
        /// It does not stay.
        Gone,
        /// It is always kept: a paragraph, a table.
        Other,
    }
    let mut open: Vec<Open> = Vec::new();
    let mut out = Vec::with_capacity(events.len());
    let (mut blocks, mut texts, mut gone) = (0, 0, 0);
    for event in events {
        match &event {
            Event::Start(tag) => {
                let (kind, stays, deep) = match tag {
                    Tag::BlockQuote(_) | Tag::FootnoteDefinition(_) => {
                        (Open::Blocks, blocks < DEEPEST, &mut blocks)
                    }
                    Tag::List(_) => (Open::Blocks, blocks + 1 < DEEPEST, &mut blocks),
                    Tag::Item => {
                        let list = matches!(open.last(), Some(Open::Blocks));
                        (Open::Blocks, list, &mut blocks)
                    }
                    Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } => {
                        (Open::Text, texts < DEEPEST, &mut texts)
                    }
                    _ => (Open::Other, true, &mut 0),
                };
                if !stays {
                    gone += 1;
                    open.push(Open::Gone);
                    continue;
                }
                *deep += 1;
                open.push(kind);
            }
            Event::End(_) => match open.pop() {
                Some(Open::Blocks) => blocks -= 1,
                Some(Open::Text) => texts -= 1,
                Some(Open::Gone) => {
                    gone -= 1;
                    continue;
                }
                Some(Open::Other) | None => {}
            },
            // Of an item that is none any more.
            Event::TaskListMarker(_) if gone > 0 => continue,
            _ => {}
        }
        out.push(event);
    }
    out
}

/// What an open container of the second pass is.
struct Frame {
    /// An item of a tight list, or another container of blocks: text that
    /// is in it without a paragraph gets one here.
    of_blocks: bool,
    /// The paragraph given to such text is open.
    para: bool,
    /// A container of no case of `Markdown.t` (none with these options):
    /// its children go to its parent, and its end is not written.
    hidden: bool,
}

impl Frame {
    fn new() -> Frame {
        Frame {
            of_blocks: false,
            para: false,
            hidden: false,
        }
    }
}

/// The steps, with adjacent text joined.
struct Out {
    steps: Vec<Step>,
    text: String,
    has_text: bool,
}

impl Out {
    fn push(&mut self, step: Step) {
        self.flush();
        self.steps.push(step);
    }

    fn text(&mut self, text: &str) {
        self.text.push_str(text);
        self.has_text = true;
    }

    fn flush(&mut self) {
        if self.has_text {
            self.steps.push(Step::Plain(std::mem::take(&mut self.text)));
            self.has_text = false;
        }
    }
}

/// Whether `event` belongs inside a paragraph.
fn is_inline(event: &Event) -> bool {
    match event {
        Event::Start(tag) => matches!(
            tag,
            Tag::Emphasis
                | Tag::Strong
                | Tag::Strikethrough
                | Tag::Superscript
                | Tag::Subscript
                | Tag::Link { .. }
                | Tag::Image { .. }
        ),
        Event::End(_) | Event::Rule | Event::TaskListMarker(_) => false,
        Event::Html(_) | Event::DisplayMath(_) => false,
        Event::Text(_)
        | Event::Code(_)
        | Event::InlineMath(_)
        | Event::InlineHtml(_)
        | Event::FootnoteReference(_)
        | Event::SoftBreak
        | Event::HardBreak => true,
    }
}

fn steps(text: &str) -> Vec<Step> {
    let events = flatter(Parser::new_ext(text, options()).collect());
    let mut facts = facts(&events);
    let mut out = Out {
        steps: Vec::with_capacity(events.len()),
        text: String::new(),
        has_text: false,
    };
    let mut frames: Vec<Frame> = Vec::new();
    let mut i = 0;
    while i < events.len() {
        let event = &events[i];
        // The text of an item of a tight list goes in a paragraph, which
        // ends where a block or the item does. A task marker stays out.
        if let Some(top) = frames.last_mut() {
            if top.of_blocks && !matches!(event, Event::TaskListMarker(_)) {
                let inline = is_inline(event);
                if inline && !top.para {
                    top.para = true;
                    out.push(Step::Para(0));
                } else if !inline && top.para {
                    top.para = false;
                    out.push(Step::End(0));
                }
            }
        }
        match event {
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                // Its description is the plain text up to its end, images
                // inside it included, as pulldown-cmark's and cmark's HTML
                // writers give it: the text of code spans and tags too,
                // and a space for a line break.
                let mut alt = String::new();
                let mut depth = 0;
                i += 1;
                while i < events.len() {
                    match &events[i] {
                        Event::Start(_) => depth += 1,
                        Event::End(_) if depth == 0 => break,
                        Event::End(_) => depth -= 1,
                        Event::Text(t) | Event::Code(t) | Event::InlineHtml(t) => alt.push_str(t),
                        Event::SoftBreak | Event::HardBreak => alt.push(' '),
                        _ => {}
                    }
                    i += 1;
                }
                out.push(Step::Picture(dest_url.to_string(), title.to_string(), alt));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let info = match kind {
                    CodeBlockKind::Fenced(info) => info.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let lang = info.split_whitespace().next().unwrap_or("").to_string();
                let code = inner_text(&events, &mut i);
                out.push(Step::Fence(lang, info, code));
            }
            Event::Start(Tag::HtmlBlock) => {
                let html = inner_text(&events, &mut i);
                out.push(Step::Raw(html));
            }
            Event::Start(tag) => {
                let mut frame = Frame::new();
                let step = match tag {
                    Tag::Paragraph => Some(Step::Para(0)),
                    Tag::Heading { level, .. } => {
                        let id = std::mem::take(&mut facts[i].id);
                        Some(Step::Head(*level as i64, id))
                    }
                    Tag::BlockQuote(_) => {
                        frame.of_blocks = true;
                        Some(Step::Quote(0))
                    }
                    Tag::List(start) => {
                        let tight = !facts[i].loose;
                        let start = start.map_or(-1, |n| n.min(i64::MAX as u64) as i64);
                        Some(Step::Items(start, tight as i64))
                    }
                    Tag::Item => {
                        frame.of_blocks = true;
                        let checked = facts[i].checked.map_or(-1, |c| c as i64);
                        Some(Step::Entry(checked))
                    }
                    Tag::Table(aligns) => Some(Step::Grid(
                        aligns
                            .iter()
                            .map(|a| match a {
                                Alignment::None => 0,
                                Alignment::Left => 1,
                                Alignment::Center => 2,
                                Alignment::Right => 3,
                            })
                            .collect(),
                    )),
                    Tag::TableHead => Some(Step::TableRow(1)),
                    Tag::TableRow => Some(Step::TableRow(0)),
                    Tag::TableCell => Some(Step::TableCell(0)),
                    Tag::FootnoteDefinition(label) => {
                        frame.of_blocks = true;
                        Some(Step::Note(label.to_string()))
                    }
                    Tag::Emphasis => Some(Step::Em(0)),
                    Tag::Strong => Some(Step::Bold(0)),
                    Tag::Strikethrough => Some(Step::Strike(0)),
                    Tag::Link {
                        link_type,
                        dest_url,
                        title,
                        ..
                    } => {
                        let url = if *link_type == LinkType::Email {
                            format!("mailto:{dest_url}")
                        } else {
                            dest_url.to_string()
                        };
                        Some(Step::Anchor(url, title.to_string()))
                    }
                    // None of these is read with `options()`.
                    _ => None,
                };
                match step {
                    Some(step) => out.push(step),
                    None => frame.hidden = true,
                }
                frames.push(frame);
            }
            Event::End(_) => {
                if let Some(frame) = frames.pop() {
                    if !frame.hidden {
                        out.push(Step::End(0));
                    }
                }
            }
            Event::Text(t) => out.text(t),
            Event::Code(t) => out.push(Step::Span(t.to_string())),
            Event::InlineHtml(html) | Event::Html(html) => out.push(Step::Tag(html.to_string())),
            Event::FootnoteReference(label) => out.push(Step::NoteRef(label.to_string())),
            Event::SoftBreak => out.push(Step::Soft(0)),
            Event::HardBreak => out.push(Step::Hard(0)),
            Event::Rule => out.push(Step::Line(0)),
            // Read by `facts`.
            Event::TaskListMarker(_) => {}
            // Not read with `options()`; kept as text.
            Event::InlineMath(t) | Event::DisplayMath(t) => out.text(t),
        }
        i += 1;
    }
    out.flush();
    out.steps
}

/// The text inside the block that `events[*i]` opens, up to its end, where
/// `*i` is left.
fn inner_text(events: &[Event], i: &mut usize) -> String {
    let mut text = String::new();
    *i += 1;
    while *i < events.len() {
        match &events[*i] {
            Event::End(_) => break,
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => text.push_str(t),
            _ => {}
        }
        *i += 1;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use Step::*;

    fn p(s: &str) -> Step {
        Plain(s.to_string())
    }

    #[test]
    fn adjacent_text_is_one_and_escapes_are_decoded() {
        assert_eq!(steps("a &amp; \\* b"), vec![Para(0), p("a & * b"), End(0)]);
    }

    #[test]
    fn containers_nest_a_hundred_deep_at_most() {
        // Attack round 23: 5,000 `>` made a document that `toHtml` could
        // not go through. What is deeper belongs to the hundredth.
        let of =
            |step: &dyn Fn(&Step) -> bool, all: &[Step]| all.iter().filter(|s| step(s)).count();
        let ends = |all: &[Step]| of(&|s| matches!(s, End(_)), all);
        let quotes = steps(&format!("{}a *b*\n", "> ".repeat(5000)));
        assert_eq!(of(&|s| matches!(s, Quote(_)), &quotes), DEEPEST);
        assert_eq!(
            quotes[DEEPEST..DEEPEST + 6],
            [Para(0), p("a "), Em(0), p("b"), End(0), End(0)]
        );
        assert_eq!(ends(&quotes), DEEPEST + 2);
        // Lists: 50 of them with an item each, then the text of the others,
        // which had no paragraph in a tight item.
        let lists = steps(&format!("{}[x] a\n\nend\n", "- ".repeat(3000)));
        assert_eq!(of(&|s| matches!(s, Items(..)), &lists), DEEPEST / 2);
        assert_eq!(of(&|s| matches!(s, Entry(-1)), &lists), DEEPEST / 2);
        assert_eq!(lists[DEEPEST..DEEPEST + 3], [Para(0), p("a"), End(0)]);
        assert_eq!(lists[lists.len() - 3..], [Para(0), p("end"), End(0)]);
        assert_eq!(ends(&lists), DEEPEST + 2);
        // The hundredth container is never a list, which would be one
        // without items, and lose their text (attack round 24).
        for quotes in 97..=101 {
            let list = steps(&format!("{}- a\n", "> ".repeat(quotes)));
            let kept = usize::from(quotes + 2 <= DEEPEST);
            assert_eq!(of(&|s| matches!(s, Items(..)), &list), kept);
            assert_eq!(of(&|s| matches!(s, Entry(-1)), &list), kept);
            assert_eq!(of(&|s| *s == p("a"), &list), 1, "{quotes}");
        }
        // Emphasis, in a paragraph.
        let bold = steps(&format!(
            "{}a{}\n",
            "**b ".repeat(2000),
            " b**".repeat(2000)
        ));
        assert_eq!(of(&|s| matches!(s, Bold(_)), &bold), DEEPEST);
        assert_eq!(ends(&bold), of(&|s| matches!(s, Bold(_) | Para(_)), &bold));
    }

    #[test]
    fn a_tight_item_has_its_text_in_a_paragraph() {
        assert_eq!(
            steps("- a\n  ```\n  x\n  ```\n  b\n- [x] c\n"),
            vec![
                Items(-1, 1),
                Entry(-1),
                Para(0),
                p("a"),
                End(0),
                Fence(String::new(), String::new(), "x\n".to_string()),
                Para(0),
                p("b"),
                End(0),
                End(0),
                Entry(1),
                Para(0),
                p("c"),
                End(0),
                End(0),
                End(0),
            ]
        );
    }

    #[test]
    fn a_loose_list_keeps_its_paragraphs() {
        assert_eq!(
            steps("3. [ ] a\n\n4. b\n"),
            vec![
                Items(3, 0),
                Entry(0),
                Para(0),
                p("a"),
                End(0),
                End(0),
                Entry(-1),
                Para(0),
                p("b"),
                End(0),
                End(0),
                End(0),
            ]
        );
    }

    #[test]
    fn an_image_is_one_step_with_its_plain_alt() {
        assert_eq!(
            steps("![a *b* `c` ![d](e)\n<i>x</i>](f \"t\")"),
            vec![
                Para(0),
                Picture("f".into(), "t".into(), "a b c d <i>x</i>".into()),
                End(0),
            ]
        );
    }

    #[test]
    fn an_email_autolink_gets_mailto() {
        assert_eq!(
            steps("<ana@hex.sh>"),
            vec![
                Para(0),
                Anchor("mailto:ana@hex.sh".into(), String::new()),
                p("ana@hex.sh"),
                End(0),
                End(0),
            ]
        );
    }

    #[test]
    fn heading_ids_are_unique_as_github_gives_them() {
        let ids: Vec<String> = steps("# A\n# a\n# A-1\n# A\n## `x` *y*\n")
            .into_iter()
            .filter_map(|s| match s {
                Head(_, id) => Some(id),
                _ => None,
            })
            .collect();
        assert_eq!(ids, ["a", "a-1", "a-1-1", "a-2", "x-y"]);
    }

    #[test]
    fn slug_is_github_slugger() {
        assert_eq!(
            slug("6. Data, security and tooling"),
            "6-data-security-and-tooling"
        );
        assert_eq!(slug("Ünïcode  Ω_x-y!"), "ünïcode--ω_x-y");
        assert_eq!(slug("`Markdown.t`"), "markdownt");
    }

    #[test]
    fn deep_nesting_does_not_grow_the_stack() {
        // A task's stack is 1 MB; this one is smaller.
        let deep = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let quotes = ">".repeat(50_000) + " x";
                let lists = (0..5_000)
                    .map(|n| " ".repeat(n * 2) + "- x\n")
                    .collect::<String>();
                let stars = "*".repeat(50_000) + "x" + &"*".repeat(50_000);
                let links = "[".repeat(50_000) + "x" + &"](y)".repeat(50_000);
                [quotes, lists, stars, links].map(|t| steps(&t).len())
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(deep.iter().all(|&n| n > 0), "{deep:?}");
    }
}
