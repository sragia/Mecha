//! Event registration, script handlers, and hlist data structure helpers.

mod script_binding_args;
mod script_support;

use super::super::core_state::identity::object_label;
use super::super::forbidden_aspects::{
    ensure_forbidden_aspect_absent, read_keyboard_input_propagation,
};
use super::script_input::switch_on_lua_script_input;
use crate::lua_api::globals::real::protected_globals::refuse_tainted_caller;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, frame_id_from_stack, val_to_string};
use crate::lua_api::script_helpers::{
    ScriptBinding, get_script_binding as get_rilua_script_binding,
    remove_script_binding as remove_rilua_script_binding, set_script as set_rilua_script,
};
use crate::lua_bridge::stack_val;
use rilua::vm::gc::arena::GcRef;
use rilua::vm::state::LuaState;
use rilua::vm::table::Table;
use rilua::{LuaResult, Val, error_without_position, runtime_error};
use script_binding_args as binding_args;
use script_support::{ScriptMethod, required_script, script_supported};
pub(crate) use script_support::{
    accept_xml_script, client_has_script, every_frame_accepts_xml_script,
};

pub(super) fn register_event(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    ensure_forbidden_aspect_absent(state, id, "EventRegistrations")?;
    let Some(event) = val_to_string(state, stack_val(state, 2)) else {
        return Err(runtime_error("RegisterEvent: event name required"));
    };
    let event = canonical_frame_event(event);
    ensure_registerable_event(state, id, &event)?;
    let changed = !refuses_listener(state, &event)? && add_listener(state, id, &event)?;
    state.push(Val::Bool(changed && !classic_reports_false(&event)));
    Ok(1)
}
/// Returns false if the frame had the same listener before.
fn add_listener(state: &mut LuaState, id: u64, event: &str) -> LuaResult<bool> {
    let newly_registered = borrow_state_mut(state)?
        .widgets
        .register_event_listener(id, event);
    if newly_registered {
        rilua_hlist_register_individual(state, id, event)?;
    }
    let filter_cleared = borrow_state_mut(state)?
        .widgets
        .clear_unit_event_filter(id, event);
    Ok(newly_registered || filter_cleared)
}
/// VERIFIED on Retail and Forever (clean-room item 59): the client checks the caller before it
/// stores a listener for a restricted event. A tainted caller gets false, no listener and
/// `ADDON_ACTION_FORBIDDEN`. INFERRED: the same on PTR. The Classic event lists restrict nothing.
fn refuses_listener(state: &mut LuaState, event: &str) -> LuaResult<bool> {
    use crate::event::valid_events::STRICT_CALLBACKS;
    Ok(STRICT_CALLBACKS
        && crate::event::is_restricted_event(event)
        && refuse_tainted_caller(state)?)
}
/// The Classic events.yaml files restrict nothing, so there is no data to change their result:
/// false for a restricted name of the base list, although the listener is stored.
fn classic_reports_false(event: &str) -> bool {
    use crate::event::valid_events::STRICT_CALLBACKS;
    !STRICT_CALLBACKS && crate::event::is_restricted_event(event)
}
/// Clean-room item 59 (d): with a usable unit, `RegisterUnitEvent` does not know the five
/// restricted callback events and does not check the caller. The other three are not registerable
/// at all; these are the two combat-log events that `RegisterEvent` knows. PTR INFERRED.
fn unit_form_is_unknown(event: &str, units: &[String]) -> bool {
    use crate::event::valid_events::STRICT_CALLBACKS;
    STRICT_CALLBACKS
        && !units.is_empty()
        && matches!(event, "COMBAT_LOG_EVENT" | "COMBAT_LOG_EVENT_UNFILTERED")
}
pub(super) fn register_unit_event(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    ensure_forbidden_aspect_absent(state, id, "EventRegistrations")?;
    let Some(event) = val_to_string(state, stack_val(state, 2)) else {
        state.push(Val::Bool(false));
        return Ok(1);
    };
    let event = canonical_frame_event(event);
    ensure_registerable_event(state, id, &event)?;
    let units = super::unit_event::scan_unit_arguments(state);
    if unit_form_is_unknown(&event, &units) {
        return Err(unknown_event_error(state, id, &event)?);
    }
    let changed = !refuses_listener(state, &event)? && add_unit_listener(state, id, &event, units)?;
    state.push(Val::Bool(changed));
    Ok(1)
}
fn add_unit_listener(
    state: &mut LuaState,
    id: u64,
    event: &str,
    units: Vec<String>,
) -> LuaResult<bool> {
    let (newly_registered, changed) = borrow_state_mut(state)?
        .widgets
        .register_unit_event_listener(id, event, units);
    if newly_registered {
        rilua_hlist_register_individual(state, id, event)?;
    }
    Ok(changed)
}

