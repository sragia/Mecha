//! Anchor methods: SetPoint, GetPoint, ClearAllPoints, line endpoints, etc.

use crate::lua_api::callstack::is_called_by_host;
use crate::lua_api::frame::methods::core_state::identity::{name_and_path, object_label};
#[cfg(feature = "forbidden-aspects")]
use crate::lua_api::frame::methods::forbidden_aspects;
use crate::lua_api::frame::methods::methods_helpers::{
    can_change_protected_state_for, emit_addon_action_blocked, frame_blocks_protected_state,
};
use crate::lua_api::frame::methods::text_attribute_event::refresh_auto_text_height_after_width_change;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, create_string, frame_id_from_stack, val_to_string,
};
use crate::lua_api::warnings::queue_operation_warning_state;
use crate::lua_bridge::{FromStack, IntoStack, stack_val};
use crate::widget::clamp_geometry::{COORDINATE_ROOT, uses_retail_clamp_producers};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};

use super::shared::{
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    frame_global_or_ref, opt_f32, point_error, resolve_anchor_target_id,
    resolve_relative_point_from_val, unresolved_anchor_key_expr,
=======
    frame_global_or_ref, opt_f32, parse_anchor_point_with_compat_warning, region_label,
    required_anchor_target_id, required_region_id_by_name, resolve_relative_point_from_val,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
};
use crate::lua_api::frame::methods::methods_helpers::numeric_f32;
use crate::lua_api::secret_boundary::usage_error;
use crate::widget::AnchorPoint;

// ── Line anchor helpers ───────────────────────────────────────────────────────

fn line_parent(state: &LuaState, line_id: u64) -> LuaResult<Option<u64>> {
    let sim = borrow_state(state)?;
    Ok(sim.widgets.get(line_id).and_then(|line| line.parent_id))
}

/// INFERRED from SetPoint: the text for an unknown name.
fn line_point(state: &LuaState, line_id: u64, method: &str) -> LuaResult<AnchorPoint> {
    let Some(name) = point_name(state, stack_val(state, 2)) else {
        return Err(usage_error(state, 2));
    };
    let unknown = format!("Invalid region point {name}");
    AnchorPoint::from_str(&name).ok_or_else(|| point_error(state, line_id, method, &unknown))
}

fn parse_line_anchor_args(
    state: &mut LuaState,
    frame_id: u64,
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    point: AnchorPoint,
) -> LuaResult<(AnchorPoint, Option<u64>, f32, f32)> {
=======
    method: &str,
) -> LuaResult<(crate::widget::AnchorPoint, Option<u64>, f32, f32)> {
    let point_name = String::from_stack(state, 2)?;
    let point = parse_anchor_point_with_compat_warning(state, &point_name).ok_or_else(|| {
        runtime_error(format!(
            "Line anchor point must be a valid region point, got {point_name}"
        ))
    })?;

>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    let arg3 = stack_val(state, 3);
    let arg4 = stack_val(state, 4);
    // VERIFIED (clean-room 164): with a number there, the target is the parent.
    if let Some(x_offset) = numeric_f32(state, arg3) {
        let y_offset = numeric_f32(state, arg4).unwrap_or(0.0);
        return Ok((point, line_parent(state, frame_id)?, x_offset, y_offset));
    }

    let arg5 = stack_val(state, 5);
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let target_id = match arg3 {
        // INFERRED from SetPoint: without a region the point is on the parent.
        Val::Nil => line_parent(state, frame_id)?,
        _ => resolve_anchor_target_id(state, frame_id, arg3).map(|id| id as u64),
    };
=======
    let target_id = required_anchor_target_id(state, frame_id, arg3, method)?.map(|id| id as u64);
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    let x_offset = numeric_f32(state, arg4).unwrap_or(0.0);
    let y_offset = numeric_f32(state, arg5).unwrap_or(0.0);
    Ok((point, target_id, x_offset, y_offset))
}

fn set_line_endpoint(state: &mut LuaState, is_start: bool) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let method = line_method(is_start);
    let point = line_point(state, id, method)?;
    if names_unknown_region(state, id, stack_val(state, 3), method)? {
        return Ok(0);
    }
    let (point, target_id, x_offset, y_offset) = parse_line_anchor_args(state, id, point)?;
    ensure_line_stays_at_nameplate(state, id, is_start, target_id)?;
=======
    // VERIFIED for Retail and Mists (clean-room 184): the method text of a line has its own `()`.
    let method = if is_start {
        "SetStartPoint()"
    } else {
        "SetEndPoint()"
    };
    let (point, target_id, x_offset, y_offset) = parse_line_anchor_args(state, id, method)?;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    let anchor = crate::widget::LineAnchor {
        point,
        target_id,
        x_offset,
        y_offset,
    };
    let mut sim = borrow_state_mut(state)?;
    edit_line_ends(&mut sim, id, |frame| {
        *line_end_slot(frame, is_start) = Some(anchor);
    });
    Ok(0)
}

