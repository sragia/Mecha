use rodio::stream::{OutputStream, OutputStreamBuilder};
use rodio::{Decoder, Sink};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use super::SoundChannel;
use super::voice::Reading;

struct ActiveSound {
    sink: Sink,
    channel: SoundChannel,
    /// The volume its caller asked for, without the settings.
    volume: f32,
}

/// Manages audio playback for the simulator.
pub struct SoundManager {
    stream: OutputStream,
    active_sounds: HashMap<u32, ActiveSound>,
    /// Texts that the voice of the computer still reads, with their volume.
    readings: HashMap<u32, (Reading, f32)>,
    cache_dir: PathBuf,
    /// SoundKit ID -> fileDataID from SoundKitEntry.db2.
    soundkit_map: HashMap<u32, u32>,
}

impl SoundManager {
    /// Initialize audio output. Returns `None` if no audio device is available.
    pub fn new() -> Option<Self> {
        let stream = OutputStreamBuilder::from_default_device()
            .ok()?
            .open_stream_or_fallback()
            .ok()?;
        let cache_dir = default_sound_cache_dir()?;
        Some(Self {
            stream,
            active_sounds: HashMap::new(),
            readings: HashMap::new(),
            cache_dir,
            soundkit_map: build_soundkit_map(),
        })
    }

    /// Play a sound by SoundKit ID. Returns a handle on success. `volume` is the caller's,
    /// `gain` what the settings make of the channel now.
    pub fn play_sound(
        &mut self,
        soundkit_id: u32,
        channel: SoundChannel,
        volume: f32,
        gain: f32,
    ) -> Option<u32> {
        let fdid = *self.soundkit_map.get(&soundkit_id)?;
        let path = self.ensure_fdid_cached(fdid)?;
        self.play_file(&path, channel, volume, gain)
    }

    /// Play a sound file by path or FileDataID. Returns a handle on success.
    pub fn play_sound_file(
        &mut self,
        path: &str,
        channel: SoundChannel,
        volume: f32,
        gain: f32,
    ) -> Option<u32> {
        let full_path = if Path::new(path).is_absolute() {
            PathBuf::from(path)
        } else if let Ok(fdid) = path.parse() {
            self.ensure_fdid_cached(fdid)?
        } else {
            self.ensure_path_cached(path)?
        };
        self.play_file(&full_path, channel, volume, gain)
    }

    /// Bring playing sounds to the current settings, and drop the finished ones.
    pub fn apply_gains(&mut self, gain: impl Fn(SoundChannel) -> f32) {
        self.active_sounds.retain(|_, sound| !sound.sink.empty());
        for sound in self.active_sounds.values() {
            sound.sink.set_volume(sound.volume * gain(sound.channel));
        }
    }

    /// Stop a playing sound by handle.
    pub fn stop_sound(&mut self, handle: u32) {
        self.readings.remove(&handle);
        if let Some(sound) = self.active_sounds.remove(&handle) {
            sound.sink.stop();
        }
    }

    pub fn playing_volume(&self, handle: u32) -> Option<f32> {
        self.active_sounds
            .get(&handle)
            .filter(|sound| !sound.sink.empty())
            .map(|sound| sound.volume)
    }

    /// Check if a sound handle is still playing.
    pub fn is_playing(&self, handle: u32) -> bool {
        self.playing_volume(handle).is_some()
    }

    fn play_file(
        &mut self,
        path: &Path,
        channel: SoundChannel,
        volume: f32,
        gain: f32,
    ) -> Option<u32> {
        let file = File::open(path).ok()?;
        let handle = super::mix::next_handle();
        self.play_data(handle, BufReader::new(file), channel, volume, gain)?;
        Some(handle)
    }

    fn play_data(
        &mut self,
        handle: u32,
        data: impl Read + Seek + Send + Sync + 'static,
        channel: SoundChannel,
        volume: f32,
        gain: f32,
    ) -> Option<()> {
        let source = Decoder::new(data).ok()?;
        let sink = Sink::connect_new(self.stream.mixer());
        sink.set_volume(volume * gain);
        sink.append(source);
        let sound = ActiveSound {
            sink,
            channel,
            volume,
        };
        self.active_sounds.insert(handle, sound);
        Some(())
    }

    /// Say a text with the voice of the computer. It is heard as soon as the voice has read it.
    pub fn speak(&mut self, text: &str, voice: i32, rate: f64, volume: f32) -> Option<u32> {
        let handle = super::mix::next_handle();
        let name = format!("mecha-voice-{}-{handle}.wav", std::process::id());
        let reading = Reading::start(text, voice, rate, std::env::temp_dir().join(name))?;
        self.readings.insert(handle, (reading, volume));
        Some(handle)
    }

