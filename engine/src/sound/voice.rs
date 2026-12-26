//! The voice of the computer. It reads a text into a sound file, which then plays like any other sound.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// A text on its way into a sound file.
pub(super) struct Reading {
    child: Child,
    file: PathBuf,
}

impl Reading {
    /// `None` on a system without a voice that is known here. `rate` is the game's, from -10 to 10.
    pub(super) fn start(text: &str, voice: i32, rate: f64, file: PathBuf) -> Option<Self> {
        let mut child = command(voice, rate, &file)?
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut input = child.stdin.take()?;
        let text = text.to_owned();
        // A text longer than the pipe must not hold up the window.
        std::thread::spawn(move || input.write_all(text.as_bytes()));
        Some(Self { child, file })
    }

    /// The sound, or `None` while the voice still reads. It is empty when the voice failed.
    pub(super) fn sound(&mut self) -> Option<Vec<u8>> {
        match self.child.try_wait() {
            Ok(None) => None,
            _ => Some(std::fs::read(&self.file).unwrap_or_default()),
        }
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.file);
    }
}

#[cfg(target_os = "macos")]
fn command(_voice: i32, rate: f64, file: &Path) -> Option<Command> {
    let words_a_minute = 180.0 * super::mix::voice_speed(rate);
    let mut command = Command::new("/usr/bin/say");
    command
        .args(["--file-format=WAVE", "--data-format=LEI16@22050"])
        .args(["-r", &format!("{words_a_minute:.0}"), "-f", "-", "-o"])
        .arg(file);
    Some(command)
}

/// SAPI, as in the game. The text comes through the standard input, so nothing in it can be code.
#[cfg(target_os = "windows")]
fn command(voice: i32, rate: f64, file: &Path) -> Option<Command> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const SCRIPT: &str = "[Console]::InputEncoding = [Text.Encoding]::UTF8; \
        $text = [Console]::In.ReadToEnd(); \
        $voice = New-Object -ComObject SAPI.SpVoice; \
        $voices = $voice.GetVoices(); \
        $index = [int]$env:MECHA_VOICE; \
        if ($index -ge 0 -and $index -lt $voices.Count) { $voice.Voice = $voices.Item($index) }; \
        $voice.Rate = [int]$env:MECHA_VOICE_RATE; \
        $stream = New-Object -ComObject SAPI.SpFileStream; \
        $stream.Open($env:MECHA_VOICE_FILE, 3); \
        $voice.AudioOutputStream = $stream; \
        $null = $voice.Speak($text, 0); \
        $stream.Close()";
    let mut command = Command::new("powershell.exe");
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("MECHA_VOICE", voice.to_string())
        .env(
            "MECHA_VOICE_RATE",
            format!("{:.0}", rate.clamp(-10.0, 10.0)),
        )
        .env("MECHA_VOICE_FILE", file)
        .creation_flags(CREATE_NO_WINDOW);
    Some(command)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn command(_voice: i32, _rate: f64, _file: &Path) -> Option<Command> {
    None
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod tests {
    use super::Reading;
    use std::time::{Duration, Instant};

    #[test]
    fn a_text_becomes_a_sound_file_that_is_removed_again() {
        let file =
            std::env::temp_dir().join(format!("mecha-voice-test-{}.wav", std::process::id()));
        let mut reading = Reading::start("Move out of the fire", 0, 0.0, file.clone()).unwrap();
        let start = Instant::now();
        let sound = loop {
            if let Some(sound) = reading.sound() {
                break sound;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "the voice hangs");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(&sound[..4], b"RIFF");
        assert!(
            sound.len() > 20_000,
            "about a second of sound: {}",
            sound.len()
        );
        drop(reading);
        assert!(!file.exists());
    }
}
