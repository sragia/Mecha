//! The `<FontString>` element of an EditBox: the font, justification and
//! color of its text.
//!
//! `<EditBox><FontString inherits="ChatFontNormal" justifyH="LEFT"/></EditBox>`
//! describes the box's own text, not a child region. Blizzard's input box
//! templates set their text font this way (InputBoxVisualTemplate:
//! `<FontString inherits="ChatFontNormal"/>`), so a SearchBoxTemplate box
//! shows white ChatFontNormal text in the client.

use crate::lua_api::LoaderEnv;
use crate::xml::{FontStringXml, FrameXml};

use super::error::LoadError;
use super::helpers::{escape_lua_string, lua_global_ref};
use super::xml_fontstring::{append_fontstring_font_code, generate_fontstring_justify_color};

/// Lua that applies the element to the EditBox `box_ref`. A font object brings no justification
/// of its own here: a SearchBoxTemplate box, whose element names only ChatFontNormal, stays
/// "LEFT" in the client.
fn generate_editbox_font_code(box_ref: &str, font_string: &FontStringXml) -> String {
    let mut body = String::new();
    let inherits = font_string.inherits.as_deref().unwrap_or_default();
    for name in inherits
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        body.push_str(&format!(
            "local font = _G[\"{}\"] if font then fs:SetFontObject(font) end\n",
            escape_lua_string(name)
        ));
    }
    append_fontstring_font_code(&mut body, font_string);
    generate_fontstring_justify_color(&mut body, font_string);
    for call in font_string.font_lua_calls("fs") {
        body.push_str(&call);
        body.push('\n');
    }
    format!(
        "do local fs = {box} if fs and fs.GetObjectType and fs:GetObjectType() == \"EditBox\" then\n{body}end end\n",
        box = lua_global_ref(box_ref),
    )
}

/// Apply the `<FontString>` elements of an EditBox: those of its template chain `inherits`, base
/// first, and its own (whoa, `CSimpleEditBox::LoadXML`).
pub fn apply_editbox_font_with_ref(
    env: &LoaderEnv<'_>,
    frame_xml: &FrameXml,
    box_name: &str,
    box_ref_name: &str,
    inherits: &str,
) -> Result<(), LoadError> {
    let chain = crate::xml::get_template_chain(inherits);
    let frames = chain.iter().map(|entry| &entry.frame).chain([frame_xml]);
    let code: String = frames
        .filter_map(FrameXml::font_string_child)
        .map(|font_string| generate_editbox_font_code(box_ref_name, font_string))
        .collect();
    if code.is_empty() {
        return Ok(());
    }
    env.exec(&code).map_err(|error| {
        LoadError::Lua(format!(
            "Failed to apply the text font of EditBox {box_name}: {error}"
        ))
    })
}
