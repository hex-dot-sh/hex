//! WebSockets on the HTTP/1.1 server (T214, D200, RFC 6455), as
//! `Http.WebSocket` uses them.
//!
//! - **Handshake:** `lib/hex/Http.hex` checks the request and writes the
//!   `101` answer's headers, with the `sec-websocket-accept` that
//!   [`hex_ws_accept_key`] makes with SHA-1 and base64 (D200 (f)). The
//!   server then hands the connection over ([`super::Stream::upgrade`]):
//!   its socket (a duplicate of the descriptor, registered again, the
//!   first one left alone), its TLS state, and any bytes the client sent
//!   after its request.
//! - **Reading:** one task (`Http.hex` starts it beside the handler) reads
//!   frames with [`hex_ws_read`], whether or not the handler reads: pings
//!   are answered, a close is answered, and messages are given whole,
//!   fragments joined. A message or frame larger than the limit closes the
//!   connection with 1009, text that is not UTF-8 with 1007, anything else
//!   the protocol forbids with 1002 (RFC 6455 §7.4.1). After 30 s with no
//!   frame a ping goes out; after 60 s the connection is taken as gone.
//! - **Writing:** any task may send; a gate lets one write at a time, so
//!   each message goes out whole, each in one frame. Once the connection
//!   has ended, what is sent is dropped (D49, D200 (a)). A write that takes
//!   longer than 30 s ends the connection.
//! - **Closing:** [`hex_ws_close`] sends a close frame; the reader then
//!   waits up to 5 s for the client's, and the server closes the TCP
//!   connection (RFC 6455 §7.1.1). A shutdown of the server closes each
//!   WebSocket with 1001, so htmx reconnects to the next process.
//!
//! No extension (`permessage-deflate`) and no subprotocol is offered.

use std::cell::Cell;
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use mio::net::TcpStream;
use mio::Interest;

use crate::net::{handle, inner_of, release};
use crate::object::Header;
use crate::reactor::{register, Registration, Wait};
use crate::scope::Cancel;
use crate::task::Waker;

/// The GUID of RFC 6455 §1.3, appended to the client's key.
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Silence from the client after which a ping goes out.
const PING_AFTER: Duration = Duration::from_secs(30);
/// Silence after which the connection is taken as gone.
const GONE_AFTER: Duration = Duration::from_secs(60);
/// How long a close waits for the client's own close.
const CLOSE_WAIT: Duration = Duration::from_secs(5);
/// How long one message may take to write.
const WRITE_TIME: Duration = Duration::from_secs(30);
/// How much a failed connection reads and drops before it closes.
const LINGER_BYTES: usize = 16 * 1024 * 1024;

const CONTINUATION: u8 = 0;
const TEXT: u8 = 1;
const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// The close codes of RFC 6455 §7.4.1 the server sends itself.
const PROTOCOL_ERROR: u16 = 1002;
const INVALID_DATA: u16 = 1007;
const TOO_BIG: u16 = 1009;
const GOING_AWAY: u16 = 1001;

/// What [`hex_ws_read`] gave, read right after with [`hex_ws_status`].
pub(crate) const GOT_TEXT: i64 = 0;
pub(crate) const GOT_BYTES: i64 = 1;
pub(crate) const ENDED: i64 = 2;
pub(crate) const CANCELLED: i64 = 3;

/// The `sec-websocket-accept` for a client's `sec-websocket-key`.
pub fn accept_key(key: &str) -> String {
    let digest = ring::digest::digest(
        &ring::digest::SHA1_FOR_LEGACY_USE_ONLY,
        format!("{key}{GUID}").as_bytes(),
    );
    crate::codec::to_base64(digest.as_ref(), false, false)
}

/// One frame from the client, unmasked.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub fin: bool,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

