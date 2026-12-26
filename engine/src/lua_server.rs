//! Lua execution server for wow-sim.
//!
//! One JSON request per line, one JSON response per line. The transport is a Unix
//! socket, or loopback TCP on Windows and wherever `WOW_SIM_LUA_SERVER=tcp` is set.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, mpsc};

mod process;
mod tcp;
#[cfg(unix)]
mod unix;

/// File that names this server to clients. Exit handlers remove it.
static ENDPOINT: OnceLock<PathBuf> = OnceLock::new();

/// Request sent to the Lua server.
#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    /// Execute Lua code
    Exec { code: String },
    /// Ping to check if server is alive
    Ping,
    /// Dump the frame tree
    DumpTree {
        /// Filter by name (substring match)
        filter: Option<String>,
        /// Filter by name and print matching subtrees
        filter_key: Option<String>,
        /// Only show visible frames
        visible_only: bool,
        /// Show verbose texture detail lines
        verbose: bool,
    },
    /// Dump cached live GUI quads from the running client
    DumpQuads {
        /// Filter by texture path substring
        filter: Option<String>,
        /// Include per-vertex detail lines
        verbose: bool,
    },
    /// Render a screenshot to a file
    Screenshot {
        /// Output file path
        output: String,
        /// Image width in pixels
        width: u32,
        /// Image height in pixels
        height: u32,
        /// Render only this frame subtree (name substring match)
        filter: Option<String>,
        /// Crop the output image to WxH+X+Y (e.g., 700x150+400+650)
        crop: Option<String>,
        /// Save lossless PNG instead of the default WebP.
        #[serde(default)]
        png: bool,
    },
    /// Move the in-app mouse cursor and dispatch hover scripts.
    MouseMove {
        /// Canvas-space x coordinate
        x: f32,
        /// Canvas-space y coordinate
        y: f32,
    },
    /// Click the in-app mouse at a canvas-space coordinate.
    MouseClick {
        /// Canvas-space x coordinate
        x: f32,
        /// Canvas-space y coordinate
        y: f32,
    },
    /// Turn the wheel of the in-app mouse at a canvas-space coordinate.
    MouseWheel {
        /// Canvas-space x coordinate
        x: f32,
        /// Canvas-space y coordinate
        y: f32,
        /// Notches, positive away from the user
        delta: f32,
    },
    /// Press or release one button of the in-app mouse, for a drag: press, move, release.
    MouseButton {
        /// Canvas-space x coordinate
        x: f32,
        /// Canvas-space y coordinate
        y: f32,
        /// "LeftButton" or "RightButton"
        button: String,
        down: bool,
    },
    /// Change Mecha's own mute and volume (0 to 1), and answer the result as JSON.
    /// Absent fields stay as they are.
    SetSound {
        #[serde(default)]
        muted: Option<bool>,
        #[serde(default)]
        volume: Option<f32>,
    },
    /// What the menu under the cogwheel of the bare window offers: groups of settings with their
    /// options and current values. Each change prints a line `@@MECHA {"t":"menu",...}` on stdout.
    SetMenu { menu: serde_json::Value },
    /// Answer the measured frame rate and frame costs as JSON.
    GetFrameStats,
    /// Restore the game window if it is minimised, and bring it to the front.
    ShowWindow,
}

/// Response from the Lua server.
#[derive(Debug, Serialize, Deserialize)]
pub enum Response {
    /// Execution result (captured print output)
    Output(String),
    /// Error message
    Error(String),
    /// Pong response
    Pong,
    /// Frame tree dump
    Tree(String),
    /// Live quad dump
    Quads(String),
}

