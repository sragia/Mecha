//! Whether a button is pushed in (`docs/specs/mouse-buttons-and-wheel.md`). A mouse button or a
//! key pushes it while it is held, `SetButtonState` pushes it and can lock it as it is.

use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

use super::buttons::button_enabled;
use super::state_textures::switch_state_texture;
use crate::lua_api::env::WowLuaEnv;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, frame_id_from_stack};
use crate::lua_api::state::SimState;
use crate::lua_bridge::FromStack;
use crate::widget::{frame_click_registration_matches, frame_is_button};

/// What `SetButtonState` or the mouse makes of an enabled button.
#[derive(Clone, Copy, Default)]
pub(super) struct Look {
    pub pushed: bool,
    pub locked: bool,
    pub secret: bool,
}

pub(super) fn write(sim: &mut SimState, id: u64, look: Look) {
    let Some(frame) = sim.widgets.get_mut_visual(id) else {
        return;
    };
    frame.button_state = u8::from(look.pushed);
    frame.button_state_locked = look.locked;
    if cfg!(feature = "retail-12-0-7") {
        // INFERRED: public overwrite clears only this input's origin.
        frame.secret_button_state = look.secret;
    }
    sim.pushed_buttons.retain(|pushed| *pushed != id);
    if look.pushed && !look.locked {
        sim.pushed_buttons.push(id);
    }
    switch_state_texture(sim, id);
}

/// Push a button in for a mouse button or a key, or let it go. A disabled button and a locked one
/// stay as they are (whoa, `CSimpleButton::OnLayerMouseDown`). Returns whether it is pushed now.
pub(crate) fn set_button_pushed(state: &LuaState, id: u64, pushed: bool) -> LuaResult<bool> {
    let mut sim = borrow_state_mut(state)?;
    let Some(frame) = sim.widgets.get(id).filter(|frame| frame_is_button(frame)) else {
        return Ok(false);
    };
    if button_enabled(frame) && !frame.button_state_locked {
        let look = Look {
            pushed,
            ..Look::default()
        };
        write(&mut sim, id, look);
    }
    Ok(sim
        .widgets
        .get(id)
        .is_some_and(|frame| frame.button_state == 1))
}

/// A hidden button is not pushed any more, unless it is locked (whoa, `CSimpleButton::OnLayerHide`).
pub(crate) fn release_hidden(sim: &mut SimState) {
    let hidden: Vec<u64> = (sim.pushed_buttons.iter().copied())
        .filter(|id| !sim.widgets.is_ancestor_visible(*id))
        .collect();
    for id in hidden {
        write(sim, id, Look::default());
    }
}

impl WowLuaEnv {
    /// A mouse button holds a visible button down, or lets it go. Returns whether it is pushed.
    pub fn push_button(&self, frame: u64, pushed: bool) -> bool {
        let visible = self.state().borrow().widgets.is_ancestor_visible(frame);
        let mut lua = self.rilua_mut();
        set_button_pushed(lua.state_mut(), frame, pushed && visible).unwrap_or(false)
    }
}

/// `A_Admin.PushButton(frame, pushed)`: what a held mouse button does to a button.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn push_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let pushed = bool::from_stack(state, 2)?;
    set_button_pushed(state, id, pushed)?;
    Ok(0)
}

/// `A_Admin.GetClickEdges(frame, button)`: whether the press of a mouse button clicks the frame,
/// and whether its release does.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn click_edges_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let button = String::from_stack(state, 2)?;
    let (down, up) = {
        let sim = borrow_state(state)?;
        let clicks = |down| {
            let frame = sim.widgets.get(id);
            frame.is_some_and(|frame| frame_click_registration_matches(frame, &button, down))
        };
        (clicks(true), clicks(false))
    };
    state.push(Val::Bool(down));
    state.push(Val::Bool(up));
    Ok(2)
}
