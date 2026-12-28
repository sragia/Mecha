<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
//! The clock of a Cooldown: starting, pausing and ending it.
//!
//! The frame shows itself when it starts and hides itself at the end. Blizzard's code relies
//! on both ("Cooldown frames automatically show & hide themselves", UIWidgetTemplateBase.lua),
//! also for a paused one ("setting it to 100 automatically "finishes" it and hides the
//! cooldown", RadialWheel.lua).
//!
//! INFERRED, not measured: a cooldown only ends while it is visible, like everything that runs
//! once per frame; one that is over when it is set ends in the next frame; OnCooldownDone runs
//! before the frame hides, which it does not when the handler starts it again.

use super::countdown;
use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::env_events::fire_script_handler_state;
use crate::lua_api::frame::methods::core_state;
use crate::lua_api::frame::methods::core_state::visibility::show_or_hide;
use crate::lua_api::frame::methods::methods_helpers::{
    can_change_protected_state_for, emit_addon_action_blocked,
};
use crate::lua_api::frame::methods::secret_origin::require_readable;
use crate::lua_api::frame::methods::widgets::shared::{animation_group_id_for_frame, val_to_f64};
use crate::lua_api::globals::lua_duration_object::{
    duration_has_secret_values, read_cooldown_widget_timing,
};
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, call_function_state, frame_id_from_stack,
};
use crate::lua_bridge::stack_val;
use crate::widget::Frame;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

// R88h198: these native setters show an active timer and hide the child on Clear. Wrath shows and
// hides the widget in Lua. See `docs/specs/toy-cooldown-visibility.md`.
const UPDATE_COOLDOWN_VISIBILITY: bool = !matches!(ACTIVE, ClientProfile::Wrath);

/// `GetTime()`.
fn clock(state: &LuaState) -> LuaResult<f64> {
    Ok(borrow_state(state)?.clock_elapsed().as_secs_f64())
}

fn store_timing(frame: &mut Frame, [start, duration, mod_rate]: [f64; 3], secret: bool) {
    frame.cooldown_start = start;
    frame.cooldown_duration = duration;
    frame.cooldown_display_duration_ms = duration.max(0.0) * 1000.0;
    frame.cooldown_mod_rate = if mod_rate > 0.0 { mod_rate } else { 1.0 };
    frame.cooldown_active = duration > 0.0;
    frame.secret_timing = secret;
}

/// Start a cooldown with `[start, duration, modRate]`. A duration of 0 clears it: Blizzard's
/// garrison code calls `SetCooldownDuration(0)` and `SetCooldownUNIX(0, 0)` for that.
fn start(state: &mut LuaState, id: u64, timing: [f64; 3], secret: bool) -> LuaResult<u32> {
    let now = clock(state)?;
    if let Some(frame) = borrow_state_mut(state)?.widgets.get_mut_visual(id) {
        store_timing(frame, timing, secret);
        // A paused cooldown shows the moment at which it was set.
        // `CooldownFrame_SetDisplayAsPercentage` pauses first and sets the times afterwards.
        frame.cooldown_paused_at = frame.cooldown_paused_at.map(|_| now);
    }
    update_visibility(state, timing[1] > 0.0)?;
    Ok(0)
}