pub(super) fn unregister_event(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    ensure_forbidden_aspect_absent(state, id, "EventRegistrations")?;
    let Some(event) = val_to_string(state, stack_val(state, 2)) else {
        state.push(Val::Bool(false));
        return Ok(1);
    };
    let event = canonical_frame_event(event);
    ensure_unregisterable_event(state, id, &event)?;
    let was_registered = remove_registered_event(state, id, &event)?;
    if was_registered {
        rilua_hlist_unregister_individual(state, id, &event)?;
        #[cfg(feature = "retail-12-2-0")]
        super::callbacks::remove_event_callbacks(state, id, Some(&event))?;
    }
    let restricted = crate::event::is_restricted_event(&event);
    state.push(Val::Bool(was_registered && !restricted));
    Ok(1)
}

/// Whether the client knows the event on the current screen.
fn is_known_on_screen(state: &LuaState, event: &str) -> LuaResult<bool> {
    Ok(crate::event::is_known_in_game(event) || borrow_state(state)?.screen_kind.is_glue())
}

fn canonical_frame_event(event: String) -> String {
    // INFERRED: the original PerksProgram OnShow registers Perks_Program_CLOSE
    // while OnEvent matches PERKS_PROGRAM_CLOSE. Canonicalize known event names.
    let uppercase = event.to_ascii_uppercase();
    if crate::event::is_valid_event(&uppercase) {
        uppercase
    } else {
        event
    }
}

fn remove_registered_event(state: &mut LuaState, id: u64, event: &str) -> LuaResult<bool> {
    Ok(borrow_state_mut(state)?
        .widgets
        .unregister_event_listener(id, event))
}
/// An event that only `RegisterEventCallback` takes can be unregistered too: measured by
/// wowless in 12.2.0.71569.
fn ensure_unregisterable_event(state: &mut LuaState, id: u64, event: &str) -> LuaResult<()> {
    let known = crate::event::is_registerable_event(event) || crate::event::is_callback_event(event);
    if known && is_known_on_screen(state, event)? {
        return Ok(());
    }
    let sim = borrow_state(state)?;
    let frame_name = object_label(&sim, id);
    Err(error_without_position(format!(
        "{}:UnregisterEvent(): {}:UnregisterEvent(): Attempt to unregister unknown event \"{}\"",
        frame_name, frame_name, event
    )))
}

fn ensure_registerable_event(state: &mut LuaState, id: u64, event: &str) -> LuaResult<()> {
    if crate::event::is_registerable_event(event) && is_known_on_screen(state, event)? {
        return Ok(());
    }

    let sim = borrow_state(state)?;
    #[cfg(feature = "retail-12-1-0")]
    if event == "BATTLETAG_INVITE_SHOW" {
        let loading_blizzard_addon = sim
            .loading_addon_index
            .and_then(|idx| sim.addons.get(idx as usize))
            .is_some_and(|addon| addon.folder_name.starts_with("Blizzard_"));
        if loading_blizzard_addon {
            return Ok(());
        }
    }
    drop(sim);
    Err(unknown_event_error(state, id, event)?)
}

