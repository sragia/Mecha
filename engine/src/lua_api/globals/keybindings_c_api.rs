//! `C_KeyBindings`: what the binding files say about a command, and the command of a key.

use super::binding_rows;
use crate::c_api::helpers::{ensure_namespace, global_val, set_table_array};
use crate::lua_api::methods::{borrow_state, create_string, create_table};
use crate::lua_bridge::{FromStack, IntoStack, table_set_rust_fn_static};
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// The index of a command for `GetBinding`.
=======
use super::get_binding_by_key;

fn ensure_namespace_table(state: &mut LuaState, namespace: &'static str) -> GcRef<Table> {
    let key = state.gc.intern_string_static(namespace.as_bytes());
    let global = state.global;
    let existing = state
        .gc
        .tables
        .get(global)
        .map(|table| table.get_str(key, &state.gc.string_arena));
    if let Some(Val::Table(table_ref)) = existing {
        return table_ref;
    }

    let table = create_table(state);
    let Val::Table(table_ref) = table else {
        unreachable!("create_table must return a table");
    };
    if let Some(global_table) = state.gc.tables.get_mut(global) {
        let _ = global_table.raw_set(Val::Str(key), table, &state.gc.string_arena);
    }
    state.gc.barrier_back(global);
    table_ref
}

>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
fn get_binding_index(state: &mut LuaState) -> LuaResult<u32> {
    let action = String::from_stack(state, 1)?;
    let index = {
        let sim = borrow_state(state)?;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
        let rows = binding_rows(&sim.keybindings);
        rows.iter().position(|(existing, _)| *existing == action)
=======
        sim.keybindings
            .listed_rows()
            .iter()
            .position(|(existing, _)| *existing == action)
            .map(|index| index + 1)
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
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
