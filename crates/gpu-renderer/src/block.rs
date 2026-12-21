//! Blocking on wgpu's futures without an async runtime.

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

/// Drives `future` to completion on this thread.
///
/// On native backends wgpu resolves adapter and device requests during the
/// call, so the first poll is normally ready. Polling with a no-op waker and
/// yielding keeps this correct, without a runtime dependency, if a future is not.
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::yield_now();
    }
}
