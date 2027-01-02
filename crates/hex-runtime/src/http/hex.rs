//! The server as `Http.serve` uses it (T74): each request goes to a Hex
//! closure, on the connection's task, with a raw request object that the
//! stdlib (`lib/hex/Http.hex`) reads and writes the answer into.
//!
//! Each request allocates in an arena of its own (T87, D65).
//!
//! The closure runs inside an unwinding boundary: a panic anywhere in the
//! router, a middleware or a handler is logged and becomes a plain 500;
//! the connection goes on. Each request runs in the server's work scope,
//! so a shutdown that has waited long enough cancels it (T69, T73).

use std::sync::{Arc, Mutex};

use super::{Limits, Request, Response};
use crate::gate::{Gate, Gated};
use crate::unwind::take_failure;
use crate::value::{
    abi, blob, holding, in_arena, text, texts, Array, Blob, Borrowed, Call, Func, Holding, Items,
    Own, Shared, Text,
};

/// A request as Hex code sees it, and the answer it writes.
type Raw = Arc<RawRequest>;

pub struct RawRequest {
    /// Locked for a moment at a time, never while the task waits.
    inner: Mutex<Inner>,
    /// Held while a body the server left for the handler is read whole.
    loading: Gate,
}

struct Inner {
    request: Request,
    /// Made by the program, for `Http.test` say, and not read by a server.
    made: bool,
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// What runs on the connection's task once the request is done and
    /// its arena freed (T214): a WebSocket's session, which may last hours.
    later: Option<Shared>,
    /// A body read as it arrived (T215) has been read, by a form or whole.
    taken: bool,
    /// Of a body that a cancelled task was reading whole, what it had read.
    begun: Vec<u8>,
    /// Why such a body cannot be read whole, once that was tried.
    unreadable: Option<i64>,
    /// The answer is given: no one removes a temporary file made after it.
    answered: bool,
    /// The temporary files of the request's form, removed once its answer
    /// is written, or its handler panicked or was cancelled (D205).
    temps: Vec<String>,
    /// The status a body refused by `formData` or `jsonAs` asks for: 413
    /// or 415, 0 when none (D206).
    refusal: u16,
}

fn new_raw(request: Request, made: bool) -> Own<Holding<RawRequest>> {
    let inner = Mutex::new(Inner {
        request,
        made,
        status: 500,
        headers: Vec::new(),
        body: Vec::new(),
        later: None,
        taken: false,
        begun: Vec::new(),
        unreadable: None,
        answered: false,
        temps: Vec::new(),
        refusal: 0,
    });
    holding(Arc::new(RawRequest {
        inner,
        loading: Gate::default(),
    }))
}

