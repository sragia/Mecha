//! `SetRadialProgressBar*` and the file of a VectorGraphics region.

use crate::layout::status_bar_value_fraction;
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, frame_id_from_stack, get_or_create_frame_fields, table_get,
    table_set,
};
use crate::lua_api::secret_boundary::has_secret_bar_value;
use crate::lua_bridge::stack_val;
use crate::widget::RadialProgress;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

fn fields(state: &mut LuaState) -> LuaResult<Val> {
    let id = frame_id_from_stack(state, 1)?;
    Ok(get_or_create_frame_fields(state, id))
}

fn change(state: &mut LuaState, set: fn(&mut RadialProgress, Val)) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let value = stack_val(state, 2);
    if let Some(texture) = borrow_state_mut(state)?.widgets.get_mut_visual(id) {
        set(texture.radial_progress.get_or_insert_default(), value);
    }
    Ok(0)
}

fn read(state: &mut LuaState, get: fn(RadialProgress) -> Val) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let radial = borrow_state(state)?
        .widgets
        .get(id)
        .and_then(|texture| texture.radial_progress);
    state.push(get(radial.unwrap_or_default()));
    Ok(1)
}

fn number(value: Val) -> f64 {
    match value {
        Val::Num(value) => f64::from(value as f32),
        _ => 0.0,
    }
}

/// MEASURED (12.2.0.71601, `radial.limits`): percent and offsets are float32 from 0 to 1.
fn fraction(value: Val) -> f64 {
    number(value).clamp(0.0, 1.0)
}

pub(super) fn clear_radial_progress_bar(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    if let Some(texture) = borrow_state_mut(state)?.widgets.get_mut_visual(id) {
        texture.radial_progress = None;
    }
    Ok(0)
}

pub(super) fn set_radial_progress_bar_percent(state: &mut LuaState) -> LuaResult<u32> {
    change(state, |radial, value| radial.percent = fraction(value))
}

/// A StatusBar in the radial mode works "by driving the managed texture's radial progress fill
/// percent" (Blizzard's API documentation).
pub(super) fn get_radial_progress_bar_percent(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let driven = {
        let sim = borrow_state(state)?;
        let parent = sim.widgets.get(id).and_then(|texture| texture.parent_id);
        parent
            .and_then(|parent| sim.widgets.get(parent))
            .filter(|bar| bar.statusbar_radial && bar.statusbar_bar_id == Some(id))
            .filter(|bar| !bar.statusbar_new_texture)
            .map(|bar| (bar.id, f64::from(status_bar_value_fraction(bar))))
    };
    let Some((bar, percent)) = driven else {
        return read(state, |radial| Val::Num(radial.percent));
    };
    let percent = if has_secret_bar_value(state, bar)? {
        rilua::table_security::wrap_host_secret_number(state, percent)
    } else {
        Val::Num(percent)
    };
    state.push(percent);
    Ok(1)
}

pub(super) fn set_radial_progress_bar_start_offset(state: &mut LuaState) -> LuaResult<u32> {
    change(state, |radial, value| radial.start_offset = fraction(value))
}

pub(super) fn get_radial_progress_bar_start_offset(state: &mut LuaState) -> LuaResult<u32> {
    read(state, |radial| Val::Num(radial.start_offset))
}

pub(super) fn set_radial_progress_bar_end_offset(state: &mut LuaState) -> LuaResult<u32> {
    change(state, |radial, value| radial.end_offset = fraction(value))
}

pub(super) fn get_radial_progress_bar_end_offset(state: &mut LuaState) -> LuaResult<u32> {
    read(state, |radial| Val::Num(radial.end_offset))
}

pub(super) fn set_radial_progress_bar_feather(state: &mut LuaState) -> LuaResult<u32> {
    change(state, |radial, value| radial.feather = number(value))
}

pub(super) fn get_radial_progress_bar_feather(state: &mut LuaState) -> LuaResult<u32> {
    read(state, |radial| Val::Num(radial.feather))
}

pub(super) fn set_radial_progress_bar_reverse(state: &mut LuaState) -> LuaResult<u32> {
    change(state, |radial, value| {
        radial.reverse = value == Val::Bool(true)
    })
}

pub(super) fn get_radial_progress_bar_reverse(state: &mut LuaState) -> LuaResult<u32> {
    read(state, |radial| Val::Bool(radial.reverse))
}

pub(super) fn clear_svg(state: &mut LuaState) -> LuaResult<u32> {
    let fields = fields(state)?;
    table_set(state, fields, "__svgFileID", Val::Nil);
    Ok(0)
}

pub(super) fn set_svg(state: &mut LuaState) -> LuaResult<u32> {
    let fields = fields(state)?;
    let file_id = match stack_val(state, 2) {
        Val::Num(value) => Val::Num(value),
        Val::Str(value) => Val::Str(value),
        _ => Val::Nil,
    };
    table_set(state, fields, "__svgFileID", file_id);
    Ok(0)
}

pub(super) fn get_svg_file_id(state: &mut LuaState) -> LuaResult<u32> {
    let fields = fields(state)?;
    let file_id = table_get(state, fields, "__svgFileID");
    state.push(file_id);
    Ok(1)
}

pub(super) fn has_svg(state: &mut LuaState) -> LuaResult<u32> {
    let fields = fields(state)?;
    let file_id = table_get(state, fields, "__svgFileID");
    state.push(Val::Bool(!matches!(file_id, Val::Nil)));
    Ok(1)
}
