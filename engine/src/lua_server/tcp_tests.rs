use super::*;
use crate::lua_server::client;

/// A server that answers each `Exec` with its own code and counts the commands.
fn start_server(directory: &Path) -> (PathBuf, thread::JoinHandle<usize>) {
    let path = endpoint_path(directory, std::process::id());
    let (listener, token) = open(&path).unwrap();
    let (commands, received) = mpsc::channel();
    // The accept thread lives until the test process exits.
    thread::spawn(move || accept_loop(&listener, &token, &commands));
    let app = thread::spawn(move || {
        let mut executed = 0;
        while let Ok(command) = received.recv_timeout(Duration::from_secs(2)) {
            let LuaCommand::Exec { code, respond } = command else {
                panic!("expected Exec");
            };
            executed += 1;
            respond.send(Response::Output(code)).unwrap();
        }
        executed
    });
    (path, app)
}

fn read_endpoint(path: &Path) -> Endpoint {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn raw_exchange(port: u16, lines: &str) -> String {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    // The server may close first; only its answer matters.
    let _ = stream.write_all(lines.as_bytes());
    let mut answer = String::new();
    let _ = BufReader::new(stream).read_line(&mut answer);
    answer
}

#[test]
fn only_a_client_with_the_token_executes_lua() {
    let directory = tempfile::tempdir().unwrap();
    let (path, app) = start_server(directory.path());
    let endpoint = read_endpoint(&path);
    assert_eq!(endpoint.pid, std::process::id());
    assert_eq!(endpoint.token.len(), TOKEN_BYTES * 2);

    let exec = "{\"Exec\":{\"code\":\"stolen\"}}\n";
    let wrong = "0".repeat(endpoint.token.len());
    let short = &endpoint.token[..10];
    let long = format!("{}0", endpoint.token);
    for first_line in ["", &wrong, short, &long, exec.trim()] {
        let answer = raw_exchange(endpoint.port, &format!("{first_line}\n{exec}"));
        assert!(!answer.contains("stolen"), "{first_line:?}: {answer}");
    }

    assert_eq!(client::exec(&path, "return 1").unwrap(), "return 1");
    let two = raw_exchange(endpoint.port, &format!("{}\r\n{exec}", endpoint.token));
    assert!(two.contains("stolen"));
    client::ping(&path).unwrap();
    assert_eq!(app.join().unwrap(), 2);
}

#[test]
fn a_silent_connection_does_not_block_other_clients() {
    let directory = tempfile::tempdir().unwrap();
    let (path, _app) = start_server(directory.path());
    let _silent = TcpStream::connect((Ipv4Addr::LOCALHOST, read_endpoint(&path).port)).unwrap();
    assert_eq!(client::exec(&path, "code").unwrap(), "code");
}

#[test]
fn stale_discovery_files_are_removed_and_live_ones_stay() {
    let directory = tempfile::tempdir().unwrap();
    let live = endpoint_path(directory.path(), std::process::id());
    // Above the process id range of every supported system.
    let stale = endpoint_path(directory.path(), 0x7fff_fffe);
    let other = directory.path().join("wow-lua-notes.json");
    for path in [&live, &stale, &other] {
        std::fs::write(path, "{}").unwrap();
    }
    remove_stale_endpoints(directory.path());
    assert!(live.exists() && other.exists() && !stale.exists());
    assert_eq!(live_endpoints(directory.path()), [live]);
}

#[cfg(unix)]
#[test]
fn the_discovery_file_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let path = endpoint_path(directory.path(), 1);
    write_private(&path, b"{}").unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
