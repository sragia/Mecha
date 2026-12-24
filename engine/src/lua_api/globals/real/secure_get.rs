//! `secureget(table, key)`, new in 12.2: "Performs a raw lookup of a field in a
//! Lua table, with a taint barrier. Taint from the field lookup does not propagate
//! to the caller." (`FrameScriptDocumentation.lua`)
//!
//! `rawget` keeps the taint of the slot that it reads: the VM applies it to the
//! caller. Here the lookup runs with a saved copy of the taint of every active
//! frame, and the copy is restored afterwards. Existing taint of the caller stays,
//! so `secureget` cannot launder a tainted execution.

use crate::c_api::bad_argument;
use crate::lua_bridge::stack_val;
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

const NAME: &str = "secureget";
/// Ordinary and secure environment: the documentation has no `Environment` limit.
const FLAGS: u8 = 3;

pub(crate) fn register(lua: &mut rilua::Lua) -> LuaResult<()> {
    crate::lua_api::globals::security::register_native_function_with_flags(
        lua, NAME, secure_get, FLAGS,
    )
}

fn secure_get(state: &mut LuaState) -> LuaResult<u32> {
    if !matches!(stack_val(state, 1), Val::Table(_)) {
        return Err(bad_argument(
            1,
            NAME,
            "Usage: local value = secureget(table [, key])",
        ));
    }
    if state.top < state.base + 2 {
        // `key` is nilable; a lookup of nil finds nothing.
        state.push(Val::Nil);
        return Ok(1);
    }
    let taints: Vec<_> = state.call_stack[..=state.ci]
        .iter()
        .map(|frame| frame.taint.clone())
        .collect();
    let result = rilua::stdlib::base::lua_rawget(state);
    crate::lua_api::taint::restore_active_stack_taint(state, taints);
    result
}

#[cfg(test)]
mod tests {
    use crate::lua_api::WowLuaEnv;

    #[test]
    fn secureget_reads_a_tainted_slot_without_tainting_the_caller() {
        let env = WowLuaEnv::new().unwrap();
        let result: String = env
            .eval(
                r#"
                local probe = { clean = 1 }
                local function write() probe.dirty = 2 end
                setmetatable(probe, { __index = function() return "metamethod" end })
                write = forceinsecure and function() forceinsecure(); probe.dirty = 2 end or write
                securecallfunction(write)
                local before = issecure()
                local value = secureget(probe, "dirty")
                local after = issecure()
                local slotTainted = not issecurevariable(probe, "dirty")
                local missing = secureget(probe, "missing")
                local noKey = secureget(probe)
                local plain = probe.dirty
                return table.concat({
                    tostring(before), tostring(value), tostring(after), tostring(slotTainted),
                    tostring(missing), tostring(noKey), tostring(plain), tostring(issecure()),
                }, " ")
                "#,
            )
            .unwrap();
        assert_eq!(result, "true 2 true true nil nil 2 false");
    }

    #[test]
    fn secureget_keeps_the_taint_the_caller_already_has() {
        let env = WowLuaEnv::new().unwrap();
        let secure: bool = env
            .eval(
                r#"
                local result
                securecallfunction(function()
                    forceinsecure()
                    secureget({ key = 1 }, "key")
                    result = issecure()
                end)
                return result
                "#,
            )
            .unwrap();
        assert!(!secure);
    }
}