fn unknown_event_error(state: &LuaState, id: u64, event: &str) -> LuaResult<rilua::LuaError> {
    let frame_name = object_label(&*borrow_state(state)?, id);
    // Error reports of 2026 show this text without file and line.
    Ok(error_without_position(format!(
        "{frame_name}:RegisterEvent(): {frame_name}:RegisterEvent(): Attempt to register unknown event \"{event}\""
    )))
}
pub(super) fn unregister_all_events(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    ensure_forbidden_aspect_absent(state, id, "EventRegistrations")?;
    {
        let mut sim = borrow_state_mut(state)?;
        sim.widgets.unregister_all_event_listeners(id);
    }
    rilua_hlist_unregister_all(state, id)?;
    #[cfg(feature = "retail-12-2-0")]
    super::callbacks::remove_event_callbacks(state, id, None)?;
    Ok(0)
}
pub(super) fn register_all_events(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    ensure_forbidden_aspect_absent(state, id, "EventRegistrations")?;
    {
        let mut sim = borrow_state_mut(state)?;
        sim.widgets.register_all_event_listener(id);
    }
    rilua_hlist_register_all(state, id)?;
    Ok(0)
}
pub(super) fn is_event_registered(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    ensure_forbidden_aspect_absent(state, id, "EventRegistrations")?;
    let event =
        canonical_frame_event(val_to_string(state, stack_val(state, 2)).unwrap_or_default());
    let sim = borrow_state(state)?;
    let frame = sim.widgets.get(id);
    let registered = frame
        .map(|frame| frame_has_registered_event(frame, &event))
        .unwrap_or(false);
    let unit = frame
        .and_then(|frame| frame.registered_unit_events.get(&event))
        .and_then(|units| units.first().cloned());
    drop(sim);
    state.push(Val::Bool(registered));
    super::unit_event::push_registered_unit(state, unit.as_deref());
    Ok(2)
}
fn frame_has_registered_event(frame: &crate::widget::Frame, event: &str) -> bool {
    frame.registered_events.contains(event)
}
fn callback_name(state: &LuaState, unit: bool) -> LuaResult<Option<String>> {
    use crate::event::valid_events::{STRICT_CALLBACKS, callback_eligible};
    let value = stack_val(state, 2);
    let original = match value {
        Val::Num(number) if STRICT_CALLBACKS => number.to_string(),
        _ => match val_to_string(state, value) {
            Some(name) => name,
            None if !STRICT_CALLBACKS => return Ok(None),
            None => String::new(),
        },
    };
    let name = if STRICT_CALLBACKS {
        original.to_ascii_uppercase()
    } else {
        original.clone()
    };
    if (unit && !STRICT_CALLBACKS) || callback_eligible(&name, unit) {
        return Ok(Some(name));
    }
    let method = if unit {
        "RegisterUnitEventCallback"
    } else {
        "RegisterEventCallback"
    };
    Err(error_without_position(format!(
        "Frame:{method}(): Attempt to register unknown event \"{original}\""
    )))
}

fn callback_denied(state: &LuaState, event: &str) -> LuaResult<bool> {
    #[cfg(any(
        feature = "client-retail",
        feature = "client-ptr",
        feature = "client-wowforever",
        feature = "retail-12-0-0"
    ))]
    {
        use crate::event::valid_events::STRICT_CALLBACKS;
        if STRICT_CALLBACKS {
            return crate::lua_api::globals::real::event_callbacks::callback_event_restricted(
                state, event,
            );
        }
    }
    let _ = (state, event);
    Ok(false)
}

fn callback_returns_true(event: &str) -> bool {
    use crate::event::valid_events::STRICT_CALLBACKS;
    // A refused caller does not get here.
    if crate::client_profile::is_active_retail_12_2_0() || !crate::event::is_restricted_event(event)
    {
        return true;
    }
    STRICT_CALLBACKS && crate::event::valid_events::callback_event_gated(event)
}

pub(super) fn register_event_callback(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    ensure_forbidden_aspect_absent(state, id, "EventRegistrations")?;
    let Some(event) = callback_name(state, false)? else {
        state.push(Val::Bool(false));
        return Ok(1);
    };
    let callback = stack_val(state, 3);
    if !super::callbacks::is_event_callback(state, callback) {
        state.push(Val::Bool(false));
        return Ok(1);
    }
    if callback_denied(state, &event)? {
        state.push(Val::Bool(false));
        return Ok(1);
    }
    borrow_state_mut(state)?
        .widgets
        .register_event_listener(id, &event);
    super::callbacks::register_frame_event_callback(state, id, &event, callback)?;
    rilua_hlist_register_individual(state, id, &event)?;
    state.push(Val::Bool(callback_returns_true(&event)));
    Ok(1)
}
pub(super) fn register_unit_event_callback(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    ensure_forbidden_aspect_absent(state, id, "EventRegistrations")?;
    let Some(event) = callback_name(state, true)? else {
        state.push(Val::Bool(false));
        return Ok(1);
    };
    let callback = stack_val(state, 3);
    if !super::callbacks::is_event_callback(state, callback) {
        state.push(Val::Bool(false));
        return Ok(1);
    }
    if callback_denied(state, &event)? {
        state.push(Val::Bool(false));
        return Ok(1);
    }
    let unit_filter = val_to_string(state, stack_val(state, 4));
    borrow_state_mut(state)?
        .widgets
        .register_event_listener(id, &event);
    rilua_hlist_register_individual(state, id, &event)?;
    super::callbacks::register_unit_callback(state, id, &event, callback, unit_filter.as_deref())?;
    state.push(Val::Bool(callback_returns_true(&event)));
    Ok(1)
}

