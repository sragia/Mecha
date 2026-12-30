//! The value of a StatusBar, and bars that move by themselves: smoothly to a value
//! (`Enum.StatusBarInterpolation.ExponentialEaseOut`) or with a duration (`SetTimerDuration`).
//!
//! MEASURED on 12.2.0.71601 (`bar.*` of MechaProbe): a bar brings its texture up to date once in a
//! frame, after the scripts, and only while it can be seen. Until then the texture and
//! `GetInterpolatedValue` stay as they were, and a new texture keeps its own points. A smooth bar
//! has `exp(-18 * seconds)` of its way left. A bar with a timer has the value 0 and the range 0 to
//! 0, whatever it is given, and never runs OnValueChanged.
//!
//! A bar drops its timer when it is given a range: Blizzard's encounter timeline calls
//! `SetMinMaxValues(0, 0)` so that "the timer bar doesn't keep a reference to the timer object".
//!
//! INFERRED: a smooth bar keeps the shown part when only its range changes, and a smooth timer
//! only eases the distance that it had at its start.

use super::TIMER_DURATION_FIELD;
use crate::layout::status_bar_value_fraction;
use crate::lua_api::SimState;
use crate::lua_api::frame::methods::button_anchor_hierarchy::apply_set_all_points;
use crate::lua_api::globals::lua_duration_object::core::{Query, read_host_query_value};
use crate::lua_api::globals::lua_duration_object::is_duration_object;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, get_or_create_frame_fields, table_get_static,
};
use crate::lua_bridge::stack_val;
use crate::widget::{Frame, StatusBarTimer};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

/// How fast the way that a smooth bar has left shrinks, per second.
const SMOOTH_SPEED: f64 = 18.0;
/// It has arrived when less than this part of its range is left.
const CLOSE_ENOUGH: f64 = 0.001;
/// Measured for these clients only; in the others a new value reaches the texture at once.
const DRAWN_ONCE_A_FRAME: bool = cfg!(any(
    feature = "retail-12-0-7",
    feature = "client-wowforever"
));

/// Whether an argument is `Enum.StatusBarInterpolation.ExponentialEaseOut`.
pub(in crate::lua_api::frame::methods::widgets) fn is_smooth(state: &LuaState, index: i32) -> bool {
    stack_val(state, index) == Val::Num(1.0)
}

