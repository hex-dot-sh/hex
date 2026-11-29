//! Reading requests (D38, D48, D59): the head with `httparse`, then how
//! the body is framed, and the chunked decoder. Nothing here does io, so
//! the parts can be fed any bytes, split anywhere (see the tests).
//!
//! Framing is strict, against request smuggling (RFC 9112 §6, D59.2):
//! `Transfer-Encoding` with `Content-Length`, two different lengths, a
//! length that is not plain digits, a coding other than `chunked`, or
//! `Transfer-Encoding` in HTTP/1.0 are all refused with 400, and the
//! connection is closed.

use super::Limits;

/// Why a request is refused: the status of the answer. The connection is
/// closed after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// 400: the request is malformed or its framing is ambiguous.
    Bad,
    /// 413: the body is larger than the limit.
    TooLarge,
    /// 431: the head is larger than the limit, or has too many headers
    /// (D59.1).
    HeadTooLarge,
}

impl Reject {
    pub fn status(self) -> u16 {
        match self {
            Reject::Bad => 400,
            Reject::TooLarge => 413,
            Reject::HeadTooLarge => 431,
        }
    }
}

/// How the body of a request is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framing {
    Length(usize),
    Chunked,
}

/// The head of a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub method: String,
    /// The request target, such as `/todos?done=true`.
    pub target: String,
    /// 0 for HTTP/1.0, 1 for HTTP/1.1.
    pub minor: u8,
    /// In order, names lowercased.
    pub headers: Vec<(String, String)>,
    pub framing: Framing,
    /// Whether the connection stays open after this request.
    pub keep_alive: bool,
    /// `Expect: 100-continue`.
    pub expect_continue: bool,
    /// A `multipart/form-data` body of HTTP/1.1, left for the handler to
    /// read with `Http.Request.formData` (T215, D206): it is not read
    /// before the handler runs, and the server's limit does not apply.
    pub streamed: bool,
}

/// The most headers a request may have.
const MAX_HEADERS: usize = 100;

/// Reads the head at the start of `buf`: `None` while it is not complete,
/// else the head and how many bytes it took.
pub fn head(buf: &[u8], limits: &Limits) -> Result<Option<(Head, usize)>, Reject> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut request = httparse::Request::new(&mut headers);
    let used = match request.parse(buf) {
        Ok(httparse::Status::Complete(used)) => used,
        Ok(httparse::Status::Partial) => {
            if buf.len() > limits.header_bytes {
                return Err(Reject::HeadTooLarge);
            }
            return Ok(None);
        }
        Err(httparse::Error::TooManyHeaders) => return Err(Reject::HeadTooLarge),
        Err(_) => return Err(Reject::Bad),
    };
    if used > limits.header_bytes {
        return Err(Reject::HeadTooLarge);
    }
    let minor = request.version.ok_or(Reject::Bad)?;
    let method = request.method.ok_or(Reject::Bad)?.to_string();
    let target = request.path.ok_or(Reject::Bad)?.to_string();
    let headers: Vec<(String, String)> = request
        .headers
        .iter()
        .map(|h| {
            (
                h.name.to_ascii_lowercase(),
                String::from_utf8_lossy(h.value).into_owned(),
            )
        })
        .collect();
    let form = minor == 1 && super::form::is_form_data(&headers);
    let limit = if form {
        u64::MAX
    } else {
        limits.body_bytes as u64
    };
    let framing = framing(&headers, minor, limit)?;
    let streamed = form && framing != Framing::Length(0);
    // HTTP/1.1 needs exactly one `Host` (RFC 9112 §3.2), as Go checks.
    let hosts = headers.iter().filter(|(name, _)| name == "host").count();
    if (minor == 1 && hosts != 1) || hosts > 1 {
        return Err(Reject::Bad);
    }
    let tokens = |name: &str| -> Vec<String> {
        headers
            .iter()
            .filter(|(n, _)| n == name)
            .flat_map(|(_, value)| value.split(','))
            .map(|token| token.trim().to_ascii_lowercase())
            .collect()
    };
    let connection = tokens("connection");
    let keep_alive = if minor == 1 {
        !connection.iter().any(|t| t == "close")
    } else {
        connection.iter().any(|t| t == "keep-alive")
    };
    let expect_continue = minor == 1 && tokens("expect").iter().any(|t| t == "100-continue");
    let head = Head {
        method,
        target,
        minor,
        headers,
        framing,
        keep_alive,
        expect_continue,
        streamed,
    };
    Ok(Some((head, used)))
}