pub(super) fn set_propagate_keyboard_input(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    // TODO: combat lockdown check
    let propagate = matches!(stack_val(state, 2), Val::Bool(b) if b);
    if !propagate {
        ensure_forbidden_aspect_absent(state, id, "AlwaysPropagateInput")?;
    }
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut(id) {
        f.propagate_keyboard_input = propagate;
    }
    Ok(0)
}

pub(super) fn get_propagate_keyboard_input(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id_from_stack(state, 1)?;
    let propagate = read_keyboard_input_propagation(state, id)?;
    state.push(Val::Bool(propagate));
    Ok(1)
}

pub(super) fn set_script(state: &mut LuaState) -> LuaResult<u32> {
    let frame_id = frame_id_from_stack(state, 1)?;
    let handler_name = val_to_string(state, stack_val(state, 2))
        .ok_or_else(|| runtime_error("SetScript: handler name required"))?;
    ensure_forbidden_aspect_absent(state, frame_id, "ScriptBindings")?;
    let handler = stack_val(state, 3);
    let handler_name = changeable_script(state, frame_id, ScriptMethod::Set, &handler_name)?;
    let handler_name = handler_name.as_str();
    if matches!(handler, Val::Nil) {
        remove_rilua_script_binding(state, frame_id, handler_name, ScriptBinding::Normal);
    } else {
        let Val::Function(function_ref) = handler else {
            return Err(runtime_error(format!(
                "SetScript: handler for '{handler_name}' must be a function or nil"
            )));
        };
        install_script(state, frame_id, handler_name, function_ref)?;
    }
    Ok(0)
}

fn install_script(
    state: &mut LuaState,
    frame_id: u64,
    handler_name: &str,
    function_ref: GcRef<rilua::vm::closure::Closure>,
) -> LuaResult<()> {
    let function = rilua::Function::from_gc_ref(function_ref);
    crate::lua_api::loader_env::apply_loading_scoped_fenv_state(state, &function)
        .map_err(|error| runtime_error(error.to_string()))?;
    set_rilua_script(state, frame_id, handler_name, Val::Function(function_ref));
    switch_on_lua_script_input(state, frame_id, handler_name)
}

pub(super) fn get_script(state: &mut LuaState) -> LuaResult<u32> {
    let frame_id = frame_id_from_stack(state, 1)?;
    let handler_name = val_to_string(state, stack_val(state, 2))
        .ok_or_else(|| runtime_error("GetScript: handler name required"))?;
    ensure_forbidden_aspect_absent(state, frame_id, "ScriptBindings")?;
    let handler_name = match measured_script(state, frame_id, &handler_name)? {
        Some(script) => script.to_owned(),
        None => {
            match script_support::readable_script(state, frame_id, &handler_name)? {
                Some(script) => script.to_owned(),
                None => return Ok(0),
            }
        }
    };
    let binding = binding_args::optional_script_binding_from_stack(state, 3)?;
    let handler =
        get_rilua_script_binding(state, frame_id, &handler_name, binding).unwrap_or(Val::Nil);
    state.push(handler);
    Ok(1)
}

pub(super) fn has_script(state: &mut LuaState) -> LuaResult<u32> {
    let frame_id = frame_id_from_stack(state, 1)?;
    let handler_name = val_to_string(state, stack_val(state, 2))
        .ok_or_else(|| runtime_error("HasScript: handler name required"))?;
    if script_support::is_wrath_editbox_arrow(state, frame_id, &handler_name)? {
        state.push(Val::Nil);
        return Ok(1);
    }
    // HasScript reports whether the object *type* supports the handler, not
    // whether a handler is currently bound (use GetScript for that). This
    // matches the live client, including animations — e.g.
    // `Alpha:HasScript("OnFinished")` is always true regardless of binding.
    let has_script = match client_type_of(state, frame_id)? {
        Some(client_type) => client_type.script(&handler_name).is_some(),
        None => script_supported(state, frame_id, &handler_name)?,
    };
    state.push(Val::Bool(has_script));
    Ok(1)
}

