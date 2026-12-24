//! Process queries and exit callbacks of the Lua server.

use std::sync::OnceLock;

static ON_EXIT: OnceLock<fn()> = OnceLock::new();

/// Call `callback` at a normal exit, and when the user or the system stops the
/// process. A killed process leaves its files; the next server removes them.
pub(super) fn on_exit(callback: fn()) {
    if ON_EXIT.set(callback).is_ok() {
        // SAFETY: the handler takes no arguments and only reads a static.
        unsafe { libc::atexit(run_at_exit) };
        platform::handle_termination();
    }
}

fn run() {
    if let Some(callback) = ON_EXIT.get() {
        callback();
    }
}

extern "C" fn run_at_exit() {
    run();
}

pub(super) use platform::exists;

#[cfg(unix)]
mod platform {
    pub(in crate::lua_server) fn exists(pid: u32) -> bool {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return false;
        };
        // SAFETY: signal 0 only checks that the process exists.
        let status = unsafe { libc::kill(pid, 0) };
        // EPERM: the process exists and belongs to another user.
        status == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    extern "C" fn terminate(signal: libc::c_int) {
        if crate::termination::request() {
            return;
        }
        super::run();
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }

    pub(super) fn handle_termination() {
        for signal in [libc::SIGTERM, libc::SIGINT] {
            unsafe {
                libc::signal(signal, terminate as *const () as libc::sighandler_t);
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;

    type Handle = *mut c_void;
    type ControlHandler = unsafe extern "system" fn(u32) -> i32;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const ERROR_ACCESS_DENIED: i32 = 5;
    const STILL_ACTIVE: u32 = 259;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
        fn CloseHandle(object: Handle) -> i32;
        fn SetConsoleCtrlHandler(handler: Option<ControlHandler>, add: i32) -> i32;
    }

    pub(in crate::lua_server) fn exists(pid: u32) -> bool {
        // SAFETY: the handle is checked before use and closed once.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                // Denied access still proves that the process exists.
                let error = std::io::Error::last_os_error().raw_os_error();
                return error == Some(ERROR_ACCESS_DENIED);
            }
            let mut code = 0;
            let queried = GetExitCodeProcess(process, &mut code) != 0;
            CloseHandle(process);
            !queried || code == STILL_ACTIVE
        }
    }

    const CTRL_C_EVENT: u32 = 0;
    const CTRL_BREAK_EVENT: u32 = 1;
    /// Windows ends the process about 5 s after a close event, or when the handler returns.
    const CLOSE_GRACE: std::time::Duration = std::time::Duration::from_secs(4);

    /// Ctrl+C, Ctrl+Break and the closing of the console. Returning 0 lets the
    /// default handler stop the process.
    unsafe extern "system" fn control(event: u32) -> i32 {
        if crate::termination::request() {
            if !matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
                std::thread::sleep(CLOSE_GRACE);
            }
            return 1;
        }
        super::run();
        0
    }

    pub(super) fn handle_termination() {
        // SAFETY: the handler is a static function.
        unsafe { SetConsoleCtrlHandler(Some(control), 1) };
    }
}
