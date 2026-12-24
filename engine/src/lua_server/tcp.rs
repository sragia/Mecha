//! Loopback TCP transport for platforms without Unix sockets.
//!
//! Any local process can connect to a loopback port, and the server executes Lua.
//! So the first line of a connection must be the random token of this session. The
//! token is only in `<temp dir>/wow-lua-<pid>.json`, which the user alone can read.

use super::{
    LuaCommand, Response, endpoint_pid, process, publish_endpoint, remove_stale_endpoint,
    serve_requests, write_response,
};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

const SUFFIX: &str = ".json";
const TOKEN_BYTES: usize = 32;
/// A connection that sends no token must not hold its thread.
const TOKEN_TIMEOUT: Duration = Duration::from_secs(5);

/// Contents of the discovery file.
#[derive(Debug, Serialize, Deserialize)]
struct Endpoint {
    pid: u32,
    port: u16,
    token: String,
}

fn endpoint_path(directory: &Path, pid: u32) -> PathBuf {
    directory.join(format!("wow-lua-{pid}{SUFFIX}"))
}

fn endpoints(directory: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| endpoint_pid(path, SUFFIX).is_some())
}

pub(super) fn remove_stale_endpoints(directory: &Path) {
    for path in endpoints(directory) {
        remove_stale_endpoint(&path, SUFFIX);
    }
}

pub(super) fn live_endpoints(directory: &Path) -> Vec<PathBuf> {
    endpoints(directory)
        .filter(|path| endpoint_pid(path, SUFFIX).is_some_and(process::exists))
        .collect()
}

pub(super) fn start(commands: mpsc::Sender<LuaCommand>) {
    let path = endpoint_path(&std::env::temp_dir(), std::process::id());
    match open(&path) {
        Ok((listener, token)) => {
            publish_endpoint(&path);
            crate::logging::eprintln_elapsed(&format!("[wow-sim] Listening on {}", path.display()));
            thread::spawn(move || accept_loop(&listener, &token, &commands));
        }
        Err(error) => {
            crate::logging::eprintln_elapsed(&format!("[wow-sim] Lua server unavailable: {error}"));
        }
    }
}

/// Bind the port and publish it with a new token.
fn open(path: &Path) -> std::io::Result<(TcpListener, Arc<str>)> {
    let token = new_token()?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let endpoint = Endpoint {
        pid: std::process::id(),
        port: listener.local_addr()?.port(),
        token,
    };
    write_private(path, &serde_json::to_vec(&endpoint)?)?;
    Ok((listener, endpoint.token.into()))
}

fn new_token() -> std::io::Result<String> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Write beside the target and rename, so a client never reads a partial file.
fn write_private(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let partial = path.with_extension("partial");
    let _ = std::fs::remove_file(&partial);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&partial)?.write_all(contents)?;
    std::fs::rename(&partial, path)
}

fn accept_loop(listener: &TcpListener, token: &Arc<str>, commands: &mpsc::Sender<LuaCommand>) {
    for stream in listener.incoming() {
        let token = Arc::clone(token);
        let commands = commands.clone();
        // One thread each: a silent connection must not block the others.
        thread::spawn(move || {
            let result = stream.and_then(|stream| serve(stream, &token, &commands));
            if let Err(error) = result {
                crate::logging::eprintln_elapsed(&format!("[wow-sim] Connection error: {error}"));
            }
        });
    }
}

fn serve(
    stream: TcpStream,
    token: &str,
    commands: &mpsc::Sender<LuaCommand>,
) -> std::io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(TOKEN_TIMEOUT))?;
    let mut stream = BufReader::new(stream);
    if !has_token(&mut stream, token)? {
        let refusal = Response::Error("Invalid token".into());
        return write_response(stream.get_mut(), &refusal);
    }
    stream.get_ref().set_read_timeout(None)?;
    serve_requests(stream, commands)
}

/// Read the first line, at most as long as a token with its line ending.
fn has_token(stream: &mut impl BufRead, token: &str) -> std::io::Result<bool> {
    let mut line = Vec::new();
    let limit = token.len() as u64 + 2;
    stream.by_ref().take(limit).read_until(b'\n', &mut line)?;
    let line = line.strip_suffix(b"\n").unwrap_or(&line);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    Ok(equal_in_constant_time(line, token.as_bytes()))
}

fn equal_in_constant_time(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0, |difference, (a, b)| difference | (a ^ b))
            == 0
}

/// Connect to the server of a discovery file and send its token.
pub(super) fn connect(path: &Path) -> Result<TcpStream, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("Connect failed: {error}"))?;
    let endpoint: Endpoint =
        serde_json::from_slice(&bytes).map_err(|error| format!("Connect failed: {error}"))?;
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, endpoint.port))
        .map_err(|error| format!("Connect failed: {error}"))?;
    writeln!(stream, "{}", endpoint.token).map_err(|error| format!("Write failed: {error}"))?;
    Ok(stream)
}

#[cfg(test)]
#[path = "tcp_tests.rs"]
mod tests;
