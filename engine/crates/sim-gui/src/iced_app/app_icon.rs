//! Window and Dock icon of the iced desktop app.

use iced::{Size, window};

#[cfg(target_os = "linux")]
use wow_ui_sim::app_icon_render::FREEDESKTOP_APP_ID;
use wow_ui_sim::app_icon_render::{SIZE, render_icon};

pub(super) fn settings() -> window::Settings {
    window::Settings {
        size: initial_window_size(),
        icon: window::icon::from_rgba(render_icon(), SIZE, SIZE).ok(),
        platform_specific: platform_settings(),
        exit_on_close_request: false,
        ..window::Settings::default()
    }
}

/// Set the Dock icon and let Quit end the session normally. Call this once a window
/// exists: AppKit drops an icon that is set before the application has launched.
#[cfg(target_os = "macos")]
pub(super) fn configure_application() {
    let Some(main_thread) = objc2::MainThreadMarker::new() else {
        return;
    };
    let application = objc2_app_kit::NSApplication::sharedApplication(main_thread);
    set_dock_icon(&application);
    route_quit_to_session(&application);
}

/// Bring the application to the front, also after Hide. winit gives the focus only to a
/// window that is already visible.
#[cfg(target_os = "macos")]
pub(super) fn activate_application() {
    let Some(main_thread) = objc2::MainThreadMarker::new() else {
        return;
    };
    let application = objc2_app_kit::NSApplication::sharedApplication(main_thread);
    // SAFETY: both messages exist since macOS 10.0 with these signatures.
    unsafe {
        let nobody: *mut objc2::runtime::AnyObject = std::ptr::null_mut();
        let () = objc2::msg_send![&application, unhide: nobody];
        let () = objc2::msg_send![&application, activateIgnoringOtherApps: true];
    }
}

/// macOS ignores window icons, and a binary outside an app bundle has a generic
/// Dock icon.
#[cfg(target_os = "macos")]
fn set_dock_icon(application: &objc2_app_kit::NSApplication) {
    use objc2::AllocAnyThread;
    use objc2_app_kit::NSImage;
    use objc2_foundation::NSData;

    let data = NSData::with_bytes(wow_ui_sim::app_icon_render::DOCK_ICON_PNG);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return;
    };
    // SAFETY: the image is valid and AppKit retains it.
    unsafe { application.setApplicationIconImage(Some(&image)) };
}

/// Cmd-Q and Quit in the Dock call `terminate:`, which exits without a message to the
/// app, so SavedVariables would be lost. winit's application delegate does not answer
/// `applicationShouldTerminate:`; add an answer that ends the session instead. A logout
/// or shutdown would be called off by a refusal, so those wait for the session's end.
#[cfg(target_os = "macos")]
fn route_quit_to_session(application: &objc2_app_kit::NSApplication) {
    use objc2::runtime::{AnyObject, Imp, Sel};
    use objc2::{msg_send, sel};

    const TERMINATE_CANCEL: usize = 0;
    const TERMINATE_NOW: usize = 1;
    const TERMINATE_LATER: usize = 2;

    extern "C-unwind" fn should_terminate(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> usize {
        if !wow_ui_sim::termination::request() {
            TERMINATE_NOW
        } else if system_is_quitting() {
            SYSTEM_WAITS.set(true);
            TERMINATE_LATER
        } else {
            TERMINATE_CANCEL
        }
    }

    // SAFETY: the function has the signature that the type encoding states, unsigned
    // integer (id, SEL, id), and `class_addMethod` keeps an existing method.
    unsafe {
        let delegate: *mut AnyObject = msg_send![application, delegate];
        let Some(delegate) = delegate.as_ref() else {
            return;
        };
        let implementation: Imp = std::mem::transmute(
            should_terminate as extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize,
        );
        objc2::ffi::class_addMethod(
            std::ptr::from_ref(delegate.class()).cast_mut(),
            sel!(applicationShouldTerminate:),
            implementation,
            c"Q@:@".as_ptr(),
        );
    }
}

#[cfg(target_os = "macos")]
thread_local! {
    /// macOS holds a logout, restart or shutdown until the session has ended.
    static SYSTEM_WAITS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the quit event being handled gives a reason: logout, restart or shutdown.
#[cfg(target_os = "macos")]
fn system_is_quitting() -> bool {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;

    const QUIT_REASON: u32 = u32::from_be_bytes(*b"why?");
    // SAFETY: both classes exist in Foundation, the messages have these signatures, and
    // sending to nil returns nil.
    unsafe {
        let manager: *mut AnyObject =
            msg_send![objc2::class!(NSAppleEventManager), sharedAppleEventManager];
        let event: *mut AnyObject = msg_send![manager, currentAppleEvent];
        let reason: *mut AnyObject = msg_send![event, attributeDescriptorForKeyword: QUIT_REASON];
        !reason.is_null()
    }
}

/// Let a waiting logout, restart or shutdown go on. macOS then ends this process.
#[cfg(target_os = "macos")]
pub(super) fn session_ended() {
    if !SYSTEM_WAITS.replace(false) {
        return;
    }
    if let Some(main_thread) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSApplication::sharedApplication(main_thread)
            .replyToApplicationShouldTerminate(true);
    }
}

#[cfg(target_os = "linux")]
fn platform_settings() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific {
        application_id: FREEDESKTOP_APP_ID.to_string(),
        ..Default::default()
    }
}

#[cfg(not(target_os = "linux"))]
fn platform_settings() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific::default()
}

pub(super) fn initial_window_size() -> Size {
    Size::new(1024.0, 768.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_include_runtime_icon() {
        assert!(settings().icon.is_some());
        assert!(!settings().exit_on_close_request);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_settings_use_freedesktop_app_id() {
        assert_eq!(
            settings().platform_specific.application_id,
            FREEDESKTOP_APP_ID
        );
    }
}
