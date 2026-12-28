//! Slider, CheckButton, shared value (Slider+StatusBar), and ScrollFrame methods.

use super::shared::{opt_string, val_to_bool, val_to_f64};
use super::{scroll_range, statusbar};
use crate::lua_api::frame::methods::methods_helpers::{
    can_change_protected_state_for, emit_addon_action_blocked,
};
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, extract_frame_id, frame_id_from_stack, frame_ref,
};
use crate::lua_api::script_helpers::{
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    ScriptSource, get_scripts_for_dispatch, run_script_entry, run_script_entry_from,
    run_script_state,
=======
    ScriptSource, call_error_handler_state, for_each_dispatch_script, get_scripts_for_dispatch,
    protected_lua_pcall_state, run_script_entry, run_script_entry_from,
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
};
use crate::lua_bridge::{IntoStack, stack_val, table_set_rust_fn, table_set_rust_fn_static};
use crate::widget::WidgetType;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaResult, Val};

mod checkbutton;
mod colorselect;
mod scroll_controller;
mod thumb_texture;
pub(crate) use thumb_texture::ensure_named_child_texture;

pub(super) use colorselect::COLORSELECT_TEXTURE_METHODS;

pub(super) const THUMB_TEXTURE_METHODS: &[(&str, rilua::vm::closure::RustFn)] = &[
    ("SetThumbTexture", thumb_texture::set_thumb_texture),
    ("GetThumbTexture", thumb_texture::get_thumb_texture),
];
pub(super) use checkbutton::register_checkbutton;
pub(super) use checkbutton::toggle_checkbutton_for_click;
pub(super) use colorselect::register_colorselect;

// ---------------------------------------------------------------------------
// Slider
// ---------------------------------------------------------------------------

pub(super) fn set_value_step(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let step = val_to_f64(stack_val(state, 2));
    let changed = {
        let mut sim = borrow_state_mut(state)?;
        let value = sim.widgets.get_mut_visual(id).map(|f| {
            f.slider_step = step;
            (f.widget_type, f.slider_value)
        });
        match value {
            Some((WidgetType::Slider, value)) => apply_slider_value(&mut sim, id, value, true),
            _ => None,
        }
    };
    if let Some(value) = changed {
        fire_value_changed(state, id, value, Some(false), ScriptSource::Stored)?;
    }
    Ok(0)
}

pub(super) fn get_value_step(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim.widgets.get(id).map(|f| f.slider_step).unwrap_or(1.0);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_orientation(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let orientation = opt_string(state, 2)
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| "HORIZONTAL".to_string());
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.slider_orientation = orientation;
    }
    match sim.widgets.get(id).map(|f| f.widget_type) {
        Some(WidgetType::Slider) => sim.widgets.mark_rect_dirty(id),
        Some(WidgetType::StatusBar) => statusbar::fill_changed(&mut sim, id),
        _ => {}
    }
    Ok(0)
}

pub(super) fn get_orientation(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let orientation = {
        let sim = borrow_state(state)?;
        sim.widgets
            .get(id)
            .map(|f| f.slider_orientation.clone())
            .unwrap_or_else(|| "HORIZONTAL".to_string())
    };
    let val = crate::lua_api::methods::create_string(state, &orientation);
    val.into_stack(state)
}

pub(super) fn set_obey_step_on_drag(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let obey = val_to_bool(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.slider_obey_step_on_drag = obey;
    }
    Ok(0)
}

pub(super) fn get_obey_step_on_drag(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.slider_obey_step_on_drag)
        .unwrap_or(false);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_steps_per_page(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let steps = val_to_f64(stack_val(state, 2)) as i32;
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.slider_steps_per_page = steps;
    }
    Ok(0)
}

pub(super) fn get_steps_per_page(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.slider_steps_per_page)
        .unwrap_or(1);
    drop(sim);
    (v as f64).into_stack(state)
}

pub(super) fn is_dragging_thumb(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim.active_slider_thumb_drag_frame == Some(id);
    drop(sim);
    v.into_stack(state)
}

// ---------------------------------------------------------------------------
// Shared value (Slider + StatusBar)
// ---------------------------------------------------------------------------

/// Choose the nearest minimum-relative step or maximum endpoint, tying upward.
fn quantize_slider_value(value: f64, min: f64, max: f64, step: f64) -> f64 {
    let clamped = value.clamp(min, max);
    if !supports_slider_lattice(value, min, max, step) {
        return clamped;
    }
    if clamped == min || clamped == max {
        return clamped;
    }
    // Reconstruct both lattice points from their integer step index. Subtracting
    // a floating remainder then adding step drifts even an exact zero off-grid.
    let lower_index = ((clamped - min) / step).floor();
    let lower = (min + lower_index * step).clamp(min, max);
    let upper = (min + (lower_index + 1.0) * step).clamp(min, max);
    if (clamped - lower).abs() < (upper - clamped).abs() {
        lower
    } else {
        upper
    }
}

