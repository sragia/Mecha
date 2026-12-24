//! The value of a StatusBar, and bars that move by themselves: smoothly to a value
//! (`Enum.StatusBarInterpolation.ExponentialEaseOut`) or with a duration (`SetTimerDuration`).
//!
//! A bar drops its timer when it is given a range: Blizzard's encounter timeline calls
//! `SetMinMaxValues(0, 0)` so that "the timer bar doesn't keep a reference to the timer object".
//!
//! INFERRED, not measured: a smooth bar moves as fast as Blizzard's `SmoothStatusBarMixin`, and
//! keeps the shown part of the bar when only its range changes; a timer sets the range to its
//! length and goes on after `SetValue` (addons that fill a bar before its timer has run out also
//! set the range); OnValueChanged only runs when the bar is given another value, not while it
//! moves.

use super::TIMER_DURATION_FIELD;
use crate::lua_api::SimState;
use crate::lua_api::globals::lua_duration_object::core::{Query, read_host_query_value};
use crate::lua_api::globals::lua_duration_object::is_duration_object;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, get_or_create_frame_fields, table_get_static,
};
use crate::lua_bridge::stack_val;
use crate::widget::{Frame, StatusBarTimer};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

/// A smooth bar covers this part of the way that is left in every sixtieth of a second.
const SMOOTH_SHARE: f64 = 0.25;
/// It has arrived when less than this part of its range is left.
const CLOSE_ENOUGH: f64 = 0.00001;

/// Whether an argument is `Enum.StatusBarInterpolation.ExponentialEaseOut`.
pub(in crate::lua_api::frame::methods::widgets) fn is_smooth(state: &LuaState, index: i32) -> bool {
    stack_val(state, index) == Val::Num(1.0)
}