pub(super) fn hook_script(state: &mut LuaState) -> LuaResult<u32> {
    let frame_id = frame_id_from_stack(state, 1)?;
    let handler_name = val_to_string(state, stack_val(state, 2))
        .ok_or_else(|| runtime_error("HookScript: handler name required"))?;
    ensure_forbidden_aspect_absent(state, frame_id, "ScriptBindings")?;
    let handler_name = changeable_script(state, frame_id, ScriptMethod::Hook, &handler_name)?;
    let handler_name = handler_name.as_str();
    let hook = stack_val(state, 3);
    let binding = binding_args::optional_script_binding_from_stack(state, 4)?;
    let Val::Function(hook_ref) = hook else {
        return Err(runtime_error(format!(
            "HookScript: hook for '{handler_name}' must be a function"
        )));
    };
    if binding_args::reject_unsupported_hook_binding(state, binding) {
        return Ok(1);
    }
    match get_rilua_script_binding(state, frame_id, handler_name, binding) {
        Some(old) => {
            binding_args::chain_hooked_script(state, frame_id, handler_name, old, hook);
        }
        None => install_script(state, frame_id, handler_name, hook_ref)?,
    }
    state.push(Val::Bool(true));
    Ok(1)
}

/// The object's name, or its type when it has none.
fn script_owner_label(state: &LuaState, frame_id: u64) -> String {
    let Ok(sim) = borrow_state(state) else {
        return String::new();
    };
    let Some(frame) = sim.widgets.get(frame_id) else {
        return String::new();
    };
    let object_type = frame
        .object_type_name
        .as_deref()
        .unwrap_or(frame.widget_type.as_str());
    frame.name.as_deref().unwrap_or(object_type).to_string()
}

/// The measured script list of the object's type. `None`: there is none, and
/// `script_support` decides.
fn client_type_of(
    state: &LuaState,
    frame_id: u64,
) -> LuaResult<Option<&'static crate::api_manifest::ClientWidget>> {
    Ok(borrow_state(state)?
        .widgets
        .get(frame_id)
        .and_then(crate::widget::Frame::client_type))
}

/// The script in the client's spelling, if the measured list of the object's type has it.
/// Like the client, the observed handler lists ignore the case of the requested name.
fn measured_script(
    state: &LuaState,
    frame_id: u64,
    name: &str,
) -> LuaResult<Option<&'static str>> {
    let client_type = client_type_of(state, frame_id)?;
    Ok(client_type.and_then(|client_type| client_type.script(name)))
}

/// The script that `SetScript` or `HookScript` changes, or the error of the client.
fn changeable_script(
    state: &LuaState,
    frame_id: u64,
    method: ScriptMethod,
    name: &str,
) -> LuaResult<String> {
    if client_type_of(state, frame_id)?.is_none() {
        return required_script(state, frame_id, method, name).map(str::to_owned);
    }
    if let Some(script) = measured_script(state, frame_id, name)? {
        return Ok(script.to_owned());
    }
    Err(missing_measured_script_error(state, frame_id, method, name)?)
}

fn missing_measured_script_error(
    state: &LuaState,
    frame_id: u64,
    method: ScriptMethod,
    name: &str,
) -> LuaResult<rilua::LuaError> {
    // A name that no object has: measured in 12.2.0.71601 (probe9 `error.widget.*.unknown`).
    if !client_has_script(name) {
        let (method, usage) = match method {
            ScriptMethod::Set => ("SetScript", "self:SetScript(scriptTypeName [, script])"),
            ScriptMethod::Hook => (
                "HookScript",
                "local success = self:HookScript(scriptTypeName, script [, bindingType])",
            ),
            ScriptMethod::Get => (
                "GetScript",
                "local script = self:GetScript(scriptTypeName [, bindingType])",
            ),
        };
        return Ok(runtime_error(format!(
            "bad argument #1 to '{method}' (Usage: {usage})"
        )));
    }
    // The text of the retail client, for example
    // `QuickKeybindTooltip doesn't have a "OnTooltipSetItem" script`.
    let sim = borrow_state(state)?;
    let frame = sim.widgets.get(frame_id);
    let frame_name = frame.and_then(|frame| frame.name.as_deref());
    Ok(runtime_error(format!(
        "{} doesn't have a \"{name}\" script",
        frame_name.unwrap_or("<unnamed>")
    )))
}

