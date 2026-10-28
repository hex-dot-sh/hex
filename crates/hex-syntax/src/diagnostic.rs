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
        let mut labels: Vec<(&Label, char)> = std::iter::once((&self.primary, '^'))
            .chain(self.secondary.iter().map(|label| (label, '-')))
            .collect();
        labels.sort_by_key(|(label, _)| label.span.start);

        let mut lines: Vec<u32> = labels
            .iter()
            .map(|(label, _)| file.line_col(label.span.start).line)
            .collect();
        lines.dedup();
        let gutter = lines.last().map_or(1, |line| line.to_string().len());
        let pad = " ".repeat(gutter);

        let mut out = String::new();
        let start = file.line_col(self.primary.span.start);
        let _ = writeln!(out, "{}: {}", self.severity.as_str(), self.message);
        let _ = writeln!(out, "{pad}--> {}:{}:{}", file.name(), start.line, start.col);
        let _ = writeln!(out, "{pad} |");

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

            for (label, marker) in &labels {
                if file.line_col(label.span.start).line != line {
                    continue;
                }
                // A span may start on the line ending; draw it just past the text.
                let start = (label.span.start.min(line_span.end) - line_span.start) as usize;
                let end = (label.span.end.min(line_span.end) - line_span.start) as usize;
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

        if let Some(help) = &self.help {
            let _ = writeln!(out, "{pad} |");
            let _ = writeln!(out, "{pad} = help: {help}");
        }
        out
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