/// Limit lattice arithmetic to finite inputs and representable range spans.
fn supports_slider_lattice(value: f64, min: f64, max: f64, step: f64) -> bool {
    let finite_inputs = [value, min, max, step].into_iter().all(f64::is_finite);
    if !finite_inputs || step <= 0.0 {
        return false;
    }
    let span_overflows = min < 0.0 && max > f64::MAX + min;
    !span_overflows
}

/// Apply a Slider assignment, returning its effective value only when changed.
fn apply_slider_value(
    sim: &mut crate::lua_api::SimState,
    id: u64,
    value: f64,
    obey_step: bool,
) -> Option<f64> {
    let f = sim.widgets.get(id)?;
    let step = if obey_step { f.slider_step } else { 0.0 };
    let clamped = quantize_slider_value(value, f.slider_min, f.slider_max, step);
    if clamped == f.slider_value {
        return None;
    }
    sim.widgets.get_mut_visual(id).unwrap().slider_value = clamped;
    sim.widgets.mark_rect_dirty(id);
    Some(clamped)
}

pub fn set_slider_value_from_drag(state: &mut LuaState, id: u64, value: f64) -> LuaResult<()> {
    let changed = {
        let mut sim = borrow_state_mut(state)?;
        let Some(slider) = sim.widgets.get(id) else {
            return Ok(());
        };
        let obey_step = slider.slider_obey_step_on_drag;
        apply_slider_value(&mut sim, id, value, obey_step)
    };
    if let Some(value) = changed {
        fire_value_changed(state, id, value, Some(true), ScriptSource::Stored)?;
    }
    Ok(())
}

pub(super) fn shared_set_value(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let value = val_to_f64(stack_val(state, 2));
    let wtype = borrow_state(state)?.widgets.get(id).map(|f| f.widget_type);
    match wtype {
        Some(WidgetType::Slider) => {
            let clamped = {
                let mut sim = borrow_state_mut(state)?;
                apply_slider_value(&mut sim, id, value, true)
            };
            if let Some(value) = clamped {
                let treat_as_mouse_event = val_to_bool(stack_val(state, 3));
                fire_value_changed(
                    state,
                    id,
                    value,
                    Some(treat_as_mouse_event),
                    ScriptSource::CallerOrStored,
                )?;
            }
        }
        Some(WidgetType::StatusBar) => {
            let smooth = statusbar::is_smooth(state, 3);
            let changed = statusbar::set_value(&mut *borrow_state_mut(state)?, id, value, smooth);
            if let Some(value) = changed {
                fire_value_changed(state, id, value, None, ScriptSource::Stored)?;
            }
        }
        _ => {}
    }
    Ok(0)
}

/// A secret bar value reaches the script handler as a secret.
fn script_value(state: &mut LuaState, id: u64, value: f64) -> LuaResult<Val> {
    #[cfg(feature = "retail-12-2-0")]
    if crate::lua_api::secret_boundary::has_secret_bar_value(state, id)? {
        return Ok(rilua::table_security::wrap_host_secret_number(state, value));
    }
    #[cfg(not(feature = "retail-12-2-0"))]
    let _ = (state, id);
    Ok(Val::Num(value))
}

