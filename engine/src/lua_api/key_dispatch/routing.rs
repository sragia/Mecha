//! The way of a key: the focused edit box, then the frames that listen to the keyboard, the
//! top one first, then the key bindings. The first that takes the key ends its way.
//!
//! INFERRED from the UI of 12.2 (`BaseHouseEditorModeMixin:BaseOnKeyDown`): a key script says
//! with a boolean whether the key goes on, without one `SetPropagateKeyboardInput` does. Only
//! the frame that took the press of a key gets its release.

use super::{edit_box, normalized_key_name};
use crate::Result;
use crate::key_names::{KeyChord, Modifier};
use crate::lua_api::SimState;
use crate::lua_api::editbox_update;
use crate::lua_api::env_events::run_script_handler_state;
use crate::lua_api::frame::methods::forbidden_aspects::input_propagation_forced;
use crate::lua_api::globals::keybindings;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_api::script_helpers::{fire_named_event_state, get_scripts_for_dispatch};
use crate::lua_api::sim_substates::HeldKey;
use crate::widget::WidgetType;
use rilua::Val;
use rilua::vm::state::LuaState;

/// The scripts of a frame that listens to the keyboard.
const KEY_SCRIPTS: [&str; 3] = ["OnKeyDown", "OnKeyUp", "OnChar"];

/// Press a key, see `WowLuaEnv::send_key_down`.
pub(super) fn press_key(state: &mut LuaState, key: &str, text: Option<&str>) -> Result<()> {
    let mut chord = KeyChord::parse(&normalized_key_name(key));
    if let Some(modifier) = Modifier::from_key(&chord.key) {
        return set_modifier(state, modifier, true);
    }
    editbox_update::flush_state(state)?;
    release(state, &chord.key)?;
    let mut held = HeldKey::default();
    for modifier in chord.modifiers.held() {
        if !borrow_state(state)?.modifier_keys.is_held(modifier) {
            set_modifier(state, modifier, true)?;
            held.modifiers.push(modifier);
        }
    }
    chord.modifiers = borrow_state(state)?.modifier_keys;
    hold(state, &chord.key, HeldKey::default())?;
    let result = send_down(state, &chord, text, &mut held);
    hold(state, &chord.key, held)?;
    result
}

/// Let go of a key, see `WowLuaEnv::send_key_up`.
pub(super) fn release_key(state: &mut LuaState, key: &str) -> Result<()> {
    let chord = KeyChord::parse(&normalized_key_name(key));
    match Modifier::from_key(&chord.key) {
        Some(modifier) => set_modifier(state, modifier, false),
        None => release(state, &chord.key),
    }
}

/// Let go of all keys that are down, see `WowLuaEnv::release_keys`.
pub(super) fn release_keys(state: &mut LuaState) -> Result<()> {
    let mut keys: Vec<_> = {
        let sim = borrow_state(state)?;
        sim.keybindings.held_keys.keys().cloned().collect()
    };
    keys.sort_unstable();
    keys.iter().try_for_each(|key| release_key(state, key))
}

/// Repeat a held key, see `WowLuaEnv::send_key_repeat`.
pub(super) fn repeat_key(state: &mut LuaState, key: &str, text: Option<&str>) -> Result<()> {
    editbox_update::flush_state(state)?;
    let mut chord = KeyChord::parse(&normalized_key_name(key));
    let edit_box = {
        let sim = borrow_state(state)?;
        chord.modifiers = sim.modifier_keys;
        let held = sim.keybindings.held_keys.get(&chord.key);
        // A key that went down while the window was elsewhere has no receiver yet.
        focused_edit_box(&sim)
            .filter(|edit_box| held.is_none_or(|held| held.receiver == Some(*edit_box)))
    };
    let Some(edit_box) = edit_box else {
        return Ok(());
    };
    let text = edit_box::typed_text(&chord, text);
    edit_box::edit(state, edit_box, &chord, text.as_deref())
}

/// Press or let go of a modifier key. Nothing happens if it is in that state already.
pub(super) fn set_modifier(state: &mut LuaState, modifier: Modifier, held: bool) -> Result<()> {
    let key = modifier.key();
    {
        let mut sim = borrow_state_mut(state)?;
        if sim.modifier_keys.is_held(modifier) == held {
            return Ok(());
        }
        sim.modifier_keys.set(modifier, held);
    }
    let down = Val::Num(f64::from(u8::from(held)));
    let arguments = [create_string(state, key), down];
    fire_named_event_state(state, "MODIFIER_STATE_CHANGED", &arguments);
    if !held {
        return release(state, key);
    }
    let chord = KeyChord {
        modifiers: borrow_state(state)?.modifier_keys,
        key: key.to_string(),
    };
    let receiver = offer(state, &chord, None)?;
    let held = HeldKey {
        receiver,
        ..HeldKey::default()
    };
    hold(state, key, held)
}

fn hold(state: &LuaState, key: &str, held: HeldKey) -> Result<()> {
    let keys = &mut borrow_state_mut(state)?.keybindings.held_keys;
    keys.insert(key.to_string(), held);
    Ok(())
}

