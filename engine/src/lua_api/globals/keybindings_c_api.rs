//! `C_KeyBindings`: what the binding files say about a command, and the command of a key.

use super::binding_rows;
use crate::c_api::helpers::{ensure_namespace, global_val, set_table_array};
use crate::lua_api::methods::{borrow_state, create_string, create_table};
use crate::lua_bridge::{FromStack, IntoStack, table_set_rust_fn_static};
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

/// The index of a command for `GetBinding`.
fn get_binding_index(state: &mut LuaState) -> LuaResult<u32> {
    let action = String::from_stack(state, 1)?;
    let index = {
        let sim = borrow_state(state)?;
        let rows = binding_rows(&sim.keybindings);
        rows.iter().position(|(existing, _)| *existing == action)
    };
    state.push(index.map_or(Val::Nil, |index| Val::Num(index as f64 + 1.0)));
    Ok(1)
}

/// INFERRED: nil for a command that no binding file declares.
fn get_binding_context_for_action(state: &mut LuaState) -> LuaResult<u32> {
    let action = String::from_stack(state, 1)?;
    let context = {
        let sim = borrow_state(state)?;
        let command = sim.keybindings.command(&action);
        command.map(|command| command.context)
    };
    state.push(context.map_or(Val::Nil, |context| Val::Num(f64::from(context))));
    Ok(1)
}

fn get_custom_binding_type(state: &mut LuaState) -> LuaResult<u32> {
    let index = i32::from_stack(state, 1)?;
    let custom_type = {
        let sim = borrow_state(state)?;
        let bindings = &sim.keybindings;
        let row = binding_rows(bindings)
            .get(index.wrapping_sub(1) as usize)
            .copied();
        row.and_then(|(action, _)| bindings.command(action)?.custom_type)
    };
    state.push(custom_type.map_or(Val::Nil, |id| Val::Num(f64::from(id))));
    Ok(1)
}

/// The tags are names of global strings. INFERRED: the panel gets the strings, and nil for a
/// command without tags.
fn get_search_tags_for_action(state: &mut LuaState) -> LuaResult<u32> {
    let action = String::from_stack(state, 1)?;
    let tags = {
        let sim = borrow_state(state)?;
        let command = sim.keybindings.command(&action);
        command.map_or_else(Vec::new, |command| command.search_tags.clone())
    };
    if tags.is_empty() {
        state.push(Val::Nil);
        return Ok(1);
    }
    let table = create_table(state);
    // On the stack, the table is safe from the collector.
    state.push(table);
    for (index, tag) in tags.iter().enumerate() {
        let text = match global_val(state, tag) {
            text @ Val::Str(_) => text,
            _ => create_string(state, tag),
        };
        set_table_array(state, table, index as i64 + 1, text);
    }
    Ok(1)
}

/// The command that a key press runs in a context, by default in the active ones.
fn get_binding_by_key(state: &mut LuaState) -> LuaResult<u32> {
    let key = String::from_stack(state, 1)?;
    let context = Option::<i32>::from_stack(state, 2)?;
    let action = {
        let sim = borrow_state(state)?;
        let action = sim.keybindings.triggered_action(&key, context);
        action.map(str::to_string)
    };
    match action {
        Some(action) => create_string(state, &action).into_stack(state),
        None => Val::Nil.into_stack(state),
    }
}

pub(super) fn register_c_keybindings_namespace(lua: &mut rilua::Lua) -> LuaResult<()> {
    let state = lua.state_mut();
    let ns = ensure_namespace(state, "C_KeyBindings")?;
    for (name, function) in [
        ("GetBindingIndex", get_binding_index as rilua::RustFn),
        ("GetBindingContextForAction", get_binding_context_for_action),
        ("GetCustomBindingType", get_custom_binding_type),
        ("GetSearchTagsForAction", get_search_tags_for_action),
        ("GetBindingByKey", get_binding_by_key),
    ] {
        table_set_rust_fn_static(state, ns, name, function)?;
    }
    crate::c_api::turn_strafe::register(state, ns)
}
