//! Diagnostics (errors and warnings) and their plain-text rendering.

use std::fmt::Write;

use crate::source::{SourceFile, Span};

/// How many columns a tab takes when a source line is rendered.
const TAB_WIDTH: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// A span with a short message shown under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

/// An error or warning about one source file.
///
/// The primary label marks where the problem is (`^^^`); secondary labels
/// point at related code (`---`); `help` suggests a fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub primary: Label,
    pub secondary: Vec<Label>,
    pub help: Option<String>,
    /// Changes that certainly fix the problem, for an editor's quick fix
    /// (T115). Most diagnostics have none: their help needs a decision.
    /// Behind one pointer, so a diagnostic stays small in a `Result`.
    fixes: Option<Box<Fixes>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Fixes(Vec<Fix>);

/// One quick fix: what it is called and the text it writes over spans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub title: String,
    pub edits: Vec<(Span, String)>,
}

impl Diagnostic {
    pub fn new(severity: Severity, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic {
            severity,
            message: message.into(),
            primary: Label {
                span,
                message: String::new(),
            },
            secondary: Vec::new(),
            help: None,
            fixes: None,
        }
    }

    pub fn error(message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::new(Severity::Error, message, span)
    }

    pub fn warning(message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::new(Severity::Warning, message, span)
    }

    /// Sets the message under the primary span.
    pub fn with_label(mut self, message: impl Into<String>) -> Diagnostic {
        self.primary.message = message.into();
        self
    }

    pub fn with_secondary(mut self, span: Span, message: impl Into<String>) -> Diagnostic {
        self.secondary.push(Label {
            span,
            message: message.into(),
        });
        self
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Diagnostic {
        self.help = Some(help.into());
        self
    }

    /// Adds a quick fix that writes `text` over each span.
    pub fn with_fix(mut self, title: impl Into<String>, edits: Vec<(Span, String)>) -> Diagnostic {
        self.fixes.get_or_insert_with(Box::default).0.push(Fix {
            title: title.into(),
            edits,
        });
        self
    }

    /// The quick fixes ([`Diagnostic::with_fix`]).
    pub fn fixes(&self) -> &[Fix] {
        self.fixes.as_ref().map_or(&[], |fixes| fixes.0.as_slice())
    }

    /// Renders the diagnostic as plain text, for example:
    ///
    /// ```text
    /// error: unknown name `nmae`
    ///  --> main.hex:3:15
    ///   |
    /// 3 | Console.log(nmae)
    ///   |             ^^^^ not found in this scope
    ///   |
    ///   = help: did you mean `name`?
    /// ```
    ///
    /// A label is drawn on the line where its span starts. A span that runs
    /// over several lines is underlined to the end of its first line.
    pub fn render(&self, file: &SourceFile) -> String {
        self.render_files(&[file])
    }

    /// Renders a diagnostic whose labels may be in several files of one
    /// program. The primary label's file comes first; labels in each other
    /// file follow under a `:::` line that names it.
    pub fn render_files(&self, files: &[&SourceFile]) -> String {
        let file_of = |span: Span| {
            files
                .iter()
                .copied()
                .find(|file| file.contains(span.start))
                .unwrap_or(files[0])
        };
        let mut groups: Vec<(&SourceFile, Vec<(&Label, char)>)> =
            vec![(file_of(self.primary.span), vec![(&self.primary, '^')])];
        for label in &self.secondary {
            let file = file_of(label.span);
            match groups.iter_mut().find(|(f, _)| std::ptr::eq(*f, file)) {
                Some((_, labels)) => labels.push((label, '-')),
                None => groups.push((file, vec![(label, '-')])),
            }
        }
        for (_, labels) in &mut groups {
            labels.sort_by_key(|(label, _)| label.span.start);
        }

        let last_line = groups
            .iter()
            .flat_map(|(file, labels)| labels.iter().map(|(l, _)| file.line_col(l.span.start).line))
            .max()
            .unwrap_or(1);
        let gutter = last_line.to_string().len();
        let pad = " ".repeat(gutter);

        let mut out = String::new();
        let (file, _) = groups[0];
        let start = file.line_col(self.primary.span.start);
        let _ = writeln!(out, "{}: {}", self.severity.as_str(), self.message);
        let _ = writeln!(out, "{pad}--> {}:{}:{}", file.name(), start.line, start.col);
        let _ = writeln!(out, "{pad} |");
        for (index, (file, labels)) in groups.iter().enumerate() {
            if index > 0 {
                let start = file.line_col(labels[0].0.span.start);
                let _ = writeln!(out, "{pad}::: {}:{}:{}", file.name(), start.line, start.col);
                let _ = writeln!(out, "{pad} |");
            }
            snippet(&mut out, file, labels, gutter);
        }

        if let Some(help) = &self.help {
            let _ = writeln!(out, "{pad} |");
            let _ = writeln!(out, "{pad} = help: {help}");
        }
        out
    }

    /// Moves every span by `base`, for a file that does not start at 0.
    pub(crate) fn shift(&mut self, base: u32) {
        for label in std::iter::once(&mut self.primary).chain(&mut self.secondary) {
            label.span = Span::new(label.span.start + base, label.span.end + base);
        }
    }
}

/// The lines of `file` that `labels` are on, each followed by its labels.
fn snippet(out: &mut String, file: &SourceFile, labels: &[(&Label, char)], gutter: usize) {
    let pad = " ".repeat(gutter);
    let mut lines: Vec<u32> = labels
        .iter()
        .map(|(label, _)| file.line_col(label.span.start).line)
        .collect();
    lines.dedup();

    let mut previous: Option<u32> = None;
    for &line in &lines {
        if previous.is_some_and(|previous| line > previous + 1) {
            let _ = writeln!(out, "...");
        }
        previous = Some(line);

        let line_span = file.line_span(line);
        let text = file.line_text(line);
        let shown = format!("{line:>gutter$} | {}", expand_tabs(text));
        let _ = writeln!(out, "{}", shown.trim_end());

        for (label, marker) in labels {
            if file.line_col(label.span.start).line != line {
                continue;
            }
            // A span may start on the line ending; draw it just past the text.
            let start =
                (label.span.start.clamp(line_span.start, line_span.end) - line_span.start) as usize;
            let end =
                (label.span.end.clamp(line_span.start, line_span.end) - line_span.start) as usize;
            let indent = display_width(&text[..start]);
            let width = display_width(&text[start..end.max(start)]).max(1);
            let mut row = format!(
                "{pad} | {}{}",
                " ".repeat(indent),
                marker.to_string().repeat(width)
            );
            if !label.message.is_empty() {
                row.push(' ');
                row.push_str(&label.message);
            }
            let _ = writeln!(out, "{row}");
        }
    }
}

fn display_width(text: &str) -> usize {
    text.chars()
        .map(|c| if c == '\t' { TAB_WIDTH } else { 1 })
        .sum()
}

fn expand_tabs(text: &str) -> String {
    text.replace('\t', &" ".repeat(TAB_WIDTH))
}
