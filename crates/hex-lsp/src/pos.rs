//! Cursor positions. The server asks for UTF-8 offsets, which match the
//! bytes in a source file, and falls back to UTF-16 when the editor does
//! not offer UTF-8.

use lsp_types::Position;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16,
}

impl Encoding {
    pub fn kind(self) -> lsp_types::PositionEncodingKind {
        match self {
            Encoding::Utf8 => lsp_types::PositionEncodingKind::UTF8,
            Encoding::Utf16 => lsp_types::PositionEncodingKind::UTF16,
        }
    }
}

/// The byte offset of `position` in `text`. A column past the end of the
/// line stops at the line ending.
pub fn position_to_offset(text: &str, position: Position, encoding: Encoding) -> u32 {
    let start = line_start(text, position.line);
    let end = line_end(text, start);
    let offset = match encoding {
        Encoding::Utf8 => start + position.character as usize,
        Encoding::Utf16 => utf16_offset(text, start, end, position.character),
    };
    snap(text, offset.min(end)) as u32
}

/// The cursor position of byte `offset`.
pub fn offset_to_position(text: &str, offset: u32, encoding: Encoding) -> Position {
    let offset = snap(text, (offset as usize).min(text.len()));
    let mut line = 0u32;
    let mut start = 0usize;
    for (i, byte) in text.as_bytes().iter().take(offset).enumerate() {
        if *byte == b'\n' {
            line += 1;
            start = i + 1;
        }
    }
    let character = match encoding {
        Encoding::Utf8 => (offset - start) as u32,
        Encoding::Utf16 => text[start..offset]
            .chars()
            .map(|ch| ch.len_utf16() as u32)
            .sum(),
    };
    Position { line, character }
}

fn line_start(text: &str, line: u32) -> usize {
    let mut current = 0u32;
    for (i, byte) in text.as_bytes().iter().enumerate() {
        if current == line {
            return i;
        }
        if *byte == b'\n' {
            current += 1;
        }
    }
    text.len()
}

fn line_end(text: &str, start: usize) -> usize {
    text[start..]
        .find('\n')
        .map(|i| start + i)
        .unwrap_or(text.len())
}

/// Walks `character` UTF-16 code units from `start`, without splitting a
/// character. A column in the middle of a character stays at its start.
fn utf16_offset(text: &str, start: usize, end: usize, character: u32) -> usize {
    let mut units = 0u32;
    let mut i = start;
    while i < end && units < character {
        let ch = text[i..].chars().next().unwrap_or('\u{FFFD}');
        let width = ch.len_utf16() as u32;
        if units + width > character {
            break;
        }
        units += width;
        i += ch.len_utf8();
    }
    i
}

fn snap(text: &str, offset: usize) -> usize {
    (0..=offset.min(text.len()))
        .rev()
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_columns_are_bytes() {
        let text = "let n = 1\n";
        let pos = Position::new(0, 4);
        assert_eq!(position_to_offset(text, pos, Encoding::Utf8), 4);
        assert_eq!(
            offset_to_position(text, 4, Encoding::Utf8),
            Position::new(0, 4)
        );
    }

    #[test]
    fn utf16_counts_a_wide_character_as_two() {
        // 'a', then an emoji (4 bytes, 2 UTF-16 units), then 'b'.
        let text = "a😀b";
        assert_eq!(
            position_to_offset(text, Position::new(0, 1), Encoding::Utf16),
            1
        );
        assert_eq!(
            position_to_offset(text, Position::new(0, 3), Encoding::Utf16),
            text.len() as u32 - 1
        );
        let emoji = offset_to_position(text, 1, Encoding::Utf16);
        assert_eq!(emoji, Position::new(0, 1));
        let after = offset_to_position(text, 1 + "😀".len() as u32, Encoding::Utf16);
        assert_eq!(after, Position::new(0, 3));
    }
}
