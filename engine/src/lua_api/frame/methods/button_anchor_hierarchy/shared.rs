//! Shared helper functions used across submodules.

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
use crate::lua_api::frame::methods::core_state::identity::object_label;
=======
use crate::lua_api::SimState;
use crate::lua_api::frame::methods::core_state::identity::object_type_name;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
use crate::lua_api::globals::create_frame::helpers_shared::{
    expand_parent_name, global_owns_name, is_retail_secure_named_object_publication, naming_parent,
    public_name, publish_global_name_if_vacant, publish_named_object_to_global_env,
    remember_ordinary_xml_name,
};
use crate::lua_api::methods::{
    borrow_state, extract_frame_id, frame_id_from_stack, frame_ref, val_to_string,
};
use crate::lua_bridge::{FromStack, stack_val};
use crate::widget::AnchorPoint;
use rilua::vm::state::LuaState;
use rilua::{LuaError, LuaResult, Val};

/// Validate one literal template and return its name if it is from the frame registry.
pub(super) fn resolve_region_frame_template<'a>(
    state: &mut LuaState,
    name: Option<&'a str>,
    specialized_exists: impl FnOnce(&mut LuaState, &str) -> bool,
) -> LuaResult<Option<&'a str>> {
    let Some(name) = name else { return Ok(None) };
    if specialized_exists(state, name) {
        return Ok(None);
    }
    if crate::xml::get_template(name).is_some() {
        return Ok(Some(name));
    }
    Err(crate::lua_api::globals::create_frame::unknown_child_template(state, name))
}

/// Extract an optional number from the stack, including numeric strings.
pub(super) fn opt_f32(state: &LuaState, index: i32) -> Option<f32> {
    crate::lua_api::frame::methods::methods_helpers::numeric_f32(state, stack_val(state, index))
}

/// Extract an optional String from the stack, returns None for non-string.
pub(super) fn opt_string(state: &LuaState, index: i32) -> Option<String> {
    match stack_val(state, index) {
        Val::Str(_) => String::from_stack(state, index).ok(),
        _ => None,
    }
}

/// The target of an anchor or a line endpoint. A string must name a region at
/// the call; `None` only for a value that is neither a region nor a string.
pub(super) fn required_anchor_target_id(
    state: &mut LuaState,
    frame_id: u64,
    value: Val,
    method: &str,
) -> LuaResult<Option<usize>> {
    if let Some(id) = extract_frame_id(state, value) {
        return Ok(Some(id as usize));
    }
    match val_to_string(state, value) {
        Some(name) => required_region_id_by_name(state, frame_id, &name, method).map(Some),
        None => Ok(None),
    }
}

/// One lookup, during the call. The error has the name as the caller wrote it
/// (VERIFIED for Retail and Mists, clean-room 180 and 184).
pub(super) fn required_region_id_by_name(
    state: &mut LuaState,
    frame_id: u64,
    name: &str,
    method: &str,
) -> LuaResult<usize> {
    if let Some(id) = region_id_by_name(state, frame_id, name) {
        return Ok(id);
    }
    let label = region_label(&*borrow_state(state)?, frame_id);
    Err(runtime_error(format!(
        "{label}:{method}(): Couldn't find region named '{name}'"
    )))
}

fn region_id_by_name(state: &mut LuaState, frame_id: u64, name: &str) -> Option<usize> {
    let name = {
        let sim = borrow_state(state).ok()?;
        expand_parent_name(&sim, naming_parent(&sim, frame_id), name).into_owned()
    };
    let key_ref = state.gc.intern_string(name.as_bytes());
    let global = state
        .gc
        .tables
        .get(state.global)
        .map(|table| table.get_str(key_ref, &state.gc.string_arena))
        .unwrap_or(Val::Nil);
    extract_frame_id(state, global).map(|id| id as usize)
}

/// How an anchor error names its object: the name, or the result of `GetObjectType` (VERIFIED for
/// Retail and Mists, clean-room 184).
pub(crate) fn region_label(sim: &SimState, id: u64) -> String {
    sim.widgets.get(id).map_or_else(String::new, |frame| {
        public_name(frame)
            .unwrap_or_else(|| object_type_name(frame))
            .to_owned()
    })
}

/// Reads `relativePoint`: an unknown name is an error, a value that is no text counts as left out.
pub(super) fn resolve_relative_point_from_val(
    state: &LuaState,
    id: u64,
    value: Val,
    default: AnchorPoint,
) -> LuaResult<AnchorPoint> {
    if !matches!(value, Val::Str(_)) {
        return Ok(default);
    }
    let name = val_to_string(state, value).unwrap_or_default();
    let unknown = format!("Unknown region point {name}");
    AnchorPoint::from_str(&name).ok_or_else(|| point_error(state, id, "SetPoint", &unknown))
}

