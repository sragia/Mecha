//! The pointer focus and the `mouseover` unit: the unit of the explicitly protected
//! frame under the pointer (`docs/specs/mouseover-unit.md`). A scan asks the vendor
//! `SecureButton_GetModifiedUnit` for the unit of the frame and keeps the answer.
//! On a nameplate it is the unit of the plate, and a click selects that unit.

use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val, runtime_error};

use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::env::WowLuaEnv;
use crate::lua_api::env_events::fire_script_handler_state;
use crate::lua_api::frame::methods::button_anchor_hierarchy::refresh_button_font;
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::globals::unit_misc::existing_guid_for_unit;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, call_function_state, frame_ref, val_to_string,
};
use crate::lua_api::script_helpers::call_error_handler_state;
use crate::lua_api::state::SimState;

/// The answer of the last scan.
#[derive(Debug, Default)]
pub(crate) struct MouseoverState {
    /// The unit token of the frame under the pointer. It can name a unit that does not exist.
    unit: Option<String>,
    /// The GUID of that unit; a change of it is a change of the mouseover unit.
    guid: Option<String>,
    /// The unit stands in the world, and the pointer is on its nameplate.
    in_world: bool,
}

impl MouseoverState {
    pub(crate) fn unit(&self) -> Option<&str> {
        self.unit.as_deref()
    }
}

impl SimState {
    /// The frame with the pointer focus, then those that its motion goes on to.
    pub fn hovered_frames(&self) -> impl Iterator<Item = u64> + '_ {
        let beneath = self.widgets.hovered_beneath.iter().copied();
        self.hovered_frame.into_iter().chain(beneath)
    }

    pub fn is_hovered(&self, id: u64) -> bool {
        self.hovered_frames().any(|hovered| hovered == id)
    }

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
    /// The pointer is on another frame, or on none. Call it before `OnLeave` and `OnEnter`,
    /// which may ask for the focus.
    /// `beneath` are the frames that its motion goes on to.
    pub fn set_hovered_frames(&self, frame: Option<u64>, beneath: Vec<u64>) -> crate::Result<()> {
        focus(self.rilua_mut().state_mut(), frame, beneath)?;
        Ok(())
    }

    /// Scan after a pointer movement. Call it after `OnLeave` and `OnEnter`.
    pub fn update_mouseover_unit(&self) -> crate::Result<()> {
        scan(self.rilua_mut().state_mut())?;
        Ok(())
    }

    /// A mouse button went down and up on a frame. Returns whether the frame is a nameplate.
    pub fn click_nameplate(&self, frame: u64) -> crate::Result<bool> {
        #[cfg(feature = "retail-12-2-0")]
        return Ok(click(self.rilua_mut().state_mut(), frame)?);
        #[cfg(not(feature = "retail-12-2-0"))]
        {
            let _ = frame;
            Ok(false)
        }
    }
}

fn focus(state: &mut LuaState, frame: Option<u64>, beneath: Vec<u64>) -> LuaResult<()> {
    let mut sim = borrow_state_mut(state)?;
    sim.hovered_frame = frame;
    sim.widgets.hovered_beneath = beneath;
    Ok(())
}

/// Put the pointer on a frame, or on none, without the scripts of a movement.
pub(crate) fn hover(state: &mut LuaState, frame: Option<u64>) -> LuaResult<()> {
    focus(state, frame, Vec::new())?;
    scan(state)
}

/// A frame that is no longer visible leaves the pointer focus at once, with
/// `OnLeave(false)`, and is no longer dragged, moved or pushed in. Call it before the `OnHide`
/// handlers. Only the next hit test gives the focus to another frame.
pub(crate) fn leave_hidden_focus(state: &mut LuaState) -> LuaResult<()> {
    let taken = {
        let mut sim = borrow_state_mut(state)?;
        super::mouse_drag::release_hidden(&mut sim);
        super::frame::methods::button_anchor_hierarchy::release_hidden_buttons(&mut sim);
        take_hidden_focus(&mut sim)
    };
    for (id, motion_scripts) in taken {
        refresh_button_font(state, id)?;
        if motion_scripts {
            fire_script_handler_state(state, id, "OnLeave", vec![Val::Bool(false)])
                .map_err(|error| runtime_error(error.to_string()))?;
        }
    }
    Ok(())
}

fn take_hidden_focus(sim: &mut SimState) -> Vec<(u64, bool)> {
    let is_hidden = |id: &u64| !sim.widgets.is_ancestor_visible(*id);
    let hidden: Vec<u64> = sim.hovered_frames().filter(is_hidden).collect();
    if hidden.is_empty() {
        return Vec::new();
    }
    sim.hovered_frame = sim.hovered_frame.filter(|id| !hidden.contains(id));
    sim.widgets
        .hovered_beneath
        .retain(|id| !hidden.contains(id));
    let motion = |id| Some((id, sim.widgets.get(id)?.allows_motion_scripts()));
    hidden.into_iter().filter_map(motion).collect()
}

/// The pointer work of a tick. The unit is read again while an explicitly protected
/// frame or a nameplate is under the pointer, and once more to clear a stored unit.
pub(crate) fn tick(state: &mut LuaState) -> LuaResult<()> {
    leave_hidden_focus(state)?;
    let needed = {
        let sim = borrow_state(state)?;
        sim.mouseover.unit.is_some() || eligible_focus(&sim).is_some() || plate_unit(&sim).is_some()
    };
    if needed {
        scan(state)?;
    }
    Ok(())
}

