//! Region templates that Lua names in `CreateTexture`, `CreateMaskTexture`, `CreateLine`
//! and `CreateFontString`. The generated code of the XML loader applies them, so a region
//! gets the same from its template on both paths.

use super::xml_fontstring::{self, resolve_fontstring_text};
use super::xml_lua_args::XmlLuaArgs;
use super::xml_texture;
use crate::lua_api::LoaderEnv;
use crate::lua_api::globals::create_frame::expand_parent_name;
use crate::lua_api::globals::template::assign_parent_key;
use crate::lua_api::methods::{borrow_lua, borrow_state, state_handle};
use crate::widget::{Frame, WidgetType};
use crate::xml::{FontStringXml, TextureXml};
use rilua::vm::state::LuaState;
use rilua::{LuaResult, runtime_error};

/// An existing region and its parent, bound to the Lua variables of the loader's code.
struct Target {
    id: u64,
    parent_id: u64,
    /// What `$parent` stands for.
    parent_name: String,
    code: String,
    args: XmlLuaArgs,
}

impl Target {
    fn new(state: &LuaState, id: u64, variable: &str) -> LuaResult<Self> {
        let sim = borrow_state(state)?;
        let parent_id = sim.widgets.get(id).and_then(|region| region.parent_id);
        let parent_id = parent_id.ok_or_else(|| runtime_error("region without a parent"))?;
        let mut args = XmlLuaArgs::default();
        let region = args.bind_frame_ref(&format!("__frame_{id}"));
        let parent = args.bind_frame_ref(&format!("__frame_{parent_id}"));
        Ok(Self {
            id,
            parent_id,
            parent_name: expand_parent_name(&sim, Some(parent_id), "$parent").into_owned(),
            code: format!("local {variable}, parent = {region}, {parent}\n"),
            args,
        })
    }

    fn run(self, state: &mut LuaState, parent_key: Option<&str>) -> LuaResult<()> {
        loader_env(state)?
            .exec_generated(&self.code, &self.args.values)
            .map_err(|error| runtime_error(error.to_string()))?;
        match parent_key {
            Some(key) => assign_parent_key(state, self.parent_id, key, self.id),
            None => Ok(()),
        }
    }
}

fn loader_env(state: &mut LuaState) -> LuaResult<LoaderEnv<'static>> {
    let lua = borrow_lua(state)?;
    let sim = state_handle(state)?;
    Ok(LoaderEnv::from_parts_active(lua, sim, state))
}

/// Give a new texture, mask or line what its template declares.
pub(crate) fn apply_texture_template(state: &mut LuaState, id: u64, name: &str) -> LuaResult<()> {
    let texture = crate::xml::resolve_texture_inheritance(&TextureXml {
        inherits: Some(name.to_string()),
        ..Default::default()
    });
    let kind = borrow_state(state)?.widgets.get(id).map(texture_kind);
    let mut target = Target::new(state, id, "tex")?;
    xml_texture::append_template_code(
        &mut target.code,
        &texture,
        &target.parent_name,
        kind.unwrap_or_default(),
        &mut target.args,
    );
    target.run(state, texture.parent_key.as_deref())?;
    if let Some(animations) = &texture.animations {
        xml_texture::apply_texture_animations_xml(&loader_env(state)?, animations, id);
    }
    Ok(())
}

/// Whether the region is a mask and whether it is a line.
fn texture_kind(region: &Frame) -> (bool, bool) {
    (region.is_mask, region.widget_type == WidgetType::Line)
}

/// Give a new font string what its template declares besides the font.
pub(crate) fn apply_font_string_template(
    state: &mut LuaState,
    id: u64,
    name: &str,
) -> LuaResult<()> {
    let fontstring = crate::xml::resolve_font_string_inheritance(&FontStringXml {
        inherits: Some(name.to_string()),
        ..Default::default()
    });
    let text = resolve_fontstring_text(&loader_env(state)?, fontstring.text.as_deref());
    let mut target = Target::new(state, id, "fs")?;
    xml_fontstring::append_template_code(
        &mut target.code,
        &fontstring,
        &target.parent_name,
        &text,
        &mut target.args,
    );
    target.run(state, fontstring.parent_key.as_deref())
}
