//! Drag, input movement, and clamping methods.

use crate::lua_api::frame::methods::core_state::identity::object_label;
use crate::lua_api::frame::methods::methods_helpers::{
    can_change_protected_state_for, emit_addon_action_blocked,
};
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, extract_frame_id, frame_id_from_stack, val_to_string,
};
use crate::lua_bridge::{FromStack, stack_val, table_set_rust_fn_static};
use crate::widget::AnchorPoint;
use crate::widget::clamp_geometry::{COORDINATE_ROOT, uses_retail_clamp_producers};
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaResult, Val};

pub fn register(state: &mut LuaState, mt: GcRef<Table>) -> LuaResult<()> {
    table_set_rust_fn_static(state, mt, "AbortDrag", abort_drag)?;
    table_set_rust_fn_static(state, mt, "InterceptStartDrag", intercept_start_drag)?;
    table_set_rust_fn_static(state, mt, "IsDragging", is_dragging)?;
    table_set_rust_fn_static(state, mt, "RegisterForDrag", register_for_drag)?;
    table_set_rust_fn_static(state, mt, "SetMovable", set_movable)?;
    table_set_rust_fn_static(state, mt, "IsMovable", is_movable)?;
    table_set_rust_fn_static(state, mt, "SetResizable", set_resizable)?;
    table_set_rust_fn_static(state, mt, "IsResizable", is_resizable)?;
    table_set_rust_fn_static(state, mt, "StartMoving", start_moving)?;
    table_set_rust_fn_static(state, mt, "StartSizing", start_sizing)?;
    table_set_rust_fn_static(state, mt, "StopMovingOrSizing", stop_moving_or_sizing)?;
    table_set_rust_fn_static(state, mt, "SetUserPlaced", set_user_placed)?;
    table_set_rust_fn_static(state, mt, "IsUserPlaced", is_user_placed)?;
    table_set_rust_fn_static(state, mt, "SetClampedToScreen", set_clamped_to_screen)?;
    table_set_rust_fn_static(state, mt, "IsClampedToScreen", is_clamped_to_screen)?;
    Ok(())
}

pub fn abort_drag(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let mut sim = borrow_state_mut(state)?;
    if sim.active_drag_frame == Some(id) {
        sim.set_active_drag_frame(None);
    }
    Ok(0)
}

pub fn intercept_start_drag(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let delegate_val = stack_val(state, 2);
    let delegate_id = extract_frame_id(state, delegate_val);
    let result = resolve_intercept(state, id, delegate_id)?;
    state.push(Val::Bool(result));
    Ok(1)
}

fn resolve_intercept(state: &mut LuaState, id: u64, delegate_id: Option<u64>) -> LuaResult<bool> {
    let Some(delegate_id) = delegate_id else {
        return Ok(false);
    };
    let mut sim = borrow_state_mut(state)?;
    if sim.active_drag_frame != Some(id) {
        return Ok(false);
    }
    if sim.widgets.get(delegate_id).is_none() {
        return Ok(false);
    }
    sim.set_active_drag_frame(Some(delegate_id));
    Ok(true)
}

pub fn is_dragging(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let is_dragging = borrow_state(state)?.active_drag_frame == Some(id);
    state.push(Val::Bool(is_dragging));
    Ok(1)
}

pub fn register_for_drag(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let buttons = collect_string_varargs(state, 2);
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.registered_drag_buttons.clear();
        frame.registered_drag_buttons.extend(buttons);
    }
    Ok(0)
}

fn collect_string_varargs(state: &mut LuaState, start: i32) -> Vec<String> {
    let mut out = Vec::new();
    let mut index = start;
    loop {
        let value = stack_val(state, index);
        if value == Val::Nil {
            break;
        }
        if let Some(s) = val_to_string(state, value) {
            out.push(s);
        }
        index += 1;
    }
    out
}

pub fn set_movable(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let movable = bool::from_stack(state, 2)?;
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.movable = movable;
    }
    Ok(0)
}

pub fn is_movable(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let movable = borrow_state(state)?
        .widgets
        .get(id)
        .map(|f| f.movable)
        .unwrap_or(false);
    state.push(Val::Bool(movable));
    Ok(1)
}

pub fn set_resizable(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let resizable = bool::from_stack(state, 2)?;
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.resizable = resizable;
    }
    Ok(0)
}

pub fn is_resizable(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let resizable = borrow_state(state)?
        .widgets
        .get(id)
        .map(|f| f.resizable)
        .unwrap_or(false);
    state.push(Val::Bool(resizable));
    Ok(1)
}

