//! HTTP/2 (T126, T127, D84) through `h2`, without tokio's runtime: the
//! futures of `h2` run on Hex's tasks.
//!
//! - [`block_on`] runs a future on the running task: it polls it, and
//!   parks the task until the future's waker, the socket, the deadline or
//!   a cancellation wakes it.
//! - [`Io`] is a socket, plain or TLS, as `h2` reads and writes it
//!   (tokio's `AsyncRead` and `AsyncWrite`): a read or write that would
//!   block leaves the running task with the reactor, which wakes it. One
//!   after many others without a wait waits too, for a turn: `h2` reads for
//!   as long as there is something, and a client may see to that for good.
//! - The server ([`serve`]) drives each connection on the connection's
//!   task, and runs each stream on a task of its own, as a request of
//!   HTTP/1.1, with the same limits. A shutdown sends GOAWAY and lets the
//!   streams in progress finish. One without a stream may be asked to close
//!   for a new connection ([`crate::conns`]). The connection counts as open
//!   until its handlers have ended, also when the client has gone.
//! - The client ([`Client`]) sends the streams of one host over one
//!   connection. A task drives the connection while a request is in
//!   flight, then stops, so a connection kept for later keeps no task (and
//!   no program) running.

use std::future::Future;
use std::io::{self, ErrorKind, Read, Write};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake};
use std::time::{Duration, Instant};

use bytes::{Buf, Bytes};
use mio::net::TcpStream;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::{Handler, Limits, Request, Response, State};
use crate::reactor::{may_go_on, Registration, Wait};
use crate::system::Patient;
use crate::task::{charge_io, is_spent};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Wakes the task in [`block_on`] from a `std::task::Waker`.
struct Signal {
    woken: AtomicBool,
    /// The parked task, while it is parked.
    task: Mutex<Option<crate::task::Waker>>,
}

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.woken.store(true, Ordering::Release);
        // Under the lock: `block_on` takes the task back under it before
        // the task goes on, so an ended task is never woken.
        let mut task = lock(&self.task);
        if let Some(task) = task.take() {
            task.wake();
        }
    }
}

/// How [`block_on`] ended.
pub(crate) enum Run<T> {
    Done(T),
    TimedOut,
    /// The task was cancelled (T69).
    Cancelled,
}

/// Runs `future` on the running task until it is done, `deadline` passes,
/// or the task is cancelled.
pub(crate) fn block_on<F: Future>(future: F, deadline: Option<Instant>) -> Run<F::Output> {
    let mut future = std::pin::pin!(future);
    let signal = Arc::new(Signal {
        woken: AtomicBool::new(false),
        task: Mutex::new(None),
    });
    let waker = std::task::Waker::from(signal.clone());
    let mut cx = Context::from_waker(&waker);
    let alarm = deadline.map(|d| {
        let waker = waker.clone();
        crate::reactor::after(d.saturating_duration_since(Instant::now()), move || {
            waker.wake()
        })
    });
    let result = loop {
        // A future may have something to do each time, and never wait.
        match may_go_on(deadline) {
            Wait::Ready => {}
            Wait::TimedOut => break Run::TimedOut,
            Wait::Cancelled => break Run::Cancelled,
        }
        signal.woken.store(false, Ordering::Release);
        if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            break Run::Done(out);
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break Run::TimedOut;
        }
        *lock(&signal.task) = crate::task::Waker::current();
        if signal.woken.load(Ordering::Acquire) {
            continue;
        }
        // Parks once: any wake polls again.
        let mut parked = false;
        if !crate::scope::park_until(|| std::mem::replace(&mut parked, true)) {
            break Run::Cancelled;
        }
    };
    *lock(&signal.task) = None;
    if let Some(alarm) = alarm {
        alarm.stop();
    }
    result
}

/// A connection as `h2` reads and writes it.
pub(crate) struct Io {
    stream: Arc<TcpStream>,
    registration: Arc<Registration>,
    tls: Option<rustls::Connection>,
    /// Plain bytes read before `h2` took the connection.
    early: Vec<u8>,
    /// Something written waits for the socket to take it.
    unsent: Arc<AtomicBool>,
    moved: Arc<Moved>,
    /// How many more reads there may be, if that is not [`NO_END`].
    reads: Arc<AtomicUsize>,
    /// Whether the next read, and the next write, has let others run once.
    read_waited: bool,
    write_waited: bool,
}

/// Any number of reads: the task that reads lets others run.
const NO_END: usize = usize::MAX;

/// When a connection's socket last gave or took something, which shows that
/// the other side still reads: in milliseconds since `from`.
struct Moved {
    from: Instant,
    after: AtomicU64,
}

impl Moved {
    fn now(&self) {
        let after = u64::try_from(self.from.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.after.store(after, Ordering::Relaxed);
    }

    fn last(&self) -> Instant {
        self.from + Duration::from_millis(self.after.load(Ordering::Relaxed))
    }
}

impl Io {
    pub(crate) fn new(
        stream: TcpStream,
        registration: Arc<Registration>,
        tls: Option<rustls::Connection>,
        early: Vec<u8>,
    ) -> Io {
        Io {
            stream: Arc::new(stream),
            registration,
            tls,
            early,
            unsent: Arc::default(),
            moved: Arc::new(Moved {
                from: Instant::now(),
                after: AtomicU64::new(0),
            }),
            reads: Arc::new(AtomicUsize::new(NO_END)),
            read_waited: false,
            write_waited: false,
        }
    }

