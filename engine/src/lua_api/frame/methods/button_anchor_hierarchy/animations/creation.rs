use crate::lua_api::animation::AnimationType;
use crate::lua_api::methods::{borrow_state, borrow_state_mut, frame_id_from_stack, frame_ref};
use crate::lua_bridge::{FromStack, stack_val};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, Val, runtime_error};

use super::super::font_strings::resolve_child_name;
use super::super::shared::{bind_named_animation_global, bind_named_child_global};

pub(in crate::lua_api::frame::methods::button_anchor_hierarchy) fn animation_config_noop(
    _state: &mut LuaState,
) -> LuaResult<u32> {
    Ok(0)
}

pub(in crate::lua_api::frame::methods::button_anchor_hierarchy) fn set_scale_dispatch(
    state: &mut LuaState,
) -> LuaResult<u32> {
    use crate::lua_api::methods::extract_frame_id;
    if extract_frame_id(state, stack_val(state, 1)).is_some() {
        return crate::lua_api::frame::methods::core_state::set_scale(state);
    }
    animation_config_noop(state)
}

// ── Creation ──────────────────────────────────────────────────────────────────

/// CreateAnimationGroup([name [, inherits]]) -> animationGroup
pub(in crate::lua_api::frame::methods::button_anchor_hierarchy) fn create_animation_group(
    state: &mut LuaState,
) -> LuaResult<u32> {
    let parent_id = frame_id_from_stack(state, 1)?;
    let name_raw = Option::<String>::from_stack(state, 2)?;
    let template_name = Option::<String>::from_stack(state, 3)?;
    let template = super::templates::prepare_group_template(state, template_name.as_deref())?;
    let name = resolve_child_name(state, name_raw, parent_id);
    let child_id = register_animation_group(state, parent_id, name.as_deref())?;
    crate::lua_api::globals::real::source_location::record_creation_place(state, child_id)?;
    if let Some(name) = name.as_deref() {
        bind_named_child_global(state, name, child_id)?;
    }
    let val = frame_ref(state, child_id)?;
    state.push(val);
    super::templates::apply_template(state, template, val)?;
    Ok(1)
}

fn register_animation_group(
    state: &LuaState,
    parent_id: u64,
    name: Option<&str>,
) -> LuaResult<u64> {
    use crate::lua_api::animation::AnimGroupState;
    use crate::widget::{Frame, WidgetType};
    let mut child = Frame::new(WidgetType::Frame, name.map(str::to_owned), Some(parent_id));
    child.object_type_name = Some("AnimationGroup".to_string());
    let child_id = child.id;
    let mut group = AnimGroupState::new(parent_id);
    group.name = name.map(str::to_owned);
    group.frame_id = Some(child_id);
    let mut sim = borrow_state_mut(state)?;
    let gid = sim.next_anim_group_id;
    sim.next_anim_group_id += 1;
    sim.animation_groups.insert(gid, group);
    sim.anim_frame_to_group.insert(child_id, gid);
    sim.widgets.register(child);
    sim.widgets.add_child(parent_id, child_id);
    sim.invalidate_strata_buckets();
    Ok(child_id)
}

/// CreateAnimation([type [, name [, templateName]]]) -> animation
pub(in crate::lua_api::frame::methods::button_anchor_hierarchy) fn create_animation(
    state: &mut LuaState,
) -> LuaResult<u32> {
    let group_frame_id = frame_id_from_stack(state, 1)?;
    let anim_type_str = super::super::shared::opt_string(state, 2);
    let anim_name_raw: Option<String> = Option::<String>::from_stack(state, 3)?;
    let template_name = Option::<String>::from_stack(state, 4)?;
    let group_id = lookup_anim_group_id(state, group_frame_id)?;
    let template = super::templates::find_factory_template(state, group_id, template_name)?;
    let anim_type = requested_type(anim_type_str.as_deref().unwrap_or("Animation"));
    let name = resolve_child_name(state, anim_name_raw, group_frame_id);
    let (child_id, anim) = build_animation_child(state, group_frame_id, name.clone(), anim_type)?;
    register_animation(state, group_frame_id, group_id, child_id, anim)?;
    crate::lua_api::globals::real::source_location::record_creation_place(state, child_id)?;
    if let Some(name) = &name {
        bind_named_animation_global(state, name, child_id)?;
    }
    let val = frame_ref(state, child_id)?;
    attach_animation_specific_methods(state, val, anim_type)?;
    if let Some(template) = template {
        super::templates::apply_factory_template(state, template, val)?;
    }
    state.push(val);
    Ok(1)
}