pub fn start_moving(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "StartMoving");
        return Ok(0);
    }
    require_allowed(state, id, "StartMoving", "Frame is not movable", |frame| {
        frame.movable
    })?;
    let mut sim = borrow_state_mut(state)?;
    if sim.moving_frame.is_some() {
        return Ok(0);
    }
    take_with_pointer(&mut sim, id);
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.is_moving = true;
    }
    sim.moving_frame = Some(id);
    Ok(0)
}

pub fn start_sizing(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "StartSizing");
        return Ok(0);
    }
    let sizing_point = val_to_string(state, stack_val(state, 2))
        .and_then(|value| AnchorPoint::from_str(&value))
        .unwrap_or(AnchorPoint::BottomRight);
    require_allowed(
        state,
        id,
        "StartSizing",
        "Frame is not resizable",
        |frame| frame.resizable,
    )?;
    let mut sim = borrow_state_mut(state)?;
    if sim.moving_frame.is_some() {
        return Ok(0);
    }
    take_with_pointer(&mut sim, id);
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.is_sizing = true;
        frame.sizing_point = sizing_point;
    }
    sim.moving_frame = Some(id);
    Ok(0)
}

/// MEASURED (12.2.0.71601, `moved.*`): from the start of a movement or a sizing the frame hangs by
/// its `TOPLEFT` on the screen's and counts as placed by the user. Where it is dropped, the nearest
/// point decides.
fn take_with_pointer(sim: &mut crate::lua_api::SimState, id: u64) {
    if !uses_retail_clamp_producers() {
        return;
    }
    anchor_movement_to_coordinate_root(sim, id, MovementAnchor::TopLeft);
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.user_placed = true;
    }
}

fn require_allowed(
    state: &LuaState,
    id: u64,
    method: &str,
    reason: &str,
    allows: impl Fn(&crate::widget::Frame) -> bool,
) -> LuaResult<()> {
    let label = {
        let sim = borrow_state(state)?;
        if sim.widgets.get(id).is_none_or(allows) {
            return Ok(());
        }
        object_label(&sim, id)
    };
    Err(crate::lua_api::taint::method_error(
        state, &label, method, reason,
    ))
}

pub fn stop_moving_or_sizing(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "StopMovingOrSizing");
        return Ok(0);
    }
    stop_following_pointer(&mut *borrow_state_mut(state)?, id);
    Ok(0)
}

/// Does nothing for a frame that does not follow the pointer.
pub(crate) fn stop_following_pointer(sim: &mut crate::lua_api::SimState, id: u64) {
    if sim.moving_frame != Some(id) {
        return;
    }
    if uses_retail_clamp_producers() && !sim.widgets.has_window_movement_context(Some(id)) {
        anchor_movement_to_coordinate_root(sim, id, MovementAnchor::Nearest);
    }
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.user_placed = true;
        frame.is_moving = false;
        frame.is_sizing = false;
    }
    sim.moving_frame = None;
}

#[derive(Clone, Copy)]
enum MovementAnchor {
    TopLeft,
    Nearest,
}

fn anchor_movement_to_coordinate_root(
    sim: &mut crate::lua_api::SimState,
    id: u64,
    anchor: MovementAnchor,
) {
    // Read layout without an eager script/rect notification. Retain its
    // position and size when replacing any opposing anchors with one point.
    let mut cache = crate::layout::LayoutCache::default();
    let layout = crate::layout::compute_frame_rect_cached(
        &sim.widgets,
        id,
        sim.screen_width,
        sim.screen_height,
        &mut cache,
    );
    reanchor_resolved_movement(sim, id, layout, anchor);
    // Also covers an accepted movement with no resolved geometry. This equal
    // request cannot repeat the suppression write on an already false frame.
    sim.widgets.request_anchor_propagation(id, false);
}

/// The point of a moved frame that is the nearest to the same point of the screen, and how far it
/// is from there. The wiki on `StopMovingOrSizing`: "anchors the point that is closest to a
/// UIParent point to that"; the client's layout files hold points such as `LEFT`.
fn nearest_screen_point(rect: crate::LayoutRect, screen: [f32; 2]) -> (AnchorPoint, f32, f32) {
    use AnchorPoint::*;
    let nearest = |start: f32, size: f32, extent: f32| {
        let distances = [start, start + (size - extent) / 2.0, start + size - extent];
        let shorter = |a: &(usize, f32), b: &(usize, f32)| a.1.abs().total_cmp(&b.1.abs());
        let nearest = distances.into_iter().enumerate().min_by(shorter);
        nearest.unwrap_or((0, start))
    };
    let (column, x) = nearest(rect.x, rect.width, screen[0]);
    let (row, y) = nearest(rect.y, rect.height, screen[1]);
    let points = [
        [TopLeft, Top, TopRight],
        [Left, Center, Right],
        [BottomLeft, Bottom, BottomRight],
    ];
    (points[row][column], x, y)
}

