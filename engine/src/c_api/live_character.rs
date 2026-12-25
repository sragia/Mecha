//! Questions about a character on a live realm that have one answer here, because nothing in the
//! simulator can change it. Systems with a state of their own are on by
//! [`crate::client_profile::LIVE_CHARACTER`].

use super::ensure_namespace;
use crate::lua_api::globals::unit_misc::existing_guid_for_unit;
use crate::lua_api::methods::borrow_state;
use crate::lua_bridge::{FromStack, stack_val, table_set_rust_fn_static};
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaResult, Val};

const YES: &[(&str, &str)] = &[
    // Spells have no ranks on this client.
    ("C_ActionBar", "IsHighestSpellRank"),
    ("C_LFGInfo", "IsLFDEnabled"),
    ("C_Mail", "IsCODEnabled"),
    ("C_SocialRestrictions", "CanSendChat"),
];

pub(crate) fn register(state: &mut LuaState) -> LuaResult<()> {
    for &(namespace, name) in YES {
        let namespace = ensure_namespace(state, namespace)?;
        table_set_rust_fn_static(state, namespace, name, yes)?;
    }
    let names = ensure_namespace(state, "C_NameUtil")?;
    let replace = "ReplaceSurnameSeparatorWithLinkSeparator";
    table_set_rust_fn_static(state, names, replace, full_name)?;
    LuaApiMut::register_function(state, "Is64BitClient", yes)?;
    LuaApiMut::register_function(state, "IsUnitModelReadyForUI", is_model_ready)
}

fn yes(state: &mut LuaState) -> LuaResult<u32> {
    state.push(Val::Bool(true));
    Ok(1)
}

/// INFERRED: names have no surname on this client, so there is no separator to replace.
fn full_name(state: &mut LuaState) -> LuaResult<u32> {
    String::from_stack(state, 1)?;
    let name = stack_val(state, 1);
    state.push(name);
    Ok(1)
}

/// The models of units load at once here.
fn is_model_ready(state: &mut LuaState) -> LuaResult<u32> {
    let unit = String::from_stack(state, 1)?;
    let ready = existing_guid_for_unit(&*borrow_state(state)?, &unit).is_some();
    state.push(Val::Bool(ready));
    Ok(1)
}