fn fire_value_changed(
    state: &mut LuaState,
    id: u64,
    value: f64,
    treat_as_mouse_event: Option<bool>,
    source: ScriptSource,
) -> LuaResult<()> {
    let handlers = get_scripts_for_dispatch(state, id, "OnValueChanged");
    if handlers.is_empty() {
        return Ok(());
    }
    let frame = frame_ref(state, id)?;
    let args = [
        frame,
        script_value(state, id, value)?,
        Val::Bool(treat_as_mouse_event.unwrap_or(false)),
    ];
    let arg_count = if treat_as_mouse_event.is_some() { 3 } else { 2 };
    let args = &args[..arg_count];
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    for handler in handlers {
        run_script_entry_from(state, source, &handler, |state, handler| {
            run_script_state(state, handler, args);
        });
    }
    Ok(())
=======
    for_each_dispatch_script(state, &handlers, args, |state, handler| {
        if let Err(error_msg) =
            run_script_entry_from(state, source, handler, args, protected_lua_pcall_state)
        {
            call_error_handler_state(state, &error_msg);
        }
        Ok(())
    })
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

pub(super) fn shared_get_value(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    crate::lua_api::frame::methods::secret_origin::require_timing_readable(state, id)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| match f.widget_type {
            WidgetType::Slider => f.slider_value,
            WidgetType::StatusBar => f.statusbar_value,
            _ => 0.0,
        })
        .unwrap_or(0.0);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn shared_set_min_max_values(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let min = val_to_f64(stack_val(state, 2));
    let max = val_to_f64(stack_val(state, 3));
    let smooth = statusbar::is_smooth(state, 4);
    if let Some(value) = commit_widget_range(state, id, min, max, smooth)? {
        fire_slider_range_changed(state, id, min, max)?;
        let changed = {
            let mut sim = borrow_state_mut(state)?;
            apply_slider_value(&mut sim, id, value, true)
        };
        if let Some(value) = changed {
            fire_value_changed(state, id, value, Some(false), ScriptSource::Stored)?;
        }
    }
    Ok(0)
}

fn commit_widget_range(
    state: &mut LuaState,
    id: u64,
    min: f64,
    max: f64,
    smooth: bool,
) -> LuaResult<Option<f64>> {
    let mut sim = borrow_state_mut(state)?;
    let Some(frame) = sim.widgets.get(id) else {
        return Ok(None);
    };
    let widget_type = frame.widget_type;
    let min = checked_range_minimum(widget_type, min, max)?;
    let old_slider_value = if widget_type == WidgetType::Slider {
        if frame.slider_min == min && frame.slider_max == max {
            return Ok(None);
        }
        Some(frame.slider_value)
    } else {
        None
    };
    match widget_type {
        WidgetType::Slider => {
            if let Some(frame) = sim.widgets.get_mut_visual(id) {
                frame.slider_min = min;
                frame.slider_max = max;
            }
            sim.widgets.mark_rect_dirty(id);
        }
        WidgetType::StatusBar => statusbar::set_range(&mut sim, id, (min, max), smooth),
        _ => {}
    }
    Ok(old_slider_value)
}

fn fire_slider_range_changed(state: &mut LuaState, id: u64, min: f64, max: f64) -> LuaResult<()> {
    let handlers = get_scripts_for_dispatch(state, id, "OnMinMaxChanged");
    if handlers.is_empty() {
        return Ok(());
    }
    let frame = frame_ref(state, id)?;
    let args = [frame, Val::Num(min), Val::Num(max)];
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    for handler in handlers {
        run_script_entry(state, &handler, |state, handler| {
            run_script_state(state, handler, &args);
        });
    }
    Ok(())
=======
    for_each_dispatch_script(state, &handlers, &args, |state, handler| {
        if let Err(error_msg) = run_script_entry(state, handler, &args, protected_lua_pcall_state) {
            call_error_handler_state(state, &error_msg);
        }
        Ok(())
    })
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn checked_range_minimum(widget_type: WidgetType, min: f64, max: f64) -> LuaResult<f64> {
    if !matches!(widget_type, WidgetType::Slider | WidgetType::StatusBar) {
        return Ok(min);
    }
    if min.is_nan() || max.is_nan() {
        return Err(rilua::runtime_error(
            "SetMinMaxValues bounds must not be NaN",
        ));
    }
    if widget_type == WidgetType::Slider && min > max {
        return Err(rilua::runtime_error(
            "SetMinMaxValues minimum exceeds maximum",
        ));
    }
    Ok(min.min(max))
}

pub(super) fn shared_get_min_max_values(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    crate::lua_api::frame::methods::secret_origin::require_timing_readable(state, id)?;
    let sim = borrow_state(state)?;
    let (min, max) = sim
        .widgets
        .get(id)
        .map(|f| match f.widget_type {
            WidgetType::Slider => (f.slider_min, f.slider_max),
            WidgetType::StatusBar => (f.statusbar_min, f.statusbar_max),
            _ => (0.0, 1.0),
        })
        .unwrap_or((0.0, 1.0));
    drop(sim);
    (min, max).into_stack(state)
}

// ---------------------------------------------------------------------------
// ScrollFrame
// ---------------------------------------------------------------------------

pub(super) fn fire_scroll_frame_event(
    state: &mut LuaState,
    frame_id: u64,
    handler_name: &str,
    args: &[Val],
) -> LuaResult<()> {
    let handlers = get_scripts_for_dispatch(state, frame_id, handler_name);
    if handlers.is_empty() {
        return Ok(());
    }
    let mut call_args = Vec::with_capacity(args.len() + 1);
    call_args.push(frame_ref(state, frame_id)?);
    call_args.extend_from_slice(args);
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    run_script_state(state, function, &call_args);
    Ok(())
=======
    for_each_dispatch_script(state, &handlers, &call_args, |state, handler| {
        let result = run_script_entry(state, handler, &call_args, protected_lua_pcall_state);
        if let Err(error_msg) = result {
            call_error_handler_state(state, &error_msg);
        }
        Ok(())
    })
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

pub(super) fn get_horizontal_scroll(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let (offset, secret) = {
        let sim = borrow_state(state)?;
        let frame = sim.widgets.get(id);
        let offset = frame.map(|frame| frame.scroll_horizontal).unwrap_or(0.0);
        let secret = cfg!(feature = "retail-12-0-7")
            && frame.is_some_and(|frame| {
                frame.secret_scroll_horizontal || frame.secret_scroll_vertical
            });
        (offset, secret)
    };
    let value = if secret {
        rilua::table_security::wrap_host_secret_number(state, offset)
    } else {
        Val::Num(offset)
    };
    state.push(value);
    Ok(1)
}

pub(super) fn set_horizontal_scroll(state: &mut LuaState) -> LuaResult<u32> {
    let secret =
        crate::lua_api::frame::methods::secret_origin::authenticate_retail_arguments(state)?;
    let id = frame_id_from_stack(state, 1)?;
    let offset = val_to_f64(stack_val(state, 2));
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetHorizontalScroll");
        return Ok(0);
    }
    let mut sim = borrow_state_mut(state)?;
    if cfg!(feature = "retail-12-0-7") {
        if let Some(frame) = sim.widgets.get_mut(id) {
            // INFERRED: public overwrite clears only this axis's origin.
            frame.secret_scroll_horizontal = secret;
        }
    }
    if sim
        .widgets
        .get(id)
        .is_some_and(|frame| frame.scroll_horizontal == offset)
    {
        return Ok(0);
    }
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.scroll_horizontal = offset;
    }
    crate::lua_api::frame::methods::widget_scroll::place_scroll_child(&mut sim, id);
    drop(sim);
    fire_scroll_frame_event(state, id, "OnHorizontalScroll", &[Val::Num(offset)])?;
    Ok(0)
}

pub(super) fn get_vertical_scroll(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let (offset, secret) = {
        let sim = borrow_state(state)?;
        let frame = sim.widgets.get(id);
        let offset = frame.map(|frame| frame.scroll_vertical).unwrap_or(0.0);
        let secret = cfg!(feature = "retail-12-0-7")
            && frame.is_some_and(|frame| {
                frame.secret_scroll_horizontal || frame.secret_scroll_vertical
            });
        (offset, secret)
    };
    let value = if secret {
        rilua::table_security::wrap_host_secret_number(state, offset)
    } else {
        Val::Num(offset)
    };
    state.push(value);
    Ok(1)
}

pub(super) fn set_vertical_scroll(state: &mut LuaState) -> LuaResult<u32> {
    let secret =
        crate::lua_api::frame::methods::secret_origin::authenticate_retail_arguments(state)?;
    let id = frame_id_from_stack(state, 1)?;
    let offset = val_to_f64(stack_val(state, 2));
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetVerticalScroll");
        return Ok(0);
    }
    let mut sim = borrow_state_mut(state)?;
    if cfg!(feature = "retail-12-0-7") {
        if let Some(frame) = sim.widgets.get_mut(id) {
            // INFERRED: public overwrite clears only this axis's origin.
            frame.secret_scroll_vertical = secret;
        }
    }
    if sim
        .widgets
        .get(id)
        .is_some_and(|frame| frame.scroll_vertical == offset)
    {
        return Ok(0);
    }
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.scroll_vertical = offset;
    }
    crate::lua_api::frame::methods::widget_scroll::place_scroll_child(&mut sim, id);
    drop(sim);
    fire_scroll_frame_event(state, id, "OnVerticalScroll", &[Val::Num(offset)])?;
    Ok(0)
}

