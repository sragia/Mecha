//! Sound-kit requests share one model across C_Sound and the legacy global.

#[cfg(any(feature = "retail-12-1-0", feature = "client-wowforever"))]
mod options;
#[cfg(feature = "retail-12-1-5")]
pub(crate) mod vocal_errors;
#[cfg(any(feature = "retail-12-1-0", feature = "client-wowforever"))]
pub(crate) use options::HeadlessPlayback;
#[cfg(any(feature = "retail-12-1-0", feature = "client-wowforever"))]
pub use options::PlaySoundRequest;

use super::helpers::ensure_namespace;
use crate::c_api::item_location::read_numeric_item_slot;
use crate::client_profile::ACTIVE;
use crate::lua_api::SimState;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, val_to_string};
use crate::lua_bridge::{FromStack, stack_val, table_set_rust_fn_static};
use crate::sound::{HostSound, SoundChannel};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};
use std::path::{Path, PathBuf};

pub(super) fn register(state: &mut LuaState) -> LuaResult<()> {
    let namespace = ensure_namespace(state, "C_Sound")?;
    table_set_rust_fn_static(state, namespace, "PlaySound", play_sound)?;
    if ACTIVE.shares_retail_12_api() {
        table_set_rust_fn_static(state, namespace, "PlayItemSound", play_item_sound)?;
    }
    #[cfg(feature = "client-wowforever")]
    super::helpers::register_namespace_function_with_flags(
        state,
        "C_Sound",
        "PlayVocalErrorSound",
        play_supplied_vocal_error,
        3,
    )?;
    #[cfg(any(feature = "retail-12-1-0", feature = "client-wowforever"))]
    options::register(state)?;
    Ok(())
}

pub(crate) fn play_sound(state: &mut LuaState) -> LuaResult<u32> {
    let sound_kit_id = u32::from_stack(state, 1)?;
    let channel = channel_argument(state, 2);
    let volume = match stack_val(state, 6) {
        Val::Num(volume) if volume.is_finite() => volume as f32,
        _ => 1.0,
    };
    let handle = {
        let mut sim = borrow_state_mut(state)?;
        sim.last_sound_kit_requested = Some(sound_kit_id);
        start_sound_kit(&mut sim, sound_kit_id, channel, volume)
    };
    Ok(push_playback(state, handle))
}

pub(crate) fn play_sound_file(state: &mut LuaState) -> LuaResult<u32> {
    let file = file_argument(state);
    let channel = channel_argument(state, 2);
    let handle = {
        let mut sim = borrow_state_mut(state)?;
        sim.last_sound_file_requested = Some(file.clone());
        start_sound_file(&mut sim, &file, channel)
    };
    Ok(push_playback(state, handle))
}

/// A sound file is a path or a FileDataID.
fn file_argument(state: &LuaState) -> String {
    match stack_val(state, 1) {
        Val::Num(id) => id.to_string(),
        path => val_to_string(state, path).unwrap_or_default(),
    }
}

fn channel_argument(state: &mut LuaState, index: i32) -> SoundChannel {
    let name = val_to_string(state, stack_val(state, index));
    SoundChannel::parse(name.as_deref())
}

/// `success, soundHandle`, or nothing. SoundDocumentation.lua: `MayReturnNothing`.
/// warcraft.wiki.gg says nothing plays "prevented by a muted sound channel, for instance".
/// UNKNOWN: whether a channel at volume 0 also counts as muted. Here it plays, in silence.
fn push_playback(state: &mut LuaState, handle: Option<u32>) -> u32 {
    let modeled = cfg!(any(
        feature = "retail-12-1-0",
        feature = "client-wowforever"
    ));
    let Some(handle) = handle.filter(|_| modeled) else {
        return 0;
    };
    state.push(Val::Bool(true));
    state.push(Val::Num(f64::from(handle)));
    2
}

/// Start a kit on `channel`, unless the client's settings turn that channel off.
#[cfg(feature = "retail-12-2-0")]
fn start_sound_kit(
    sim: &mut SimState,
    sound_kit_id: u32,
    channel: SoundChannel,
    volume: f32,
) -> Option<u32> {
    // INFERRED: the client picks one of the files by chance, here it is always the first.
    let file = sim_data::sound_kits::files(sound_kit_id)
        .iter()
        .map(u32::to_string)
        .find(|file| !sim.muted_sound_files.contains(file))?;
    start_file(sim, &file, channel, volume)
}