pub(super) fn line_end_slot(
    frame: &mut crate::widget::Frame,
    is_start: bool,
) -> &mut Option<crate::widget::LineAnchor> {
    if is_start {
        &mut frame.line_start
    } else {
        &mut frame.line_end
    }
}

/// Change the ends of the Line `id`, its dependencies and its layout. Does
/// nothing for another region.
pub(super) fn edit_line_ends(
    sim: &mut crate::lua_api::SimState,
    id: u64,
    edit: impl FnOnce(&mut crate::widget::Frame),
) {
    let old_targets = line_endpoint_targets(&sim.widgets, id);
    let Some(frame) = sim
        .widgets
        .get_mut_visual(id)
        .filter(|frame| frame.widget_type == crate::widget::WidgetType::Line)
    else {
        return;
    };
    edit(frame);
    let new_targets = line_endpoint_targets(&sim.widgets, id);
    sim.widgets
        .update_line_endpoint_dependents(id, old_targets, new_targets);
    sim.widgets.mark_rect_dirty(id);
}

fn line_endpoint_targets(widgets: &crate::widget::WidgetRegistry, id: u64) -> [Option<u64>; 2] {
    let Some(frame) = widgets.get(id) else {
        return [None, None];
    };
    [
        frame
            .line_start
            .as_ref()
            .and_then(|anchor| anchor.target_id),
        frame.line_end.as_ref().and_then(|anchor| anchor.target_id),
    ]
}

fn get_line_endpoint(state: &mut LuaState, is_start: bool) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let anchor = {
        let sim = borrow_state(state)?;
        let Some(frame) = sim.widgets.get(id) else {
            return Ok(0);
        };
        if frame.widget_type != crate::widget::WidgetType::Line {
            return Ok(0);
        }
        if is_start {
            frame.line_start.clone()
        } else {
            frame.line_end.clone()
        }
    };

    let Some(anchor) = anchor else {
        return Ok(0);
    };

    let point_val = create_string(state, anchor.point.as_str());
    let target_val = match anchor.target_id {
        Some(target_id) => frame_global_or_ref(state, target_id)?,
        None => Val::Nil,
    };
    state.push(point_val);
    state.push(target_val);
    state.push(Val::Num(anchor.x_offset as f64));
    state.push(Val::Num(anchor.y_offset as f64));
    Ok(4)
}

pub(super) fn set_start_point(state: &mut LuaState) -> LuaResult<u32> {
    set_line_endpoint(state, true)
}

pub(super) fn get_start_point(state: &mut LuaState) -> LuaResult<u32> {
    get_line_endpoint(state, true)
}

pub(super) fn set_end_point(state: &mut LuaState) -> LuaResult<u32> {
    set_line_endpoint(state, false)
}

pub(super) fn get_end_point(state: &mut LuaState) -> LuaResult<u32> {
    get_line_endpoint(state, false)
}

// ── SetPoint args parsing ─────────────────────────────────────────────────────

type ParsedSetPointArgs = (Option<usize>, crate::widget::AnchorPoint, f32, f32);

fn parse_set_point_values(
    state: &mut LuaState,
    frame_id: u64,
    point: crate::widget::AnchorPoint,
    [arg3, arg4, arg5, arg6]: [Val; 4],
) -> LuaResult<ParsedSetPointArgs> {
    if arg3 == Val::Nil {
        // The wiki: "If explicitly passed `nil`, anchors relative to the screen dimensions."
        // Blizzard's shop does so: "Intentionally not anchored to the top-level parent".
        let screen = (state.top.saturating_sub(state.base) >= 3)
            .then(screen_target)
            .flatten();
        let offsets = [arg4, arg5, arg6];
        return parse_relative_target(state, frame_id, point, offsets, (screen, None));
    }
    if let (Some(x_offset), Some(y_offset)) = (numeric_f32(state, arg3), numeric_f32(state, arg4)) {
        return Ok((None, point, x_offset, y_offset));
    }
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let relative_to = resolve_anchor_target_id(state, frame_id, arg3);
    // INFERRED: the client's usage error for a table that is no region.
    if relative_to.is_none() && matches!(arg3, Val::Table(_)) {
        return Err(usage_error(state, 3));
    }
    // A $parent-style key that fails eager resolution is kept for lazy
    // resolution: the XML loader creates <Layers> regions before child
    // <Frames>, so the referenced sibling may not exist yet.
    let pending_key = if relative_to.is_none() {
        unresolved_anchor_key_expr(state, arg3)
    } else {
        None
    };
    let target = (relative_to, pending_key);
    parse_relative_target(state, frame_id, point, [arg4, arg5, arg6], target)
}

/// The screen itself as the target of an anchor.
fn screen_target() -> Option<usize> {
    uses_retail_clamp_producers().then_some(COORDINATE_ROOT)
=======
    let relative_to = required_anchor_target_id(state, frame_id, arg3, "SetPoint")?;
    parse_relative_target(state, point, [arg4, arg5, arg6], relative_to)
}