/// The first frame of `buf` and how many bytes it took, `None` while it is
/// not all there, or the close code for a frame the protocol forbids or
/// one longer than `max`.
pub(crate) fn parse(buf: &[u8], max: usize) -> Result<Option<(Frame, usize)>, u16> {
    if buf.len() < 2 {
        return Ok(None);
    }
    let (first, second) = (buf[0], buf[1]);
    let fin = first & 0x80 != 0;
    let opcode = first & 0x0f;
    // No extension is agreed, so no reserved bit may be set.
    if first & 0x70 != 0 {
        return Err(PROTOCOL_ERROR);
    }
    let control = opcode & 0x08 != 0;
    if !matches!(opcode, CONTINUATION | TEXT | BINARY | CLOSE | PING | PONG) {
        return Err(PROTOCOL_ERROR);
    }
    // A client masks every frame (§5.1).
    if second & 0x80 == 0 {
        return Err(PROTOCOL_ERROR);
    }
    let (length, mut at) = match second & 0x7f {
        126 => {
            if buf.len() < 4 {
                return Ok(None);
            }
            (u64::from(u16::from_be_bytes([buf[2], buf[3]])), 4)
        }
        127 => {
            if buf.len() < 10 {
                return Ok(None);
            }
            let mut eight = [0u8; 8];
            eight.copy_from_slice(&buf[2..10]);
            let n = u64::from_be_bytes(eight);
            if n >> 63 != 0 {
                return Err(PROTOCOL_ERROR);
            }
            (n, 10)
        }
        n => (u64::from(n), 2),
    };
    // A control frame is short and never fragmented (§5.5).
    if control && (length > 125 || !fin) {
        return Err(PROTOCOL_ERROR);
    }
    if length > max as u64 {
        return Err(TOO_BIG);
    }
    let length = length as usize;
    if buf.len() < at + 4 + length {
        return Ok(None);
    }
    let mask = [buf[at], buf[at + 1], buf[at + 2], buf[at + 3]];
    at += 4;
    let mut payload = buf[at..at + length].to_vec();
    for (i, b) in payload.iter_mut().enumerate() {
        *b ^= mask[i & 3];
    }
    Ok(Some((
        Frame {
            fin,
            opcode,
            payload,
        },
        at + length,
    )))
}

/// A frame from the server: whole, unmasked.
pub(crate) fn frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 10);
    out.push(0x80 | opcode);
    match payload.len() {
        n if n < 126 => out.push(n as u8),
        n if n <= 0xffff => {
            out.push(126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    out.extend_from_slice(payload);
    out
}

/// The payload of a close frame with `code` and `reason`.
fn close_payload(code: u16, reason: &[u8]) -> Vec<u8> {
    let mut out = code.to_be_bytes().to_vec();
    out.extend_from_slice(reason);
    out
}

/// Whether a close frame may carry `code` (§7.4): the codes the RFC and
/// IANA define for an endpoint to send, and those for libraries and
/// applications.
pub(crate) fn sendable(code: u16) -> bool {
    matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999)
}

/// The code of a close frame's payload, `None` when it has none, or the
/// close code to answer a payload the protocol forbids with.
pub(crate) fn close_code(payload: &[u8]) -> Result<Option<u16>, u16> {
    match payload.len() {
        0 => Ok(None),
        1 => Err(PROTOCOL_ERROR),
        _ => {
            let code = u16::from_be_bytes([payload[0], payload[1]]);
            if !sendable(code) {
                return Err(PROTOCOL_ERROR);
            }
            if std::str::from_utf8(&payload[2..]).is_err() {
                return Err(INVALID_DATA);
            }
            Ok(Some(code))
        }
    }
}

/// A message being put together from its fragments.
struct Partial {
    opcode: u8,
    data: Vec<u8>,
    /// How much of `data` is checked UTF-8, for text: a bad byte fails the
    /// connection at the fragment that has it (Autobahn's "fail fast").
    checked: usize,
}

/// What reading found next.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Next {
    Message(u8, Vec<u8>),
    /// A frame that needs no answer from the reader's caller: a ping (to
    /// answer with a pong), a pong, or a fragment that is not the last.
    Control(u8, Vec<u8>),
    /// The client's close, with its code.
    Close(Option<u16>),
    /// The connection must be failed with this code.
    Fail(u16),
}

/// The reader's state: bytes not used yet and a message in parts.
#[derive(Default)]
pub(crate) struct Reader {
    buf: Vec<u8>,
    partial: Option<Partial>,
}

impl Reader {
    /// The next thing whole in the buffer, if any.
    pub(crate) fn next(&mut self, max: usize) -> Option<Next> {
        let (frame, used) = match parse(&self.buf, max) {
            Ok(Some(found)) => found,
            Ok(None) => return None,
            Err(code) => return Some(Next::Fail(code)),
        };
        self.buf.drain(..used);
        Some(self.take(frame, max))
    }