/// Read the unit under the pointer now and publish a change.
pub(crate) fn scan(state: &mut LuaState) -> LuaResult<()> {
    let (world_unit, focus) = {
        let sim = borrow_state(state)?;
        (plate_unit(&sim), eligible_focus(&sim))
    };
    if world_unit.is_some() {
        return publish(state, world_unit, true);
    }
    let unit = match focus {
        Some(id) => vendor_modified_unit(state, id)?,
        None => None,
    };
    // The unit under the pointer cannot be named by itself.
    let unit = unit.filter(|unit| !unit.eq_ignore_ascii_case("mouseover"));
    publish(state, unit, false)
}

/// The first visible, explicitly protected frame that the motion of the pointer reaches. `is_protected` is the
/// explicit bit, the second result of `IsProtected`.
fn eligible_focus(sim: &SimState) -> Option<u64> {
    sim.hovered_frames().find(|&id| {
        sim.widgets.is_ancestor_visible(id)
            && sim.widgets.get(id).is_some_and(|frame| frame.is_protected)
    })
}

/// The token of the unit whose nameplate is under the pointer.
fn plate_unit(sim: &SimState) -> Option<String> {
    #[cfg(feature = "retail-12-2-0")]
    return sim
        .hovered_frames()
        .find_map(|id| sim.nameplates.token_of(id));
    #[cfg(not(feature = "retail-12-2-0"))]
    {
        let _ = sim;
        None
    }
}

/// The token of the unit in the world that the pointer is on. `None` for the unit of a frame,
/// and while the events of a change still tell of the unit before.
#[cfg(feature = "retail-12-2-0")]
pub(crate) fn world_unit(sim: &SimState) -> Option<&str> {
    let unit = sim.mouseover.unit()?;
    (plate_unit(sim).as_deref() == Some(unit)).then_some(unit)
}

/// `SecureButton_GetModifiedUnit(frame)`. Without the vendor UI there is no such function.
fn vendor_modified_unit(state: &mut LuaState, id: u64) -> LuaResult<Option<String>> {
    let function = LuaApiMut::get_global_val(state, "SecureButton_GetModifiedUnit");
    if !matches!(function, Val::Function(_)) {
        return Ok(None);
    }
    let frame = frame_ref(state, id)?;
    let taints = crate::lua_api::taint::clear_active_stack_taint(state);
    let result = call_function_state(state, function, &[frame]);
    crate::lua_api::taint::restore_active_stack_taint(state, taints);
    match result {
        Ok(unit) => Ok(val_to_string(state, unit)),
        Err(error) => {
            call_error_handler_state(state, &error.to_string());
            Ok(None)
        }
    }
}

/// Send the events of a change of the unit and store the answer of a scan.
///
/// INFERRED: leaving a unit in the world also sends `UPDATE_MOUSEOVER_UNIT`, because only this
/// event takes the highlight of a nameplate away (`CompactUnitFrame_UpdateSelectionHighlight`),
/// and its tooltip has the default place (`GameTooltipDataMixin:SetWorldCursor`).
fn publish(state: &mut LuaState, unit: Option<String>, in_world: bool) -> LuaResult<()> {
    let (before, left_world, after) = {
        let sim = borrow_state(state)?;
        let after = unit
            .as_deref()
            .and_then(|unit| existing_guid_for_unit(&sim, unit));
        (sim.mouseover.guid.clone(), sim.mouseover.in_world, after)
    };
    let now = MouseoverState {
        unit,
        guid: after,
        in_world,
    };
    if before == now.guid {
        return store(state, now);
    }
    if before.is_some() {
        announce_old_unit_gone(state)?;
    }
    let found = now.guid.is_some();
    store(state, now)?;
    if found || left_world {
        dispatch_event_now(state, "UPDATE_MOUSEOVER_UNIT", &[])?;
    }
    if found && in_world {
        // `Enum.WorldCursorAnchorType.Default`
        dispatch_event_now(state, "WORLD_CURSOR_TOOLTIP_UPDATE", &[Val::Num(1.0)])?;
    }
    Ok(())
}

fn store(state: &mut LuaState, now: MouseoverState) -> LuaResult<()> {
    borrow_state_mut(state)?.mouseover = now;
    Ok(())
}

/// Retail sends the clear event while `mouseover` still is the old unit. Mists clears
/// the unit first. VERIFIED for Retail and Mists. INFERRED: PTR and Forever follow
/// Retail; Era, Anniversary and Wrath follow Mists.
fn announce_old_unit_gone(state: &mut LuaState) -> LuaResult<()> {
    match ACTIVE {
        ClientProfile::Retail | ClientProfile::Ptr | ClientProfile::WowForever => {
            // The argument is the number 0, `Enum.WorldCursorAnchorType.None`.
            dispatch_event_now(state, "WORLD_CURSOR_TOOLTIP_UPDATE", &[Val::Num(0.0)])
        }
        ClientProfile::Mists
        | ClientProfile::Era
        | ClientProfile::Anniversary
        | ClientProfile::Wrath => {
            store(state, MouseoverState::default())?;
            dispatch_event_now(state, "UPDATE_MOUSEOVER_UNIT", &[])
        }
    }
}

#[cfg(feature = "retail-12-2-0")]
fn click(state: &mut LuaState, frame: u64) -> LuaResult<bool> {
    use super::globals::targeting_verbs::{select_target, target_snapshot_for_guid};
    let unit = {
        let sim = borrow_state(state)?;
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
        let sim = borrow_state(state)?;
        if !sim.nameplates.is_plate(frame) {
            return Ok(0);
        }
        super::nameplates::hit_test::takes_mouse(&sim, frame)
    };
    if takes_mouse {
        click(state, frame)?;
    }
    state.push(Val::Bool(takes_mouse));
    Ok(1)
}
