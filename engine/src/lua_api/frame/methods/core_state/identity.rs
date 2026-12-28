//! Identity and map-ID methods: SetID, GetID, GetMapID, GetUiMapID, SetMapID,
//! GetName, GetDebugName, GetObjectType, IsObjectType.

use super::helpers::frame_id;
use crate::lua_api::frame::methods::button_anchor_hierarchy::find_live_parent_key;
use crate::lua_api::frame::methods::methods_helpers::{
    can_change_protected_state_for, emit_addon_action_blocked,
};
use crate::lua_api::methods::{
    borrow_state, borrow_state_mut, create_string, frame_ref, val_to_string,
};
use crate::lua_bridge::{FromStack, stack_val};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val};

const INTERNAL_GENERATED_NAME_PREFIXES: &[&str] = &[
    "__tpl_",
    "__tex_",
    "__font_",
    "__line_",
    "__anim_",
    "__frame_",
    "__Blizzard_",
];

pub fn set_id(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id(state, 1)?;
    let user_id = i32::from_stack(state, 2)?;
    if !can_change_protected_state_for(state, id) {
        emit_addon_action_blocked(state, id, "SetID");
        return Ok(0);
    }
    let mut sim = borrow_state_mut(state)?;
    if let Some(f) = sim.widgets.get_mut(id) {
        f.user_id = user_id;
    }
    Ok(0)
}

pub fn get_id(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id(state, 1)?;
    let sim = borrow_state(state)?;
    let result = sim.widgets.get(id).map(|f| f.user_id).unwrap_or(0);
    drop(sim);
    state.push(Val::Num(result as f64));
    Ok(1)
}

pub fn get_map_id(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id(state, 1)?;
    let sim = borrow_state(state)?;
    let result = sim
        .quest_blobs
        .get(&id)
        .map(|b| b.map_id as i32)
        .unwrap_or(0);
    drop(sim);
    state.push(Val::Num(result as f64));
    Ok(1)
}

pub fn get_ui_map_id(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id(state, 1)?;
    let sim = borrow_state(state)?;
    let result = sim
        .fog_of_war_frames
        .get(&id)
        .and_then(|fog| fog.ui_map_id)
        .or_else(|| {
            sim.unit_position_frames
                .get(&id)
                .and_then(|unit_state| unit_state.ui_map_id)
        })
        .unwrap_or_else(|| {
            sim.quest_blobs
                .get(&id)
                .map(|b| b.map_id as i32)
                .unwrap_or(0)
        });
    drop(sim);
    state.push(Val::Num(result as f64));
    Ok(1)
}

pub fn set_map_id(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id(state, 1)?;
    let map_id = i32::from_stack(state, 2)?;
    let mut sim = borrow_state_mut(state)?;
    if frame_object_type_matches(&sim, id, "FogOfWarFrame") {
        set_fog_of_war_map_id(&mut sim, id, map_id);
    } else if frame_object_type_matches(&sim, id, "UnitPositionFrame") {
        set_unit_position_map_id(&mut sim, id, map_id);
    } else {
        sim.quest_blobs.entry(id).or_default().map_id = map_id as u32;
    }
    Ok(0)
}

fn frame_object_type_matches(
    sim: &crate::lua_api::state::SimState,
    id: u64,
    expected: &str,
) -> bool {
    sim.widgets
        .get(id)
        .and_then(|frame| frame.object_type_name.as_deref())
        .is_some_and(|name| name.eq_ignore_ascii_case(expected))
}

fn set_fog_of_war_map_id(sim: &mut crate::lua_api::state::SimState, id: u64, map_id: i32) {
    sim.fog_of_war_frames.entry(id).or_default().ui_map_id = Some(map_id);
    if let Some(frame) = sim.widgets.get_mut_visual(id) {
        frame.fog_of_war_ui_map_id = Some(map_id);
    }
}

fn set_unit_position_map_id(sim: &mut crate::lua_api::state::SimState, id: u64, map_id: i32) {
    sim.unit_position_frames
        .entry(id)
        .or_insert_with(|| crate::lua_api::state::UnitPositionFrameState {
            ui_map_id: None,
            units: Vec::new(),
            unit_colors: std::collections::HashMap::new(),
            mouse_over_units: Vec::new(),
            player_ping_scale: 1.0,
            player_ping_textures: std::collections::HashMap::new(),
            player_ping_active: false,
            player_ping_duration: None,
            player_ping_fade_duration: None,
            is_finalized: false,
        })
        .ui_map_id = Some(map_id);
}

