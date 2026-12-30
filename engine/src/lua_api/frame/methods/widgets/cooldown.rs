//! Cooldown widget methods.

mod countdown;
#[cfg(feature = "retail-12-0-5")]
mod countdown_formatter;
#[cfg(test)]
mod tests;
mod timing;
pub(crate) use timing::tick_cooldowns;

pub(crate) fn begin_cooldown(state: &mut LuaState, id: u64) -> LuaResult<()> {
    countdown::begin(state, id)
}

use timing::{
    BLING_SECONDS, Timing, clamp_start, clear_widget, keep_secret_mark, set_timing, start_now,
};

use super::shared::{animation_group_id_for_frame, rgba_from_stack, val_to_bool, val_to_f64};
use super::texture::resolve_texture_value;
use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::frame::methods::methods_helpers::{
    can_change_protected_state_for, emit_addon_action_blocked,
};
use crate::lua_api::frame::methods::secret_origin::{require_readable, require_timing_readable};
use crate::lua_api::globals::lua_duration_object::{
    duration_has_secret_values, is_duration_object, read_cooldown_widget_timing,
};
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, call_function_state, call_function_state_multi,
    frame_id_from_stack, table_get,
};
use crate::lua_bridge::{IntoStack, stack_val, table_set_rust_fn};
use crate::widget::Color;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaResult, Val};

// R88h198: these native setters show an active timer and hide the child on Clear. Wrath shows and
// hides the widget in Lua. See `docs/specs/toy-cooldown-visibility.md`.
const UPDATE_COOLDOWN_VISIBILITY: bool = !matches!(ACTIVE, ClientProfile::Wrath);

fn clear_cooldown_timing(frame: &mut crate::widget::Frame) {
    frame.secret_timing = false;
    frame.cooldown_unix = false;
    frame.cooldown_active = false;
    frame.cooldown_start = 0.0;
    frame.cooldown_duration = 0.0;
    frame.cooldown_display_duration_ms = 0.0;
    frame.cooldown_mod_rate = 1.0;
    frame.cooldown_bling_end = None;
}

/// A time or a rate of a cooldown. The client does not store NaN, infinity or
/// a value outside the 32-bit float range (answer 221). That it raises an error
/// is INFERRED; its text is UNKNOWN.
fn read_cooldown_number(state: &LuaState, index: i32) -> LuaResult<f64> {
    let value = read_number(state, index)?;
    if !value.is_finite() {
        return Err(rilua::runtime_error("must be a finite number"));
    }
    if value.abs() > f64::from(f32::MAX) {
        return Err(rilua::runtime_error("outside of expected range"));
    }
    Ok(value)
}

fn read_number(state: &LuaState, index: i32) -> LuaResult<f64> {
    let input = stack_val(state, index);
    #[cfg(feature = "retail-12-0-5")]
    let input = rilua::table_security::unwrap_secret(state, input)?;
    Ok(val_to_f64(input))
}

fn cooldown_inputs_are_secret(state: &LuaState, indices: std::ops::RangeInclusive<i32>) -> bool {
    cfg!(feature = "retail-12-0-5")
        && indices
            .into_iter()
            .any(|index| rilua::table_security::is_secret_value(state, stack_val(state, index)))
}

pub(super) fn set_cooldown(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetCooldown");
        return Ok(0);
    }
    apply_cooldown(state, id)
}

fn apply_cooldown(state: &mut LuaState, id: u64) -> LuaResult<u32> {
    let start = read_cooldown_number(state, 2)?;
    let duration = read_cooldown_number(state, 3)?;
    let mod_rate = read_cooldown_number(state, 4)?;
    let secret = cooldown_inputs_are_secret(state, 2..=4);
    let timing = Timing {
        start,
        duration,
        mod_rate,
        secret,
        unix: false,
    };
    set_timing(state, id, timing)?;
    Ok(0)
}

/// A `SetCooldownUNIX` time: whole seconds in the unsigned 32-bit range.
fn read_unix_seconds(state: &LuaState, index: i32) -> LuaResult<f64> {
    let value = read_number(state, index)?;
    if !(0.0..=f64::from(u32::MAX)).contains(&value) {
        return Err(rilua::runtime_error(
            "outside of expected range 0 to 4294967295",
        ));
    }
    Ok(value.trunc())
}

pub(super) fn set_cooldown_unix(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetCooldownUNIX");
        return Ok(0);
    }
    let start = read_unix_seconds(state, 2)?;
    let duration = read_unix_seconds(state, 3)?;
    let mod_rate = read_cooldown_number(state, 4)?;
    let timing = Timing {
        start,
        duration,
        mod_rate,
        secret: cooldown_inputs_are_secret(state, 2..=4),
        unix: true,
    };
    set_timing(state, id, timing)?;
    Ok(0)
}

