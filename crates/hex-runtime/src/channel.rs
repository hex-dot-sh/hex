//! `Channel` (reference §12, D31, D49, T71): a bounded queue between tasks.
//!
//! `Channel.bounded(n)` makes a channel and its two ends, a sender and a
//! receiver: objects made here, which the stdlib (`lib/core/Channel.hex`)
//! only passes around, each holding the channel. Copies of an end are
//! references to the same object, so when the last reference to the
//! sender is released (D31) the channel is closed, and the receivers get
//! what is left, then the end. When the receiver is released, sending
//! drops the value (D49); a cancelled task that sends there stops, as it
//! would at a wait, so a loop that sends to a client gone away cannot run
//! on until its budget is spent (`Http.stream`'s `~feed`, D199).
//!
//! The queue holds words, as a `Shared` cell does: the bits of a number,
//! a `bool` or a `char`, or an object, which is shared (D41) as it is sent,
//! never copied. A full channel parks its senders and an empty one its
//! receivers, in queues that a cancellation wakes (T69); each value goes
//! to one receiver. `Channel.trySend` (T193, D99) never parks: it tells
//! whether the value went in, found no room, or found no receiver. What
//! is left when both ends are gone is released.

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::Arc;

use crate::object::{alloc_heap, hex_dec, hex_share, Header, HEADER_SIZE, RELEASE, STATIC_RC};
use crate::sync::atomic::{AtomicBool, Ordering};
use crate::sync::{locals, Mutex, MutexGuard};
use crate::task::Waker;

struct Channel {
    state: Mutex<State>,
    /// Whether the words are objects.
    objects: bool,
}

struct State {
    items: VecDeque<u64>,
    room: usize,
    senders: usize,
    receivers: usize,
    /// Receivers waiting for a value, and senders waiting for room.
    takers: VecDeque<Arc<Waiting>>,
    givers: VecDeque<Arc<Waiting>>,
}

struct Waiting {
    /// Set, with the state locked, when the task is woken.
    woken: AtomicBool,
    waker: Option<Waker>,
}

/// An end of a channel.
#[repr(C)]
struct End {
    header: Header,
    channel: *const Channel,
    sender: bool,
}

impl Channel {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        if !self.objects {
            return;
        }
        let state = self.state.get_mut().unwrap_or_else(|e| e.into_inner());
        for word in state.items.drain(..) {
            // SAFETY: the channel held a reference to each object.
            unsafe { hex_dec(word as *mut Header) };
        }
    }
}

/// What `receive` gave back on a closed channel, or a cancelled task: an
/// object that is never counted or freed, which the stdlib never reads.
static NOTHING: Header = Header {
    rc: STATIC_RC,
    size: HEADER_SIZE as u64,
    drop: None,
};

/// How the last `take` on this thread went, read by the stdlib right after
/// it: [`GOT`], [`CLOSED`] or [`CANCELLED`].
const GOT: i64 = 0;
const CLOSED: i64 = 1;
const CANCELLED: i64 = 2;

locals! {
    static STATUS: Cell<i64> = const { Cell::new(GOT) };
}

/// # Safety
///
/// `end` must be a live end of a channel.
unsafe fn channel<'a>(end: *mut Header) -> &'a Channel {
    // SAFETY: a live end, which keeps its channel.
    unsafe { &*(*end.cast::<End>()).channel }
}

unsafe extern "C" fn drop_end(object: *mut Header, mode: u64) {
    // What the channel holds is shared as it is sent.
    if mode != RELEASE {
        return;
    }
    let end = object.cast::<End>();
    // SAFETY: the end holds a reference to its channel, given back here.
    unsafe {
        let channel = Arc::from_raw((*end).channel);
        {
            let mut state = channel.lock();
            if (*end).sender {
                state.senders -= 1;
                if state.senders == 0 {
                    wake_all(&mut state.takers);
                }
            } else {
                state.receivers -= 1;
                if state.receivers == 0 {
                    wake_all(&mut state.givers);
                }
            }
        }
        drop(channel);
    }
}

