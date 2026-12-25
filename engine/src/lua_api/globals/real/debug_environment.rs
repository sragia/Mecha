//! Runtime debug queries backed by rilua call state.

#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
use crate::lua_api::methods::{borrow_state, borrow_state_mut};
use crate::lua_api::methods::{call_passing_errors, table_get, val_to_string};
#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
use crate::lua_bridge::FromStack;
use crate::lua_bridge::stack_val;
use rilua::vm::state::LuaState;
use rilua::{LuaApiMut, LuaError, LuaResult, RuntimeError, Val};

#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
pub(crate) fn register_all(lua: &mut rilua::Lua) -> LuaResult<()> {
    super::debug_stack::register_all(lua)?;
    // Retail and Forever FrameScriptDocumentation.lua:189–195, 480–487.
    LuaApiMut::register_function(lua, "GetErrorCallstackHeight", read_error_callstack_height)?;
    LuaApiMut::register_function(lua, "SetErrorCallstackHeight", set_error_callstack_height)
}

/// `RunScript(text)` — compile and execute `text` in the global
/// environment, discarding every result (no declared returns,
/// `FrameScriptDocumentation.lua:364`, Retail+Forever).
///
/// VERIFIED consumer: the `/script` slash handler in
/// `Blizzard_ChatFrameBase/Shared/SlashCommands.lua` discards results.
/// INFERRED (base Lua contract preserved): non-string input publishes
/// nil; syntax and runtime errors raise with their original error
/// value. Native error publication is UNKNOWN. Compilation always goes
/// through the global `loadstring` wrapper, so BOM stripping and taint
/// stamping match `loadstring` in every startup phase, including after
/// `EnvironmentCleanup.lua` clears `loadstring_untainted`.
pub(crate) fn register_run_script(lua: &mut rilua::Lua) -> LuaResult<()> {
    LuaApiMut::register_function(lua, "RunScript", run_script)
}

fn run_script(state: &mut LuaState) -> LuaResult<u32> {
    let Val::Str(source_ref) = stack_val(state, 1) else {
        state.push(Val::Nil);
        return Ok(1);
    };
    let loader = loadstring_global(state);
    let chunk = compile_chunk(state, loader, Val::Str(source_ref))?;
    call_passing_errors(state, chunk, &[])?;
    Ok(0)
}

fn loadstring_global(state: &mut LuaState) -> Val {
    table_get(state, Val::Table(state.global), "loadstring")
}

fn compile_chunk(state: &mut LuaState, loader: Val, source: Val) -> LuaResult<Val> {
    let mut results = call_passing_errors(state, loader, &[source])?.into_iter();
    match results.next() {
        Some(chunk @ Val::Function(_)) => Ok(chunk),
        // `loadstring` reports failure as `(nil, diagnostic)`; the
        // diagnostic is the error value, not the nil chunk.
        Some(_) => Err(error_from_value(state, results.next().unwrap_or(Val::Nil))),
        None => Err(error_from_value(state, Val::Nil)),
    }
}

/// The error of a text that does not compile: an outer `pcall` gets the diagnostic itself.
fn error_from_value(state: &mut LuaState, error_value: Val) -> LuaError {
    state.error_object = Some(error_value);
    let message = error_message(state, error_value);
    LuaError::Runtime(RuntimeError::new(message))
}

fn error_message(state: &LuaState, error_value: Val) -> String {
    if let Some(message) = val_to_string(state, error_value) {
        return message;
    }
    match error_value {
        Val::Nil => "nil".to_string(),
        other => format!("{other}"),
    }
}

#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
fn read_error_callstack_height(state: &mut LuaState) -> LuaResult<u32> {
    let height = borrow_state(state)?.error_callstack_height;
    state.push(height.map_or(Val::Nil, Val::Num));
    Ok(1)
}

#[cfg(any(feature = "client-retail", feature = "client-wowforever"))]
fn set_error_callstack_height(state: &mut LuaState) -> LuaResult<u32> {
    let height = Option::<f64>::from_stack(state, 1)?;
    borrow_state_mut(state)?.error_callstack_height = height;
    Ok(0)
}