/// Send a key down its way. `held` gets what the release has to undo.
fn send_down(
    state: &mut LuaState,
    chord: &KeyChord,
    text: Option<&str>,
    held: &mut HeldKey,
) -> Result<()> {
    if keybindings::press_simulator_key(state, chord)? {
        return Ok(());
    }
    // Who listens to the keyboard hears nothing of the mouse.
    if !chord.is_mouse() {
        held.receiver = offer(state, chord, text)?;
    }
    if held.receiver.is_none() {
        held.binding = keybindings::press_chord(state, chord)?;
    }
    Ok(())
}

/// Offer a key to those who listen to the keyboard. Gives the one that took it.
fn offer(state: &mut LuaState, chord: &KeyChord, text: Option<&str>) -> Result<Option<u64>> {
    let text = edit_box::typed_text(chord, text);
    let edit_box = focused_edit_box(&*borrow_state(state)?);
    if let Some(edit_box) = edit_box
        && edit_box::wants(state, edit_box, chord)?
    {
        let goes_on = key_down(state, edit_box, &chord.key)?;
        editbox_update::flush_during_input(state)?;
        edit_box::type_key(state, edit_box, chord, text.as_deref())?;
        if !goes_on || edit_box::keeps(chord) {
            return Ok(Some(edit_box));
        }
    }
    for frame in listening_frames(state)? {
        // The script of a frame above may have hidden this one.
        if !listens(&*borrow_state(state)?, frame) {
            continue;
        }
        let goes_on = key_down(state, frame, &chord.key)?;
        for letter in text.iter().flat_map(|text| text.chars()) {
            run_key_script(state, frame, "OnChar", &letter.to_string())?;
        }
        if !goes_on {
            return Ok(Some(frame));
        }
    }
    Ok(None)
}

/// Let go of a held key: the frame that took it, its binding, the modifiers pressed with it.
fn release(state: &mut LuaState, key: &str) -> Result<()> {
    let held = borrow_state_mut(state)?.keybindings.held_keys.remove(key);
    let Some(held) = held else {
        return Ok(());
    };
    if let Some(frame) = held.receiver
        && listens(&*borrow_state(state)?, frame)
    {
        run_key_script(state, frame, "OnKeyUp", key)?;
    }
    if let Some(binding) = &held.binding {
        keybindings::release(state, binding)?;
    }
    for modifier in held.modifiers {
        set_modifier(state, modifier, false)?;
    }
    Ok(())
}

pub(super) fn focused_edit_box(sim: &SimState) -> Option<u64> {
    let id = sim.focused_frame_id?;
    let is_edit_box = sim.widgets.get(id)?.widget_type == WidgetType::EditBox;
    (is_edit_box && sim.widgets.is_ancestor_visible(id)).then_some(id)
}

/// An edit box needs the focus, not `EnableKeyboard`.
fn listens(sim: &SimState, id: u64) -> bool {
    let frame = sim.widgets.get(id);
    let enabled = frame
        .is_some_and(|frame| frame.keyboard_enabled || frame.widget_type == WidgetType::EditBox);
    enabled && sim.widgets.is_ancestor_visible(id)
}

/// The frames that listen to the keyboard, the top one first. One without a key script does
/// not stop a key: `CalendarFrame` and `StaticPopupBaseTemplate` only enable the keyboard.
fn listening_frames(state: &mut LuaState) -> Result<Vec<u64>> {
    let mut frames: Vec<_> = {
        let sim = borrow_state(state)?;
        let frames = sim
            .widgets
            .iter_ids()
            .filter_map(|id| Some((id, sim.widgets.get(id)?)));
        frames
            .filter(|(_, frame)| frame.keyboard_enabled)
            .filter(|(id, frame)| frame.widget_type != WidgetType::EditBox && listens(&sim, *id))
            .map(|(id, frame)| (frame.frame_strata, frame.frame_level, frame.raise_order, id))
            .collect()
    };
    frames.sort_unstable_by(|a, b| b.cmp(a));
    let mut frames: Vec<_> = frames.into_iter().map(|(.., id)| id).collect();
    frames.retain(|id| {
        let mut scripts = KEY_SCRIPTS.iter();
        scripts.any(|script| !get_scripts_for_dispatch(state, *id, script).is_empty())
    });
    Ok(frames)
}

/// Tell a frame about a key that goes down. True: the key goes on.
fn key_down(state: &mut LuaState, frame: u64, key: &str) -> Result<bool> {
    let answer = run_key_script(state, frame, "OnKeyDown", key)?;
    if input_propagation_forced(state, frame)? {
        return Ok(true);
    }
    if let Some(Val::Bool(goes_on)) = answer {
        return Ok(goes_on);
    }
    let sim = borrow_state(state)?;
    let frame = sim.widgets.get(frame);
    Ok(frame.is_some_and(|frame| frame.propagate_keyboard_input))
}

fn run_key_script(
    state: &mut LuaState,
    frame: u64,
    script: &str,
    key: &str,
) -> Result<Option<Val>> {
    let key = create_string(state, key);
    run_script_handler_state(state, frame, script, vec![key])
}
