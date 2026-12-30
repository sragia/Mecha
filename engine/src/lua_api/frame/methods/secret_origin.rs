//! Bounded secret-origin widget policy; not general secret-aspect enforcement.

use crate::lua_api::methods::borrow_state;
use crate::widget::{Frame, WidgetRegistry};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};

pub(crate) fn require_readable(state: &LuaState, secret: bool) -> LuaResult<()> {
    if secret && !rilua::table_security::can_access_secrets(state) {
        return Err(runtime_error(
            "secret-origin widget readout requires an untainted caller",
        ));
    }
    Ok(())
}

/// Only VM-authenticated wrappers are decoded; plain coercion stays with each API.
pub(crate) fn unwrap_input(state: &LuaState, value: Val) -> LuaResult<(Val, bool)> {
    if !cfg!(feature = "forbidden-aspects") {
        return Ok((value, false));
    }
    let secret = rilua::table_security::is_secret_value(state, value);
    let value = rilua::table_security::unwrap_secret(state, value)?;
    Ok((value, secret))
}

/// Authenticate receiver, named arguments and extras before any validation.
/// Replace call-stack inputs only after the entire list authenticates.
pub(crate) fn authenticate_retail_arguments(state: &mut LuaState) -> LuaResult<bool> {
    if !cfg!(feature = "retail-12-0-7") {
        return Ok(false);
    }
    let values = state.stack[state.base..state.top]
        .iter()
        .map(|value| {
            let secret = rilua::table_security::is_secret_value(state, *value);
            let plain = rilua::table_security::unwrap_secret(state, *value)?;
            Ok((plain, secret))
        })
        .collect::<LuaResult<Vec<_>>>()?;
    // INFERRED: accepted extra secret arguments also contribute to the aspect.
    let secret = values.iter().skip(1).any(|(_, secret)| *secret);
    for (index, (value, _)) in values.into_iter().enumerate() {
        state.stack_set(state.base + index, value);
    }
    Ok(secret)
}

/// Addon code can't ask where a region is whose anchors lead to a nameplate. VERIFIED for
/// `GetPoint`, `GetRect`, `GetScaledRect`, `GetLeft`, `GetRight`, `GetTop`, `GetCenter` and
/// `IsMouseOver` by error reports of 2026, such as `StatusBar:GetPoint(): Action[FrameMeasurement]
/// failed because[Can't measure restricted regions]: attempted from: StatusBar:GetPoint().` and
/// then the name of the addon. The size can be read, and the number of points (Blizzard's secure
/// frame handles check only `GetRect` and `GetPoint`).
pub(crate) fn require_measurable(state: &LuaState, id: u64, method: &str) -> LuaResult<()> {
    use crate::lua_api::frame::methods::core_state::identity::object_label;
    if rilua::api::stack_taint_origin(state).is_none() {
        return Ok(());
    }
    let label = {
        let sim = borrow_state(state)?;
        if !sim.widgets.is_anchoring_restricted(id) {
            return Ok(());
        }
        object_label(&sim, id)
    };
    let reason = format!(
        "Action[FrameMeasurement] failed because[Can't measure restricted regions]: attempted from: {label}:{method}()."
    );
    Err(crate::lua_api::taint::method_error(
        state, &label, method, &reason,
    ))
}

pub(crate) fn require_geometry_readable(state: &LuaState, id: u64) -> LuaResult<()> {
    if rilua::table_security::can_access_secrets(state) {
        return Ok(());
    }
    let secret = geometry_is_secret(state, id)?;
    require_readable(state, secret)
}

/// Conservative guess: geometry depends on both parent and relative-anchor geometry.
pub(crate) fn geometry_is_secret(state: &LuaState, start: u64) -> LuaResult<bool> {
    let sim = borrow_state(state)?;
    let mut pending = vec![start];
    let mut visited = std::collections::HashSet::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        let Some(frame) = sim.widgets.get(id) else {
            continue;
        };
        if frame.secret_width || frame.secret_height || !frame.secret_anchor_points.is_empty() {
            return Ok(true);
        }
        // A client gives secret positions and sizes for a frame that hangs on a FontString
        // with secret text (12.2.0.71601).
        if id != start && frame.has_secret_text_size() {
            return Ok(true);
        }
        if shows_secret_bar_value(&sim.widgets, frame) {
            return Ok(true);
        }
        pending.extend(frame.parent_id);
        pending.extend(
            frame
                .anchors
                .iter()
                .filter_map(|anchor| anchor.relative_to_id.map(|id| id as u64)),
        );
    }
    Ok(false)
}

/// The arguments of `OnSizeChanged`. INFERRED: as secret as what `GetSize` returns to addons. New
/// values are on the stack; the caller resets its top.
pub(crate) fn size_arguments(state: &mut LuaState, id: u64, size: [f32; 2]) -> LuaResult<Vec<Val>> {
    use rilua::table_security::{secret_caps, wrap_secret_with_caps};
    let secret = cfg!(feature = "secret-rules") && geometry_is_secret(state, id)?;
    let argument = |side: f32| {
        let side = Val::Num(f64::from(side));
        if !secret {
            return side;
        }
        let side = wrap_secret_with_caps(state, side, secret_caps::NONE);
        state.push(side);
        side
    };
    Ok(size.into_iter().map(argument).collect())
}

/// INFERRED: the texture of a linear bar is as long as the value is large, so with a secret value
/// its size, place and coordinates are secret, and so is what hangs on it. A radial bar has "the
/// managed texture's radial progress fill percent" instead.
pub(crate) fn shows_secret_bar_value(widgets: &WidgetRegistry, texture: &Frame) -> bool {
    cfg!(feature = "secret-rules")
        && crate::layout::bar_of_texture(widgets, texture).is_some_and(|bar| {
            !bar.statusbar_radial && crate::lua_api::secret_boundary::bar_value_is_secret(bar)
        })
}

pub(crate) fn require_texture_readable(state: &LuaState, id: u64) -> LuaResult<()> {
    let secret = borrow_state(state)?
        .widgets
        .get(id)
        .is_some_and(|frame| frame.secret_texture);
    require_readable(state, secret)
}

pub(crate) fn require_timing_readable(state: &LuaState, id: u64) -> LuaResult<()> {
    let secret = borrow_state(state)?
        .widgets
        .get(id)
        .is_some_and(|frame| frame.secret_timing);
    require_readable(state, secret)
}

pub(crate) fn require_text_readable(state: &LuaState, id: u64) -> LuaResult<()> {
    let secret = borrow_state(state)?
        .widgets
        .get(id)
        .is_some_and(|frame| frame.secret_text);
    require_readable(state, secret)
}

pub(crate) fn require_shown_readable(state: &LuaState, id: u64, ancestors: bool) -> LuaResult<()> {
    if rilua::table_security::can_access_secrets(state) {
        return Ok(());
    }
    let sim = borrow_state(state)?;
    let mut current = Some(id);
    while let Some(frame) = current.and_then(|id| sim.widgets.get(id)) {
        require_readable(state, frame.secret_shown)?;
        if !ancestors {
            break;
        }
        current = frame.parent_id;
    }
    Ok(())
}
