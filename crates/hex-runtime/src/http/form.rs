//! Forms as `Http.Request.formData` reads them (T129, D104, T215, D205),
//! like the `FormData` of JavaScript's `request.formData()`: the fields
//! of an `application/x-www-form-urlencoded` body, or the parts of a
//! `multipart/form-data` one (RFC 7578), text fields and files.
//!
//! A multipart body is read as it arrives (D206): [`Multipart`] is given
//! bytes as they come and gives back the parts as [`Event`]s, a part's
//! contents in pieces, so a large file never has to be in memory whole.
//! `lib/hex/Http.hex` decides what is kept in memory and what goes to a
//! temporary file, and the limits on sizes and files.

use std::collections::VecDeque;

/// The most parts a multipart form may have, as Go's
/// `multipartmaxparts`.
pub const MAX_PARTS: usize = 1000;

/// The largest head of one part.
pub const MAX_PART_HEAD: usize = 16 * 1024;

/// The media type of a `content-type` value, lowercased, without its
/// parameters.
pub fn media_type(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// Whether a request with `headers` sends a `multipart/form-data` body.
pub fn is_form_data(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .find(|(name, _)| name == "content-type")
        .is_some_and(|(_, value)| media_type(value) == "multipart/form-data")
}

/// The fields of an `application/x-www-form-urlencoded` body, in order.
pub fn urlencoded(body: &[u8]) -> Vec<(String, String)> {
    body.split(|b| *b == b'&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let at = pair.iter().position(|b| *b == b'=');
            let (name, value) = match at {
                Some(at) => (&pair[..at], &pair[at + 1..]),
                None => (pair, &[][..]),
            };
            (decode(name), decode(value))
        })
        .collect()
}