fn new_end(channel: Arc<Channel>, sender: bool) -> *mut Header {
    // SAFETY: the size of an `End`, whose drop function is `drop_end`.
    unsafe {
        let object = alloc_heap(std::mem::size_of::<End>() as u64, Some(drop_end));
        let end = object.cast::<End>();
        (&raw mut (*end).channel).write(Arc::into_raw(channel));
        (&raw mut (*end).sender).write(sender);
        // An end is made to be shared between tasks (D41).
        hex_share(object);
        object
    }
}

/// A new channel with room for `room` values, at least 1, holding objects
/// when `objects` is set: its sender. [`hex_channel_receiver`] gives its
/// receiver.
#[no_mangle]
pub extern "C" fn hex_channel_open(room: i64, objects: bool) -> *mut Header {
    let channel = Arc::new(Channel {
        state: Mutex::new(State {
            items: VecDeque::new(),
            room: room.max(1) as usize,
            senders: 1,
            receivers: 0,
            takers: VecDeque::new(),
            givers: VecDeque::new(),
        }),
        objects,
    });
    new_end(channel, true)
}

/// A receiver for the channel of `sender`.
///
/// # Safety
///
/// `sender` must be a live end of a channel.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_receiver(sender: *mut Header) -> *mut Header {
    // SAFETY: the end holds a reference to its channel.
    let channel = unsafe {
        let raw = (*sender.cast::<End>()).channel;
        Arc::increment_strong_count(raw);
        Arc::from_raw(raw)
    };
    channel.lock().receivers += 1;
    new_end(channel, false)
}

/// Sends an object, which is shared, never copied; gives whether the task
/// was cancelled while it waited for room.
///
/// Takes over the caller's reference to `value` (T96): once a receiver may
/// have it, the sender holds none, so a receiver that nothing else holds
/// changes it in place (T85).
///
/// # Safety
///
/// `sender` must be a live sender of a channel of objects, and `value` a
/// live object whose reference the caller hands over.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_send_object(sender: *mut Header, value: *mut Header) -> bool {
    // SAFETY: a live sender, and a reference that the caller hands over.
    unsafe {
        // It may outlive this task's arenas (T87): a new reference, out of
        // them, for the channel. Not yet shared, so this is a plain `dec`.
        let kept = crate::arena::out_of_arenas(value);
        hex_dec(value);
        hex_share(kept);
        send(channel(sender), kept as u64)
    }
}

/// # Safety
///
/// `sender` must be a live sender of a channel of words.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_send_word(sender: *mut Header, value: i64) -> bool {
    // SAFETY: a live sender.
    unsafe { send(channel(sender), value as u64) }
}

/// # Safety
///
/// `sender` must be a live sender of a channel of `float`s.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_send_float(sender: *mut Header, value: f64) -> bool {
    // SAFETY: a live sender.
    unsafe { send(channel(sender), value.to_bits()) }
}

/// What [`hex_channel_try_send_object`] and the others give: the value
/// went in, there was no room, or no receiver is left. With no receiver
/// left the answer is [`TRY_CLOSED`] even when the channel is also full,
/// in the order `send` checks (D99).
const TRY_SENT: i64 = 0;
const TRY_FULL: i64 = 1;
const TRY_CLOSED: i64 = 2;

/// Sends an object if there is room, never waiting (T193, D99): 0 when
/// it went in, 1 when the channel was full, 2 when no receiver is left.
///
/// Takes over the caller's reference to `value`, as
/// [`hex_channel_send_object`] does, and releases it when it does not go
/// in.
///
/// # Safety
///
/// `sender` must be a live sender of a channel of objects, and `value` a
/// live object whose reference the caller hands over.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_try_send_object(
    sender: *mut Header,
    value: *mut Header,
) -> i64 {
    // SAFETY: a live sender, and a reference that the caller hands over.
    unsafe {
        let channel = channel(sender);
        // A look first, so that a value that cannot go in is neither
        // moved out of the arenas nor shared. It is released with the
        // state unlocked: its drop may release an end of this channel.
        let refused = refusal(&channel.lock());
        if let Some(outcome) = refused {
            hex_dec(value);
            return outcome;
        }
        let kept = crate::arena::out_of_arenas(value);
        hex_dec(value);
        hex_share(kept);
        try_send(channel, kept as u64)
    }
}

