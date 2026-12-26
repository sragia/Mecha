//! How loud a sound is: the client's sound CVars, times Mecha's own mute and volume.
//! No audio device is involved, so this is tested in silence.

use crate::cvars::CVarStorage;
use std::sync::atomic::{AtomicU32, Ordering};

/// A `UISoundSubType` name as `PlaySound` and `PlaySoundFile` take it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SoundChannel {
    Master,
    Music,
    #[default]
    Sfx,
    Ambience,
    Dialog,
}

impl SoundChannel {
    /// INFERRED: "Talking Head" follows the dialog settings, and an unknown name is SFX.
    pub fn parse(name: Option<&str>) -> Self {
        match name.unwrap_or_default().to_ascii_lowercase().as_str() {
            "master" => Self::Master,
            "music" => Self::Music,
            "ambience" => Self::Ambience,
            "dialog" | "talking head" => Self::Dialog,
            _ => Self::Sfx,
        }
    }

    fn cvars(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Master => None,
            Self::Music => Some(("Sound_EnableMusic", "Sound_MusicVolume")),
            Self::Sfx => Some(("Sound_EnableSFX", "Sound_SFXVolume")),
            Self::Ambience => Some(("Sound_EnableAmbience", "Sound_AmbienceVolume")),
            Self::Dialog => Some(("Sound_EnableDialog", "Sound_DialogVolume")),
        }
    }

    /// Whether the client's settings let a new sound start on this channel.
    pub fn enabled(self, cvars: &CVarStorage) -> bool {
        let on = |name| cvars.get(name).is_none_or(|value| value != "0");
        on("Sound_EnableAllSound") && self.cvars().is_none_or(|(enable, _)| on(enable))
    }

    /// The client's gain for this channel, 0 while it is turned off.
    pub fn gain(self, cvars: &CVarStorage) -> f32 {
        let volume = |name| {
            cvars
                .get(name)
                .and_then(|value| value.parse::<f32>().ok())
                .map_or(1.0, |value| {
                    if value.is_nan() {
                        1.0
                    } else {
                        value.clamp(0.0, 1.0)
                    }
                })
        };
        if !self.enabled(cvars) {
            return 0.0;
        }
        volume("Sound_MasterVolume") * self.cvars().map_or(1.0, |(_, name)| volume(name))
    }
}

/// Mecha's own sound settings. Lua never sees them.
#[derive(Clone, Debug, PartialEq)]
pub struct HostSound {
    pub muted: bool,
    pub volume: f32,
    /// The client has a sound system, even while Mecha keeps the device closed.
    pub available: bool,
}

impl Default for HostSound {
    fn default() -> Self {
        Self {
            muted: false,
            volume: 1.0,
            available: false,
        }
    }
}

impl HostSound {
    pub fn gain(&self, channel: SoundChannel, cvars: &CVarStorage) -> f32 {
        if self.muted {
            0.0
        } else {
            self.volume * channel.gain(cvars)
        }
    }

    /// Apply a request from the control channel. Absent values stay as they are.
    pub fn update(&mut self, muted: Option<bool>, volume: Option<f32>) -> Result<(), String> {
        if let Some(volume) = volume {
            if !(0.0..=1.0).contains(&volume) {
                return Err("SetSound volume must be between 0 and 1".to_string());
            }
            self.volume = volume;
        }
        self.muted = muted.unwrap_or(self.muted);
        Ok(())
    }
}

/// How fast a voice is at one of the game's rates, from -10 to 10. As in Windows, ten steps are three times as fast.
pub(crate) fn voice_speed(rate: f64) -> f64 {
    3_f64.powf(rate.clamp(-10.0, 10.0) / 10.0)
}

