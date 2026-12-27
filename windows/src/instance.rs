//! One Mecha at a time: a second start gives its folders to the first, over a named pipe of this
//! user, and ends. The pipe also tells who was first.

use std::fs::{File, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use tao::event_loop::EventLoopProxy;
use windows::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES};
use windows::core::HSTRING;

use crate::{Message, system};

/// Longer than a Mecha that is closing may take.
const LIMIT: Duration = Duration::from_secs(35);

pub struct First {
    name: String,
    pipe: File,
}

/// Returns when this is the first Mecha. Otherwise the first one gets the folders and this program ends.
pub fn claim(folders: &[PathBuf]) -> First {
    let name = pipe_name();
    let started = Instant::now();
    loop {
        match create(&name, true) {
            Ok(pipe) => return First { name, pipe },
            Err(error) if started.elapsed() > LIMIT => {
                system::alert(&format!("Mecha is already running, but does not answer. End it in the Task Manager and try again.\n\n{error}"));
                std::process::exit(1);
            }
            Err(_) if hand_over(&name, folders) => std::process::exit(0),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// With another cache folder it is another Mecha.
fn pipe_name() -> String {
    let mut hasher = DefaultHasher::new();
    system::cache().to_string_lossy().to_lowercase().hash(&mut hasher);
    format!(r"\\.\pipe\mecha-{:016x}", hasher.finish())
}

fn create(name: &str, first: bool) -> windows::core::Result<File> {
    let flags = if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
    // SAFETY: the name outlives the call, and the new handle has no other owner than the file.
    unsafe {
        let pipe = CreateNamedPipeW(&HSTRING::from(name), PIPE_ACCESS_DUPLEX | flags, PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 4096, 65536, 0, None);
        if pipe.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        Ok(File::from_raw_handle(pipe.0))
    }
}

/// True when the first Mecha has taken the folders. One that is closing does not answer, it ends.
fn hand_over(name: &str, folders: &[PathBuf]) -> bool {
    let mut pipe = match OpenOptions::new().read(true).write(true).open(name) {
        Ok(pipe) => pipe,
        Err(error) => {
            if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0.cast_signed()) {
                std::thread::sleep(Duration::from_millis(50));
            }
            return false;
        }
    };
    // Windows lets the program that the user has just started decide who comes to the front.
    system::allow_anyone_to_front();
    let names: Vec<_> = folders.iter().map(|folder| folder.to_string_lossy()).collect();
    let mut answer = String::new();
    writeln!(pipe, "{}", serde_json::json!(names)).is_ok() && BufReader::new(pipe).read_line(&mut answer).is_ok() && answer.trim() == "ok"
}

impl First {
    pub fn listen(self, proxy: EventLoopProxy<Message>) {
        std::thread::spawn(move || {
            let mut pipe = self.pipe;
            loop {
                // SAFETY: the handle is that of an open pipe.
                let connected = unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) };
                if connected.is_err_and(|error| error.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                // The next one exists before this one goes, so the name stays taken.
                let Ok(next) = create(&self.name, false) else { return };
                serve(pipe, &proxy);
                pipe = next;
            }
        });
    }
}

fn serve(mut pipe: File, proxy: &EventLoopProxy<Message>) {
    let mut line = String::new();
    if BufReader::new(&pipe).read_line(&mut line).is_err() {
        return;
    }
    let Ok(folders) = serde_json::from_str::<Vec<String>>(&line) else { return };
    let (answer, answered) = channel();
    if proxy.send_event(Message::Open(folders.into_iter().map(PathBuf::from).collect(), answer)).is_ok() && answered.recv().is_ok() {
        let _ = writeln!(pipe, "ok").and_then(|()| pipe.sync_all());
    }
}
