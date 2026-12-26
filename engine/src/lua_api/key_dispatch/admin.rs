//! `A_Admin` functions that press keys.

use super::routing::{press_key, release_key, set_modifier};
use crate::key_names::Modifier;
use crate::lua_api::editbox_update::flush_scripted_input;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, create_string};
use crate::lua_api::state::ClipboardState;
use crate::lua_api::taint::{clear_active_stack_taint, restore_active_stack_taint};
use crate::lua_bridge::FromStack;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};

/// `PressKey(key[, text])` presses a key like the window does. `SHIFT-1` holds the modifier
/// as well. The key stays down until `ReleaseKey(key)`. `text` is what it types, by default
/// its own letter.
pub(crate) fn admin_press_key(state: &mut LuaState) -> LuaResult<u32> {
    let key = String::from_stack(state, 1)?;
    let text = Option::<String>::from_stack(state, 2)?;
    as_the_client(state, |state| press_key(state, &key, text.as_deref()))
}

/// `ReleaseKey(key)`.
pub(crate) fn admin_release_key(state: &mut LuaState) -> LuaResult<u32> {
    let key = String::from_stack(state, 1)?;
    as_the_client(state, |state| release_key(state, &key))
}

/// `SetClipboard([text])`: what `CTRL-V` pastes into an edit box.
pub(crate) fn admin_set_clipboard(state: &mut LuaState) -> LuaResult<u32> {
    let text = Option::<String>::from_stack(state, 1)?;
    borrow_state_mut(state)?.clipboard = ClipboardState {
        last_text: text,
        ..ClipboardState::default()
    };
    Ok(0)
}

/// `GetClipboard()`: what an edit box or `CopyToClipboard` copied last, or nil.
pub(crate) fn admin_get_clipboard(state: &mut LuaState) -> LuaResult<u32> {
    let text = borrow_state(state)?.clipboard.last_text.clone();
    let text = text.map_or(Val::Nil, |text| create_string(state, &text));
    state.push(text);
    Ok(1)
}

/// `SetShiftKeyDown([down])`: without an argument the key goes down.
pub(crate) fn admin_set_shift_key_down(state: &mut LuaState) -> LuaResult<u32> {
    set_modifier_down(state, Modifier::Shift)
}

/// `SetControlKeyDown([down])`.
pub(crate) fn admin_set_control_key_down(state: &mut LuaState) -> LuaResult<u32> {
    set_modifier_down(state, Modifier::Ctrl)
}

/// `SetAltKeyDown([down])`.
pub(crate) fn admin_set_alt_key_down(state: &mut LuaState) -> LuaResult<u32> {
    set_modifier_down(state, Modifier::Alt)
}

/// `SetMetaKeyDown([down])`.
pub(crate) fn admin_set_meta_key_down(state: &mut LuaState) -> LuaResult<u32> {
    set_modifier_down(state, Modifier::Meta)
}

fn set_modifier_down(state: &mut LuaState, modifier: Modifier) -> LuaResult<u32> {
    let down = Option::<bool>::from_stack(state, 1)?.unwrap_or(true);
    as_the_client(state, |state| set_modifier(state, modifier, down))
}

/// The client handles a key, not the addon whose code presses it: its taint stays out.
fn as_the_client(
    state: &mut LuaState,
    send: impl FnOnce(&mut LuaState) -> crate::Result<()>,
) -> LuaResult<u32> {
    let caller = clear_active_stack_taint(state);
    let result = send(state).and_then(|()| flush_scripted_input(state));
    restore_active_stack_taint(state, caller);
    match result {
        Ok(()) => Ok(0),
        Err(crate::Error::Lua(error)) => Err(error),
        Err(error) => Err(runtime_error(error.to_string())),
    }
}
