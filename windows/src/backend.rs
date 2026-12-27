//! The backend, `node cli/mecha.mjs control`, and how it is found. One JSON message per line, see
//! docs/CONTROL-PROTOCOL.md.

use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tao::event_loop::EventLoopProxy;

use crate::Message;

const MINIMUM_NODE: u32 = 22;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Backend {
    input: Box<dyn Write>,
    is_gone: Arc<AtomicBool>,
}

impl Backend {
    /// The app was started by `mecha dev`, which is on the other end of stdin and stdout.
    pub fn attached(proxy: &EventLoopProxy<Message>) -> Self {
        Self::over(std::io::stdin(), std::io::stdout(), proxy)
    }

    /// What it has to say besides messages goes to `backend.log`.
    pub fn launch(root: &Path, cache: &Path, proxy: &EventLoopProxy<Message>) -> Result<Self, String> {
        let log = File::create(cache.join("backend.log")).map_or_else(|_| Stdio::null(), Stdio::from);
        let mut child = Command::new(find_node()?)
            .arg(root.join("cli").join("mecha.mjs"))
            .arg("control")
            .current_dir(env::var_os("USERPROFILE").map_or_else(|| root.to_path_buf(), PathBuf::from))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| format!("Mecha's backend could not be started.\n\n{error}"))?;
        let (output, input) = (child.stdout.take().expect("piped"), child.stdin.take().expect("piped"));
        Ok(Self::over(output, input, proxy))
    }

    fn over(output: impl Read + Send + 'static, input: impl Write + 'static, proxy: &EventLoopProxy<Message>) -> Self {
        let is_gone = Arc::new(AtomicBool::new(false));
        let (proxy, gone) = (proxy.clone(), is_gone.clone());
        std::thread::spawn(move || {
            for line in BufReader::new(output).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line).trim().to_owned();
                if !line.is_empty() && proxy.send_event(Message::Line(line)).is_err() {
                    return;
                }
            }
            gone.store(true, Ordering::Release);
            let _ = proxy.send_event(Message::Lost);
        });
        Self { input: Box::new(input), is_gone }
    }

    /// A backend that is gone is noticed when reading.
    pub fn send(&mut self, line: &str) {
        let _ = writeln!(self.input, "{line}").and_then(|()| self.input.flush());
    }

    pub fn is_gone(&self) -> bool {
        self.is_gone.load(Ordering::Acquire)
    }
}

/// The Mecha folder: it is around the app, where it was built and in a packed Mecha.
pub fn root() -> Result<PathBuf, String> {
    let program = env::current_exe().map_err(|error| error.to_string())?;
    program
        .ancestors()
        .find(|folder| folder.join("cli").join("mecha.mjs").is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| "Mecha's folder was not found around this program. Keep Mecha.exe where it is, and use a shortcut to it.".into())
}

fn find_node() -> Result<PathBuf, String> {
    let folder = |name: &str, tail: &str| env::var_os(name).map(|folder| Path::new(&folder).join(tail).join("node.exe"));
    let on_path: Vec<PathBuf> = env::var_os("PATH").map(|path| env::split_paths(&path).map(|folder| folder.join("node.exe")).collect()).unwrap_or_default();
    let candidates = env::var_os("MECHA_NODE").map(PathBuf::from).into_iter().chain(on_path).chain(
        [folder("ProgramFiles", "nodejs"), folder("LOCALAPPDATA", "Programs\\nodejs"), folder("NVM_SYMLINK", ""), folder("LOCALAPPDATA", "Volta\\bin")].into_iter().flatten(),
    );
    let mut too_old = String::new();
    for node in candidates.filter(|node| node.is_file()) {
        let Ok(answer) = Command::new(&node).arg("--version").creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).output() else { continue };
        let version = String::from_utf8_lossy(&answer.stdout).trim().to_owned();
        if major_version(&version).is_some_and(|major| major >= MINIMUM_NODE) {
            return Ok(node);
        }
        too_old = format!("Found only {version} at {}. ", node.display());
    }
    Err(format!("Node.js {MINIMUM_NODE} or newer was not found.\n\n{too_old}Install it from nodejs.org, or set MECHA_NODE to node.exe."))
}

fn major_version(text: &str) -> Option<u32> {
    text.strip_prefix('v')?.split('.').next()?.parse().ok()
}