/// # Safety
///
/// `sender` must be a live sender of a channel of words.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_try_send_word(sender: *mut Header, value: i64) -> i64 {
    // SAFETY: a live sender.
    unsafe { try_send(channel(sender), value as u64) }
}

/// # Safety
///
/// `sender` must be a live sender of a channel of `float`s.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_try_send_float(sender: *mut Header, value: f64) -> i64 {
    // SAFETY: a live sender.
    unsafe { try_send(channel(sender), value.to_bits()) }
}

/// The next value of the channel of `receiver`, waiting while it is empty
/// and a sender is left. [`hex_channel_status`] then tells whether it got
/// one; otherwise it gives nothing to read.
///
/// # Safety
///
/// `receiver` must be a live receiver of a channel of objects.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_take_object(receiver: *mut Header) -> *mut Header {
    // SAFETY: a live receiver.
    match take(unsafe { channel(receiver) }) {
        Some(word) => word as *mut Header,
        None => (&raw const NOTHING).cast_mut(),
    }
}

/// # Safety
///
/// `receiver` must be a live receiver of a channel of words.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_take_word(receiver: *mut Header) -> i64 {
    // SAFETY: a live receiver.
    take(unsafe { channel(receiver) }).unwrap_or(0) as i64
}

/// # Safety
///
/// `receiver` must be a live receiver of a channel of `float`s.
#[no_mangle]
pub unsafe extern "C" fn hex_channel_take_float(receiver: *mut Header) -> f64 {
    // SAFETY: a live receiver.
    f64::from_bits(take(unsafe { channel(receiver) }).unwrap_or(0))
}

/// How the last take on this thread went: 0 for a value, 1 when the
/// channel was closed and empty, 2 when the task was cancelled.
#[no_mangle]
pub extern "C" fn hex_channel_status() -> i64 {
    STATUS.with(Cell::get)
}

/// Puts `word`, which the caller hands over, in the channel; gives whether
/// the task was cancelled. A value no receiver can take is released, and
/// the task stops there if it was cancelled: such a send never waits, so
/// without the check a loop of sends would only notice at its next
/// preemption point.
fn send(channel: &Channel, word: u64) -> bool {
    let release = |word: u64| {
        if channel.objects {
            // SAFETY: the reference the caller handed over.
            unsafe { hex_dec(word as *mut Header) };
        }
    };
    loop {
        let waiting = {
            let mut state = channel.lock();
            if state.receivers == 0 {
                drop(state);
                release(word);
                return crate::scope::cancelled();
            }
            if state.items.len() < state.room {
                state.items.push_back(word);
                wake_one(&mut state.takers);
                return false;
            }
            let waiting = Waiting::new();
            state.givers.push_back(waiting.clone());
            waiting
        };
        if !wait(channel, &waiting, |state| &mut state.givers) {
            release(word);
            return true;
        }
    }
}

/// Why a value cannot go in now: no receiver is left, checked first as
/// `send` does, or there is no room.
fn refusal(state: &State) -> Option<i64> {
    if state.receivers == 0 {
        Some(TRY_CLOSED)
    } else if state.items.len() >= state.room {
        Some(TRY_FULL)
    } else {
        None
    }
}

/// Puts `word`, which the caller hands over, in the channel if there is
/// room, never waiting: [`TRY_SENT`], [`TRY_FULL`] or [`TRY_CLOSED`]. A
/// value that does not go in is released. A sender parked for room is not
/// ahead of it, as a `send` that finds room is not (Rust's `try_send`).
fn try_send(channel: &Channel, word: u64) -> i64 {
    let outcome = {
        let mut state = channel.lock();
        match refusal(&state) {
            Some(outcome) => outcome,
            None => {
                state.items.push_back(word);
                wake_one(&mut state.takers);
                return TRY_SENT;
            }
        }
    };
    if channel.objects {
        // SAFETY: the reference the caller handed over, released with the
        // state unlocked.
        unsafe { hex_dec(word as *mut Header) };
    }
    outcome
}