/// `Clamp` with a range whose ends may have changed places.
fn within(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

/// The texture of a bar lies on the filled part, so it moves, and what is anchored to it as well.
pub(in crate::lua_api::frame::methods::widgets) fn fill_changed(sim: &mut SimState, id: u64) {
    if let Some(fill) = super::statusbar_child_id(sim, id) {
        sim.widgets.queue_geometry_change(fill);
    }
}

/// Before a bar changes: its texture keeps what it shows until `tick` comes to the bar.
fn hold(bar: &mut Frame) {
    if DRAWN_ONCE_A_FRAME && bar.statusbar_held_part.is_none() {
        bar.statusbar_held_part = Some(status_bar_value_fraction(bar));
    }
}

/// Have `tick` come to the bar, soon even in an idle app.
fn look_after(sim: &mut SimState, id: u64) {
    sim.moving_status_bars.insert(id);
    sim.status_bars_moved = true;
}

/// After a bar changed: `tick` has to look after it.
fn changed(sim: &mut SimState, id: u64) {
    if !DRAWN_ONCE_A_FRAME
        && let Some(bar) = sim.widgets.get_mut_visual(id)
        && bar.statusbar_interpolation_target.is_none()
        && bar.statusbar_timer.is_none()
    {
        bar.statusbar_interpolated_value = bar.statusbar_value;
        fill_changed(sim, id);
        sim.moving_status_bars.remove(&id);
    } else {
        look_after(sim, id);
    }
}

/// The bar has another texture, which keeps its own points until `tick`; without any, it covers
/// the bar.
pub(super) fn new_texture(sim: &mut SimState, id: u64, texture: u64) {
    if !DRAWN_ONCE_A_FRAME {
        return;
    }
    let without_points = (sim.widgets.get(texture)).is_some_and(|frame| frame.anchors.is_empty());
    if without_points {
        apply_set_all_points(sim, texture, Some(id as usize));
    }
    if let Some(bar) = sim.widgets.get_mut_visual(id) {
        bar.statusbar_new_texture = true;
        bar.statusbar_gave_points = without_points;
    }
    look_after(sim, id);
}

/// `SetValue`: the new value within the range, if it is another one.
pub(in crate::lua_api::frame::methods::widgets) fn set_value(
    sim: &mut SimState,
    id: u64,
    value: f64,
    smooth: bool,
) -> Option<f64> {
    let bar = sim.widgets.get_mut(id)?;
    let value = within(value, bar.statusbar_min, bar.statusbar_max);
    let is_new = value != bar.statusbar_value;
    let arrived = value == bar.statusbar_interpolated_value;
    if bar.statusbar_timer.is_none() && (is_new || !arrived) {
        hold(bar);
        bar.statusbar_value = value;
        bar.statusbar_interpolation_target = (smooth && !arrived).then_some(value);
        changed(sim, id);
    }
    is_new.then_some(value)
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
    let Some(bar) = sim.widgets.get_mut(id) else {
        return;
    };
    let same_range = bar.statusbar_min == min && bar.statusbar_max == max;
    if same_range && bar.statusbar_timer.is_none() {
        return;
    }
    hold(bar);
    let shown = if smooth {
        same_part(bar, min, max)
    } else {
        within(bar.statusbar_interpolated_value, min, max)
    };
    let eases = smooth || bar.statusbar_interpolation_target.is_some();
    bar.statusbar_timer = None;
    bar.statusbar_min = min;
    bar.statusbar_max = max;
    bar.statusbar_value = within(bar.statusbar_value, min, max);
    bar.statusbar_interpolated_value = shown;
    let value = bar.statusbar_value;
    bar.statusbar_interpolation_target = (eases && shown != value).then_some(value);
    changed(sim, id);
}

/// `SetToTargetValue`.
pub(super) fn arrive(sim: &mut SimState, id: u64) {
    let Some(bar) = sim.widgets.get_mut(id) else {
        return;
    };
    hold(bar);
    bar.statusbar_interpolated_value = bar.statusbar_value;
    bar.statusbar_interpolation_target = None;
    changed(sim, id);
}

/// `SetTimerDuration`, once the duration is stored on the bar.
pub(super) fn start_timer(sim: &mut SimState, id: u64, timer: StatusBarTimer) {
    let Some(bar) = sim.widgets.get_mut(id) else {
        return;
    };
    bar.statusbar_held_part = Some(status_bar_value_fraction(bar));
    bar.statusbar_timer = Some(timer);
    (bar.statusbar_min, bar.statusbar_max) = (0.0, 0.0);
    bar.statusbar_value = 0.0;
    bar.statusbar_interpolated_value = 0.0;
    bar.statusbar_interpolation_target = timer.smooth.then_some(0.0);
    look_after(sim, id);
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

/// Give the bar the part of its duration that shows at this moment. Whether anything changed.
fn follow_timer(
    state: &mut LuaState,
    id: u64,
    mut timer: StatusBarTimer,
    elapsed: f64,
) -> LuaResult<bool> {
    let (length, value) = timer_value(state, id, timer)?;
    let part = if length > 0.0 {
        (value / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut sim = borrow_state_mut(state)?;
    let Some(bar) = sim.widgets.get(id) else {
        return Ok(false);
    };
    let held = bar.statusbar_held_part;
    let distance = if timer.smooth {
        let start = held.map_or(0.0, |held| f64::from(held) - part);
        timer.distance.unwrap_or(start) * (-SMOOTH_SPEED * elapsed).exp()
    } else {
        0.0
    };
    timer.smooth = distance.abs() >= CLOSE_ENOUGH;
    timer.distance = timer.smooth.then_some(distance);
    let shown = (part + timer.distance.unwrap_or(0.0)) as f32;
    if held == Some(shown) && !bar.statusbar_new_texture && bar.statusbar_timer == Some(timer) {
        return Ok(false);
    }
    if let Some(bar) = sim.widgets.get_mut_visual(id) {
        bar.statusbar_timer = Some(timer);
        bar.statusbar_interpolation_target = timer.smooth.then_some(0.0);
        bar.statusbar_held_part = Some(shown);
        bar.statusbar_new_texture = false;
    }
    fill_changed(&mut sim, id);
    Ok(true)
}

/// Move a bar without a timer on by one frame. Whether it goes on moving.
fn ease(sim: &mut SimState, id: u64, elapsed: f64) -> bool {
    let Some(bar) = sim.widgets.get_mut_visual(id) else {
        return false;
    };
    let value = bar.statusbar_value;
    let left = (value - bar.statusbar_interpolated_value) * (-SMOOTH_SPEED * elapsed).exp();
    let range = bar.statusbar_max - bar.statusbar_min;
    let arrived = bar.statusbar_interpolation_target.is_none()
        || range <= 0.0
        || (left / range).abs() < CLOSE_ENOUGH;
    bar.statusbar_interpolated_value = if arrived { value } else { value - left };
    bar.statusbar_interpolation_target = (!arrived).then_some(value);
    bar.statusbar_held_part = None;
    bar.statusbar_new_texture = false;
    fill_changed(sim, id);
    !arrived
}

/// Bring all visible bars that changed or move by themselves up to date, after the scripts of the
/// frame.
pub(crate) fn tick(state: &mut LuaState, elapsed: f64) -> crate::Result<()> {
    let bars: Vec<(u64, Option<StatusBarTimer>)> = {
        let mut sim = borrow_state_mut(state)?;
        let sim = &mut *sim;
        sim.moving_status_bars
            .retain(|&id| sim.widgets.get(id).is_some());
        let visible = |id: &&u64| sim.widgets.is_ancestor_visible(**id);
        let timer = |&id: &u64| Some((id, sim.widgets.get(id)?.statusbar_timer));
        sim.moving_status_bars
            .iter()
            .filter(visible)
            .filter_map(timer)
            .collect()
    };
    let mut moving = false;
    for (id, timer) in bars {
        if let Some(timer) = timer {
            // A duration with an addon's own clock can fail; the bar then stays as it is.
            moving |= follow_timer(state, id, timer, elapsed).unwrap_or(false);
            continue;
        }
        let mut sim = borrow_state_mut(state)?;
        if ease(&mut sim, id, elapsed) {
            moving = true;
        } else {
            sim.moving_status_bars.remove(&id);
        }
    }
    borrow_state_mut(state)?.status_bars_moved = moving;
    Ok(())
}