    /// Reads plain bytes; `Interrupted` after a turn's worth of records
    /// without any.
    fn read_some(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if !self.early.is_empty() {
            let n = out.len().min(self.early.len());
            out[..n].copy_from_slice(&self.early[..n]);
            self.early.drain(..n);
            return Ok(n);
        }
        let Some(tls) = &mut self.tls else {
            let read = (&*self.stream).read(out);
            charge_io(*read.as_ref().unwrap_or(&0));
            return read;
        };
        let mut first = true;
        loop {
            match tls.reader().read(out) {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                // Closed without TLS's `close_notify`: an end all the same.
                Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(0),
                Err(e) => return Err(e),
            }
            // What the TLS layer has to say first, such as session tickets.
            match flush_tls(tls, Patient(&self.stream, &self.registration)) {
                Ok(()) => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
            // Records without plain bytes may come without end.
            let few = self.reads.load(Ordering::Relaxed) != NO_END;
            if !std::mem::take(&mut first) && (few || is_spent()) {
                return Err(ErrorKind::Interrupted.into());
            }
            let read = tls.read_tls(&mut &*self.stream);
            charge_io(*read.as_ref().unwrap_or(&0));
            match read {
                Ok(0) => return Ok(0),
                Ok(_) => {
                    if let Err(e) = tls.process_new_packets() {
                        let _ = flush_tls(tls, Patient(&self.stream, &self.registration));
                        return Err(io::Error::new(ErrorKind::InvalidData, e));
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
}

/// `Pending` once the running task has done much without a wait: its future
/// is polled again at once, after [`block_on`] has let other tasks run. Only
/// once for each read or write, which `waited` remembers: `h2` reads first
/// at every poll, and what that costs may be a whole turn's budget, so that
/// a write would be put off for good (D482).
fn poll_turn(cx: &mut Context<'_>, waited: &mut bool) -> Poll<()> {
    if std::mem::take(waited) || !is_spent() {
        return Poll::Ready(());
    }
    *waited = true;
    cx.waker().wake_by_ref();
    Poll::Pending
}

/// Writes what `tls` has to send.
fn flush_tls(tls: &mut rustls::Connection, mut stream: Patient<'_>) -> io::Result<()> {
    while tls.wants_write() {
        match tls.write_tls(&mut stream) {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            wrote => _ = wrote?,
        }
    }
    Ok(())
}

impl AsyncRead for Io {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        loop {
            std::task::ready!(poll_turn(cx, &mut this.read_waited));
            match this.reads.load(Ordering::Relaxed) {
                NO_END => {}
                0 => return Poll::Pending,
                more => this.reads.store(more - 1, Ordering::Relaxed),
            }
            match this.read_some(buf.initialize_unfilled()) {
                Ok(n) => {
                    this.moved.now();
                    buf.advance(n);
                    return Poll::Ready(Ok(()));
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if !this.registration.poll_ready(true) {
                        return Poll::Pending;
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Poll::Ready(Err(e)),
            }
        }
    }
}

impl AsyncWrite for Io {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        // Until all is flushed, which `h2` does before it waits.
        this.unsent.store(true, Ordering::Relaxed);
        loop {
            std::task::ready!(poll_turn(cx, &mut this.write_waited));
            let tried = match &mut this.tls {
                None => Patient(&this.stream, &this.registration).write(buf),
                Some(tls) => {
                    // Into rustls's buffer, then as much to the socket as
                    // it takes.
                    let n = tls.writer().write(buf)?;
                    match flush_tls(tls, Patient(&this.stream, &this.registration)) {
                        Ok(()) => {}
                        Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                        Err(e) => return Poll::Ready(Err(e)),
                    }
                    if n > 0 || buf.is_empty() {
                        Ok(n)
                    } else {
                        Err(ErrorKind::WouldBlock.into())
                    }
                }
            };
            charge_io(*tried.as_ref().unwrap_or(&0));
            match tried {
                Ok(n) => {
                    this.moved.now();
                    return Poll::Ready(Ok(n));
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if !this.registration.poll_ready(false) {
                        return Poll::Pending;
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Poll::Ready(Err(e)),
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let Some(tls) = &mut this.tls else {
            this.unsent.store(false, Ordering::Relaxed);
            return Poll::Ready(Ok(()));
        };
        loop {
            match flush_tls(tls, Patient(&this.stream, &this.registration)) {
                Ok(()) => {
                    this.unsent.store(false, Ordering::Relaxed);
                    return Poll::Ready(Ok(()));
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if !this.registration.poll_ready(false) {
                        return Poll::Pending;
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Poll::Ready(Err(e)),
            }
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Some(tls) = &mut self.tls {
            tls.send_close_notify();
        }
        match self.as_mut().poll_flush(cx) {
            Poll::Ready(_) => {
                let _ = self.stream.shutdown(std::net::Shutdown::Write);
                Poll::Ready(Ok(()))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

// The server (T126).

/// The most streams a client may have open on one connection.
const MAX_STREAMS: u32 = 256;

/// How many streams that this side ended, by an answer before the end of the
/// request or by leaving a `fetch`, are remembered, and for how long. What
/// still comes for one is passed over (D477).
const REMEMBERED: usize = 1000;
const REMEMBERED_FOR: Duration = Duration::from_secs(30);

/// How many frames may come for streams that are forgotten, in the life of a
/// connection. Each is answered with a reset, which waits in memory while
/// the peer does not read; `h2` ends the connection past this, with all its
/// streams, and its own 1,024 is soon reached on one that lives long.
const MOST_LATE: usize = 20_000;

/// What small frames of data may cost before the connection ends: 256 bytes
/// each, less their own. `h2` gives it back when the program reads them, but
/// never for a stream that this side ended, and by itself it allows 128 of
/// them: an upload that writes line by line, or events that come while the
/// program works on one, has more on the way.
const SMALL_FRAMES: usize = MOST_LATE * 256;

/// The headers of HTTP/1.1 that HTTP/2 does without (RFC 9113 §8.2.2).
const CONNECTION_SPECIFIC: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-connection",
    "transfer-encoding",
    "upgrade",
    "te",
];

/// How long a connection that closes for a new one has to say so.
const GOODBYE: Duration = Duration::from_millis(500);
/// How long after an answer went out some of it may be on its way, if the
/// system does not say that some is ([`is_on_its_way`]).
const ON_ITS_WAY: Duration = Duration::from_secs(5);
/// How often a connection that closes looks whether it has waited enough for
/// a client that says nothing.
const LOOKS: Duration = Duration::from_millis(250);

/// How far a connection is with closing.
#[derive(Clone, Copy, PartialEq)]
enum Closing {
    No,
    /// It was idle for long, and has said goodbye. Its client may be reading
    /// its last answers still, and may have sent a request before it read
    /// that: it closes once the client has answered, or neither took nor sent
    /// anything for the idle time. It may be asked to close before, as any
    /// idle connection.
    Idle,
    /// The server stops, since then.
    Stops(Instant),
}

/// Serves HTTP/2 on a connection whose TLS handshake chose `h2`, until the
/// client goes, the connection stays idle, it is asked to close for a new
/// one while it is idle, or the server shuts down.
pub(super) fn serve(
    io: Io,
    state: &Arc<State>,
    limits: &Arc<Limits>,
    handler: &Handler,
    idle: &crate::conns::Idle,
) {
    let (stream, registration) = (io.stream.clone(), io.registration.clone());
    let (unsent, moved) = (io.unsent.clone(), io.moved.clone());
    let mut builder = h2::server::Builder::new();
    builder
        .max_header_list_size(u32::try_from(limits.header_bytes).unwrap_or(u32::MAX))
        .max_concurrent_streams(MAX_STREAMS)
        // A client may reset as many as it may open before one is taken.
        .max_pending_accept_reset_streams(MAX_STREAMS as usize)
        .max_concurrent_reset_streams(REMEMBERED)
        .reset_stream_duration(REMEMBERED_FOR)
        .max_local_error_reset_streams(Some(MOST_LATE))
        .data_frame_budget(SMALL_FRAMES);
    let deadline = Instant::now() + limits.header_time;
    let mut handshake = std::pin::pin!(builder.handshake::<_, Bytes>(io));
    let mut done = (state.idle).run(|| block_on(handshake.as_mut(), Some(deadline)));
    if matches!(done, Run::Cancelled) {
        // The server stops: the client's first request may be here already.
        let soon = deadline.min(Instant::now() + GOODBYE);
        done = (state.work).run(|| block_on(handshake.as_mut(), Some(soon)));
    }
    let Run::Done(Ok(mut connection)) = done else {
        return;
    };
    // The streams whose handlers run, at most `MAX_STREAMS` (R9): the
    // connection takes no new stream while that many run, so a client that
    // opens and resets streams cannot start handlers without end. A stream
    // the client resets has its handler cancelled.
    let mut open: Vec<Open> = Vec::new();
    let wake = Arc::new(Mutex::new(None::<std::task::Waker>));
    let mut closing = Closing::No;
    // Whether the grace time ended before the connection did.
    let mut cut = false;
    // The first stream comes within the header time from the start, as
    // the first request of HTTP/1.1 (D120, R10).
    let mut first = Some(deadline);
    // Whether no stream runs and every answer went out, and since when.
    let mut is_idle = false;
    let mut idle_from = Instant::now();
    let mut ended = false;
    // The server that stops waits for this connection while a stream runs or
    // its answer goes out. What a handler gave to `h2` is not sent yet, and
    // what is sent is not read yet: `rests` is since when there is nothing
    // of the first, and `answered` whether there was a stream at all.
    let mut busy: Option<super::Busy> = None;
    let mut rests: Option<Instant> = None;
    let mut answered = false;
    // The handlers that have ended are no longer `open`.
    let runs = |open: &mut Vec<Open>| {
        open.retain(|stream| !lock(&stream.parts).done);
        !open.is_empty()
    };
    loop {
        // Once it was asked to close, its own scope is cancelled.
        let scope = match (closing, idle.is_last()) {
            (Closing::Stops(_), _) => &state.work,
            (_, true) => &state.idle,
            (_, false) => idle.scope(),
        };
        // One that never sent a request is not waited for.
        let patience = match answered {
            true => limits.idle_time,
            false => super::SETTLES,
        };
        let now = Instant::now();
        // When to look again. What it waits for may begin only later: that is
        // seen then.
        let deadline = match (closing, first, rests) {
            (Closing::Stops(_), _, _) => now + LOOKS,
            (_, Some(first), _) => first,
            (Closing::No, None, Some(since)) => since + limits.idle_time,
            (Closing::No, None, None) => now + limits.idle_time,
            (Closing::Idle, None, _) => (moved.last() + patience).max(now + LOOKS),
        };
        let mut next = scope.run(|| {
            block_on(
                std::future::poll_fn(|cx| {
                    *lock(&wake) = Some(cx.waker().clone());
                    open.retain(|stream| stream.watch(cx));
                    let next = if open.len() >= MAX_STREAMS as usize {
                        // Driven without taking a stream: answers still go.
                        connection.poll_closed(cx).map(|_| None)
                    } else {
                        connection.poll_accept(cx)
                    };
                    let waits =
                        next.is_pending() && open.is_empty() && !unsent.load(Ordering::Relaxed);
                    match waits {
                        true => _ = rests.get_or_insert_with(Instant::now),
                        false => rests = None,
                    }
                    let stops = matches!(closing, Closing::Stops(_));
                    if waits && !stops {
                        busy = None;
                    }
                    if waits && !is_idle && !stops {
                        idle_from = Instant::now();
                        if !idle.is_last() {
                            is_idle = true;
                            idle.begin();
                        } else if first.is_none() {
                            // Its last streams have ended, and it does not
                            // stay for a client that never closes.
                            ended = true;
                            return Poll::Ready(None);
                        }
                    }
                    next
                }),
                Some(deadline),
            )
        });
        if ended {
            return leave(connection, stream, registration, state, idle, idle_from);
        }
        if std::mem::take(&mut is_idle) {
            idle.end();
            if idle.asked() && !state.idle.is_cancelled() {
                // To close for a new connection (D120), unless a stream came
                // before the wait ended.
                if !matches!(next, Run::Done(_)) {
                    let look = std::future::poll_fn(|cx| Poll::Ready(connection.poll_accept(cx)));
                    next = match block_on(look, None) {
                        Run::Done(Poll::Ready(came)) => Run::Done(came),
                        _ => {
                            return leave(connection, stream, registration, state, idle, idle_from)
                        }
                    };
                }
                if matches!(next, Run::Done(Some(Ok(_)))) {
                    idle.stay();
                }
            }
        }
        match next {
            Run::Done(Some(Ok((request, respond)))) => {
                first = None;
                answered = true;
                busy.get_or_insert_with(|| super::Busy::new(state));
                if idle.closes() {
                    // GOAWAY: the client opens its next streams elsewhere,
                    // and the connection closes once these have ended.
                    connection.graceful_shutdown();
                }
                // A stream costs as much as a small read, and starts a task.
                charge_io(0);
                let parts = Arc::new(Mutex::new(Parts {
                    respond: Some(respond),
                    send: None,
                    done: false,
                    wakers: Fanout::new(),
                }));
                let cancel = state.work.run(crate::scope::Cancel::inside);
                open.push(Open {
                    parts: parts.clone(),
                    cancel: cancel.clone(),
                });
                let (limits, handler, wake) = (limits.clone(), handler.clone(), wake.clone());
                let spawned = crate::sched::spawn(move || {
                    cancel.run(|| respond_to(request, &parts, &limits, &handler));
                    lock(&parts).done = true;
                    if let Some(waker) = lock(&wake).take() {
                        waker.wake();
                    }
                });
                if spawned.is_err() {
                    // No memory for a task: the stream is reset as its
                    // parts are dropped.
                    open.pop();
                }
            }
            Run::Done(_) => break,
            // Idle with no stream open: GOAWAY, as the end of keep-alive.
            Run::TimedOut if closing == Closing::No => {
                let idle =
                    first.is_some() || rests.is_some_and(|r| r.elapsed() >= limits.idle_time);
                if !open.is_empty() {
                    // Each has its own limits. One that has ended since the
                    // last look has an answer that is not sent yet.
                } else if idle {
                    connection.graceful_shutdown();
                    closing = Closing::Idle;
                    first = None;
                } else if rests.is_none() && moved.last().elapsed() >= limits.idle_time {
                    // The client does not take its answers.
                    break;
                }
            }
            Run::TimedOut if closing == Closing::Idle => {
                // Not `runs`, as above.
                if open.is_empty() && moved.last().elapsed() >= patience {
                    break;
                }
            }
            // The server stops: GOAWAY, then the streams in progress
            // finish within the grace time. The client takes its leave once
            // it has read the answers that are on their way.
            Run::Cancelled if !matches!(closing, Closing::Stops(_)) => {
                connection.graceful_shutdown();
                closing = Closing::Stops(Instant::now());
                if answered && rests.is_none_or(|since| is_on_its_way(since, &stream)) {
                    busy.get_or_insert_with(|| super::Busy::new(state));
                }
            }
            Run::TimedOut => {
                let Closing::Stops(from) = closing else {
                    continue;
                };
                let read = !answered || rests.is_some_and(|since| !is_on_its_way(since, &stream));
                let long = from.elapsed();
                if long >= limits.grace_time || (read && long >= super::SETTLES) {
                    break;
                }
            }
            Run::Cancelled => {
                cut = true;
                break;
            }
        }
    }
    // The socket closes, but the connection keeps its place among the open
    // ones until its handlers have ended, as in HTTP/1.1: a client that
    // comes, asks and goes would otherwise start handlers without end. They
    // go on as those of HTTP/1.1 do when the client has gone, and end with
    // the server.
    drop(connection);
    if answered && !cut && !runs(&mut open) {
        let stops = matches!(closing, Closing::Stops(_));
        return linger(stream, registration, state, idle, stops);
    }
    drop(stream);
    drop(registration);
    block_on(
        std::future::poll_fn(|cx| {
            *lock(&wake) = Some(cx.waker().clone());
            open.retain(|stream| !lock(&stream.parts).done);
            match open.is_empty() {
                true => Poll::Ready(()),
                false => Poll::Pending,
            }
        }),
        None,
    );
}

/// Whether some of the last answer may be on its way, which the connection had
/// written at `since`: for a moment, and as long as the client's side has not
/// taken all of it, as over a slow line.
fn is_on_its_way(since: Instant, stream: &TcpStream) -> bool {
    since.elapsed() < ON_ITS_WAY || crate::system::unsent(stream) > 0
}

/// Closes a connection without a stream for a new one. GOAWAY names the last
/// stream that was taken, so the client may send again one that is on its way.
fn leave(
    mut connection: h2::server::Connection<Io, Bytes>,
    stream: Arc<TcpStream>,
    registration: Arc<Registration>,
    state: &State,
    idle: &crate::conns::Idle,
    idle_from: Instant,
) {
    connection.abrupt_shutdown(h2::Reason::NO_ERROR);
    let closed = std::future::poll_fn(|cx| connection.poll_closed(cx));
    let _ = block_on(closed, Some(Instant::now() + GOODBYE));
    drop(connection);
    if is_on_its_way(idle_from, &stream) {
        linger(stream, registration, state, idle, false);
    }
}

/// Closes the socket of a connection that has ended. A client that still
/// reads its last answer gives back window meanwhile, and sending to a closed
/// socket would cut the answer off. A slow client does so seldom: it is waited
/// for longer where that holds up neither a new connection nor a stop.
fn linger(
    stream: Arc<TcpStream>,
    registration: Arc<Registration>,
    state: &State,
    idle: &crate::conns::Idle,
    stops: bool,
) {
    let owned = (Arc::into_inner(stream), Arc::into_inner(registration));
    if let (Some(stream), Some(registration)) = owned {
        let conn = super::Conn {
            stream: Some(stream),
            registration,
            buf: Vec::new(),
            tls: None,
            shaken: true,
            broken: false,
            drained: false,
        };
        let patient = idle.lingers() && !stops;
        conn.close(&state.work, patient);
    }
}

/// A stream whose handler runs: what it answers with, and its scope.
struct Open {
    parts: Arc<Mutex<Parts>>,
    cancel: crate::scope::Cancel,
}

impl Open {
    /// Whether the stream is still running, on the connection's task: a
    /// stream the client reset has its handler cancelled.
    fn watch(&self, cx: &mut Context<'_>) -> bool {
        let mut guard = lock(&self.parts);
        let parts = &mut *guard;
        if parts.done {
            return false;
        }
        let waker = parts.wakers.with_connection(cx.waker());
        let mut cx = Context::from_waker(&waker);
        let reset = match (&mut parts.respond, &mut parts.send) {
            (Some(respond), _) => respond.poll_reset(&mut cx).is_ready(),
            (None, Some(send)) => send.poll_reset(&mut cx).is_ready(),
            (None, None) => false,
        };
        if reset {
            self.cancel.cancel();
        }
        true
    }
}

/// One stream's way back: the response until its head is sent, then the
/// body's stream. Shared with the connection's task, which watches for a
/// reset; never held while a task parks.
struct Parts {
    respond: Option<h2::server::SendResponse<Bytes>>,
    send: Option<h2::SendStream<Bytes>>,
    /// The handler is done.
    done: bool,
    wakers: Arc<Fanout>,
}

/// The waker `h2` keeps for a stream's sending side. `h2` keeps one, for
/// `poll_reset` and `poll_capacity` alike, so the connection's task, which
/// watches for a reset, would take the place of the stream's task, which
/// waits for window: both register this, which wakes both.
struct Fanout {
    connection: Mutex<Option<std::task::Waker>>,
    stream: Mutex<Option<std::task::Waker>>,
}

impl Fanout {
    fn new() -> Arc<Fanout> {
        Arc::new(Fanout {
            connection: Mutex::new(None),
            stream: Mutex::new(None),
        })
    }

    fn with_connection(self: &Arc<Self>, waker: &std::task::Waker) -> std::task::Waker {
        *lock(&self.connection) = Some(waker.clone());
        std::task::Waker::from(self.clone())
    }

    fn with_stream(self: &Arc<Self>, waker: &std::task::Waker) -> std::task::Waker {
        *lock(&self.stream) = Some(waker.clone());
        std::task::Waker::from(self.clone())
    }
}

impl Wake for Fanout {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        for slot in [&self.connection, &self.stream] {
            let waker = lock(slot).clone();
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    }
}

/// Reads one stream's request, runs the handler and sends its answer.
fn respond_to(
    request: http::Request<h2::RecvStream>,
    parts: &Arc<Mutex<Parts>>,
    limits: &Limits,
    handler: &Handler,
) {
    let (head, body) = request.into_parts();
    let head_only = head.method == http::Method::HEAD;
    let limit = limits.body_bytes;
    // A multipart form is read by the handler, as it asks (T215, D206).
    let form = head
        .headers
        .get(http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| super::form::media_type(v) == "multipart/form-data");
    let (mut body, unread) = if form && !body.is_end_stream() {
        (None, Some(body))
    } else {
        (Some(body), None)
    };
    // As over HTTP/1.1, before any of it has come.
    let announced = (head.headers.get(http::header::CONTENT_LENGTH))
        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    let too_large = unread.is_none() && announced.is_some_and(|n| n > limit as u64);
    let read = block_on(
        async move {
            if too_large {
                return Ok(None);
            }
            let mut data = Vec::new();
            let Some(body) = body.as_mut() else {
                return Ok(Some(data));
            };
            while let Some(chunk) = body.data().await {
                let chunk = chunk?;
                let _ = body.flow_control().release_capacity(chunk.len());
                if data.len() + chunk.len() > limit {
                    return Ok(None);
                }
                data.extend_from_slice(&chunk);
            }
            Ok::<_, h2::Error>(Some(data))
        },
        Some(Instant::now() + limits.body_time),
    );
    let deadline = || Instant::now() + limits.write_time;
    let body = match read {
        Run::Done(Ok(Some(data))) => data,
        Run::Done(Ok(None)) => {
            return answer(
                parts,
                Response::text(413, "payload too large"),
                head_only,
                deadline(),
            )
        }
        Run::TimedOut => {
            return answer(
                parts,
                Response::text(408, "request timeout"),
                head_only,
                deadline(),
            )
        }
        // Reset by the client, or cancelled: no one to answer.
        Run::Done(Err(_)) | Run::Cancelled => return,
    };
    // `:authority` is HTTP/1.1's `host`.
    let mut headers = Vec::with_capacity(head.headers.len() + 1);
    if let Some(authority) = head.uri.authority() {
        if !head.headers.contains_key(http::header::HOST) {
            headers.push(("host".to_string(), authority.to_string()));
        }
    }
    for (name, value) in &head.headers {
        headers.push((
            name.as_str().to_string(),
            String::from_utf8_lossy(value.as_bytes()).into_owned(),
        ));
    }
    let request = Request {
        method: head.method.as_str().to_string(),
        target: head
            .uri
            .path_and_query()
            .map_or_else(|| "/".to_string(), |p| p.as_str().to_string()),
        headers,
        body,
        streamed: unread.is_some(),
    };
    let mut chunks = Chunks {
        parts: parts.clone(),
        write_time: limits.write_time,
        head_only,
        bodiless: false,
        failed: false,
        finished: false,
        unread,
        body_time: limits.body_time,
        body_deadline: None,
    };
    let response = super::with_stream(handler, request, &mut chunks);
    if crate::scope::cancelled() {
        // Reset by the client, or the server stopped: no one to answer.
        return;
    }
    let unsent = lock(parts).respond.is_some();
    if unsent {
        answer(parts, response, head_only, deadline());
    } else if !chunks.finished {
        // Written as it went: a body that did not end is reset.
        if let Some(send) = lock(parts).send.as_mut() {
            send.send_reset(h2::Reason::INTERNAL_ERROR);
        }
    }
}

/// Sends `data` on the stream's body as the client's window allows,
/// ending the stream after it with `end`, until `deadline` (R9): a client
/// that stops reading cannot make the server keep the whole body. Gives
/// whether it all went.
fn send_body(parts: &Mutex<Parts>, mut data: Bytes, end: bool, deadline: Instant) -> bool {
    while !data.is_empty() {
        match lock(parts).send.as_mut() {
            Some(send) => send.reserve_capacity(data.len()),
            None => return false,
        }
        let granted = block_on(
            std::future::poll_fn(|cx| {
                let mut guard = lock(parts);
                let parts = &mut *guard;
                let waker = parts.wakers.with_stream(cx.waker());
                let mut cx = Context::from_waker(&waker);
                match parts.send.as_mut() {
                    Some(send) => send.poll_capacity(&mut cx),
                    None => Poll::Ready(None),
                }
            }),
            Some(deadline),
        );
        let n = match granted {
            Run::Done(Some(Ok(n))) => n.min(data.len()),
            _ => return false,
        };
        charge_io(n);
        if n == 0 {
            continue;
        }
        let last = end && n == data.len();
        let sent = match lock(parts).send.as_mut() {
            // A part of the same bytes, not a copy of them (R17).
            Some(send) => send.send_data(data.split_to(n), last),
            None => return false,
        };
        if sent.is_err() {
            return false;
        }
        if last {
            return true;
        }
    }
    if end {
        return match lock(parts).send.as_mut() {
            Some(send) => send.send_data(Bytes::new(), true).is_ok(),
            None => false,
        };
    }
    true
}

/// An answer written as it is made, in data frames (T129).
struct Chunks {
    parts: Arc<Mutex<Parts>>,
    write_time: std::time::Duration,
    head_only: bool,
    bodiless: bool,
    failed: bool,
    finished: bool,
    /// The body the handler has not read yet (T215): the stream's, whose
    /// window is given back as the handler reads it, so a form nobody
    /// reads costs nothing. It is dropped with the stream's task.
    unread: Option<h2::RecvStream>,
    body_time: std::time::Duration,
    body_deadline: Option<Instant>,
}

impl super::Stream for Chunks {
    fn read_body(&mut self) -> Result<Option<Vec<u8>>, super::BodyStop> {
        let Some(stream) = self.unread.as_mut() else {
            return Ok(None);
        };
        let deadline = *self
            .body_deadline
            .get_or_insert_with(|| Instant::now() + self.body_time);
        let read = block_on(stream.data(), Some(deadline));
        match read {
            Run::Done(Some(Ok(piece))) => {
                charge_io(piece.len());
                let _ = stream.flow_control().release_capacity(piece.len());
                Ok(Some(piece.to_vec()))
            }
            Run::Done(None) => {
                self.unread = None;
                Ok(None)
            }
            Run::TimedOut => {
                self.unread = None;
                Err(super::BodyStop::TimedOut)
            }
            Run::Done(Some(Err(_))) => {
                self.unread = None;
                Err(super::BodyStop::Closed)
            }
            Run::Cancelled => Err(super::BodyStop::Cancelled),
        }
    }

    fn write(&mut self, status: u16, headers: &[(String, String)], part: &[u8]) -> bool {
        if self.failed || self.finished {
            return false;
        }
        let respond = lock(&self.parts).respond.take();
        if let Some(mut respond) = respond {
            self.bodiless = matches!(status, 204 | 304);
            // A `content-length` the handler gave a stream (a static
            // file known in full, T216) is sent as it is.
            let declared = headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse().ok());
            let Some(head) = head_of(status, headers, declared) else {
                // A head that could split the answer: a plain 500.
                lock(&self.parts).respond = Some(respond);
                answer(
                    &self.parts,
                    Response::text(500, "internal server error"),
                    self.head_only,
                    Instant::now() + self.write_time,
                );
                self.failed = true;
                self.finished = true;
                return false;
            };
            let end = self.head_only || self.bodiless;
            match respond.send_response(head, end) {
                Ok(send) => lock(&self.parts).send = Some(send),
                Err(_) => self.failed = true,
            }
            self.finished = end;
        }
        if !self.failed
            && !self.head_only
            && !self.bodiless
            && !part.is_empty()
            && !send_body(
                &self.parts,
                Bytes::copy_from_slice(part),
                false,
                Instant::now() + self.write_time,
            )
        {
            self.failed = true;
        }
        !self.failed
    }

    fn finish(&mut self) -> bool {
        if self.failed || lock(&self.parts).respond.is_some() {
            return false;
        }
        if !self.finished {
            self.finished = true;
            if !send_body(
                &self.parts,
                Bytes::new(),
                true,
                Instant::now() + self.write_time,
            ) {
                self.failed = true;
            }
        }
        !self.failed
    }
}

/// Sends `response`, or a plain 500 when it cannot be sent as it is, by
/// `deadline`.
fn answer(parts: &Mutex<Parts>, response: Response, head_only: bool, deadline: Instant) {
    // The body is handed to the stream as it is, not copied (R17).
    let whole = |r: Response| {
        let head = head_of(r.status, &r.headers, Some(r.body.len()))?;
        let body = if head_only || matches!(r.status, 204 | 304) {
            Bytes::new()
        } else {
            Bytes::from(r.body)
        };
        Some((head, body))
    };
    let built = whole(response).or_else(|| whole(Response::text(500, "internal server error")));
    let Some((head, body)) = built else {
        return;
    };
    let Some(mut respond) = lock(parts).respond.take() else {
        return;
    };
    let end = body.is_empty();
    match respond.send_response(head, end) {
        Ok(send) => lock(parts).send = Some(send),
        Err(_) => return,
    }
    if !end && !send_body(parts, body, true, deadline) {
        if let Some(send) = lock(parts).send.as_mut() {
            send.send_reset(h2::Reason::CANCEL);
        }
    }
}

/// The head of an answer in HTTP/2, as `head_of` writes it in HTTP/1.1,
/// with `content-length` when `length` is known; `None` when a header
/// could split it or the status is not from 200 to 599.
fn head_of(
    status: u16,
    headers: &[(String, String)],
    length: Option<usize>,
) -> Option<http::Response<()>> {
    if !(200..=599).contains(&status) {
        return None;
    }
    let mut builder = http::Response::builder().status(status);
    for (name, value) in headers {
        let lower = name.to_ascii_lowercase();
        if super::OWN.contains(&lower.as_str()) || CONNECTION_SPECIFIC.contains(&lower.as_str()) {
            continue;
        }
        let name = http::HeaderName::from_bytes(lower.as_bytes()).ok()?;
        let value = http::HeaderValue::from_str(value).ok()?;
        builder = builder.header(name, value);
    }
    builder = builder.header(
        "date",
        crate::clock::http_date(crate::clock::hex_time_wall()),
    );
    if let (Some(n), false) = (length, matches!(status, 204 | 304)) {
        builder = builder.header("content-length", n);
    }
    builder.body(()).ok()
}

// The client (T127).

/// One HTTP/2 connection of the client, shared by the streams to its host.
pub(crate) struct Client {
    send: h2::client::SendRequest<Piece>,
    driver: Mutex<Driver>,
    registration: Arc<Registration>,
    /// The connection's [`Io::reads`].
    reads: Arc<AtomicUsize>,
    dead: AtomicBool,
}

/// Who drives the connection: a task while streams are in flight.
struct Driver {
    connection: Option<h2::client::Connection<Io, Piece>>,
    in_flight: usize,
    /// When the last stream ended, or the connection was opened.
    idle_since: Instant,
    running: bool,
    /// The driving task's, to stop it when the last stream ends.
    waker: Option<std::task::Waker>,
}

/// How a stream failed, once recorded.
pub(crate) enum Failed {
    /// The server did not take the stream: another connection may.
    Refused,
    /// The connection ended before the answer. The server may have taken the
    /// stream, but the method may be sent twice.
    Unanswered,
    /// It is not sent again.
    ForGood,
}

/// A stream in flight, which keeps the connection driven.
struct Flight(Arc<Client>);

impl Drop for Flight {
    fn drop(&mut self) {
        let mut driver = lock(&self.0.driver);
        driver.in_flight -= 1;
        if driver.in_flight == 0 {
            driver.idle_since = Instant::now();
            if let Some(waker) = driver.waker.take() {
                waker.wake();
            }
        }
    }
}

/// Records an error of `h2`, as Node writes those of its HTTP/2 client.
fn record_h2(error: &h2::Error, peer: &str) {
    match error.get_io() {
        Some(e) => crate::net::record("read", e, peer),
        None => crate::net::set_last(crate::net::RESET, error.to_string()),
    }
}

impl Client {
    /// The client of a connection whose TLS handshake chose `h2`; `None`
    /// once the failure is recorded.
    pub(crate) fn start(
        stream: TcpStream,
        registration: Registration,
        tls: rustls::Connection,
        deadline: Option<Instant>,
        peer: &str,
    ) -> Option<Arc<Client>> {
        let registration = Arc::new(registration);
        let io = Io::new(stream, registration.clone(), Some(tls), Vec::new());
        let reads = io.reads.clone();
        // Every `fetch` to a host shares the connection, so what one that was
        // cancelled leaves behind may not end it for the others.
        let mut builder = h2::client::Builder::new();
        builder
            .max_concurrent_reset_streams(REMEMBERED)
            .reset_stream_duration(REMEMBERED_FOR)
            .max_local_error_reset_streams(Some(MOST_LATE))
            .data_frame_budget(SMALL_FRAMES);
        let handshake = block_on(builder.handshake::<_, Piece>(io), deadline);
        registration.forget_waiters();
        match handshake {
            Run::Done(Ok((send, connection))) => Some(Arc::new(Client {
                send,
                driver: Mutex::new(Driver {
                    connection: Some(connection),
                    in_flight: 0,
                    idle_since: Instant::now(),
                    running: false,
                    waker: None,
                }),
                registration,
                reads,
                dead: AtomicBool::new(false),
            })),
            Run::Done(Err(e)) => {
                record_h2(&e, peer);
                None
            }
            Run::TimedOut => {
                super::client::timed_out();
                None
            }
            Run::Cancelled => {
                crate::net::set_last(crate::net::CANCELLED, String::new());
                None
            }
        }
    }

    /// Whether the connection ended, refused a stream or left one without
    /// an answer, or has been idle for as long as a kept connection of
    /// HTTP/1.1 may be: nobody reads an idle one, so the server may have
    /// closed it, and a machine that slept meanwhile is never told.
    pub(crate) fn is_dead(&self) -> bool {
        if self.dead.load(Ordering::Acquire) {
            return true;
        }
        let idle = super::client::patience().idle;
        self.idle_since().is_some_and(|at| at.elapsed() >= idle)
    }

    /// Since when no stream is in flight; `None` while one is. Does not wait
    /// for who drives the connection, as the reactor's thread asks.
    pub(super) fn idle_since(&self) -> Option<Instant> {
        let driver = self.driver.try_lock().ok()?;
        (driver.in_flight == 0).then_some(driver.idle_since)
    }

    /// Reads what the server sent while no stream was in flight and no one
    /// drove the connection: most close one that is idle for a while. Gives
    /// whether it is still open.
    fn still_open(&self) -> bool {
        let look = |cx: &mut Context<'_>| Poll::Ready(self.look(&mut lock(&self.driver), cx));
        let looked = block_on(std::future::poll_fn(look), None);
        let open = matches!(looked, Run::Done(true));
        if !open {
            self.dead.store(true, Ordering::Release);
        }
        open
    }

    /// [`Client::still_open`] for the reactor's thread, which waits for
    /// nobody, and reads no more than [`Self::FEW`] times: a server may send
    /// without an end. One that stops asks here whether its last answer has
    /// arrived, and waited five seconds for what nobody read (D498).
    pub(super) fn look_while_idle(&self) {
        self.look_with(Self::FEW);
    }

    fn look_with(&self, reads: usize) {
        let Ok(mut driver) = self.driver.try_lock() else {
            return;
        };
        if driver.in_flight > 0 || driver.running {
            return;
        }
        self.reads.store(reads, Ordering::Relaxed);
        let mut cx = Context::from_waker(std::task::Waker::noop());
        // A panic in there would end the thread, and every wait with it.
        let look = std::panic::AssertUnwindSafe(|| self.look(&mut driver, &mut cx));
        let open = std::panic::catch_unwind(look).unwrap_or(false);
        self.reads.store(NO_END, Ordering::Relaxed);
        if !open {
            self.dead.store(true, Ordering::Release);
        }
    }

    /// The reads of one look, of 16 KB at most.
    const FEW: usize = 8;

    /// Whether the connection is open, after what it has to read and answer
    /// now, unless a task drives it.
    fn look(&self, driver: &mut Driver, cx: &mut Context<'_>) -> bool {
        if driver.running {
            return true;
        }
        let ended = match driver.connection.as_mut() {
            Some(connection) => Pin::new(connection).poll(cx).is_ready(),
            None => true,
        };
        if ended {
            driver.connection = None;
        }
        // As in `drive`.
        self.registration.forget_waiters();
        !ended
    }

    fn begin(self: &Arc<Self>) -> Flight {
        let mut driver = lock(&self.driver);
        driver.in_flight += 1;
        if !driver.running && driver.connection.is_some() {
            driver.running = true;
            let client = self.clone();
            if crate::sched::spawn(move || client.drive()).is_err() {
                // No stream would get an answer: this one waited for it as
                // long as it may (D487).
                driver.running = false;
                driver.connection = None;
                self.dead.store(true, Ordering::Release);
            }
        }
        Flight(self.clone())
    }

    /// Drives the connection until no stream is in flight, or it ends.
    fn drive(self: Arc<Self>) {
        let ended = block_on(
            std::future::poll_fn(|cx| {
                let mut driver = lock(&self.driver);
                let closed = match driver.connection.as_mut() {
                    Some(connection) => Pin::new(connection).poll(cx).is_ready(),
                    None => true,
                };
                if closed {
                    driver.connection = None;
                } else if driver.in_flight > 0 {
                    driver.waker = Some(cx.waker().clone());
                    return Poll::Pending;
                }
                // Under the lock, so that a stream that starts now finds no
                // driver and starts one: from here on the reactor wakes no
                // one for this connection.
                driver.running = false;
                driver.waker = None;
                self.registration.forget_waiters();
                Poll::Ready(closed)
            }),
            None,
        );
        if !matches!(ended, Run::Done(false)) {
            self.dead.store(true, Ordering::Release);
        }
    }

    /// [`Client::exchange`] on a connection just opened: others use it too
    /// by then, and the server may take fewer streams at once than came
    /// before it had said so. One it refused is sent again.
    pub(crate) fn first_exchange(
        self: &Arc<Self>,
        ask: &super::client::Ask<'_>,
    ) -> Result<super::client::Answer, Failed> {
        match self.exchange(ask) {
            Err(Failed::Refused) => self.exchange(ask),
            answer => answer,
        }
    }

    /// Sends `ask` as one stream and reads the whole answer. `Refused` or
    /// `Unanswered` when it may be sent again on another connection: the server
    /// closed this one before it answered, and did not take the request, or
    /// the method may be sent twice (RFC 9113 §8.7).
    pub(crate) fn exchange(
        self: &Arc<Self>,
        ask: &super::client::Ask<'_>,
    ) -> Result<super::client::Answer, Failed> {
        let Some(request) = request_of(ask) else {
            crate::net::set_last(
                super::client::INVALID_REQUEST,
                "a header name or value is not valid".to_string(),
            );
            return Err(Failed::ForGood);
        };
        if !self.still_open() {
            crate::net::set_last(crate::net::RESET, "other side closed".to_string());
            return Err(Failed::Refused);
        }
        let _flight = self.begin();
        let send = self.send.clone();
        let body = Bytes::copy_from_slice(ask.body);
        let empty = body.is_empty();
        let limits = super::client::patience();
        // The body of the request with no pause longer than the gap, the head
        // of the answer within its time after that, then the answer's body
        // with no such pause and no more than the limit (D121, R11, D481).
        let exchange = async move {
            let mut send = send.ready().await?;
            send.send_request(request, empty)
        };
        let until = |by: Instant| Some(ask.deadline.map_or(by, |d| d.min(by)));
        let peer = format!("{}:{}", ask.host, ask.port);
        let unanswered = |e: &h2::Error| {
            // A stream hears of GOAWAY only if its number is above the last one
            // that this names: the server did not take it (RFC 9113 §6.8).
            let untaken = e.is_go_away() && e.is_remote();
            let refused = e.is_reset() && e.reason() == Some(h2::Reason::REFUSED_STREAM);
            if e.is_io() || untaken {
                self.dead.store(true, Ordering::Release);
            }
            if refused || untaken {
                Failed::Refused
            } else if e.is_io() && super::client::idempotent(ask.method) {
                Failed::Unanswered
            } else {
                Failed::ForGood
            }
        };
        let start_by = super::client::sooner(ask.deadline, limits.head);
        let started = match block_on(exchange, start_by) {
            Run::Done(Ok(started)) => started,
            Run::Done(Err(e)) => {
                record_h2(&e, &peer);
                self.dead.store(true, Ordering::Release);
                return Err(Failed::Refused);
            }
            Run::TimedOut => {
                super::client::timed_out();
                return Err(Failed::ForGood);
            }
            Run::Cancelled => {
                crate::net::set_last(crate::net::CANCELLED, String::new());
                return Err(Failed::ForGood);
            }
        };
        let (mut response, stream) = started;
        let mut upload = Upload::new(stream, body);
        let mut informational = 0;
        let answer = loop {
            let by = until(upload.answer_by(limits));
            // The answer, past the informational ones before it, such as 103
            // Early Hints; none when those are too many.
            let answer = std::future::poll_fn(|cx| {
                upload.poll(cx);
                while let Poll::Ready(Some(Ok(_))) = response.poll_informational(cx) {
                    informational += 1;
                    if informational > limits.informational {
                        return Poll::Ready(Ok(None));
                    }
                }
                Pin::new(&mut response).poll(cx).map_ok(Some)
            });
            match block_on(answer, by) {
                // More of the body went out meanwhile.
                Run::TimedOut if until(upload.answer_by(limits)) > by => {}
                ended => break ended,
            }
        };
        let (parts, mut received) = match answer {
            Run::Done(Ok(Some(response))) => response.into_parts(),
            Run::Done(Ok(None)) => {
                super::client::too_many_informational(limits.informational);
                return Err(Failed::ForGood);
            }
            Run::Done(Err(e)) => {
                record_h2(&e, &peer);
                return Err(unanswered(&e));
            }
            Run::TimedOut => {
                // The next request goes to a new connection; this one may
                // lead nowhere.
                self.dead.store(true, Ordering::Release);
                super::client::timed_out();
                return Err(Failed::ForGood);
            }
            Run::Cancelled => {
                crate::net::set_last(crate::net::CANCELLED, String::new());
                return Err(Failed::ForGood);
            }
        };
        let mut data = Vec::new();
        let mut came = Instant::now();
        loop {
            let by = until(came.max(upload.went()) + limits.gap);
            let part = std::future::poll_fn(|cx| {
                // The server may answer as it reads.
                upload.poll(cx);
                received.poll_data(cx)
            });
            match block_on(part, by) {
                Run::TimedOut if until(came.max(upload.went()) + limits.gap) > by => {}
                Run::Done(None) => break,
                Run::Done(Some(Ok(chunk))) => {
                    came = Instant::now();
                    charge_io(chunk.len());
                    let _ = received.flow_control().release_capacity(chunk.len());
                    if data.len() + chunk.len() > limits.body {
                        super::client::too_large();
                        return Err(Failed::ForGood);
                    }
                    data.extend_from_slice(&chunk);
                }
                Run::Done(Some(Err(e))) => {
                    record_h2(&e, &peer);
                    return Err(Failed::ForGood);
                }
                Run::TimedOut => {
                    super::client::timed_out();
                    return Err(Failed::ForGood);
                }
                Run::Cancelled => {
                    crate::net::set_last(crate::net::CANCELLED, String::new());
                    return Err(Failed::ForGood);
                }
            }
        }
        upload.end();
        Ok(super::client::Answer {
            status: parts.status.as_u16(),
            // HTTP/2 has no reason phrase: `statusText` is empty, as in
            // browsers.
            reason: String::new(),
            headers: parts
                .headers
                .iter()
                .map(|(n, v)| {
                    (
                        n.as_str().to_string(),
                        String::from_utf8_lossy(v.as_bytes()).into_owned(),
                    )
                })
                .collect(),
            body: data,
        })
    }
}

/// A part of the body of a request in the hands of `h2`, which tells how much
/// of it has gone out.
struct Piece {
    bytes: Bytes,
    out: Arc<Mutex<Out>>,
}

/// How much of the body that `h2` has did not go out yet.
struct Out {
    left: usize,
    /// When something went out last, or the request did.
    went: Instant,
    /// The task that waits until nothing is left.
    waker: Option<std::task::Waker>,
}

impl Buf for Piece {
    fn remaining(&self) -> usize {
        self.bytes.remaining()
    }

    fn chunk(&self) -> &[u8] {
        self.bytes.chunk()
    }

    fn advance(&mut self, count: usize) {
        self.bytes.advance(count);
        let waker = {
            let mut out = lock(&self.out);
            out.left -= count;
            out.went = Instant::now();
            if out.left == 0 {
                out.waker.take()
            } else {
                None
            }
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// The body of a request on its way, of which `h2` gets no more than the
/// server has room for, and the end only when all of it has gone out.
///
/// A server may answer before it has read the body, and need not say that it
/// wants no more of it (RFC 9113 §8.1). What is left of the body then keeps
/// the stream open for good, and a hundred of these the server from taking
/// another, unless the stream is reset. But `h2` 0.4 passes over the reset of
/// a stream whose end it has, while it writes a part of it; what is left of
/// that part goes back to its queue, for which the server may have no room any
/// more: it can take room back (§6.9.2). So `h2` does not have the end as long
/// as it has some of the body (D481).
struct Upload {
    stream: h2::SendStream<Piece>,
    rest: Bytes,
    out: Arc<Mutex<Out>>,
    /// When the end was handed on.
    ended: Option<Instant>,
}

impl Upload {
    /// The upload of `body` on `stream`, which has ended if `body` is empty.
    fn new(stream: h2::SendStream<Piece>, body: Bytes) -> Upload {
        let went = Instant::now();
        Upload {
            stream,
            ended: body.is_empty().then_some(went),
            rest: body,
            out: Arc::new(Mutex::new(Out {
                left: 0,
                went,
                waker: None,
            })),
        }
    }

    /// Hands on what there is room for, and the end after it, and wakes `cx`
    /// when there is more to do. An error shows in the answer.
    fn poll(&mut self, cx: &mut Context<'_>) {
        while !self.rest.is_empty() {
            self.stream.reserve_capacity(self.rest.len());
            let room = self.stream.capacity().min(self.rest.len());
            if room == 0 {
                match self.stream.poll_capacity(cx) {
                    Poll::Ready(Some(Ok(_))) => continue,
                    Poll::Ready(_) => return self.lost(),
                    Poll::Pending => return,
                }
            }
            let part = self.rest.split_to(room);
            if !self.hand_on(part, false) {
                return self.lost();
            }
        }
        if self.ended.is_none() {
            {
                let mut out = lock(&self.out);
                if out.left > 0 {
                    out.waker = Some(cx.waker().clone());
                    return;
                }
            }
            self.end_it();
        }
    }

    /// Gives `part` to `h2`; false when the stream takes no more.
    fn hand_on(&mut self, bytes: Bytes, last: bool) -> bool {
        lock(&self.out).left += bytes.len();
        let out = self.out.clone();
        self.stream.send_data(Piece { bytes, out }, last).is_ok()
    }

    fn end_it(&mut self) {
        self.hand_on(Bytes::new(), true);
        self.ended = Some(Instant::now());
    }

    /// The stream has ended, or the connection.
    fn lost(&mut self) {
        self.rest.clear();
        self.ended = Some(Instant::now());
    }

    /// When something of the body went out last.
    fn went(&self) -> Instant {
        lock(&self.out).went
    }

    /// Until when the head of the answer must come, or more of the body go out
    /// before it.
    fn answer_by(&self, limits: &super::client::Patience) -> Instant {
        match self.ended {
            Some(at) => at + limits.head,
            None => self.went() + limits.gap,
        }
    }

    /// The answer is whole: nobody asks for the rest of the body any more.
    fn end(mut self) {
        if self.ended.is_some() {
            return;
        }
        if self.rest.is_empty() && lock(&self.out).left == 0 {
            self.end_it();
        } else {
            self.stream.send_reset(h2::Reason::NO_ERROR);
        }
    }
}

/// The request of `ask` in HTTP/2: `:authority` instead of `host`, without
/// the headers of HTTP/1.1's connections; `None` for a header that is not
/// valid.
fn request_of(ask: &super::client::Ask<'_>) -> Option<http::Request<()>> {
    let scheme = if ask.secure { "https" } else { "http" };
    let uri = format!("{scheme}://{}{}", super::client::authority(ask), ask.target);
    let mut builder = http::Request::builder().method(ask.method).uri(uri);
    let has = |wanted: &str| {
        ask.headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(wanted))
    };
    for (name, value) in &ask.headers {
        let lower = name.to_ascii_lowercase();
        if lower == "host"
            || super::client::OWN.contains(&lower.as_str())
            || CONNECTION_SPECIFIC.contains(&lower.as_str())
        {
            continue;
        }
        let name = http::HeaderName::from_bytes(lower.as_bytes()).ok()?;
        let value = http::HeaderValue::from_str(value).ok()?;
        builder = builder.header(name, value);
    }
    if !has("accept") {
        builder = builder.header("accept", "*/*");
    }
    if !has("user-agent") {
        builder = builder.header("user-agent", "hex");
    }
    if !has("accept-encoding") {
        builder = builder.header("accept-encoding", super::client::ACCEPT_ENCODING);
    }
    if !ask.body.is_empty() || matches!(ask.method, "POST" | "PUT" | "PATCH") {
        builder = builder.header("content-length", ask.body.len());
    }
    builder.body(()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::client::Ask;
    use crate::http::{bind, Limits};
    use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
    use std::time::Duration;

    const CA: &str = include_str!("../../../hex-cli/tests/tls/ca.pem");
    const CERT: &str = include_str!("../../../hex-cli/tests/tls/server.pem");
    const KEY: &str = include_str!("../../../hex-cli/tests/tls/server-key.pem");

    fn shake(tls: &mut rustls::Connection, stream: &TcpStream, registration: &Registration) {
        loop {
            match crate::tls::handshake(tls, Patient(stream, registration)) {
                crate::tls::Step::Ready(_) => break,
                crate::tls::Step::Again => {}
                crate::tls::Step::Wait(readable) => {
                    crate::net::wait_for(registration, readable, None);
                }
                crate::tls::Step::End => panic!("the TLS handshake: the server closed"),
                crate::tls::Step::Failed(why) => panic!("the TLS handshake failed: {why:?}"),
            }
        }
    }

    /// A TLS connection to the test server on `port` that chose `h2`.
    fn tls_socket(port: u16) -> (TcpStream, Registration, rustls::Connection) {
        let config = crate::tls::client_config(CA, vec![b"h2".to_vec()], true).unwrap();
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let Ok(mut socket) = crate::net::connect_one(addr, None) else {
            panic!("no connection to {addr}");
        };
        let (stream, registration) = (
            socket.stream.take().unwrap(),
            socket.registration.take().unwrap(),
        );
        let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
        let conn = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
        let mut tls = rustls::Connection::Client(conn);
        shake(&mut tls, &stream, &registration);
        (stream, registration, tls)
    }

    /// A bare `h2` client on `port`, with `window` as its initial window,
    /// its connection driven by a task of its own.
    fn raw_client(port: u16, window: u32) -> h2::client::SendRequest<Bytes> {
        let (stream, registration, tls) = tls_socket(port);
        let registration = Arc::new(registration);
        let io = Io::new(stream, registration.clone(), Some(tls), Vec::new());
        let mut builder = h2::client::Builder::new();
        builder.initial_window_size(window);
        let Run::Done(Ok((send, connection))) = block_on(builder.handshake(io), None) else {
            panic!("no h2 handshake");
        };
        registration.forget_waiters();
        crate::sched::spawn(move || {
            let _ = block_on(connection, Some(Instant::now() + Duration::from_secs(20)));
        })
        .unwrap();
        send
    }

    fn get(path: &str) -> http::Request<()> {
        http::Request::builder()
            .uri(format!("https://localhost{path}"))
            .body(())
            .unwrap()
    }

    /// A connection to the test server on `port`, as `Http.fetch` opens
    /// one, trusting the test CA and offering only `h2`.
    fn connect(port: u16) -> Arc<Client> {
        let config = crate::tls::client_config(CA, vec![b"h2".to_vec()], true).unwrap();
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let Ok(mut socket) = crate::net::connect_one(addr, None) else {
            panic!("no connection to {addr}");
        };
        let (stream, registration) = (
            socket.stream.take().unwrap(),
            socket.registration.take().unwrap(),
        );
        let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
        let conn = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
        let mut tls = rustls::Connection::Client(conn);
        shake(&mut tls, &stream, &registration);
        assert_eq!(tls.alpn_protocol(), Some(&b"h2"[..]));
        Client::start(stream, registration, tls, None, "test").unwrap()
    }

    fn ask<'a>(port: u16, method: &'a str, target: &'a str, body: &'a [u8]) -> Ask<'a> {
        Ask {
            secure: true,
            host: "localhost",
            port,
            method,
            target,
            headers: vec![("x-test".to_string(), "1".to_string())],
            body,
            deadline: Some(Instant::now() + Duration::from_secs(10)),
        }
    }

    /// Serves HTTPS with `handler`, runs `client` with the port and a way
    /// to stop the server on a task of its own, then stops the server.
    fn serve(handler: Handler, client: impl FnOnce(u16, &super::super::Shutdown) + Send + 'static) {
        serve_with(Limits::default(), handler, client);
    }

    /// [`serve`] with `limits`.
    fn serve_with(
        limits: Limits,
        handler: Handler,
        client: impl FnOnce(u16, &super::super::Shutdown) + Send + 'static,
    ) {
        // The servers' objects would show in other tests' counts.
        let _lock = crate::object::test_lock();
        let outcome = Arc::new(Mutex::new(None));
        let seen = outcome.clone();
        crate::sched::run(4, move || {
            let config = crate::tls::server_config(KEY, CERT, "").unwrap();
            let server = bind(0).unwrap().with_tls(&config);
            let port = server.port();
            let stop = server.shutdown_handle();
            crate::sched::spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(|| client(port, &stop)));
                stop.shutdown();
                *lock(&seen) = Some(result);
            })
            .unwrap();
            server.serve(limits, handler).unwrap();
        })
        .unwrap();
        let result = lock(&outcome).take();
        if let Some(Err(panic)) = result {
            resume_unwind(panic);
        }
    }

    /// How many `/slow` requests the handler has started.
    static SLOW: AtomicUsize = AtomicUsize::new(0);

    /// Answers `METHOD target`, the body's length and `x-test`, after
    /// `/slow` waits 300 ms; `/big` is 3 MB.
    fn echo() -> Handler {
        Arc::new(|request: Request| {
            if request.target == "/slow" {
                SLOW.fetch_add(1, Ordering::AcqRel);
                crate::reactor::sleep(Duration::from_millis(300));
            }
            if request.target == "/big" {
                return Response {
                    status: 200,
                    headers: Vec::new(),
                    body: vec![b'x'; 3 * 1024 * 1024],
                };
            }
            let header = |name: &str| {
                request
                    .headers
                    .iter()
                    .find(|(n, _)| n == name)
                    .map_or("-", |(_, v)| v.as_str())
                    .to_string()
            };
            Response {
                status: 200,
                headers: vec![("Content-Type".into(), "text/plain".into())],
                body: format!(
                    "{} {} {} host={} x-test={}",
                    request.method,
                    request.target,
                    request.body.len(),
                    header("host"),
                    header("x-test")
                )
                .into_bytes(),
            }
        })
    }

    #[test]
    fn streams_run_in_parallel_on_one_connection() {
        serve(echo(), |port, _| {
            let client = connect(port);
            let done = Arc::new(AtomicUsize::new(0));
            let started = Instant::now();
            for i in 0..20 {
                let (client, done) = (client.clone(), done.clone());
                crate::sched::spawn(move || {
                    let target = format!("/slow?n={i}");
                    let answer = client
                        .exchange(&ask(port, "GET", &target, b""))
                        .ok()
                        .unwrap();
                    assert_eq!(answer.status, 200);
                    assert_eq!(answer.reason, "");
                    let body = String::from_utf8(answer.body).unwrap();
                    assert_eq!(
                        body,
                        format!("GET {target} 0 host=localhost:{port} x-test=1")
                    );
                    assert!(answer
                        .headers
                        .iter()
                        .any(|(n, v)| n == "content-type" && v == "text/plain"));
                    assert!(answer.headers.iter().any(|(n, _)| n == "date"));
                    done.fetch_add(1, Ordering::AcqRel);
                })
                .unwrap();
            }
            while done.load(Ordering::Acquire) < 20 {
                assert!(started.elapsed() < Duration::from_secs(10), "stuck");
                crate::reactor::sleep(Duration::from_millis(5));
            }
            // Twenty requests of 300 ms each, at the same time.
            assert!(
                started.elapsed() < Duration::from_secs(3),
                "{:?}",
                started.elapsed()
            );
        });
    }

    #[cfg(unix)]
    #[test]
    fn a_look_at_an_idle_connection_ends() {
        // D498: it is the reactor's thread that looks, which every other task
        // waits for, and a server may send without an end. Here it has sent
        // more than one look of two reads takes, and no more than the system
        // keeps for a socket on Linux, 128 KB.
        use std::os::fd::AsFd;
        let mut config = crate::tls::server_config(KEY, CERT, "").unwrap();
        config.alpn_protocols = vec![b"h2".to_vec()];
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut tls = rustls::ServerConnection::new(Arc::new(config)).unwrap();
            while tls.is_handshaking() {
                tls.complete_io(&mut socket).unwrap();
            }
            // Empty settings, and then one `PING` after the other, answers to
            // one the client never sent: it says nothing to them.
            let ping = [&[0, 0, 8, 6, 1, 0, 0, 0, 0][..], &[1; 8]].concat();
            let sent = [&[0, 0, 0, 4, 0, 0, 0, 0, 0][..], &ping.repeat(4_000)].concat();
            for part in sent.chunks(16_000) {
                tls.writer().write_all(part).unwrap();
                while tls.wants_write() {
                    tls.write_tls(&mut socket).unwrap();
                }
            }
            // Until the client goes.
            while tls.read_tls(&mut socket).is_ok_and(|n| n > 0) {
                let _ = tls.process_new_packets();
            }
        });
        crate::sched::run(1, move || {
            let (stream, registration, tls) = tls_socket(port);
            let socket = std::net::TcpStream::from(stream.as_fd().try_clone_to_owned().unwrap());
            let waits = || {
                let mut room = vec![0; 1 << 20];
                socket.peek(&mut room).unwrap_or(0)
            };
            let client = Client::start(stream, registration, tls, None, "test").unwrap();
            let start = Instant::now();
            while waits() < 68_000 {
                assert!(start.elapsed() < Duration::from_secs(10), "{}", waits());
                std::thread::sleep(Duration::from_millis(5));
            }
            let before = waits();
            // On a thread that runs no task, as the reactor's.
            std::thread::scope(|s| _ = s.spawn(|| client.look_with(2)));
            let after = waits();
            assert!(after < before && after > 0, "{before} to {after}");
            assert!(!client.is_dead());
        })
        .unwrap();
        server.join().unwrap();
    }

    #[test]
    fn a_connection_left_idle_or_unanswered_is_not_used_again() {
        let handler: Handler = Arc::new(|_: Request| {
            crate::reactor::sleep(Duration::from_millis(400));
            Response {
                status: 200,
                headers: Vec::new(),
                body: Vec::new(),
            }
        });
        serve(handler, |port, _| {
            let idle = connect(port);
            assert!(!idle.is_dead());
            lock(&idle.driver).idle_since -= super::super::client::patience().idle;
            assert!(idle.is_dead());
            // One with a stream in flight is not idle.
            let flight = idle.begin();
            assert!(!idle.is_dead());
            drop(flight);
            assert!(!idle.is_dead());

            let unanswered = connect(port);
            let mut hurried = ask(port, "GET", "/", b"");
            hurried.deadline = Some(Instant::now() + Duration::from_millis(50));
            assert!(unanswered.exchange(&hurried).is_err());
            assert!(unanswered.is_dead());
        });
    }

    #[test]
    fn bodies_beyond_the_window_and_limits() {
        serve(echo(), |port, _| {
            let client = connect(port);
            let big = client
                .exchange(&ask(port, "GET", "/big", b""))
                .ok()
                .unwrap();
            assert_eq!(big.body.len(), 3 * 1024 * 1024);
            let posted = vec![b'y'; 900 * 1024];
            let echoed = client
                .exchange(&ask(port, "POST", "/echo", &posted))
                .ok()
                .unwrap();
            assert_eq!(
                String::from_utf8(echoed.body).unwrap(),
                format!("POST /echo {} host=localhost:{port} x-test=1", 900 * 1024)
            );
            let too_big = vec![b'z'; 2 * 1024 * 1024];
            let refused = client
                .exchange(&ask(port, "PUT", "/echo", &too_big))
                .ok()
                .unwrap();
            assert_eq!(refused.status, 413);
            let head = client
                .exchange(&ask(port, "HEAD", "/echo", b""))
                .ok()
                .unwrap();
            assert_eq!(head.status, 200);
            assert!(head.body.is_empty());
            assert!(head.headers.iter().any(|(n, _)| n == "content-length"));
            // The connection is still good after all of it.
            let again = client
                .exchange(&ask(port, "GET", "/again", b""))
                .ok()
                .unwrap();
            assert_eq!(again.status, 200);
        });
    }

    #[test]
    fn forms_are_read_as_the_handler_asks() {
        // T215 (D206): a multipart body is not read before the handler, so
        // it may be larger than the limit; the handler reads it through
        // the stream, and one it leaves unread does not hold the
        // connection up.
        let handler: Handler = Arc::new(|request: Request| {
            let mut read = 0;
            if request.target == "/read" {
                let slot = super::super::stream_slot().unwrap();
                while let Some(Ok(Some(piece))) = slot.with(|s| s.read_body()) {
                    read += piece.len();
                }
            }
            Response {
                status: 200,
                headers: Vec::new(),
                body: format!(
                    "streamed={} body={} read={read}",
                    request.streamed,
                    request.body.len()
                )
                .into_bytes(),
            }
        });
        serve(handler, |port, _| {
            let client = connect(port);
            let form = |target: &'static str, body: &'static [u8]| {
                let mut ask = ask(port, "POST", target, body);
                ask.headers.push((
                    "content-type".to_string(),
                    "multipart/form-data; boundary=b".to_string(),
                ));
                String::from_utf8(client.exchange(&ask).ok().unwrap().body).unwrap()
            };
            let big: &'static [u8] = Box::leak(vec![b'f'; 3 * 1024 * 1024].into_boxed_slice());
            assert_eq!(
                form("/read", big),
                format!("streamed=true body=0 read={}", 3 * 1024 * 1024)
            );
            assert_eq!(form("/skip", big), "streamed=true body=0 read=0");
            assert_eq!(form("/read", b""), "streamed=false body=0 read=0");
            // Another body over the limit is still refused before.
            let refused = client
                .exchange(&ask(port, "POST", "/read", big))
                .ok()
                .unwrap();
            assert_eq!(refused.status, 413);
            let again = client
                .exchange(&ask(port, "GET", "/again", b""))
                .ok()
                .unwrap();
            assert_eq!(again.status, 200);
        });
    }

    #[test]
    fn a_shutdown_lets_streams_finish() {
        serve(echo(), |port, stop| {
            let client = connect(port);
            let before = SLOW.load(Ordering::Acquire);
            let slow = {
                let client = client.clone();
                let done = Arc::new(Mutex::new(None));
                let out = done.clone();
                crate::sched::spawn(move || {
                    let answer = client.exchange(&ask(port, "GET", "/slow", b""));
                    *lock(&out) = Some(answer.map(|a| a.status).ok());
                })
                .unwrap();
                done
            };
            // Once the handler runs the stream, not before: a stream the
            // server has not taken yet is refused by GOAWAY.
            let started = Instant::now();
            while SLOW.load(Ordering::Acquire) == before {
                assert!(started.elapsed() < Duration::from_secs(5), "never started");
                crate::reactor::sleep(Duration::from_millis(5));
            }
            stop.shutdown();
            while lock(&slow).is_none() {
                assert!(started.elapsed() < Duration::from_secs(5), "stuck");
                crate::reactor::sleep(Duration::from_millis(5));
            }
            // GOAWAY let the stream in progress finish.
            assert_eq!(lock(&slow).take(), Some(Some(200)));
            // Then the connection ends.
            while !client.is_dead() {
                if client.exchange(&ask(port, "GET", "/late", b"")).is_err() {
                    break;
                }
                assert!(started.elapsed() < Duration::from_secs(5), "still open");
                crate::reactor::sleep(Duration::from_millis(10));
            }
        });
    }

    /// A bare `h2` client that asks for `path`: its connection, for the test
    /// to drive, how it sends more, and how much of the answer has come.
    #[allow(clippy::type_complexity)]
    fn driven_client(
        port: u16,
        path: &str,
    ) -> (
        h2::client::Connection<Io, Bytes>,
        h2::client::SendRequest<Bytes>,
        Arc<AtomicUsize>,
    ) {
        let (stream, registration, tls) = tls_socket(port);
        let io = Io::new(stream, Arc::new(registration), Some(tls), Vec::new());
        let mut builder = h2::client::Builder::new();
        builder.initial_window_size(16 << 20);
        builder.initial_connection_window_size(16 << 20);
        let Run::Done(Ok((mut send, connection))) =
            block_on(builder.handshake::<_, Bytes>(io), None)
        else {
            panic!("no h2 handshake");
        };
        let got = counted(&mut send, path);
        (connection, send, got)
    }

    /// Asks for `path`; gives how much of the answer has come.
    fn counted(send: &mut h2::client::SendRequest<Bytes>, path: &str) -> Arc<AtomicUsize> {
        let got = Arc::new(AtomicUsize::new(0));
        let count = got.clone();
        let (answer, _) = send.send_request(get(path), true).unwrap();
        let body = async move {
            let mut body = answer.await?.into_body();
            while let Some(part) = body.data().await {
                let part = part?;
                count.fetch_add(part.len(), Ordering::AcqRel);
                body.flow_control().release_capacity(part.len())?;
            }
            Ok::<_, h2::Error>(())
        };
        crate::sched::spawn(move || {
            let _ = block_on(body, Some(Instant::now() + Duration::from_secs(10)));
        })
        .unwrap();
        got
    }

    /// Drives `connection` for `time`; gives whether it has ended.
    fn drive(connection: &mut h2::client::Connection<Io, Bytes>, time: Duration) -> bool {
        !matches!(
            block_on(connection, Some(Instant::now() + time)),
            Run::TimedOut
        )
    }

    /// Limits of a server that says goodbye after a second.
    fn a_second_idle() -> Limits {
        Limits {
            idle_time: Duration::from_secs(1),
            grace_time: Duration::from_millis(300),
            ..Limits::default()
        }
    }

    #[test]
    fn a_connection_is_idle_from_its_last_answer() {
        // It was from its last request: one that took long was followed by
        // the goodbye at once.
        let handler: Handler = Arc::new(|_| {
            crate::reactor::sleep(Duration::from_millis(900));
            Response::text(200, "slow")
        });
        serve_with(a_second_idle(), handler, |port, _| {
            let (mut connection, _send, got) = driven_client(port, "/");
            let started = Instant::now();
            while got.load(Ordering::Acquire) < 4 {
                assert!(!drive(&mut connection, Duration::from_millis(10)));
                assert!(started.elapsed() < Duration::from_secs(5), "no answer");
            }
            let answered = Instant::now();
            assert!(drive(&mut connection, Duration::from_secs(5)), "it stays");
            let took = answered.elapsed();
            assert!(took > Duration::from_millis(900), "after {took:?}");
        });
    }

    #[test]
    fn a_request_that_crosses_the_goodbye_has_its_time() {
        // The connection ended when the grace time of a stop was over, though
        // no stop was on.
        let handler: Handler = Arc::new(|request: Request| {
            if request.target == "/slow" {
                crate::reactor::sleep(Duration::from_secs(1));
            }
            Response::text(200, "here")
        });
        serve_with(a_second_idle(), handler, |port, _| {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let (stream, registration, tls) = tls_socket(port);
            let mut io = Io::new(stream, Arc::new(registration), Some(tls), Vec::new());
            let frame = |kind: u8, flags: u8, id: u8, payload: &[u8]| {
                let head = [0, 0, payload.len() as u8, kind, flags, 0, 0, 0, id];
                [&head, payload].concat()
            };
            // `GET` over `https`, of `/` and of `/slow`.
            let first = frame(1, 5, 1, &[0x82, 0x87, 0x84]);
            let second = frame(1, 5, 3, b"\x82\x87\x04\x05/slow");
            let settings = frame(4, 0, 0, b"");
            // The answer to the ping of the goodbye, which has not been read.
            let pong = frame(6, 1, 0, &[0x0b, 0x7b, 0xa2, 0xf0, 0x8b, 0x9b, 0xfe, 0x54]);
            let begin = [b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n", &settings[..], &first].concat();
            let (sent, _) = (
                block_on(io.write_all(&begin), None),
                block_on(io.flush(), None),
            );
            assert!(matches!(sent, Run::Done(Ok(()))));
            crate::reactor::sleep(Duration::from_millis(1200));
            let rest = [second, pong].concat();
            let (sent, _) = (
                block_on(io.write_all(&rest), None),
                block_on(io.flush(), None),
            );
            assert!(matches!(sent, Run::Done(Ok(()))));
            let mut came = Vec::new();
            let until = Instant::now() + Duration::from_secs(5);
            let ended = block_on(io.read_to_end(&mut came), Some(until));
            assert!(!matches!(ended, Run::TimedOut), "it stays");
            for id in [1, 3] {
                let data = [&[0, 0, 4, 0, 1, 0, 0, 0, id], &b"here"[..]].concat();
                let has = came.windows(data.len()).any(|part| part == data);
                assert!(has, "no answer {id} in {came:?}");
            }
        });
    }

    #[test]
    fn a_slow_client_reads_all_after_the_goodbye() {
        // The goodbye came a while after the last request, and the end soon
        // after that, with much of the answer still on its way.
        const SIZE: usize = 12 << 20;
        let limits = Limits {
            idle_time: Duration::from_millis(300),
            ..a_second_idle()
        };
        let handler: Handler = Arc::new(|_| Response {
            status: 200,
            headers: Vec::new(),
            body: vec![b'x'; SIZE],
        });
        serve_with(limits, handler, |port, _| {
            let (mut connection, _send, got) = driven_client(port, "/");
            let started = Instant::now();
            while !drive(&mut connection, Duration::from_millis(1)) {
                crate::reactor::sleep(Duration::from_millis(50));
                assert!(started.elapsed() < Duration::from_secs(20), "it stays");
            }
            let took = started.elapsed();
            assert!(took > Duration::from_millis(700), "only {took:?}");
            within(Duration::from_secs(1), || {
                got.load(Ordering::Acquire) == SIZE
            });
            assert_eq!(got.load(Ordering::Acquire), SIZE);
        });
    }

    #[test]
    fn a_client_that_sends_nothing_is_not_waited_for() {
        // Neither one that never asks, nor one that does not take its answer.
        let limits = Limits {
            header_time: Duration::from_millis(200),
            idle_time: Duration::from_millis(300),
            ..Limits::default()
        };
        serve_with(limits, echo(), |port, _| {
            let (stream, registration, tls) = tls_socket(port);
            let silent = Io::new(stream, Arc::new(registration), Some(tls), Vec::new());
            let (connection, _send, _got) = driven_client(port, "/big");
            let free = || crate::conns::open_now() == 0;
            assert!(within(Duration::from_secs(5), free), "the places are taken");
            drop((silent, connection));
        });
    }

    #[test]
    fn a_stop_waits_until_the_answers_are_out() {
        // The server was done once its handlers were, and the program ended
        // with what was still on its way to a slow client.
        stopped_while_a_client_reads(12 << 20, Duration::ZERO, Duration::from_millis(500));
    }

    #[test]
    fn a_stop_waits_for_what_the_system_still_sends() {
        // Written more than five seconds ago, and taken to have come.
        let (before, after) = (Duration::from_millis(5300), Duration::from_millis(2500));
        stopped_while_a_client_reads(1200 << 10, before, after);
    }

    /// One of three clients reads all of it. A server that stops waits for half
    /// a second for one whose system has the whole answer; on a machine with
    /// much else to do, a thread that reads can stand still for longer.
    fn stopped_while_a_client_reads(size: usize, before: Duration, after: Duration) {
        let whole = (0..3).any(|_| stop_while_a_client_reads(size, before, after) == size);
        assert!(whole, "the end was cut off each time");
    }

    /// Stops a server `before` after its answer of `size` bytes was written, and
    /// lets the client read only `after` that. Gives how much it read.
    fn stop_while_a_client_reads(size: usize, before: Duration, after: Duration) -> usize {
        /// A client that fails stops the server too: the test then ends.
        struct Stop(crate::http::Shutdown);
        impl Drop for Stop {
            fn drop(&mut self) {
                self.0.shutdown();
            }
        }
        let _lock = crate::object::test_lock();
        let asked = Arc::new(AtomicBool::new(false));
        let read = Arc::new(AtomicUsize::new(0));
        let seen = (asked.clone(), read.clone());
        crate::sched::run(4, move || {
            let (asked, read) = seen;
            let config = crate::tls::server_config(KEY, CERT, "").unwrap();
            let server = bind(0).unwrap().with_tls(&config);
            let (port, stop) = (server.port(), Stop(server.shutdown_handle()));
            let (came, got) = (asked.clone(), read.clone());
            crate::sched::spawn(move || {
                let (stream, registration, tls) = tls_socket(port);
                let io = Io::new(stream, Arc::new(registration), Some(tls), Vec::new());
                let mut builder = h2::client::Builder::new();
                // It tells of half a window: that the socket is closed then
                // ends what is still on its way.
                let window = (size + size / 3) as u32;
                builder.initial_window_size(window);
                builder.initial_connection_window_size(window);
                let Run::Done(Ok((mut send, mut connection))) =
                    block_on(builder.handshake::<_, Bytes>(io), None)
                else {
                    panic!("no h2 handshake");
                };
                let (answer, _) = send.send_request(get("/"), true).unwrap();
                while !came.load(Ordering::Acquire) {
                    let soon = Instant::now() + Duration::from_millis(1);
                    let _ = block_on(&mut connection, Some(soon));
                }
                // The handler is done, and this client reads nothing.
                crate::reactor::sleep(before);
                stop.0.shutdown();
                crate::reactor::sleep(after);
                crate::sched::spawn(move || {
                    let _ = block_on(connection, None);
                })
                .unwrap();
                let body = async move {
                    let mut body = answer.await?.into_body();
                    while let Some(part) = body.data().await {
                        let part = part?;
                        got.fetch_add(part.len(), Ordering::AcqRel);
                        body.flow_control().release_capacity(part.len())?;
                    }
                    Ok::<_, h2::Error>(())
                };
                let _ = block_on(body, Some(Instant::now() + Duration::from_secs(10)));
            })
            .unwrap();
            let handler: Handler = Arc::new(move |_| {
                asked.store(true, Ordering::Release);
                Response {
                    status: 200,
                    headers: Vec::new(),
                    body: vec![b'x'; size],
                }
            });
            server.serve(Limits::default(), handler).unwrap();
            let whole = || read.load(Ordering::Acquire) == size;
            within(Duration::from_secs(5), whole);
        })
        .unwrap();
        read.load(Ordering::Acquire)
    }

    fn frame(kind: u8, flags: u8, stream: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = (payload.len() as u32).to_be_bytes()[1..].to_vec();
        out.extend([kind, flags]);
        out.extend(stream.to_be_bytes());
        out.extend(payload);
        out
    }

    /// Runs `client` with the port of a server, on a thread of its own, that
    /// takes one connection, and answers each frame that comes with what
    /// `answer` makes of its kind, flags, stream and length. So it can do
    /// what the server of `h2` does not.
    fn with_raw_server(
        mut answer: impl FnMut(u8, u8, u32, u32) -> Vec<u8> + Send + 'static,
        client: impl FnOnce(u16) + Send + 'static,
    ) {
        use std::io::{Read, Write};
        let _lock = crate::object::test_lock();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut config = crate::tls::server_config(KEY, CERT, "").unwrap();
        config.alpn_protocols = vec![b"h2".to_vec()];
        std::thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            let server = rustls::ServerConnection::new(Arc::new(config)).unwrap();
            let mut wire = rustls::StreamOwned::new(server, socket);
            let mut talk = || -> std::io::Result<()> {
                // The preface, "PRI * HTTP/2.0" and so on.
                wire.read_exact(&mut [0; 24])?;
                loop {
                    let mut head = [0; 9];
                    wire.read_exact(&mut head)?;
                    let length = u32::from_be_bytes([0, head[0], head[1], head[2]]);
                    wire.read_exact(&mut vec![0; length as usize])?;
                    let stream = u32::from_be_bytes([head[5], head[6], head[7], head[8]]);
                    wire.write_all(&answer(head[3], head[4], stream, length))?;
                    wire.flush()?;
                }
            };
            // Until the client goes.
            let _ = talk();
        });
        crate::sched::run(2, move || client(port)).unwrap();
    }

    #[test]
    #[cfg(target_vendor = "apple")]
    fn a_connection_without_network_memory_waits_for_some() {
        // Attack round 31 (D487): what TLS had to send was tried again for
        // good, and no time limit ended the request.
        use crate::system::no_memory;
        serve(echo(), |port, _| {
            let client = connect(port);
            let short = no_memory::to(port);
            crate::sched::spawn(move || {
                crate::reactor::sleep(Duration::from_millis(30));
                drop(short);
            })
            .unwrap();
            let posted = vec![b'y'; 300 * 1024];
            let answer = client.exchange(&ask(port, "POST", "/", &posted));
            let body = answer.ok().map(|a| String::from_utf8(a.body).unwrap());
            let expected = format!("POST / {} host=localhost:{port} x-test=1", 300 * 1024);
            assert_eq!(body, Some(expected));

            let _short = no_memory::to(port);
            let mut hurried = ask(port, "GET", "/", b"");
            hurried.deadline = Some(Instant::now() + Duration::from_millis(50));
            assert!(client.exchange(&hurried).is_err());
            assert_eq!(crate::net::last().0, super::super::client::TIMEOUT);
        });
    }

    #[test]
    fn a_connection_that_no_task_can_drive_fails_at_once() {
        // Attack round 31 (D487): the request waited for its answer as long
        // as it may, five minutes.
        serve(echo(), |port, _| {
            let client = connect(port);
            crate::sched::FAIL_SPAWN.set(true);
            let from = Instant::now();
            assert!(client.exchange(&ask(port, "POST", "/", b"some")).is_err());
            assert!(!crate::sched::FAIL_SPAWN.get(), "no task was refused");
            assert!(
                from.elapsed() < Duration::from_secs(5),
                "{:?}",
                from.elapsed()
            );
            assert!(client.is_dead());
            let again = connect(port).exchange(&ask(port, "GET", "/", b""));
            assert_eq!(again.ok().unwrap().status, 200);
        });
    }

    #[test]
    fn a_write_is_put_off_once_however_much_the_reads_cost() {
        // `h2` reads first at every poll. With a budget smaller than what a
        // read costs that finds nothing, a write was put off for good: seen
        // with the runtime that switches at every point (D482).
        with_raw_server(
            |_, _, _, _| Vec::new(),
            |port| {
                let (stream, registration, tls) = tls_socket(port);
                let mut io = Io::new(stream, Arc::new(registration), Some(tls), Vec::new());
                let mut cx = Context::from_waker(std::task::Waker::noop());
                let (mut polls, mut wrote) = (0, 0);
                while wrote < 3 {
                    crate::task::leave_budget(10);
                    let mut room = [0; 64];
                    let mut room = ReadBuf::new(&mut room);
                    assert!(Pin::new(&mut io).poll_read(&mut cx, &mut room).is_pending());
                    let write = Pin::new(&mut io).poll_write(&mut cx, b"some");
                    wrote += usize::from(matches!(write, Poll::Ready(Ok(4))));
                    polls += 1;
                    assert!(polls <= 6, "{wrote} written after {polls} polls");
                }
            },
        );
    }

    #[test]
    fn an_upload_that_loses_its_room_takes_no_place_of_others() {
        // Attack round 25 (D481): `h2` had all of the body, and its end, as
        // the server took back the room it had given (RFC 9113 §6.9.2) and
        // answered. The one stream this server takes at a time was in use for
        // good, and the next request waited for it until its time was up.
        let room = |bytes: u32| {
            let size = bytes.to_be_bytes();
            let window = [&[0, 3, 0, 0, 0, 1, 0, 4][..], &size[..]].concat();
            frame(4, 0, 0, &window)
        };
        let mut first = false;
        let answer = move |kind: u8, flags: u8, stream: u32, _: u32| match kind {
            // One stream at a time, and as much as it likes for all together.
            4 if flags & 1 == 0 => {
                let all = frame(8, 0, 0, &(1u32 << 30).to_be_bytes());
                [room(0), all, frame(4, 1, 0, &[])].concat()
            }
            1 if flags & 1 == 1 => frame(1, 5, stream, &[0x88]),
            1 => {
                first = true;
                room(2 << 20)
            }
            // As the first of the body comes: no room any more, and the whole
            // answer, once the client has written what the socket takes.
            0 if first => {
                first = false;
                std::thread::sleep(Duration::from_millis(20));
                [room(0), frame(1, 5, stream, b"\x08\x03413")].concat()
            }
            _ => Vec::new(),
        };
        with_raw_server(answer, |port| {
            let client = connect(port);
            for size in [2_000_000, 1000, 1_000_000, 400_000, 1_500_000, 100_000] {
                let large = vec![b'x'; size];
                let mut ask = ask(port, "POST", "/", &large);
                ask.deadline = Some(Instant::now() + Duration::from_secs(10));
                let answer = client.exchange(&ask);
                let status = answer.ok().map(|answer| answer.status);
                assert_eq!(status, Some(413), "{size}: {:?}", crate::net::last());
            }
            let answer = client.exchange(&ask(port, "GET", "/", b""));
            assert_eq!(answer.ok().unwrap().status, 200);
        });
    }

    #[test]
    fn uploads_answered_early_take_no_place_of_others() {
        // Attack round 24: a server may answer an upload before it has read
        // it, and neither reset the stream nor take more of it. Each such
        // stream stayed open, and once as many were as the server takes at a
        // time, no request to it went out any more.
        let answer = |kind: u8, flags: u8, stream: u32, length: u32| match kind {
            // Settings: ten streams at a time.
            4 if flags & 1 == 0 => {
                let ours = frame(4, 0, 0, &[0, 3, 0, 0, 0, 10]);
                [ours, frame(4, 1, 0, &[])].concat()
            }
            // The head of a request without a body, and of an upload:
            // `:status 200` and `:status 413`.
            1 if flags & 1 == 1 => frame(1, 5, stream, &[0x88]),
            1 => frame(1, 5, stream, b"\x08\x03413"),
            // Data: the window of the connection, not that of the stream.
            0 if length > 0 => frame(8, 0, 0, &length.to_be_bytes()),
            _ => Vec::new(),
        };
        with_raw_server(answer, |port| {
            let client = connect(port);
            let large = vec![b'x'; 100_000];
            for upload in 0..200 {
                let answer = client.exchange(&ask(port, "POST", "/", &large));
                let status = answer.ok().map(|answer| answer.status);
                assert_eq!(status, Some(413), "{upload}: {:?}", crate::net::last());
            }
            let answer = client.exchange(&ask(port, "GET", "/", b""));
            assert_eq!(answer.ok().unwrap().status, 200);
        });
    }

    #[test]
    fn a_refused_first_stream_is_sent_again() {
        // Attack round 24: the server takes fewer streams at once than came
        // before it had said so.
        let answer = |kind: u8, _: u8, stream: u32, _: u32| match (kind, stream) {
            (1, 1) => {
                let one = frame(4, 0, 0, &[0, 3, 0, 0, 0, 1]);
                [one, frame(3, 0, 1, &7u32.to_be_bytes())].concat()
            }
            (1, _) => frame(1, 5, stream, &[0x88]),
            _ => Vec::new(),
        };
        with_raw_server(answer, |port| {
            let answer = connect(port).first_exchange(&ask(port, "POST", "/", b"once"));
            assert_eq!(answer.ok().unwrap().status, 200);
        });
    }

    #[test]
    fn what_a_goodbye_leaves_out_may_be_sent_again() {
        // Attack round 44 (D503): a server that says goodbye names the last
        // stream that it takes. A `POST` above it was given back as failed.
        let goodbye = |last: u32| frame(7, 0, 0, &[last.to_be_bytes(), [0; 4]].concat());
        let answer = move |kind: u8, _: u8, stream: u32, _: u32| match (kind, stream) {
            (1, 1) => [goodbye(1), frame(1, 5, 1, &[0x88])].concat(),
            _ => Vec::new(),
        };
        with_raw_server(answer, |port| {
            let answer = connect(port).exchange(&ask(port, "POST", "/", b"once"));
            assert_eq!(answer.ok().unwrap().status, 200);
        });
        let answer = move |kind: u8, _: u8, _: u32, _: u32| match kind {
            1 => goodbye(0),
            _ => Vec::new(),
        };
        with_raw_server(answer, |port| {
            let client = connect(port);
            let answer = client.exchange(&ask(port, "POST", "/", b"once"));
            assert!(matches!(answer, Err(Failed::Refused)));
            assert!(client.is_dead());
        });
    }

    #[test]
    fn informational_answers_are_counted() {
        // Over HTTP/1.1 only: here a server could send them without end.
        let _lock = crate::object::test_lock();
        crate::sched::run(4, || {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let mut config = crate::tls::server_config(KEY, CERT, "").unwrap();
            config.alpn_protocols = vec![b"h2".to_vec()];
            let config = Arc::new(config);
            crate::sched::spawn(move || {
                for count in [32, 33] {
                    // The client is on another worker.
                    let (stream, _) = listener.accept().unwrap();
                    stream.set_nonblocking(true).unwrap();
                    let mut stream = TcpStream::from_std(stream);
                    let both = mio::Interest::READABLE | mio::Interest::WRITABLE;
                    let registration = crate::reactor::register(&mut stream, both).unwrap();
                    let server = rustls::ServerConnection::new(config.clone()).unwrap();
                    let mut tls = rustls::Connection::Server(server);
                    shake(&mut tls, &stream, &registration);
                    let io = Io::new(stream, Arc::new(registration), Some(tls), Vec::new());
                    let answers = async move {
                        let status = |status: u16| {
                            let answer = http::Response::builder().status(status);
                            answer.body(()).unwrap()
                        };
                        let mut connection = h2::server::handshake(io).await.unwrap();
                        let (_, mut respond) = connection.accept().await.unwrap().unwrap();
                        for _ in 0..count {
                            respond.send_informational(status(103)).unwrap();
                        }
                        respond.send_response(status(200), true).unwrap();
                        while connection.accept().await.is_some() {}
                    };
                    let _ = block_on(answers, Some(Instant::now() + Duration::from_secs(10)));
                }
            })
            .unwrap();
            let fine = connect(port).exchange(&ask(port, "GET", "/", b""));
            assert_eq!(fine.ok().unwrap().status, 200);
            assert!(connect(port).exchange(&ask(port, "GET", "/", b"")).is_err());
            assert_eq!(
                crate::net::last().1,
                "the server sent more than 32 informational answers"
            );
        })
        .unwrap();
    }

    #[test]
    fn answers_stream_in_data_frames() {
        // T129: a handler that writes as it goes sends the head, then each
        // part as data; one that stops in the middle resets the stream.
        let handler: Handler = Arc::new(|request: Request| {
            let slot = crate::http::stream_slot().expect("a stream");
            let headers = vec![("content-type".to_string(), "text/html".to_string())];
            slot.with(|stream| {
                for part in ["<p>one</p>", "<p>two</p>", "<p>three</p>"] {
                    assert!(stream.write(201, &headers, part.as_bytes()));
                }
                if request.target == "/whole" {
                    assert!(stream.finish());
                }
            });
            Response::text(500, "not sent")
        });
        serve(handler, |port, _| {
            let client = connect(port);
            let whole = client
                .exchange(&ask(port, "GET", "/whole", b""))
                .ok()
                .unwrap();
            assert_eq!(whole.status, 201);
            assert_eq!(whole.body, b"<p>one</p><p>two</p><p>three</p>");
            assert!(whole
                .headers
                .iter()
                .any(|(n, v)| n == "content-type" && v == "text/html"));
            assert!(!whole.headers.iter().any(|(n, _)| n == "content-length"));
            assert!(client.exchange(&ask(port, "GET", "/cut", b"")).is_err());
        });
    }

    /// Requests per second of `GET /` with a short answer over HTTPS with
    /// HTTP/2: 4 connections with 64 streams in flight on each. Run with
    /// `cargo test --release -p hex-runtime-core -- --ignored --nocapture
    /// throughput`.
    #[test]
    #[ignore]
    fn throughput_over_tls() {
        let handler: Handler = Arc::new(|_: Request| Response {
            status: 200,
            headers: vec![("content-type".into(), "text/plain".into())],
            body: b"Hello, World!".to_vec(),
        });
        serve(handler, |port, _| {
            let count = Arc::new(AtomicUsize::new(0));
            let running = Arc::new(AtomicUsize::new(0));
            let until = Instant::now() + Duration::from_secs(5);
            for _ in 0..4 {
                let client = connect(port);
                for _ in 0..64 {
                    let (client, count, running) = (client.clone(), count.clone(), running.clone());
                    running.fetch_add(1, Ordering::AcqRel);
                    crate::sched::spawn(move || {
                        while Instant::now() < until {
                            if client.exchange(&ask(port, "GET", "/", b"")).is_ok() {
                                count.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        running.fetch_sub(1, Ordering::AcqRel);
                    })
                    .unwrap();
                }
            }
            while running.load(Ordering::Acquire) > 0 {
                crate::reactor::sleep(Duration::from_millis(20));
            }
            let total = count.load(Ordering::Acquire);
            println!("h2 over TLS: {} requests/s", total / 5);
        });
    }

    /// `h2` reads for as long as there is something: with a client that sends
    /// without a pause no other task ran on the worker, and neither the
    /// deadline nor a cancellation was seen.
    #[test]
    fn a_peer_that_sends_without_a_pause_does_not_hold_the_reader() {
        let _lock = crate::object::test_lock();
        /// A socket whose other side sends for 3 s without a pause.
        fn flooded() -> Io {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let mut peer = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (stream, _) = listener.accept().unwrap();
            stream.set_nonblocking(true).unwrap();
            std::thread::spawn(move || {
                let until = Instant::now() + Duration::from_secs(3);
                while Instant::now() < until && peer.write_all(&[0; 64 * 1024]).is_ok() {}
            });
            let mut stream = TcpStream::from_std(stream);
            let interest = mio::Interest::READABLE | mio::Interest::WRITABLE;
            let registration = crate::reactor::register(&mut stream, interest).unwrap();
            Io::new(stream, Arc::new(registration), None, Vec::new())
        }
        /// Reads all of it in small pieces, so that there is always more.
        async fn drained(mut io: Io) -> io::Result<()> {
            use tokio::io::AsyncReadExt;
            let mut out = [0; 16];
            while io.read(&mut out).await? > 0 {}
            Ok(())
        }
        crate::sched::run(1, || {
            let started = Instant::now();
            let deadline = started + Duration::from_millis(100);
            assert!(matches!(
                block_on(drained(flooded()), Some(deadline)),
                Run::TimedOut
            ));
            let cancel = crate::scope::Cancel::inside();
            let beside = cancel.clone();
            crate::sched::spawn(move || {
                crate::reactor::sleep(Duration::from_millis(100));
                beside.cancel();
            })
            .unwrap();
            let read = cancel.run(|| block_on(drained(flooded()), None));
            assert!(matches!(read, Run::Cancelled));
            assert!(started.elapsed() < Duration::from_secs(2));
        })
        .unwrap();
    }

    /// Handlers of `/stay` started, and whether they may end.
    static STAYED: AtomicUsize = AtomicUsize::new(0);
    static LEAVE: AtomicBool = AtomicBool::new(false);

    /// A handler that does not see that it is cancelled, as in a system call,
    /// until [`LEAVE`] is set.
    fn stays() -> Handler {
        Arc::new(|request: Request| {
            if request.target == "/stay" {
                STAYED.fetch_add(1, Ordering::AcqRel);
                while !LEAVE.load(Ordering::Acquire) {
                    crate::reactor::sleep(Duration::from_millis(5));
                }
            }
            Response::text(200, "ok")
        })
    }

    /// Waits until `done`; gives whether it was within `time`.
    fn within(time: Duration, done: impl Fn() -> bool) -> bool {
        let started = Instant::now();
        while !done() {
            if started.elapsed() > time {
                return false;
            }
            crate::reactor::sleep(Duration::from_millis(2));
        }
        true
    }

    #[test]
    fn handlers_count_until_they_have_ended() {
        /// Lets the handlers end, also when the test fails.
        struct Leave;
        impl Drop for Leave {
            fn drop(&mut self) {
                LEAVE.store(true, Ordering::Release);
            }
        }
        serve(stays(), |port, _| {
            let leave = Leave;
            // Streams reset at once count until their handlers have ended: no
            // more than the limit run, however many the client opens.
            let mut send = raw_client(port, 65535);
            let most = MAX_STREAMS as usize;
            for round in 1..=most + 1 {
                let ready = block_on(std::future::poll_fn(|cx| send.poll_ready(cx)), None);
                assert!(matches!(ready, Run::Done(Ok(()))), "round {round}");
                let (_answer, mut stream) = send.send_request(get("/stay"), true).unwrap();
                if round <= most {
                    let started = || STAYED.load(Ordering::Acquire) >= round;
                    assert!(within(Duration::from_secs(5), started), "round {round}");
                    stream.send_reset(h2::Reason::CANCEL);
                } else {
                    let started = || STAYED.load(Ordering::Acquire) > most;
                    assert!(!within(Duration::from_millis(200), started));
                }
            }
            // The client goes, and its connection counts until its handlers
            // have ended: it took a place no longer, and a client that comes
            // and goes started handlers without end.
            drop(send);
            crate::reactor::sleep(Duration::from_millis(300));
            assert!(crate::conns::open_now() > 0, "the place is free again");
            drop(leave);
            let free = || crate::conns::open_now() == 0;
            assert!(within(Duration::from_secs(5), free), "the place is taken");
        });
    }

    #[test]
    fn a_connection_outlives_many_uploads_answered_early() {
        // The rest of an upload whose answer came first is for a stream that
        // has ended. `h2` allowed 1,024 frames of the kind in the life of a
        // connection, which a proxy keeps for days (D477).
        use std::io::{Read, Write};
        // `:method`, `:scheme https`, `:path /`, `:authority x`.
        let head = |method: u8| vec![method, 0x87, 0x84, 0x41, 1, b'x'];
        let mut upload = head(0x83);
        upload.extend(b"\x00\x0ccontent-type\x1fmultipart/form-data; boundary=x");
        let handler: Handler = Arc::new(|_| Response::text(200, "ok"));
        serve(handler, move |port, _| {
            let config = crate::tls::client_config(CA, vec![b"h2".to_vec()], true).unwrap();
            let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
            let conn = rustls::ClientConnection::new(Arc::new(config), name).unwrap();
            let socket = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            (socket.set_read_timeout(Some(Duration::from_secs(20)))).unwrap();
            let mut wire = rustls::StreamOwned::new(conn, socket);
            wire.write_all(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n").unwrap();
            wire.write_all(&frame(4, 0, 0, &[])).unwrap();
            // Reads until `stream` has ended, and gives its body.
            let ended =
                |wire: &mut rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>,
                 stream: u32| {
                    let mut body: Vec<u8> = Vec::new();
                    loop {
                        let mut head = [0; 9];
                        wire.read_exact(&mut head).unwrap();
                        let length = u32::from_be_bytes([0, head[0], head[1], head[2]]);
                        let mut payload = vec![0; length as usize];
                        wire.read_exact(&mut payload).unwrap();
                        let of = u32::from_be_bytes([head[5], head[6], head[7], head[8]]);
                        let text = String::from_utf8_lossy(&payload);
                        assert_ne!(head[3], 7, "goodbye at stream {stream}: {text}");
                        if of != stream {
                            continue;
                        }
                        if head[3] == 0 {
                            body.extend(&payload);
                        }
                        if head[3] == 3 || head[4] & 1 == 1 {
                            return body;
                        }
                    }
                };
            for upload_nr in 0..2500 {
                let stream = 2 * upload_nr + 1;
                wire.write_all(&frame(1, 4, stream, &upload)).unwrap();
                assert!(wire.flush().is_ok());
                ended(&mut wire, stream);
                wire.write_all(&frame(0, 0, stream, &[b'a'; 100])).unwrap();
                wire.write_all(&frame(0, 1, stream, &[b'b'; 100])).unwrap();
            }
            wire.write_all(&frame(1, 5, 5001, &head(0x82))).unwrap();
            assert_eq!(ended(&mut wire, 5001), b"ok");
        });
    }

    /// Handlers of `/hold` started, running now, the most at once, and
    /// those that ran their whole second.
    static STARTED: AtomicUsize = AtomicUsize::new(0);
    static HOLDING: AtomicUsize = AtomicUsize::new(0);
    static MOST: AtomicUsize = AtomicUsize::new(0);
    static HELD: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn reset_streams_cancel_their_handlers_and_stay_bounded() {
        // R9: a client that opens a stream, waits until its handler runs,
        // resets it, and does it again (CVE-2023-44487): `h2` frees the
        // stream's slot at once, so without more the handlers would pile
        // up past `MAX_STREAMS`. Each handler of a reset stream is
        // cancelled instead, and no more than `MAX_STREAMS` run at once.
        let handler: Handler = Arc::new(|request: Request| {
            if request.target == "/hold" {
                let now = HOLDING.fetch_add(1, Ordering::AcqRel) + 1;
                MOST.fetch_max(now, Ordering::AcqRel);
                STARTED.fetch_add(1, Ordering::AcqRel);
                let cancelled =
                    crate::reactor::sleep_unless_cancelled(Duration::from_secs(5), true);
                if !cancelled {
                    HELD.fetch_add(1, Ordering::AcqRel);
                }
                HOLDING.fetch_sub(1, Ordering::AcqRel);
            }
            Response::text(200, "ok")
        });
        serve(handler, |port, _| {
            let mut send = raw_client(port, 65535);
            let rounds = 400;
            for round in 0..rounds {
                let ready = block_on(std::future::poll_fn(|cx| send.poll_ready(cx)), None);
                assert!(matches!(ready, Run::Done(Ok(()))), "round {round}");
                let (_answer, mut stream) = send.send_request(get("/hold"), true).unwrap();
                let waited = Instant::now();
                while STARTED.load(Ordering::Acquire) <= round {
                    assert!(waited.elapsed() < Duration::from_secs(5), "round {round}");
                    crate::reactor::sleep(Duration::from_millis(1));
                }
                stream.send_reset(h2::Reason::CANCEL);
            }
            let waited = Instant::now();
            while HOLDING.load(Ordering::Acquire) > 0 && waited.elapsed() < Duration::from_secs(3) {
                crate::reactor::sleep(Duration::from_millis(5));
            }
            assert_eq!(HOLDING.load(Ordering::Acquire), 0, "handlers still running");
            assert_eq!(
                HELD.load(Ordering::Acquire),
                0,
                "a reset handler ran to its end"
            );
            assert!(
                MOST.load(Ordering::Acquire) < MAX_STREAMS as usize,
                "{} handlers at once",
                MOST.load(Ordering::Acquire)
            );
            assert_eq!(STARTED.load(Ordering::Acquire), rounds);
            // The server still answers.
            let client = connect(port);
            let answer = client.exchange(&ask(port, "GET", "/", b"")).ok().unwrap();
            assert_eq!(answer.status, 200);
        });
    }

    #[test]
    fn a_client_that_reads_nothing_times_out_the_write() {
        // R9: a client whose window stays 0 gets no data; the server waits
        // for window no longer than `write_time`, then resets the stream,
        // rather than keeping the whole body for it.
        let limits = Limits {
            write_time: Duration::from_millis(300),
            ..Limits::default()
        };
        serve_with(limits, echo(), |port, _| {
            let mut send = raw_client(port, 0);
            let started = Instant::now();
            let (answer, _) = send.send_request(get("/big"), true).unwrap();
            let Run::Done(Ok(response)) = block_on(answer, None) else {
                panic!("no answer head");
            };
            assert_eq!(response.status(), 200);
            let mut body = response.into_body();
            let ended = block_on(
                async move { body.data().await },
                Some(Instant::now() + Duration::from_secs(5)),
            );
            match ended {
                Run::Done(Some(Err(e))) => assert_eq!(e.reason(), Some(h2::Reason::CANCEL), "{e}"),
                Run::Done(other) => panic!("not reset: {:?}", other.map(|r| r.map(|b| b.len()))),
                _ => panic!("no reset within 5 s"),
            }
            assert!(
                started.elapsed() < Duration::from_secs(3),
                "{:?}",
                started.elapsed()
            );
        });
    }
}
