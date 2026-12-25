//! Errors of scripts on their way to the error handler and to the log.
//!
//! The client calls the error handler on top of the functions that failed, with the message
//! alone. The handler reads the stack and the local variables itself: `HandleLuaError` in
//! `Blizzard_ScriptErrors.lua`.

use super::{
    ERROR_HANDLER_KEY, LUA_MULTRET, LuaErrorEmitPolicy, current_rust_args, registry_value,
    sink_lua_error,
};
use crate::lua_api::callstack::{self, ERROR_HANDLER_FRAME_NAME, Level, ThreadStack};
use crate::lua_api::execution_budget::watchdog_timeout;
use crate::lua_api::methods::{
    CallPosition, borrow_state, borrow_state_mut, call_passing_errors, create_string,
    create_string_bytes, extract_frame_id,
};
use crate::lua_api::state::SimState;
use crate::lua_api::warnings::{self, CallbackError};
use rilua::table_security::host_secret_payload;
use rilua::vm::closure::{Closure, RustClosure};
use rilua::vm::state::{DEFAULT_WATCHDOG_DISPATCH_INTERVAL, LuaState, MAXCCALLS};
use rilua::{LuaApiMut, LuaError, LuaResult, Val, runtime_error};

/// What the error handler gets for an error value without a text. VERIFIED for tables,
/// INFERRED for the other types: `lua_tostring` has a text for strings and numbers only.
const UNKNOWN_ERROR: &str = "UNKNOWN ERROR";
const STACK_HEADER: &str = "\nstack traceback:";
pub(crate) const SCRIPT_RUNNER_NAME: &str = "ScriptRunner";

/// An error that ended a script of the client.
#[must_use = "an error of a script belongs in the log"]
#[derive(Debug)]
pub(crate) struct ScriptError {
    /// The message with the stack of the functions that failed.
    text: String,
    /// Whether the error handler has been called for it.
    delivered: bool,
}

impl ScriptError {
    /// An error that the client raises around a script instead of in it.
    pub(crate) fn of_host(message: impl ToString) -> Self {
        Self {
            text: message.to_string(),
            delivered: false,
        }
    }

    pub(crate) fn report(self, state: &mut LuaState) {
        self.report_as(state, |text| text);
    }

    /// Report the error. `describe` adds to the text what only the log shows.
    pub(crate) fn report_as(self, state: &mut LuaState, describe: impl FnOnce(String) -> String) {
        if self.delivered {
            log_error(state, &describe(self.text));
        } else {
            dispatch_error(state, &self.text, Origin::RunningCode, describe);
        }
    }
}

/// Call a function whose error is not passed on. `on_error` still finds the functions that
/// failed on the stack.
fn call_protected<R>(
    state: &mut LuaState,
    func: Val,
    args: &[Val],
    on_error: impl FnOnce(&mut LuaState, &LuaError) -> R,
) -> Result<Vec<Val>, R> {
    let call_base = state.top;
    let caller = CallPosition::of(state);
    state.error_object = None;
    state.push(func);
    for arg in args {
        state.push(*arg);
    }
    let result = match state.call_function(call_base, LUA_MULTRET) {
        Ok(()) => Ok((call_base..state.top)
            .map(|slot| state.stack_get(slot))
            .collect()),
        Err(error) => {
            let reported = on_error(state, &error);
            caller.restore(state, call_base);
            state.error_object = None;
            Err(reported)
        }
    };
    state.top = call_base;
    result
}

/// Call a function and return the error value, as `pcall` does.
pub fn protected_call_state(
    state: &mut LuaState,
    func: Val,
    args: &[Val],
) -> Result<Vec<Val>, Val> {
    call_protected(state, func, args, take_error_value)
}

/// Call a function as `xpcall` does. `handler` gets the error value while the functions that
/// failed are on the stack, and its result takes the place of the error. If the handler fails
/// too, the error stays as it is.
pub(crate) fn protected_call_with_handler(
    state: &mut LuaState,
    func: Val,
    args: &[Val],
    handler: Val,
) -> Result<Vec<Val>, Val> {
    call_protected(state, func, args, |state, error| {
        let value = take_error_value(state, error);
        // The handler can drop the last reference to a string.
        let copy = match value {
            Val::Str(text) => state.gc.string_arena.get(text),
            _ => None,
        };
        let copy = copy.map(|text| text.data().to_vec());
        call_on_top(state, handler, value)
            .unwrap_or_else(|_| copy.map_or(value, |text| create_string_bytes(state, &text)))
    })
}

