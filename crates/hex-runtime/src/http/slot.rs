//! Where a handler finds the stream its answer is written to (T129).
//!
//! The server lends the stream for as long as the handler runs, and the
//! handler reaches it through the request's scope, which knows no
//! lifetimes: the slot holds a pointer, cleared before the loan ends.

use std::cell::UnsafeCell;
use std::sync::Arc;

use super::{Handler, Request, Response, Stream};
use crate::gate::Gate;
use crate::scope::Cancel;

/// The stream of the request running, which [`stream_slot`] finds: a
/// context of the request's scope, so it follows the task to any worker.
/// Behind a gate rather than a lock, as reading and writing wait (D422).
pub struct StreamSlot {
    gate: Gate,
    /// Read and written only by the task that holds `gate`.
    stream: UnsafeCell<Option<*mut (dyn Stream + 'static)>>,
}

// SAFETY: the stream is used only by the task that holds the gate, while
// the server holds the stream (see `with_stream`), and the pointer is
// cleared first.
unsafe impl Send for StreamSlot {}
// SAFETY: as above.
unsafe impl Sync for StreamSlot {}

impl StreamSlot {
    /// Runs `f` with the stream, if the request still has one, once no
    /// other task uses it; `None` too when the task was cancelled while it
    /// waited for that.
    pub fn with<T>(&self, f: impl FnOnce(&mut dyn Stream) -> T) -> Option<T> {
        let _held = self.gate.enter()?;
        // SAFETY: this task holds the gate.
        let stream = unsafe { *self.stream.get() };
        // SAFETY: set by `with_stream` to a stream that outlives the slot
        // being set; the gate keeps it from being cleared meanwhile.
        stream.map(|stream| f(unsafe { &mut *stream }))
    }
}

/// The stream of the request running on this task, if its server can
/// stream.
pub fn stream_slot() -> Option<Arc<StreamSlot>> {
    crate::scope::context::<StreamSlot>()
}

/// Runs `handler` for `request` with `stream` as where it may write as it
/// goes.
pub(super) fn with_stream(
    handler: &Handler,
    request: Request,
    stream: &mut dyn Stream,
) -> Response {
    // SAFETY: only the lifetime changes; the slot is cleared below, before
    // `stream` goes.
    let stream: *mut (dyn Stream + 'static) = unsafe { std::mem::transmute(stream) };
    let slot = Arc::new(StreamSlot {
        gate: Gate::default(),
        stream: UnsafeCell::new(Some(stream)),
    });
    let scope = Cancel::with_context(slot.clone());
    let answer = scope.run(|| handler(request));
    // Another task may still use the stream: this waits for it, cancelled
    // or not, as the stream goes after this.
    let _held = slot.gate.enter_always();
    // SAFETY: this task holds the gate.
    unsafe { *slot.stream.get() = None };
    answer
}
