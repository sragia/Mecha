//! Requests from outside to end the process: signals, console events, the system menu.
//!
//! The GUI saves SavedVariables when it ends a session. It accepts requests once its
//! window exists; before that, and in headless commands, a request ends the process.

use std::sync::atomic::{AtomicBool, Ordering};

static ACCEPTED: AtomicBool = AtomicBool::new(false);
static REQUESTED: AtomicBool = AtomicBool::new(false);

/// From now on the application polls [`requested`] and ends the session itself.
pub fn accept_requests() {
    ACCEPTED.store(true, Ordering::Relaxed);
}

/// Ask for a normal end. Returns false if nobody will act on it, or if an earlier
/// request is still pending, so that a second Ctrl+C ends a stuck process.
/// Safe in a signal handler.
pub fn request() -> bool {
    ACCEPTED.load(Ordering::Relaxed) && !REQUESTED.swap(true, Ordering::Relaxed)
}

pub fn requested() -> bool {
    REQUESTED.load(Ordering::Relaxed)
}