/// Call a function and return the error as text with the stack. The error handler is not told.
pub fn protected_lua_pcall_state(
    state: &mut LuaState,
    func: Val,
    args: &[Val],
) -> Result<Vec<Val>, String> {
    call_protected(state, func, args, |state, error| {
        let (_, message) = read_error(state, error);
        with_stack(state, &message)
    })
}

/// Call a script of the client. Its error reaches the error handler at the place of failure.
pub(crate) fn call_script_state(
    state: &mut LuaState,
    func: Val,
    args: &[Val],
) -> Result<Vec<Val>, ScriptError> {
    call_protected(state, func, args, deliver_script_error)
}

/// Call a script of the client and report its error. Returns `None` after an error.
pub(crate) fn run_script_state(state: &mut LuaState, func: Val, args: &[Val]) -> Option<Vec<Val>> {
    let result = call_script_state(state, func, args);
    result.map_err(|error| error.report(state)).ok()
}

/// `runScript(func, ...)` for the Lua code of Mecha: call a script of the client and report
/// its error.
pub(crate) fn new_script_runner(state: &mut LuaState) -> Val {
    super::new_rust_script_closure(state, run_script, SCRIPT_RUNNER_NAME, Vec::new())
}

fn run_script(state: &mut LuaState) -> LuaResult<u32> {
    if let [func, args @ ..] = current_rust_args(state).as_slice() {
        run_script_state(state, *func, args);
    }
    Ok(0)
}

/// Report the error of a `secureexecuterange` callback, which the error handler does not get.
/// The functions that failed have to be on the stack, and they stay there.
pub(crate) fn report_contained_error(state: &mut LuaState, error: &LuaError) {
    let (value, message) = read_error(state, error);
    let error = CallbackError {
        report: with_stack(state, &message),
        callers: callstack::describe_stack_from(state, "secureexecuterange"),
        is_secret: host_secret_payload(state, value) != value,
        message,
    };
    warnings::report_callback_error(state, error);
}

fn take_error_value(state: &mut LuaState, error: &LuaError) -> Val {
    let value = state.error_object.take();
    value.unwrap_or_else(|| create_string(state, &error.to_string()))
}

fn deliver_script_error(state: &mut LuaState, error: &LuaError) -> ScriptError {
    let (value, message) = read_error(state, error);
    let text = with_stack(state, &message);
    let height = callstack::error_height(state);
    call_error_handler_with(state, value, &message, height);
    ScriptError {
        text,
        delivered: true,
    }
}

/// The error value for the error handler, and its text for the log.
fn read_error(state: &mut LuaState, error: &LuaError) -> (Val, String) {
    let value = take_error_value(state, error);
    let payload = host_secret_payload(state, value);
    let Some(text) = lua_text(state, payload) else {
        return (
            create_string(state, UNKNOWN_ERROR),
            UNKNOWN_ERROR.to_owned(),
        );
    };
    let message = name_star_source(state, text.clone());
    let is_secret = payload != value;
    if is_secret || (matches!(value, Val::Str(_)) && message == text) {
        return (value, message);
    }
    (create_string(state, &message), message)
}

/// What `lua_tostring` makes of a value.
fn lua_text(state: &LuaState, value: Val) -> Option<String> {
    match value {
        Val::Str(text) => {
            let text = state.gc.string_arena.get(text)?;
            Some(String::from_utf8_lossy(text.data()).into_owned())
        }
        Val::Num(_) => Some(value.to_string()),
        _ => None,
    }
}

/// VERIFIED: in the message of a function from a chunk named `*:Name`, the name or type of the
/// frame in the function's first variable takes the place of the star.
fn name_star_source(state: &LuaState, message: String) -> String {
    let Some(star) = message.find("*:") else {
        return message;
    };
    let stack = ThreadStack::running(state);
    let levels = stack.levels_from(state.ci);
    let innermost = levels.iter().find_map(|level| match level {
        Level::Lua(frame) => Some(stack.calls[*frame].base),
        _ => None,
    });
    let frame = innermost.map(|slot| state.stack_get(slot));
    match frame.and_then(|frame| frame_label(state, frame)) {
        Some(label) => format!("{}{label}{}", &message[..star], &message[star + 1..]),
        None => message,
    }
}

