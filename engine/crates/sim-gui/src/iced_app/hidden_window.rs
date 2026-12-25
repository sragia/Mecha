//! `WOW_SIM_HIDDEN_WINDOW=1`: the window exists and the session runs, but nobody sees it and it
//! takes neither the focus nor a place in the Dock. For tests of a running window on a computer
//! that somebody works on.

pub(super) fn is_wanted() -> bool {
    static WANTED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        std::env::var("WOW_SIM_HIDDEN_WINDOW").is_ok_and(|value| value == "1")
    });
    *WANTED
}

/// Call before the event loop starts: winit brings every application to the front when it launches.
#[cfg(target_os = "macos")]
pub(super) fn stay_in_the_background() {
    use objc2::runtime::{AnyObject, Bool, Imp, Sel};
    use objc2::{class, sel};

    extern "C-unwind" fn do_not_activate(_: *mut AnyObject, _: Sel, _: Bool) {}
    extern "C-unwind" fn keep_policy(_: *mut AnyObject, _: Sel, _: isize) -> Bool {
        Bool::YES
    }

    // SAFETY: both functions have the signatures that the type encodings state, which are those of
    // the methods they replace: void (id, SEL, BOOL) and BOOL (id, SEL, integer).
    unsafe {
        let application = std::ptr::from_ref(class!(NSApplication)).cast_mut();
        objc2::ffi::class_replaceMethod(
            application,
            sel!(activateIgnoringOtherApps:),
            std::mem::transmute::<extern "C-unwind" fn(*mut AnyObject, Sel, Bool), Imp>(
                do_not_activate,
            ),
            c"v@:B".as_ptr(),
        );
        objc2::ffi::class_replaceMethod(
            application,
            sel!(setActivationPolicy:),
            std::mem::transmute::<extern "C-unwind" fn(*mut AnyObject, Sel, isize) -> Bool, Imp>(
                keep_policy,
            ),
            c"B@:q".as_ptr(),
        );
    }
}