pub(super) fn set_cooldown_from_expiration_time(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetCooldownFromExpirationTime");
        return Ok(0);
    }
    let expiration = read_cooldown_number(state, 2)?;
    let duration = read_cooldown_number(state, 3)?;
    let mod_rate = read_cooldown_number(state, 4)?;
    let secret = cooldown_inputs_are_secret(state, 2..=4);
    let timing = Timing {
        start: expiration - duration,
        duration,
        mod_rate,
        secret,
        unix: false,
    };
    set_timing(state, id, clamp_start(timing))?;
    Ok(0)
}

pub(super) fn set_cooldown_duration(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetCooldownDuration");
        return Ok(0);
    }
    let duration = read_cooldown_number(state, 2)?;
    let mod_rate = read_cooldown_number(state, 3)?;
    let secret = cooldown_inputs_are_secret(state, 2..=3);
    if duration == 0.0 {
        keep_secret_mark(state, id, secret)?;
        return Ok(0);
    }
    let timing = Timing {
        start: start_now(state)?,
        duration,
        mod_rate,
        secret,
        unix: false,
    };
    set_timing(state, id, timing)?;
    Ok(0)
}

/// The start and the full duration that the getters give: milliseconds, or
/// seconds in Unix mode. Both roundings are native: 10 s at rate 3 gives 9999.
fn public_times(frame: &crate::widget::Frame) -> (f64, f64) {
    let units = if frame.cooldown_unix { 1.0 } else { 1000.0 };
    let stored = match frame.cooldown_bling_end {
        Some(_) => BLING_SECONDS,
        None => frame.cooldown_duration,
    };
    (
        frame.cooldown_start * units,
        (stored * units * frame.cooldown_mod_rate).round(),
    )
}

pub(super) fn get_cooldown_times(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    require_timing_readable(state, id)?;
    let sim = borrow_state(state)?;
    let (s, d) = sim.widgets.get(id).map(public_times).unwrap_or((0.0, 0.0));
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
        .map(|f| public_times(f).1)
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

pub(in crate::lua_api::frame::methods::widgets) fn clear(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "Clear");
        return Ok(0);
    }
    clear_widget(state, id)?;
    Ok(0)
}

pub(super) fn pause(state: &mut LuaState) -> LuaResult<u32> {
    set_paused(state, true)
}

pub(super) fn resume(state: &mut LuaState) -> LuaResult<u32> {
    set_paused(state, false)
}

fn set_paused(state: &mut LuaState, paused: bool) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let mut sim = borrow_state_mut(state)?;
    if let Some(group_id) = animation_group_id_for_frame(&sim, id)
        && let Some(group) = sim.animation_groups.get_mut(&group_id)
    {
        group.paused = paused;
        group.playing = !paused;
        return Ok(0);
    }
    let elapsed = sim.clock_elapsed().as_secs_f64();
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        let now = timing::timeline_now(frame.cooldown_unix, elapsed);
        frame.set_cooldown_paused(paused, now);
    }
    Ok(0)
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

/// The edge scale that a Cooldown has until `SetEdgeScale` sets one. MEASURED on 12.2.0.71601
/// (`GetEdgeScale`; cell 14 of /cooldowncard and 6 of /nextcard).
fn default_edge_scale(circular: bool) -> f64 {
    if circular {
        1.0
    } else {
        std::f64::consts::SQRT_2
    }
}

pub(super) fn set_use_circular_edge(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let enabled = val_to_bool(stack_val(state, 2));
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        // UNKNOWN: whether it also replaces a scale that was set before. Here it does not.
        if f.cooldown_edge_scale == default_edge_scale(f.cooldown_use_circular_edge) {
            f.cooldown_edge_scale = default_edge_scale(enabled);
        }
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

fn call_duration_method(state: &mut LuaState, object: Val, name: &str) -> LuaResult<Val> {
    let key = Val::Str(state.gc.intern_string(name.as_bytes()));
    let method = state.gettable(object, key)?;
    call_function_state(state, method, &[object])
}

fn read_duration_number(state: &mut LuaState, object: Val, name: &str) -> LuaResult<f64> {
    match call_duration_method(state, object, name)? {
        Val::Num(value) => Ok(value),
        _ => Err(rilua::runtime_error(format!("{name} must return a number"))),
    }
}

pub(super) fn set_from_duration_object(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetCooldownFromDurationObject");
        return Ok(0);
    }
    let duration_object = stack_val(state, 2);
    if matches!(duration_object, Val::Nil) {
        clear_widget(state, id)?;
        return Ok(0);
    }
    let secret = duration_has_secret_values(state, duration_object);
    let timing = read_cooldown_timing(state, duration_object, secret)?;
    apply_duration_timing(state, id, timing, secret)?;
    Ok(0)
}

