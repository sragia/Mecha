//! WoW taint integration for rilua.

use rilua::LuaApiMut;
use rilua::vm::state::LuaState;

/// Enable taint tracking on the rilua state.
pub fn enable_taint_mode(lua: &mut rilua::Lua) {
    lua.state_mut().taint_mode = true;
}

/// Stamp addon taint on a compiled function.
///
/// Rilua owns generation-safe weak closure keys, so collected closures cannot
/// transfer their taint to a later allocation in the same arena slot.
pub fn stamp_addon_taint_state(
    state: &mut LuaState,
    func: &rilua::Function,
    addon_name: &str,
) -> rilua::LuaResult<()> {
    rilua::stdlib::taint::set_closure_taint(state, func.gc_ref(), Some(addon_name))
}

/// Set taint for the current frame before dispatching a script handler.
pub fn set_frame_taint(state: &mut LuaState, addon_name: Option<&str>) {
    if let Some(ci) = state.call_stack.get_mut(state.ci) {
        ci.taint = addon_name.map(|s| s.to_string());
    }
}

/// A native's read of a slot: its tag taints the running call, as a read by Lua does.
pub(crate) fn taint_from_slot(
    state: &mut LuaState,
    table: rilua::vm::gc::arena::GcRef<rilua::vm::table::Table>,
    key: rilua::Val,
) {
    if !state.taint_mode || state.call_stack[state.ci].taint.is_some() {
        return;
    }
    let tag = crate::lua_api::globals::security::slot_taint_for_key(state, table, key);
    if tag.is_some() {
        set_frame_taint(state, tag.as_deref());
    }
}

/// Include every active caller: a tainted addon cannot hide behind an untainted callee.
pub(crate) fn is_active_stack_tainted(state: &LuaState) -> bool {
    state.call_stack[..=state.ci]
        .iter()
        .any(|frame| frame.taint.is_some())
}

/// The taint `debug.getstacktaint()` reports: the innermost tainted frame.
pub(crate) fn current_stack_taint(state: &LuaState) -> Option<String> {
    state.call_stack[..=state.ci]
        .iter()
        .rev()
        .find_map(|frame| frame.taint.clone())
}

/// The line that the client adds to many of its error texts when tainted code made the call.
pub(crate) fn taint_line(state: &LuaState) -> String {
    rilua::api::stack_taint_origin(state)
        .map(|origin| format!("\nLua Taint: {origin}"))
        .unwrap_or_default()
}

/// An error of an object's method in the client's words, such as
/// `FontString:SetFont(): Invalid font height (0.000000): height must be > 0`, and then the
/// addon that made the call. Error reports of 2026 show such texts without file and line.
pub(crate) fn method_error(
    state: &LuaState,
    label: &str,
    method: &str,
    reason: &str,
) -> rilua::LuaError {
    let taint = taint_line(state);
    rilua::error_without_position(format!("{label}:{method}(): {reason}{taint}"))
}

pub(crate) fn runtime_error_with_taint(state: &LuaState, message: &str) -> rilua::LuaError {
    let taint = rilua::api::stack_taint_origin(state)
        .map(|origin| format!("Lua Taint: {origin}"))
        .unwrap_or_else(|| "No Lua Taint".to_owned());
    rilua::runtime_error(format!("{message}\n{taint}"))
}

/// Append the taint line only when the caller is tainted.
pub(crate) fn error_with_taint_if_tainted(state: &LuaState, message: &str) -> rilua::LuaError {
    let taint = rilua::api::stack_taint_origin(state)
        .map(|origin| format!("\nLua Taint: {origin}"))
        .unwrap_or_default();
    rilua::runtime_error(format!("{message}{taint}"))
}

/// VERIFIED (F5): only a tagged Lua closure installs its own tag. Any other
/// function runs under the source stored for its script or hook.
pub(crate) fn tagged_lua_closure_taint(state: &mut LuaState, value: rilua::Val) -> Option<String> {
    let rilua::Val::Function(func_ref) = value else {
        return None;
    };
    if !matches!(
        state.gc.closures.get(func_ref),
        Some(rilua::vm::closure::Closure::Lua(_))
    ) {
        return None;
    }
    rilua::stdlib::taint::get_closure_taint(state, func_ref)
}

pub fn clear_active_stack_taint(state: &mut LuaState) -> Vec<Option<String>> {
    let active_depth = state.ci.saturating_add(1);
    let mut saved_taints = Vec::with_capacity(active_depth);
    for call_info in state.call_stack.iter_mut().take(active_depth) {
        saved_taints.push(call_info.taint.clone());
        call_info.taint = None;
    }
    saved_taints
}

pub fn restore_active_stack_taint(state: &mut LuaState, saved_taints: Vec<Option<String>>) {
    for (call_info, taint) in state.call_stack.iter_mut().zip(saved_taints) {
        call_info.taint = taint;
    }
}