/// Insert `id` into the per-event hlist stored in registry["__event_individual"][event].
pub(super) fn rilua_hlist_register_individual(
    state: &mut LuaState,
    id: u64,
    event: &str,
) -> LuaResult<()> {
    let individual_val = crate::lua_api::methods::registry_get(state, "__event_individual");
    let Val::Table(individual) = individual_val else {
        return Ok(());
    };
    let event_key = state.gc.intern_string(event.as_bytes());
    let existing = state
        .gc
        .tables
        .get(individual)
        .map(|t| t.get_str(event_key, &state.gc.string_arena));
    let event_tbl = match existing {
        Some(Val::Table(t)) => t,
        _ => {
            let new_tbl = state.gc.alloc_table(Table::new());
            if let Some(t) = state.gc.tables.get_mut(individual) {
                let _ = t.raw_set(
                    Val::Str(event_key),
                    Val::Table(new_tbl),
                    &state.gc.string_arena,
                );
            }
            state.gc.barrier_back(individual);
            new_tbl
        }
    };
    rilua_hlist_insert(state, event_tbl, id)
}

/// Remove `id` from the per-event hlist.
pub(super) fn rilua_hlist_unregister_individual(
    state: &mut LuaState,
    id: u64,
    event: &str,
) -> LuaResult<()> {
    let individual_val = crate::lua_api::methods::registry_get(state, "__event_individual");
    let Val::Table(individual) = individual_val else {
        return Ok(());
    };
    let event_key = state.gc.intern_string(event.as_bytes());
    let existing = state
        .gc
        .tables
        .get(individual)
        .map(|t| t.get_str(event_key, &state.gc.string_arena));
    if let Some(Val::Table(event_tbl)) = existing {
        rilua_hlist_remove(state, event_tbl, id)?;
    }
    Ok(())
}

/// Insert `id` into the all-events hlist stored in registry["__event_all"].
pub(super) fn rilua_hlist_register_all(state: &mut LuaState, id: u64) -> LuaResult<()> {
    let all_val = crate::lua_api::methods::registry_get(state, "__event_all");
    if let Val::Table(all_tbl) = all_val {
        rilua_hlist_insert(state, all_tbl, id)?;
    }
    Ok(())
}

/// Remove `id` from all individual event hlists and the all-events hlist.
pub(super) fn rilua_hlist_unregister_all(state: &mut LuaState, id: u64) -> LuaResult<()> {
    remove_from_individual_hlists(state, id)?;
    remove_from_all_hlist(state, id)
}

fn remove_from_individual_hlists(state: &mut LuaState, id: u64) -> LuaResult<()> {
    let individual_val = crate::lua_api::methods::registry_get(state, "__event_individual");
    let Val::Table(individual) = individual_val else {
        return Ok(());
    };
    let sub_tables: Vec<GcRef<Table>> = state
        .gc
        .tables
        .get(individual)
        .map(|t| {
            t.hash_entries()
                .into_iter()
                .filter_map(|(_, v)| if let Val::Table(t) = v { Some(t) } else { None })
                .collect()
        })
        .unwrap_or_default();
    for event_tbl in sub_tables {
        rilua_hlist_remove(state, event_tbl, id)?;
    }
    Ok(())
}

fn remove_from_all_hlist(state: &mut LuaState, id: u64) -> LuaResult<()> {
    let all_val = crate::lua_api::methods::registry_get(state, "__event_all");
    if let Val::Table(all_tbl) = all_val {
        rilua_hlist_remove(state, all_tbl, id)?;
    }
    Ok(())
}

/// hlist insert: append id to array, record index in "_s" sub-table.
pub(super) fn rilua_hlist_insert(
    state: &mut LuaState,
    tbl: GcRef<Table>,
    id: u64,
) -> LuaResult<()> {
    let set = rilua_hlist_set(state, tbl);
    let already = state
        .gc
        .tables
        .get(set)
        .map(|t| t.get_int(id as i64) != Val::Nil)
        .unwrap_or(false);
    if already {
        return Ok(());
    }
    let n = hlist_len(state, tbl) + 1;
    if let Some(t) = state.gc.tables.get_mut(tbl) {
        let _ = t.raw_set(
            Val::Num(n as f64),
            Val::Num(id as f64),
            &state.gc.string_arena,
        );
    }
    state.gc.barrier_back(tbl);
    if let Some(s) = state.gc.tables.get_mut(set) {
        let _ = s.raw_set(
            Val::Num(id as f64),
            Val::Num(n as f64),
            &state.gc.string_arena,
        );
    }
    state.gc.barrier_back(set);
    Ok(())
}

