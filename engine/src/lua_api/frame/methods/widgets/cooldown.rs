//! Cooldown widget methods.

mod countdown;
#[cfg(feature = "retail-12-0-5")]
mod countdown_formatter;
#[cfg(test)]
mod tests;
mod timing;
pub(super) use timing::clear;
pub(crate) use timing::tick_cooldowns;

use super::shared::{
    animation_group_id_for_frame, rgba_from_stack, rgba_with_alpha_presence_from_stack,
    val_to_bool, val_to_f64,
};
use super::texture::resolve_texture_value;
use crate::lua_api::frame::methods::secret_origin::require_timing_readable;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, call_function_state_multi, frame_id_from_stack, table_get,
};
use crate::lua_bridge::{IntoStack, stack_val, table_set_rust_fn};
use crate::widget::Color;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaResult, Val};

pub(super) fn get_cooldown_times(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    require_timing_readable(state, id)?;
    let sim = borrow_state(state)?;
    let (s, d) = sim
        .widgets
        .get(id)
        .map(|f| (f.cooldown_start * 1000.0, f.cooldown_duration * 1000.0))
        .unwrap_or((0.0, 0.0));
    drop(sim);
    (s, d).into_stack(state)
}

pub(super) fn get_cooldown_duration(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    require_timing_readable(state, id)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_duration * 1000.0 * f.cooldown_mod_rate)
        .unwrap_or(0.0);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn get_cooldown_display_duration(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    require_timing_readable(state, id)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_display_duration_ms)
        .unwrap_or(0.0);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn is_paused(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    if let Some(group_id) = animation_group_id_for_frame(&sim, id) {
        let paused = sim
            .animation_groups
            .get(&group_id)
            .map(|group| group.paused)
            .unwrap_or(false);
        drop(sim);
        return paused.into_stack(state);
    }
    let v = sim
        .widgets
        .get(id)
        .is_some_and(|f| f.cooldown_paused_at.is_some());
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_draw_swipe(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let draw = val_to_bool(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_draw_swipe = draw;
    }
    Ok(0)
}

pub(super) fn get_draw_swipe(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_draw_swipe)
        .unwrap_or(true);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_draw_edge(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let draw = val_to_bool(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_draw_edge = draw;
    }
    Ok(0)
}

pub(super) fn get_draw_edge(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_draw_edge)
        .unwrap_or(false);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_draw_bling(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let draw = val_to_bool(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_draw_bling = draw;
    }
    Ok(0)
}

pub(super) fn get_draw_bling(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_draw_bling)
        .unwrap_or(true);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_reverse(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let rev = val_to_bool(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_reverse = rev;
    }
    Ok(0)
}

pub(super) fn get_reverse(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_reverse)
        .unwrap_or(false);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_hide_countdown_numbers(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let hide = val_to_bool(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_hide_countdown = hide;
    }
    Ok(0)
}

pub(super) fn get_hide_countdown_numbers(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_hide_countdown)
        .unwrap_or(false);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_edge_scale(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let scale = val_to_f64(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_edge_scale = scale;
    }
    Ok(0)
}

pub(super) fn get_edge_scale(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_edge_scale)
        .unwrap_or(1.0);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_minimum_countdown_duration(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let ms = val_to_f64(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_min_countdown_duration_ms = ms;
    }
    Ok(0)
}

pub(super) fn get_minimum_countdown_duration(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_min_countdown_duration_ms)
        .unwrap_or(0.0);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_use_aura_display_time(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let enabled = val_to_bool(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_use_aura_display_time = enabled;
    }
    Ok(0)
}

pub(super) fn get_use_aura_display_time(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let v = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_use_aura_display_time)
        .unwrap_or(false);
    drop(sim);
    v.into_stack(state)
}

pub(super) fn set_use_circular_edge(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let enabled = val_to_bool(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_use_circular_edge = enabled;
    }
    Ok(0)
}

pub(super) fn set_countdown_abbrev_threshold(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let threshold = val_to_f64(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_countdown_abbrev_threshold_seconds = threshold;
    }
    Ok(0)
}

