//! Resolves portrait art from simulator observations and the current unit.

use crate::lua_api::globals::{targeting_verbs::resolve_unit_snapshot, unit_misc};
use crate::lua_api::methods::{borrow_state, call_function_state, create_string};
use crate::lua_bridge::{FromStack, stack_val};
use crate::texture::portrait::portrait_path;
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

pub(crate) fn register(lua: &mut rilua::Lua) -> crate::Result<()> {
    // Retail UnitDocumentation.lua:563–572; Forever:572–581.
    LuaApiMut::register_function(lua, "SetPortraitTexture", set_unit_portrait)?;
    // Retail UnitDocumentation.lua:575–583; Forever:584–592.
    LuaApiMut::register_function(
        lua,
        "SetPortraitTextureFromCreatureDisplayID",
        set_creature_portrait,
    )?;
    Ok(())
}

fn set_unit_portrait(state: &mut LuaState) -> LuaResult<u32> {
    let texture = stack_val(state, 1);
    if matches!(texture, Val::Nil) {
        return Ok(0);
    }
    let unit = Option::<String>::from_stack(state, 2)?.unwrap_or_default();
    let round = !matches!(stack_val(state, 3), Val::Bool(true));
    let (file, class) = if unit_misc::unit_identity_is_secret(state, &unit)? {
        (None, None)
    } else {
        resolve_unit_art(state, &unit)?
    };
    apply_portrait(state, texture, file, class, round)
}

fn resolve_unit_art(
    state: &LuaState,
    unit: &str,
) -> LuaResult<(Option<u32>, Option<&'static str>)> {
    let sim = borrow_state(state)?;
    let file = unit_misc::existing_guid_for_unit(&sim, unit)
        .and_then(|guid| sim.unit_portraits.get(&guid).copied());
    let class = resolve_unit_snapshot(&sim, unit)
        .filter(|snapshot| snapshot.is_player)
        .map(|snapshot| crate::lua_api::game_data::class_info_by_index(snapshot.class_index).1);
    Ok((file, class))
}

fn set_creature_portrait(state: &mut LuaState) -> LuaResult<u32> {
    let texture = stack_val(state, 1);
    if matches!(texture, Val::Nil) {
        return Ok(0);
    }
    let display = Option::<u32>::from_stack(state, 2)?;
    let file = {
        let sim = borrow_state(state)?;
        display.and_then(|display| sim.creature_portraits.get(&display).copied())
    };
    apply_portrait(state, texture, file, None, true)
}

/// The texture coordinates stay as they are: the character micro button and the pet tab of the
/// character sheet set their crop once and show new portraits later.
fn apply_portrait(
    state: &mut LuaState,
    texture: Val,
    file: Option<u32>,
    class: Option<&str>,
    round: bool,
) -> LuaResult<u32> {
    let art = match file {
        Some(file) => Val::Num(file.into()),
        None => create_string(state, &portrait_path(class, round)),
    };
    let key = state.gc.intern_string_static(b"SetTexture");
    let setter = state.gettable(texture, Val::Str(key))?;
    call_function_state(state, setter, &[texture, art])?;
    Ok(0)
}