/// `Clamp` with a range whose ends may have changed places.
fn within(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

/// Put the shown value of a bar on its way to its value, or at it.
fn show(bar: &mut Frame, shown: f64) {
    let target = bar.statusbar_value;
    bar.statusbar_interpolated_value = shown;
    bar.statusbar_interpolation_target = (shown != target).then_some(target);
}

/// The texture of a bar lies on the filled part, so it moves, and what is anchored to it as well.
pub(in crate::lua_api::frame::methods::widgets) fn fill_changed(sim: &mut SimState, id: u64) {
    if let Some(fill) = super::statusbar_child_id(sim, id) {
        sim.widgets.queue_geometry_change(fill);
    }
}

/// Have `tick` look after the bar for as long as it moves by itself.
fn watch(sim: &mut SimState, id: u64) {
    let moves = sim.widgets.get(id).is_some_and(|bar| {
        bar.statusbar_timer.is_some() || bar.statusbar_interpolation_target.is_some()
    });
    if moves {
        sim.moving_status_bars.insert(id);
    } else {
        sim.moving_status_bars.remove(&id);
    }
}

/// `SetValue`: the new value within the range, if it is another one.
pub(in crate::lua_api::frame::methods::widgets) fn set_value(
    sim: &mut SimState,
    id: u64,
    value: f64,
    smooth: bool,
) -> Option<f64> {
    let bar = sim.widgets.get(id)?;
    let value = within(value, bar.statusbar_min, bar.statusbar_max);
    let changed = value != bar.statusbar_value;
    let shown = if smooth {
        bar.statusbar_interpolated_value
    } else {
        value
    };
    let moved = shown != bar.statusbar_interpolated_value;
    if changed || moved {
        let bar = sim.widgets.get_mut_visual(id)?;
        bar.statusbar_value = value;
        show(bar, shown);
        watch(sim, id);
        if moved {
            fill_changed(sim, id);
        }
    }
    changed.then_some(value)
}

/// The value that shows the same part of the bar in another range.
fn same_part(bar: &Frame, min: f64, max: f64) -> f64 {
    let range = bar.statusbar_max - bar.statusbar_min;
    if range > 0.0 {
        let part = (bar.statusbar_interpolated_value - bar.statusbar_min) / range;
        min + part * (max - min)
    } else {
        min
    }
}

/// `SetMinMaxValues`, for ends that are in order.
pub(in crate::lua_api::frame::methods::widgets) fn set_range(
    sim: &mut SimState,
    id: u64,
    (min, max): (f64, f64),
    smooth: bool,
) {
    let Some(bar) = sim.widgets.get(id) else {
        return;
    };
    let same_range = bar.statusbar_min == min && bar.statusbar_max == max;
    if same_range && bar.statusbar_timer.is_none() {
        return;
    }
    let shown = if smooth {
        same_part(bar, min, max)
    } else {
        within(bar.statusbar_interpolated_value, min, max)
    };
    if let Some(bar) = sim.widgets.get_mut_visual(id) {
        bar.statusbar_timer = None;
        bar.statusbar_min = min;
        bar.statusbar_max = max;
        bar.statusbar_value = within(bar.statusbar_value, min, max);
        show(bar, shown);
    }
    watch(sim, id);
    fill_changed(sim, id);
}

/// `SetToTargetValue`.
pub(super) fn arrive(sim: &mut SimState, id: u64) {
    let Some(bar) = sim.widgets.get_mut_visual(id) else {
        return;
    };
    let value = bar.statusbar_value;
    show(bar, value);
    watch(sim, id);
    fill_changed(sim, id);
}

/// `SetTimerDuration`, once the duration is stored on the bar.
pub(super) fn start_timer(state: &mut LuaState, id: u64, timer: StatusBarTimer) -> LuaResult<()> {
    {
        let mut sim = borrow_state_mut(state)?;
        if let Some(bar) = sim.widgets.get_mut(id) {
            bar.statusbar_timer = Some(timer);
        }
        watch(&mut sim, id);
    }
    follow_timer(state, id, timer)?;
    Ok(())
}

/// The length of the bar's duration and the part of it that the bar shows, in seconds.
fn timer_value(state: &mut LuaState, id: u64, timer: StatusBarTimer) -> LuaResult<(f64, f64)> {
    let fields = get_or_create_frame_fields(state, id);
    let duration = table_get_static(state, fields, TIMER_DURATION_FIELD);
    if !is_duration_object(state, duration) {
        return Ok((0.0, 0.0));
    }
    let query = if timer.remaining {
        Query::Remaining
    } else {
        Query::Elapsed
    };
    let mut read = |query| -> LuaResult<f64> {
        match read_host_query_value(state, duration, query, 0)? {
            Val::Num(seconds) => Ok(seconds),
            _ => Ok(0.0),
        }
    };
    Ok((read(Query::Total)?, read(query)?))
}

/// Give the bar the value of its duration at this moment. Whether anything changed.
fn follow_timer(state: &mut LuaState, id: u64, timer: StatusBarTimer) -> LuaResult<bool> {
    let (length, value) = timer_value(state, id, timer)?;
    let mut sim = borrow_state_mut(state)?;
    let Some(bar) = sim.widgets.get(id) else {
        return Ok(false);
    };
    let same_range = bar.statusbar_min == 0.0 && bar.statusbar_max == length;
    let shown = if !timer.smooth {
        value
    } else if same_range {
        bar.statusbar_interpolated_value
    } else {
        same_part(bar, 0.0, length)
    };
    let moved = !same_range || shown != bar.statusbar_interpolated_value;
    if !moved && value == bar.statusbar_value {
        return Ok(false);
    }
    if let Some(bar) = sim.widgets.get_mut_visual(id) {
        bar.statusbar_min = 0.0;
        bar.statusbar_max = length;
        bar.statusbar_value = value;
        show(bar, shown);
    }
    if moved {
        fill_changed(&mut sim, id);
    }
    Ok(true)
}

/// Move a smooth bar on by one frame. Whether anything changed.
fn ease(sim: &mut SimState, id: u64, elapsed: f64) -> bool {
    let Some(bar) = sim.widgets.get_mut(id) else {
        sim.moving_status_bars.remove(&id);
        return false;
    };
    let Some(target) = bar.statusbar_interpolation_target else {
        return false;
    };
    let left = (target - bar.statusbar_interpolated_value) * (1.0 - SMOOTH_SHARE).powf(elapsed * 60.0);
    let range = bar.statusbar_max - bar.statusbar_min;
    let arrived = range <= 0.0 || (left / range).abs() < CLOSE_ENOUGH;
    let shown = if arrived { target } else { target - left };
    show(bar, shown);
    watch(sim, id);
    fill_changed(sim, id);
    true
}

/// Move all bars that move by themselves on by one frame, before the scripts of the frame.
pub(crate) fn tick(state: &mut LuaState, elapsed: f64) -> crate::Result<()> {
    let bars: Vec<u64> = {
        let sim = borrow_state(state)?;
        sim.moving_status_bars.iter().copied().collect()
    };
    let mut moved = false;
    for id in bars {
        let timer = borrow_state(state)?
            .widgets
            .get(id)
            .and_then(|bar| bar.statusbar_timer);
        if let Some(timer) = timer {
            // A duration with an addon's own clock can fail; the bar then stays as it is.
            moved |= follow_timer(state, id, timer).unwrap_or(false);
        }
        moved |= ease(&mut *borrow_state_mut(state)?, id, elapsed);
    }
    borrow_state_mut(state)?.status_bars_moved = moved;
    Ok(())
}