/// Start a kit on `channel`, unless the client's settings turn that channel off.
#[cfg(not(feature = "retail-12-2-0"))]
fn start_sound_kit(
    sim: &mut SimState,
    sound_kit_id: u32,
    channel: SoundChannel,
    volume: f32,
) -> Option<u32> {
    if !channel.enabled(&sim.cvars) {
        return None;
    }
    let gain = sim.host_sound.gain(channel, &sim.cvars);
    match sim.sound_manager.as_mut() {
        Some(manager) => manager.play_sound(sound_kit_id, channel, volume, gain),
        #[cfg(any(feature = "retail-12-1-0", feature = "client-wowforever"))]
        // Unsupported kits keep the base MayReturnNothing result.
        None => crate::sound::SUPPORTED_SOUND_KITS
            .contains(&sound_kit_id)
            .then(|| sim.headless_playback.play(f64::from(volume))),
        #[cfg(not(any(feature = "retail-12-1-0", feature = "client-wowforever")))]
        None => None,
    }
}

/// Start a file from an addon, a game path or a FileDataID.
pub(crate) fn start_sound_file(
    sim: &mut SimState,
    file: &str,
    channel: SoundChannel,
) -> Option<u32> {
    // INFERRED: a muted file plays nothing, like a kit on a channel that is off.
    if sim.muted_sound_files.contains(&sound_file_key(file)) {
        return None;
    }
    start_file(sim, file, channel, 1.0)
}

/// The FileDataID of a game file, else the path: so a file is the same however it is named.
fn sound_file_key(file: &str) -> String {
    crate::limited_listfile::lookup_path(file).map_or_else(
        || file.replace('\\', "/").to_ascii_lowercase(),
        |id| id.to_string(),
    )
}

/// `MuteSoundFile(file)`. The client keeps files muted until it ends.
pub(crate) fn mute_sound_file(state: &mut LuaState) -> LuaResult<u32> {
    let file = file_argument(state);
    let mut sim = borrow_state_mut(state)?;
    sim.muted_sound_files.insert(sound_file_key(&file));
    Ok(0)
}

pub(crate) fn unmute_sound_file(state: &mut LuaState) -> LuaResult<u32> {
    let file = file_argument(state);
    let mut sim = borrow_state_mut(state)?;
    sim.muted_sound_files.remove(&sound_file_key(&file));
    Ok(0)
}

fn start_file(sim: &mut SimState, file: &str, channel: SoundChannel, volume: f32) -> Option<u32> {
    if !channel.enabled(&sim.cvars) {
        return None;
    }
    let addon_file = addon_sound_file(sim, file);
    // INFERRED: any positive FileDataID names a sound.
    let known = addon_file.is_some()
        || file.parse::<u32>().is_ok_and(|id| id > 0)
        || crate::limited_listfile::lookup_path(&file.replace('\\', "/")).is_some();
    let gain = sim.host_sound.gain(channel, &sim.cvars);
    let file = addon_file.as_deref().and_then(Path::to_str).unwrap_or(file);
    let audible = (sim.sound_manager.as_mut())
        .and_then(|manager| manager.play_sound_file(file, channel, volume, gain));
    if audible.is_some() || !known {
        return audible;
    }
    start_silent(sim, volume)
}

/// Without a device, or without the file on this computer, a sound plays in silence.
#[cfg(any(feature = "retail-12-1-0", feature = "client-wowforever"))]
fn start_silent(sim: &mut SimState, volume: f32) -> Option<u32> {
    Some(sim.headless_playback.play(f64::from(volume)))
}

/// The older clients give no sound handles.
#[cfg(not(any(feature = "retail-12-1-0", feature = "client-wowforever")))]
fn start_silent(_: &mut SimState, _: f32) -> Option<u32> {
    None
}

fn addon_sound_file(sim: &SimState, file: &str) -> Option<PathBuf> {
    const ADDONS: &str = "interface/addons/";
    let file = file.replace('\\', "/");
    let relative = file
        .get(..ADDONS.len())
        .filter(|prefix| prefix.eq_ignore_ascii_case(ADDONS))
        .map(|_| &file[ADDONS.len()..])?;
    if relative.split('/').any(|part| part == "..") {
        return None;
    }
    sim.addon_base_paths
        .iter()
        .map(|base| base.join(relative))
        .find(|path| path.is_file())
}