    fn take(&mut self, frame: Frame, max: usize) -> Next {
        match frame.opcode {
            CLOSE => match close_code(&frame.payload) {
                Ok(code) => Next::Close(code),
                Err(code) => Next::Fail(code),
            },
            PING | PONG => Next::Control(frame.opcode, frame.payload),
            CONTINUATION => {
                let Some(partial) = self.partial.as_mut() else {
                    return Next::Fail(PROTOCOL_ERROR);
                };
                if partial.data.len() + frame.payload.len() > max {
                    return Next::Fail(TOO_BIG);
                }
                partial.data.extend_from_slice(&frame.payload);
                if partial.opcode == TEXT && !check_text(&partial.data, &mut partial.checked) {
                    return Next::Fail(INVALID_DATA);
                }
                if !frame.fin {
                    return Next::Control(CONTINUATION, Vec::new());
                }
                let partial = self.partial.take().expect("a message in parts");
                if partial.opcode == TEXT && partial.checked != partial.data.len() {
                    return Next::Fail(INVALID_DATA);
                }
                Next::Message(partial.opcode, partial.data)
            }
            opcode => {
                if self.partial.is_some() {
                    return Next::Fail(PROTOCOL_ERROR);
                }
                let mut checked = 0;
                if opcode == TEXT && !check_text(&frame.payload, &mut checked) {
                    return Next::Fail(INVALID_DATA);
                }
                if frame.fin {
                    if opcode == TEXT && checked != frame.payload.len() {
                        return Next::Fail(INVALID_DATA);
                    }
                    return Next::Message(opcode, frame.payload);
                }
                self.partial = Some(Partial {
                    opcode,
                    data: frame.payload,
                    checked,
                });
                Next::Control(CONTINUATION, Vec::new())
            }
        }
    }
}

/// Checks `data` as UTF-8 from `checked` on, moving `checked` up to where
/// it is whole; `false` for a byte that can never be UTF-8. A character
/// cut at the end waits for the next fragment.
fn check_text(data: &[u8], checked: &mut usize) -> bool {
    match std::str::from_utf8(&data[*checked..]) {
        Ok(_) => {
            *checked = data.len();
            true
        }
        Err(e) if e.error_len().is_none() => {
            *checked += e.valid_up_to();
            true
        }
        Err(_) => false,
    }
}

/// One task at a time may hold it; others park until it is free. A
/// cancelled task stops waiting.
#[derive(Default)]
struct Gate {
    state: Mutex<GateState>,
}

#[derive(Default)]
struct GateState {
    held: bool,
    waiting: VecDeque<Arc<Turn>>,
}

struct Turn {
    woken: AtomicBool,
    waker: Option<Waker>,
}

struct Held<'a>(&'a Gate);

impl Gate {
    fn lock_state(&self) -> MutexGuard<'_, GateState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes the gate, or gives `None` when the task was cancelled while
    /// it waited.
    fn enter(&self) -> Option<Held<'_>> {
        loop {
            let turn = {
                let mut state = self.lock_state();
                if !state.held {
                    state.held = true;
                    return Some(Held(self));
                }
                let turn = Arc::new(Turn {
                    woken: AtomicBool::new(false),
                    waker: Waker::current(),
                });
                state.waiting.push_back(turn.clone());
                turn
            };
            let woken = if turn.waker.is_some() {
                crate::scope::park_until(|| turn.woken.load(Ordering::Acquire))
            } else {
                while !turn.woken.load(Ordering::Acquire) {
                    std::thread::yield_now();
                }
                true
            };
            if !woken {
                let mut state = self.lock_state();
                if turn.woken.load(Ordering::Acquire) {
                    // Woken as the cancellation came: pass the turn on.
                    wake_first(&mut state.waiting);
                } else {
                    state.waiting.retain(|t| !Arc::ptr_eq(t, &turn));
                }
                return None;
            }
        }
    }
}

fn wake_first(waiting: &mut VecDeque<Arc<Turn>>) {
    if let Some(next) = waiting.pop_front() {
        next.woken.store(true, Ordering::Release);
        if let Some(waker) = next.waker {
            waker.wake();
        }
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock_state();
        state.held = false;
        wake_first(&mut state.waiting);
    }
}

/// How the connection stands.
#[derive(Default)]
struct Flags {
    /// A close frame went out; the reader waits until then for the
    /// client's.
    close_sent: Option<Instant>,
    /// No more frames go either way.
    ended: bool,
    /// The server is shutting down: close with 1001.
    going_away: bool,
}

/// What the server hands over when a connection becomes a WebSocket.
pub struct Taken {
    pub stream: TcpStream,
    pub tls: Option<Box<rustls::Connection>>,
    pub buf: Vec<u8>,
}

