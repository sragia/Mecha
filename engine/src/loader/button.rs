//! Button texture and text application from XML.

use rilua::Val;

use crate::lua_api::LoaderEnv;
use crate::lua_api::frame::methods::button_anchor_hierarchy::show_as_button_text;
use crate::lua_api::frame::methods::text_attribute_event::set_frame_text_value;
use crate::lua_api::methods::{table_get, val_to_string};

use super::error::LoadError;
use super::helpers::{escape_lua_string, get_size_values, lua_global_ref};
use super::stack_taint::{SlotSource, slot_source, with_optional_source, with_slot_source};
use super::xml_lua_args::XmlLuaArgs;

/// One XML state texture of a button, with the Lua expressions its generated code uses.
/// `get` and `set` are the native functions, not the public methods of the button.
struct ButtonTextureSlot<'a> {
    button_name: &'a str,
    button: String,
    get: String,
    set: String,
    texture: &'a crate::xml::TextureXml,
    /// What the texture gets without an `alphaMode`. The highlight of a button blends like every
    /// texture then (3.3.5: whoa, `CSimpleButton::LoadXML`), other than that of a script.
    default_blend: Option<&'static str>,
}

impl<'a> ButtonTextureSlot<'a> {
    fn bind(
        button_name: &'a str,
        button_ref_name: &str,
        method: &str,
        texture: &'a crate::xml::TextureXml,
        args: &mut XmlLuaArgs,
    ) -> Self {
        Self {
            button_name,
            button: lua_global_ref(button_ref_name),
            get: args.bind_special_texture_method(&method.replace("Set", "Get")),
            set: args.bind_special_texture_method(method),
            texture,
            default_blend: (method == "SetHighlightTexture").then_some("BLEND"),
        }
    }
}

/// Generate the setter portion of button texture Lua code (atlas or file path).
fn generate_texture_setter_code(slot: &ButtonTextureSlot<'_>) -> String {
    let ButtonTextureSlot {
        button, get, set, ..
    } = slot;
    if let Some(atlas) = &slot.texture.atlas {
        let use_atlas_size = slot.texture.use_atlas_size == Some(true);
        format!(
            "do\n    local tex = {get}({button})\n    if tex then tex:SetAtlas(\"{}\", {use_atlas_size}) end\nend\n",
            escape_lua_string(atlas)
        )
    } else if let Some(file) = &slot.texture.file {
        format!("{set}({button}, \"{}\")\n", escape_lua_string(file))
    } else {
        String::new()
    }
}

/// Generate the publication of a named button texture.
fn generate_texture_global_snippet(slot: &ButtonTextureSlot<'_>, args: &mut XmlLuaArgs) -> String {
    let Some(name) = &slot.texture.name else {
        return String::new();
    };
    let publish = args.bind_region_publisher();
    let name = args.bind_string(
        &crate::lua_api::globals::create_frame::replace_parent_prefix(name, slot.button_name),
    );
    let ButtonTextureSlot { button, get, .. } = slot;
    format!("do local t = {get}({button}) if t then {publish}(t, {name}) end end\n")
}

fn generate_texture_layout_snippet(slot: &ButtonTextureSlot<'_>, args: &mut XmlLuaArgs) -> String {
    let ButtonTextureSlot {
        button,
        get,
        texture,
        ..
    } = slot;
    let mut code = format!(
        "do\n    local parent = {button}\n    local tex = {get}(parent)\n    if tex then\n"
    );

    if let Some(size) = &texture.size {
        let (x, y) = get_size_values(size);
        match (x, y) {
            (Some(x), Some(y)) => code.push_str(&format!("        tex:SetSize({x}, {y})\n")),
            (Some(x), None) => code.push_str(&format!("        tex:SetWidth({x})\n")),
            (None, Some(y)) => code.push_str(&format!("        tex:SetHeight({y})\n")),
            (None, None) => {}
        }
    }

    if let Some(anchors) = &texture.anchors {
        code.push_str("        tex:ClearAllPoints()\n");
        code.push_str(&args.anchor_code(anchors, "tex", slot.button_name));
    } else if texture.set_all_points == Some(true) {
        code.push_str("        tex:SetAllPoints(true)\n");
    }

    code.push_str(&generate_texture_tex_coords_snippet(texture));
    if let Some(animations) = &texture.animations {
        for group in &animations.animations {
            if group.is_virtual != Some(true) {
                code.push_str(&super::helpers_anim::generate_animation_group_code(
                    group, "tex",
                ));
            }
        }
    }

    code.push_str("    end\nend\n");
    code
}