pub fn get_name(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id(state, 1)?;
    let name = borrow_state(state)?
        .widgets
        .get(id)
        .and_then(|frame| visible_name(frame).map(str::to_owned));
    let name_val = match name {
        Some(name) => create_string(state, &name),
        None => Val::Nil,
    };
    state.push(name_val);
    Ok(1)
}

pub fn get_debug_name(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id(state, 1)?;
    let prefers_key = !matches!(stack_val(state, 2), Val::Nil | Val::Bool(false));
    let name = debug_name(state, id, prefers_key)?;
    let name = create_string(state, &name);
    state.push(name);
    Ok(1)
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
/// What an object can be called.
struct Names {
    name: Option<String>,
    /// The key that its parent has for it.
    key: Option<String>,
    parent: Option<u64>,
    address: u32,
}

fn names(state: &mut LuaState, id: u64) -> LuaResult<Names> {
    let (name, parent) = {
        let sim = borrow_state(state)?;
        let frame = sim.widgets.get(id);
        let name = frame.and_then(visible_name).map(str::to_owned);
        (name, frame.and_then(|frame| frame.parent_id))
    };
    let key = find_live_parent_key(state, id)?;
    let address = match frame_ref(state, id)? {
        Val::Table(frame) => frame.index(),
        _ => 0,
    };
    Ok(Names {
        name,
        key: val_to_string(state, key),
        parent,
        address,
    })
}

/// VERIFIED (wiki, Object:GetDebugName): the global name; else the parent's debug name with its
/// key for the object, or with the object's address; nothing for an unnamed frame without a
/// parent. INFERRED: the names above an object follow `prefers_key` too, and an unnamed frame
/// without a parent stays empty in front of its children.
fn debug_name(state: &mut LuaState, id: u64, prefers_key: bool) -> LuaResult<String> {
    let mut path = String::new();
    let mut next = Some(id);
    while let Some(id) = next {
        let own = names(state, id)?;
        let text = match (own.name, own.key) {
            (Some(name), None) => return Ok(name + &path),
            (Some(name), _) if !prefers_key => return Ok(name + &path),
            (_, Some(key)) => key,
            (None, None) if own.parent.is_none() => return Ok(path),
            (None, None) => format!("{:x}", own.address),
        };
        path = format!(".{text}{path}");
        next = own.parent;
    }
    Ok(path)
}

/// The objects above an object and itself, from the outside in, by the parent's key, the global
/// name or the address: `UIParent, PVEFrame, LFGListFrame.SearchPanel.SearchBox`.
fn path_from_the_top(state: &mut LuaState, id: u64) -> LuaResult<String> {
    let mut path = String::new();
    let mut next = Some(id);
    while let Some(id) = next {
        let own = names(state, id)?;
        path = match (own.key, own.name, own.parent) {
            (Some(key), ..) => format!(".{key}{path}"),
            (None, Some(name), Some(_)) => format!(", {name}{path}"),
            (None, Some(name), None) => format!("{name}{path}"),
            (None, None, Some(_)) => format!(".{:x}{path}", own.address),
            (None, None, None) => format!("{:08x}{path}", own.address),
        };
        next = own.parent;
    }
    Ok(path)
}

/// How the client's errors about anchors name a region: its debug name and the objects above it.
/// VERIFIED by about thirty error reports of 2025 and 2026, e.g.
/// `[SecondaryStatusTrackingBarContainer UIParent, BT4BarStatus.content,
/// StatusTrackingBarManager.SecondaryStatusTrackingBarContainer]`, and by wowless for unnamed
/// frames without a parent.
pub(crate) fn name_and_path(state: &mut LuaState, id: u64) -> LuaResult<String> {
    let name = debug_name(state, id, false)?;
    let path = path_from_the_top(state, id)?;
    if name.is_empty() || name == path {
        return Ok(path);
    }
    Ok(format!("{name} {path}"))
}

/// The name of an object as `GetName` tells it.
pub(crate) fn visible_name(frame: &crate::widget::Frame) -> Option<&str> {
    let name = frame.name.as_deref()?;
    (!is_internal_generated_name(name)).then_some(name)
}

/// The type of an object as `GetObjectType` tells it.
pub(crate) fn visible_object_type(frame: &crate::widget::Frame) -> &str {
    if matches!(frame.widget_type, crate::widget::WidgetType::WorldFrame) {
        return "Frame";
    }
    if let Some(client_type) = frame.client_type() {
        return client_type.object_type;
    }
    let own = frame.object_type_name.as_deref();
    own.unwrap_or_else(|| frame.widget_type.as_str())
}

/// How the client calls an object in its error texts: by its name, or its type.
pub(crate) fn object_label(sim: &crate::lua_api::state::SimState, id: u64) -> String {
    let label = sim.widgets.get(id).map_or("Frame", |frame| {
        visible_name(frame).unwrap_or_else(|| visible_object_type(frame))
    });
    label.to_owned()
}

fn is_internal_generated_name(name: &str) -> bool {
=======
pub(crate) fn is_internal_generated_name(name: &str) -> bool {
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    INTERNAL_GENERATED_NAME_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

/// The result of `GetObjectType`.
pub(crate) fn object_type_name(frame: &crate::widget::Frame) -> &str {
    if matches!(frame.widget_type, crate::widget::WidgetType::WorldFrame) {
        return "Frame";
    }
    match frame.object_type_name.as_deref() {
        // `CreateFrame` knows the type by another name (clean room answer 238).
        Some("Checkout") if crate::client_profile::ACTIVE.shares_retail_12_api() => {
            "BlizzardCheckout"
        }
        Some(name) => name,
        None => frame.widget_type.as_str(),
    }
}

pub fn get_object_type(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id(state, 1)?;
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let object_type = borrow_state(state)?
        .widgets
        .get(id)
        .map_or("Frame", visible_object_type)
        .to_owned();
=======
    let object_type = {
        let sim = borrow_state(state)?;
        sim.widgets
            .get(id)
            .map_or("Frame", object_type_name)
            .to_string()
    };
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    let object_type_val = create_string(state, &object_type);
    state.push(object_type_val);
    Ok(1)
}

pub fn is_object_type(state: &mut LuaState) -> LuaResult<u32> {
    let id = frame_id(state, 1)?;
    let requested = String::from_stack(state, 2)?;
    let result = {
        let sim = borrow_state(state)?;
        sim.widgets
            .get(id)
            .map(|frame| {
                if matches!(frame.widget_type, crate::widget::WidgetType::WorldFrame) {
                    // The client says "Frame" for its type.
                    let as_frame = crate::api_manifest::widget("Frame");
                    return requested.eq_ignore_ascii_case("WorldFrame")
                        || requested.eq_ignore_ascii_case("Region")
                        || as_frame.is_some_and(|frame| frame.is_a(&requested));
                }
                if let Some(client_type) = frame.client_type() {
                    return client_type.is_a(&requested);
                }
                if requested.eq_ignore_ascii_case("Region") {
                    return true;
                }
                let actual = frame
                    .object_type_name
                    .as_deref()
                    .unwrap_or(frame.widget_type.as_str());
                actual.eq_ignore_ascii_case(&requested)
                    || frame.widget_type.as_str().eq_ignore_ascii_case(&requested)
                    || widget_type_inherits(frame.widget_type, &requested)
                    || (requested.eq_ignore_ascii_case("Animation")
                        && sim.anim_frame_to_anim.contains_key(&id))
            })
            .unwrap_or(false)
    };
    state.push(Val::Bool(result));
    Ok(1)
}

fn widget_type_inherits(widget_type: crate::widget::WidgetType, requested: &str) -> bool {
    match widget_type {
        crate::widget::WidgetType::Button => requested.eq_ignore_ascii_case("Frame"),
        crate::widget::WidgetType::CheckButton => {
            requested.eq_ignore_ascii_case("Button") || requested.eq_ignore_ascii_case("Frame")
        }
        crate::widget::WidgetType::Cooldown
        | crate::widget::WidgetType::EditBox
        | crate::widget::WidgetType::GameTooltip
        | crate::widget::WidgetType::MessageFrame
        | crate::widget::WidgetType::Minimap
        | crate::widget::WidgetType::Model
        | crate::widget::WidgetType::ModelScene
        | crate::widget::WidgetType::ScrollFrame
        | crate::widget::WidgetType::SimpleHTML
        | crate::widget::WidgetType::Slider
        | crate::widget::WidgetType::StatusBar
        | crate::widget::WidgetType::ColorSelect => requested.eq_ignore_ascii_case("Frame"),
        crate::widget::WidgetType::PlayerModel => {
            requested.eq_ignore_ascii_case("Model") || requested.eq_ignore_ascii_case("Frame")
        }
        crate::widget::WidgetType::FontString
        | crate::widget::WidgetType::Line
        | crate::widget::WidgetType::Texture => requested.eq_ignore_ascii_case("Region"),
        crate::widget::WidgetType::Frame | crate::widget::WidgetType::WorldFrame => false,
    }
}