pub(super) fn get_scroll_child(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let child_id = {
        let sim = borrow_state(state)?;
        sim.widgets.get(id).and_then(|frame| frame.scroll_child_id)
    };
    match child_id {
        Some(child_id) => {
            let child = frame_ref(state, child_id)?;
            state.push(child);
        }
        None => state.push(Val::Nil),
    }
    Ok(1)
}

pub(super) fn set_scroll_child(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetScrollChild");
        return Ok(0);
    }
    let child = stack_val(state, 2);
    let Some(child_id) = extract_frame_id(state, child) else {
        let mut sim = borrow_state_mut(state)?;
        crate::lua_api::frame::methods::widget_scroll::clear_scroll_child(&mut sim, id);
        return Ok(0);
    };
    {
        let mut sim = borrow_state_mut(state)?;
        crate::lua_api::frame::methods::widget_scroll::assign_scroll_child(
            &mut sim, id, child_id, true,
        );
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// register_slider / register_shared_value / register_scrollframe / register_checkbutton
// ---------------------------------------------------------------------------

pub(super) fn register_slider(state: &mut LuaState, metatable: GcRef<Table>) -> LuaResult<()> {
    table_set_rust_fn_static(state, metatable, "SetValueStep", set_value_step)?;
    table_set_rust_fn_static(state, metatable, "GetValueStep", get_value_step)?;
    table_set_rust_fn_static(state, metatable, "SetOrientation", set_orientation)?;
    table_set_rust_fn_static(state, metatable, "GetOrientation", get_orientation)?;
    table_set_rust_fn_static(state, metatable, "SetObeyStepOnDrag", set_obey_step_on_drag)?;
    table_set_rust_fn_static(state, metatable, "GetObeyStepOnDrag", get_obey_step_on_drag)?;
    table_set_rust_fn_static(state, metatable, "SetStepsPerPage", set_steps_per_page)?;
    table_set_rust_fn_static(state, metatable, "GetStepsPerPage", get_steps_per_page)?;
    table_set_rust_fn_static(state, metatable, "IsDraggingThumb", is_dragging_thumb)?;
    for &(name, function) in THUMB_TEXTURE_METHODS {
        table_set_rust_fn_static(state, metatable, name, function)?;
    }
    table_set_rust_fn_static(
        state,
        metatable,
        "SetScrollPercentage",
        scroll_controller::set_scroll_percentage,
    )?;
    table_set_rust_fn_static(
        state,
        metatable,
        "GetScrollPercentage",
        scroll_controller::get_scroll_percentage,
    )?;
    table_set_rust_fn_static(
        state,
        metatable,
        "SetVisibleExtentPercentage",
        scroll_controller::set_visible_extent_percentage,
    )?;
    table_set_rust_fn_static(
        state,
        metatable,
        "GetVisibleExtentPercentage",
        scroll_controller::get_visible_extent_percentage,
    )?;
    table_set_rust_fn_static(
        state,
        metatable,
        "SetPanExtentPercentage",
        scroll_controller::set_pan_extent_percentage,
    )?;
    table_set_rust_fn_static(
        state,
        metatable,
        "GetPanExtentPercentage",
        scroll_controller::get_pan_extent_percentage,
    )?;
    table_set_rust_fn_static(
        state,
        metatable,
        "ScrollStepInDirection",
        scroll_controller::scroll_step_in_direction,
    )?;
    Ok(())
}

pub(super) fn register_shared_value(
    state: &mut LuaState,
    metatable: GcRef<Table>,
) -> LuaResult<()> {
    table_set_rust_fn_static(state, metatable, "SetValue", shared_set_value)?;
    table_set_rust_fn_static(state, metatable, "GetValue", shared_get_value)?;
    table_set_rust_fn_static(
        state,
        metatable,
        "SetMinMaxValues",
        shared_set_min_max_values,
    )?;
    table_set_rust_fn_static(
        state,
        metatable,
        "GetMinMaxValues",
        shared_get_min_max_values,
    )?;
    Ok(())
}

const SCROLLFRAME_METHODS: &[(&str, rilua::vm::closure::RustFn)] = &[
    ("GetHorizontalScroll", get_horizontal_scroll),
    ("SetHorizontalScroll", set_horizontal_scroll),
    (
        "GetHorizontalScrollRange",
        scroll_range::get_horizontal_scroll_range,
    ),
    ("GetVerticalScroll", get_vertical_scroll),
    ("SetVerticalScroll", set_vertical_scroll),
    (
        "GetVerticalScrollRange",
        scroll_range::get_vertical_scroll_range,
    ),
    ("GetScrollChild", get_scroll_child),
    ("SetScrollChild", set_scroll_child),
    (
        "UpdateScrollChildRect",
        scroll_range::update_scroll_child_rect,
    ),
];

pub(super) fn register_scrollframe(state: &mut LuaState, metatable: GcRef<Table>) -> LuaResult<()> {
    for (name, func) in SCROLLFRAME_METHODS {
        table_set_rust_fn(state, metatable, name, *func)?;
    }
    Ok(())
}