/// A WebSocket connection.
pub(crate) struct Ws {
    // Dropped first: the reactor stops reporting before the socket closes.
    registration: Option<Registration>,
    stream: Option<TcpStream>,
    tls: Option<Mutex<Box<rustls::Connection>>>,
    max: usize,
    reader: Mutex<(Reader, Instant, bool)>,
    gate: Gate,
    flags: Mutex<Flags>,
    /// The scope of the reader's wait, cancelled to wake it.
    wake: Mutex<Option<Cancel>>,
}

/// Why reading or writing stopped.
enum Stop {
    TimedOut,
    Cancelled,
    Closed,
}

impl Ws {
    /// A connection that has ended, for an upgrade that failed.
    fn ended() -> Ws {
        Ws {
            registration: None,
            stream: None,
            tls: None,
            max: 0,
            reader: Mutex::new((Reader::default(), Instant::now(), false)),
            gate: Gate::default(),
            flags: Mutex::new(Flags {
                ended: true,
                ..Flags::default()
            }),
            wake: Mutex::new(None),
        }
    }

    pub(crate) fn new(taken: Taken, max: usize) -> Ws {
        let Taken {
            mut stream,
            tls,
            buf,
        } = taken;
        let Ok(registration) = register(&mut stream, Interest::READABLE | Interest::WRITABLE)
        else {
            return Ws::ended();
        };
        Ws {
            registration: Some(registration),
            stream: Some(stream),
            tls: tls.map(Mutex::new),
            max,
            reader: Mutex::new((Reader { buf, partial: None }, Instant::now(), false)),
            gate: Gate::default(),
            flags: Mutex::new(Flags::default()),
            wake: Mutex::new(None),
        }
    }