fn parse_nil_target_offsets(
    state: &mut LuaState,
    point: crate::widget::AnchorPoint,
    [arg4, arg5, arg6]: [Val; 3],
) -> LuaResult<ParsedSetPointArgs> {
    if arg4 == Val::Nil {
        return Ok((None, point, num_opt(state, arg5), num_opt(state, arg6)));
    }
    if let Some(x_offset) = numeric_f32(state, arg4) {
        return Ok((None, point, x_offset, num_opt(state, arg5)));
    }
    let relative_point = resolve_relative_point_from_val(state, arg4, point)?;
    Ok((
        None,
        relative_point,
        num_opt(state, arg5),
        num_opt(state, arg6),
    ))
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn parse_relative_target(
    state: &mut LuaState,
    frame_id: u64,
    point: crate::widget::AnchorPoint,
    [arg4, arg5, arg6]: [Val; 3],
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    (relative_to, pending_key): (Option<usize>, Option<String>),
) -> LuaResult<ParsedSetPointArgs> {
    if numeric_f32(state, arg4).is_some() {
        let (x, y) = offsets(state, arg4, arg5);
        return Ok((relative_to, pending_key, point, x, y));
    }
    let relative_point = resolve_relative_point_from_val(state, frame_id, arg4, point)?;
    let (x, y) = offsets(state, arg5, arg6);
    Ok((relative_to, pending_key, relative_point, x, y))
=======
    relative_to: Option<usize>,
) -> LuaResult<ParsedSetPointArgs> {
    if let Some(x_offset) = numeric_f32(state, arg4) {
        return Ok((relative_to, point, x_offset, num_opt(state, arg5)));
    }
    let relative_point = resolve_relative_point_from_val(state, arg4, point)?;
    Ok((
        relative_to,
        relative_point,
        num_opt(state, arg5),
        num_opt(state, arg6),
    ))
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

/// Both offsets or none: "Requires `offsetY` to be specified" (the wiki on `offsetX`).
fn offsets(state: &LuaState, x: Val, y: Val) -> (f32, f32) {
    let both = numeric_f32(state, x).zip(numeric_f32(state, y));
    both.unwrap_or_default()
}

// ── Anchor methods ────────────────────────────────────────────────────────────

fn is_line(state: &LuaState, id: u64) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    Ok(sim
        .widgets
        .get(id)
        .is_some_and(|frame| frame.widget_type == crate::widget::WidgetType::Line))
}

/// VERIFIED (clean-room 154): a Line refuses `SetPoint`, `SetAllPoints`,
/// `GetPoint` and `GetNumPoints`.
fn refuse_line(state: &LuaState, id: u64) -> LuaResult<()> {
    if is_line(state, id)? {
        return Err(runtime_error("Wrong object type for function"));
    }
    Ok(())
}

/// ClearAllPoints()
pub(super) fn clear_all_points(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "ClearAllPoints");
        return Ok(0);
    }
    // VERIFIED (clean-room 154): on a Line it clears both ends and keeps the
    // size. The anchors of the main layout, which only XML sets, stay.
    if is_line(state, id)? {
        let mut sim = borrow_state_mut(state)?;
        edit_line_ends(&mut sim, id, |frame| {
            frame.line_start = None;
            frame.line_end = None;
        });
        return Ok(0);
    }
    let already_empty = {
        let sim = borrow_state(state)?;
        sim.widgets
            .get(id)
            .map(|f| f.anchors.is_empty())
            .unwrap_or(true)
    };
    if !already_empty || uses_retail_clamp_producers() {
        let mut sim = borrow_state_mut(state)?;
        if !already_empty {
            clear_frame_anchors(&mut sim, id);
        }
        sim.widgets.request_anchor_propagation(id, false);
    }
    if !already_empty {
        refresh_auto_text_height_after_width_change(state, id);
    }
    Ok(0)
}

fn clear_frame_anchors(sim: &mut crate::lua_api::SimState, id: u64) {
    sim.widgets.remove_all_anchor_dependents_for(id);
    if let Some(frame) = sim.widgets.get_mut_for_anchor_edit(id) {
        frame.clear_all_points();
    }
    if crate::client_profile::ACTIVE.uses_wowless_pass_geometry() {
        sim.widgets.invalidate_rect_chain(id);
    }
    sim.widgets.mark_anchor_rect_dirty(id);
}

/// ClearPoint(pointName)
pub(super) fn clear_point(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let point_name = String::from_stack(state, 2)?;
    let Some(point) = crate::widget::AnchorPoint::from_str(&point_name) else {
        return Ok(0);
    };
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "ClearPoint");
        return Ok(0);
    }
    let mut sim = borrow_state_mut(state)?;
    clear_anchor_dependency_for_point(&mut sim, id, point);
    if let Some(frame) = sim.widgets.get_mut_for_anchor_edit(id) {
        frame.anchors.retain(|a| a.point != point);
        frame
            .secret_anchor_points
            .retain(|existing| *existing != point);
    }
    finish_clear_point_retail(&mut sim, id);
    sim.widgets.mark_anchor_rect_dirty(id);
    drop(sim);
    refresh_auto_text_height_after_width_change(state, id);
    Ok(0)
}

