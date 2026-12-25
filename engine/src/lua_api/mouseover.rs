//! The unit under the mouse, and clicks on nameplates.
//!
//! INFERRED: `UPDATE_MOUSEOVER_UNIT` comes for another unit and also when no unit is left under the
//! mouse, because nothing else makes Blizzard's unit frames take their highlight away.

use super::env::WowLuaEnv;
use super::methods::borrow_state_mut;
use super::state::SimState;
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult};

impl SimState {
    /// The nameplate at a point, in the coordinates of `Frame::layout_rect`. The host asks only
    /// where no frame takes the mouse.
    pub fn nameplate_at(&self, x: f32, y: f32) -> Option<u64> {
        #[cfg(feature = "retail-12-2-0")]
        return super::nameplates::hit_test::plate_at(self, x, y);
        #[cfg(not(feature = "retail-12-2-0"))]
        {
            let _ = (x, y);
            None
        }
    }
}

impl WowLuaEnv {
    /// The mouse is on another frame, or on none.
    pub fn set_hovered_frame(&self, frame: Option<u64>) -> crate::Result<()> {
        hover(self.lua.borrow_mut().state_mut(), frame).map_err(crate::Error::from)
    }

    /// A mouse button went down and up on a frame. Returns whether the frame is a nameplate.
    pub fn click_nameplate(&self, frame: u64) -> crate::Result<bool> {
        #[cfg(feature = "retail-12-2-0")]
        return click(self.lua.borrow_mut().state_mut(), frame).map_err(crate::Error::from);
        #[cfg(not(feature = "retail-12-2-0"))]
        {
            let _ = frame;
            Ok(false)
        }
    }
}

pub(crate) fn hover(state: &mut LuaState, frame: Option<u64>) -> LuaResult<()> {
    let previous = std::mem::replace(&mut borrow_state_mut(state)?.hovered_frame, frame);
    #[cfg(feature = "retail-12-2-0")]
    announce(state, previous, frame)?;
    #[cfg(not(feature = "retail-12-2-0"))]
    let _ = previous;
    Ok(())
}

#[cfg(feature = "retail-12-2-0")]
fn announce(state: &mut LuaState, previous: Option<u64>, frame: Option<u64>) -> LuaResult<()> {
    use super::globals::state_backed_queries::dispatch_event_now;
    use super::globals::{unit_api::frame_unit, unit_misc::existing_guid_for_unit};
    /// `Enum.WorldCursorAnchorType.Default`
    const DEFAULT_ANCHOR: f64 = 1.0;
    let (changed, on_nameplate) = {
        let sim = super::methods::borrow_state(state)?;
        let guid = |frame| existing_guid_for_unit(&sim, frame_unit(&sim, frame)?);
        let is_plate = |frame| sim.nameplates.is_plate(frame);
        (
            previous.and_then(guid) != frame.and_then(guid),
            previous.is_some_and(is_plate) || frame.is_some_and(is_plate),
        )
    };
    if changed {
        dispatch_event_now(state, "UPDATE_MOUSEOVER_UNIT", &[])?;
    }
    if changed && on_nameplate {
        let anchor = rilua::Val::Num(DEFAULT_ANCHOR);
        dispatch_event_now(state, "WORLD_CURSOR_TOOLTIP_UPDATE", &[anchor])?;
    }
    Ok(())
}

#[cfg(feature = "retail-12-2-0")]
fn click(state: &mut LuaState, frame: u64) -> LuaResult<bool> {
    use super::globals::targeting_verbs::{select_target, target_snapshot_for_guid};
    let unit = {
        let sim = super::methods::borrow_state(state)?;
        if !sim.nameplates.is_plate(frame) {
            return Ok(false);
        }
        (sim.nameplates.unit_of(frame)).and_then(|guid| target_snapshot_for_guid(&sim, guid))
    };
    if unit.is_some() {
        select_target(state, unit)?;
    }
    Ok(true)
}

/// `A_Admin.ClickNamePlate(frame)`: true, false where the nameplate does not take the mouse, or
/// nothing for other frames.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn click_from_lua(state: &mut LuaState) -> LuaResult<u32> {
    let frame = super::methods::frame_id_from_stack(state, 1)?;
    let takes_mouse = {
        let sim = super::methods::borrow_state(state)?;
        if !sim.nameplates.is_plate(frame) {
            return Ok(0);
        }
        super::nameplates::hit_test::takes_mouse(&sim, frame)
    };
    if takes_mouse {
        click(state, frame)?;
    }
    state.push(rilua::Val::Bool(takes_mouse));
    Ok(1)
}