/// Sets the status for this thread. Not inlined: a caller that waited may
/// be on another thread than before the wait (R27).
#[inline(never)]
fn set_status(status: i64) {
    STATUS.with(|s| s.set(status));
}

/// The next value, or `None` when the channel is closed and empty or the
/// task was cancelled, which [`STATUS`] tells.
fn take(channel: &Channel) -> Option<u64> {
    loop {
        let waiting = {
            let mut state = channel.lock();
            if let Some(word) = state.items.pop_front() {
                wake_one(&mut state.givers);
                set_status(GOT);
                return Some(word);
            }
            if state.senders == 0 {
                set_status(CLOSED);
                return None;
            }
            let waiting = Waiting::new();
            state.takers.push_back(waiting.clone());
            waiting
        };
        if !wait(channel, &waiting, |state| &mut state.takers) {
            set_status(CANCELLED);
            return None;
        }
    }
}

impl Waiting {
    fn new() -> Arc<Waiting> {
        Arc::new(Waiting {
            woken: AtomicBool::new(false),
            waker: Waker::current(),
        })
    }
}

/// Parks until `waiting` is woken, then gives `true`; or until the task is
/// cancelled, then leaves the queue `queue` picks and gives `false`.
fn wait(
    channel: &Channel,
    waiting: &Arc<Waiting>,
    queue: impl Fn(&mut State) -> &mut VecDeque<Arc<Waiting>>,
) -> bool {
    let woken = if waiting.waker.is_some() {
        crate::scope::park_until(|| waiting.woken.load(Ordering::Acquire))
    } else {
        // Not a task of a scheduler: nothing can wake it.
        while !waiting.woken.load(Ordering::Acquire) {
            crate::sync::yield_now();
        }
        true
    };
    // The waker wakes this task with the state locked: taking the lock
    // waits for that, so the task cannot end while it is being woken.
    let mut state = channel.lock();
    if woken {
        return true;
    }
    let queue = queue(&mut state);
    if waiting.woken.load(Ordering::Acquire) {
        // Woken just as the cancellation came: pass the turn on.
        wake_one(queue);
    } else {
        queue.retain(|w| !Arc::ptr_eq(w, waiting));
    }
    false
}

/// Wakes the first task of `queue`, with the state locked.
fn wake_one(queue: &mut VecDeque<Arc<Waiting>>) {
    if let Some(next) = queue.pop_front() {
        next.woken.store(true, Ordering::Release);
        if let Some(waker) = next.waker {
            waker.wake();
        }
    }
}