fn generate_texture_tex_coords_snippet(texture: &crate::xml::TextureXml) -> String {
    let Some(tex_coords) = &texture.tex_coords else {
        return String::new();
    };

    let left = tex_coords.left.unwrap_or(0.0);
    let right = tex_coords.right.unwrap_or(1.0);
    let top = tex_coords.top.unwrap_or(0.0);
    let bottom = tex_coords.bottom.unwrap_or(1.0);
    format!("        tex:SetTexCoord({left}, {right}, {top}, {bottom})\n")
}

/// Generate the per-button field assignment for a button texture parentKey.
///
/// WoW exposes custom parentKeys on button texture slots as fields on the button
/// itself (for example `<NormalTexture parentKey="texture">` gives
/// `button.texture`). The normal button slot (`NormalTexture`, `HighlightTexture`,
/// etc.) still exists via the getter/setter methods; this only mirrors the extra
/// Lua field expected by Blizzard code.
fn generate_texture_parent_key_snippet(slot: &ButtonTextureSlot<'_>) -> String {
    let Some(parent_key) = slot.texture.parent_key.as_deref() else {
        return String::new();
    };
    let ButtonTextureSlot { button, get, .. } = slot;
    let parent_key = escape_lua_string(parent_key);
    format!(
        "do local b = {button} local t = b and {get}(b) if b and t then b[\"{parent_key}\"] = t end end\n"
    )
}

/// Generate Lua code for a single button texture (atlas or file path),
/// and register the texture as a global if it has a `$parent`-prefixed name.
fn generate_button_texture_code(slot: &ButtonTextureSlot<'_>, args: &mut XmlLuaArgs) -> String {
    let mut code = generate_texture_setter_code(slot);
    code.push_str(&generate_texture_layout_snippet(slot, args));
    code.push_str(&generate_texture_presentation(slot));
    code.push_str(&generate_texture_parent_key_snippet(slot));
    code.push_str(&generate_texture_global_snippet(slot, args));
    code
}

fn generate_texture_presentation(slot: &ButtonTextureSlot<'_>) -> String {
    let mut commands = String::new();
    if let Some(scale) = slot.texture.scale {
        commands.push_str(&format!("t:SetScale({scale}); "));
    }
    if let Some(blend) = slot.texture.effective_blend_mode().or(slot.default_blend) {
        let blend = escape_lua_string(blend);
        commands.push_str(&format!("t:SetBlendMode(\"{blend}\"); "));
    }
    for call in slot.texture.draw_options().lua_calls("t") {
        commands.push_str(&call);
        commands.push_str("; ");
    }
    if commands.is_empty() {
        return commands;
    }
    let ButtonTextureSlot { button, get, .. } = slot;
    format!("do local t = {get}({button}) if t then {commands} end end\n")
}

