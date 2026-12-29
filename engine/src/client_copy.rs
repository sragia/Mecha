//! Copies of this process, with everything it has loaded. Loading the UI takes seconds and a
//! gigabyte; a copy takes milliseconds and shares the memory that it does not change. A copy
//! starts exactly where this process stands, so each one is a fresh client.
//!
//! Only the calling thread goes on in a copy. The threads of this process do not exist there.
use std::path::Path;
use std::time::{Duration, Instant};

#[cfg_attr(windows, path = "client_copy/windows.rs")]
#[cfg_attr(unix, path = "client_copy/unix.rs")]
mod platform;

const POLL: Duration = Duration::from_millis(3);

/// How a copy ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Exit(i32),
    TimedOut,
}

struct Running {
    index: usize,
    started: Instant,
    process: platform::Process,
}

/// Runs `work(index)` for 0 to `count` in copies of this process, `jobs` at a time. The result of
/// `work` becomes the exit code of the copy. `on_end` is called here, as each one ends.
///
/// `work` starts with the output of this process: see [`redirect_output`].
pub fn run_in_copies(
    count: usize,
    jobs: usize,
    timeout: Option<Duration>,
    work: impl Fn(usize) -> i32,
    mut on_end: impl FnMut(usize, End),
) -> std::io::Result<()> {
    let group = platform::Group::new().map_err(not_copied)?;
    let mut running: Vec<Running> = Vec::new();
    let mut next = 0;
    while next < count || !running.is_empty() {
        while next < count && running.len() < jobs.max(1) {
            flush_output();
            match platform::copy(&group).map_err(not_copied)? {
                None => end_copy(&work, next),
                Some(process) => running.push(Running {
                    index: next,
                    started: Instant::now(),
                    process,
                }),
            }
            next += 1;
        }
        running.retain(|copy| {
            let end = match copy.process.exit_code() {
                Some(code) => End::Exit(code),
                None if timeout.is_some_and(|limit| copy.started.elapsed() > limit) => {
                    copy.process.kill();
                    End::TimedOut
                }
                None => return true,
            };
            on_end(copy.index, end);
            false
        });
        if !running.is_empty() {
            std::thread::sleep(POLL);
        }
    }
    Ok(())
}

/// The command line looks for this text, and then starts a client for each test file.
fn not_copied(error: std::io::Error) -> std::io::Error {
    std::io::Error::other(format!("The client could not be copied: {error}"))
}

fn end_copy(work: impl Fn(usize) -> i32, index: usize) -> ! {
    // The panic message was printed already; 101 is what Rust itself exits with.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(index)));
    flush_output();
    // Not `std::process::exit`: that would run the cleanup of threads that are not here.
    platform::end(result.unwrap_or(101))
}

/// Sends the output and the errors of this process to one new file.
pub fn redirect_output(path: &Path) -> std::io::Result<()> {
    flush_output();
    platform::redirect_output(std::fs::File::create(path)?)
}

fn flush_output() {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
}

#[cfg(test)]
#[path = "client_copy_tests.rs"]
mod tests;