fn framing(headers: &[(String, String)], minor: u8, limit: u64) -> Result<Framing, Reject> {
    let codings: Vec<String> = headers
        .iter()
        .filter(|(name, _)| name == "transfer-encoding")
        .flat_map(|(_, value)| value.split(','))
        .map(|coding| coding.trim().to_ascii_lowercase())
        .collect();
    let lengths: Vec<&str> = headers
        .iter()
        .filter(|(name, _)| name == "content-length")
        .flat_map(|(_, value)| value.split(','))
        .map(str::trim)
        .collect();
    if headers.iter().any(|(name, _)| name == "transfer-encoding") {
        // Only `chunked` itself: another coding could not be decoded, and
        // anything with a length as well is ambiguous.
        if minor == 0 || !lengths.is_empty() || codings != ["chunked"] {
            return Err(Reject::Bad);
        }
        return Ok(Framing::Chunked);
    }
    let Some(first) = lengths.first() else {
        return Ok(Framing::Length(0));
    };
    if lengths.iter().any(|l| l != first) {
        return Err(Reject::Bad);
    }
    if first.is_empty() || !first.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Reject::Bad);
    }
    let length: u64 = first.parse().map_err(|_| Reject::TooLarge)?;
    if length > limit {
        return Err(Reject::TooLarge);
    }
    Ok(Framing::Length(length as usize))
}

/// The longest line of a chunk's size, with its extensions, or of a
/// trailer.
const MAX_LINE: usize = 4096;

/// Decodes a chunked body as it arrives (RFC 9112 §7.1). Lines end with
/// CRLF; extensions are skipped and trailers dropped.
#[derive(Debug, Default)]
pub struct Chunked {
    state: State,
    /// The line being read: a size or a trailer.
    line: Vec<u8>,
    /// The bytes of trailers so far.
    trailers: usize,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Size,
    /// This many bytes of data are left in the chunk.
    Data(u64),
    /// The CRLF after a chunk's data; `true` once the CR is read.
    DataEnd(bool),
    Trailers,
    Done,
}

impl Chunked {
    /// Decodes from `input` into `body`, which may not grow past the
    /// limit; gives how many bytes it used, and whether the body is done.
    pub fn feed(
        &mut self,
        input: &[u8],
        body: &mut Vec<u8>,
        limits: &Limits,
    ) -> Result<(usize, bool), Reject> {
        let mut at = 0;
        while at < input.len() && self.state != State::Done {
            match self.state {
                State::Size | State::Trailers => {
                    let byte = input[at];
                    at += 1;
                    self.line.push(byte);
                    if self.line.len() > MAX_LINE {
                        return Err(Reject::Bad);
                    }
                    if byte == b'\n' {
                        let line = std::mem::take(&mut self.line);
                        let Some(line) = line.strip_suffix(b"\r\n") else {
                            return Err(Reject::Bad);
                        };
                        if self.state == State::Size {
                            let size = chunk_size(line)?;
                            if body.len() as u64 + size > limits.body_bytes as u64 {
                                return Err(Reject::TooLarge);
                            }
                            self.state = if size == 0 {
                                State::Trailers
                            } else {
                                State::Data(size)
                            };
                        } else if line.is_empty() {
                            self.state = State::Done;
                        } else {
                            self.trailers += line.len();
                            if self.trailers > limits.header_bytes {
                                return Err(Reject::HeadTooLarge);
                            }
                        }
                    }
                }
                State::Data(left) => {
                    let take = left.min((input.len() - at) as u64) as usize;
                    body.extend_from_slice(&input[at..at + take]);
                    at += take;
                    let left = left - take as u64;
                    self.state = if left == 0 {
                        State::DataEnd(false)
                    } else {
                        State::Data(left)
                    };
                }
                State::DataEnd(cr) => {
                    let byte = input[at];
                    at += 1;
                    self.state = match (cr, byte) {
                        (false, b'\r') => State::DataEnd(true),
                        (true, b'\n') => State::Size,
                        _ => return Err(Reject::Bad),
                    };
                }
                State::Done => {}
            }
        }
        Ok((at, self.state == State::Done))
    }
}