fn update_visibility(state: &mut LuaState, shown: bool) -> LuaResult<()> {
    if !UPDATE_COOLDOWN_VISIBILITY {
        return Ok(());
    }
    if shown {
        core_state::show(state)?;
    } else {
=======
//! Native cooldown timing: the rules that all setters share, and the end of a
//! cooldown. See `docs/specs/toy-cooldown-visibility.md`.

use super::{UPDATE_COOLDOWN_VISIBILITY, clear_cooldown_timing};
use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::env_events::fire_script_handler_state;
use crate::lua_api::frame::methods::core_state;
use crate::lua_api::methods::{borrow_state, borrow_state_mut};
use crate::widget::Frame;
use rilua::LuaResult;
use rilua::vm::state::LuaState;

/// The bling is a cooldown of this length: it runs for `BLING_SECONDS * mod_rate`.
pub(super) const BLING_SECONDS: f64 = 1.0;
/// 2^-22. A rate below it, also 0 or a negative one, counts as 1.
const SMALLEST_MOD_RATE: f64 = 1.0 / 4_194_304.0;
const SMALLEST_START: f64 = 0.001;
const CLAMP_EXPIRATION_START: bool = matches!(
    ACTIVE,
    ClientProfile::Retail | ClientProfile::Ptr | ClientProfile::WowForever
);

#[derive(Clone, Copy)]
pub(super) struct Timing {
    pub start: f64,
    pub duration: f64,
    pub mod_rate: f64,
    pub secret: bool,
    /// `start` is Unix time.
    pub unix: bool,
}

impl Timing {
    /// The duration that the widget stores: divided by the rate, in whole
    /// milliseconds, or in whole seconds for Unix time.
    fn stored_duration(&self) -> f64 {
        if self.unix {
            return (self.duration / self.mod_rate).round();
        }
        // The client uses 32-bit floats; f64 noise must not lose a millisecond.
        let milliseconds = f64::from((self.duration * 1000.0) as f32).trunc();
        (milliseconds / self.mod_rate).round() / 1000.0
    }
}

fn normalize_mod_rate(rate: f64) -> f64 {
    if rate >= SMALLEST_MOD_RATE { rate } else { 1.0 }
}

/// The start of a cooldown that was given by its end. Retail keeps the start
/// above 0 and the end unchanged.
pub(super) fn clamp_start(mut timing: Timing) -> Timing {
    if CLAMP_EXPIRATION_START && timing.duration > 0.0 && timing.start <= 0.0 {
        timing.duration += timing.start - SMALLEST_START;
        timing.start = SMALLEST_START;
    }
    timing
}

/// The start of a cooldown that starts now. 0 means "no start", so keep above it.
pub(super) fn start_now(state: &LuaState) -> LuaResult<f64> {
    let now = borrow_state(state)?.clock_elapsed().as_secs_f64();
    Ok(now.max(SMALLEST_START))
}

/// Apply one set. A duration of 0 or less ends the cooldown; a start of 0 with
/// a duration does nothing. The widget is at stack index 1.
pub(super) fn set_timing(state: &mut LuaState, id: u64, mut timing: Timing) -> LuaResult<()> {
    timing.mod_rate = normalize_mod_rate(timing.mod_rate);
    if timing.stored_duration() <= 0.0 {
        finish_by_setter(state, id, timing.secret)
    } else if timing.start != 0.0 {
        start_cooldown(state, id, timing)
    } else {
        keep_secret_mark(state, id, timing.secret)
    }
}

/// A set that does nothing still marks a secret input: public times would tell
/// that the secret value was 0.
pub(super) fn keep_secret_mark(state: &LuaState, id: u64, secret: bool) -> LuaResult<()> {
    if secret && let Some(frame) = borrow_state_mut(state)?.widgets.get_mut(id) {
        frame.secret_timing = true;
    }
    Ok(())
}

/// Show in the call, also when the time is already over.
fn start_cooldown(state: &mut LuaState, id: u64, timing: Timing) -> LuaResult<()> {
    let mut sim = borrow_state_mut(state)?;
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.secret_timing = timing.secret;
        frame.cooldown_bling_end = None;
        frame.cooldown_unix = timing.unix;
        frame.cooldown_start = timing.start;
        frame.cooldown_duration = timing.stored_duration();
        frame.cooldown_mod_rate = timing.mod_rate;
        let shown_seconds = if timing.unix {
            frame.cooldown_duration
        } else {
            timing.duration
        };
        frame.cooldown_display_duration_ms = shown_seconds * 1000.0;
    }
    if UPDATE_COOLDOWN_VISIBILITY {
        sim.widgets.arm_cooldown(id);
        drop(sim);
        core_state::show(state)?;
    }
    Ok(())
}

/// The values go to 0 now; the next update hides the widget.
fn finish_by_setter(state: &mut LuaState, id: u64, secret: bool) -> LuaResult<()> {
    let mut sim = borrow_state_mut(state)?;
    let now = sim.clock_elapsed().as_secs_f64();
    let Some(frame) = sim.widgets.get_mut_visual(id) else {
        return Ok(());
    };
    if frame.cooldown_bling_end.is_some() {
        return Ok(());
    }
    // The Wrath Lua hides the widget itself, so nothing would end a bling there.
    let was_active = UPDATE_COOLDOWN_VISIBILITY && frame.cooldown_duration != 0.0;
    end_timing(frame, was_active.then_some(now));
    frame.secret_timing = secret;
    if UPDATE_COOLDOWN_VISIBILITY {
        sim.widgets.arm_cooldown(id);
    }
    Ok(())
}

/// Zero the values. `bling_from` is the time when an active cooldown ended; a
/// bling starts then, with the rate of that cooldown.
fn end_timing(frame: &mut Frame, bling_from: Option<f64>) {
    let (secret, mod_rate) = (frame.secret_timing, frame.cooldown_mod_rate);
    clear_cooldown_timing(frame);
    frame.secret_timing = secret;
    if let Some(now) = bling_from
        && frame.cooldown_draw_bling
        && frame.cooldown_bling_texture.is_some()
    {
        frame.cooldown_start = now;
        frame.cooldown_mod_rate = mod_rate;
        frame.cooldown_bling_end = Some(now + BLING_SECONDS * mod_rate);
    }
}

/// `Clear`: zero and hide in the call, without `OnCooldownDone`.
pub(super) fn clear_widget(state: &mut LuaState, id: u64) -> LuaResult<()> {
    {
        let mut sim = borrow_state_mut(state)?;
        if let Some(frame) = sim.widgets.get_mut_visual(id) {
            clear_cooldown_timing(frame);
        }
        sim.widgets.disarm_cooldown(id);
    }
    if UPDATE_COOLDOWN_VISIBILITY {
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        core_state::hide(state)?;
    }
    Ok(())
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// The frame of a protected method, unless the caller may not change it now.
fn changeable_frame(state: &mut LuaState, method: &str) -> LuaResult<Option<u64>> {
    let id = frame_id_from_stack(state, 1)?;
    if can_change_protected_state_for(state, id) {
        return Ok(Some(id));
    }
    emit_addon_action_blocked(state, id, method);
    Ok(None)
}

/// The numbers from the second argument on, and whether one of them is secret.
fn read_numbers<const COUNT: usize>(state: &LuaState) -> LuaResult<([f64; COUNT], bool)> {
    let mut numbers = [0.0; COUNT];
    let mut secret = false;
    for (index, number) in (2..).zip(&mut numbers) {
        let input = stack_val(state, index);
        #[cfg(feature = "retail-12-0-5")]
        let input = {
            secret |= rilua::table_security::is_secret_value(state, input);
            rilua::table_security::unwrap_secret(state, input)?
        };
        *number = val_to_f64(input);
    }
    Ok((numbers, secret))
}

pub(super) fn set_cooldown(state: &mut LuaState) -> LuaResult<u32> {
    let Some(id) = changeable_frame(state, "SetCooldown")? else {
        return Ok(0);
    };
    let (timing, secret) = read_numbers(state)?;
    start(state, id, timing, secret)
}

/// INFERRED, not measured: the widget keeps the start in the time of `GetTime()`.
pub(super) fn set_cooldown_unix(state: &mut LuaState) -> LuaResult<u32> {
    let Some(id) = changeable_frame(state, "SetCooldownUNIX")? else {
        return Ok(0);
    };
    let ([unix_start, duration, mod_rate], secret) = read_numbers(state)?;
    let elapsed = borrow_state(state)?.unix_time().as_secs_f64() - unix_start;
    let timing = [clock(state)? - elapsed, duration, mod_rate];
    start(state, id, timing, secret)
}

pub(super) fn set_cooldown_from_expiration_time(state: &mut LuaState) -> LuaResult<u32> {
    let Some(id) = changeable_frame(state, "SetCooldownFromExpirationTime")? else {
        return Ok(0);
    };
    let ([expiration, duration, mod_rate], secret) = read_numbers(state)?;
    let timing = [expiration - duration, duration, mod_rate];
    start(state, id, timing, secret)
}

/// The cooldown starts now: Blizzard's encounter timeline passes the time that is left.
pub(super) fn set_cooldown_duration(state: &mut LuaState) -> LuaResult<u32> {
    let Some(id) = changeable_frame(state, "SetCooldownDuration")? else {
        return Ok(0);
    };
    let ([duration, mod_rate], secret) = read_numbers(state)?;
    let timing = [clock(state)?, duration, mod_rate];
    start(state, id, timing, secret)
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
    let Some(id) = changeable_frame(state, "SetCooldownFromDurationObject")? else {
        return Ok(0);
    };
    let object = stack_val(state, 2);
    let secret = duration_has_secret_values(state, object);
    if let Some(timing) = read_duration_object(state, object, secret)? {
        return start(state, id, timing, secret);
    }
    if matches!(stack_val(state, 3), Val::Bool(false)) {
        // A public readout would distinguish a secret zero from a nonzero input.
        if let Some(frame) = borrow_state_mut(state)?.widgets.get_mut_visual(id) {
            frame.secret_timing |= secret && ACTIVE.uses_retail_model();
        }
        return Ok(0);
    }
    clear_timing(state, id, secret)?;
    Ok(0)
}

/// Start, duration and rate, or nothing when the duration is zero.
fn read_duration_object(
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
        Val::Bool(false) => Ok(Some([
            read_duration_number(state, object, "GetStartTime")?,
            read_duration_number(state, object, "GetTotalDuration")?,
            read_duration_number(state, object, "GetModRate")?,
        ])),
        _ => Err(rilua::runtime_error("IsZero must return a boolean")),
    }
}

fn clear_timing(state: &mut LuaState, id: u64, secret: bool) -> LuaResult<()> {
    if let Some(frame) = borrow_state_mut(state)?.widgets.get_mut_visual(id) {
        store_timing(frame, [0.0, 0.0, 1.0], secret);
    }
    update_visibility(state, false)
}

pub(in crate::lua_api::frame::methods::widgets) fn clear(state: &mut LuaState) -> LuaResult<u32> {
    if let Some(id) = changeable_frame(state, "Clear")? {
        clear_timing(state, id, false)?;
    }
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
    let now = sim.clock_elapsed().as_secs_f64();
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.set_cooldown_paused(paused, now);
    }
    Ok(0)
}

