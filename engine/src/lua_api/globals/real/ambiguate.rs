//! Name shortening with the 12.0.5 opaque secret-string boundary.
//! Forever 1.60.1 declares the same signature (PlayerScriptDocumentation.lua:22).

pub(crate) fn register_all(lua: &mut rilua::Lua) -> crate::Result<()> {
    #[cfg(any(feature = "retail-12-0-5", feature = "client-wowforever"))]
    rilua::LuaApiMut::register_function(lua, "Ambiguate", native::ambiguate)?;
    #[cfg(not(any(feature = "retail-12-0-5", feature = "client-wowforever")))]
    lua.exec(
        r#"
function Ambiguate(fullName, context)
    if context == "none" then return fullName end
    return string.match(fullName, "^(.-)%-.+$") or fullName
end
"#,
    )?;
    Ok(())
}

#[cfg(any(feature = "retail-12-0-5", feature = "client-wowforever"))]
mod native {
    pub(super) fn ambiguate(state: &mut rilua::vm::state::LuaState) -> rilua::LuaResult<u32> {
        use super::super::player_identity::normalized_realm_name;
        use crate::lua_api::methods::borrow_state;
        use crate::lua_bridge::stack_val;
        use rilua::table_security::is_secret_value;
        use rilua::{Val, runtime_error};

        let full_name = stack_val(state, 1);
        let context = stack_val(state, 2);
        if is_secret_value(state, context) {
            return Err(runtime_error("Ambiguate argument #2 must not be secret"));
        }
        let Val::Str(context) = context else {
            return Err(runtime_error("Ambiguate argument #2 must be a string"));
        };
        let only_own_realm = state
            .gc
            .string_arena
            .get(context)
            .is_some_and(|s| s.data() == b"none");
        // INFERRED: "none" drops the realm of the player only. The sender of a chat event always
        // has a realm, ChatFrameUtil.GetDecoratedSenderName passes it with "none", and the game
        // shows the players of the own realm without one.
        let realm = only_own_realm
            .then(|| borrow_state(state).map(|sim| normalized_realm_name(&sim)))
            .transpose()?;
        let result = transform_name(state, full_name, realm.as_deref())?;
        state.push(result);
        Ok(1)
    }

    fn transform_name(
        state: &mut rilua::vm::state::LuaState,
        full_name: rilua::Val,
        only_realm: Option<&str>,
    ) -> rilua::LuaResult<rilua::Val> {
        use rilua::table_security::{is_secret_value, transform_host_secret_string};
        use rilua::{Val, runtime_error};

        let result = if is_secret_value(state, full_name) {
            transform_host_secret_string(state, full_name, |bytes| {
                Ok(shorten_name(bytes, only_realm))
            })?
        } else {
            let Val::Str(name) = full_name else {
                return Err(runtime_error("Ambiguate argument #1 must be a string"));
            };
            let bytes = state.gc.string_arena.get(name).expect("rooted name").data();
            let output = shorten_name(bytes, only_realm);
            Val::Str(state.gc.intern_string(&output))
        };
        Ok(result)
    }

    /// Without its realm, or only without `only_realm`.
    fn shorten_name(bytes: &[u8], only_realm: Option<&str>) -> Vec<u8> {
        // Preserve the former Lua pattern: a realm separator needs a nonempty suffix.
        match bytes.iter().position(|byte| *byte == b'-') {
            Some(separator)
                if separator + 1 < bytes.len()
                    && only_realm
                        .is_none_or(|realm| realm.as_bytes() == &bytes[separator + 1..]) =>
            {
                bytes[..separator].to_vec()
            }
            _ => bytes.to_vec(),
        }
    }
}
