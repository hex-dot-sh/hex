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
use crate::object::{alloc_heap, hex_dec, hex_inc, Header, RELEASE};
use crate::string::{bytes, hex_string_new};
use crate::unwind::{enter, take_failure, Entry};

/// A request as Hex code sees it, and the answer it writes.
#[repr(C)]
struct Raw {
    header: Header,
    inner: *mut Mutex<Inner>,
}

struct Inner {
    request: Request,
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// What runs on the connection's task once the request is done and
    /// its arena freed (T214): a WebSocket's session, which may last hours.
    later: Option<Later>,
}

/// A closure `() => unit` and the compiler's function that calls it, held
/// until it runs.
struct Later {
    closure: *mut Header,
    call: Entry,
}

impl Later {
    /// Runs the closure; false when it panicked or was cancelled.
    fn run(self) -> bool {
        let Later { closure, call } = self;
        std::mem::forget(self);
        // SAFETY: the call takes over the reference this held.
        unsafe { enter(call, closure as usize, 0) }.is_some()
    }
}

impl Drop for Later {
    fn drop(&mut self) {
        // SAFETY: the reference this holds, to a closure that never ran.
        unsafe { hex_dec(self.closure) };
    }
}

unsafe extern "C" fn drop_raw(object: *mut Header, mode: u64) {
    if mode == RELEASE {
        // SAFETY: the box `new_raw` made, freed with the object.
        unsafe { drop(Box::from_raw((*object.cast::<Raw>()).inner)) };
    }
}

fn new_raw(request: Request) -> *mut Header {
    let inner = Box::into_raw(Box::new(Mutex::new(Inner {
        request,
        status: 500,
        headers: Vec::new(),
        body: Vec::new(),
        later: None,
    })));
    // SAFETY: the size of a `Raw`, whose drop function is `drop_raw`.
    unsafe {
        let object = alloc_heap(std::mem::size_of::<Raw>() as u64, Some(drop_raw));
        (&raw mut (*object.cast::<Raw>()).inner).write(inner);
        object
    }
}

/// # Safety
///
/// `raw` must be a live raw request.
unsafe fn with<T>(raw: *mut Header, f: impl FnOnce(&mut Inner) -> T) -> T {
    let inner = unsafe { &*(*raw.cast::<Raw>()).inner };
    f(&mut inner.lock().unwrap_or_else(|e| e.into_inner()))
}

fn text(s: &str) -> *mut Header {
    // SAFETY: valid UTF-8 of that length.
    unsafe { hex_string_new(s.as_ptr(), s.len() as u64) }
}

/// # Safety
///
/// `s` must be a live string.
pub(crate) unsafe fn str_of<V: crate::string::Value>(s: &V) -> &str {
    // SAFETY: a string's bytes are UTF-8.
    unsafe { std::str::from_utf8_unchecked(bytes(s)) }
}

/// A raw request with no connection, for `Http.test` (T77), with the
/// headers `names[i]: values[i]` (T129).
///
/// # Safety
///
/// The arguments must be live strings and arrays of strings.
#[no_mangle]
pub unsafe extern "C" fn hex_http_raw_new(
    method: *const Header,
    target: *const Header,
    body: *const Header,
    names: *const Header,
    values: *const Header,
) -> *mut Header {
    use crate::array::{len, object_at};
    let request = unsafe {
        Request {
            method: str_of(&method).to_string(),
            target: str_of(&target).to_string(),
            headers: (0..len(names).min(len(values)))
                .map(|i| {
                    (
                        str_of(&object_at(names, i)).to_ascii_lowercase(),
                        str_of(&object_at(values, i)).to_string(),
                    )
                })
                .collect(),
            body: bytes(&body).to_vec(),
        }
    };
    new_raw(request)
}

/// The body of the request, as bytes (T129).
///
/// # Safety
///
/// `raw` must be a live raw request.
#[no_mangle]
pub unsafe extern "C" fn hex_http_body_bytes(raw: *mut Header) -> *mut Header {
    unsafe {
        with(raw, |inner| {
            let body = &inner.request.body;
            crate::bytes::hex_bytes_new(body.as_ptr(), body.len() as u64)
        })
    }
}

