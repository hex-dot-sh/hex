//! What a test program leaves for `hex test` beside its status (D500).
//!
//! A native crate can end the program at any moment: with `exit`, as a parser
//! of arguments does after `--help`, with `abort`, or by a wrong address. A
//! status of 0 then says nothing of the tests, and the input that it was
//! fuzzed with is gone with its memory. So the program keeps a file up to
//! date, which `hex test` reads once the program has ended.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What the file says.
#[derive(Debug, PartialEq)]
pub enum Note {
    /// The tests were done, with this status. That of the program may be
    /// another: a library may end it by `_exit` once it is on its way out.
    Done(i32),
    /// It was fuzzing: the text of a corpus file, and the folder for it.
    Fuzzed { folder: PathBuf, input: String },
}

static FILE: OnceLock<File> = OnceLock::new();

/// Takes `path` for the file.
pub(crate) fn begin(path: &str) {
    if let Ok(file) = File::create(path) {
        let _ = FILE.set(file);
    }
}

/// The tests are done.
pub(crate) fn done(status: i32) {
    write("done", "", &status.to_string());
}

/// From now on the program runs on `input`, which is for `folder`.
pub(crate) fn fuzzes(folder: &Path, input: &str) {
    write("fuzz", &folder.to_string_lossy(), input);
}

/// In one write over what was there: the program may end at any moment.
fn write(what: &str, folder: &str, input: &str) {
    let Some(file) = FILE.get() else {
        return;
    };
    let note = format!("{what} {} {}\n{folder}{input}", folder.len(), input.len());
    #[cfg(unix)]
    let _ = std::os::unix::fs::FileExt::write_all_at(file, note.as_bytes(), 0);
    #[cfg(windows)]
    let _ = std::os::windows::fs::FileExt::seek_write(file, note.as_bytes(), 0);
}

/// What the program said last in the file at `path`, if it said anything.
pub fn read(path: &Path) -> Option<Note> {
    parse(&std::fs::read(path).ok()?)
}

/// After the last note there may be more of a longer one before it.
fn parse(text: &[u8]) -> Option<Note> {
    let (head, rest) = text.split_at(text.iter().position(|b| *b == b'\n')?);
    let mut head = std::str::from_utf8(head).ok()?.split(' ');
    let what = head.next()?;
    let mut part = |from: usize| -> Option<(usize, String)> {
        let end = from.checked_add(head.next()?.parse().ok()?)?;
        let part = rest.get(from..end)?.to_vec();
        Some((end, String::from_utf8(part).ok()?))
    };
    let (end, folder) = part(1)?;
    let (_, input) = part(end)?;
    match what {
        "done" => Some(Note::Done(input.parse().ok()?)),
        "fuzz" => Some(Note::Fuzzed {
            folder: folder.into(),
            input,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_read_to_its_end() {
        let fuzzed = Note::Fuzzed {
            folder: "a b/ü".into(),
            input: "hex fuzz v1\n\"x\"\n".to_string(),
        };
        let text = "fuzz 6 16\na b/ühex fuzz v1\n\"x\"\nof an older one";
        assert_eq!(parse(text.as_bytes()), Some(fuzzed));
        assert_eq!(parse(b"done 0 1\n16\na b/"), Some(Note::Done(1)));
        for cut in [
            &b""[..],
            b"done",
            b"done 0 0\n",
            b"fuzz 6 16\na b",
            b"other 0 0\n",
        ] {
            assert_eq!(parse(cut), None);
        }
    }
}
