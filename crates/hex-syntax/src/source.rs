//! Source files and byte spans.

use std::fmt;

/// A half-open byte range `start..end` into a [`SourceFile`]. Offsets
/// include the file's base (see [`SourceFile::with_base`]), so spans from
/// different files of one program never collide.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: u32, end: u32) -> Span {
        debug_assert!(start <= end, "span start {start} is after end {end}");
        Span { start, end }
    }

    /// An empty span at `offset`, for example the end of the file.
    pub fn empty(offset: u32) -> Span {
        Span::new(offset, offset)
    }

    pub fn len(self) -> u32 {
        self.end - self.start
    }

    pub fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// The smallest span that covers both `self` and `other`.
    pub fn to(self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.start, self.end)
    }
}

/// A 1-based line and column. The column counts characters, not bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineCol {
    pub line: u32,
    pub col: u32,
}

/// The text of one source file, with an index of where each line starts.
#[derive(Clone, Debug)]
pub struct SourceFile {
    name: String,
    text: String,
    /// The offset of the first byte, which every span in this file adds.
    base: u32,
    line_starts: Vec<u32>,
}

impl SourceFile {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> SourceFile {
        SourceFile::with_base(name, text, 0)
    }

    /// A file whose offsets start at `base`, for the second and later files
    /// of a program.
    pub fn with_base(name: impl Into<String>, text: impl Into<String>, base: u32) -> SourceFile {
        let text = text.into();
        assert!(
            u32::try_from(text.len())
                .ok()
                .and_then(|len| base.checked_add(len))
                .is_some(),
            "source files larger than 4 GiB are not supported"
        );
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i as u32 + 1))
            .collect();
        SourceFile {
            name: name.into(),
            text,
            base,
            line_starts,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> u32 {
        self.text.len() as u32
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn base(&self) -> u32 {
        self.base
    }

    /// The span that covers the whole file.
    pub fn full_span(&self) -> Span {
        Span::new(self.base, self.base + self.len())
    }

    /// Whether `offset` is in this file, including its end.
    pub fn contains(&self, offset: u32) -> bool {
        self.base <= offset && offset <= self.base + self.len()
    }

    /// The text covered by `span`.
    pub fn slice(&self, span: Span) -> &str {
        &self.text[(span.start - self.base) as usize..(span.end - self.base) as usize]
    }

    /// Number of lines. A trailing newline starts a final, empty line.
    pub fn line_count(&self) -> u32 {
        self.line_starts.len() as u32
    }

    /// The line and column of a byte offset. `offset` may equal the file
    /// length (end of file) and must lie on a character boundary.
    pub fn line_col(&self, offset: u32) -> LineCol {
        let offset = offset.saturating_sub(self.base).min(self.len());
        debug_assert!(self.text.is_char_boundary(offset as usize));
        let line = self.line_starts.partition_point(|&start| start <= offset) - 1;
        let line_start = self.line_starts[line] as usize;
        let col = self.text[line_start..offset as usize].chars().count();
        LineCol {
            line: line as u32 + 1,
            col: col as u32 + 1,
        }
    }

    /// The byte range of 1-based `line`, without its line ending.
    pub fn line_span(&self, line: u32) -> Span {
        let index = line as usize - 1;
        let start = self.line_starts[index];
        let end = match self.line_starts.get(index + 1) {
            Some(&next) => next - 1,
            None => self.len(),
        };
        let end = if self.text[..end as usize].ends_with('\r') && end > start {
            end - 1
        } else {
            end
        };
        Span::new(self.base + start, self.base + end)
    }

    /// The text of 1-based `line`, without its line ending.
    pub fn line_text(&self, line: u32) -> &str {
        self.slice(self.line_span(line))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lc(line: u32, col: u32) -> LineCol {
        LineCol { line, col }
    }

    #[test]
    fn line_col_of_offsets() {
        let file = SourceFile::new("a.hex", "let x = 1\nlet y = 2\n");
        assert_eq!(file.line_count(), 3);
        assert_eq!(file.line_col(0), lc(1, 1));
        assert_eq!(file.line_col(4), lc(1, 5));
        assert_eq!(file.line_col(9), lc(1, 10)); // the newline itself
        assert_eq!(file.line_col(10), lc(2, 1));
        assert_eq!(file.line_col(19), lc(2, 10));
        assert_eq!(file.line_col(20), lc(3, 1)); // end of file
    }

    #[test]
    fn empty_file() {
        let file = SourceFile::new("a.hex", "");
        assert_eq!(file.line_count(), 1);
        assert_eq!(file.line_col(0), lc(1, 1));
        assert_eq!(file.line_text(1), "");
    }

    #[test]
    fn columns_count_characters() {
        let file = SourceFile::new("a.hex", "let s = \"héllo\" + x");
        let x = file.text().find('x').unwrap() as u32;
        assert_eq!(file.line_col(x), lc(1, 19));
    }

    #[test]
    fn line_text_strips_line_endings() {
        let file = SourceFile::new("a.hex", "one\r\ntwo\nthree");
        assert_eq!(file.line_text(1), "one");
        assert_eq!(file.line_text(2), "two");
        assert_eq!(file.line_text(3), "three");
        assert_eq!(file.line_col(5), lc(2, 1));
    }

    #[test]
    fn span_helpers() {
        let a = Span::new(2, 5);
        let b = Span::new(8, 9);
        assert_eq!(a.to(b), Span::new(2, 9));
        assert_eq!(b.to(a), Span::new(2, 9));
        assert_eq!(a.len(), 3);
        assert!(Span::empty(4).is_empty());
        let file = SourceFile::new("a.hex", "let x = 1");
        assert_eq!(file.slice(Span::new(4, 5)), "x");
    }
}
