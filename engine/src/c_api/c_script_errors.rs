//! `C_ScriptErrors`, new in 12.2: `Add` puts an error in a queue, and the client
//! delivers each entry through `SCRIPT_ERROR` in the order of the calls.
//! (`ScriptErrorsDocumentation.lua`)

use super::helpers::{bad_argument, register_namespace_function_with_flags};
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::methods::{borrow_state_mut, create_string, val_to_string};
use crate::lua_api::timer_layout::defer_rust_event;
use crate::lua_bridge::stack_val;
use rilua::table_security::{is_secret_value, unwrap_secret, wrap_secret};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

const USAGE: &str = "Usage: C_ScriptErrors.Add(errorMessage [, stack, locals])";
/// `Enum.ScriptErrorType.Lua`
const TYPE_LUA: f64 = 1.0;

/// Text of a queued error. A secret text stays secret in the event payload.
#[derive(Clone, Debug)]
struct ErrorText {
    text: String,
    secret: bool,
}

#[derive(Clone, Debug)]
pub struct QueuedScriptError {
    message: ErrorText,
    stack: Option<ErrorText>,
    locals: Option<ErrorText>,
}

pub(crate) fn register(state: &mut LuaState) -> LuaResult<()> {
    register_namespace_function_with_flags(state, "C_ScriptErrors", "Add", add, 3)
}

fn add(state: &mut LuaState) -> LuaResult<u32> {
    let usage = || bad_argument(1, "Add", USAGE);
    let message = read_text(state, 1)?.ok_or_else(usage)?;
    let error = QueuedScriptError {
        stack: read_text(state, 2)?,
        locals: read_text(state, 3)?,
        message,
    };
    if !error.message.secret {
        crate::lua_api::script_helpers::report_script_error(state, &error.message.text);
    }
    borrow_state_mut(state)?.script_errors.push_back(error);
    defer_rust_event(state, deliver_next, "SCRIPT_ERROR")?;
    Ok(0)
}

fn read_text(state: &LuaState, index: i32) -> LuaResult<Option<ErrorText>> {
    let value = stack_val(state, index);
    let secret = is_secret_value(state, value);
    let value = unwrap_secret(state, value)?;
    Ok(match value {
        Val::Str(_) | Val::Num(_) => {
            val_to_string(state, value).map(|text| ErrorText { text, secret })
        }
        _ => None,
    })
}

fn push_text(state: &mut LuaState, text: Option<ErrorText>) -> LuaResult<Val> {
    let Some(text) = text else {
        return Ok(Val::Nil);
    };
    let value = create_string(state, &text.text);
    if text.secret {
        return wrap_secret(state, value);
    }
    Ok(value)
}

fn deliver_next(state: &mut LuaState) -> LuaResult<u32> {
    let Some(error) = borrow_state_mut(state)?.script_errors.pop_front() else {
        return Ok(0);
    };
    let message = push_text(state, Some(error.message))?;
    let stack = push_text(state, error.stack)?;
    let locals = push_text(state, error.locals)?;
    let payload = [Val::Num(TYPE_LUA), message, stack, locals];
    dispatch_event_now(state, "SCRIPT_ERROR", &payload)?;
    Ok(0)
}