fn clear_anchor_dependency_for_point(
    sim: &mut crate::lua_api::SimState,
    id: u64,
    point: crate::widget::AnchorPoint,
) {
    if uses_retail_clamp_producers() {
        return;
    }
    sim.widgets.release_anchor_point_dependency(id, point);
}

fn finish_clear_point_retail(sim: &mut crate::lua_api::SimState, id: u64) {
    if uses_retail_clamp_producers() {
        sim.widgets.reindex_anchor_dependents_for_frame(id);
        if sim
            .widgets
            .get(id)
            .is_some_and(|frame| frame.anchors.is_empty())
        {
            sim.widgets.request_anchor_propagation(id, false);
        }
    }
}

/// ClearPointsOffset() resets each anchor offset; native storage semantics are unknown.
pub(super) fn clear_points_offset(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "ClearPointsOffset");
        return Ok(0);
    }
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        for anchor in &mut frame.anchors {
            anchor.x_offset = 0.0;
            anchor.y_offset = 0.0;
        }
    }
    sim.widgets.mark_anchor_rect_dirty(id);
    drop(sim);
    refresh_auto_text_height_after_width_change(state, id);
    Ok(0)
}

/// AdjustPointsOffset(x, y)
pub(super) fn adjust_points_offset(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let x_offset = f64::from_stack(state, 2)? as f32;
    let y_offset = f64::from_stack(state, 3)? as f32;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "AdjustPointsOffset");
        return Ok(0);
    }
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_for_anchor_edit(id) {
        for anchor in &mut frame.anchors {
            anchor.x_offset += x_offset;
            anchor.y_offset += y_offset;
        }
    }
    sim.widgets.mark_anchor_rect_dirty(id);
    Ok(0)
}

/// GetNumPoints() -> count
pub(super) fn get_num_points(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    refuse_line(state, id)?;
    super::super::secret_origin::require_geometry_readable(state, id)?;
    let count = {
        let sim = borrow_state(state)?;
        sim.widgets.get(id).map(|f| f.anchors.len()).unwrap_or(0) as i32
    };
    count.into_stack(state)
}

/// GetPoint([index]) -> point, relativeTo, relativePoint, xOfs, yOfs
pub(super) fn get_point(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    refuse_line(state, id)?;
    super::super::secret_origin::require_measurable(state, id, "GetPoint")?;
    super::super::secret_origin::require_geometry_readable(state, id)?;
    let index = opt_f32(state, 2).map(|n| n as i32).unwrap_or(1);
    let idx = (index - 1).max(0) as usize;
    let anchor_data = extract_anchor_by_index(state, id, idx)?;
    let Some((point, relative_to_id, relative_point, x_offset, y_offset)) = anchor_data else {
        return Ok(0);
    };
    push_anchor_values(
        state,
        point,
        relative_to_id,
        relative_point,
        x_offset,
        y_offset,
    )
}

fn extract_anchor_by_index(
    state: &mut LuaState,
    id: u64,
    idx: usize,
) -> LuaResult<
    Option<(
        crate::widget::AnchorPoint,
        Option<usize>,
        crate::widget::AnchorPoint,
        f32,
        f32,
    )>,
> {
    let sim = borrow_state(state)?;
    let Some(frame) = sim.widgets.get(id) else {
        return Ok(None);
    };
    let mut sorted: Vec<_> = frame.anchors.iter().collect();
    sorted.sort_by_key(|a| a.point.sort_key());
    let Some(anchor) = sorted.get(idx) else {
        return Ok(None);
    };
    Ok(Some((
        anchor.point,
        anchor.relative_to_id,
        anchor.relative_point,
        anchor.x_offset,
        anchor.y_offset,
    )))
}

/// GetPointByName(pointName) -> point, relativeTo, relativePoint, xOfs, yOfs
pub(super) fn get_point_by_name(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    super::super::secret_origin::require_measurable(state, id, "GetPointByName")?;
    super::super::secret_origin::require_geometry_readable(state, id)?;
    let point_name = String::from_stack(state, 2)?;
    let point_upper = point_name.to_uppercase();
    let anchor_data = {
        let sim = borrow_state(state)?;
        let Some(frame) = sim.widgets.get(id) else {
            return Ok(0);
        };
        frame
            .anchors
            .iter()
            .find(|a| a.point.as_str().to_uppercase() == point_upper)
            .map(|a| {
                (
                    a.point,
                    a.relative_to_id,
                    a.relative_point,
                    a.x_offset,
                    a.y_offset,
                )
            })
    };
    let Some((point, relative_to_id, relative_point, x_offset, y_offset)) = anchor_data else {
        return Ok(0);
    };
    push_anchor_values(
        state,
        point,
        relative_to_id,
        relative_point,
        x_offset,
        y_offset,
    )
}

