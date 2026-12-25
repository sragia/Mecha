//! The script error queue, new in 12.2: messages of the client and errors that
//! `C_ScriptErrors.Add` reports wait in one queue, and `SCRIPT_ERROR` delivers them in the
//! next frame in the order in which they occurred (`ScriptErrorsDocumentation.lua`;
//! measured by wowless in 12.2.0.71569, as are the types and the empty texts of the
//! client's own entries). `LUA_WARNING` of older clients is gone.

use super::helpers::{bad_argument, register_namespace_function_with_flags};
use crate::lua_api::globals::state_backed_queries::dispatch_event_now;
use crate::lua_api::methods::{borrow_state_mut, create_string, table_set_num, val_to_string};
use crate::lua_bridge::stack_val;
use rilua::table_security::{is_secret_value, unwrap_secret, wrap_secret};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

const USAGE: &str = "Usage: C_ScriptErrors.Add(errorMessage [, stack, locals])";
/// The client drops the rest of a frame's entries.
const MAX_ERRORS_PER_FRAME: usize = 200;

/// `Enum.ScriptErrorType`; no client message of the types `Xml` and `Toc` is known.
#[derive(Clone, Copy, Debug)]
enum ErrorType {
    Lua = 1,
    Runtime = 3,
}

/// Text of a queued error. A secret text stays secret in the event payload.
#[derive(Clone, Debug)]
struct ErrorText {
    text: String,
    secret: bool,
}

#[derive(Clone, Debug)]
pub struct QueuedScriptError {
    error_type: ErrorType,
    message: ErrorText,
    stack: Option<ErrorText>,
    locals: Option<ErrorText>,
}

impl QueuedScriptError {
    /// A message about an addon that is no Lua error, such as an unknown template.
    pub(crate) fn runtime(message: String) -> Self {
        Self::of_client(ErrorType::Runtime, message)
    }

    /// A Lua error that the client itself reports, such as a syntax error in a file.
    pub(crate) fn lua(message: String) -> Self {
        Self::of_client(ErrorType::Lua, message)
    }

    /// The error of a `secureexecuterange` callback, whose text has the stack in it. INFERRED:
    /// the type. "Warnings have no separate callstack data" (`Blizzard_ScriptErrorsFrame.lua`).
    pub(crate) fn callback(text: String, is_secret: bool) -> Self {
        let mut entry = Self::lua(text);
        entry.message.secret = is_secret;
        entry
    }

    fn of_client(error_type: ErrorType, message: String) -> Self {
        let plain = |text| ErrorText {
            text,
            secret: false,
        };
        Self {
            error_type,
            message: plain(message),
            stack: Some(plain(String::new())),
            locals: Some(plain(String::new())),
        }
    }
}

pub(crate) fn register(state: &mut LuaState) -> LuaResult<()> {
    register_namespace_function_with_flags(state, "C_ScriptErrors", "Add", add, 3)
}

fn add(state: &mut LuaState) -> LuaResult<u32> {
    let usage = || bad_argument(1, "Add", USAGE);
    let message = read_text(state, 1)?.ok_or_else(usage)?;
    let error = QueuedScriptError {
        error_type: ErrorType::Lua,
        stack: read_text(state, 2)?,
        locals: read_text(state, 3)?,
        message,
    };
    if let Some(captured) = borrow_state_mut(state)?.captured_errors.last_mut() {
        captured.push(error.message.text);
        return Ok(0);
    }
    if !error.message.secret {
        crate::lua_api::script_helpers::report_script_error(state, &error.message.text);
    }
    borrow_state_mut(state)?.script_errors.push(error);
    Ok(0)
}

/// `A_Admin.CaptureScriptErrors(on)`: from `true` on, errors that skip the error handler go to a
/// list instead of the log and the queue. `false` returns the list. Calls can be nested.
pub(crate) fn capture(state: &mut LuaState) -> LuaResult<u32> {
    if stack_val(state, 1).is_truthy() {
        borrow_state_mut(state)?.captured_errors.push(Vec::new());
        return Ok(0);
    }
    let captured = borrow_state_mut(state)?.captured_errors.pop();
    let list = state.gc.alloc_table(rilua::vm::table::Table::new());
    state.push(Val::Table(list));
    for (index, text) in captured.unwrap_or_default().iter().enumerate() {
        let text = create_string(state, text);
        table_set_num(state, list, (index + 1) as f64, text);
    }
    Ok(1)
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

/// Deliver the entries of the last frame. An entry that a handler adds waits for the next.
pub(crate) fn deliver(state: &mut LuaState) -> LuaResult<()> {
    let errors = std::mem::take(&mut borrow_state_mut(state)?.script_errors);
    for error in errors.into_iter().take(MAX_ERRORS_PER_FRAME) {
        let saved_top = state.top;
        let payload = push_payload(state, error);
        let result =
            payload.and_then(|payload| dispatch_event_now(state, "SCRIPT_ERROR", &payload));
        state.top = saved_top;
        result?;
    }
    Ok(())
}

/// The payload stays on the stack, so that a collection cannot take its texts.
fn push_payload(state: &mut LuaState, error: QueuedScriptError) -> LuaResult<[Val; 4]> {
    let message = push_text(state, Some(error.message))?;
    state.push(message);
    let stack = push_text(state, error.stack)?;
    state.push(stack);
    let locals = push_text(state, error.locals)?;
    state.push(locals);
    Ok([
        Val::Num(f64::from(error.error_type as u8)),
        message,
        stack,
        locals,
    ])
}