/// The header names (`names`), lowercased, or values of the request, in
/// order.
///
/// # Safety
///
/// `raw` must be a live raw request.
#[no_mangle]
pub unsafe extern "C" fn hex_http_request_headers(raw: *mut Header, names: bool) -> *mut Header {
    unsafe {
        with(raw, |inner| {
            let items: Vec<*mut Header> = inner
                .request
                .headers
                .iter()
                .map(|(n, v)| text(if names { n } else { v }))
                .collect();
            crate::array::of_objects(&items)
        })
    }
}

/// The fields of the request's form (`Http.Request.formData`): their names
/// (`field` 0) or values (1), or, for 2, why the body is not a form, in
/// an array of one, empty when it is.
///
/// # Safety
///
/// `raw` must be a live raw request.
#[no_mangle]
pub unsafe extern "C" fn hex_http_form(raw: *mut Header, field: i64) -> *mut Header {
    unsafe {
        with(raw, |inner| {
            let content_type = inner
                .request
                .headers
                .iter()
                .find(|(n, _)| n == "content-type")
                .map_or("", |(_, v)| v.as_str());
            let parsed = super::form::fields(content_type, &inner.request.body);
            let items: Vec<*mut Header> = match (parsed, field) {
                (Ok(fields), 0) => fields.iter().map(|(n, _)| text(n)).collect(),
                (Ok(fields), 1) => fields.iter().map(|(_, v)| text(v)).collect(),
                (Err(problem), 2) => vec![text(&problem)],
                _ => Vec::new(),
            };
            crate::array::of_objects(&items)
        })
    }
}

/// Whether the request's answer can be written as it is made
/// (`Http.html`, T129): not under `Http.test`, nor to HTTP/1.0.
#[no_mangle]
pub extern "C" fn hex_http_streamable() -> bool {
    super::stream_slot().is_some()
}

/// `Http` after a WebSocket's `101` (T214): keeps `closure` to run, through
/// `call`, on this connection's task once the request is done and its arena
/// freed, so a session that lasts hours does not hold the request's memory.
///
/// # Safety
///
/// `raw` must be a live raw request, `closure` a live closure `() => unit`
/// and `call` the compiler's function that calls one.
#[no_mangle]
pub unsafe extern "C" fn hex_http_later(raw: *mut Header, closure: *mut Header, call: u64) {
    // SAFETY: the compiler gives the address of a function of `Entry`'s
    // convention.
    let call = unsafe { std::mem::transmute::<u64, Entry>(call) };
    // SAFETY: a live closure, borrowed; the copy is a reference of its own.
    let closure = unsafe { crate::arena::out_of_arenas(closure) };
    let later = Later { closure, call };
    // SAFETY: a live raw request.
    unsafe { with(raw, |inner| inner.later = Some(later)) };
}

/// Whether the request's connection can become a WebSocket
/// (`Http.WebSocket.upgrade`, T214): HTTP/1.1, not under `Http.test` or
/// HTTP/2, and nothing of the answer sent yet.
#[no_mangle]
pub extern "C" fn hex_http_upgradable() -> bool {
    super::stream_slot()
        .and_then(|slot| slot.with(|stream| stream.upgradable()))
        .unwrap_or(false)
}

/// Writes the answer's head of `status` and the headers `names[i]:
/// values[i]` first, then `part`; gives whether it went out.
///
/// # Safety
///
/// The arrays must be live arrays of strings, `part` live bytes.
#[no_mangle]
pub unsafe extern "C" fn hex_http_stream_write(
    status: i64,
    names: *const Header,
    values: *const Header,
    part: *const Header,
) -> bool {
    use crate::array::{len, object_at};
    let Some(slot) = super::stream_slot() else {
        return false;
    };
    let headers: Vec<(String, String)> = unsafe {
        (0..len(names).min(len(values)))
            .map(|i| {
                (
                    str_of(&object_at(names, i)).to_string(),
                    str_of(&object_at(values, i)).to_string(),
                )
            })
            .collect()
    };
    let status = u16::try_from(status).unwrap_or(0);
    let part = unsafe { crate::bytes::bytes(part) };
    slot.with(|stream| stream.write(status, &headers, part))
        .unwrap_or(false)
}