    fn flags(&self) -> MutexGuard<'_, Flags> {
        self.flags.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wakes the reader from its wait, to look at the flags again.
    fn wake_reader(&self) {
        if let Some(cancel) = self.wake.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            cancel.cancel();
        }
    }

    /// The server is shutting down: the reader closes with 1001.
    pub(crate) fn going_away(&self) {
        self.flags().going_away = true;
        self.wake_reader();
    }

    /// Ends the connection: no frame goes either way any more, and the
    /// socket is shut, even while references to it remain.
    fn end(&self) {
        {
            let mut flags = self.flags();
            if flags.ended {
                return;
            }
            flags.ended = true;
        }
        if let (Some(tls), Some(stream)) = (&self.tls, &self.stream) {
            // TLS's own end, as far as the socket takes it now.
            let mut tls = tls.lock().unwrap_or_else(|e| e.into_inner());
            let _ = crate::tls::close(&mut tls, stream);
        }
        if let Some(stream) = &self.stream {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
        self.wake_reader();
    }

    fn wait(&self, readable: bool, deadline: Instant) -> Result<(), Stop> {
        let Some(registration) = &self.registration else {
            return Err(Stop::Closed);
        };
        let wait = if readable {
            registration.wait_readable_until(deadline)
        } else {
            registration.wait_writable_until(deadline)
        };
        match wait {
            Wait::Ready => Ok(()),
            Wait::TimedOut => Err(Stop::TimedOut),
            Wait::Cancelled => Err(Stop::Cancelled),
        }
    }

    /// Reads more into `buf`, until `deadline`.
    fn fill(&self, buf: &mut Vec<u8>, deadline: Instant) -> Result<(), Stop> {
        let Some(stream) = &self.stream else {
            return Err(Stop::Closed);
        };
        let mut chunk = [0u8; 16 * 1024];
        if let Some(tls) = &self.tls {
            loop {
                let step = {
                    let mut tls = tls.lock().unwrap_or_else(|e| e.into_inner());
                    crate::tls::read(&mut tls, stream, &mut chunk)
                };
                match step {
                    crate::tls::Step::Ready(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        return Ok(());
                    }
                    crate::tls::Step::Wait(true) => self.wait(true, deadline)?,
                    crate::tls::Step::Wait(false) => {
                        // Only the gate's holder waits to write.
                        let Some(_held) = self.gate.enter() else {
                            return Err(Stop::Cancelled);
                        };
                        self.wait(false, deadline)?;
                    }
                    crate::tls::Step::End | crate::tls::Step::Failed(_) => {
                        return Err(Stop::Closed)
                    }
                }
            }
        }
        loop {
            match (&*stream).read(&mut chunk) {
                Ok(0) => return Err(Stop::Closed),
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    return Ok(());
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.wait(true, deadline)?,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(Stop::Closed),
            }
        }
    }

    /// Writes all of `bytes`, with the gate held, until `deadline`.
    fn write_all(&self, mut bytes: &[u8], deadline: Instant) -> Result<(), Stop> {
        let Some(stream) = &self.stream else {
            return Err(Stop::Closed);
        };
        if let Some(tls) = &self.tls {
            loop {
                let step = {
                    let mut tls = tls.lock().unwrap_or_else(|e| e.into_inner());
                    crate::tls::write(&mut tls, stream, &mut bytes)
                };
                match step {
                    crate::tls::Step::Ready(_) => return Ok(()),
                    crate::tls::Step::Wait(_) => self.wait(false, deadline)?,
                    crate::tls::Step::End | crate::tls::Step::Failed(_) => {
                        return Err(Stop::Closed)
                    }
                }
            }
        }
        while !bytes.is_empty() {
            match (&*stream).write(bytes) {
                Ok(0) => return Err(Stop::Closed),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.wait(false, deadline)?,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(Stop::Closed),
            }
        }
        Ok(())
    }

    /// Sends one frame, unless the connection has ended or, for a frame
    /// that is not a close, a close has gone out. Gives whether it went;
    /// a write that fails or takes too long ends the connection.
    fn send(&self, opcode: u8, payload: &[u8]) -> bool {
        {
            let mut flags = self.flags();
            if flags.ended || (flags.close_sent.is_some() && opcode != CLOSE) {
                return false;
            }
            if opcode == CLOSE {
                if flags.close_sent.is_some() {
                    return false;
                }
                flags.close_sent = Some(Instant::now() + CLOSE_WAIT);
            }
        }
        if opcode == CLOSE {
            // The reader waits for the client's close from now on.
            self.wake_reader();
        }
        let bytes = frame(opcode, payload);
        let Some(_held) = self.gate.enter() else {
            return false;
        };
        if self.flags().ended {
            return false;
        }
        match self.write_all(&bytes, Instant::now() + WRITE_TIME) {
            Ok(()) => true,
            Err(_) => {
                self.end();
                false
            }
        }
    }

    /// Sends a close with `code`, unless one went out already.
    fn close(&self, code: u16, reason: &[u8]) {
        self.send(CLOSE, &close_payload(code, reason));
    }

    /// Fails the connection with `code` (§7.1.7): a close, then the end.
    /// What the client is still sending is read and dropped for a moment
    /// first, so the close does not reset the connection and lose the
    /// close frame, as with a message too large, which the client is
    /// still writing.
    fn fail(&self, code: u16, buf: &mut Vec<u8>) {
        self.close(code, b"");
        if let (Some(stream), None) = (&self.stream, &self.tls) {
            let _ = stream.shutdown(std::net::Shutdown::Write);
            let deadline = Instant::now() + Duration::from_secs(1);
            let mut drained = 0;
            while drained < LINGER_BYTES {
                buf.clear();
                if self.fill(buf, deadline).is_err() {
                    break;
                }
                drained += buf.len();
            }
            buf.clear();
        }
        self.end();
    }

    /// The next message, as [`hex_ws_read`] gives it.
    fn read(&self) -> (i64, Vec<u8>) {
        let Ok(mut guard) = self.reader.try_lock() else {
            // Another task is reading: only `Http.hex`'s reader reads.
            return (ENDED, Vec::new());
        };
        let (reader, last, pinged) = &mut *guard;
        loop {
            if self.flags().ended {
                return (ENDED, Vec::new());
            }
            while let Some(next) = reader.next(self.max) {
                *last = Instant::now();
                *pinged = false;
                let closing = self.flags().close_sent.is_some();
                match next {
                    Next::Message(_, _) if closing => {}
                    Next::Message(opcode, data) => {
                        let status = if opcode == TEXT { GOT_TEXT } else { GOT_BYTES };
                        return (status, data);
                    }
                    Next::Control(PING, data) => {
                        self.send(PONG, &data);
                    }
                    Next::Control(_, _) => {}
                    Next::Close(code) => {
                        // The client's close: answered with its code, then
                        // the server closes the connection (§7.1.1).
                        if !closing {
                            let payload = code.map_or(Vec::new(), |c| close_payload(c, b""));
                            self.send(CLOSE, &payload);
                        }
                        self.end();
                        return (ENDED, Vec::new());
                    }
                    Next::Fail(code) => {
                        self.fail(code, &mut reader.buf);
                        return (ENDED, Vec::new());
                    }
                }
            }
            let (close_sent, going_away) = {
                let flags = self.flags();
                (flags.close_sent, flags.going_away)
            };
            if going_away && close_sent.is_none() {
                self.close(GOING_AWAY, b"");
                continue;
            }
            let deadline = match close_sent {
                Some(at) => at,
                None if *pinged => *last + GONE_AFTER,
                None => *last + PING_AFTER,
            };
            let cancel = Cancel::inside();
            *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(cancel.clone());
            // A flag set before the wait was in place.
            let woken = {
                let flags = self.flags();
                flags.ended || flags.close_sent != close_sent || flags.going_away != going_away
            };
            let filled = if woken {
                Err(Stop::Cancelled)
            } else {
                cancel.run(|| self.fill(&mut reader.buf, deadline))
            };
            *self.wake.lock().unwrap_or_else(|e| e.into_inner()) = None;
            match filled {
                // Bytes count as life, even of a frame not whole yet.
                Ok(()) => {
                    *last = Instant::now();
                    *pinged = false;
                }
                Err(Stop::TimedOut) if close_sent.is_some() => {
                    self.end();
                    return (ENDED, Vec::new());
                }
                Err(Stop::TimedOut) if !*pinged => {
                    *pinged = true;
                    self.send(PING, b"");
                }
                Err(Stop::TimedOut) => {
                    // Gone: no frame, not even a pong, for a minute.
                    self.end();
                    return (ENDED, Vec::new());
                }
                Err(Stop::Cancelled) if crate::scope::cancelled() => {
                    self.end();
                    return (CANCELLED, Vec::new());
                }
                // Woken to look at the flags again.
                Err(Stop::Cancelled) => {}
                Err(Stop::Closed) => {
                    self.end();
                    return (ENDED, Vec::new());
                }
            }
        }
    }
}