impl SimState {
    /// Give playing sounds the volume of the current CVars and of Mecha's own settings.
    pub(crate) fn apply_sound_settings(&mut self) {
        if let Some(manager) = self.sound_manager.as_mut() {
            manager.apply_gains(|channel| self.host_sound.gain(channel, &self.cvars));
        }
    }

    /// Change Mecha's own sound settings and answer with the result. The audio device
    /// opens when the sound is first wanted, so a muted start never touches it.
    pub(crate) fn set_host_sound(
        &mut self,
        muted: Option<bool>,
        volume: Option<f32>,
    ) -> Result<String, String> {
        self.host_sound.update(muted, volume)?;
        if self.host_sound.available && !self.host_sound.muted && self.sound_manager.is_none() {
            self.sound_manager = crate::sound::SoundManager::new();
        }
        self.apply_sound_settings();
        let HostSound { muted, volume, .. } = self.host_sound;
        Ok(format!(r#"{{"muted":{muted},"volume":{volume}}}"#))
    }
}

// Enum.ItemSoundType.Close is the last accepted selector (R88h195, Retail 70688).
const ITEM_SOUND_TYPE_CLOSE: u32 = 3;

// Retail and Forever SoundDocumentation.lua:41; R88h195 verifies that
// Pickup, Drop, Use and Close resolve their own ordinary kit slots.
fn play_item_sound(state: &mut LuaState) -> LuaResult<u32> {
    let sound_type = u32::from_stack(state, 1)?;
    if sound_type > ITEM_SOUND_TYPE_CLOSE {
        return Ok(0);
    }
    let location = stack_val(state, 2);
    let Some(slot) = read_numeric_item_slot(state, location) else {
        return Ok(0);
    };
    let kit = {
        let sim = borrow_state(state)?;
        slot.item_id(&sim)
            .and_then(|item_id| sim.item_sound_kits.get(&(item_id, sound_type)).copied())
    };
    if let Some(kit) = kit {
        request_sound_kit(state, kit)?;
    }
    Ok(0)
}

#[cfg(feature = "client-wrath")]
pub(crate) fn request_named_sound(
    state: &mut LuaState,
    name: Vec<u8>,
    sound_kit_id: Option<u32>,
) -> LuaResult<u32> {
    {
        let mut sim = borrow_state_mut(state)?;
        sim.last_sound_name_requested = Some(name);
        sim.last_sound_kit_requested = None;
    }
    match sound_kit_id {
        Some(kit) => request_sound_kit(state, kit),
        None => Ok(0),
    }
}

fn request_sound_kit(state: &mut LuaState, sound_kit_id: u32) -> LuaResult<u32> {
    let mut sim = borrow_state_mut(state)?;
    sim.last_sound_kit_requested = Some(sound_kit_id);
    let _ = start_sound_kit(&mut sim, sound_kit_id, SoundChannel::Sfx, 1.0);
    Ok(0)
}

// INFERRED from the original error consumer and the existing simulator sound gates.
// INFERRED R88h221: select recovered race/sex rows; native speech gates UNKNOWN.
#[cfg(feature = "client-wowforever")]
fn play_supplied_vocal_error(state: &mut LuaState) -> LuaResult<u32> {
    let voice = u32::from_stack(state, 1)?;
    let kit = {
        let sim = borrow_state(state)?;
        let enabled = [
            "Sound_EnableAllSound",
            "Sound_EnableDialog",
            "Sound_EnableErrorSpeech",
        ]
        .iter()
        .all(|name| sim.cvars.get_bool(name));
        if !enabled {
            return Ok(0);
        }
        sim.vocal_error_sound_kits.get(&voice).copied().or_else(|| {
            let race = crate::lua_api::game_data::race_id(sim.player.race_index);
            forever_vocal_kit(voice, race as usize, sim.player.sex)
        })
    };
    match kit {
        Some(kit) => request_sound_kit(state, kit),
        None => Ok(0),
    }
}

#[cfg(feature = "client-wowforever")]
fn forever_vocal_kit(voice: u32, race: usize, sex: i32) -> Option<u32> {
    let column = match sex {
        2 => 4,
        3 => 5,
        _ => return None,
    };
    let data = include_str!("../../data/db2/wowforever-1.60.1.70707/VocalUISounds.tsv");
    for row in data.lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        if fields[1].parse::<u32>().ok() == Some(voice)
            && fields[2].parse::<usize>().ok() == Some(race)
        {
            let kit = fields[column]
                .parse::<u32>()
                .expect("valid vocal sound kit");
            return (kit != 0).then_some(kit);
        }
    }
    None
}