/// Command sent to the app from the Lua server.
pub enum LuaCommand {
    Exec {
        code: String,
        respond: mpsc::Sender<Response>,
    },
    DumpTree {
        filter: Option<String>,
        filter_key: Option<String>,
        visible_only: bool,
        verbose: bool,
        respond: mpsc::Sender<Response>,
    },
    DumpQuads {
        filter: Option<String>,
        verbose: bool,
        respond: mpsc::Sender<Response>,
    },
    Screenshot {
        output: String,
        width: u32,
        height: u32,
        filter: Option<String>,
        crop: Option<String>,
        png: bool,
        respond: mpsc::Sender<Response>,
    },
    MouseMove {
        x: f32,
        y: f32,
        respond: mpsc::Sender<Response>,
    },
    MouseClick {
        x: f32,
        y: f32,
        respond: mpsc::Sender<Response>,
    },
    MouseWheel {
        x: f32,
        y: f32,
        delta: f32,
        respond: mpsc::Sender<Response>,
    },
    MouseButton {
        x: f32,
        y: f32,
        button: String,
        down: bool,
        respond: mpsc::Sender<Response>,
    },
    SetSound {
        muted: Option<bool>,
        volume: Option<f32>,
        respond: mpsc::Sender<Response>,
    },
    SetMenu {
        menu: serde_json::Value,
        respond: mpsc::Sender<Response>,
    },
    GetFrameStats {
        respond: mpsc::Sender<Response>,
    },
    ShowWindow {
        respond: mpsc::Sender<Response>,
    },
}

/// Start the server on the transport of this platform and return its commands.
pub fn init() -> mpsc::Receiver<LuaCommand> {
    let (tx, rx) = mpsc::channel();
    tcp::remove_stale_endpoints(&std::env::temp_dir());
    #[cfg(unix)]
    if !tcp_requested() {
        unix::start(tx);
        return rx;
    }
    tcp::start(tx);
    rx
}

/// `WOW_SIM_LUA_SERVER=tcp` selects the Windows transport elsewhere.
#[cfg(unix)]
fn tcp_requested() -> bool {
    std::env::var("WOW_SIM_LUA_SERVER").is_ok_and(|value| value.eq_ignore_ascii_case("tcp"))
}

/// Remember the endpoint file so every exit path removes it.
fn publish_endpoint(path: &Path) {
    if ENDPOINT.set(path.to_path_buf()).is_ok() {
        process::on_exit(remove_endpoint);
    }
}

fn remove_endpoint() {
    if let Some(path) = ENDPOINT.get() {
        let _ = std::fs::remove_file(path);
    }
}

/// Process id in an endpoint name, `wow-lua-<pid><suffix>`.
fn endpoint_pid(path: &Path, suffix: &str) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    name.strip_prefix("wow-lua-")?
        .strip_suffix(suffix)?
        .parse()
        .ok()
}

fn remove_stale_endpoint(path: &Path, suffix: &str) {
    let Some(pid) = endpoint_pid(path, suffix) else {
        return;
    };
    if process::exists(pid) {
        return;
    }
    if std::fs::remove_file(path).is_ok() {
        crate::logging::eprintln_elapsed(&format!(
            "[wow-sim] Cleaned up stale endpoint: {}",
            path.display()
        ));
    }
}

/// Send a command and wait for a response with timeout.
fn send_command(
    cmd_tx: &mpsc::Sender<LuaCommand>,
    build: impl FnOnce(mpsc::Sender<Response>) -> LuaCommand,
) -> Response {
    let (resp_tx, resp_rx) = mpsc::channel();
    if cmd_tx.send(build(resp_tx)).is_err() {
        return Response::Error("App closed".into());
    }
    match resp_rx.recv_timeout(std::time::Duration::from_secs(30)) {
        Ok(r) => r,
        Err(_) => Response::Error("Timeout".into()),
    }
}

/// Answer the requests of one connection until the client closes it.
pub fn handle_connection(
    stream: impl Read + Write,
    cmd_tx: &mpsc::Sender<LuaCommand>,
) -> std::io::Result<()> {
    serve_requests(BufReader::new(stream), cmd_tx)
}

fn serve_requests(
    mut stream: BufReader<impl Read + Write>,
    cmd_tx: &mpsc::Sender<LuaCommand>,
) -> std::io::Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        if stream.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let request = line.trim_end_matches(['\r', '\n']);
        if request.is_empty() {
            continue;
        }
        let response = match parse_request(request) {
            Ok(request) => handle_request(request, cmd_tx),
            Err(response) => response,
        };
        write_response(stream.get_mut(), &response)?;
    }
}

fn parse_request(line: &str) -> Result<Request, Response> {
    serde_json::from_str(line)
        .map_err(|error| Response::Error(format!("Invalid request: {}", error)))
}

