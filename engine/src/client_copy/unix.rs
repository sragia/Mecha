use std::io::{Error, Result};
use std::os::fd::AsRawFd;

/// Ends the copies when this process ends, however it does.
pub(super) struct Group;

impl Group {
    pub(super) fn new() -> Result<Self> {
        Ok(Self)
    }
}

pub(super) struct Process {
    pid: libc::pid_t,
}

impl Process {
    pub(super) fn exit_code(&self) -> Option<i32> {
        let mut status = 0;
        // SAFETY: `pid` is a child of this process that nobody else waits for.
        if unsafe { libc::waitpid(self.pid, &mut status, libc::WNOHANG) } != self.pid {
            return None;
        }
        Some(if libc::WIFEXITED(status) {
            libc::WEXITSTATUS(status)
        } else {
            // As a shell reports it.
            128 + libc::WTERMSIG(status)
        })
    }

    pub(super) fn kill(&self) {
        // SAFETY: the child was not waited for, so its number is still its own.
        unsafe {
            libc::kill(self.pid, libc::SIGKILL);
            libc::waitpid(self.pid, std::ptr::null_mut(), 0);
        }
    }
}

/// `None` in the copy.
pub(super) fn copy(_group: &Group) -> Result<Option<Process>> {
    let parent = std::process::id() as libc::pid_t;
    // SAFETY: the caller continues in both processes; `end` keeps the copy from returning
    // further than its work.
    match unsafe { libc::fork() } {
        -1 => Err(Error::last_os_error()),
        0 => {
            end_with_parent(parent);
            Ok(None)
        }
        pid => Ok(Some(Process { pid })),
    }
}

/// A process whose parent ended gets another one.
fn end_with_parent(parent: libc::pid_t) {
    std::thread::spawn(move || {
        // SAFETY: a plain call.
        while unsafe { libc::getppid() } == parent {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        end(1)
    });
}

pub(super) fn redirect_output(file: std::fs::File) -> Result<()> {
    for target in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
        // SAFETY: both descriptors are open.
        if unsafe { libc::dup2(file.as_raw_fd(), target) } < 0 {
            return Err(Error::last_os_error());
        }
    }
    Ok(())
}

pub(super) fn end(code: i32) -> ! {
    // SAFETY: ends this process without running anything else.
    unsafe { libc::_exit(code) }
}
