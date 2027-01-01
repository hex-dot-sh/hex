//! WebSockets on the HTTP/1.1 server (T214, D200, RFC 6455), as
//! `Http.WebSocket` uses them.
//!
//! - **Handshake:** `lib/hex/Http.hex` checks the request and writes the
//!   `101` answer's headers, with the `sec-websocket-accept` that
//!   [`hex_ws_accept_key`] makes with SHA-1 and base64 (D200 (f)). The
//!   server then hands the connection over ([`super::Stream::upgrade`]):
//!   the socket itself, which the server's connection gives up, its TLS
//!   state, and any bytes the client sent after its request.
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
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use mio::net::TcpStream;
use mio::Interest;

use crate::gate::{Gate, Gated};
use crate::reactor::{may_go_on, register, Registration, Wait};
use crate::scope::Cancel;
use crate::system::Patient;
use crate::task::{charge, charge_io};
use crate::value::{abi, blob, holding, text, Blob, Holding, Items, Own, Text};

/// The GUID of RFC 6455 §1.3, appended to the client's key.
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Silence from the client after which a ping goes out.
const PING_AFTER: Duration = Duration::from_secs(30);
/// Silence after which the connection is taken as gone.
const GONE_AFTER: Duration = Duration::from_secs(60);
/// How long a close waits for the client's own close.
const CLOSE_WAIT: Duration = Duration::from_millis(if cfg!(test) { 500 } else { 5000 });
/// How long one message may take to write.
const WRITE_TIME: Duration = Duration::from_secs(30);
/// What a frame counts for in the reading task's budget: the smallest take
/// half a microsecond each, and one read has thousands of them.
const FRAME_COST: i64 = 20;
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
    let digest = aws_lc_rs::digest::digest(
        &aws_lc_rs::digest::SHA1_FOR_LEGACY_USE_ONLY,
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
        // A large frame takes the room it came in with it.
        drop(super::take_front(&mut self.buf, used));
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

/// How the connection stands.
#[derive(Default)]
struct Flags {
    /// A close was asked for: no message begins after that.
    closing: bool,
    /// What the close frame says, set with `closing`, until someone writes
    /// it: the task that closes, the reader before it ends the connection
    /// ([`Ws::close_with`]), or whoever has the gate then
    /// ([`Ws::write_close`]). It goes out after the messages that others are
    /// sending, and no frame after it.
    close: Option<Vec<u8>>,
    /// The close frame has gone out; the reader waits until then for the
    /// client's.
    close_sent: Option<Instant>,
    /// When the socket last took something after it had been full: then the
    /// client reads, though it may say nothing.
    drained: Option<Instant>,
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
pub struct Ws {
    // Dropped first: the reactor stops reporting before the socket closes.
    registration: Option<Registration>,
    stream: Option<TcpStream>,
    tls: Option<Mutex<Box<rustls::Connection>>>,
    max: usize,
    /// What the reader has read, when the last frame came and whether a
    /// ping went out since.
    reader: Gated<(Reader, Instant, bool)>,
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

/// Lets other tasks run once this one has done much without a wait
/// ([`may_go_on`]); fails where a wait until `deadline` would.
fn go_on(deadline: Instant) -> Result<(), Stop> {
    match may_go_on(Some(deadline)) {
        Wait::Ready => Ok(()),
        Wait::TimedOut => Err(Stop::TimedOut),
        Wait::Cancelled => Err(Stop::Cancelled),
    }
}

impl Ws {
    /// A connection that has ended, for an upgrade that failed.
    fn ended() -> Ws {
        Ws {
            registration: None,
            stream: None,
            tls: None,
            max: 0,
            reader: Gated::new((Reader::default(), Instant::now(), false)),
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
            reader: Gated::new((Reader { buf, partial: None }, Instant::now(), false)),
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

    /// Closes with 1001 when no reader waits that would do it: the handler
    /// does not take the messages that came, and the reader has a place for
    /// no more. Then reads up to the client's close in its stead, so the
    /// connection does not last as long as the handler. On a task.
    fn say_goodbye(self: Arc<Self>) {
        let waits = |ws: &Ws| ws.wake.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        if !waits(&self) {
            // Without memory for a task the client sees the connection end.
            let _ = crate::sched::spawn(move || {
                self.close(GOING_AWAY, b"");
                self.read();
            });
        }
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

    /// Waits until a full socket takes more, until `deadline`.
    fn wait_to_write(&self, deadline: Instant) -> Result<(), Stop> {
        self.wait(false, deadline)?;
        self.flags().drained = Some(Instant::now());
        Ok(())
    }

    /// Reads more into `buf`, until `deadline`.
    fn fill(&self, buf: &mut Vec<u8>, deadline: Instant) -> Result<(), Stop> {
        let (Some(stream), Some(registration)) = (&self.stream, &self.registration) else {
            return Err(Stop::Closed);
        };
        if let Some(tls) = &self.tls {
            loop {
                go_on(deadline)?;
                let step = super::with_read_buffer(|chunk| {
                    let mut tls = tls.lock().unwrap_or_else(|e| e.into_inner());
                    let step = crate::tls::read(&mut tls, Patient(stream, registration), chunk);
                    if let crate::tls::Step::Ready(n) = step {
                        buf.extend_from_slice(&chunk[..n]);
                    }
                    step
                });
                crate::tls::charge_step(&step);
                match step {
                    crate::tls::Step::Again => {}
                    crate::tls::Step::Ready(_) => return Ok(()),
                    // To read: only the gate's holder waits to write.
                    crate::tls::Step::Wait(_) => self.wait(true, deadline)?,
                    crate::tls::Step::End | crate::tls::Step::Failed(_) => {
                        return Err(Stop::Closed)
                    }
                }
            }
        }
        loop {
            go_on(deadline)?;
            let read = super::with_read_buffer(|chunk| {
                let read = (&*stream).read(chunk);
                if let Ok(n) = read {
                    buf.extend_from_slice(&chunk[..n]);
                }
                read
            });
            charge_io(*read.as_ref().unwrap_or(&0));
            match read {
                Ok(0) => return Err(Stop::Closed),
                Ok(_) => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.wait(true, deadline)?,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(Stop::Closed),
            }
        }
    }

    /// Writes all of `bytes`, with the gate held, until `deadline`.
    fn write_all(&self, mut bytes: &[u8], deadline: Instant) -> Result<(), Stop> {
        let (Some(stream), Some(registration)) = (&self.stream, &self.registration) else {
            return Err(Stop::Closed);
        };
        if let Some(tls) = &self.tls {
            loop {
                go_on(deadline)?;
                let step = {
                    let mut tls = tls.lock().unwrap_or_else(|e| e.into_inner());
                    crate::tls::write(&mut tls, Patient(stream, registration), &mut bytes)
                };
                crate::tls::charge_step(&step);
                match step {
                    crate::tls::Step::Again => {}
                    crate::tls::Step::Ready(_) => return Ok(()),
                    crate::tls::Step::Wait(_) => self.wait_to_write(deadline)?,
                    crate::tls::Step::End | crate::tls::Step::Failed(_) => {
                        return Err(Stop::Closed)
                    }
                }
            }
        }
        while !bytes.is_empty() {
            go_on(deadline)?;
            let wrote = Patient(stream, registration).write(bytes);
            charge_io(*wrote.as_ref().unwrap_or(&0));
            match wrote {
                Ok(0) => return Err(Stop::Closed),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.wait_to_write(deadline)?,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(Stop::Closed),
            }
        }
        Ok(())
    }

    /// Sends one frame, no close, unless the connection has ended or a close
    /// has gone out; a write that fails or takes too long ends the
    /// connection.
    fn send(&self, opcode: u8, payload: &[u8]) {
        let over = || {
            let flags = self.flags();
            flags.ended || flags.close_sent.is_some()
        };
        if self.flags().closing || over() {
            return;
        }
        let bytes = frame(opcode, payload);
        let Some(held) = self.gate.enter() else {
            return self.write_close(false);
        };
        // The close may have gone out while this one waited.
        if !over() {
            self.write_frame(&bytes);
        }
        drop(held);
        // Of a task that came meanwhile, and was cancelled as it waited.
        self.write_close(false);
    }

    /// Writes a frame, with the gate held.
    fn write_frame(&self, bytes: &[u8]) {
        if (self.write_all(bytes, Instant::now() + WRITE_TIME)).is_err() {
            self.end();
        }
    }

    /// Sends a close with `code`, unless one went out already.
    fn close(&self, code: u16, reason: &[u8]) {
        self.close_with(close_payload(code, reason), false);
    }

    /// Sends a close that says `payload`, or the one that another task is
    /// about to send: one has gone out when this returns, unless the task was
    /// cancelled and it does not `always` wait for that.
    fn close_with(&self, payload: Vec<u8>, always: bool) {
        {
            let mut flags = self.flags();
            if !flags.closing {
                flags.closing = true;
                flags.close = Some(payload);
            }
        }
        self.write_close(always);
    }

    /// Writes the close frame, if one was asked for, or waits until the task
    /// that writes it has. A task that is cancelled does not wait for the
    /// gate, unless it is to `always`, and then the one that has it writes
    /// the frame, once it is through: each looks after it has left, or was
    /// given the gate and did not take it, as when all of them are cancelled.
    fn write_close(&self, always: bool) {
        {
            let flags = self.flags();
            if !flags.closing || flags.close_sent.is_some() || flags.ended {
                return;
            }
        }
        let held = match always {
            true => Some(self.gate.enter_always()),
            false => self.gate.enter_or_leave_it(),
        };
        let Some(_held) = held else {
            return;
        };
        let close = {
            let mut flags = self.flags();
            flags.close.take().filter(|_| !flags.ended)
        };
        if let Some(payload) = close {
            // Also by a cancelled task, whose write would not begin.
            let bytes = frame(CLOSE, &payload);
            let until = Instant::now() + CLOSE_WAIT;
            if Cancel::default()
                .run(|| self.write_all(&bytes, until))
                .is_err()
            {
                return self.end();
            }
            // The reader waits for the client's close from now on.
            self.flags().close_sent = Some(Instant::now() + CLOSE_WAIT);
            self.wake_reader();
        }
    }

    /// Fails the connection with `code` (§7.1.7): a close, then the end.
    /// What the client is still sending is read and dropped for a moment
    /// first, so the close does not reset the connection and lose the
    /// close frame, as with a message too large, which the client is
    /// still writing.
    fn fail(&self, code: u16, buf: &mut Vec<u8>) {
        self.close_with(close_payload(code, b""), true);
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
        // Another task is reading: only `Http.hex`'s reader reads.
        (self.reader.try_with(|state| self.read_with(state))).unwrap_or((ENDED, Vec::new()))
    }

    fn read_with(&self, (reader, last, pinged): &mut (Reader, Instant, bool)) -> (i64, Vec<u8>) {
        loop {
            let (ended, closing, close_sent, going_away) = {
                let flags = self.flags();
                let Flags {
                    ended,
                    closing,
                    close_sent,
                    going_away,
                    ..
                } = *flags;
                (ended, closing, close_sent, going_away)
            };
            if ended {
                return (ENDED, Vec::new());
            }
            // Frames may come without a pause, and none of them end the
            // read: pings, or messages after a close.
            match may_go_on(close_sent) {
                Wait::Ready => {}
                Wait::TimedOut => {
                    self.end();
                    return (ENDED, Vec::new());
                }
                Wait::Cancelled => {
                    self.end();
                    return (CANCELLED, Vec::new());
                }
            }
            if let Some(next) = reader.next(self.max) {
                charge(FRAME_COST);
                *last = Instant::now();
                *pinged = false;
                let closing = self.flags().closing;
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
                        // One that another task is sending goes out first.
                        let payload = code.map_or(Vec::new(), |c| close_payload(c, b""));
                        self.close_with(payload, true);
                        self.end();
                        return (ENDED, Vec::new());
                    }
                    Next::Fail(code) => {
                        self.fail(code, &mut reader.buf);
                        return (ENDED, Vec::new());
                    }
                }
                continue;
            }
            if going_away && !closing {
                self.close(GOING_AWAY, b"");
                continue;
            }
            let deadline = match close_sent {
                Some(at) => at,
                // The messages before the close go out, each in its time.
                None if closing => Instant::now() + WRITE_TIME,
                None if *pinged => gone_at(*last, self.flags().drained),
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
                Err(Stop::TimedOut) if closing => {}
                Err(Stop::TimedOut) if !*pinged => {
                    *pinged = true;
                    self.send(PING, b"");
                }
                // It read something meanwhile.
                Err(Stop::TimedOut) if gone_at(*last, self.flags().drained) > Instant::now() => {}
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

/// When a client that was sent a ping is taken as gone: its last bytes came
/// at `last`, and it was seen to read at `drained`, most likely not up to the
/// ping yet.
fn gone_at(last: Instant, drained: Option<Instant>) -> Instant {
    let gone = last + GONE_AFTER;
    drained.map_or(gone, |drained| gone.max(drained + PING_AFTER))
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
#[abi]
pub fn hex_ws_status() -> i64 {
    STATUS.with(Cell::get)
}

/// The `sec-websocket-accept` for the key `key`.
#[abi]
pub fn hex_ws_accept_key(key: &str) -> Own<Text> {
    text(&accept_key(key))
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

    /// Tells each connection that the server stops. Not from a task: a signal
    /// does it.
    pub(crate) fn going_away(&self) {
        self.all().iter().for_each(|ws| ws.going_away());
    }

    /// Closes those that nobody closes yet, on a task ([`Ws::say_goodbye`]).
    pub(crate) fn say_goodbye(&self) {
        self.all().into_iter().for_each(Ws::say_goodbye);
    }

    fn all(&self) -> Vec<Arc<Ws>> {
        let open = self.0.lock().unwrap_or_else(|e| e.into_inner());
        open.iter().filter_map(Weak::upgrade).collect()
    }
}

/// Answers the request running with `101 Switching Protocols` and the
/// headers `names[i]: values[i]`, and takes its connection over as a
/// WebSocket whose messages are at most `max` bytes. Gives a connection
/// that has ended already when the request's connection cannot be
/// upgraded or the answer did not go out.
#[abi]
pub fn hex_ws_accept(
    names: Items<'_, Text>,
    values: Items<'_, Text>,
    max: i64,
) -> Own<Holding<Ws>> {
    let ended = || holding(Arc::new(Ws::ended()));
    let Some(slot) = super::stream_slot() else {
        return ended();
    };
    let mut head = String::from("HTTP/1.1 101 Switching Protocols\r\n");
    for (name, value) in names.iter().zip(values.iter()) {
        if !super::token(name) || value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
            return ended();
        }
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let max = usize::try_from(max).unwrap_or(0);
    let taken = slot.with(|stream| stream.upgrade(head.as_bytes()));
    match taken.flatten() {
        Some((taken, open, stopping)) => {
            let ws = Arc::new(Ws::new(taken, max));
            open.add(&ws, stopping);
            holding(ws)
        }
        None => ended(),
    }
}

/// Reads the next message of `ws`: its bytes, with [`hex_ws_status`]
/// telling text from bytes; empty, with [`ENDED`], once the connection
/// has ended, or [`CANCELLED`] when the task was.
#[abi]
pub fn hex_ws_read(ws: &Arc<Ws>) -> Own<Blob> {
    let (status, data) = ws.read();
    set_status(status);
    blob(&data)
}

/// Sends `text` as a text message, unless the connection has ended.
#[abi]
pub fn hex_ws_send_text(ws: &Arc<Ws>, text: &str) {
    ws.send(TEXT, text.as_bytes());
}

/// Sends `data` as a binary message, unless the connection has ended.
#[abi]
pub fn hex_ws_send_bytes(ws: &Arc<Ws>, data: &[u8]) {
    ws.send(BINARY, data);
}

/// Sends a close with `code` and `reason`, unless one went out already;
/// the reader then waits a little for the client's.
#[abi]
pub fn hex_ws_close(ws: &Arc<Ws>, code: i64, reason: &str) {
    let code = u16::try_from(code).unwrap_or(1000);
    ws.close(code, reason.as_bytes());
}

/// Ends the connection once its handler and reader are done.
#[abi]
pub fn hex_ws_finish(ws: &Arc<Ws>) {
    ws.end();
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

    /// The reader waits for hours, and may go on on another thread: no lock
    /// is held meanwhile, and a second reader does not wait for it.
    #[test]
    fn nothing_is_locked_while_the_reader_waits() {
        let _lock = crate::object::test_lock();
        crate::sched::run(1, || {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let mut client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (stream, _) = listener.accept().unwrap();
            stream.set_nonblocking(true).unwrap();
            let ws = Arc::new(Ws::new(
                Taken {
                    stream: TcpStream::from_std(stream),
                    tls: None,
                    buf: Vec::new(),
                },
                100,
            ));
            let other = ws.clone();
            crate::sched::spawn(move || {
                while other.wake.lock().unwrap().is_none() {
                    crate::reactor::sleep(Duration::from_millis(1));
                }
                assert!(other.reader.is_unlocked());
                assert_eq!(other.read(), (ENDED, Vec::new()));
                client
                    .write_all(&masked(0x81, b"hi", [1, 2, 3, 4]))
                    .unwrap();
            })
            .unwrap();
            assert_eq!(ws.read(), (GOT_TEXT, b"hi".to_vec()));
        })
        .unwrap();
    }

    /// A connection whose client sends empty pongs for 3 s without a pause.
    fn flooded() -> Arc<Ws> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (stream, _) = listener.accept().unwrap();
        stream.set_nonblocking(true).unwrap();
        std::thread::spawn(move || {
            let pongs = masked(0x8a, b"", [0; 4]).repeat(10_000);
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until && client.write_all(&pongs).is_ok() {}
        });
        Arc::new(Ws::new(
            Taken {
                stream: TcpStream::from_std(stream),
                tls: None,
                buf: Vec::new(),
            },
            100,
        ))
    }

    /// The read of a client that sends without a pause never waited, so no
    /// other task ran on its worker, and neither the end of its task nor the
    /// time for the client's close was seen.
    #[test]
    fn a_client_that_sends_without_a_pause_does_not_hold_the_reader() {
        let _lock = crate::object::test_lock();
        crate::sched::run(1, || {
            // Cancelled by another task, on the only worker.
            let ws = flooded();
            let cancel = Cancel::inside();
            let from_beside = cancel.clone();
            crate::sched::spawn(move || {
                crate::reactor::sleep(Duration::from_millis(100));
                from_beside.cancel();
            })
            .unwrap();
            let started = Instant::now();
            assert_eq!(cancel.run(|| ws.read()), (CANCELLED, Vec::new()));
            assert!(started.elapsed() < Duration::from_secs(2));
            // A close the client does not answer.
            let ws = flooded();
            ws.flags().close_sent = Some(Instant::now() + Duration::from_millis(100));
            let started = Instant::now();
            assert_eq!(ws.read(), (ENDED, Vec::new()));
            assert!(started.elapsed() < Duration::from_secs(2));
        })
        .unwrap();
    }

    /// A connection and its client.
    fn pair() -> (Arc<Ws>, std::net::TcpStream) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (stream, _) = listener.accept().unwrap();
        stream.set_nonblocking(true).unwrap();
        let taken = Taken {
            stream: TcpStream::from_std(stream),
            tls: None,
            buf: Vec::new(),
        };
        (Arc::new(Ws::new(taken, 100)), client)
    }

    fn wait_until(done: impl Fn() -> bool) {
        while !done() {
            crate::reactor::sleep(Duration::from_millis(1));
        }
    }

    /// Reads on a task of its own, until the connection ends.
    fn reads(ws: &Arc<Ws>) {
        let reader = ws.clone();
        crate::sched::spawn(move || {
            assert_eq!(reader.read(), (ENDED, Vec::new()));
        })
        .unwrap();
    }

    /// The client's close ended the connection while the server's own waited
    /// for its turn to be written, so the client saw none.
    #[test]
    fn a_close_that_waits_for_its_turn_goes_out() {
        let _lock = crate::object::test_lock();
        let sent = crate::sched::run(1, || {
            let (ws, mut client) = pair();
            let held = ws.gate.enter().unwrap();
            let closer = ws.clone();
            crate::sched::spawn(move || closer.close(4001, b"")).unwrap();
            wait_until(|| ws.flags().closing);
            reads(&ws);
            client
                .write_all(&masked(0x88, &1000u16.to_be_bytes(), [0; 4]))
                .unwrap();
            crate::reactor::sleep(Duration::from_millis(100));
            drop(held);
            wait_until(|| ws.flags().ended);
            ws.send(TEXT, b"late");
            let mut sent = Vec::new();
            client.read_to_end(&mut sent).unwrap();
            assert_eq!(sent, frame(CLOSE, &4001u16.to_be_bytes()));
        });
        sent.unwrap();
    }

    /// So it did while the task that closes was about to write it.
    #[test]
    fn a_close_that_is_being_written_goes_out() {
        let _lock = crate::object::test_lock();
        let sent = crate::sched::run(1, || {
            let (ws, mut client) = pair();
            let held = ws.gate.enter().unwrap();
            // As `write_close` is once it has taken what the frame says.
            ws.flags().closing = true;
            reads(&ws);
            client
                .write_all(&masked(0x88, &1000u16.to_be_bytes(), [0; 4]))
                .unwrap();
            crate::reactor::sleep(Duration::from_millis(100));
            let bytes = frame(CLOSE, &4001u16.to_be_bytes());
            let soon = Instant::now() + Duration::from_secs(1);
            assert!(ws.write_all(&bytes, soon).is_ok(), "it has ended");
            ws.flags().close_sent = Some(soon);
            drop(held);
            wait_until(|| ws.flags().ended);
            let mut sent = Vec::new();
            client.read_to_end(&mut sent).unwrap();
            assert_eq!(sent, bytes);
        });
        sent.unwrap();
    }

    /// The time for the client's close ran from when the close was asked for,
    /// and ended a message that was still going out.
    #[test]
    fn a_close_waits_for_the_message_before_it() {
        let _lock = crate::object::test_lock();
        let sent = crate::sched::run(1, || {
            let (ws, mut client) = pair();
            let held = ws.gate.enter().unwrap();
            let closer = ws.clone();
            crate::sched::spawn(move || closer.close(4001, b"")).unwrap();
            reads(&ws);
            crate::reactor::sleep(CLOSE_WAIT + Duration::from_millis(200));
            assert!(!ws.flags().ended);
            let message = frame(TEXT, b"long");
            let soon = Instant::now() + Duration::from_secs(1);
            assert!(ws.write_all(&message, soon).is_ok());
            drop(held);
            // The client never answers.
            let from = Instant::now();
            wait_until(|| ws.flags().ended);
            assert!(from.elapsed() > CLOSE_WAIT - Duration::from_millis(100));
            let mut sent = Vec::new();
            client.read_to_end(&mut sent).unwrap();
            assert_eq!(
                sent,
                [message, frame(CLOSE, &4001u16.to_be_bytes())].concat()
            );
        });
        sent.unwrap();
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
    fn a_large_message_leaves_no_room_behind() {
        let m = [1, 2, 3, 4];
        let mut reader = Reader::default();
        reader.buf.extend(masked(0x82, &[7; 1_000_000], m));
        reader.buf.extend(masked(0x82, b"next", m));
        let large = Next::Message(BINARY, vec![7; 1_000_000]);
        assert!(reader.next(1_000_000) == Some(large));
        assert!(reader.buf.capacity() < 100, "{}", reader.buf.capacity());
        let next = Next::Message(BINARY, b"next".to_vec());
        assert_eq!(reader.next(1_000_000), Some(next));
        assert_eq!(reader.next(1_000_000), None);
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