/// `a=1&b=x+y`, with `+` as a space and `%XX` escapes decoded, as WHATWG's
/// `application/x-www-form-urlencoded` parser.
fn decode(text: &[u8]) -> String {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match text[i] {
            b'+' => out.push(b' '),
            b'%' => match (
                text.get(i + 1).and_then(|b| hex(*b)),
                text.get(i + 2).and_then(|b| hex(*b)),
            ) {
                (Some(hi), Some(lo)) => {
                    out.push((hi * 16 + lo) as u8);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The parameter `name` of a header value such as `form-data;
/// name="title"; filename="a; b.txt"`. A quoted value runs to the next
/// quote: browsers write a `"` in a name as `%22` and leave `\` as it is
/// (WHATWG's multipart encoding), so a `\` is no escape.
fn parameter(value: &str, name: &str) -> Option<String> {
    let mut rest = value.split_once(';')?.1;
    loop {
        let (key, after) = rest.split_once('=')?;
        let key = key.trim();
        let after = after.trim_start();
        let (found, next) = match after.strip_prefix('"') {
            Some(quoted) => {
                let end = quoted.find('"')?;
                let next = quoted[end + 1..].split_once(';').map_or("", |(_, n)| n);
                (&quoted[..end], next)
            }
            None => match after.split_once(';') {
                Some((v, n)) => (v.trim(), n),
                None => (after.trim(), ""),
            },
        };
        if key.eq_ignore_ascii_case(name) {
            return Some(found.to_string());
        }
        if next.is_empty() {
            return None;
        }
        rest = next;
    }
}

/// What a [`Multipart`] reader gives, in order: for each part, its start,
/// its contents in one or more pieces, and its end; then the end of the
/// form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A part begins: its field's name, and for a file its file name
    /// (without any folders a client sent) and content type.
    Part {
        name: String,
        file: Option<(String, String)>,
    },
    /// A piece of the part's contents.
    Data(Vec<u8>),
    /// The part has ended.
    End,
    /// The form has ended.
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Before the first delimiter.
    Preamble,
    /// After a delimiter: the end of the form (`--`) or of the line.
    AfterDelimiter,
    /// The head of a part.
    Head,
    /// A part's contents; `skip` for a part without a field name.
    Body { skip: bool },
    /// After the closing delimiter: nothing more is read.
    Done,
}

/// A `multipart/form-data` body read as it arrives (RFC 7578, RFC 2046
/// §5.1.1).
pub struct Multipart {
    /// `\r\n--boundary`.
    delimiter: Vec<u8>,
    /// Bytes given and not used yet.
    buf: Vec<u8>,
    state: State,
    parts: usize,
    /// No more bytes will be given.
    ended: bool,
    ready: VecDeque<Event>,
}

impl Multipart {
    /// A reader for a body sent with `content_type`, or why it cannot be
    /// read.
    pub fn new(content_type: &str) -> Result<Multipart, String> {
        let boundary = parameter(content_type, "boundary")
            .ok_or("the multipart form has no boundary in its content-type")?;
        if boundary.is_empty() || boundary.len() > 70 {
            return Err("the multipart form's boundary is not valid".to_string());
        }
        let mut delimiter = b"\r\n--".to_vec();
        delimiter.extend_from_slice(boundary.as_bytes());
        Ok(Multipart {
            delimiter,
            // The first delimiter may start the body, with no line break
            // before it.
            buf: b"\r\n".to_vec(),
            state: State::Preamble,
            parts: 0,
            ended: false,
            ready: VecDeque::new(),
        })
    }

    /// Gives the reader more of the body.
    pub fn push(&mut self, data: &[u8]) {
        if self.state != State::Done {
            self.buf.extend_from_slice(data);
        }
    }

    /// Tells the reader the body has ended.
    pub fn end(&mut self) {
        self.ended = true;
    }

    /// The next event; `Ok(None)` when the reader needs more of the body
    /// first, and an error when the body is not a valid form.
    pub fn next_event(&mut self) -> Result<Option<Event>, String> {
        loop {
            if let Some(event) = self.ready.pop_front() {
                return Ok(Some(event));
            }
            if !self.step()? {
                return Ok(None);
            }
        }
    }

    /// Reads what it can of `buf`; gives whether it made progress.
    fn step(&mut self) -> Result<bool, String> {
        let unended = || "the multipart form ends before its closing boundary".to_string();
        match self.state {
            // `Done` was given once; nothing more comes.
            State::Done => Ok(false),
            State::Preamble => match find(&self.buf, &self.delimiter, 0) {
                Some(at) => {
                    self.buf.drain(..at + self.delimiter.len());
                    self.state = State::AfterDelimiter;
                    Ok(true)
                }
                None if self.ended => Err("the multipart form has no part".to_string()),
                None => {
                    // Keep what could be the start of a delimiter.
                    let keep = self.delimiter.len() - 1;
                    if self.buf.len() > keep {
                        self.buf.drain(..self.buf.len() - keep);
                    }
                    Ok(false)
                }
            },
            State::AfterDelimiter => {
                if self.buf.starts_with(b"--") {
                    self.state = State::Done;
                    self.buf.clear();
                    self.ready.push_back(Event::Done);
                    return Ok(true);
                }
                match find(&self.buf, b"\r\n", 0) {
                    Some(at) => {
                        // Transport padding: spaces and tabs only.
                        if !self.buf[..at].iter().all(|b| *b == b' ' || *b == b'\t') {
                            return Err(
                                "the multipart form has a malformed boundary line".to_string()
                            );
                        }
                        self.buf.drain(..at + 2);
                        self.state = State::Head;
                        Ok(true)
                    }
                    None if self.buf.len() > 256 => {
                        Err("the multipart form has a malformed boundary line".to_string())
                    }
                    None if self.ended => Err(unended()),
                    None => Ok(false),
                }
            }
            State::Head => {
                let end = if self.buf.starts_with(b"\r\n") {
                    Some(0)
                } else {
                    find(&self.buf, b"\r\n\r\n", 0).map(|at| at + 2)
                };
                let Some(end) = end else {
                    if self.buf.len() > MAX_PART_HEAD {
                        return Err(format!(
                            "a part of the multipart form has a head larger than {} KB",
                            MAX_PART_HEAD / 1024
                        ));
                    }
                    return if self.ended {
                        Err(unended())
                    } else {
                        Ok(false)
                    };
                };
                if end > MAX_PART_HEAD {
                    return Err(format!(
                        "a part of the multipart form has a head larger than {} KB",
                        MAX_PART_HEAD / 1024
                    ));
                }
                self.parts += 1;
                if self.parts > MAX_PARTS {
                    return Err(format!(
                        "the multipart form has more than {MAX_PARTS} parts"
                    ));
                }
                let head = String::from_utf8_lossy(&self.buf[..end]).into_owned();
                self.buf.drain(..end + 2);
                let header = |wanted: &str| {
                    head.split("\r\n").find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.trim()
                            .eq_ignore_ascii_case(wanted)
                            .then(|| value.trim().to_string())
                    })
                };
                let disposition = header("content-disposition");
                let name = disposition.as_deref().and_then(|d| parameter(d, "name"));
                match name {
                    Some(name) => {
                        let filename = disposition
                            .as_deref()
                            .and_then(|d| parameter(d, "filename"));
                        let file = filename.map(|f| {
                            let base = f.rsplit(['/', '\\']).next().unwrap_or("").to_string();
                            let kind = header("content-type")
                                .filter(|t| !t.is_empty())
                                .unwrap_or_else(|| "application/octet-stream".to_string());
                            (base, kind)
                        });
                        self.ready.push_back(Event::Part { name, file });
                        self.state = State::Body { skip: false };
                    }
                    // A part with no field name is not part of the form.
                    None => self.state = State::Body { skip: true },
                }
                Ok(true)
            }
            State::Body { skip } => match find(&self.buf, &self.delimiter, 0) {
                Some(at) => {
                    let data: Vec<u8> = self.buf.drain(..at).collect();
                    self.buf.drain(..self.delimiter.len());
                    if !skip {
                        if !data.is_empty() {
                            self.ready.push_back(Event::Data(data));
                        }
                        self.ready.push_back(Event::End);
                    }
                    self.state = State::AfterDelimiter;
                    Ok(true)
                }
                None if self.ended => Err(unended()),
                None => {
                    let keep = self.delimiter.len() - 1;
                    if self.buf.len() <= keep {
                        return Ok(false);
                    }
                    let data: Vec<u8> = self.buf.drain(..self.buf.len() - keep).collect();
                    if !skip {
                        self.ready.push_back(Event::Data(data));
                    }
                    Ok(true)
                }
            },
        }
    }
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > haystack.len() || needle.len() > haystack.len() - from {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|at| at + from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect()
    }

    /// The events of `body`, given in pieces of `size` bytes, with the
    /// pieces of one part's contents joined.
    fn events(content_type: &str, body: &[u8], size: usize) -> Result<Vec<Event>, String> {
        let mut reader = Multipart::new(content_type)?;
        let mut out: Vec<Event> = Vec::new();
        let mut pieces = body.chunks(size.max(1));
        loop {
            match reader.next_event()? {
                Some(Event::Data(data)) => match out.last_mut() {
                    Some(Event::Data(before)) => before.extend_from_slice(&data),
                    _ => out.push(Event::Data(data)),
                },
                Some(Event::Done) => {
                    out.push(Event::Done);
                    return Ok(out);
                }
                Some(event) => out.push(event),
                None => match pieces.next() {
                    Some(piece) => reader.push(piece),
                    None => reader.end(),
                },
            }
        }
    }

    #[test]
    fn urlencoded_forms() {
        assert_eq!(
            urlencoded(b"title=Buy+milk&note=a%26b%3Dc&title=%E2%9C%93&empty=&flag"),
            pairs(&[
                ("title", "Buy milk"),
                ("note", "a&b=c"),
                ("title", "✓"),
                ("empty", ""),
                ("flag", ""),
            ])
        );
        assert_eq!(urlencoded(b""), Vec::new());
    }

    #[test]
    fn media_types() {
        assert_eq!(
            media_type("Multipart/Form-Data; boundary=x"),
            "multipart/form-data"
        );
        let headers = pairs(&[("content-type", "multipart/form-data; boundary=x")]);
        assert!(is_form_data(&headers));
        assert!(!is_form_data(&pairs(&[("content-type", "text/plain")])));
    }

    #[test]
    fn parameters() {
        let d = "form-data; name=\"up\"; filename=\"a; b.txt\"";
        assert_eq!(parameter(d, "name").as_deref(), Some("up"));
        assert_eq!(parameter(d, "filename").as_deref(), Some("a; b.txt"));
        assert_eq!(parameter("form-data; name=x", "name").as_deref(), Some("x"));
        assert_eq!(parameter("form-data; name=x", "filename"), None);
        assert_eq!(
            parameter("form-data; filename=\"C:\\a\\b.txt\"; name=f", "name").as_deref(),
            Some("f")
        );
    }

    const BODY: &[u8] = b"preamble\r\n--XyZ\r\n\
        Content-Disposition: form-data; name=\"title\"\r\n\r\n\
        Line one\r\nline <two> & \"three\"\r\n\
        --XyZ  \r\n\
        Content-Disposition: form-data; name=\"file\"; filename=\"C:\\docs\\a.txt\"\r\n\
        Content-Type: text/plain\r\n\r\n\
        file body\r\n--Xy almost\r\n\
        --XyZ\r\n\
        Content-Disposition: form-data; name=\"empty\"; filename=\"\"\r\n\r\n\
        \r\n\
        --XyZ\r\n\
        Content-Type: text/plain\r\n\r\n\
        no name, skipped\r\n\
        --XyZ\r\n\
        content-disposition: form-data; name=\"n\"\r\n\r\n\
        7\r\n\
        --XyZ--\r\nepilogue";

    fn expected() -> Vec<Event> {
        let part = |name: &str, file: Option<(&str, &str)>| Event::Part {
            name: name.to_string(),
            file: file.map(|(f, t)| (f.to_string(), t.to_string())),
        };
        vec![
            part("title", None),
            Event::Data(b"Line one\r\nline <two> & \"three\"".to_vec()),
            Event::End,
            part("file", Some(("a.txt", "text/plain"))),
            Event::Data(b"file body\r\n--Xy almost".to_vec()),
            Event::End,
            part("empty", Some(("", "application/octet-stream"))),
            Event::End,
            part("n", None),
            Event::Data(b"7".to_vec()),
            Event::End,
            Event::Done,
        ]
    }

    #[test]
    fn multipart_forms_in_any_pieces() {
        for size in [1, 2, 3, 5, 7, 16, 64, 1000] {
            assert_eq!(
                events("multipart/form-data; boundary=\"XyZ\"", BODY, size),
                Ok(expected()),
                "pieces of {size}"
            );
        }
    }

    #[test]
    fn multipart_errors() {
        let ct = "multipart/form-data; boundary=XyZ";
        assert_eq!(
            events(ct, &BODY[..80], 7),
            Err("the multipart form ends before its closing boundary".to_string())
        );
        assert_eq!(
            events("multipart/form-data", BODY, 7),
            Err("the multipart form has no boundary in its content-type".to_string())
        );
        assert_eq!(
            events(ct, b"nothing here", 4),
            Err("the multipart form has no part".to_string())
        );
        assert_eq!(
            events(ct, b"--XyZ junk\r\n", 4),
            Err("the multipart form has a malformed boundary line".to_string())
        );
        let mut many = Vec::new();
        for _ in 0..=MAX_PARTS {
            many.extend_from_slice(b"--XyZ\r\ncontent-disposition: form-data; name=a\r\n\r\nx\r\n");
        }
        many.extend_from_slice(b"--XyZ--");
        assert_eq!(
            events(ct, &many, 4096),
            Err(format!(
                "the multipart form has more than {MAX_PARTS} parts"
            ))
        );
        let mut big = b"--XyZ\r\nx-long: ".to_vec();
        big.extend(std::iter::repeat_n(b'a', MAX_PART_HEAD + 1));
        assert_eq!(
            events(ct, &big, 4096),
            Err("a part of the multipart form has a head larger than 16 KB".to_string())
        );
    }

    #[test]
    fn an_empty_form() {
        assert_eq!(
            events("multipart/form-data; boundary=b", b"--b--\r\n", 3),
            Ok(vec![Event::Done])
        );
    }
}