/// How the XML loader asks for its `<TextureCoordTranslation>`.
pub(crate) const XML_TEXTURE_COORD_TRANSLATION: &str = "<TextureCoordTranslation>";

/// MEASURED (12.2.0.71601, `anim.kinds.*`): `CreateAnimation("TextureCoordTranslation")` gives a plain
/// Animation without `SetOffset`, as for a name that the client does not know. The kind only comes
/// from XML, where Blizzard uses it.
fn requested_type(name: &str) -> AnimationType {
    if name == XML_TEXTURE_COORD_TRANSLATION {
        return AnimationType::TextureCoordTranslation;
    }
    match AnimationType::from_str(name) {
        AnimationType::TextureCoordTranslation
            if crate::client_profile::is_active_retail_12_2_0() =>
        {
            AnimationType::Animation
        }
        kind => kind,
    }
}

fn attach_animation_specific_methods(
    state: &mut LuaState,
    val: Val,
    anim_type: AnimationType,
) -> LuaResult<()> {
    if methods_belong_to_type(anim_type.as_str()) {
        return Ok(());
    }
    register_type_methods(state, val, anim_type.as_str())?;
    #[cfg(feature = "retail-12-2-0")]
    crate::lua_api::secret_boundary::guard_methods(state, val, None);
    Ok(())
}

/// Whether the method table of the type has the methods of `register_type_methods`.
/// The profiles without observed widget types have them on each object instead.
pub(super) fn methods_belong_to_type(type_name: &str) -> bool {
    crate::api_manifest::widget(type_name).is_some()
}

/// Register the methods that only this type of animation object has.
pub(crate) fn register_type_methods(
    state: &mut LuaState,
    methods: Val,
    type_name: &str,
) -> LuaResult<()> {
    if type_name == "ControlPoint" {
        return super::path::attach_control_point_methods(state, methods);
    }
    match AnimationType::from_str(type_name) {
        AnimationType::VertexColor => {
            let Val::Table(table) = methods else {
                return Err(runtime_error("VertexColor frame reference must be a table"));
            };
            super::super::register_animation_vertex_color(state, table)
        }
        AnimationType::Path => super::path::attach_path_methods(state, methods),
        anim_type => super::transforms::attach_transform_methods(state, methods, anim_type),
    }
}

fn lookup_anim_group_id(state: &mut LuaState, group_frame_id: u64) -> LuaResult<u64> {
    let sim = borrow_state(state)?;
    sim.anim_frame_to_group
        .get(&group_frame_id)
        .copied()
        .ok_or_else(|| runtime_error("CreateAnimation called on non-AnimationGroup"))
}

fn build_animation_child(
    state: &mut LuaState,
    group_frame_id: u64,
    name: Option<String>,
    anim_type: crate::lua_api::animation::AnimationType,
) -> LuaResult<(u64, crate::lua_api::animation::AnimState)> {
    use crate::lua_api::animation::AnimState;
    use crate::widget::{Frame, WidgetType};
    let mut child = Frame::new(WidgetType::Frame, name.clone(), Some(group_frame_id));
    child.object_type_name = Some(anim_type.as_str().to_string());
    let child_id = child.id;
    let mut anim = AnimState::new(anim_type);
    anim.name = name;

    let mut sim = borrow_state_mut(state)?;
    sim.widgets.register(child);
    Ok((child_id, anim))
}

fn register_animation(
    state: &mut LuaState,
    group_frame_id: u64,
    group_id: u64,
    child_id: u64,
    anim: crate::lua_api::animation::AnimState,
) -> LuaResult<()> {
    let mut sim = borrow_state_mut(state)?;
    let group = sim
        .animation_groups
        .get_mut(&group_id)
        .ok_or_else(|| runtime_error("Animation group not found"))?;
    let idx = group.animations.len();
    group.animations.push(anim);
    sim.anim_frame_to_anim.insert(child_id, (group_id, idx));
    sim.widgets.add_child(group_frame_id, child_id);
    sim.invalidate_strata_buckets();
    Ok(())
}