fn handle_request(request: Request, cmd_tx: &mpsc::Sender<LuaCommand>) -> Response {
    match request {
        Request::Ping => Response::Pong,
        request => send_app_command_request(request, cmd_tx),
    }
}

fn send_app_command_request(request: Request, cmd_tx: &mpsc::Sender<LuaCommand>) -> Response {
    match request {
        Request::Ping => unreachable!("ping requests are handled before command dispatch"),
        Request::Exec { code } => send_exec_command(cmd_tx, code),
        Request::DumpTree {
            filter,
            filter_key,
            visible_only,
            verbose,
        } => send_dump_tree_command(cmd_tx, filter, filter_key, visible_only, verbose),
        Request::DumpQuads { filter, verbose } => send_dump_quads_command(cmd_tx, filter, verbose),
        Request::Screenshot {
            output,
            width,
            height,
            filter,
            crop,
            png,
        } => send_screenshot_command(cmd_tx, output, width, height, filter, crop, png),
        Request::MouseMove { x, y } => send_mouse_move_command(cmd_tx, x, y),
        Request::MouseClick { x, y } => send_mouse_click_command(cmd_tx, x, y),
        Request::MouseWheel { x, y, delta } => {
            send_command(cmd_tx, |respond| LuaCommand::MouseWheel {
                x,
                y,
                delta,
                respond,
            })
        }
        Request::MouseButton { x, y, button, down } => {
            send_command(cmd_tx, |respond| LuaCommand::MouseButton {
                x,
                y,
                button,
                down,
                respond,
            })
        }
        Request::SetSound { muted, volume } => {
            send_command(cmd_tx, |respond| LuaCommand::SetSound {
                muted,
                volume,
                respond,
            })
        }
        Request::SetMenu { menu } => {
            send_command(cmd_tx, |respond| LuaCommand::SetMenu { menu, respond })
        }
        Request::GetFrameStats => {
            send_command(cmd_tx, |respond| LuaCommand::GetFrameStats { respond })
        }
        Request::ShowWindow => send_command(cmd_tx, |respond| LuaCommand::ShowWindow { respond }),
    }
}

fn send_exec_command(cmd_tx: &mpsc::Sender<LuaCommand>, code: String) -> Response {
    send_command(cmd_tx, |respond| LuaCommand::Exec { code, respond })
}

fn send_dump_tree_command(
    cmd_tx: &mpsc::Sender<LuaCommand>,
    filter: Option<String>,
    filter_key: Option<String>,
    visible_only: bool,
    verbose: bool,
) -> Response {
    send_command(cmd_tx, |respond| LuaCommand::DumpTree {
        filter,
        filter_key,
        visible_only,
        verbose,
        respond,
    })
}

fn send_dump_quads_command(
    cmd_tx: &mpsc::Sender<LuaCommand>,
    filter: Option<String>,
    verbose: bool,
) -> Response {
    send_command(cmd_tx, |respond| LuaCommand::DumpQuads {
        filter,
        verbose,
        respond,
    })
}

fn send_screenshot_command(
    cmd_tx: &mpsc::Sender<LuaCommand>,
    output: String,
    width: u32,
    height: u32,
    filter: Option<String>,
    crop: Option<String>,
    png: bool,
) -> Response {
    send_command(cmd_tx, |respond| LuaCommand::Screenshot {
        output,
        width,
        height,
        filter,
        crop,
        png,
        respond,
    })
}

fn send_mouse_move_command(cmd_tx: &mpsc::Sender<LuaCommand>, x: f32, y: f32) -> Response {
    send_command(cmd_tx, |respond| LuaCommand::MouseMove { x, y, respond })
}

fn send_mouse_click_command(cmd_tx: &mpsc::Sender<LuaCommand>, x: f32, y: f32) -> Response {
    send_command(cmd_tx, |respond| LuaCommand::MouseClick { x, y, respond })
}

fn write_response(stream: &mut impl Write, response: &Response) -> std::io::Result<()> {
    writeln!(stream, "{}", serde_json::to_string(response).unwrap())
}

/// Client module for connecting to the Lua server.
pub mod client {
    use super::*;