fn push_anchor_values(
    state: &mut LuaState,
    point: crate::widget::AnchorPoint,
    relative_to_id: Option<usize>,
    relative_point: crate::widget::AnchorPoint,
    x_offset: f32,
    y_offset: f32,
) -> LuaResult<u32> {
    let point_str = create_string(state, point.as_str());
    state.push(point_str);
    match relative_to_id.filter(|id| *id != COORDINATE_ROOT) {
        Some(rid) => {
            let rel_val = frame_global_or_ref(state, rid as u64)?;
            state.push(rel_val);
        }
        None => state.push(Val::Nil),
    }
    let rel_point_str = create_string(state, relative_point.as_str());
    state.push(rel_point_str);
    state.push(Val::Num(x_offset as f64));
    state.push(Val::Num(y_offset as f64));
    Ok(5)
}

#[derive(Clone)]
struct SetPointRequest {
    point: crate::widget::AnchorPoint,
    relative_to: Option<usize>,
    relative_point: crate::widget::AnchorPoint,
    x_offset: f32,
    y_offset: f32,
}

/// SetPoint(point [, relativeTo [, relativePoint]] [, xOfs, yOfs])
pub(super) fn set_point(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    refuse_line(state, id)?;
    set_point_for_xml(state)
}

/// `SetPoint` without the Line check: XML `<Anchors>` anchor a `<Line>` too.
pub(crate) fn set_point_for_xml(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let (arguments, secret) = decode_set_point_arguments(state)?;
    let point = set_point_anchor_from_value(state, id, arguments[0])?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetPoint");
        return Ok(0);
    }

    if names_unknown_region(state, id, arguments[1], "SetPoint")? {
        return Ok(0);
    }

    let request = set_point_request(
        state,
        id,
        point,
        [arguments[1], arguments[2], arguments[3], arguments[4]],
    )?;
    if is_protected_anchor_to_region(state, id, request.relative_to, "SetPoint")? {
        return Ok(0);
    }
    if is_set_point_unchanged(state, id, &request)? {
        update_point_secret_origin(state, id, point, secret)?;
        return Ok(0);
    }

    apply_validated_set_point(state, id, request)?;
    update_point_secret_origin(state, id, point, secret)?;
    Ok(0)
}

/// Whether the value is the name of a region that does not exist. The client then queues a
/// warning (an error report of 2 December 2026, 12.1.7): `LossOfControlFrame:SetPoint(): Couldn't
/// find region named 'PersonalGrowingResourceDisplay'`. INFERRED: the method changes nothing. XML
/// files name regions that are made later.
fn names_unknown_region(
    state: &mut LuaState,
    id: u64,
    value: Val,
    method: &str,
) -> LuaResult<bool> {
    let unknown = matches!(value, Val::Str(_))
        && numeric_f32(state, value).is_none()
        && resolve_anchor_target_id(state, id, value).is_none()
        && unresolved_anchor_key_expr(state, value).is_none()
        && !is_called_by_host(state);
    if unknown {
        let label = object_label(&*borrow_state(state)?, id);
        let name = val_to_string(state, value).unwrap_or_default();
        let warning = format!("{label}:{method}(): Couldn't find region named '{name}'");
        queue_operation_warning_state(state, warning);
    }
    Ok(unknown)
}

/// A protected frame cannot anchor to a Texture or FontString, directly or
/// through the target's anchor chain (clean-room 144, and error reports of
/// September to November 2026). The action label stays `SetPoint` for
/// `SetAllPoints`. An anchor of an XML file is left out without an error: then
/// this returns true.
fn is_protected_anchor_to_region(
    state: &LuaState,
    id: u64,
    target: Option<usize>,
    method: &str,
) -> LuaResult<bool> {
    let Some(target) = target else {
        return Ok(false);
    };
    {
        let sim = borrow_state(state)?;
        // The chain walk is the cheaper test: derive protection only for a region.
        if !sim.widgets.anchor_chain_reaches_region(target as u64)
            || !frame_blocks_protected_state(&sim.widgets, id)
        {
            return Ok(false);
        }
    }
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    if is_called_by_host(state) {
        return Ok(true);
    }
    let reason = "Cannot anchor protected frames to regions";
    Err(runtime_error(anchor_failure(state, id, method, reason)?))
}