unsafe extern "C" fn drop_ws(object: *mut Header, mode: u64) {
    release::<Ws>(object, mode);
}

thread_local! {
    /// What the last [`hex_ws_read`] on this thread gave.
    static STATUS: Cell<i64> = const { Cell::new(ENDED) };
}

/// Sets the status for this thread. Not inlined: a caller that waited may
/// be on another thread than before the wait.
#[inline(never)]
fn set_status(status: i64) {
    STATUS.with(|s| s.set(status));
}

/// What the last [`hex_ws_read`] gave: [`GOT_TEXT`], [`GOT_BYTES`],
/// [`ENDED`] or [`CANCELLED`].
#[no_mangle]
pub extern "C" fn hex_ws_status() -> i64 {
    STATUS.with(Cell::get)
}

/// The `sec-websocket-accept` for the key `key`.
///
/// # Safety
///
/// `key` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_ws_accept_key(key: *const Header) -> *mut Header {
    let key = unsafe { std::str::from_utf8_unchecked(crate::string::bytes(&key)) };
    let accept = accept_key(key);
    // SAFETY: base64 is ASCII.
    unsafe { crate::string::hex_string_new(accept.as_ptr(), accept.len() as u64) }
}

/// The connections of a server that became WebSockets, which its shutdown
/// closes with 1001.
#[derive(Default)]
pub struct Open(Mutex<Vec<Weak<Ws>>>);

impl Open {
    pub(crate) fn add(&self, ws: &Arc<Ws>, stopping: bool) {
        let mut open = self.0.lock().unwrap_or_else(|e| e.into_inner());
        open.retain(|w| w.strong_count() > 0);
        open.push(Arc::downgrade(ws));
        drop(open);
        if stopping {
            ws.going_away();
        }
    }

    pub(crate) fn going_away(&self) {
        let open: Vec<Arc<Ws>> = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for ws in open {
            ws.going_away();
        }
    }
}