    /// Whether a text is still being read or heard. The answer moves it on, so ask in each frame.
    pub fn is_speaking(&mut self, handle: u32, gain: f32) -> bool {
        if let Some((reading, volume)) = self.readings.get_mut(&handle) {
            let Some(sound) = reading.sound() else {
                return true;
            };
            let volume = *volume;
            self.readings.remove(&handle);
            self.play_data(
                handle,
                Cursor::new(sound),
                SoundChannel::Master,
                volume,
                gain,
            );
        }
        self.is_playing(handle)
    }

    fn ensure_fdid_cached(&self, fdid: u32) -> Option<PathBuf> {
        let out_path = self.cache_dir.join(format!("{fdid}.ogg"));
        ensure_sound_cached(fdid, &out_path)
    }

    fn ensure_path_cached(&self, path: &str) -> Option<PathBuf> {
        let resolver = crate::asset_resolver_config::resolver();
        let fdid = resolver.lookup_path(path)?;
        self.ensure_fdid_cached(fdid)
    }
}

fn default_sound_cache_dir() -> Option<PathBuf> {
    let dir = dirs::cache_dir()?.join("wow-ui-sim/sounds");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn ensure_sound_cached(fdid: u32, out_path: &Path) -> Option<PathBuf> {
    if out_path.is_file() {
        return Some(out_path.to_path_buf());
    }
    let resolver = crate::asset_resolver_config::resolver();
    resolver.ensure_cached(fdid, out_path)
}

/// SoundKit IDs the simulator can resolve to an audio file. Headless
/// playback establishes a handle only for these kits; any other kit
/// keeps the base MayReturnNothing result (no values).
#[cfg(all(
    any(feature = "retail-12-1-0", feature = "client-wowforever"),
    not(feature = "retail-12-2-0")
))]
pub(crate) const SUPPORTED_SOUND_KITS: &[u32] = &[
    829,    // IG_SPELLBOOK_OPEN
    830,    // IG_SPELLBOOK_CLOSE
    836,    // IG_ABILITY_PAGE_TURN
    839,    // IG_CHARACTER_INFO_TAB
    841,    // IG_CHARACTER_INFO_OPEN
    850,    // IG_MAINMENU_OPEN
    851,    // IG_MAINMENU_CLOSE
    856,    // IG_MAINMENU_OPTION
    857,    // IG_MAINMENU_OPTION_CHECKBOX_ON
    858,    // IG_MAINMENU_OPTION_CHECKBOX_OFF
    207757, // UI_CLASS_TALENT_OPEN_WINDOW
    207758, // UI_CLASS_TALENT_CLOSE_WINDOW
];

/// Build the SoundKit ID -> fileDataID mapping for common UI sounds.
fn build_soundkit_map() -> HashMap<u32, u32> {
    HashMap::from([
        (829, 567440),    // IG_SPELLBOOK_OPEN
        (830, 567496),    // IG_SPELLBOOK_CLOSE
        (836, 567472),    // IG_ABILITY_PAGE_TURN
        (839, 567507),    // IG_CHARACTER_INFO_TAB
        (841, 567422),    // IG_CHARACTER_INFO_OPEN
        (850, 567490),    // IG_MAINMENU_OPEN
        (851, 567464),    // IG_MAINMENU_CLOSE
        (856, 567407),    // IG_MAINMENU_OPTION
        (857, 567407),    // IG_MAINMENU_OPTION_CHECKBOX_ON
        (858, 567407),    // IG_MAINMENU_OPTION_CHECKBOX_OFF
        (207757, 567507), // UI_CLASS_TALENT_OPEN_WINDOW
        (207758, 567433), // UI_CLASS_TALENT_CLOSE_WINDOW
    ])
}

#[cfg(test)]
mod tests {
    #[cfg(all(
        any(feature = "retail-12-1-0", feature = "client-wowforever"),
        not(feature = "retail-12-2-0")
    ))]
    use super::SUPPORTED_SOUND_KITS;
    use super::build_soundkit_map;

    #[cfg(all(
        any(feature = "retail-12-1-0", feature = "client-wowforever"),
        not(feature = "retail-12-2-0")
    ))]
    #[test]
    fn supported_kits_match_playback_map_keys() {
        let mut keys: Vec<u32> = build_soundkit_map().into_keys().collect();
        let mut supported = SUPPORTED_SOUND_KITS.to_vec();
        keys.sort_unstable();
        supported.sort_unstable();
        assert_eq!(keys, supported);
    }

    #[test]
    fn soundkit_file_data_ids_are_in_limited_listfile() {
        let missing: Vec<_> = build_soundkit_map()
            .into_values()
            .filter(|fdid| !crate::limited_listfile::entries().any(|entry| entry.fdid == *fdid))
            .collect();

        assert!(
            missing.is_empty(),
            "SoundKit fileDataIDs missing from limited listfile: {missing:?}"
        );
    }
}