fn wake_all(queue: &mut VecDeque<Arc<Waiting>>) {
    while !queue.is_empty() {
        wake_one(queue);
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/channel.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;
    use crate::object::{hex_alloc, hex_inc, hex_is_unique};
    use crate::object::{live_objects, test_lock};

    #[test]
    fn values_in_order_then_the_end() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let tx = hex_channel_open(4, false);
            let rx = hex_channel_receiver(tx);
            assert!(!hex_channel_send_word(tx, 1));
            assert!(!hex_channel_send_word(tx, 2));
            assert_eq!(hex_channel_take_word(rx), 1);
            assert_eq!(hex_channel_status(), GOT);
            hex_dec(tx);
            assert_eq!(hex_channel_take_word(rx), 2);
            assert_eq!(hex_channel_status(), GOT);
            assert_eq!(hex_channel_take_word(rx), 0);
            assert_eq!(hex_channel_status(), CLOSED);
            hex_dec(rx);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn objects_left_or_sent_to_no_one_are_released() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let tx = hex_channel_open(4, true);
            let rx = hex_channel_receiver(tx);
            // A send takes over a reference: one for each.
            let value = hex_alloc(HEADER_SIZE as u64, None);
            hex_inc(value);
            assert!(!hex_channel_send_object(tx, value));
            assert!(!hex_channel_send_object(tx, value));
            let got = hex_channel_take_object(rx);
            assert_eq!(got, value);
            hex_dec(got);
            // One is left in the channel; with no receiver, a send drops
            // its value.
            hex_dec(rx);
            let other = hex_alloc(HEADER_SIZE as u64, None);
            assert!(!hex_channel_send_object(tx, other));
            hex_dec(tx);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn a_cancelled_task_stops_at_a_send_no_one_takes() {
        // A send with no receiver left drops its value without waiting;
        // in a cancelled task it gives `true` too, so `Channel.send`
        // unwinds there. Not cancelled, the task goes on (D49).
        let _lock = test_lock();
        let live = live_objects();
        crate::sched::run(1, || unsafe {
            let tx = hex_channel_open(1, false);
            hex_dec(hex_channel_receiver(tx));
            assert!(!hex_channel_send_word(tx, 1));
            let scope = crate::scope::Cancel::default();
            scope.run(|| {
                assert!(!hex_channel_send_word(tx, 2));
                scope.cancel();
                assert!(hex_channel_send_word(tx, 3));
            });
            hex_dec(tx);
        })
        .unwrap();
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn try_send_full_then_room_then_closed() {
        // T193 (D99): a full channel refuses with 1 and keeps what it
        // has; a taken value makes room; with the receiver released the
        // answer is 2, also when the channel is full at the same time.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let tx = hex_channel_open(2, false);
            let rx = hex_channel_receiver(tx);
            assert_eq!(hex_channel_try_send_word(tx, 1), TRY_SENT);
            assert_eq!(hex_channel_try_send_float(tx, 2.0), TRY_SENT);
            assert_eq!(hex_channel_try_send_word(tx, 3), TRY_FULL);
            assert_eq!(hex_channel_take_word(rx), 1);
            assert_eq!(hex_channel_try_send_word(tx, 4), TRY_SENT);
            assert_eq!(hex_channel_try_send_word(tx, 5), TRY_FULL);
            // Full and closed at once: closed.
            hex_dec(rx);
            assert_eq!(hex_channel_try_send_word(tx, 6), TRY_CLOSED);
            hex_dec(tx);

            // Closed and empty.
            let tx = hex_channel_open(1, false);
            hex_dec(hex_channel_receiver(tx));
            assert_eq!(hex_channel_try_send_word(tx, 1), TRY_CLOSED);
            hex_dec(tx);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn try_send_releases_what_does_not_go_in() {
        // The reference handed over is the channel's when the value goes
        // in, and released when it does not: full, closed, or both.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let tx = hex_channel_open(1, true);
            let rx = hex_channel_receiver(tx);
            let value = hex_alloc(HEADER_SIZE as u64, None);
            hex_inc(value);
            hex_inc(value);
            assert_eq!(hex_channel_try_send_object(tx, value), TRY_SENT);
            assert_eq!(hex_channel_try_send_object(tx, value), TRY_FULL);
            // The caller's own reference and the channel's are left.
            assert!(!hex_is_unique(value));
            let got = hex_channel_take_object(rx);
            assert_eq!(got, value);
            hex_dec(got);
            assert!(hex_is_unique(value), "the refused one was released");
            let other = hex_alloc(HEADER_SIZE as u64, None);
            assert_eq!(hex_channel_try_send_object(tx, other), TRY_SENT);
            hex_dec(rx);
            hex_inc(value);
            assert_eq!(hex_channel_try_send_object(tx, value), TRY_CLOSED);
            assert!(hex_is_unique(value));
            hex_dec(value);
            // `other` is still in the channel, released with it.
            hex_dec(tx);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn a_received_object_nothing_else_holds_is_unique() {
        // T96: the sender hands its reference over, so the receiver holds
        // the only one as soon as it has the value, whatever the sender
        // does next.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let tx = hex_channel_open(4, true);
            let rx = hex_channel_receiver(tx);
            let value = hex_alloc(HEADER_SIZE as u64, None);
            assert!(!hex_channel_send_object(tx, value));
            let got = hex_channel_take_object(rx);
            assert_eq!(got, value);
            assert!(hex_is_unique(got), "no reference is left with the sender");
            hex_dec(got);
            hex_dec(rx);
            hex_dec(tx);
        }
        assert_eq!(live_objects(), live);
    }
}
