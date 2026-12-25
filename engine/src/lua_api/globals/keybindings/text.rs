//! Names of keys as the player reads them: `GetBindingText` and `|KB<COMMAND>|k` in texts.

use super::keys_of;
use crate::key_names::{KeyChord, Modifier};
use crate::lua_api::methods::{borrow_state, create_string, table_get, val_to_string};
use crate::lua_bridge::{FromStack, IntoStack, stack_val};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};
use std::collections::{HashMap, HashSet};

/// `GetBindingText(key [, abbreviate])`. INFERRED: 0 means false.
pub(super) fn get_binding_text(state: &mut LuaState) -> LuaResult<u32> {
    let key = Option::<String>::from_stack(state, 1)?;
    let abbreviate = match stack_val(state, 2) {
        Val::Nil | Val::Bool(false) => false,
        Val::Num(number) => number != 0.0,
        _ => true,
    };
    let text = key.map_or_else(String::new, |key| binding_text(state, &key, abbreviate));
    create_string(state, &text).into_stack(state)
}

fn binding_text(state: &mut LuaState, key: &str, abbreviate: bool) -> String {
    let chord = KeyChord::parse(key);
    let suffix = if abbreviate { "_ABBR" } else { "" };
    let mut parts = Vec::new();
    for modifier in chord.modifiers.held() {
        let name = platform_name(modifier.name());
        let text = global_text(state, &format!("{name}_KEY_TEXT{suffix}"));
        parts.push(text.unwrap_or(name));
    }
    parts.push(key_text(state, &chord.key));
    parts.join("-")
}

/// The global strings `KEY_<name>_MAC` and `KEY_<name>`, for a modifier on its own such as
/// LSHIFT `<name>_KEY_TEXT`, otherwise the name itself.
fn key_text(state: &mut LuaState, key: &str) -> String {
    let mac = cfg!(target_os = "macos").then(|| format!("KEY_{key}_MAC"));
    let names = mac.into_iter().chain([
        format!("KEY_{key}"),
        format!("{}_KEY_TEXT", platform_name(key)),
    ]);
    for name in names {
        if let Some(text) = global_text(state, &name) {
            return text;
        }
    }
    key.to_string()
}

/// The Meta key is Cmd on a Mac and the Windows key elsewhere.
fn platform_name(key: &str) -> String {
    let meta = if cfg!(target_os = "macos") {
        "CMD"
    } else {
        "WIN"
    };
    key.replace(Modifier::Meta.name(), meta)
}

fn global_text(state: &mut LuaState, name: &str) -> Option<String> {
    let value = table_get(state, Val::Table(state.global), name);
    val_to_string(state, value)
}

/// Tell the text code which key each command shows for `|KB<COMMAND>|k`: its first one.
pub(crate) fn publish_key_names(state: &mut LuaState) -> LuaResult<()> {
    let keys: Vec<(String, String)> = {
        let sim = borrow_state(state)?;
        let bindings = &sim.keybindings;
        let commands: HashSet<_> = (bindings.base().iter())
            .map(|entry| entry.action.as_str())
            .collect();
        let keys = commands.into_iter().filter_map(|command| {
            let key = keys_of(bindings, command, false).next()?;
            Some((command.to_string(), key.to_string()))
        });
        keys.collect()
    };
    let names: HashMap<_, _> = (keys.into_iter())
        .map(|(command, key)| (command, binding_text(state, &key, false)))
        .collect();
    let unbound = global_text(state, "NOT_BOUND");
    sim_render::wow_markup::set_key_names(names, unbound);
    Ok(())
}
