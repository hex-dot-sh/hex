//! Where a handler finds the stream its answer is written to (T129).
//!
//! The server lends the stream for as long as the handler runs, and the
//! handler reaches it through the request's scope, which knows no
//! lifetimes: the slot holds a pointer, cleared before the loan ends.

use std::sync::{Arc, Mutex};

use super::{Handler, Request, Response, Stream};
use crate::scope::Cancel;

/// The stream of the request running, which [`stream_slot`] finds: a
/// context of the request's scope, so it follows the task to any worker.
pub struct StreamSlot(Mutex<Option<*mut (dyn Stream + 'static)>>);

// SAFETY: the stream is used only by the request's own task, while the
// server holds it (see `with_stream`), and the pointer is cleared first.
unsafe impl Send for StreamSlot {}
// SAFETY: as above.
unsafe impl Sync for StreamSlot {}

impl StreamSlot {
    /// Runs `f` with the stream, if the request still has one.
    pub fn with<T>(&self, f: impl FnOnce(&mut dyn Stream) -> T) -> Option<T> {
        let slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: set by `with_stream` to a stream that outlives the slot
        // being set; the lock keeps it from being cleared meanwhile.
        slot.map(|stream| f(unsafe { &mut *stream }))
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
    let slot = Arc::new(StreamSlot(Mutex::new(Some(stream))));
    let scope = Cancel::with_context(slot.clone());
    let answer = scope.run(|| handler(request));
    *slot.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    answer
}