    /// `endpoint` is a Unix socket, or the `.json` file of a TCP server.
    fn send_request<P: AsRef<Path>>(endpoint: P, request: Request) -> Result<Response, String> {
        let endpoint = endpoint.as_ref();
        #[cfg(unix)]
        if endpoint.extension().is_none_or(|kind| kind != "json") {
            let stream = std::os::unix::net::UnixStream::connect(endpoint)
                .map_err(|e| format!("Connect failed: {}", e))?;
            return exchange(stream, &request);
        }
        exchange(tcp::connect(endpoint)?, &request)
    }

    fn exchange(mut stream: impl Read + Write, request: &Request) -> Result<Response, String> {
        writeln!(stream, "{}", serde_json::to_string(request).unwrap())
            .map_err(|e| format!("Write failed: {}", e))?;

        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("Read failed: {}", e))?;

        serde_json::from_str(&line).map_err(|e| format!("Invalid response: {}", e))
    }

    pub(super) fn response_result<T>(
        response: Response,
        take_expected: impl FnOnce(Response) -> Option<T>,
    ) -> Result<T, String> {
        match response {
            Response::Error(e) => Err(e),
            response => take_expected(response).ok_or_else(|| "Unexpected response".into()),
        }
    }

    /// Connect to a Lua server and execute code.
    pub fn exec<P: AsRef<Path>>(socket: P, code: &str) -> Result<String, String> {
        let response = send_request(
            socket,
            Request::Exec {
                code: code.to_string(),
            },
        )?;
        match response {
            Response::Output(s) => Ok(s),
            Response::Error(e) => Err(e),
            Response::Pong => Err("Unexpected pong".into()),
            Response::Tree(_) => Err("Unexpected tree".into()),
            Response::Quads(_) => Err("Unexpected quads".into()),
        }
    }

    /// Move the in-app mouse cursor.
    pub fn mouse_move<P: AsRef<Path>>(socket: P, x: f32, y: f32) -> Result<String, String> {
        let response = send_request(socket, Request::MouseMove { x, y })?;
        response_result(response, |response| match response {
            Response::Output(s) => Some(s),
            _ => None,
        })
    }

    /// Click the in-app mouse and return the clicked/hovered frame.
    pub fn mouse_click<P: AsRef<Path>>(socket: P, x: f32, y: f32) -> Result<String, String> {
        let response = send_request(socket, Request::MouseClick { x, y })?;
        response_result(response, |response| match response {
            Response::Output(s) => Some(s),
            _ => None,
        })
    }

    /// Ping the server.
    pub fn ping<P: AsRef<Path>>(socket: P) -> Result<(), String> {
        let response = send_request(socket, Request::Ping)?;
        response_result(response, |response| {
            matches!(response, Response::Pong).then_some(())
        })
    }

    /// Find running wow-lua servers.
    pub fn find_servers() -> Vec<PathBuf> {
        #[cfg(unix)]
        let mut servers = unix::sockets();
        #[cfg(not(unix))]
        let mut servers = Vec::new();
        servers.extend(tcp::live_endpoints(&std::env::temp_dir()));
        servers
    }

    /// Take a screenshot (rendered by the server, saved to output path).
    pub fn screenshot<P: AsRef<Path>>(
        socket: P,
        output: &str,
        width: u32,
        height: u32,
        filter: Option<String>,
        crop: Option<String>,
        png: bool,
    ) -> Result<String, String> {
        let response = send_request(
            socket,
            Request::Screenshot {
                output: output.to_string(),
                width,
                height,
                filter,
                crop,
                png,
            },
        )?;
        match response {
            Response::Output(s) => Ok(s),
            Response::Error(e) => Err(e),
            _ => Err("Unexpected response".into()),
        }
    }

    /// Dump the frame tree.
    pub fn dump_tree<P: AsRef<Path>>(
        socket: P,
        filter: Option<String>,
        filter_key: Option<String>,
        visible_only: bool,
        verbose: bool,
    ) -> Result<String, String> {
        let response = send_request(
            socket,
            Request::DumpTree {
                filter,
                filter_key,
                visible_only,
                verbose,
            },
        )?;
        match response {
            Response::Tree(s) => Ok(s),
            Response::Error(e) => Err(e),
            _ => Err("Unexpected response".into()),
        }
    }

    /// Dump cached live GUI quads.
    pub fn dump_quads<P: AsRef<Path>>(
        socket: P,
        filter: Option<String>,
        verbose: bool,
    ) -> Result<String, String> {
        let response = send_request(socket, Request::DumpQuads { filter, verbose })?;
        response_result(response, |response| match response {
            Response::Quads(s) => Some(s),
            _ => None,
        })
    }
}

