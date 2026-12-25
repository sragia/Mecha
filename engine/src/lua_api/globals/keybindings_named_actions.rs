//! Binding actions that name a spell, an item or a macro. Each one calls the
//! function that Blizzard's secure action button or `/use` calls.

use crate::client_profile::{ACTIVE, ClientProfile};
use crate::lua_api::methods::{create_string, table_get};
use crate::lua_api::script_helpers::run_script_state;
use rilua::Val;
use rilua::vm::state::LuaState;

/// Whether `action` is `SPELL x`, `ITEM x` or `MACRO x`.
pub(super) fn is_named_action(action: &str) -> bool {
    named_target(action).is_some()
}

fn named_target(action: &str) -> Option<(&str, &str)> {
    action
        .split_once(' ')
        .filter(|(kind, _)| matches!(*kind, "SPELL" | "ITEM" | "MACRO"))
}

/// Cast, use or run the target of a named action.
pub(super) fn run_named_action(state: &mut LuaState, action: &str) {
    let Some((kind, target)) = named_target(action) else {
        return;
    };
    match kind {
        "SPELL" => call_with_texts(state, "CastSpellByName", &[target]),
        "ITEM" => use_item_by_name(state, target),
        // The `macro` action of a secure button makes the same call. `RunMacro` resolves a name
        // or an index and checks the caller. A macro that a key starts sees this mouse button.
        _ => call_with_texts(state, "RunMacro", &[target, "LeftButton"]),
    }
}

/// A binding names an item, so decimal text is never an item ID (INFERRED).
/// `UseItemByName` itself would read it as one.
fn use_item_by_name(state: &mut LuaState, name: &str) {
    if name.parse::<f64>().is_err() {
        call_with_texts(state, item_use_function(), &[name]);
    }
}

/// Wrath publishes item use only as a global.
fn item_use_function() -> &'static str {
    if ACTIVE == ClientProfile::Wrath {
        "UseItemByName"
    } else {
        "C_Item.UseItemByName"
    }
}

fn global_at(state: &mut LuaState, path: &str) -> Val {
    path.split('.')
        .fold(Val::Table(state.global), |table, segment| match table {
            Val::Table(_) => table_get(state, table, segment),
            _ => Val::Nil,
        })
}

/// Call a client function by its global name.
fn call_with_texts(state: &mut LuaState, path: &str, texts: &[&str]) {
    let function = global_at(state, path);
    if !matches!(function, Val::Function(_)) {
        return;
    }
    let mut arguments = Vec::with_capacity(texts.len());
    for text in texts {
        arguments.push(create_string(state, text));
    }
    run_script_state(state, function, &arguments);
}
