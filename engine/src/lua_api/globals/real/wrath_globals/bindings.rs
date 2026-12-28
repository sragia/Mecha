//! Key binding panel of Wrath: rows of the client's Bindings.xml.

use super::{Aliases, Functions};
use crate::lua_api::methods::{borrow_state, create_string};
use crate::lua_bridge::FromStack;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

pub(super) const FUNCTIONS: Functions = &[
    ("GetBinding", get_binding),
    ("GetBindingByKey", get_binding_by_key),
    ("GetNumBindings", get_num_bindings),
];

pub(super) const ALIASES: Aliases = &[];

fn get_num_bindings(state: &mut LuaState) -> LuaResult<u32> {
    let count = borrow_state(state)?.keybindings.declared_rows.len();
    state.push(Val::Num(count as f64));
    Ok(1)
}

/// `command, key1, key2`. Other clients have the category as second return.
fn get_binding(state: &mut LuaState) -> LuaResult<u32> {
    let index = i32::from_stack(state, 1)?;
    let row = {
        let sim = borrow_state(state)?;
        let bindings = &sim.keybindings;
        let command = usize::try_from(index.saturating_sub(1))
            .ok()
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
            .and_then(|index| Some(bindings.declared_rows.get(index)?.name.clone()));
=======
            .and_then(|index| bindings.declared_rows.get(index))
            .map(|row| row.command.clone());
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        command.map(|command| {
            let mut keys = bindings.keys_for_action(&command).map(str::to_string);
            let (key1, key2) = (keys.next(), keys.next());
            drop(keys);
            [Some(command), key1, key2]
        })
    };
    let Some(row) = row else {
        return Ok(0);
    };
    for text in row {
        let value = text.map_or(Val::Nil, |text| create_string(state, &text));
        state.push(value);
    }
    Ok(3)
}

/// The command of a key, or nil.
fn get_binding_by_key(state: &mut LuaState) -> LuaResult<u32> {
    let key = String::from_stack(state, 1)?;
    let command = {
        let sim = borrow_state(state)?;
        let command = sim.keybindings.effective_action(&key, None);
        command.map(str::to_string)
    };
    let value = command.map_or(Val::Nil, |command| create_string(state, &command));
    state.push(value);
    Ok(1)
}
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
=======

fn get_current_binding_set(state: &mut LuaState) -> LuaResult<u32> {
    let character = borrow_state(state)?.keybindings.has_character_set();
    state.push(Val::Num(if character { CHARACTER } else { ACCOUNT }));
    Ok(1)
}

/// The current set changes when it is saved, not when it is loaded
/// (Blizzard_BindingUI.xml:475-486).
fn save_binding_set(state: &mut LuaState) -> LuaResult<u32> {
    if stack_val(state, 1) == Val::Num(CHARACTER) {
        borrow_state_mut(state)?.keybindings.save_character();
        return Ok(0);
    }
    borrow_state_mut(state)?.keybindings.delete_character();
    save_bindings(state)
}

fn load_binding_set(state: &mut LuaState) -> LuaResult<u32> {
    if stack_val(state, 1) != Val::Num(CHARACTER) {
        return load_bindings(state);
    }
    borrow_state_mut(state)?.keybindings.restore_saved_set();
    fire_named_event_state(state, "UPDATE_BINDINGS", &[]);
    Ok(0)
}
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
