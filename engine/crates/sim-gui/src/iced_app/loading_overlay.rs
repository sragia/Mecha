//! Dims the window and turns a spinner while the UI loads.
//!
//! Loading blocks the main thread for seconds, so this overlay does not depend on the frame
//! loop: Core Animation runs it in the render server on macOS, a window with its own thread
//! on Windows. It belongs to Mecha and not to the simulated UI: Lua cannot see it, it takes
//! no mouse input, and images of the client are drawn without it.
//! Other systems have no overlay yet.

#[cfg(any(target_os = "macos", windows))]
use std::time::Duration;

#[cfg(target_os = "macos")]
#[path = "loading_overlay/macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "loading_overlay/windows.rs"]
mod platform;

/// A load that is over sooner shows nothing.
#[cfg(any(target_os = "macos", windows))]
const DELAY: Duration = Duration::from_millis(150);

/// The overlay stays until this is dropped.
#[cfg(any(target_os = "macos", windows))]
pub(super) struct LoadingOverlay(#[allow(dead_code)] platform::Overlay);

#[cfg(any(target_os = "macos", windows))]
impl LoadingOverlay {
    /// `None` without a window on the screen.
    pub(super) fn show() -> Option<Self> {
        platform::Overlay::show(DELAY).map(Self)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(super) struct LoadingOverlay;

#[cfg(not(any(target_os = "macos", windows)))]
impl LoadingOverlay {
    pub(super) fn show() -> Option<Self> {
        None
    }
}