/// Answers the request running with `101 Switching Protocols` and the
/// headers `names[i]: values[i]`, and takes its connection over as a
/// WebSocket whose messages are at most `max` bytes. Gives a connection
/// that has ended already when the request's connection cannot be
/// upgraded or the answer did not go out.
///
/// # Safety
///
/// The arrays must be live arrays of strings.
#[no_mangle]
pub unsafe extern "C" fn hex_ws_accept(
    names: *const Header,
    values: *const Header,
    max: i64,
) -> *mut Header {
    use crate::array::{len, object_at};
    let ended = || handle(Arc::new(Ws::ended()), drop_ws);
    let Some(slot) = super::stream_slot() else {
        return ended();
    };
    let mut head = String::from("HTTP/1.1 101 Switching Protocols\r\n");
    unsafe {
        for i in 0..len(names).min(len(values)) {
            let (name, value) = (object_at(names, i), object_at(values, i));
            let (name, value) = (super::hex::str_of(&name), super::hex::str_of(&value));
            if !super::token(name) || value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
                return ended();
            }
            head.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    head.push_str("\r\n");
    let max = usize::try_from(max).unwrap_or(0);
    let taken = slot.with(|stream| stream.upgrade(head.as_bytes()));
    match taken.flatten() {
        Some((taken, open, stopping)) => {
            let ws = Arc::new(Ws::new(taken, max));
            open.add(&ws, stopping);
            handle(ws, drop_ws)
        }
        None => ended(),
    }
}

/// Reads the next message of `ws`: its bytes, with [`hex_ws_status`]
/// telling text from bytes; empty, with [`ENDED`], once the connection
/// has ended, or [`CANCELLED`] when the task was.
///
/// # Safety
///
/// `ws` must be a live WebSocket.
#[no_mangle]
pub unsafe extern "C" fn hex_ws_read(ws: *const Header) -> *mut Header {
    let ws = unsafe { inner_of::<Ws>(ws) };
    let (status, data) = ws.read();
    set_status(status);
    unsafe { crate::bytes::hex_bytes_new(data.as_ptr(), data.len() as u64) }
}

/// Sends `text` as a text message, unless the connection has ended.
///
/// # Safety
///
/// `ws` must be a live WebSocket, `text` a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_ws_send_text(ws: *const Header, text: *const Header) {
    let ws = unsafe { inner_of::<Ws>(ws) };
    ws.send(TEXT, unsafe { crate::string::bytes(&text) });
}

/// Sends `data` as a binary message, unless the connection has ended.
///
/// # Safety
///
/// `ws` must be a live WebSocket, `data` live bytes.
#[no_mangle]
pub unsafe extern "C" fn hex_ws_send_bytes(ws: *const Header, data: *const Header) {
    let ws = unsafe { inner_of::<Ws>(ws) };
    ws.send(BINARY, unsafe { crate::bytes::bytes(data) });
}

/// Sends a close with `code` and `reason`, unless one went out already;
/// the reader then waits a little for the client's.
///
/// # Safety
///
/// `ws` must be a live WebSocket, `reason` a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_ws_close(ws: *const Header, code: i64, reason: *const Header) {
    let ws = unsafe { inner_of::<Ws>(ws) };
    let code = u16::try_from(code).unwrap_or(1000);
    ws.close(code, unsafe { crate::string::bytes(&reason) });
}

/// Ends the connection once its handler and reader are done.
///
/// # Safety
///
/// `ws` must be a live WebSocket.
#[no_mangle]
pub unsafe extern "C" fn hex_ws_finish(ws: *const Header) {
    let ws = unsafe { inner_of::<Ws>(ws) };
    ws.end();
}