/// hlist remove: swap-remove to keep array dense.
pub(super) fn rilua_hlist_remove(
    state: &mut LuaState,
    tbl: GcRef<Table>,
    id: u64,
) -> LuaResult<()> {
    let set = rilua_hlist_set(state, tbl);
    let idx = find_hlist_index(state, set, id);
    let Some(idx) = idx else {
        return Ok(());
    };
    let n = hlist_len(state, tbl);
    if idx != n {
        swap_last_to_slot(state, tbl, set, idx, n);
    }
    clear_hlist_tail(state, tbl, set, n, id);
    Ok(())
}

fn hlist_len(state: &LuaState, tbl: GcRef<Table>) -> usize {
    // Array storage can retain nil slots after removal. Use the length of
    // the dense listener sequence, not the allocated array size.
    state
        .gc
        .tables
        .get(tbl)
        .map(|t| t.len(&state.gc.string_arena))
        .unwrap_or(0)
}

fn find_hlist_index(state: &LuaState, set: GcRef<Table>, id: u64) -> Option<usize> {
    state
        .gc
        .tables
        .get(set)
        .and_then(|t| match t.get_int(id as i64) {
            Val::Num(n) if n > 0.0 => Some(n as usize),
            _ => None,
        })
}

fn swap_last_to_slot(
    state: &mut LuaState,
    tbl: GcRef<Table>,
    set: GcRef<Table>,
    idx: usize,
    n: usize,
) {
    let last_id = state
        .gc
        .tables
        .get(tbl)
        .and_then(|t| match t.get_int(n as i64) {
            Val::Num(lid) => Some(lid as u64),
            _ => None,
        });
    let Some(lid) = last_id else {
        return;
    };
    if let Some(t) = state.gc.tables.get_mut(tbl) {
        let _ = t.raw_set(
            Val::Num(idx as f64),
            Val::Num(lid as f64),
            &state.gc.string_arena,
        );
    }
    state.gc.barrier_back(tbl);
    if let Some(s) = state.gc.tables.get_mut(set) {
        let _ = s.raw_set(
            Val::Num(lid as f64),
            Val::Num(idx as f64),
            &state.gc.string_arena,
        );
    }
    state.gc.barrier_back(set);
}

fn clear_hlist_tail(state: &mut LuaState, tbl: GcRef<Table>, set: GcRef<Table>, n: usize, id: u64) {
    if let Some(t) = state.gc.tables.get_mut(tbl) {
        let _ = t.raw_set(Val::Num(n as f64), Val::Nil, &state.gc.string_arena);
    }
    state.gc.barrier_back(tbl);
    if let Some(s) = state.gc.tables.get_mut(set) {
        let _ = s.raw_set(Val::Num(id as f64), Val::Nil, &state.gc.string_arena);
    }
    state.gc.barrier_back(set);
}

/// Get or create the "_s" set sub-table of a hlist table.
pub(super) fn rilua_hlist_set(state: &mut LuaState, tbl: GcRef<Table>) -> GcRef<Table> {
    let key_ref = state.gc.intern_string_static(b"_s");
    let existing = state
        .gc
        .tables
        .get(tbl)
        .map(|t| t.get_str(key_ref, &state.gc.string_arena));
    if let Some(Val::Table(s)) = existing {
        return s;
    }
    let new_set = state.gc.alloc_table(Table::new());
    if let Some(t) = state.gc.tables.get_mut(tbl) {
        let _ = t.raw_set(
            Val::Str(key_ref),
            Val::Table(new_set),
            &state.gc.string_arena,
        );
    }
    state.gc.barrier_back(tbl);
    new_set
}

#[cfg(test)]
mod tests {
    use super::frame_has_registered_event;
    use crate::widget::{Frame, WidgetType};

    #[test]
    fn frame_has_registered_event_uses_set_membership() {
        let mut frame = Frame::new(WidgetType::Frame, Some("EventFrame".to_string()), None);
        frame.registered_events.insert("PLAYER_LOGIN".to_string());

        assert!(frame_has_registered_event(&frame, "PLAYER_LOGIN"));
        assert!(!frame_has_registered_event(&frame, "PLAYER_LOGOUT"));
    }
}