pub(super) fn get_countdown_abbrev_threshold(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let threshold = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_countdown_abbrev_threshold_seconds)
        .unwrap_or(0.0);
    drop(sim);
    threshold.into_stack(state)
}

pub(super) fn set_countdown_milliseconds_threshold(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let threshold = val_to_f64(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut(id) {
        f.cooldown_countdown_milliseconds_threshold_seconds = threshold;
    }
    Ok(0)
}

pub(super) fn get_countdown_milliseconds_threshold(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let sim = borrow_state(state)?;
    let threshold = sim
        .widgets
        .get(id)
        .map(|f| f.cooldown_countdown_milliseconds_threshold_seconds)
        .unwrap_or(0.0);
    drop(sim);
    threshold.into_stack(state)
}

/// A texture argument. Without a file, as with `""` and 0, it is a plain colour.
fn texture_arg(state: &LuaState, index: i32) -> Option<String> {
    resolve_texture_value(state, stack_val(state, index)).and_then(|(path, _)| path)
}

/// The colour arguments from the second one on.
///
/// INFERRED, not measured: without an alpha the present one stays, as with `SetVertexColor`.
/// The pet, stance and possess bars pass three numbers and have translucent swipes.
fn color_args(state: &mut LuaState, present: Option<Color>) -> Option<Color> {
    let (mut color, has_alpha) = rgba_with_alpha_presence_from_stack(state, 2)?;
    if let Some(present) = present.filter(|_| !has_alpha) {
        color.a = present.a;
    }
    Some(color)
}

/// Without a colour the present one stays: TotemFrame gives its black swipe a white file.
pub(super) fn set_swipe_texture(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let texture = texture_arg(state, 2);
    let color = rgba_from_stack(state, 3);
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_swipe_texture = texture;
        f.cooldown_swipe_color = color.or(f.cooldown_swipe_color);
    }
    Ok(0)
}

pub(super) fn set_swipe_color(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let present = borrow_state(state)?
        .widgets
        .get(id)
        .and_then(|f| f.cooldown_swipe_color);
    let color = color_args(state, present);
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_swipe_color = color.or(present);
    }
    Ok(0)
}

/// Without a colour the edge is white: UIWidgetTemplateBase hides it with an alpha of 0 and
/// shows it again with the file alone.
pub(super) fn set_edge_texture(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let texture = texture_arg(state, 2);
    let color = rgba_from_stack(state, 3);
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_edge_texture = texture;
        f.cooldown_edge_color = color.unwrap_or(Color::rgb(1.0, 1.0, 1.0));
    }
    Ok(0)
}

pub(super) fn set_edge_color(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let present = borrow_state(state)?
        .widgets
        .get(id)
        .map(|f| f.cooldown_edge_color);
    if let Some(color) = color_args(state, present)
        && let Some(f) = borrow_state_mut(state)?.widgets.get_mut_visual(id)
    {
        f.cooldown_edge_color = color;
    }
    Ok(0)
}

pub(super) fn set_bling_texture(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let texture = texture_arg(state, 2);
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_bling_texture = texture;
    }
    Ok(0)
}

fn vector2_from_stack(state: &mut LuaState, index: i32) -> Option<(f32, f32)> {
    let vector = stack_val(state, index);
    vector2_from_xy_fields(state, vector).or_else(|| vector2_from_get_xy(state, vector))
}

fn vector2_from_xy_fields(state: &mut LuaState, vector: Val) -> Option<(f32, f32)> {
    let Val::Num(x) = table_get(state, vector, "x") else {
        return None;
    };
    let Val::Num(y) = table_get(state, vector, "y") else {
        return None;
    };
    Some((x as f32, y as f32))
}

fn vector2_from_get_xy(state: &mut LuaState, vector: Val) -> Option<(f32, f32)> {
    let get_xy = table_get(state, vector, "GetXY");
    let values = call_function_state_multi(state, get_xy, &[vector]).ok()?;
    let [Val::Num(x), Val::Num(y), ..] = values.as_slice() else {
        return None;
    };
    Some((*x as f32, *y as f32))
}