/// Runs `f`, which must not wait, with what the request holds.
fn with<T>(raw: &Raw, f: impl FnOnce(&mut Inner) -> T) -> T {
    f(&mut raw.inner.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The pairs `names[i]`, `values[i]`.
pub(crate) fn pairs(names: Items<'_, Text>, values: Items<'_, Text>) -> Vec<(String, String)> {
    (names.iter().zip(values.iter()))
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// A raw request with no connection, for `Http.test` (T77), with the
/// headers `names[i]: values[i]` (T129) and a body of bytes (T215).
#[abi]
pub fn hex_http_raw_new(
    method: &str,
    target: &str,
    body: &[u8],
    names: Items<'_, Text>,
    values: Items<'_, Text>,
) -> Own<Holding<RawRequest>> {
    let request = Request {
        method: method.to_string(),
        target: target.to_string(),
        headers: (names.iter().zip(values.iter()))
            .map(|(name, value)| (name.to_ascii_lowercase(), value.to_string()))
            .collect(),
        body: body.to_vec(),
        streamed: false,
    };
    new_raw(request, true)
}

/// The body of the request, as bytes (T129).
#[abi]
pub fn hex_http_body_bytes(raw: &Raw) -> Own<Blob> {
    with(raw, |inner| blob(&inner.request.body))
}

/// The header names (`names`), lowercased, or values of the request, in
/// order.
#[abi]
pub fn hex_http_request_headers(raw: &Raw, names: bool) -> Own<Array<Text>> {
    with(raw, |inner| {
        let headers = inner.request.headers.iter();
        texts(headers.map(|(n, v)| if names { n.as_str() } else { v }))
    })
}

/// Why a form or a body cannot be read (T215): the numbers
/// `formFailure` gives `Http.hex`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    /// Not a form: `UnsupportedMediaType`, 415.
    Unsupported = 1,
    /// Larger than the limit: `BodyTooLarge`, 413.
    TooLarge = 2,
    /// Not a valid form: `InvalidForm`.
    Invalid = 3,
    TimedOut = 4,
    Closed = 5,
}

/// Where a form reader gets the body.
enum Source {
    /// Read before the handler ran, or made for `Http.test`.
    Memory { body: Vec<u8>, at: usize },
    /// A multipart body read from the connection as the reader asks, after
    /// what others had read of it: a cancelled task, or `bytes` of a body
    /// too large for it.
    Stream { begun: Vec<u8> },
}

enum Kind {
    /// An urlencoded form, read whole.
    Fields(std::collections::VecDeque<Event>),
    Multipart(Multipart),
}

/// `Http.Request.formData` reading a form (T215, D205, D206): the events
/// of [`super::form`] one at a time, with the part, piece or failure of
/// the latest.
pub struct FormReader {
    source: Source,
    kind: Option<Kind>,
    /// Bytes of the body read so far, and the most it may have.
    read: usize,
    max: usize,
    name: String,
    file: Option<(String, String)>,
    piece: Vec<u8>,
    failure: Option<(Failure, String)>,
}

/// How much of a body in memory a reader takes at a time, as a
/// connection would give it.
const PIECE: usize = 64 * 1024;

use super::form::{Event, Multipart};

impl FormReader {
    fn failed(failure: Failure, message: String) -> FormReader {
        FormReader {
            source: Source::Memory {
                body: Vec::new(),
                at: 0,
            },
            kind: None,
            read: 0,
            max: 0,
            name: String::new(),
            file: None,
            piece: Vec::new(),
            failure: Some((failure, message)),
        }
    }

    /// The next event: 0 the end of the form, 1 a part, 2 a piece of it,
    /// 3 its end, 4 a failure.
    fn next(&mut self) -> i64 {
        loop {
            if self.failure.is_some() {
                return 4;
            }
            let event = match self.kind.as_mut() {
                Some(Kind::Fields(events)) => Ok(events.pop_front()),
                Some(Kind::Multipart(reader)) => reader.next_event(),
                None => Ok(Some(Event::Done)),
            };
            match event {
                Ok(Some(Event::Done)) => return 0,
                Ok(Some(Event::Part { name, file })) => {
                    self.name = name;
                    self.file = file;
                    return 1;
                }
                Ok(Some(Event::Data(piece))) => {
                    self.piece = piece;
                    return 2;
                }
                Ok(Some(Event::End)) => return 3,
                Ok(None) => self.pull(),
                Err(message) => self.failure = Some((Failure::Invalid, message)),
            }
        }
    }

    /// Gives the multipart reader the next piece of the body, or its end.
    fn pull(&mut self) {
        let piece = match &mut self.source {
            Source::Memory { body, at } => {
                let end = (*at + PIECE).min(body.len());
                let piece = body[*at..end].to_vec();
                *at = end;
                Ok((!piece.is_empty()).then_some(piece))
            }
            Source::Stream { begun } if !begun.is_empty() => Ok(Some(std::mem::take(begun))),
            Source::Stream { .. } => match super::stream_slot() {
                Some(slot) => slot
                    .with(|stream| stream.read_body())
                    .unwrap_or(Err(super::BodyStop::Cancelled)),
                None => Err(super::BodyStop::Closed),
            },
        };
        let Some(Kind::Multipart(reader)) = self.kind.as_mut() else {
            return;
        };
        match piece {
            Ok(Some(piece)) => {
                self.read += piece.len();
                if self.read > self.max {
                    self.failure = Some((Failure::TooLarge, String::new()));
                } else {
                    reader.push(&piece);
                }
            }
            Ok(None) => reader.end(),
            Err(super::BodyStop::TimedOut) => {
                self.failure = Some((Failure::TimedOut, String::new()));
            }
            // The library unwinds a cancelled task.
            Err(super::BodyStop::Closed | super::BodyStop::Cancelled) => {
                self.failure = Some((Failure::Closed, String::new()));
            }
        }
    }
}

/// The `content-type` of a request, or "".
fn content_type(request: &Request) -> &str {
    request
        .headers
        .iter()
        .find(|(n, _)| n == "content-type")
        .map_or("", |(_, v)| v.as_str())
}

/// Starts reading the request's form (`Http.Request.formData`), with a
/// body of at most `max` bytes.
#[abi]
pub fn hex_http_form_open(raw: &Raw, max: i64) -> Own<Holding<Gated<FormReader>>> {
    let max = usize::try_from(max).unwrap_or(0);
    // Another task may be reading the body whole.
    let streamed = with(raw, |inner| inner.request.streamed);
    let loaded = streamed.then(|| raw.loading.enter());
    if let Some(None) = loaded {
        let closed = FormReader::failed(Failure::Closed, String::new());
        return holding(Arc::new(Gated::new(closed)));
    }
    let reader = {
        with(raw, |inner| {
            let ct = content_type(&inner.request).to_string();
            let media = super::form::media_type(&ct);
            match media.as_str() {
                "application/x-www-form-urlencoded" => {
                    let body = &inner.request.body;
                    if body.len() > max {
                        return FormReader::failed(Failure::TooLarge, String::new());
                    }
                    let mut events = std::collections::VecDeque::new();
                    for (name, value) in super::form::urlencoded(body) {
                        events.push_back(Event::Part { name, file: None });
                        if !value.is_empty() {
                            events.push_back(Event::Data(value.into_bytes()));
                        }
                        events.push_back(Event::End);
                    }
                    events.push_back(Event::Done);
                    FormReader {
                        kind: Some(Kind::Fields(events)),
                        failure: None,
                        ..FormReader::failed(Failure::Invalid, String::new())
                    }
                }
                "multipart/form-data" => {
                    let reader = match Multipart::new(&ct) {
                        Ok(reader) => reader,
                        Err(message) => return FormReader::failed(Failure::Invalid, message),
                    };
                    let source = if inner.request.streamed {
                        // `Http.Request.bytes` waited for the rest in vain.
                        match inner.unreadable {
                            None => {}
                            Some(5) => {
                                return FormReader::failed(Failure::TimedOut, String::new());
                            }
                            Some(_) => return FormReader::failed(Failure::Closed, String::new()),
                        }
                        if inner.taken {
                            return FormReader::failed(
                                Failure::Invalid,
                                "the form was read already: a multipart body is read once, \
                                 as it arrives"
                                    .to_string(),
                            );
                        }
                        inner.taken = true;
                        Source::Stream {
                            begun: std::mem::take(&mut inner.begun),
                        }
                    } else {
                        if inner.request.body.len() > max {
                            return FormReader::failed(Failure::TooLarge, String::new());
                        }
                        Source::Memory {
                            body: inner.request.body.clone(),
                            at: 0,
                        }
                    };
                    FormReader {
                        source,
                        kind: Some(Kind::Multipart(reader)),
                        read: 0,
                        max,
                        name: String::new(),
                        file: None,
                        piece: Vec::new(),
                        failure: None,
                    }
                }
                _ => FormReader::failed(Failure::Unsupported, ct),
            }
        })
    };
    holding(Arc::new(Gated::new(reader)))
}

/// The next event of a form reader (see [`FormReader::next`]).
#[abi]
pub fn hex_http_form_next(reader: &Arc<Gated<FormReader>>) -> i64 {
    reader.with(FormReader::next).unwrap_or(4)
}

/// The latest part's field name (0), file name (1) or content type (2),
/// or the failure's message (3).
#[abi]
pub fn hex_http_form_text(reader: &Arc<Gated<FormReader>>, which: i64) -> Own<Text> {
    let found = reader.with(|r| match which {
        0 => text(&r.name),
        1 => text(r.file.as_ref().map_or("", |(f, _)| f)),
        2 => text(r.file.as_ref().map_or("", |(_, t)| t)),
        _ => text(r.failure.as_ref().map_or("", |(_, m)| m)),
    });
    found.unwrap_or_else(|| text(""))
}

/// Whether the latest part is a file.
#[abi]
pub fn hex_http_form_is_file(reader: &Arc<Gated<FormReader>>) -> bool {
    reader.with(|r| r.file.is_some()).unwrap_or(false)
}

/// The latest piece of a part's contents.
#[abi]
pub fn hex_http_form_piece(reader: &Arc<Gated<FormReader>>) -> Own<Blob> {
    let piece = reader.with(|r| std::mem::take(&mut r.piece));
    blob(&piece.unwrap_or_default())
}

/// What the failure of a form reader was (see [`Failure`]), 0 for none.
/// For a task cancelled while another used the reader, the connection's end.
#[abi]
pub fn hex_http_form_failure(reader: &Arc<Gated<FormReader>>) -> i64 {
    (reader.with(|r| r.failure.as_ref().map_or(0, |(f, _)| *f as i64)))
        .unwrap_or(Failure::Closed as i64)
}

/// Reads a body the server left for the handler (T215) whole, so
/// `Http.Request.bytes` and `text` can give it: 0 once it is in the
/// request, 1 when it is larger than `max` bytes, 2 when the task was
/// cancelled, 3 when a form read it already, 4 when the client went away
/// before its end, 5 when it did not come in time, 6 when the answer is
/// given, so that no one reads from the connection.
#[abi]
pub fn hex_http_body_load(raw: &Raw, max: i64) -> i64 {
    let max = usize::try_from(max).unwrap_or(0);
    if !with(raw, |inner| inner.request.streamed) {
        return 0;
    }
    // One task reads it; another that wants it waits, then finds it here.
    let Some(_loading) = raw.loading.enter() else {
        return 2;
    };
    let before = with(raw, |inner| {
        if !inner.request.streamed {
            return Err(0);
        }
        match inner.unreadable {
            Some(status) => Err(status),
            None if inner.taken => Err(3),
            None => Ok(std::mem::take(&mut inner.begun)),
        }
    });
    let mut body = match before {
        Ok(begun) => begun,
        Err(status) => return status,
    };
    let status = read_whole(&mut body, max);
    with(raw, |inner| match status {
        0 => {
            inner.request.streamed = false;
            inner.request.body = body;
        }
        // The next that wants it goes on from here: one that reads the form
        // when the body is too large for memory, too (D479).
        1 | 2 => inner.begun = body,
        _ => inner.unreadable = Some(status),
    });
    status
}

/// Reads the rest of the body the server left for the handler into `body`,
/// which has its beginning; gives the status [`hex_http_body_load`] gives.
fn read_whole(body: &mut Vec<u8>, max: usize) -> i64 {
    let Some(slot) = super::stream_slot() else {
        return 6;
    };
    if body.len() > max {
        return 1;
    }
    loop {
        match slot.with(|stream| stream.read_body()) {
            Some(Ok(Some(piece))) => {
                body.extend_from_slice(&piece);
                if body.len() > max {
                    return 1;
                }
            }
            Some(Ok(None)) => return 0,
            Some(Err(super::BodyStop::TimedOut)) => return 5,
            Some(Err(super::BodyStop::Closed)) => return 4,
            // Cancelled, or the stream of a request that has ended.
            Some(Err(super::BodyStop::Cancelled)) => return 2,
            None if crate::scope::cancelled() => return 2,
            None => return 6,
        }
    }
}

/// Keeps `path`, a temporary file of the request's form, to be removed
/// once its answer is written (D205); or gives `false` when no server read
/// the request, or its answer is given, so that nothing would remove the
/// file. Asked before the file is made and after, as the answer may be
/// given in between.
#[abi]
pub fn hex_http_keeps_temp(raw: &Raw, path: &str) -> bool {
    with(raw, |inner| {
        let keeps = !inner.made && !inner.answered;
        if keeps && !inner.temps.iter().any(|kept| kept == path) {
            inner.temps.push(path.to_string());
        }
        keeps
    })
}

/// Records the status a refused body asks for (413 or 415), or with 0,
/// gives the one recorded (D206).
#[abi]
pub fn hex_http_refusal(raw: &Raw, status: i64) -> i64 {
    with(raw, |inner| {
        if status != 0 {
            inner.refusal = u16::try_from(status).unwrap_or(0);
        }
        i64::from(inner.refusal)
    })
}

/// Whether the request's answer can be written as it is made
/// (`Http.stream`): not under `Http.test`.
#[abi]
pub fn hex_http_streamable() -> bool {
    super::stream_slot().is_some()
}

/// Whether the client can tell then that it has all of the answer
/// (`Http.html`, T129): not in HTTP/1.0.
#[abi]
pub fn hex_http_framed() -> bool {
    super::stream_slot()
        .and_then(|slot| slot.with(|stream| stream.framed()))
        .unwrap_or(false)
}

/// `Http` after a WebSocket's `101` (T214): keeps `closure` to run, through
/// `call`, on this connection's task once the request is done and its arena
/// freed, so a session that lasts hours does not hold the request's memory.
#[abi]
pub fn hex_http_later(raw: &Raw, closure: Borrowed<'_, Func>, call: Call) {
    let later = Shared::new(closure.to_own(), call);
    with(raw, |inner| inner.later = Some(later));
}

/// Whether the request's connection can become a WebSocket
/// (`Http.WebSocket.upgrade`, T214): HTTP/1.1, not under `Http.test` or
/// HTTP/2, and nothing of the answer sent yet.
#[abi]
pub fn hex_http_upgradable() -> bool {
    super::stream_slot()
        .and_then(|slot| slot.with(|stream| stream.upgradable()))
        .unwrap_or(false)
}

/// Writes the answer's head of `status` and the headers `names[i]:
/// values[i]` first, then `part`; gives whether it went out.
#[abi]
pub fn hex_http_stream_write(
    status: i64,
    names: Items<'_, Text>,
    values: Items<'_, Text>,
    part: &[u8],
) -> bool {
    let Some(slot) = super::stream_slot() else {
        return false;
    };
    let headers = pairs(names, values);
    let status = u16::try_from(status).unwrap_or(0);
    slot.with(|stream| stream.write(status, &headers, part))
        .unwrap_or(false)
}

/// Ends the answer written with [`hex_http_stream_write`].
#[abi]
pub fn hex_http_stream_end() -> bool {
    super::stream_slot()
        .and_then(|slot| slot.with(|stream| stream.finish()))
        .unwrap_or(false)
}

#[abi]
pub fn hex_http_method(raw: &Raw) -> Own<Text> {
    with(raw, |inner| text(&inner.request.method))
}

/// The path of the request, without its query: also of an absolute
/// target, `http://host/path`.
#[abi]
pub fn hex_http_path(raw: &Raw) -> Own<Text> {
    with(raw, |inner| text(path(&inner.request.target)))
}

/// The query of the request, after `?` and before any `#`, or `""`
/// (T172: the query fields of a typed route).
#[abi]
pub fn hex_http_query(raw: &Raw) -> Own<Text> {
    with(raw, |inner| text(query(&inner.request.target)))
}

/// The body, as text; bytes that are not UTF-8 read as U+FFFD.
#[abi]
pub fn hex_http_body(raw: &Raw) -> Own<Text> {
    with(raw, |inner| {
        text(&String::from_utf8_lossy(&inner.request.body))
    })
}

#[abi]
pub fn hex_http_set_status(raw: &Raw, status: i64) {
    let status = u16::try_from(status).unwrap_or(0);
    with(raw, |inner| inner.status = status)
}

#[abi]
pub fn hex_http_add_header(raw: &Raw, name: &str, value: &str) {
    let header = (name.to_string(), value.to_string());
    with(raw, |inner| inner.headers.push(header));
}

#[abi]
pub fn hex_http_set_body(raw: &Raw, body: &[u8]) {
    let body = body.to_vec();
    with(raw, |inner| inner.body = body);
}

/// `text` with its `%XX` escapes decoded. An escape that is not two hex
/// digits stays as it is; bytes that are not UTF-8 read as U+FFFD.
#[abi]
pub fn hex_http_decode(s: &str) -> Own<Text> {
    text(&decode(s))
}

pub fn path(target: &str) -> &str {
    let target = match target.split_once("://") {
        // `http://host/path?q`: from the path on.
        Some((scheme, rest)) if !scheme.contains('/') => {
            rest.find('/').map_or("/", |at| &rest[at..])
        }
        _ => target,
    };
    target.split(['?', '#']).next().unwrap_or("")
}

pub fn query(target: &str) -> &str {
    let target = target.split('#').next().unwrap_or("");
    target.split_once('?').map_or("", |(_, query)| query)
}

pub fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%' {
            if let (Some(Some(hi)), Some(Some(lo))) = (
                bytes.get(i + 1).map(|b| hex(*b)),
                bytes.get(i + 2).map(|b| hex(*b)),
            ) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

thread_local! {
    /// The error of the last `hex_http_serve` on this thread.
    static PROBLEM: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The text of the last error `hex_http_serve` gave.
#[abi]
pub fn hex_http_problem() -> Own<Text> {
    PROBLEM.with(|p| text(&p.borrow()))
}

/// `Http.serve`: serves on `port` until a shutdown, calling `closure` with
/// a raw request for each request, through `call`. Takes over the closure.
/// Gives 0 once shut down, 1 when the port cannot be bound and 2 for
/// another error, whose text [`hex_http_problem`] gives.
#[abi]
pub fn hex_http_serve(port: i64, closure: Own<Func>, call: Call) -> i64 {
    serve(port, None, None, closure, call)
}

/// `Http.serveLocal`, for `hex verify --play` (stdlib §7): [`hex_http_serve`]
/// on 127.0.0.1 alone. Once it listens, `announce` is written to standard
/// error with `{address}` replaced by `http://127.0.0.1:<port>`, the port
/// the system gave for 0 included. It does not return: the program exits
/// with status 0 when the server is shut down, as the player runs until
/// it is interrupted, and with 1 and the reason on standard error when it
/// cannot listen. Takes over `announce` and the closure.
#[abi]
pub fn hex_http_serve_local(port: i64, announce: Own<Text>, closure: Own<Func>, call: Call) -> i64 {
    let status = serve(port, None, Some(announce), closure, call);
    crate::io::flush_stdout();
    if status != 0 {
        let problem = PROBLEM.with(|p| p.borrow().clone());
        let line = format!("hex verify: cannot listen on 127.0.0.1:{port}: {problem}\n");
        crate::io::write_stderr(line.as_bytes());
        std::process::exit(1);
    }
    std::process::exit(0);
}

/// `Http.serve(~tls)`: [`hex_http_serve`] over TLS, with the certificate
/// of the `Tls` context `context`. Takes over the context and the closure.
#[abi]
pub fn hex_http_serve_tls(
    port: i64,
    context: Own<Holding<crate::tls::Context>>,
    closure: Own<Func>,
    call: Call,
) -> i64 {
    let config = context.held().0.clone();
    drop(context);
    serve(port, Some(config), None, closure, call)
}

/// Serves on `port`, over TLS with `tls`, as [`hex_http_serve`] says: on
/// every address, or with `announce` on 127.0.0.1 alone, writing it once
/// the port is bound (see [`hex_http_serve_local`]).
fn serve(
    port: i64,
    tls: Option<Arc<rustls::ServerConfig>>,
    announce: Option<Own<Text>>,
    closure: Own<Func>,
    call: Call,
) -> i64 {
    // A server runs until it is stopped: what the program printed before,
    // such as `listening on :8080`, must not wait in the buffer until then
    // when standard output is a pipe (T79).
    crate::io::flush_stdout();
    let closure = Shared::new(closure, call);
    let fail = |status: i64, error: std::io::Error| {
        PROBLEM.with(|p| *p.borrow_mut() = error.to_string());
        status
    };
    let server = match u16::try_from(port)
        .map_err(|_| std::io::Error::other(format!("{port} is not a port")))
        .and_then(|port| match announce {
            Some(_) => super::bind_loopback(port),
            None => super::bind(port),
        }) {
        Ok(server) => server,
        Err(error) => {
            return fail(1, error);
        }
    };
    let server = match &tls {
        Some(config) => server.with_tls(config),
        None => server,
    };
    if let Some(announce) = &announce {
        let address = format!("http://127.0.0.1:{}", server.state.port);
        let line = format!("{}\n", announce.replace("{address}", &address));
        crate::io::write_stderr(line.as_bytes());
    }
    match answer_with(server, Limits::default(), closure) {
        Ok(()) => 0,
        Err(error) => fail(2, error),
    }
}

/// Serves on `server` until a shutdown, answering each request with
/// `closure`. A connection may outlive the server, and call it after this
/// returns: each holds the handler, which holds the closure.
fn answer_with(server: super::Server, limits: Limits, closure: Shared) -> std::io::Result<()> {
    server.serve(limits, Arc::new(move |request| run(&closure, request)))
}

/// Runs the closure for one request.
fn run(closure: &Shared, request: Request) -> Response {
    // The request is the raw request's from here on, not a copy (R17).
    let raw = new_raw(request, false);
    // Everything the request allocates goes in an arena, freed in one step
    // once the answer is taken (T87, D65); the raw request is on the heap.
    let (finished, answer, method, target, later) = in_arena(|| {
        let finished = closure.run_with(raw.borrow().to_own());
        // The files of a form (D205): here, as a client that leaves cancels
        // the handler wherever it is, also as it removed them.
        let temps = with(raw.held(), |inner| {
            inner.answered = true;
            std::mem::take(&mut inner.temps)
        });
        if !temps.is_empty() {
            crate::blocking::blocking_always(move || {
                for path in temps {
                    let _ = std::fs::remove_file(path);
                }
            });
        }
        let taken = with(raw.held(), |inner| {
            let later = inner.later.take();
            let answer = Response {
                status: inner.status,
                headers: std::mem::take(&mut inner.headers),
                body: std::mem::take(&mut inner.body),
            };
            if finished {
                return (finished, answer, String::new(), String::new(), later);
            }
            // What the log says of a request that failed.
            let request = &inner.request;
            (
                finished,
                answer,
                request.method.clone(),
                request.target.clone(),
                later,
            )
        });
        drop(raw);
        taken
    });
    if let Some(later) = later {
        // A WebSocket's session logs its own panics; one cancelled by a
        // shutdown has nothing to say.
        if !later.run() {
            let _ = take_failure();
        }
    }
    if finished {
        return answer;
    }
    // A panic, or a cancellation, which has none.
    let path = path(&target).to_string();
    let mut fields = vec![("method", method), ("path", path)];
    match take_failure() {
        Some(failure) => {
            fields.push(("panic", failure.message.clone()));
            if let Some(at) = failure
                .text
                .lines()
                .find_map(|l| l.trim().strip_prefix("at "))
            {
                fields.push(("at", at.to_string()));
            }
            crate::log::entry("ERROR", "request panicked", &fields);
        }
        None => crate::log::entry("ERROR", "request cancelled", &fields),
    }
    Response::text(500, "internal server error")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer sent in pieces since before the shutdown keeps its
    /// connection, so the request sent after it calls the closure, once the
    /// grace time is over and the server has given up its own reference.
    #[test]
    fn a_request_that_outlives_the_server_keeps_the_closure() {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};
        let _lock = crate::object::test_lock();
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        const GRACE: Duration = Duration::from_millis(100);
        crate::sched::run(2, || {
            let server = crate::http::bind_loopback(0).unwrap();
            let (port, stop) = (server.port(), server.shutdown_handle());
            let (closure, call) = crate::value::testing::closure(move || {
                if CALLS.fetch_add(1, Ordering::AcqRel) > 0 {
                    return;
                }
                let slot = crate::http::stream_slot().unwrap();
                assert_eq!(slot.with(|s| s.write(200, &[], b"slow")), Some(true));
                stop.shutdown();
                // Longer than the grace time, whatever is cancelled.
                let until = Instant::now() + GRACE * 3;
                while Instant::now() < until {
                    crate::reactor::sleep(Duration::from_millis(10));
                }
                assert_eq!(slot.with(|s| s.finish()), Some(true));
            });
            let client = std::thread::spawn(move || {
                let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                let request = b"GET / HTTP/1.1\r\nhost: x\r\n\r\n";
                stream.write_all(&request.repeat(2)).unwrap();
                let _ = stream.read_to_end(&mut Vec::new());
            });
            let limits = Limits {
                grace_time: GRACE,
                ..Limits::default()
            };
            answer_with(server, limits, Shared::new(closure, call)).unwrap();
            // Not joined before the server returns, nor on its thread after.
            drop(client);
        })
        .unwrap();
        assert_eq!(CALLS.load(Ordering::Acquire), 2);
    }

    /// What runs after a request, as a WebSocket's session does, is a
    /// closure of its own, which any task may count references to.
    #[test]
    fn what_runs_later_is_kept_until_the_request_is_done() {
        use crate::value::testing::{closure, closure_with, is_shared};
        let _lock = crate::object::test_lock();
        static RAN: Mutex<Vec<&str>> = Mutex::new(Vec::new());
        crate::sched::run(1, || {
            let (handler, call) = closure_with(|raw: &Raw| {
                let (later, call) = closure(|| RAN.lock().unwrap().push("later"));
                hex_http_later(raw, later.borrow(), call);
                assert!(is_shared(&later));
                drop(later);
                RAN.lock().unwrap().push("handler");
            });
            run(&Shared::new(handler, call), request(false));
        })
        .unwrap();
        assert_eq!(*RAN.lock().unwrap(), ["handler", "later"]);
    }

    /// A connection whose task cannot start is closed, and the server goes
    /// on: it neither waits for that connection nor counts it.
    #[test]
    fn a_connection_that_cannot_start_is_closed() {
        use std::io::{Read, Write};
        let _lock = crate::object::test_lock();
        // One worker, as the failure is asked for on its thread.
        crate::sched::run(1, || {
            let server = crate::http::bind_loopback(0).unwrap();
            let (port, stop) = (server.port(), server.shutdown_handle());
            let state = server.state.clone();
            let ask = move || {
                let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                let _ = stream.write_all(b"GET / HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n");
                let mut answer = Vec::new();
                let _ = stream.read_to_end(&mut answer);
                answer
            };
            let client = std::thread::spawn(move || {
                let answers = [ask(), ask()];
                stop.shutdown();
                answers
            });
            crate::sched::FAIL_SPAWN.set(true);
            let (closure, call) = crate::value::testing::closure(|| ());
            answer_with(server, Limits::default(), Shared::new(closure, call)).unwrap();
            assert_eq!(state.busy.load(std::sync::atomic::Ordering::Acquire), 0);
            let [refused, answered] = client.join().unwrap();
            assert_eq!(refused, b"");
            assert!(answered.starts_with(b"HTTP/1.1 "));
        })
        .unwrap();
    }

    fn request(streamed: bool) -> Request {
        let form = "multipart/form-data; boundary=x";
        Request {
            method: "POST".to_string(),
            target: "/".to_string(),
            headers: vec![("content-type".to_string(), form.to_string())],
            body: Vec::new(),
            streamed,
        }
    }

    /// A body that arrives in two pieces, each after a wait. `check` runs
    /// after each wait, where a task may be on another thread than before.
    struct Slow<'a> {
        pieces: Vec<&'static [u8]>,
        check: &'a (dyn Fn() + Sync),
    }

    impl crate::http::Stream for Slow<'_> {
        fn write(&mut self, _: u16, _: &[(String, String)], _: &[u8]) -> bool {
            false
        }
        fn finish(&mut self) -> bool {
            false
        }
        fn read_body(&mut self) -> Result<Option<Vec<u8>>, crate::http::BodyStop> {
            crate::reactor::sleep(std::time::Duration::from_millis(20));
            (self.check)();
            Ok(self.pieces.pop().map(<[u8]>::to_vec))
        }
    }

    const BODY: [&[u8]; 2] = [
        b"\r\nhello\r\n--x--\r\n",
        b"--x\r\ncontent-disposition: form-data; name=\"a\"\r\n",
    ];

    /// Runs `first` with a request whose body arrives as [`BODY`], and
    /// `second` on another task while `first` waits for it, both on one
    /// worker: a second task that held the thread up would stop both for
    /// ever, so the test ends with a failure after a while.
    fn at_once(first: fn(&Raw), second: fn(&Raw)) {
        use std::sync::atomic::{AtomicBool, Ordering};
        let _lock = crate::object::test_lock();
        let done = Arc::new(AtomicBool::new(false));
        let watched = done.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(20));
            if !watched.load(Ordering::Acquire) {
                eprintln!("two tasks with one request hold each other up");
                std::process::abort();
            }
        });
        crate::sched::run(1, move || {
            let raw = new_raw(request(true), false);
            let raw: Raw = raw.held().clone();
            let ended = Arc::new(AtomicBool::new(false));
            let check = || assert!(raw.inner.try_lock().is_ok(), "the request is locked");
            let mut stream = Slow {
                pieces: BODY.to_vec(),
                check: &check,
            };
            let handler: crate::http::Handler = {
                let (raw, ended) = (raw.clone(), ended.clone());
                Arc::new(move |_| {
                    let (other, ended) = (raw.clone(), ended.clone());
                    let scope = crate::scope::Cancel::inside();
                    crate::sched::spawn(move || {
                        crate::reactor::sleep(std::time::Duration::from_millis(5));
                        scope.run(|| second(&other));
                        ended.store(true, Ordering::Release);
                    })
                    .unwrap();
                    first(&raw);
                    Response::text(200, "")
                })
            };
            crate::http::with_stream(&handler, request(true), &mut stream);
            while !ended.load(Ordering::Acquire) {
                crate::reactor::sleep(std::time::Duration::from_millis(1));
            }
        })
        .unwrap();
        done.store(true, Ordering::Release);
    }

    #[test]
    fn two_tasks_may_read_one_body() {
        fn read(raw: &Raw) {
            assert_eq!(hex_http_body_load(raw, 1000), 0);
            let whole = [BODY[1], BODY[0]].concat();
            assert_eq!(*hex_http_body_bytes(raw), *whole);
        }
        at_once(read, read);
    }

    #[test]
    fn a_form_waits_for_the_body_another_task_reads() {
        at_once(
            |raw| assert_eq!(hex_http_body_load(raw, 1000), 0),
            |raw| {
                let form = hex_http_form_open(raw, 1000);
                assert_eq!(hex_http_form_next(form.held()), 1);
                assert_eq!(&*hex_http_form_text(form.held(), 0), "a");
            },
        );
    }

    #[test]
    fn two_tasks_may_use_one_form() {
        static FORM: Mutex<Option<Arc<Gated<FormReader>>>> = Mutex::new(None);
        at_once(
            |raw| {
                let form = hex_http_form_open(raw, 1000);
                *FORM.lock().unwrap() = Some(form.held().clone());
                assert_eq!(hex_http_form_next(form.held()), 1);
            },
            |_| {
                let form = FORM.lock().unwrap().take().unwrap();
                // Once the first has its event, not before.
                assert_eq!(&*hex_http_form_text(&form, 0), "a");
            },
        );
    }

    #[test]
    fn paths_and_escapes() {
        assert_eq!(path("/todos?done=true"), "/todos");
        assert_eq!(path("/a#frag"), "/a");
        assert_eq!(path("http://example.com/x/y?z"), "/x/y");
        assert_eq!(path("http://example.com"), "/");
        assert_eq!(path("/a/b://c"), "/a/b://c");
        assert_eq!(query("/todos?done=true&q=a#frag"), "done=true&q=a");
        assert_eq!(query("/todos"), "");
        assert_eq!(query("/todos#a?b"), "");
        assert_eq!(decode("a%20b%2Fc"), "a b/c");
        assert_eq!(decode("%E2%9C%93"), "✓");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz%4"), "%zz%4");
        assert_eq!(decode("%FF"), "\u{fffd}");
    }
}