/// The size on a chunk's line, in hex, before any `;` extension.
fn chunk_size(line: &[u8]) -> Result<u64, Reject> {
    let digits = match line.iter().position(|&b| b == b';') {
        Some(at) => &line[..at],
        None => line,
    };
    // Whitespace before the extension is allowed (BWS), not before the
    // size.
    let digits = trim_end(digits);
    if digits.is_empty() || digits.len() > 15 || !digits.iter().all(u8::is_ascii_hexdigit) {
        return Err(Reject::Bad);
    }
    let text = std::str::from_utf8(digits).map_err(|_| Reject::Bad)?;
    u64::from_str_radix(text, 16).map_err(|_| Reject::Bad)
}

fn trim_end(mut bytes: &[u8]) -> &[u8] {
    while let [rest @ .., b' ' | b'\t'] = bytes {
        bytes = rest;
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> Limits {
        Limits {
            header_bytes: 1024,
            body_bytes: 64,
            ..Limits::default()
        }
    }

    fn parse(text: &str) -> Result<Option<(Head, usize)>, Reject> {
        head(text.as_bytes(), &limits())
    }

    fn framing_of(text: &str) -> Result<Framing, Reject> {
        parse(text).map(|h| h.expect("a whole head").0.framing)
    }

    #[test]
    fn heads() {
        let (head, used) = parse("GET /todos?x=1 HTTP/1.1\r\nHost: a\r\nX-Y: z \r\n\r\nrest")
            .unwrap()
            .unwrap();
        assert_eq!(used, 45);
        assert_eq!(head.method, "GET");
        assert_eq!(head.target, "/todos?x=1");
        assert_eq!(head.minor, 1);
        assert_eq!(
            head.headers,
            [("host".into(), "a".into()), ("x-y".into(), "z".into())]
        );
        assert!(head.keep_alive);
        assert_eq!(head.framing, Framing::Length(0));
        assert_eq!(parse("GET / HTTP/1.1\r\nHost: a\r\n"), Ok(None));
        let close = parse("GET / HTTP/1.1\r\nHost: a\r\nConnection: Close\r\n\r\n");
        assert!(!close.unwrap().unwrap().0.keep_alive);
        let old = parse("GET / HTTP/1.0\r\n\r\n").unwrap().unwrap().0;
        assert!(!old.keep_alive);
        let kept = parse("GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n");
        assert!(kept.unwrap().unwrap().0.keep_alive);
        let expect = parse("POST / HTTP/1.1\r\nHost: a\r\nExpect: 100-continue\r\n\r\n");
        assert!(expect.unwrap().unwrap().0.expect_continue);
    }

    #[test]
    fn malformed_heads_are_refused() {
        for text in [
            "GET / HTTP/1.1\r\n\r\n",                          // no Host
            "GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n",    // two
            "GET / HTTP/1.1\r\nHost: a\r\nX : y\r\n\r\n",      // space before :
            "GET / HTTP/1.1\r\nHost: a\r\nX: y\r\n z\r\n\r\n", // folded line
            "GET / HTTP/2.0\r\nHost: a\r\n\r\n",
            "GET  / HTTP/1.1\r\nHost: a\r\n\r\n",
            "G\0T / HTTP/1.1\r\nHost: a\r\n\r\n",
        ] {
            assert_eq!(parse(text), Err(Reject::Bad), "{text:?}");
        }
        let long = format!(
            "GET / HTTP/1.1\r\nHost: a\r\nX: {}\r\n\r\n",
            "y".repeat(2000)
        );
        assert_eq!(parse(&long), Err(Reject::HeadTooLarge));
        let partial = format!("GET / HTTP/1.1\r\nX: {}", "y".repeat(2000));
        assert_eq!(parse(&partial), Err(Reject::HeadTooLarge));
        let many: String = (0..101).map(|i| format!("X{i}: y\r\n")).collect();
        let many = format!("GET / HTTP/1.1\r\nHost: a\r\n{many}\r\n");
        assert_eq!(
            head(many.as_bytes(), &Limits::default()),
            Err(Reject::HeadTooLarge)
        );
    }

    #[test]
    fn framing_is_strict() {
        let h = "POST / HTTP/1.1\r\nHost: a\r\n";
        assert_eq!(
            framing_of(&format!("{h}Content-Length: 5\r\n\r\n")),
            Ok(Framing::Length(5))
        );
        assert_eq!(
            framing_of(&format!(
                "{h}Content-Length: 5\r\nContent-Length: 5\r\n\r\n"
            )),
            Ok(Framing::Length(5))
        );
        assert_eq!(
            framing_of(&format!("{h}Transfer-Encoding: Chunked\r\n\r\n")),
            Ok(Framing::Chunked)
        );
        for bad in [
            "Content-Length: 5\r\nContent-Length: 6\r\n",
            "Content-Length: 5, 6\r\n",
            "Content-Length: +5\r\n",
            "Content-Length: -1\r\n",
            "Content-Length: 0x5\r\n",
            "Content-Length: \r\n",
            "Transfer-Encoding: chunked\r\nContent-Length: 5\r\n",
            "Transfer-Encoding: gzip\r\n",
            "Transfer-Encoding: gzip, chunked\r\n",
            "Transfer-Encoding: chunked, chunked\r\n",
            "Transfer-Encoding: chunked\r\nTransfer-Encoding: x\r\n",
            "Transfer-Encoding: \r\n",
        ] {
            assert_eq!(
                framing_of(&format!("{h}{bad}\r\n")),
                Err(Reject::Bad),
                "{bad:?}"
            );
        }
        assert_eq!(
            framing_of("POST / HTTP/1.0\r\nTransfer-Encoding: chunked\r\n\r\n"),
            Err(Reject::Bad)
        );
        assert_eq!(
            framing_of(&format!("{h}Content-Length: 65\r\n\r\n")),
            Err(Reject::TooLarge)
        );
        assert_eq!(
            framing_of(&format!(
                "{h}Content-Length: 99999999999999999999999\r\n\r\n"
            )),
            Err(Reject::TooLarge)
        );
    }

    fn decode(input: &[u8]) -> Result<(Vec<u8>, usize, bool), Reject> {
        let mut chunked = Chunked::default();
        let mut body = Vec::new();
        let (used, done) = chunked.feed(input, &mut body, &limits())?;
        Ok((body, used, done))
    }

    #[test]
    fn chunked_bodies() {
        let input = b"5;ext=1\r\nhello\r\n6 ; x\r\n world\r\n0\r\nTrailer: t\r\n\r\nNEXT";
        let (body, used, done) = decode(input).unwrap();
        assert_eq!(body, b"hello world");
        assert!(done);
        assert_eq!(&input[used..], b"NEXT");
        assert_eq!(decode(b"5\r\nhel").unwrap(), (b"hel".to_vec(), 6, false));
        for bad in [
            &b"5\r\nhelloX\r\n"[..],
            b"5\nhello\r\n",
            b" 5\r\nhello\r\n",
            b"g\r\n",
            b"\r\n",
            b"-1\r\n",
            b"1000000000000000\r\n",
            b"0\r\nTrailer\n\r\n",
        ] {
            assert_eq!(
                decode(bad),
                Err(Reject::Bad),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
        assert_eq!(decode(b"41\r\n"), Err(Reject::TooLarge));
        assert_eq!(decode(b"40\r\n"), Ok((Vec::new(), 4, false)));
    }

    /// A small, fixed random sequence, so a failure can be run again.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    const SEEDS: &[&[u8]] = &[
        b"GET / HTTP/1.1\r\nHost: a\r\n\r\n",
        b"POST /x HTTP/1.1\r\nHost: a\r\nContent-Length: 3\r\n\r\nabc",
        b"POST /x HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n",
        b"GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n",
        b"PUT /a%20b HTTP/1.1\r\nHost: a\r\nExpect: 100-continue\r\nContent-Length: 0\r\n\r\n",
    ];

    /// One whole request as the connection reads it, from `parts`, which
    /// split the bytes anywhere: the head, then the body.
    fn read_whole(parts: &[&[u8]]) -> Result<Option<(Head, Vec<u8>)>, Reject> {
        let limits = limits();
        let mut buf = Vec::new();
        let mut parts = parts.iter();
        let (head, used) = loop {
            if let Some(found) = head(&buf, &limits)? {
                break found;
            }
            match parts.next() {
                Some(part) => buf.extend_from_slice(part),
                None => return Ok(None),
            }
        };
        let mut rest: Vec<u8> = buf[used..].to_vec();
        let mut body = Vec::new();
        match head.framing {
            Framing::Length(n) => loop {
                if rest.len() >= n {
                    body = rest[..n].to_vec();
                    break;
                }
                match parts.next() {
                    Some(part) => rest.extend_from_slice(part),
                    None => return Ok(None),
                }
            },
            Framing::Chunked => {
                let mut chunked = Chunked::default();
                loop {
                    let (used, done) = chunked.feed(&rest, &mut body, &limits)?;
                    rest.drain(..used);
                    if done {
                        break;
                    }
                    match parts.next() {
                        Some(part) => rest.extend_from_slice(part),
                        None => return Ok(None),
                    }
                }
            }
        }
        Ok(Some((head, body)))
    }

    #[test]
    fn fuzz_splits_and_mutations() {
        // Mutated requests never panic, and give the same result however
        // the bytes are split as they arrive.
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let alphabet = b"\r\n :;,-0123456789abcdefABCDEF\t\0\x7f\xff\"=chunkedTransfer-EncodingContent-LengthHost";
        for round in 0..20_000 {
            let mut input = SEEDS[rng.below(SEEDS.len())].to_vec();
            for _ in 0..rng.below(4) {
                let at = rng.below(input.len() + 1);
                match rng.below(3) {
                    0 if at < input.len() => {
                        input.remove(at);
                    }
                    1 if at < input.len() => input[at] = alphabet[rng.below(alphabet.len())],
                    _ => input.insert(at, alphabet[rng.below(alphabet.len())]),
                }
            }
            let whole = read_whole(&[&input]);
            let mut cuts: Vec<usize> = (0..rng.below(5))
                .map(|_| rng.below(input.len() + 1))
                .collect();
            cuts.sort_unstable();
            let mut parts = Vec::new();
            let mut last = 0;
            for cut in cuts {
                parts.push(&input[last..cut]);
                last = cut;
            }
            parts.push(&input[last..]);
            let split = read_whole(&parts);
            // A head the whole input refuses may still be partial when cut
            // (a longer head than the limit, say): only compare results the
            // split reading got to.
            match (&whole, &split) {
                (_, Ok(None)) | (Ok(None), _) => {}
                _ => assert_eq!(
                    whole,
                    split,
                    "round {round}: {:?}",
                    String::from_utf8_lossy(&input)
                ),
            }
        }
    }
}