/// The client's words for an anchor that it refuses, such as `Action[SetPoint] failed
/// because[Cannot anchor to itself]: attempted from: MiniMapTracking:SetPoint.` VERIFIED by many
/// error reports: it names the object or else its type, and Lua adds the file and line.
fn anchor_failure(state: &LuaState, id: u64, method: &str, reason: &str) -> LuaResult<String> {
    let label = object_label(&*borrow_state(state)?, id);
    Ok(format!(
        "Action[SetPoint] failed because[{reason}]: attempted from: {label}:{method}."
    ))
=======
    let object = region_label(&sim, id);
    Err(runtime_error(format!(
        "Action[SetPoint] failed because[Cannot anchor protected frames to regions]: attempted from: {object}:{method}."
    )))
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn apply_validated_set_point(
    state: &mut LuaState,
    id: u64,
    request: SetPointRequest,
) -> LuaResult<()> {
    // The screen is no object.
    if let Some(target) = request.relative_to.filter(|id| *id != COORDINATE_ROOT) {
        let target = target as u64;
        crate::c_api::unit_aura_access::ensure_script_object_accessible(state, target)?;
        #[cfg(feature = "forbidden-aspects")]
        forbidden_aspects::ensure_forbidden_aspects_already_owned(
            state,
            id,
            target,
            forbidden_aspects::INHERITANCE_LAYOUT,
        )?;
    }
    ensure_no_anchor_cycle(state, id, request.relative_to, "SetPoint")?;
    ensure_one_anchor_family(state, id, request.relative_to, Some(request.point))?;
    let mut sim = borrow_state_mut(state)?;
    apply_set_point(&mut sim, id, request)?;
    drop(sim);
    refresh_auto_text_height_after_width_change(state, id);
    Ok(())
}

fn decode_set_point_arguments(state: &LuaState) -> LuaResult<([Val; 5], bool)> {
    let mut arguments = [Val::Nil; 5];
    let mut secret = false;
    let count = state.top.saturating_sub(state.base);
    for index in 2..=count {
        let (value, wrapped) =
            super::super::secret_origin::unwrap_input(state, stack_val(state, index as i32))?;
        if let Some(argument) = arguments.get_mut(index - 2) {
            *argument = value;
        }
        secret |= wrapped;
    }
    // Original arguments remain stack roots while the decoded values are parsed.
    Ok((arguments, secret))
}

fn update_point_secret_origin(
    state: &LuaState,
    id: u64,
    point: crate::widget::AnchorPoint,
    secret: bool,
) -> LuaResult<()> {
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut(id) {
        frame
            .secret_anchor_points
            .retain(|existing| *existing != point);
        if secret {
            frame.secret_anchor_points.push(point);
        }
    }
    Ok(())
}

/// What the client prints when the point is missing, without the last parenthesis.
const SET_POINT_USAGE: &str =
    r#"Usage: ("point" [, region or nil] [, "relativePoint"] [, offsetX, offsetY]"#;

fn set_point_anchor_from_value(state: &LuaState, id: u64, value: Val) -> LuaResult<AnchorPoint> {
    let Some(name) = point_name(state, value) else {
        return Err(point_error(state, id, "SetPoint", SET_POINT_USAGE));
    };
    let unknown = format!("Invalid region point {name}");
    AnchorPoint::from_str(&name).ok_or_else(|| point_error(state, id, "SetPoint", &unknown))
}

fn point_name(state: &LuaState, value: Val) -> Option<String> {
    matches!(value, Val::Str(_) | Val::Num(_))
        .then(|| val_to_string(state, value))
        .flatten()
}

fn set_point_request(
    state: &mut LuaState,
    id: u64,
    point: crate::widget::AnchorPoint,
    arguments: [Val; 4],
) -> LuaResult<SetPointRequest> {
    let (relative_to, relative_point, x_offset, y_offset) =
        parse_set_point_values(state, id, point, arguments)?;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    // Pending keys keep relative_to_id unset: layout falls back to the parent
    // until the finalize pass resolves the key against the parent table.
    let resolved_relative_to = if pending_key.is_some() {
        None
    } else {
        match relative_to {
            Some(relative_to) => Some(relative_to),
            None => set_point_parent_id(state, id)?.or_else(screen_target),
        }
=======
    let relative_to = match relative_to {
        Some(relative_to) => Some(relative_to),
        None => set_point_parent_id(state, id)?,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    };
    Ok(SetPointRequest {
        point,
        relative_to,
        relative_point,
        x_offset,
        y_offset,
    })
}

fn set_point_parent_id(state: &mut LuaState, id: u64) -> LuaResult<Option<usize>> {
    let sim = borrow_state(state)?;
    let parent_id = sim
        .widgets
        .get(id)
        .and_then(|frame| frame.parent_id)
        .map(|parent_id| parent_id as usize);
    Ok(parent_id)
}

fn is_set_point_unchanged(
    state: &mut LuaState,
    id: u64,
    request: &SetPointRequest,
) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    let unchanged = sim
        .widgets
        .get(id)
        .and_then(|frame| {
            frame
                .anchors
                .iter()
                .find(|anchor| anchor.point == request.point)
        })
        .map(|anchor| {
            anchor.relative_to_id == request.relative_to
                && anchor.relative_point == request.relative_point
                && anchor.x_offset == request.x_offset
                && anchor.y_offset == request.y_offset
        })
        .unwrap_or(false);
    Ok(unchanged)
}

fn ensure_no_anchor_cycle(
    state: &mut LuaState,
    frame_id: u64,
    relative_to: Option<usize>,
    method_name: &str,
) -> LuaResult<()> {
    let Some(rel_id) = relative_to else {
        return Ok(());
    };
    let cycle = {
        let sim = borrow_state(state)?;
        sim.widgets.describe_anchor_cycle(frame_id, rel_id as u64)
    };
    if let Some(cycle) = cycle {
        let message = format_anchor_cycle_error(state, method_name, frame_id, &cycle)?;
        return Err(runtime_error(message));
    }
    Ok(())
}

/// VERIFIED (many error reports up to December 2026): `Action[SetPoint] failed because[SetPoint
/// would result in anchor family connection]: attempted from: ItemRackButton13:SetPoint.` Without
/// a point it is about `SetAllPoints`, which replaces all of them. XML files are left alone.
fn ensure_one_anchor_family(
    state: &LuaState,
    id: u64,
    relative_to: Option<usize>,
    point: Option<AnchorPoint>,
) -> LuaResult<()> {
    let Some(target) = relative_to.filter(|_| uses_retail_clamp_producers()) else {
        return Ok(());
    };
    let replaced = |anchor: &crate::widget::Anchor| point.is_none_or(|point| anchor.point == point);
    let connects =
        borrow_state(state)?
            .widgets
            .connects_anchor_families(id, target as u64, replaced);
    if !connects || is_called_by_host(state) {
        return Ok(());
    }
    let method = if point.is_some() {
        "SetPoint"
    } else {
        "SetAllPoints"
    };
    Err(runtime_error(anchor_failure(
        state,
        id,
        method,
        FAMILY_CONNECTION,
    )?))
}

const FAMILY_CONNECTION: &str = "SetPoint would result in anchor family connection";

/// INFERRED: a line with one end at a nameplate gets the error of `SetPoint`.
fn ensure_line_stays_at_nameplate(
    state: &LuaState,
    id: u64,
    is_start: bool,
    target: Option<u64>,
) -> LuaResult<()> {
    let leaves = {
        let sim = borrow_state(state)?;
        let [start, end] = line_endpoint_targets(&sim.widgets, id);
        let other = if is_start { end } else { start };
        target
            .zip(other)
            .is_some_and(|(target, other)| sim.widgets.line_leaves_nameplate(target, other))
    };
    if !leaves {
        return Ok(());
    }
    let method = line_method(is_start);
    Err(runtime_error(anchor_failure(
        state,
        id,
        method,
        FAMILY_CONNECTION,
    )?))
}

fn line_method(is_start: bool) -> &'static str {
    if is_start {
        "SetStartPoint"
    } else {
        "SetEndPoint"
    }
}

