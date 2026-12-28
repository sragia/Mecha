//! Texture creation from XML definitions.

use crate::lua_api::LoaderEnv;
use crate::xml::collect_texture_mixins;

use super::helpers::{
    emit_region_parent_refs, emit_region_size, escape_lua_string, lua_frame_ref_by_id,
    resolve_masked_texture_key,
};
use super::helpers_anim::generate_animation_group_code;
use super::xml_color::{lua_channels, lua_color_name};
use super::xml_lua_args::XmlLuaArgs;
use std::borrow::Cow;

fn emit_file_code(texture: &crate::xml::TextureXml) -> String {
    if let Some(file) = &texture.file {
        return format!(
            r#"
        tex:SetTexture("{}")
        "#,
            escape_lua_string(file)
        );
    }
    String::new()
}

fn emit_atlas_code(texture: &crate::xml::TextureXml, is_mask: bool) -> String {
    if let Some(atlas) = &texture.atlas {
        let use_atlas_size = texture
            .use_atlas_size
            .unwrap_or_else(|| is_mask || unsized_texture_has_free_axis(texture));
        return format!(
            r#"
        tex:SetAtlas("{}", {})
        "#,
            escape_lua_string(atlas),
            use_atlas_size
        );
    }
    String::new()
}

fn emit_tex_coords_code(texture: &crate::xml::TextureXml) -> String {
    if let Some(tc) = &texture.tex_coords {
        let left = tc.left.unwrap_or(0.0);
        let right = tc.right.unwrap_or(1.0);
        let top = tc.top.unwrap_or(0.0);
        let bottom = tc.bottom.unwrap_or(1.0);
        return format!(
            r#"
        tex:SetTexCoord({}, {}, {}, {})
        "#,
            left, right, top, bottom
        );
    }
    String::new()
}

/// Generate Lua code for texture source (file or atlas) and size.
///
/// `is_mask`: MaskTextures default to `useAtlasSize=true` when not explicit,
/// matching WoW behavior where masks auto-size from their atlas.  This matters
/// because the mask frame must be larger than the icon so the icon samples only
/// the opaque center of the mask texture.
fn generate_texture_source_code(
    texture: &crate::xml::TextureXml,
    is_mask: bool,
    args: &mut XmlLuaArgs,
) -> String {
    let mut code = String::new();
    code.push_str(&emit_file_code(texture));
    code.push_str(&emit_atlas_code(texture, is_mask));
    code.push_str(&emit_tex_coords_code(texture));
    code.push_str(&emit_region_size("tex", texture.size.as_ref()));
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    code.push_str(&intrinsic_file_size_code(texture, args));
=======
    code.push_str(&intrinsic_file_size_code(texture));
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    code
}