#[cfg(all(test, unix))]
mod screenshot_tests;

#[cfg(test)]
mod tests {
    use super::{
        LuaCommand, Request, Response, client, endpoint_pid, handle_request, parse_request,
        remove_stale_endpoint,
    };
    use std::fs::File;
    use std::path::Path;
    use std::sync::mpsc;
    use std::thread;

    #[test]
    fn socket_pid_extracts_pid_from_wow_lua_socket_name() {
        let pid = endpoint_pid(Path::new("/tmp/wow-lua-12345.sock"), ".sock");

        assert_eq!(pid, Some(12345));
    }

    #[test]
    fn socket_pid_rejects_non_matching_socket_names() {
        assert_eq!(
            endpoint_pid(Path::new("/tmp/auth-challenge.sock"), ".sock"),
            None
        );
        assert_eq!(
            endpoint_pid(Path::new("/tmp/wow-lua-not-a-pid.sock"), ".sock"),
            None
        );
        assert_eq!(endpoint_pid(Path::new("/tmp/wow-lua-12345"), ".sock"), None);
    }

    #[test]
    fn cleanup_stale_socket_ignores_files_without_socket_pid() {
        let temp_dir = tempfile::tempdir().expect("temp dir should be created");
        let socket_path = temp_dir.path().join("auth-challenge.sock");
        File::create(&socket_path).expect("test socket file should be created");

        remove_stale_endpoint(&socket_path, ".sock");

        assert!(
            socket_path.exists(),
            "non wow-lua socket files must not be removed"
        );
    }

    #[test]
    fn cleanup_stale_socket_keeps_socket_for_live_process() {
        let temp_dir = tempfile::tempdir().expect("temp dir should be created");
        let pid = std::process::id();
        let socket_path = temp_dir.path().join(format!("wow-lua-{pid}.sock"));
        File::create(&socket_path).expect("test socket file should be created");

        remove_stale_endpoint(&socket_path, ".sock");

        assert!(
            socket_path.exists(),
            "socket for current live process must not be removed"
        );
    }

    #[test]
    fn parse_request_accepts_dump_quads_payload() {
        let request = serde_json::to_string(&Request::DumpQuads {
            filter: Some("uigroupmanager".to_string()),
            verbose: true,
        })
        .unwrap();

        let parsed = parse_request(&request).expect("dump-quads request should parse");

        assert!(matches!(
            parsed,
            Request::DumpQuads {
                filter: Some(filter),
                verbose: true
            } if filter == "uigroupmanager"
        ));
    }

    #[test]
    fn handle_request_dispatches_dump_quads_commands() {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let response_thread = thread::spawn(move || {
            let command = cmd_rx.recv().expect("command should be sent");
            match command {
                LuaCommand::DumpQuads {
                    filter,
                    verbose,
                    respond,
                } => {
                    assert_eq!(filter.as_deref(), Some("uigroupmanager"));
                    assert!(verbose);
                    respond
                        .send(Response::Quads("quad dump".to_string()))
                        .unwrap();
                }
                _ => panic!("expected dump-quads command"),
            }
        });

        let response = handle_request(
            Request::DumpQuads {
                filter: Some("uigroupmanager".to_string()),
                verbose: true,
            },
            &cmd_tx,
        );

        response_thread.join().unwrap();
        assert!(matches!(response, Response::Quads(body) if body == "quad dump"));
    }

    #[test]
    fn client_response_result_maps_expected_error_and_unexpected() {
        let pong = client::response_result(Response::Pong, |response| {
            matches!(response, Response::Pong).then_some(())
        });
        assert!(pong.is_ok());

        let error = client::response_result(Response::Error("boom".to_string()), |_| Some(()));
        assert_eq!(error, Err("boom".to_string()));

        let unexpected = client::response_result(Response::Tree("tree".to_string()), |response| {
            matches!(response, Response::Pong).then_some(())
        });
        assert_eq!(unexpected, Err("Unexpected response".to_string()));
    }
}