/// Ends the answer written with [`hex_http_stream_write`].
#[no_mangle]
pub extern "C" fn hex_http_stream_end() -> bool {
    super::stream_slot()
        .and_then(|slot| slot.with(|stream| stream.finish()))
        .unwrap_or(false)
}

/// # Safety
///
/// `raw` must be a live raw request.
#[no_mangle]
pub unsafe extern "C" fn hex_http_method(raw: *mut Header) -> *mut Header {
    unsafe { with(raw, |inner| text(&inner.request.method)) }
}

/// The path of the request, without its query: also of an absolute
/// target, `http://host/path`.
///
/// # Safety
///
/// `raw` must be a live raw request.
#[no_mangle]
pub unsafe extern "C" fn hex_http_path(raw: *mut Header) -> *mut Header {
    unsafe { with(raw, |inner| text(path(&inner.request.target))) }
}

/// The query of the request, after `?` and before any `#`, or `""`
/// (T172: the query fields of a typed route).
///
/// # Safety
///
/// `raw` must be a live raw request.
#[no_mangle]
pub unsafe extern "C" fn hex_http_query(raw: *mut Header) -> *mut Header {
    unsafe { with(raw, |inner| text(query(&inner.request.target))) }
}

/// The body, as text; bytes that are not UTF-8 read as U+FFFD.
///
/// # Safety
///
/// `raw` must be a live raw request.
#[no_mangle]
pub unsafe extern "C" fn hex_http_body(raw: *mut Header) -> *mut Header {
    unsafe {
        with(raw, |inner| {
            text(&String::from_utf8_lossy(&inner.request.body))
        })
    }
}

/// # Safety
///
/// `raw` must be a live raw request.
#[no_mangle]
pub unsafe extern "C" fn hex_http_set_status(raw: *mut Header, status: i64) {
    let status = u16::try_from(status).unwrap_or(0);
    unsafe { with(raw, |inner| inner.status = status) }
}

/// # Safety
///
/// `raw` must be a live raw request, `name` and `value` live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_http_add_header(
    raw: *mut Header,
    name: *const Header,
    value: *const Header,
) {
    let (name, value) = unsafe { (str_of(&name).to_string(), str_of(&value).to_string()) };
    unsafe { with(raw, |inner| inner.headers.push((name, value))) }
}

/// # Safety
///
/// `raw` must be a live raw request, `body` live bytes.
#[no_mangle]
pub unsafe extern "C" fn hex_http_set_body(raw: *mut Header, body: *const Header) {
    let body = unsafe { crate::bytes::bytes(body) }.to_vec();
    unsafe { with(raw, |inner| inner.body = body) }
}

/// `text` with its `%XX` escapes decoded. An escape that is not two hex
/// digits stays as it is; bytes that are not UTF-8 read as U+FFFD.
///
/// # Safety
///
/// `s` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_http_decode(s: *const Header) -> *mut Header {
    text(&decode(unsafe { str_of(&s) }))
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
#[no_mangle]
pub extern "C" fn hex_http_problem() -> *mut Header {
    PROBLEM.with(|p| text(&p.borrow()))
}

/// A closure shared between connection tasks.
#[derive(Clone, Copy)]
struct Closure(*mut Header, Entry);

// SAFETY: the closure is shared (D41) before any other task gets it.
unsafe impl Send for Closure {}
unsafe impl Sync for Closure {}

/// `Http.serve`: serves on `port` until a shutdown, calling `closure` with
/// a raw request for each request, through `call`. Takes over the closure.
/// Gives 0 once shut down, 1 when the port cannot be bound and 2 for
/// another error, whose text [`hex_http_problem`] gives.
///
/// # Safety
///
/// `closure` must be a live closure that `call` runs with a raw request.
#[no_mangle]
pub unsafe extern "C" fn hex_http_serve(port: i64, closure: *mut Header, call: u64) -> i64 {
    serve(port, None, closure, call)
}

