//! `SetCountdownFormatter`: a formatter object that writes the countdown numbers.

use crate::lua_api::frame::methods::secret_origin::require_readable;
use crate::lua_api::globals::lua_duration_object::formatting::{format_number, identify_formatter};
use crate::lua_api::methods::{
    borrow_state_mut, create_table, frame_id_from_stack, registry_get, registry_set, table_get,
    table_set, val_to_string,
};
use crate::lua_api::script_helpers::call_error_handler_state;
use crate::lua_bridge::stack_val;
use rilua::table_security::{unwrap_secret, wrap_host_secret_number};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};

/// Private roots cannot be replaced through addon frame fields or formatter method overrides.
const FORMATTER_ROOTS: &str = "__cooldown_countdown_formatter_roots";

pub(super) fn set_countdown_formatter(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    // AllowedWhenUntainted: authenticated secret unwrap enforces caller security.
    let formatter = unwrap_secret(state, stack_val(state, 2))?;
    if formatter != Val::Nil {
        identify_formatter(state, formatter)?;
    }
    // Validate before touching either attachment or its GC root.
    let mut roots = registry_get(state, FORMATTER_ROOTS);
    if roots == Val::Nil {
        roots = create_table(state);
        registry_set(state, FORMATTER_ROOTS, roots);
    }
    table_set(state, roots, &id.to_string(), formatter);
    if let Some(frame) = borrow_state_mut(state)?.widgets.get_mut_visual(id) {
        frame.cooldown_has_countdown_formatter = formatter != Val::Nil;
    }
    Ok(0)
}

pub(super) fn get_countdown_formatter(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let formatter = attached_formatter(state, id);
    state.push(formatter);
    Ok(1)
}

fn attached_formatter(state: &mut LuaState, id: u64) -> Val {
    let roots = registry_get(state, FORMATTER_ROOTS);
    table_get(state, roots, &id.to_string())
}

/// The time as the formatter of the cooldown writes it. An error in it is reported and leaves
/// the cooldown without numbers.
pub(super) fn formatted_countdown(
    state: &mut LuaState,
    id: u64,
    seconds: f64,
    secret: bool,
) -> Option<String> {
    let formatter = attached_formatter(state, id);
    match format_countdown_text(state, formatter, seconds, secret) {
        Ok(text) => Some(text),
        Err(error) => {
            let message = format!("Cooldown {id} countdown formatter: {error}");
            call_error_handler_state(state, &message);
            None
        }
    }
}

fn format_countdown_text(
    state: &mut LuaState,
    formatter: Val,
    remaining: f64,
    secret: bool,
) -> LuaResult<String> {
    require_readable(state, secret)?;
    let previous_top = state.top;
    // A callback may detach even this active formatter before collecting garbage.
    state.push(formatter);
    let text = (|| {
        let kind = identify_formatter(state, formatter)?;
        let input = if secret {
            wrap_host_secret_number(state, remaining)
        } else {
            Val::Num(remaining)
        };
        state.push(input);
        let output = format_number(state, kind, formatter, input)?;
        state.push(output);
        // Authenticate secret output and inspect only an actual string. Never
        // call public tostring/FormatNumber or pass decoded timing to Lua.
        let output = unwrap_secret(state, output)?;
        val_to_string(state, output)
            .ok_or_else(|| runtime_error("Cooldown NumericFormatter must return a string"))
    })();
    state.top = previous_top;
    text
}