/// Apply button textures (NormalTexture, PushedTexture, etc.) from a FrameXml to a button.
///
/// First ensures texture children exist for ALL XML texture slots (atlas, file, or empty),
/// then generates Lua code to set atlas/file on them. This ordering is critical: Lua code
/// calls `Get*Texture()` which returns nil if the child doesn't exist yet.
pub fn apply_button_textures_with_ref(
    env: &LoaderEnv<'_>,
    frame_xml: &crate::xml::FrameXml,
    button_name: &str,
    button_id: u64,
    inherits: &str,
) -> Result<(), LoadError> {
    let texture_slots = button_texture_slots(frame_xml, inherits);

    // Create texture children for ALL slots BEFORE running Lua code.
    // The Lua atlas path calls Get*Texture() which needs the child to exist.
    ensure_button_texture_children(env, &texture_slots, button_id);
    let reference = format!("__frame_{button_id}");
    for (source, slots) in group_slots_by_source(env, frame_xml, inherits, &texture_slots)? {
        with_optional_source(env, &source, || {
            apply_button_texture_lua(env, &slots, &reference, button_name)
        })?;
    }
    Ok(())
}

type SlotGroup<'a> = (SlotSource, Vec<(&'static str, &'a crate::xml::TextureXml)>);

/// Join neighbouring slots with one source, so that each group is one chunk.
fn group_slots_by_source<'a>(
    env: &LoaderEnv<'_>,
    frame_xml: &crate::xml::FrameXml,
    inherits: &str,
    slots: &'a [(&'static str, &'static str, Option<crate::xml::TextureXml>); 6],
) -> Result<Vec<SlotGroup<'a>>, LoadError> {
    let mut groups: Vec<SlotGroup<'a>> = Vec::new();
    for ((method, _, texture), (_, _, declared)) in slots.iter().zip(BUTTON_TEXTURE_SLOT_DEFS) {
        let Some(texture) = texture else {
            continue;
        };
        let source = slot_source(env, frame_xml, inherits, |frame| declared(frame).is_some())?;
        match groups.last_mut() {
            Some((last, group)) if *last == source => group.push((*method, texture)),
            _ => groups.push((source, vec![(*method, texture)])),
        }
    }
    Ok(groups)
}

type SlotAccessor = fn(&crate::xml::FrameXml) -> Option<&crate::xml::TextureXml>;

const BUTTON_TEXTURE_SLOT_DEFS: [(&str, &str, SlotAccessor); 6] = [
    (
        "SetNormalTexture",
        "NormalTexture",
        crate::xml::FrameXml::normal_texture,
    ),
    (
        "SetPushedTexture",
        "PushedTexture",
        crate::xml::FrameXml::pushed_texture,
    ),
    (
        "SetHighlightTexture",
        "HighlightTexture",
        crate::xml::FrameXml::highlight_texture,
    ),
    (
        "SetDisabledTexture",
        "DisabledTexture",
        crate::xml::FrameXml::disabled_texture,
    ),
    (
        "SetCheckedTexture",
        "CheckedTexture",
        crate::xml::FrameXml::checked_texture,
    ),
    (
        "SetDisabledCheckedTexture",
        "DisabledCheckedTexture",
        crate::xml::FrameXml::disabled_checked_texture,
    ),
];

fn button_texture_slots(
    frame_xml: &crate::xml::FrameXml,
    inherits: &str,
) -> [(&'static str, &'static str, Option<crate::xml::TextureXml>); 6] {
    BUTTON_TEXTURE_SLOT_DEFS.map(|(method, parent_key, accessor)| {
        (
            method,
            parent_key,
            resolve_button_texture_slot(frame_xml, inherits, accessor),
        )
    })
}

fn resolve_button_texture_slot(
    frame_xml: &crate::xml::FrameXml,
    inherits: &str,
    slot: fn(&crate::xml::FrameXml) -> Option<&crate::xml::TextureXml>,
) -> Option<crate::xml::TextureXml> {
    if let Some(texture) = slot(frame_xml) {
        return Some(crate::xml::resolve_texture_inheritance(texture));
    }

    crate::xml::get_template_chain(inherits)
        .iter()
        .rev()
        .find_map(|entry| slot(&entry.frame).cloned())
        .map(|texture| crate::xml::resolve_texture_inheritance(&texture))
}

