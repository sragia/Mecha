//! Unix socket transport, `/tmp/wow-lua-<pid>.sock`.

use super::{LuaCommand, handle_connection, publish_endpoint, remove_stale_endpoint};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

const SUFFIX: &str = ".sock";

pub(super) fn sockets() -> Vec<PathBuf> {
    glob::glob("/tmp/wow-lua-*.sock")
        .map(|paths| paths.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

pub(super) fn start(commands: mpsc::Sender<LuaCommand>) {
    for socket in sockets() {
        remove_stale_endpoint(&socket, SUFFIX);
    }
    let path = PathBuf::from(format!("/tmp/wow-lua-{}{SUFFIX}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    publish_endpoint(&path);
    thread::spawn(move || run(&commands, path));
}

fn run(commands: &mpsc::Sender<LuaCommand>, path: PathBuf) {
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(error) => {
            crate::logging::eprintln_elapsed(&format!("[wow-sim] Failed to bind: {error}"));
            return;
        }
    };
    crate::logging::eprintln_elapsed(&format!("[wow-sim] Listening on {}", path.display()));
    for stream in listener.incoming() {
        let commands = commands.clone();
        // One thread each: a client that keeps its connection must not block the others.
        thread::spawn(move || accept(stream, &commands));
    }
}

fn accept(stream: std::io::Result<UnixStream>, commands: &mpsc::Sender<LuaCommand>) {
    let result = stream.and_then(|stream| handle_connection(stream, commands));
    if let Err(error) = result {
        crate::logging::eprintln_elapsed(&format!("[wow-sim] Connection error: {error}"));
    }
}