fn frame_label(state: &LuaState, value: Val) -> Option<String> {
    let id = extract_frame_id(state, value)?;
    let sim = borrow_state(state).ok()?;
    let frame = sim.widgets.get(id)?;
    if let Some(name) = frame.name.as_deref().filter(|name| !name.is_empty()) {
        return Some(name.to_owned());
    }
    if matches!(frame.widget_type, crate::widget::WidgetType::WorldFrame) {
        return Some("Frame".to_owned());
    }
    let object_type = frame.object_type_name.clone();
    Some(object_type.unwrap_or_else(|| frame.widget_type.as_str().to_owned()))
}

/// The message with the stack from the running function outwards.
fn with_stack(state: &LuaState, message: &str) -> String {
    let stack = callstack::describe_running_stack(state);
    if stack.is_empty() {
        return message.to_owned();
    }
    format!("{message}{STACK_HEADER}\n\t{}", stack.join("\n\t"))
}

/// The report that `HandleLuaError` writes, with the functions that failed.
///
/// An addon that catches an error with `xpcall` and calls the error handler itself, as every
/// Ace3 addon does, gives the client no place of failure. The report in the game then shows the
/// outermost function alone, which helps nobody. The others are still on the stack, and the log
/// shows them all.
pub(super) fn with_failing_functions(state: &LuaState, report: &str) -> String {
    const HANDLER_FILE: &str = "/Blizzard_ScriptErrors.lua]";
    let lines = callstack::describe_callers(state);
    let outermost = lines.last();
    let head = outermost.and_then(|line| report.trim_end().strip_suffix(line.as_str()));
    let Some(head) = head.filter(|_| !knows_place_of_failure(state)) else {
        return report.to_owned();
    };
    let lines = lines.iter().map(String::as_str);
    let handler = |line: &&str| line.contains(HANDLER_FILE) || *line == "[tail call]: ?";
    let failing = lines.skip_while(handler);
    format!("{head}{}\n", failing.collect::<Vec<_>>().join("\n"))
}

#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
fn knows_place_of_failure(state: &LuaState) -> bool {
    borrow_state(state).is_ok_and(|sim| sim.error_callstack_height.is_some())
}

#[cfg(not(any(feature = "client-retail", feature = "client-wowforever")))]
fn knows_place_of_failure(_state: &LuaState) -> bool {
    true
}

fn log_error(state: &LuaState, text: &str) {
    let _ = sink_lua_error(state, text, LuaErrorEmitPolicy::FirstOccurrenceOnly);
}

// ── Errors of the client itself ─────────────────────────────────────

/// What was running when the client raised an error itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    /// The functions on the stack.
    RunningCode,
    /// VERIFIED: the report of an error in a file has no stack and no local variables.
    File,
}

/// Report an error that the client raises itself while the code on the stack runs.
pub fn call_error_handler_state(state: &mut LuaState, message: &str) {
    dispatch_error(state, message, Origin::RunningCode, |text| text);
}

/// Report an error in a file, such as a syntax error.
pub fn call_error_handler_raw_state(state: &mut LuaState, message: &str) {
    dispatch_error(state, message, Origin::File, |text| text);
}

fn dispatch_error(
    state: &mut LuaState,
    text: &str,
    origin: Origin,
    describe: impl FnOnce(String) -> String,
) {
    let message = text.split(STACK_HEADER).next().unwrap_or(text);
    let height = match origin {
        Origin::RunningCode => callstack::error_height(state),
        Origin::File => 0,
    };
    let logged = if height == 0 || message.len() < text.len() {
        text.to_owned()
    } else {
        with_stack(state, text)
    };
    log_error(state, &describe(logged));
    let value = create_string(state, message);
    call_error_handler_with(state, value, message, height);
}

// ── The call of the error handler ───────────────────────────────────

/// Call the error handler on top of everything that is on the stack, and leave the stack as it
/// was. `height` is the number of levels that belong to the error.
///
/// INFERRED: an error while the handler works does not reach the handler again.
fn call_error_handler_with(state: &mut LuaState, value: Val, message: &str, height: usize) {
    let Some(previous_height) = begin_handling(state, message, height) else {
        return;
    };
    let failure = run_error_handler(state, value);
    end_handling(state, previous_height);
    if let Some(message) = failure {
        log_error(state, &message);
        warnings::queue_lua_error_state(state, message);
    }
}