/// `Http.serve(~tls)`: [`hex_http_serve`] over TLS, with the certificate
/// of the `Tls` context `context`. Takes over the context and the closure.
///
/// # Safety
///
/// As for [`hex_http_serve`]; `context` must be a live `Tls` context.
#[no_mangle]
pub unsafe extern "C" fn hex_http_serve_tls(
    port: i64,
    context: *mut Header,
    closure: *mut Header,
    call: u64,
) -> i64 {
    let config = crate::tls::config_of(context);
    hex_dec(context);
    serve(port, Some(config), closure, call)
}

/// Serves on `port`, over TLS with `tls`, as [`hex_http_serve`] says.
unsafe fn serve(
    port: i64,
    tls: Option<Arc<rustls::ServerConfig>>,
    closure: *mut Header,
    call: u64,
) -> i64 {
    // A server runs until it is stopped: what the program printed before,
    // such as `listening on :8080`, must not wait in the buffer until then
    // when standard output is a pipe (T79).
    crate::io::flush_stdout();
    // Shared between the connection tasks (D41), out of any arena first
    // (T87).
    let closure = unsafe {
        let out = crate::arena::out_of_arenas(closure);
        hex_dec(closure);
        crate::object::hex_share(out);
        out
    };
    // SAFETY: the compiler gives the address of a function of `Entry`'s
    // convention.
    let call: Entry = unsafe { std::mem::transmute::<u64, Entry>(call) };
    let shared = Closure(closure, call);
    let fail = |status: i64, error: std::io::Error| {
        PROBLEM.with(|p| *p.borrow_mut() = error.to_string());
        status
    };
    let server = match u16::try_from(port)
        .map_err(|_| std::io::Error::other(format!("{port} is not a port")))
        .and_then(super::bind)
    {
        Ok(server) => server,
        Err(error) => {
            unsafe { hex_dec(closure) };
            return fail(1, error);
        }
    };
    let server = match &tls {
        Some(config) => server.with_tls(config),
        None => server,
    };
    let handler = Arc::new(move |request: Request| run(shared, request));
    let served = server.serve(Limits::default(), handler);
    unsafe { hex_dec(closure) };
    match served {
        Ok(()) => 0,
        Err(error) => fail(2, error),
    }
}

/// Runs the closure for one request.
fn run(closure: Closure, request: Request) -> Response {
    let Closure(closure, call) = closure;
    // The request is the raw request's from here on, not a copy (R17).
    let raw = new_raw(request);
    // Everything the request allocates goes in an arena, freed in one step
    // once the answer is taken (T87, D65); the raw request is on the heap.
    // SAFETY: left below, on this task, with no arena inside it left over.
    let arena = unsafe { crate::arena::enter() };
    // SAFETY: the call takes over a reference to the closure and to the
    // raw request; this keeps one of each.
    let finished = unsafe {
        hex_inc(closure);
        hex_inc(raw);
        enter(call, closure as usize, raw as usize)
    };
    let (answer, method, target, later) = unsafe {
        with(raw, |inner| {
            let later = inner.later.take();
            let answer = Response {
                status: inner.status,
                headers: std::mem::take(&mut inner.headers),
                body: std::mem::take(&mut inner.body),
            };
            if finished.is_some() {
                return (answer, String::new(), String::new(), later);
            }
            // What the log says of a request that failed.
            let request = &inner.request;
            (
                answer,
                request.method.clone(),
                request.target.clone(),
                later,
            )
        })
    };
    unsafe { hex_dec(raw) };
    if let Some(arena) = arena {
        // SAFETY: the arena entered above, the innermost: the request's
        // code has returned or unwound.
        unsafe { crate::arena::leave(arena) };
    }
    if let Some(later) = later {
        // A WebSocket's session logs its own panics; one cancelled by a
        // shutdown has nothing to say.
        if !later.run() {
            let _ = take_failure();
        }
    }
    if finished.is_some() {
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
