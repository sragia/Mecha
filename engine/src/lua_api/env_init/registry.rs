//! Registry tables, and the native functions that generated Lua code finds in the registry.

use crate::lua_api::frame::methods::widgets::texture_file_size;
use crate::lua_api::methods::{registry_set, registry_table_or_create};
use crate::lua_api::script_helpers::new_script_runner;
use rilua::LuaApiMut;
use std::cell::RefCell;
use std::rc::Rc;

use super::super::state::SimState;

/// Set up registry tables for event dispatch and taint fallback.
pub(super) fn init_registry_tables(
    lua: &mut rilua::Lua,
    state: &Rc<RefCell<SimState>>,
) -> crate::Result<()> {
    let lua_state = lua.state_mut();
    let _ = state;
    let _ = registry_table_or_create(lua_state, "__addon_names");
    let _ = registry_table_or_create(lua_state, "__addon_timing");
    let _ = registry_table_or_create(lua_state, "__event_individual");
    let _ = registry_table_or_create(lua_state, "__event_all");
    let _ = registry_table_or_create(lua_state, "__scripts");
    let _ = registry_table_or_create(lua_state, "__on_update_scripts");
    let _ = registry_table_or_create(lua_state, "__on_post_update_scripts");
    let _ = registry_table_or_create(lua_state, "__rilua_frame_envs");
    let _ = registry_table_or_create(lua_state, "__rilua_frame_fields");
    // Generated code takes it from the registry, because secure chunks have no `debug` in their
    // own environment.
    let run_script = new_script_runner(lua_state);
    registry_set(lua_state, "__wow_run_script", run_script);
    register_chained_script_builder(lua_state);
    register_registry_function(lua_state, "__wow_texture_file_size", texture_file_size);
    super::super::on_update::register(lua_state, state)
}

fn register_chained_script_builder(state: &mut rilua::vm::state::LuaState) {
    fn chain_scripts(state: &mut rilua::vm::state::LuaState) -> rilua::LuaResult<u32> {
        let first = state.stack_get(state.base);
        let second = state.stack_get(state.base + 1);
        let handler =
            crate::lua_api::script_helpers::build_chained_script_handler(state, first, second);
        state.push(handler);
        Ok(1)
    }

    register_registry_function(state, "__wow_chain_scripts", chain_scripts);
}

fn register_registry_function(
    state: &mut rilua::vm::state::LuaState,
    name: &'static str,
    function: rilua::vm::closure::RustFn,
) {
    use rilua::vm::closure::{Closure, RustClosure};

    let closure = Closure::Rust(RustClosure::new(function, name));
    let closure_ref = state.gc.alloc_closure(closure);
    registry_set(state, name, rilua::Val::Function(closure_ref));
}