/// Takes the descriptor of `stream` again, as a socket of its own: the
/// connection's first one stays with the server, which no longer uses it.
pub(crate) fn duplicate(stream: &TcpStream) -> Option<TcpStream> {
    // SAFETY: a plain call on a descriptor the stream owns; the copy is
    // owned by the stream made from it.
    unsafe {
        let fd = libc::fcntl(stream.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0);
        if fd < 0 {
            return None;
        }
        Some(TcpStream::from_raw_fd(fd))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame as a client sends it, masked with `mask`.
    fn masked(first: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
        let mut out = vec![first];
        match payload.len() {
            n if n < 126 => out.push(0x80 | n as u8),
            n if n <= 0xffff => {
                out.push(0x80 | 126);
                out.extend_from_slice(&(n as u16).to_be_bytes());
            }
            n => {
                out.push(0x80 | 127);
                out.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        out.extend_from_slice(&mask);
        out.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i & 3]));
        out
    }

    #[test]
    fn accept_key_of_rfc_6455() {
        // RFC 6455 §1.3.
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn frames_parse_and_encode() {
        let hello = masked(0x81, b"Hello", [0x37, 0xfa, 0x21, 0x3d]);
        // RFC 6455 §5.7.
        assert_eq!(
            hello,
            [0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58]
        );
        let (frame, used) = parse(&hello, 100).unwrap().unwrap();
        assert_eq!(used, hello.len());
        assert_eq!(
            frame,
            Frame {
                fin: true,
                opcode: TEXT,
                payload: b"Hello".to_vec()
            }
        );
        assert_eq!(parse(&hello[..5], 100), Ok(None));
        assert_eq!(super::frame(TEXT, b"Hello"), b"\x81\x05Hello");
        let big = vec![7u8; 70_000];
        let encoded = super::frame(BINARY, &big);
        assert_eq!(&encoded[..2], &[0x82, 127]);
        assert_eq!(encoded.len(), 70_010);
        assert_eq!(&super::frame(BINARY, &[0; 300])[..4], &[0x82, 126, 1, 44]);
        let long = masked(0x82, &big, [1, 2, 3, 4]);
        assert_eq!(parse(&long, 100_000).unwrap().unwrap().0.payload, big);
        assert_eq!(parse(&long, 1000), Err(TOO_BIG));
    }

    #[test]
    fn frames_the_protocol_forbids() {
        let m = [9, 9, 9, 9];
        // Unmasked.
        assert_eq!(parse(b"\x81\x02hi", 100), Err(PROTOCOL_ERROR));
        // A reserved bit, a reserved opcode.
        assert_eq!(parse(&masked(0xc1, b"hi", m), 100), Err(PROTOCOL_ERROR));
        assert_eq!(parse(&masked(0x83, b"hi", m), 100), Err(PROTOCOL_ERROR));
        assert_eq!(parse(&masked(0x8b, b"", m), 100), Err(PROTOCOL_ERROR));
        // A control frame in parts, or too long.
        assert_eq!(parse(&masked(0x09, b"", m), 100), Err(PROTOCOL_ERROR));
        assert_eq!(
            parse(&masked(0x89, &[0; 126], m), 1000),
            Err(PROTOCOL_ERROR)
        );
    }

    #[test]
    fn messages_from_fragments() {
        let m = [1, 2, 3, 4];
        let mut reader = Reader::default();
        for part in [
            masked(0x01, b"Hel", m),
            masked(0x89, b"p", m),
            masked(0x00, b"lo ", m),
            masked(0x80, "wörld".as_bytes(), m),
        ] {
            reader.buf.extend_from_slice(&part);
        }
        assert_eq!(
            reader.next(100),
            Some(Next::Control(CONTINUATION, Vec::new()))
        );
        assert_eq!(reader.next(100), Some(Next::Control(PING, b"p".to_vec())));
        assert_eq!(
            reader.next(100),
            Some(Next::Control(CONTINUATION, Vec::new()))
        );
        assert_eq!(
            reader.next(100),
            Some(Next::Message(TEXT, "Hello wörld".as_bytes().to_vec()))
        );
        assert_eq!(reader.next(100), None);
        // "ö" cut between two fragments is whole once both are in.
        let o = "ö".as_bytes();
        reader.buf.extend(masked(0x01, &o[..1], m));
        reader.buf.extend(masked(0x80, &o[1..], m));
        assert_eq!(
            reader.next(100),
            Some(Next::Control(CONTINUATION, Vec::new()))
        );
        assert_eq!(reader.next(100), Some(Next::Message(TEXT, o.to_vec())));
        // A bad byte fails at its fragment.
        reader.buf.extend(masked(0x01, b"ok\xff", m));
        assert_eq!(reader.next(100), Some(Next::Fail(INVALID_DATA)));
        // A continuation with no start, a new message before the end.
        let mut reader = Reader::default();
        reader.buf.extend(masked(0x80, b"x", m));
        assert_eq!(reader.next(100), Some(Next::Fail(PROTOCOL_ERROR)));
        let mut reader = Reader::default();
        reader.buf.extend(masked(0x02, b"x", m));
        reader.buf.extend(masked(0x82, b"y", m));
        reader.next(100);
        assert_eq!(reader.next(100), Some(Next::Fail(PROTOCOL_ERROR)));
        // Too large in all.
        let mut reader = Reader::default();
        reader.buf.extend(masked(0x02, &[0; 60], m));
        reader.buf.extend(masked(0x80, &[0; 60], m));
        reader.next(100);
        assert_eq!(reader.next(100), Some(Next::Fail(TOO_BIG)));
        // Text cut short at the end.
        let mut reader = Reader::default();
        reader.buf.extend(masked(0x81, &o[..1], m));
        assert_eq!(reader.next(100), Some(Next::Fail(INVALID_DATA)));
    }

    #[test]
    fn close_codes() {
        assert_eq!(close_code(b""), Ok(None));
        assert_eq!(close_code(b"\x03"), Err(PROTOCOL_ERROR));
        assert_eq!(close_code(b"\x03\xe8bye"), Ok(Some(1000)));
        assert_eq!(close_code(b"\x0b\xb8"), Ok(Some(3000)));
        for bad in [
            0u16, 999, 1004, 1005, 1006, 1015, 1016, 1100, 2000, 2999, 5000,
        ] {
            assert_eq!(close_code(&bad.to_be_bytes()), Err(PROTOCOL_ERROR), "{bad}");
        }
        assert_eq!(close_code(b"\x03\xe8\xff"), Err(INVALID_DATA));
    }
}