fn apply_set_point(
    sim: &mut crate::lua_api::SimState,
    id: u64,
    request: SetPointRequest,
) -> LuaResult<u32> {
    let modern = crate::client_profile::ACTIVE.uses_wowless_pass_geometry();
    if !modern {
        reindex_legacy_point_dependency(sim, id, &request);
    }
    if let Some(frame) = sim.widgets.get_mut_for_anchor_edit(id) {
        frame.set_point(
            request.point,
            request.relative_to,
            request.relative_point,
            request.x_offset,
            request.y_offset,
        );
    }
    if modern {
        sim.widgets.reindex_anchor_dependents_for_frame(id);
    }
    sim.widgets.mark_anchor_rect_dirty(id);
    Ok(0)
}

/// `SetPoint(point)` on the parent, for a point that a template load implies.
pub(super) fn apply_parent_point(
    sim: &mut crate::lua_api::SimState,
    id: u64,
    parent_id: u64,
    point: crate::widget::AnchorPoint,
) -> LuaResult<()> {
    let request = SetPointRequest {
        point,
        relative_to: Some(parent_id as usize),
        relative_point: point,
        x_offset: 0.0,
        y_offset: 0.0,
    };
    apply_set_point(sim, id, request).map(|_| ())
}

fn reindex_legacy_point_dependency(
    sim: &mut crate::lua_api::SimState,
    id: u64,
    request: &SetPointRequest,
) {
    sim.widgets
        .release_anchor_point_dependency(id, request.point);
    if let Some(rel_id) = request.relative_to {
        sim.widgets.add_anchor_dependent(rel_id as u64, id);
    }
}

/// SetAllPoints([relativeTo])
pub(super) fn set_all_points(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    refuse_line(state, id)?;
    set_all_points_for_xml(state)
}

/// `SetAllPoints` without the Line check, for XML `setAllPoints="true"`.
pub(crate) fn set_all_points_for_xml(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let wrath = crate::client_profile::ACTIVE == crate::client_profile::ClientProfile::Wrath;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetAllPoints");
        return Ok(0);
    }
    let arg = stack_val(state, 2);
    if !wrath && arg == Val::Bool(false) {
        return Ok(0);
    }
    if !wrath && names_unknown_region(state, id, arg, "SetAllPoints")? {
        return Ok(0);
    }
    let has_target_arg = state.top.saturating_sub(state.base) >= 2;
    let relative_to_id = if wrath {
        resolve_wrath_all_points_target(state, id, arg, has_target_arg)?
    } else {
        resolve_set_all_points_target(state, id, arg, has_target_arg)?
    };
    if is_protected_anchor_to_region(state, id, relative_to_id, "SetAllPoints")? {
        return Ok(0);
    }
    ensure_no_anchor_cycle(state, id, relative_to_id, "SetAllPoints")?;
    ensure_one_anchor_family(state, id, relative_to_id, None)?;
    let mut sim = borrow_state_mut(state)?;
    apply_set_all_points(&mut sim, id, relative_to_id);
    drop(sim);
    refresh_auto_text_height_after_width_change(state, id);
    Ok(0)
}