/// The client's words for a wrong point, such as `Frame:SetPoint(): Invalid region point X`.
/// VERIFIED by the tests that wowless runs on the real client, and by an error report of December
/// 2024 (`WorldMapFrame:SetPoint(): Usage: ...`): neither a file and line nor an addon's name.
pub(super) fn point_error(state: &LuaState, id: u64, method: &str, reason: &str) -> LuaError {
    match borrow_state(state) {
        Ok(sim) => {
            let label = object_label(&sim, id);
            rilua::error_without_position(format!("{label}:{method}(): {reason}"))
        }
        Err(error) => error,
    }
}

pub(super) fn frame_global_or_ref(state: &mut LuaState, id: u64) -> LuaResult<Val> {
    let frame_name = {
        let sim = borrow_state(state)?;
        sim.widgets.get(id).and_then(|frame| frame.name.clone())
    };
    if let Some(name) = frame_name {
        let key_ref = state.gc.intern_string(name.as_bytes());
        let global = state
            .gc
            .tables
            .get(state.global)
            .map(|table| table.get_str(key_ref, &state.gc.string_arena))
            .unwrap_or(Val::Nil);
        if extract_frame_id(state, global) == Some(id) {
            return Ok(global);
        }
    }
    frame_ref(state, id)
}

fn publish_retail_secure_named_child(
    state: &mut LuaState,
    name: &str,
    child_ref: Val,
    hide_from_global_env: bool,
) -> LuaResult<()> {
    if !hide_from_global_env {
        publish_global_name_if_vacant(state, name, child_ref);
    }
    crate::lua_api::globals::security::publish_secure_env_key_if_vacant(state, name, child_ref)?;
    Ok(())
}

/// Which existing global keeps a name that a new child object declares.
#[derive(Clone, Copy)]
enum ExistingGlobalPolicy {
    /// The rule of named frames and regions.
    Native,
    /// Any non-nil value, simulator placeholders included.
    Keep,
    Replace,
}

fn publish_ordinary_named_child(
    state: &mut LuaState,
    name: &str,
    child_id: u64,
    child_ref: Val,
    policy: ExistingGlobalPolicy,
) -> LuaResult<()> {
    let published = match policy {
        ExistingGlobalPolicy::Native if global_owns_name(state, name)? => false,
        ExistingGlobalPolicy::Keep => publish_global_name_if_vacant(state, name, child_ref),
        ExistingGlobalPolicy::Native | ExistingGlobalPolicy::Replace => {
            publish_named_object_to_global_env(state, name, child_ref, false)?;
            true
        }
    };
    if published {
        remember_ordinary_xml_name(state, name, child_id)?;
    }
    Ok(())
}

fn named_child_global_publication_state(state: &mut LuaState) -> LuaResult<(bool, bool)> {
    if crate::client_profile::is_active_retail_12_1_5() {
        let sim = borrow_state(state)?;
        return Ok((
            sim.loading_hide_from_global_env,
            is_retail_secure_named_object_publication(&sim),
        ));
    }
    Ok((false, false))
}

/// Publish a named texture, mask, line or font string.
pub(crate) fn bind_named_region_global(
    state: &mut LuaState,
    name: &str,
    region_id: u64,
) -> LuaResult<()> {
    bind_named_global_with_policy(state, name, region_id, ExistingGlobalPolicy::Native)
}

/// XML-only native step: publish the declared name of a special texture (texture, name).
pub(crate) fn publish_region_for_xml(state: &mut LuaState) -> LuaResult<u32> {
    let region_id = frame_id_from_stack(state, 1)?;
    let name = String::from_stack(state, 2)?;
    bind_named_region_global(state, &name, region_id)?;
    Ok(0)
}

/// Publish a named animation group or control point.
pub(super) fn bind_named_child_global(
    state: &mut LuaState,
    name: &str,
    child_id: u64,
) -> LuaResult<()> {
    bind_named_global_with_policy(state, name, child_id, ExistingGlobalPolicy::Replace)
}

pub(super) fn bind_named_animation_global(
    state: &mut LuaState,
    name: &str,
    child_id: u64,
) -> LuaResult<()> {
    bind_named_global_with_policy(state, name, child_id, ExistingGlobalPolicy::Keep)
}

fn bind_named_global_with_policy(
    state: &mut LuaState,
    name: &str,
    child_id: u64,
    policy: ExistingGlobalPolicy,
) -> LuaResult<()> {
    let (hide_from_global_env, retail_secure_xml_name) =
        named_child_global_publication_state(state)?;
    let child_ref = frame_ref(state, child_id)?;
    if retail_secure_xml_name {
        return publish_retail_secure_named_child(state, name, child_ref, hide_from_global_env);
    }
    publish_ordinary_named_child(state, name, child_id, child_ref, policy)
}