/// Once per frame, after its scripts: write the countdown numbers and end what is over.
pub(crate) fn tick_cooldowns(state: &mut LuaState) -> crate::Result<()> {
    let (now, ids) = {
        let sim = borrow_state(state)?;
        let runs = |id: &u64| {
            let active = sim
                .widgets
                .get(*id)
                .is_some_and(|frame| frame.cooldown_active);
            active && sim.widgets.is_ancestor_visible(*id)
        };
        let mut ids: Vec<u64> = sim.widgets.cooldown_ids().filter(runs).collect();
        ids.sort_unstable();
        (sim.clock_elapsed().as_secs_f64(), ids)
    };
    for id in ids {
        let progress = match borrow_state(state)?.widgets.get(id) {
            Some(frame) if frame.cooldown_active => frame.cooldown_progress(now),
            // The handler of another cooldown stopped this one.
            _ => continue,
        };
        if progress.is_some() {
            countdown::update_numbers(state, id, now)?;
        } else {
            finish(state, id)?;
        }
    }
    Ok(())
}

fn finish(state: &mut LuaState, id: u64) -> crate::Result<()> {
    if let Some(frame) = borrow_state_mut(state)?.widgets.get_mut_visual(id) {
        frame.cooldown_active = false;
    }
    fire_script_handler_state(state, id, "OnCooldownDone", Vec::new())?;
    let runs_again = borrow_state(state)?
        .widgets
        .get(id)
        .is_some_and(|frame| frame.cooldown_active);
    if UPDATE_COOLDOWN_VISIBILITY && !runs_again {
        show_or_hide(state, id, false)?;
    }
    Ok(())
=======
#[derive(Clone, Copy)]
enum Due {
    /// The time of a running cooldown is over.
    Expired,
    /// A set without duration, or a finished bling, waits to hide.
    Ended,
}

/// Update the cooldowns that run or wait to hide. Idle cooldowns are not in
/// that set.
pub(crate) fn tick_cooldowns(state: &mut LuaState) -> LuaResult<()> {
    for id in due_cooldowns(state)? {
        // A handler that ran earlier in this tick can restart or hide this one.
        match due_now(state, id)? {
            Some(Due::Expired) => expire(state, id)?,
            Some(Due::Ended) => hide_ended(state, id)?,
            None => {}
        }
    }
    Ok(())
}

/// What a widget waits for now. Only visible widgets expire.
fn due_now(state: &LuaState, id: u64) -> LuaResult<Option<Due>> {
    let sim = borrow_state(state)?;
    let now = sim.clock_elapsed().as_secs_f64();
    let due = sim.widgets.get(id).and_then(|frame| due_of(frame, now));
    Ok(due.filter(|_| sim.widgets.is_ancestor_visible(id)))
}

fn due_of(frame: &Frame, now: f64) -> Option<Due> {
    if let Some(bling_end) = frame.cooldown_bling_end {
        return (now >= bling_end).then_some(Due::Ended);
    }
    if frame.cooldown_duration <= 0.0 {
        return Some(Due::Ended);
    }
    let elapsed = frame.cooldown_elapsed_since_start(now);
    (!frame.cooldown_paused && elapsed >= frame.cooldown_duration).then_some(Due::Expired)
}

/// The visible widgets that are due. A hidden widget that only waits to hide
/// leaves the set.
fn due_cooldowns(state: &mut LuaState) -> LuaResult<Vec<u64>> {
    let mut sim = borrow_state_mut(state)?;
    let now = sim.clock_elapsed().as_secs_f64();
    let (mut due, mut idle) = (Vec::new(), Vec::new());
    for id in sim.widgets.armed_cooldown_ids() {
        let Some(frame) = sim.widgets.get(id) else {
            idle.push(id);
            continue;
        };
        match due_of(frame, now) {
            Some(_) if sim.widgets.is_ancestor_visible(id) => due.push(id),
            Some(Due::Ended) if !frame.visible => idle.push(id),
            _ => {}
        }
    }
    for id in idle {
        sim.widgets.disarm_cooldown(id);
    }
    Ok(due)
}

/// `OnCooldownDone` comes first, then the hide (and `OnHide`).
fn expire(state: &mut LuaState, id: u64) -> LuaResult<()> {
    {
        let mut sim = borrow_state_mut(state)?;
        let now = sim.clock_elapsed().as_secs_f64();
        if let Some(frame) = sim.widgets.get_mut_visual(id) {
            end_timing(frame, Some(now));
        }
    }
    fire_script_handler_state(state, id, "OnCooldownDone", Vec::new())
        .map_err(|error| rilua::runtime_error(error.to_string()))?;
    hide_ended(state, id)
}

/// Keep the widget shown while a new cooldown or the bling runs. A cooldown
/// that `OnCooldownDone` set and that is already over is cleared.
fn hide_ended(state: &mut LuaState, id: u64) -> LuaResult<()> {
    {
        let mut sim = borrow_state_mut(state)?;
        let now = sim.clock_elapsed().as_secs_f64();
        match sim.widgets.get(id).map(|frame| due_of(frame, now)) {
            Some(None) => return Ok(()),
            Some(Some(Due::Expired)) => {
                if let Some(frame) = sim.widgets.get_mut_visual(id) {
                    end_timing(frame, None);
                }
            }
            Some(Some(Due::Ended)) | None => {}
        }
        sim.widgets.disarm_cooldown(id);
    }
    core_state::visibility::show_or_hide(state, id, false)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}