fn read_cooldown_timing(
    state: &mut LuaState,
    object: Val,
    secret: bool,
) -> LuaResult<Option<[f64; 3]>> {
    // INFERRED (R88h192, R88h207 pending): only native duration objects can
    // transfer secret timing to the Retail widget. Lua getters remain guarded.
    if secret && ACTIVE.uses_retail_model() {
        let timing = read_cooldown_widget_timing(state)?;
        return Ok((timing[1] != 0.0).then_some(timing));
    }
    require_readable(state, secret)?;
    match call_duration_method(state, object, "IsZero")? {
        Val::Bool(true) => Ok(None),
        // `GetStartTime` of an end-set object can be limited to 0, and start + duration is then
        // not its end. The widget needs the configured end (answer 222 A3).
        Val::Bool(false) if is_duration_object(state, object) => {
            read_cooldown_widget_timing(state).map(Some)
        }
        Val::Bool(false) => Ok(Some([
            read_duration_number(state, object, "GetStartTime")?,
            read_duration_number(state, object, "GetTotalDuration")?,
            read_duration_number(state, object, "GetModRate")?,
        ])),
        _ => Err(rilua::runtime_error("IsZero must return a boolean")),
    }
}

fn apply_duration_timing(
    state: &mut LuaState,
    id: u64,
    timing: Option<[f64; 3]>,
    secret: bool,
) -> LuaResult<()> {
    let Some([start, duration, mod_rate]) = timing else {
        return apply_zero_duration(state, id, secret);
    };
    let timing = Timing {
        start,
        duration,
        mod_rate,
        secret,
        unix: false,
    };
    set_timing(state, id, clamp_start(timing))
}

/// A zero duration clears, unless the `clearIfZero` argument is false.
fn apply_zero_duration(state: &mut LuaState, id: u64, secret: bool) -> LuaResult<()> {
    let preserve = matches!(stack_val(state, 3), Val::Bool(false));
    if !preserve {
        clear_widget(state, id)?;
    }
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        if !preserve {
            frame.secret_timing = secret;
        } else if secret && ACTIVE.uses_retail_model() {
            // A public readout would distinguish a secret zero from a nonzero input.
            frame.secret_timing = true;
        }
    }
    Ok(())
}

/// A texture argument. Without a file, as with `""` and 0, it is a plain colour.
fn texture_arg(state: &LuaState, index: i32) -> Option<String> {
    resolve_texture_value(state, stack_val(state, index)).and_then(|(path, _)| path)
}

/// Without a colour the present one stays, and a cooldown that had no swipe gets a white one, also
/// with `""` for a file (measured in 12.2.0.71601, cells 7, 17 and 18 of /cooldowncard).
pub(super) fn set_swipe_texture(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let texture = texture_arg(state, 2);
    let color = rgba_from_stack(state, 3);
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id) {
        f.cooldown_swipe_texture = texture;
        f.cooldown_swipe_color = color
            .or(f.cooldown_swipe_color)
            .or(Some(Color::rgb(1.0, 1.0, 1.0)));
    }
    Ok(0)
}

/// Without an alpha it is 1. A cooldown that never got a swipe texture, from its template or from
/// `SetSwipeTexture`, has nothing to colour and still draws no swipe (measured in 12.2.0.71601,
/// cells 5 and 16 of /cooldowncard).
pub(super) fn set_swipe_color(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let color = rgba_from_stack(state, 2);
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut_visual(id)
        && f.cooldown_swipe_color.is_some()
    {
        f.cooldown_swipe_color = color.or(f.cooldown_swipe_color);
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

/// Without an alpha it is 1 (measured in 12.2.0.71601, cell 10 of /cooldowncard).
pub(super) fn set_edge_color(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if let Some(color) = rgba_from_stack(state, 2)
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
    ("SetCooldown", set_cooldown),
    ("SetCooldownUNIX", set_cooldown_unix),
    (
        "SetCooldownFromExpirationTime",
        set_cooldown_from_expiration_time,
    ),
    ("SetCooldownDuration", set_cooldown_duration),
    ("SetCooldownFromDurationObject", set_from_duration_object),
    ("GetCooldownTimes", get_cooldown_times),
    ("GetCooldownDuration", get_cooldown_duration),
    ("GetCooldownDisplayDuration", get_cooldown_display_duration),
    // Playback controls
    ("Pause", pause),
    ("Resume", resume),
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