pub(super) fn apply_set_all_points(
    sim: &mut crate::lua_api::SimState,
    id: u64,
    relative_to_id: Option<usize>,
) {
    if !uses_retail_clamp_producers() {
        sim.widgets.remove_all_anchor_dependents_for(id);
        if let Some(rel_id) = relative_to_id {
            sim.widgets.add_anchor_dependent(rel_id as u64, id);
        }
    }
    if let Some(frame) = sim.widgets.get_mut_for_anchor_edit(id) {
        anchor_frame_to_all_corners(frame, relative_to_id);
    }
    if uses_retail_clamp_producers() {
        sim.widgets.reindex_anchor_dependents_for_frame(id);
    }
    sim.widgets.mark_anchor_rect_dirty(id);
}

fn resolve_wrath_all_points_target(
    state: &mut LuaState,
    id: u64,
    arg: Val,
    supplied: bool,
) -> LuaResult<Option<usize>> {
    match arg {
        Val::Nil if supplied => wrath_root_id(state).map(Some),
        Val::Str(_) | Val::Num(_) => {
            let name =
                crate::lua_api::wrath_arguments::convert_string(state, arg)?.unwrap_or_default();
            required_region_id_by_name(state, id, &name, "SetAllPoints").map(Some)
        }
        Val::Table(_) => resolve_wrath_all_points_identity(state, arg).map(Some),
        _ => set_point_parent_id(state, id),
    }
}

fn wrath_root_id(state: &LuaState) -> LuaResult<usize> {
    borrow_state(state)?
        .widgets
        .get_id_by_name("UIParent")
        .map(|root| root as usize)
        .ok_or_else(|| runtime_error("SetAllPoints: UIParent does not exist"))
}

fn resolve_wrath_all_points_identity(state: &LuaState, arg: Val) -> LuaResult<usize> {
    let identity = crate::lua_api::methods::extract_frame_slot_zero_id(state, arg);
    let sim = borrow_state(state)?;
    identity
        .filter(|target| sim.widgets.get(*target).is_some())
        .map(|target| target as usize)
        .ok_or_else(|| runtime_error("SetAllPoints: invalid region identity"))
}

fn resolve_set_all_points_target(
    state: &mut LuaState,
    id: u64,
    arg: Val,
    has_target_arg: bool,
) -> LuaResult<Option<usize>> {
    if has_target_arg && matches!(arg, Val::Nil) {
        return Ok(screen_target());
    }
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    if let Some(target) = resolve_anchor_target_id(state, id, arg) {
        return Ok(Some(target));
    }
    let sim = borrow_state(state)?;
    Ok(sim
        .widgets
        .get(id)
        .and_then(|f| f.parent_id)
        .map(|p| p as usize)
        .or_else(screen_target))
=======
    match required_anchor_target_id(state, id, arg, "SetAllPoints")? {
        Some(target) => Ok(Some(target)),
        None => set_point_parent_id(state, id),
    }
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn anchor_frame_to_all_corners(frame: &mut crate::widget::Frame, relative_to_id: Option<usize>) {
    frame.clear_all_points();
    for corner in [
        crate::widget::AnchorPoint::TopLeft,
        crate::widget::AnchorPoint::BottomRight,
    ] {
        frame.set_point(corner, relative_to_id, corner, 0.0, 0.0);
    }
}

fn format_anchor_cycle_error(
    state: &mut LuaState,
    method_name: &str,
    frame_id: u64,
    cycle: &crate::widget::AnchorCyclePath,
) -> LuaResult<String> {
    if cycle.relative_to_id == frame_id {
        return anchor_failure(state, frame_id, method_name, "Cannot anchor to itself");
    }

    let relative = name_and_path(state, cycle.relative_to_id)?;
    let dependent = name_and_path(state, cycle.dependent_id)?;
    let reason = "Cannot anchor to a region dependent on it";
    let mut message = anchor_failure(state, frame_id, method_name, reason)?;
    message.push_str(&format!(
        "\nRelative: [{relative}]\nDependent: [{dependent}]"
    ));

    if !cycle.dependent_ancestors.is_empty() {
        message.push_str("\nDependent ancestors:");
        for ancestor_id in &cycle.dependent_ancestors {
            message.push_str("\n[");
            message.push_str(&name_and_path(state, *ancestor_id)?);
            message.push(']');
        }
    }

    Ok(message)
}