/// `None` while the handler works on another error.
fn begin_handling(state: &LuaState, message: &str, height: usize) -> Option<Option<f64>> {
    let mut sim = borrow_state_mut(state).ok()?;
    if sim.handled_script_error.is_some() {
        return None;
    }
    sim.handled_script_error = Some(message.to_owned());
    Some(replace_error_height(&mut sim, Some(height as f64)))
}

fn end_handling(state: &LuaState, previous_height: Option<f64>) {
    if let Ok(mut sim) = borrow_state_mut(state) {
        sim.handled_script_error = None;
        replace_error_height(&mut sim, previous_height);
    }
}

#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
fn replace_error_height(sim: &mut SimState, height: Option<f64>) -> Option<f64> {
    std::mem::replace(&mut sim.error_callstack_height, height)
}

#[cfg(not(any(feature = "client-retail", feature = "client-wowforever")))]
fn replace_error_height(_sim: &mut SimState, _height: Option<f64>) -> Option<f64> {
    None
}

/// Returns the message of an error that the handler itself raises. The handler has its own time,
/// so that it can report a script that used up its limit.
fn run_error_handler(state: &mut LuaState, message: Val) -> Option<String> {
    let handler_frame = RustClosure::new(call_registered_handler, ERROR_HANDLER_FRAME_NAME);
    let handler_frame = state.gc.alloc_closure(Closure::Rust(handler_frame));
    let result = state.without_execution_limits(|state| {
        let timeout = watchdog_timeout(state)?;
        state.with_execution_watchdog(timeout, DEFAULT_WATCHDOG_DISPATCH_INTERVAL, |state| {
            call_on_top(state, Val::Function(handler_frame), message)
        })
    });
    result.err().map(|error| error.to_string())
}

/// Call a function on top of everything that is on the stack, and leave the stack as it was.
/// Returns the first result.
fn call_on_top(state: &mut LuaState, func: Val, argument: Val) -> LuaResult<Val> {
    let position = CallPosition::of(state);
    let top = state.top;
    push_text_without_position(state, argument);
    let slot = state.top;
    state.push(func);
    state.push(argument);
    // Lua keeps some calls in reserve for the time after a stack overflow.
    if state.call_depth + 1 >= MAXCCALLS {
        state.call_depth = MAXCCALLS;
    }
    let result = match state.call_function(slot, 1) {
        Ok(()) => Ok(state.stack_get(slot)),
        Err(error) => Err(runtime_error(read_error(state, &error).1)),
    };
    position.restore(state, top);
    state.error_object = None;
    result
}

/// Lua raises its own errors with the text on the stack, to which it then adds the position.
/// VERIFIED: in the reports of a client, that text is the last unnamed value of the function.
fn push_text_without_position(state: &mut LuaState, message: Val) {
    let stack = ThreadStack::running(state);
    if !matches!(stack.closure(state.ci), Some(Closure::Lua(_))) {
        return;
    }
    let position = format!(":{}: ", stack.line(state.ci));
    let text = lua_text(state, message);
    let text = text.as_deref().and_then(|text| text.split_once(&position));
    let value = text.map_or(message, |(_, text)| create_string(state, text));
    state.push(value);
}

/// Stands in the place of the client's error function, which calls the handler of the UI.
fn call_registered_handler(state: &mut LuaState) -> LuaResult<u32> {
    let message = state.stack_get(state.base);
    let handler = registered_error_handler(state)?;
    call_passing_errors(state, handler, &[message])?;
    Ok(0)
}

/// The function that `seterrorhandler` has set, else one that does nothing.
pub(crate) fn registered_error_handler(state: &mut LuaState) -> LuaResult<Val> {
    let existing = registry_value(state, ERROR_HANDLER_KEY);
    if existing != Val::Nil {
        return Ok(existing);
    }
    let factory = state.load("return function(_msg) end")?;
    let handler = call_passing_errors(state, Val::Function(factory.gc_ref()), &[])?;
    let handler = handler.first().copied().unwrap_or(Val::Nil);
    super::set_registry_value(state, ERROR_HANDLER_KEY, handler);
    Ok(handler)
}