fn reanchor_resolved_movement(
    sim: &mut crate::lua_api::SimState,
    id: u64,
    layout: crate::layout::CachedFrameLayout,
    anchor: MovementAnchor,
) {
    let screen = [sim.screen_width, sim.screen_height];
    if layout.rect_valid
        && layout.eff_scale.is_finite()
        && layout.eff_scale > 0.0
        && let Some(frame) = sim.widgets.get_mut_for_anchor_edit(id)
    {
        let scale = layout.eff_scale;
        let (point, x, y) = match anchor {
            MovementAnchor::TopLeft => (AnchorPoint::TopLeft, layout.rect.x, layout.rect.y),
            MovementAnchor::Nearest => nearest_screen_point(layout.rect, screen),
        };
        frame.clear_all_points();
        frame.set_size(layout.rect.width / scale, layout.rect.height / scale);
        frame.set_point(point, Some(COORDINATE_ROOT), point, x / scale, -y / scale);
        sim.widgets.reindex_anchor_dependents_for_frame(id);
        sim.widgets.mark_anchor_rect_dirty(id);
    }
}

pub fn set_user_placed(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let user_placed = bool::from_stack(state, 2)?;
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.user_placed = user_placed;
    }
    Ok(0)
}

pub fn is_user_placed(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let user_placed = borrow_state(state)?
        .widgets
        .get(id)
        .map(|f| f.user_placed)
        .unwrap_or(false);
    state.push(Val::Bool(user_placed));
    Ok(1)
}

pub fn set_clamped_to_screen(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let retail = uses_retail_clamp_producers();
    let clamped = clamp_enable_argument(state, retail)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetClampedToScreen");
        return Ok(0);
    }
    if retail {
        return set_retail_clamp_enabled(state, id, clamped);
    }

    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.clamped_to_screen = clamped;
    }
    sim.widgets.mark_rect_dirty(id);
    Ok(0)
}

fn set_retail_clamp_enabled(state: &LuaState, id: u64, clamped: bool) -> LuaResult<u32> {
    let mut sim = borrow_state_mut(state)?;
    let Some(frame) = sim.widgets.get(id) else {
        return Ok(0);
    };
    if frame.effective_screen_clamp() == clamped {
        return Ok(0);
    }
    // Q4.5 identifies the Frame-carrier policy state as geometry propagation.
    // It is not suppression, enablement, combat, protection or forbidden state.
    if clamped && frame.anchor_propagation && frame.has_frame_carrier() {
        return Err(clamp_method_error(
            state,
            frame,
            "SetClampedToScreen",
            "ClampedToScreen",
            "Can't clamp restricted regions",
        ));
    }
    sim.widgets.set_screen_clamp_enabled(id, clamped);
    Ok(0)
}

pub(super) fn clamp_method_error(
    state: &LuaState,
    frame: &crate::widget::Frame,
    method: &str,
    action: &str,
    reason: &str,
) -> rilua::LuaError {
    let label = frame
        .name
        .as_deref()
        .unwrap_or_else(|| frame.widget_type.as_str());
    let reason =
        format!("Action[{action}] failed because[{reason}]: attempted from: {label}:{method}().");
    crate::lua_api::taint::method_error(state, label, method, &reason)
}

fn clamp_enable_argument(state: &LuaState, retail: bool) -> LuaResult<bool> {
    let value = if retail {
        rilua::table_security::unwrap_secret(state, stack_val(state, 2))?
    } else {
        stack_val(state, 2)
    };
    if retail && value.is_nil() {
        return Err(rilua::runtime_error(
            "Usage: self:SetClampedToScreen(clampedToScreen)",
        ));
    }
    Ok(!matches!(value, Val::Nil | Val::Bool(false)))
}

pub fn is_clamped_to_screen(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let clamped = borrow_state(state)?
        .widgets
        .get(id)
        .map(|f| f.effective_screen_clamp())
        .unwrap_or(false);
    state.push(Val::Bool(clamped));
    Ok(1)
}
