//! `secretwrapwithcaps`, `hasallsecretcaps` and `hasanysecretcaps`, new in 12.2.
//! (`FrameScriptDocumentation.lua`, `Enum.SecretCapability`)
//!
//! INFERRED: every caller may query a secret, as with `issecretvalue`.

use crate::c_api::bad_argument;
use crate::lua_bridge::stack_val;
use rilua::table_security::{secret_value_caps, wrap_secret_with_caps};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

/// Ordinary and secure environment: the documentation has no `Environment` limit.
const FLAGS: u8 = 3;

pub(super) fn register(lua: &mut rilua::Lua) -> LuaResult<()> {
    let functions: [(&str, rilua::RustFn); 3] = [
        ("secretwrapwithcaps", secretwrapwithcaps),
        ("hasallsecretcaps", hasallsecretcaps),
        ("hasanysecretcaps", hasanysecretcaps),
    ];
    for (name, function) in functions {
        super::register_native_function_with_flags(lua, name, function, FLAGS)?;
    }
    Ok(())
}

/// Each value gets the capabilities that its type can carry. A value that is
/// already secret stays as it is.
fn secretwrapwithcaps(state: &mut LuaState) -> LuaResult<u32> {
    let caps = read_caps(
        state,
        1,
        "secretwrapwithcaps",
        "Usage: local wrapped = secretwrapwithcaps(caps, values)",
    )?;
    let values = state.base + 1..state.top;
    let count = values.len();
    for index in values {
        let wrapped = wrap_secret_with_caps(state, state.stack_get(index), caps);
        state.push(wrapped);
    }
    Ok(count as u32)
}

fn hasallsecretcaps(state: &mut LuaState) -> LuaResult<u32> {
    let caps = read_caps(
        state,
        2,
        "hasallsecretcaps",
        "Usage: local hasAllSecretCaps = hasallsecretcaps(value, caps)",
    )?;
    push_query(state, |own| own & caps == caps)
}

fn hasanysecretcaps(state: &mut LuaState) -> LuaResult<u32> {
    let caps = read_caps(
        state,
        2,
        "hasanysecretcaps",
        "Usage: local hasAnySecretCaps = hasanysecretcaps(value, caps)",
    )?;
    push_query(state, |own| own & caps != 0)
}

/// INFERRED: a value that is not secret has no secret capabilities.
fn push_query(state: &mut LuaState, matches: impl Fn(u32) -> bool) -> LuaResult<u32> {
    let result = secret_value_caps(state, stack_val(state, 1)).is_some_and(matches);
    state.push(Val::Bool(result));
    Ok(1)
}

fn read_caps(state: &LuaState, index: i32, name: &str, usage: &str) -> LuaResult<u32> {
    match stack_val(state, index) {
        Val::Num(caps) if caps >= 0.0 && caps <= f64::from(u32::MAX) => Ok(caps as u32),
        _ => Err(bad_argument(index, name, usage)),
    }
}