pub(super) fn set_tex_coord_range(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let Some((low_x, low_y)) = vector2_from_stack(state, 2) else {
        return Ok(0);
    };
    let Some((high_x, high_y)) = vector2_from_stack(state, 3) else {
        return Ok(0);
    };
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_tex_coord_range = Some((low_x, low_y, high_x, high_y));
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// register_cooldown
// ---------------------------------------------------------------------------

const COOLDOWN_METHODS: &[(&'static str, rilua::vm::closure::RustFn)] = &[
    // Duration / expiration configuration
    ("SetCooldown", timing::set_cooldown),
    ("SetCooldownUNIX", timing::set_cooldown_unix),
    (
        "SetCooldownFromExpirationTime",
        timing::set_cooldown_from_expiration_time,
    ),
    ("SetCooldownDuration", timing::set_cooldown_duration),
    (
        "SetCooldownFromDurationObject",
        timing::set_from_duration_object,
    ),
    ("GetCooldownTimes", get_cooldown_times),
    ("GetCooldownDuration", get_cooldown_duration),
    ("GetCooldownDisplayDuration", get_cooldown_display_duration),
    // Playback controls
    ("Pause", timing::pause),
    ("Resume", timing::resume),
    ("IsPaused", is_paused),
    // Drawing flags
    ("SetDrawSwipe", set_draw_swipe),
    ("GetDrawSwipe", get_draw_swipe),
    ("SetDrawEdge", set_draw_edge),
    ("GetDrawEdge", get_draw_edge),
    ("SetDrawBling", set_draw_bling),
    ("GetDrawBling", get_draw_bling),
    ("SetReverse", set_reverse),
    ("GetReverse", get_reverse),
    // Countdown number formatting
    #[cfg(feature = "retail-12-0-5")]
    (
        "SetCountdownFormatter",
        countdown_formatter::set_countdown_formatter,
    ),
    #[cfg(feature = "retail-12-0-5")]
    (
        "GetCountdownFormatter",
        countdown_formatter::get_countdown_formatter,
    ),
    ("SetHideCountdownNumbers", set_hide_countdown_numbers),
    ("GetHideCountdownNumbers", get_hide_countdown_numbers),
    (
        "SetMinimumCountdownDuration",
        set_minimum_countdown_duration,
    ),
    (
        "GetMinimumCountdownDuration",
        get_minimum_countdown_duration,
    ),
    (
        "SetCountdownAbbrevThreshold",
        set_countdown_abbrev_threshold,
    ),
    (
        "GetCountdownAbbrevThreshold",
        get_countdown_abbrev_threshold,
    ),
    (
        "SetCountdownMillisecondsThreshold",
        set_countdown_milliseconds_threshold,
    ),
    (
        "GetCountdownMillisecondsThreshold",
        get_countdown_milliseconds_threshold,
    ),
    // Edge scaling
    ("SetEdgeScale", set_edge_scale),
    ("GetEdgeScale", get_edge_scale),
    // Aura-display-time mode + circular edge
    ("SetUseAuraDisplayTime", set_use_aura_display_time),
    ("GetUseAuraDisplayTime", get_use_aura_display_time),
    ("SetUseCircularEdge", set_use_circular_edge),
    // Textures / fonts / colors
    ("SetSwipeTexture", set_swipe_texture),
    ("SetEdgeTexture", set_edge_texture),
    ("SetBlingTexture", set_bling_texture),
    ("SetCountdownFont", countdown::set_countdown_font),
    (
        "GetCountdownFontString",
        countdown::get_countdown_font_string,
    ),
    ("SetSwipeColor", set_swipe_color),
    ("SetEdgeColor", set_edge_color),
    ("SetTexCoordRange", set_tex_coord_range),
];

pub(super) fn register_cooldown(state: &mut LuaState, metatable: GcRef<Table>) -> LuaResult<()> {
    for (name, func) in COOLDOWN_METHODS {
        table_set_rust_fn(state, metatable, name, *func)?;
    }
    Ok(())
}