fn apply_button_texture_lua(
    env: &LoaderEnv<'_>,
    slots: &[(&'static str, &crate::xml::TextureXml)],
    button_ref_name: &str,
    button_name: &str,
) -> Result<(), LoadError> {
    let mut args = XmlLuaArgs::default();
    let mut lua_code = String::new();
    for (method, texture) in slots {
        let slot =
            ButtonTextureSlot::bind(button_name, button_ref_name, method, texture, &mut args);
        lua_code.push_str(&generate_button_texture_code(&slot, &mut args));
    }
    if lua_code.is_empty() {
        return Ok(());
    }
    env.exec_with_args(&lua_code, &args.values).map_err(|e| {
        LoadError::Lua(format!(
            "Failed to apply button textures to {}: {}",
            button_name, e
        ))
    })
}

/// Ensure texture children exist for all button XML texture slots.
/// Creates empty texture children for any slot that has an XML element,
/// regardless of whether it has atlas/file attributes.
fn ensure_button_texture_children(
    env: &LoaderEnv<'_>,
    slots: &[(&'static str, &'static str, Option<crate::xml::TextureXml>); 6],
    button_id: u64,
) {
    use crate::lua_api::frame::methods::methods_helpers::get_or_create_button_texture;
    for (_, parent_key, tex_opt) in slots {
        if tex_opt.is_none() {
            continue;
        }
        let mut state = env.state().borrow_mut();
        get_or_create_button_texture(&mut state, button_id, parent_key);
    }
}

/// Resolve the text key for a button: frame attribute takes priority, then inherited templates.
fn resolve_button_text_key(frame_xml: &crate::xml::FrameXml, inherits: &str) -> Option<String> {
    if let Some(t) = &frame_xml.text {
        return Some(t.clone());
    }
    if !inherits.is_empty() {
        let template_chain = crate::xml::get_template_chain(inherits);
        return template_chain
            .iter()
            .find_map(|entry| entry.frame.text.clone());
    }
    None
}

fn resolve_button_text_child<'a>(
    frame_xml: &'a crate::xml::FrameXml,
    inherits: &str,
) -> Option<crate::xml::FontStringXml> {
    if let Some(button_text) = frame_xml.button_text() {
        return Some(button_text.clone());
    }

    crate::xml::get_template_chain(inherits)
        .iter()
        .rev()
        .find_map(|entry| entry.frame.button_text().cloned())
}

/// Resolve a button font ref slot (NormalFont/HighlightFont/DisabledFont) from a frame
/// or its inherited template chain.
fn resolve_button_font_slot(
    frame_xml: &crate::xml::FrameXml,
    inherits: &str,
    accessor: fn(&crate::xml::FrameXml) -> Option<&crate::xml::FontRefXml>,
) -> Option<crate::xml::FontRefXml> {
    if let Some(font_ref) = accessor(frame_xml) {
        return Some(font_ref.clone());
    }
    crate::xml::get_template_chain(inherits)
        .iter()
        .rev()
        .find_map(|entry| accessor(&entry.frame).cloned())
}

fn frame_normal_font(frame_xml: &crate::xml::FrameXml) -> Option<&crate::xml::FontRefXml> {
    frame_xml.children.iter().find_map(|c| match c {
        crate::xml::FrameChildElement::NormalFont(f) => Some(f),
        _ => None,
    })
}

fn frame_highlight_font(frame_xml: &crate::xml::FrameXml) -> Option<&crate::xml::FontRefXml> {
    frame_xml.children.iter().find_map(|c| match c {
        crate::xml::FrameChildElement::HighlightFont(f) => Some(f),
        _ => None,
    })
}

fn frame_disabled_font(frame_xml: &crate::xml::FrameXml) -> Option<&crate::xml::FontRefXml> {
    frame_xml.children.iter().find_map(|c| match c {
        crate::xml::FrameChildElement::DisabledFont(f) => Some(f),
        _ => None,
    })
}

fn font_ref_style(font_ref: &crate::xml::FontRefXml) -> Option<&str> {
    font_ref
        .style
        .as_deref()
        .or(font_ref.inherits.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn generate_button_font_setter(button_name: &str, method: &str, style: &str) -> String {
    format!(
        "do local fo = _G[\"{style}\"] if fo and {btn} and {btn}.{method} then {btn}:{method}(fo) end end\n",
        style = escape_lua_string(style),
        btn = lua_global_ref(button_name),
        method = method,
    )
}

/// Apply button font references (NormalFont/HighlightFont/DisabledFont) from XML.
///
/// `<NormalFont style="GameFontNormalSmall"/>` is parsed into FrameChildElement variants
/// but is otherwise inert; this turns those declarations into runtime
/// `Button:SetNormalFontObject(_G["GameFontNormalSmall"])` calls so the button text
/// child picks up the font/size/outline/color from the font object.
pub fn apply_button_fonts_with_ref(
    env: &LoaderEnv<'_>,
    frame_xml: &crate::xml::FrameXml,
    button_name: &str,
    button_ref_name: &str,
    inherits: &str,
) -> Result<(), LoadError> {
    let slots: [(
        &str,
        fn(&crate::xml::FrameXml) -> Option<&crate::xml::FontRefXml>,
    ); 3] = [
        ("SetNormalFontObject", frame_normal_font),
        ("SetHighlightFontObject", frame_highlight_font),
        ("SetDisabledFontObject", frame_disabled_font),
    ];

    let lua_code: String = slots
        .iter()
        .filter_map(|(method, accessor)| {
            let font_ref = resolve_button_font_slot(frame_xml, inherits, *accessor)?;
            let style = font_ref_style(&font_ref)?.to_string();
            Some(generate_button_font_setter(button_ref_name, method, &style))
        })
        .collect();

    if lua_code.is_empty() {
        return Ok(());
    }

    env.exec(&lua_code).map_err(|e| {
        LoadError::Lua(format!(
            "Failed to apply button fonts to {}: {}",
            button_name, e
        ))
    })?;
    Ok(())
}

/// Apply button text from the text attribute and ButtonText child element.
pub fn apply_button_text(
    env: &LoaderEnv<'_>,
    frame_xml: &crate::xml::FrameXml,
    button_name: &str,
    button_id: u64,
    inherits: &str,
) -> Result<(), LoadError> {
    create_button_text(env, frame_xml, button_name, button_id, inherits)?;
    apply_button_text_key(env, frame_xml, button_id, inherits)
}

/// Create the region of the ButtonText child that the frame or its templates declare.
pub(crate) fn create_button_text(
    env: &LoaderEnv<'_>,
    frame_xml: &crate::xml::FrameXml,
    button_name: &str,
    button_id: u64,
    inherits: &str,
) -> Result<(), LoadError> {
    let Some(button_text) = resolve_button_text_child(frame_xml, inherits) else {
        return Ok(());
    };
    let declares = |frame: &crate::xml::FrameXml| frame.button_text().is_some();
    with_slot_source(env, frame_xml, inherits, declares, || {
        let region = super::xml_fontstring::create_fontstring_from_xml_with_ref(
            env,
            &button_text,
            button_name,
            &format!("__frame_{button_id}"),
            "ARTWORK",
            0,
        )?;
        let Some(region) = region else {
            return Ok(());
        };
        env.with_state(|state| show_as_button_text(state, button_id, region))
            .map_err(|error| LoadError::Lua(error.to_string()))
    })
}

/// Set the button text from the `text` attribute, which can name a global string.
pub(crate) fn apply_button_text_key(
    env: &LoaderEnv<'_>,
    frame_xml: &crate::xml::FrameXml,
    button_id: u64,
    inherits: &str,
) -> Result<(), LoadError> {
    let Some(text) = resolve_button_text_key(frame_xml, inherits) else {
        return Ok(());
    };
    env.with_state(|state| {
        let global = table_get(state, Val::Table(state.global), &text);
        let text = val_to_string(state, global).unwrap_or(text);
        set_frame_text_value(state, button_id, Some(text), false).map(drop)
    })
    .map_err(|error| LoadError::Lua(error.to_string()))
}