fn unsized_texture_has_free_axis(texture: &crate::xml::TextureXml) -> bool {
    texture.size.is_none()
        && texture.set_all_points != Some(true)
        && texture.anchors.as_ref().is_some_and(|anchors| {
            let (width, height) = intrinsic_texture_axes(anchors);
            width || height
        })
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
fn intrinsic_file_size_code(texture: &crate::xml::TextureXml, args: &mut XmlLuaArgs) -> String {
    // The layout takes the size of the file itself, also when the file changes later.
    if crate::client_profile::ACTIVE.sizes_textures_from_their_source()
        || texture.file.is_none()
=======
fn intrinsic_file_size_code(texture: &crate::xml::TextureXml) -> String {
    if texture.file.is_none()
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
        || texture.atlas.is_some()
        || texture.size.is_some()
        || texture.set_all_points == Some(true)
    {
        return String::new();
    }
    // Without authored anchors the loader supplies SetAllPoints.
    let Some(anchors) = &texture.anchors else {
        return String::new();
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let (width, height) = intrinsic_texture_axes(anchors);
    let mut code = String::new();
    if width {
        let file_width = args.bind_file_dimension("GetFileWidth");
        code.push_str(&format!(
            "\n        tex:SetWidth({file_width}(tex))\n        "
        ));
    }
    if height {
        let file_height = args.bind_file_dimension("GetFileHeight");
        code.push_str(&format!(
            "\n        tex:SetHeight({file_height}(tex))\n        "
        ));
    }
    code
=======
    let set_size = match intrinsic_texture_axes(anchors) {
        (true, true) => "tex:SetSize(width, height)",
        (true, false) => "tex:SetWidth(width)",
        (false, true) => "tex:SetHeight(height)",
        (false, false) => return String::new(),
    };
    format!(
        r#"
        do
            local __registry = GetGlobalEnvironment().debug.getregistry()
            local width, height = __registry["__wow_texture_file_size"](tex)
            {set_size}
        end
        "#
    )
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn intrinsic_texture_axes(anchors: &crate::xml::AnchorsXml) -> (bool, bool) {
    let mut points = anchors
        .anchors
        .iter()
        .map(|anchor| super::helpers::anchor_points(anchor).0);
    let Some(first) = points.next() else {
        return (true, true);
    };
    // Canonical point order is the three columns of each of the three rows.
    points.fold((true, true), |(width, height), point| {
        (
            width && point.horizontal_factor() == first.horizontal_factor(),
            height && point.sort_key() / 3 == first.sort_key() / 3,
        )
    })
}

pub(super) fn texture_color_method(texture: &crate::xml::TextureXml) -> &'static str {
    if texture.file.is_some() || texture.atlas.is_some() {
        "SetVertexColor"
    } else {
        "SetColorTexture"
    }
}

<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
=======
fn emit_named_color_code(name: &str, color_method: &str) -> String {
    format!(
        r#"
        do
            local c = {name}
            if c then
                tex:{color_method}(c:GetRGBA())
            end
        end
        "#,
        name = name,
        color_method = color_method
    )
}

pub(super) fn emit_rgba_color_code(
    target: &str,
    color: &crate::xml::ColorXml,
    color_method: &str,
) -> String {
    format!(
        r#"
        {target}:{color_method}({})
        "#,
        lua_channels(color, 1.0).join(", ")
    )
}

>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
fn emit_color_code(texture: &crate::xml::TextureXml) -> String {
    let Some(color) = &texture.color else {
        return String::new();
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    format!(
        "\n        tex:{}({})\n        ",
        texture_color_method(texture),
        color.lua_values()
    )
=======
    let color_method = texture_color_method(texture);

    if let Some(name) = lua_color_name(color) {
        emit_named_color_code(name, color_method)
    } else {
        emit_rgba_color_code("tex", color, color_method)
    }
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
}

fn emit_gradient_code(texture: &crate::xml::TextureXml) -> String {
    let Some(gradient) = &texture.gradient else {
        return String::new();
    };
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    let orientation = gradient.orientation.as_deref().unwrap_or("HORIZONTAL");
    let end = |color: &Option<crate::xml::ColorXml>| {
        let values = color.as_ref().map(crate::xml::ColorXml::lua_values);
        format!(
            "(function(r, g, b, a) return {{ r = r, g = g, b = b, a = a }} end)({})",
            values.as_deref().unwrap_or("1, 1, 1, 1")
        )
    };
    format!(
        "\n        tex:SetGradient(\"{}\", {}, {})\n        ",
        escape_lua_string(&orientation.to_uppercase()),
        end(&gradient.min_color),
        end(&gradient.max_color),
=======
    let orientation = gradient.orientation.as_deref().unwrap_or("VERTICAL");
    format!(
        r#"
        tex:SetGradient("{}", {}, {})
        "#,
        escape_lua_string(orientation),
        gradient_stop(gradient.min_color.as_ref()),
        gradient_stop(gradient.max_color.as_ref()),
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    )
}

/// One end of a `<Gradient>`; an absent element is white.
fn gradient_stop(color: Option<&crate::xml::ColorXml>) -> String {
    let [r, g, b, a] = color.map_or_else(
        || ["1", "1", "1", "1"].map(String::from),
        |color| lua_channels(color, 1.0),
    );
    format!("{{ r = {r}, g = {g}, b = {b}, a = {a} }}")
}

fn emit_tiling_flags_code(texture: &crate::xml::TextureXml, is_line: bool) -> String {
    let mut code = String::new();
    if texture.wants_horiz_tile() {
        code.push_str("\n        tex:SetHorizTile(true)\n        ");
    }
    if texture.wants_vert_tile() {
        code.push_str("\n        tex:SetVertTile(true)\n        ");
    }
    // A Line takes it with its anchors.
    if texture.set_all_points == Some(true) && !is_line {
        code.push_str("\n        tex:SetAllPoints(true)\n        ");
    }
    code
}

/// Generate Lua code for texture visual properties (color, tiling, parentKey).
fn generate_texture_visual_code(texture: &crate::xml::TextureXml, is_line: bool) -> String {
    let mut code = String::new();
    code.push_str(&emit_color_code(texture));
    code.push_str(&emit_gradient_code(texture));
    code.push_str(&emit_tiling_flags_code(texture, is_line));
    let mut calls = texture.draw_options().lua_calls("tex");
    calls.extend(texture.attribute_lua_calls("tex"));
    for call in calls {
        code.push_str(&format!("\n        {call}\n        "));
    }
    code.push_str(&emit_region_parent_refs(
        "tex",
        texture.parent_key.as_deref(),
        texture.parent_array.as_deref(),
    ));
    code
}

/// Generate Lua Mixin() calls for texture mixins (from inherits and direct mixin attr).
fn generate_mixin_code(texture: &crate::xml::TextureXml, args: &mut XmlLuaArgs) -> String {
    let mixins = collect_texture_mixins(texture);
    if mixins.is_empty() {
        return String::new();
    }
    let mut code = String::new();
    let inherited = collect_texture_mixins(&crate::xml::TextureXml {
        mixin: None,
        ..texture.clone()
    });
    for m in &mixins {
        code.push_str(&super::helpers::region_mixin_code(
            "tex",
            m,
            inherited.contains(m),
            args,
        ));
    }
    code
}

fn emit_create_header(
    tex_name: Option<&str>,
    parent_ref_name: &str,
    create_region: &str,
    draw_layer: &str,
    sub_level: i32,
    args: &mut XmlLuaArgs,
) -> String {
    let mut code = format!(
        r#"
        local parent = {}
        local tex = {}(parent, {}, "{}")
        "#,
        args.bind_frame_ref(parent_ref_name),
        create_region,
        args.bind_region_name(tex_name),
        escape_lua_string(draw_layer)
    );
    if sub_level != 0 {
        code.push_str(&format!(
            "\n        tex:SetDrawLayer(\"{}\", {})\n        ",
            draw_layer, sub_level
        ));
    }
    code
}

fn emit_line_thickness(texture: &crate::xml::TextureXml, is_line: bool) -> String {
    if is_line {
        if let Some(t) = texture.thickness {
            return format!("\n        tex:SetThickness({})\n        ", t);
        }
    }
    String::new()
}

fn emit_texture_visibility(texture: &crate::xml::TextureXml) -> String {
    let mut code = String::new();
    if texture.hidden == Some(true) {
        code.push_str("\n        tex:Hide()\n        ");
    }
    if let Some(a) = texture.alpha {
        code.push_str(&format!("\n        tex:SetAlpha({})\n        ", a));
    }
    if let Some(mode) = texture.effective_blend_mode() {
        code.push_str(&format!(
            "\n        tex:SetBlendMode(\"{}\")\n        ",
            mode
        ));
    }
    code
}

/// Mask the textures that the `childKey` paths name. The `pcall` covers only
/// the lookup, which raises when a frame inside the path is missing.
fn emit_masked_textures(
    texture: &crate::xml::TextureXml,
    is_mask: bool,
    args: &mut XmlLuaArgs,
) -> String {
    let Some(masked) = texture.masked_textures.as_ref().filter(|_| is_mask) else {
        return String::new();
    };
    let mut code = String::new();
    for key in masked
        .entries
        .iter()
        .filter_map(|entry| entry.child_key.as_deref())
    {
        let path = resolve_masked_texture_key(key);
        let mask = args.bind_texture_masker();
        let key = escape_lua_string(key);
        code.push_str(&format!(
            r#"
        do
            local __found, __masked = pcall(function() return {path} end)
            {mask}(tex, __found and __masked or nil, "{key}")
        end
        "#,
        ));
    }
    code
}

/// Build the Lua code string that creates and configures a texture.
pub(super) fn build_texture_lua(
    tex_name: Option<&str>,
    texture: &crate::xml::TextureXml,
    parent_ref_name: &str,
    subst_parent_name: &str,
    draw_layer: &str,
    is_mask: bool,
    is_line: bool,
    sub_level: i32,
    args: &mut XmlLuaArgs,
) -> String {
    let create_region = args.bind_texture_creator(is_mask, is_line);
    let mut code = emit_create_header(
        tex_name,
        parent_ref_name,
        &create_region,
        draw_layer,
        sub_level,
        args,
    );
    append_texture_properties(&mut code, texture, is_mask, is_line, args);
    if is_line {
        append_line_anchors(&mut code, texture, subst_parent_name, args);
    } else {
        append_texture_anchors(&mut code, texture, subst_parent_name, args);
    }
    append_texture_finalize(&mut code, texture, is_mask, args);
    code
}

fn append_texture_properties(
    code: &mut String,
    texture: &crate::xml::TextureXml,
    is_mask: bool,
    is_line: bool,
    args: &mut XmlLuaArgs,
) {
    code.push_str(&generate_mixin_code(texture, args));
    code.push_str(&emit_line_thickness(texture, is_line));
    code.push_str(&generate_texture_source_code(texture, is_mask, args));
    if let Some(scale) = texture.scale {
        code.push_str(&format!("tex:SetScale({scale})\n"));
    }
    code.push_str(&generate_texture_visual_code(texture, is_line));
}

fn append_texture_finalize(
    code: &mut String,
    texture: &crate::xml::TextureXml,
    is_mask: bool,
    args: &mut XmlLuaArgs,
) {
    code.push_str(&emit_texture_visibility(texture));
    code.push_str(&emit_masked_textures(texture, is_mask, args));
    code.push_str(&super::xml_frame_codegen::generate_key_values_code(
        texture.key_values.as_ref(),
        "tex",
    ));
    let mut has_on_load = false;
    for scripts in texture.inherited_scripts.iter().chain(&texture.scripts) {
        code.push_str(&super::helpers::generate_scripts_code_for_target(
            "tex", scripts,
        ));
        has_on_load |= !scripts.on_load.is_empty();
    }
    if has_on_load {
        code.push_str(IMMEDIATE_TEXTURE_ONLOAD_LUA);
    }
}

/// Apply a resolved template to the existing region `tex` of the frame `parent`. The
/// loader's default position is for elements in XML: a region that Lua creates has no
/// anchors, and a line no ends, unless its template declares them.
pub(super) fn append_template_code(
    code: &mut String,
    texture: &crate::xml::TextureXml,
    parent_name: &str,
    (is_mask, is_line): (bool, bool),
    args: &mut XmlLuaArgs,
) {
    append_texture_properties(code, texture, is_mask, is_line, args);
    if is_line {
        append_line_layout(code, texture, parent_name, args);
        for (is_start, end) in line_ends(texture) {
            if end.is_some() {
                code.push_str(&line_end_code(is_start, end, parent_name, args));
            }
        }
    } else if texture.anchors.is_some() {
        append_texture_anchors(code, texture, parent_name, "", args);
    }
    append_texture_finalize(code, texture, is_mask, args);
}

const IMMEDIATE_TEXTURE_ONLOAD_LUA: &str = r#"
        do
            local __onload = tex:GetScript("OnLoad")
            if __onload then
                GetGlobalEnvironment().debug.getregistry()["__wow_run_script"](__onload, tex)
            end
        end
        "#;

/// VERIFIED (clean-room 227): a layer Texture or MaskTexture without a point
/// after its XML load fills its parent, with any size, atlas or parentKey.
/// `setAllPoints="true"` is already emitted with the tiling flags.
fn append_texture_anchors(
    code: &mut String,
    texture: &crate::xml::TextureXml,
    parent_name: &str,
    args: &mut XmlLuaArgs,
) {
    if let Some(anchors) = &texture.anchors {
        let anchors = normalize_published_texture_self_key(texture, anchors);
        code.push_str(&args.anchor_code(&anchors, "tex", parent_name));
    } else if texture.set_all_points != Some(true) {
        code.push_str("\n        tex:SetAllPoints(true)\n        ");
    }
}

/// The main layout and both ends of a `<Line>`, which come from `<StartAnchor>` and
/// `<EndAnchor>`.
fn append_line_anchors(
    code: &mut String,
    texture: &crate::xml::TextureXml,
    parent_name: &str,
    args: &mut XmlLuaArgs,
) {
    append_line_layout(code, texture, parent_name, args);
    for (is_start, end) in line_ends(texture) {
        code.push_str(&line_end_code(is_start, end, parent_name, args));
    }
}

/// VERIFIED (clean-room 157): `<Anchors>`, or `setAllPoints="true"` without
/// them, anchor the main layout of a `<Line>`. Neither sets an end, and no
/// anchor is implied.
fn append_line_layout(
    code: &mut String,
    texture: &crate::xml::TextureXml,
    parent_name: &str,
    args: &mut XmlLuaArgs,
) {
    if let Some(anchors) = &texture.anchors {
        let anchors = normalize_published_texture_self_key(texture, anchors);
        code.push_str(&args.line_anchor_code(&anchors, "tex", parent_name));
    } else if texture.set_all_points == Some(true) {
        let set_all_points = args.bind_line_all_points();
        code.push_str(&format!("\n        {set_all_points}(tex, true)\n        "));
    }
}

/// The declared ends of a line, each with whether it is the start.
fn line_ends(texture: &crate::xml::TextureXml) -> [(bool, Option<&crate::xml::AnchorXml>); 2] {
    [
        (true, texture.start_anchor.as_ref()),
        (false, texture.end_anchor.as_ref()),
    ]
}

fn line_end_code(
    is_start: bool,
    end: Option<&crate::xml::AnchorXml>,
    parent_name: &str,
    args: &mut XmlLuaArgs,
) -> String {
    let finish = args.bind_line_end();
    let Some(end) = end else {
        return format!("\n        {finish}(tex, {is_start})\n        ");
    };
    let point = end.relative_point.as_deref().or(end.point.as_deref());
    let point = args.bind_string(point.unwrap_or("TOPLEFT"));
    let (x, y) = super::helpers::resolve_anchor_offset(end);
    // A bare `$parent` is the parent, named or not.
    let relative_to = end.relative_to.as_deref().map(|name| match name {
        "$parent" => name.to_string(),
        _ => crate::lua_api::globals::create_frame::replace_parent_prefix(name, parent_name)
            .into_owned(),
    });
    let relative_to = args.bind_region_name(relative_to.as_deref());
    let relative_key = args.bind_region_name(end.relative_key.as_deref());
    format!(
        "\n        {finish}(tex, {is_start}, {point}, {x}, {y}, {relative_to}, {relative_key})\n        "
    )
}

/// Own parentKey is published immediately before these anchors are emitted.
/// Only that direct self-key becomes parent-relative; sibling/missing keys stay unchanged.
fn normalize_published_texture_self_key<'a>(
    texture: &crate::xml::TextureXml,
    anchors: &'a crate::xml::AnchorsXml,
) -> Cow<'a, crate::xml::AnchorsXml> {
    let Some(parent_key) = texture.parent_key.as_deref() else {
        return Cow::Borrowed(anchors);
    };
    if parent_key.contains('.') {
        return Cow::Borrowed(anchors);
    }
    let self_key = format!("$parent.{parent_key}");
    let is_self_key =
        |anchor: &crate::xml::AnchorXml| anchor.relative_key.as_deref() == Some(self_key.as_str());
    if !anchors.anchors.iter().any(is_self_key) {
        return Cow::Borrowed(anchors);
    }
    let mut normalized = anchors.clone();
    for anchor in &mut normalized.anchors {
        if is_self_key(anchor) {
            anchor.relative_key = None;
            anchor.relative_to = Some("$parent".into());
        }
    }
    Cow::Owned(normalized)
}

/// Process animation groups on a texture created from XML.
pub(super) fn apply_texture_animations_xml(
    env: &LoaderEnv<'_>,
    anims: &crate::xml::AnimationsXml,
    id: u64,
) {
    let mut anim_code = format!("local frame = {}\n", lua_frame_ref_by_id(id));
    for anim_group_xml in &anims.animations {
        if anim_group_xml.is_virtual == Some(true) {
            if let Some(ref name) = anim_group_xml.name {
                crate::xml::register_anim_group_template(name, anim_group_xml.clone());
            }
            continue;
        }
        anim_code.push_str(&generate_animation_group_code(anim_group_xml, "frame"));
    }
    if let Err(error) = env.exec_with_args(&anim_code, &[]) {
        eprintln!("[AnimSetup] texture {id}: {error}");
    }
}