/// Sound handles are unique for the process, with or without a device.
pub(crate) fn next_handle() -> u32 {
    static NEXT_HANDLE: AtomicU32 = AtomicU32::new(1);
    NEXT_HANDLE.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::{HostSound, SoundChannel};
    use crate::lua_api::WowLuaEnv;

    const CHANNELS: [SoundChannel; 5] = [
        SoundChannel::Master,
        SoundChannel::Music,
        SoundChannel::Sfx,
        SoundChannel::Ambience,
        SoundChannel::Dialog,
    ];

    fn gains(env: &WowLuaEnv) -> [f32; 5] {
        let state = env.state().borrow();
        CHANNELS.map(|channel| state.host_sound.gain(channel, &state.cvars))
    }

    #[test]
    fn channels_follow_their_own_enable_and_volume() {
        let env = WowLuaEnv::new().unwrap();
        env.exec(
            "for _, name in ipairs({'Master', 'Music', 'SFX', 'Ambience', 'Dialog'}) do \
             SetCVar('Sound_' .. name .. 'Volume', 1) end",
        )
        .unwrap();
        assert_eq!(gains(&env), [1.0; 5]);
        env.exec("SetCVar('Sound_MasterVolume', 0.5); SetCVar('Sound_MusicVolume', 0.5)")
            .unwrap();
        assert_eq!(gains(&env), [0.5, 0.25, 0.5, 0.5, 0.5]);
        env.exec("SetCVar('Sound_EnableSFX', 0); SetCVar('Sound_EnableDialog', 0)")
            .unwrap();
        assert_eq!(gains(&env), [0.5, 0.25, 0.0, 0.5, 0.0]);
        env.exec("SetCVar('Sound_EnableAllSound', 0)").unwrap();
        assert_eq!(gains(&env), [0.0; 5]);
    }

    #[test]
    fn the_host_mute_is_invisible_to_lua() {
        let env = WowLuaEnv::new().unwrap();
        let read = "return GetCVar('Sound_EnableAllSound'), GetCVar('Sound_MasterVolume'), \
                    (select('#', PlaySound(829)))";
        let before: (String, String, i32) = env.eval(read).unwrap();
        let answer = env.set_host_sound(Some(true), Some(0.25)).unwrap();
        assert_eq!(answer, r#"{"muted":true,"volume":0.25}"#);
        assert_eq!(gains(&env), [0.0; 5]);
        assert_eq!(env.eval::<(String, String, i32)>(read).unwrap(), before);
        assert_eq!(env.set_host_sound(None, None).unwrap(), answer);
        assert!(env.set_host_sound(None, Some(1.5)).is_err());
        assert!(env.set_host_sound(None, Some(f32::NAN)).is_err());
        assert_eq!(env.set_host_sound(None, None).unwrap(), answer);
    }

    #[test]
    fn volume_scales_every_channel_after_unmuting() {
        let mut host = HostSound::default();
        host.update(Some(true), Some(0.5)).unwrap();
        host.update(Some(false), None).unwrap();
        let env = WowLuaEnv::new().unwrap();
        let state = env.state().borrow();
        let channel = SoundChannel::Master;
        assert_eq!(
            host.gain(channel, &state.cvars),
            0.5 * channel.gain(&state.cvars)
        );
    }

    #[cfg(feature = "retail-12-1-0")]
    #[test]
    fn a_disabled_channel_returns_nothing() {
        let env = WowLuaEnv::new().unwrap();
        env.exec(
            r#"
            local function count(...) return select('#', ...) end
            local played, handle = PlaySound(829)
            assert(played == true and type(handle) == 'number' and C_Sound.IsPlaying(handle))
            SetCVar('Sound_EnableSFX', 0)
            assert(count(PlaySound(829)) == 0 and count(PlaySound(829, 'SFX')) == 0)
            assert(PlaySound(829, 'Master') == true)
            assert(count(C_Sound.PlaySoundWithOptions({soundKitID = 829})) == 0)
            assert(C_Sound.IsPlaying(handle), 'a playing sound only turns silent')
            SetCVar('Sound_EnableAllSound', 0)
            assert(count(PlaySound(829, 'Master')) == 0)
            "#,
        )
        .unwrap();
    }
}
