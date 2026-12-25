//! C_NamePlate permanent shim — 3D world nameplate rendering is out of scope before 12.2.
//!
//! Retail `GetNamePlateForUnit(unit)` returns a Frame rendered above the
//! unit's 3D model. The simulator has no 3D world nameplate renderer, so nil is
//! the correct "no plate is currently shown" signal for addon guards. Addon
//! iteration over `GetNamePlates()` receives an empty array.
//!
//! For 12.2 `lua_api::nameplates` has the frames.

use crate::c_api::ensure_namespace;
#[cfg(not(feature = "retail-12-2-0"))]
use crate::lua_api::methods::create_table;
use crate::lua_bridge::table_set_rust_fn_static;
use rilua::LuaResult;
use rilua::vm::state::LuaState;

#[cfg(feature = "retail-12-2-0")]
pub(crate) fn register_c_nameplate(state: &mut LuaState) -> LuaResult<()> {
    use crate::lua_api::nameplates::{get_all, get_for_unit};
    let table_ref = ensure_namespace(state, "C_NamePlate")?;
    table_set_rust_fn_static(state, table_ref, "GetNamePlateForUnit", get_for_unit)?;
    table_set_rust_fn_static(state, table_ref, "GetNamePlates", get_all)
}

#[cfg(not(feature = "retail-12-2-0"))]
pub(crate) fn register_c_nameplate(state: &mut LuaState) -> LuaResult<()> {
    let table_ref = ensure_namespace(state, "C_NamePlate")?;
    table_set_rust_fn_static(
        state,
        table_ref,
        "GetNamePlateForUnit",
        c_nameplate_get_nameplate_for_unit,
    )?;
    table_set_rust_fn_static(
        state,
        table_ref,
        "GetNamePlates",
        c_nameplate_get_nameplates,
    )?;
    table_set_rust_fn_static(
        state,
        table_ref,
        "SetNamePlateSize",
        c_nameplate_set_nameplate_size,
    )?;
    Ok(())
}

#[cfg(not(feature = "retail-12-2-0"))]
fn c_nameplate_get_nameplate_for_unit(_state: &mut LuaState) -> LuaResult<u32> {
    Ok(0)
}

#[cfg(not(feature = "retail-12-2-0"))]
fn c_nameplate_get_nameplates(state: &mut LuaState) -> LuaResult<u32> {
    let array = create_table(state);
    state.push(array);
    Ok(1)
}

#[cfg(not(feature = "retail-12-2-0"))]
fn c_nameplate_set_nameplate_size(_state: &mut LuaState) -> LuaResult<u32> {
    Ok(0)
}
