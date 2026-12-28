//! Client warning queue and nested operation buffering.
//!
//! 12.2 has one queue for warnings and Lua errors, in the order in which they occur
//! (`c_script_errors`).

#[cfg(feature = "retail-12-2-0")]
use crate::c_api::c_script_errors::{self, QueuedScriptError};
use crate::lua_api::SimState;
use crate::lua_api::methods::state_handle;
#[cfg(not(feature = "retail-12-2-0"))]
use crate::lua_api::{methods::create_string, script_helpers::fire_named_event_state};
use rilua::LuaResult;
use rilua::vm::state::LuaState;

#[cfg(not(feature = "retail-12-2-0"))]
const MAX_WARNINGS_PER_FRAME: usize = 100;

#[cfg(feature = "retail-12-2-0")]
impl SimState {
    pub(crate) fn queue_warning(&mut self, message: impl Into<String>) {
        self.script_errors
            .push(QueuedScriptError::runtime(message.into()));
    }

    pub(crate) fn queue_operation_warning(&mut self, message: impl Into<String>) {
        self.queue_warning(message);
    }

    /// Report a Lua error that the client itself found, as a syntax error in a file.
    pub(crate) fn queue_lua_error(&mut self, message: impl Into<String>) {
        self.script_errors
            .push(QueuedScriptError::lua(message.into()));
    }

    fn queue_callback_error(&mut self, text: String, is_secret: bool) {
        self.script_errors
            .push(QueuedScriptError::callback(text, is_secret));
    }
}

#[cfg(not(feature = "retail-12-2-0"))]
impl SimState {
    pub(crate) fn queue_warning(&mut self, message: impl Into<String>) {
        self.pending_warnings.push(message.into());
    }

    pub(crate) fn queue_lua_error(&mut self, message: impl Into<String>) {
        self.queue_operation_warning(message);
    }

    pub(crate) fn queue_operation_warning(&mut self, message: impl Into<String>) {
        match self.warning_operations.last_mut() {
            Some(current) => current.push(message.into()),
            None => self.pending_warnings.push(message.into()),
        }
    }

    /// The event of these clients has no secret texts.
    fn queue_callback_error(&mut self, text: String, is_secret: bool) {
        self.queue_warning(if is_secret {
            "UNKNOWN ERROR".to_owned()
        } else {
            text
        });
    }
}

impl SimState {
    /// Returns whether it is the first one with this message.
    fn record_lua_warning(&mut self, message: String) -> bool {
        let mut known = self.lua_warnings.iter_mut();
        if let Some((_, count)) = known.find(|(seen, _)| *seen == message) {
            *count += 1;
            return false;
        }
        self.lua_warnings.push((message, 1));
        true
    }

    pub fn begin_warning_operation(&mut self) {
        self.warning_operations.push(Vec::new());
    }

    pub fn finish_warning_operation(&mut self) {
        let Some(messages) = self.warning_operations.pop() else {
            return;
        };
        self.pending_warnings.extend(messages);
    }
}

/// An error of a `secureexecuterange` callback.
pub(crate) struct CallbackError {
    pub message: String,
    pub is_secret: bool,
    /// The message with the functions that failed, for the log.
    pub report: String,
    /// The stack after the unwind, one line a level.
    pub callers: Vec<String>,
}

/// Report a callback error as the client does (`docs/specs/secureexecuterange-errors.md`): queue
/// a warning with the stack after the unwind, without the error handler. The log shows the first
/// one of its kind as an error.
pub(crate) fn report_callback_error(state: &LuaState, error: CallbackError) {
    let stack = error.callers.join("\n");
    let text = format!("{}\n|cffffd200Stack:|r\n{stack}", error.message);
    let Ok(handle) = state_handle(state) else {
        return;
    };
    let mut sim = handle.borrow_mut();
    #[cfg(feature = "retail-12-2-0")]
    {
        if let Some(captured) = sim.captured_errors.last_mut() {
            captured.push(if error.is_secret {
                "UNKNOWN ERROR".to_owned()
            } else {
                error.message
            });
            return;
        }
    }
    if sim.record_lua_warning(error.message) {
        let line = format!("Lua error: {}", error.report);
        eprintln!("{line}");
        sim.console_output.push(line);
    }
    sim.queue_callback_error(text, error.is_secret);
}

pub(crate) fn queue_operation_warning_state(state: &mut LuaState, message: impl Into<String>) {
    if let Ok(handle) = state_handle(state) {
        handle.borrow_mut().queue_operation_warning(message);
    }
}

pub(crate) fn queue_warning_state(state: &mut LuaState, message: impl Into<String>) {
    if let Ok(handle) = state_handle(state) {
        handle.borrow_mut().queue_warning(message);
    }
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
pub(crate) fn queue_lua_error_state(state: &mut LuaState, message: impl Into<String>) {
    if let Ok(handle) = state_handle(state) {
        handle.borrow_mut().queue_lua_error(message);
    }
=======
/// An XML `<Scripts>` element that the object does not take.
pub(crate) fn queue_unknown_script_element_state(state: &mut LuaState, owner: &str, handler: &str) {
    let prefix = if crate::xml::runtime().bare_script_warning {
        ""
    } else {
        "Frame "
    };
    queue_warning_state(
        state,
        format!("{prefix}{owner}: Unknown script element {handler}"),
    );
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

pub(crate) fn begin_warning_operation_state(state: &mut LuaState) -> LuaResult<()> {
    state_handle(state)?.borrow_mut().begin_warning_operation();
    Ok(())
}

pub(crate) fn finish_warning_operation_state(state: &mut LuaState) -> LuaResult<()> {
    state_handle(state)?.borrow_mut().finish_warning_operation();
    Ok(())
}

#[cfg(feature = "retail-12-2-0")]
pub(crate) fn drain_pending_warnings_state(state: &mut LuaState) -> LuaResult<()> {
    c_script_errors::deliver(state)
}

/// Deliver at most one client-frame's warnings, then discard the rest of that
/// frame's queue. Event delivery runs outside any state borrow.
#[cfg(not(feature = "retail-12-2-0"))]
pub(crate) fn drain_pending_warnings_state(state: &mut LuaState) -> LuaResult<()> {
    let messages: Vec<String> = {
        let handle = state_handle(state)?;
        let mut sim = handle.borrow_mut();
        let mut pending = std::mem::take(&mut sim.pending_warnings);
        pending.truncate(MAX_WARNINGS_PER_FRAME);
        pending
    };
    for message in messages {
        let value = create_string(state, &message);
        fire_named_event_state(state, "LUA_WARNING", &[value]);
    }
    Ok(())
}
