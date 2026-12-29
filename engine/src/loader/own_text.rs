//! The elements of a frame that draws its own text: `<FontString>` gives the
//! font and text style of an EditBox or of the lines of a message frame, and
//! `<HighlightColor>` the color of an EditBox selection highlight.
//!
//! `<EditBox><FontString inherits="ChatFontNormal" justifyH="LEFT"/></EditBox>`
//! describes the frame's own text, not a child region. Blizzard's input box
//! templates set their text font this way (InputBoxVisualTemplate:
//! `<FontString inherits="ChatFontNormal"/>`), so a SearchBoxTemplate box
//! shows white ChatFontNormal text in the client. UIErrorsFrame and the Wrath
//! chat frames do the same for their messages.

use crate::lua_api::LoaderEnv;

use super::error::LoadError;
use super::helpers::{escape_lua_string, lua_global_ref};
use super::xml_file::shadow_override_lines;
use super::xml_fontstring::{
    append_fontstring_font_code, font_override_code, generate_fontstring_justify_color,
};

const EDIT_BOXES: &str = r#"kind == "EditBox""#;
const MESSAGE_FRAMES: &str = r#"kind == "MessageFrame" or kind == "ScrollingMessageFrame""#;

/// The `<FontString>` element of a message frame: the frame's own one, else the
/// nearest one in its template chain.
fn resolve_font_string(
    frame_xml: &crate::xml::FrameXml,
    inherits: &str,
) -> Option<crate::xml::FontStringXml> {
    if let Some(font_string) = frame_xml.font_string_child() {
        return Some(font_string.clone());
    }
    crate::xml::get_template_chain(inherits)
        .iter()
        .rev()
        .find_map(|entry| entry.frame.font_string_child().cloned())
}

/// The EditBox's own `<HighlightColor>`, else the nearest one in its template
/// chain.
fn resolve_editbox_highlight_color(
    frame_xml: &crate::xml::FrameXml,
    inherits: &str,
) -> Option<crate::xml::ColorXml> {
    if let Some(color) = frame_xml.highlight_color() {
        return Some(color.clone());
    }
    crate::xml::get_template_chain(inherits)
        .iter()
        .rev()
        .find_map(|entry| entry.frame.highlight_color().cloned())
}

/// Lua that runs `body` with `box` as the frame `box_ref`, if its object type
/// `kind` meets the condition `kinds`.
fn typed_block(box_ref: &str, kinds: &str, body: &str) -> String {
    format!(
        "do local box = {box} local kind = box and box.GetObjectType and box:GetObjectType()\n\
         if {kinds} then\n{body}end end\n",
        box = lua_global_ref(box_ref),
    )
}

/// Lua that links `box` to the Font objects `font_string` inherits.
fn inherits_lines(font_string: &crate::xml::FontStringXml) -> String {
    font_string
        .inherits
        .iter()
        .flat_map(|inherits| inherits.split(','))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| {
            format!(
                "local fo = _G[\"{}\"] if fo then box:SetFontObject(fo) end\n",
                escape_lua_string(name)
            )
        })
        .collect()
}

fn text_color_line(font_string: &crate::xml::FontStringXml) -> String {
    font_string
        .color
        .as_ref()
        .map_or_else(String::new, |color| {
            format!("box:SetTextColor({})\n", crate::loader::xml_color::lua_values(color))
        })
}

/// Lua that applies one element to an EditBox. A font object brings no justification of its
/// own here: a SearchBoxTemplate box, whose element names only ChatFontNormal, stays "LEFT"
/// in the client.
fn edit_box_font_code(box_ref: &str, font_string: &crate::xml::FontStringXml) -> String {
    let mut body =
        String::from("local fs = box\nlocal h, v = box:GetJustifyH(), box:GetJustifyV()\n");
    body.push_str(&inherits_lines(font_string));
    append_fontstring_font_code(&mut body, font_string);
    body.push_str("box:SetJustifyH(h)\nbox:SetJustifyV(v)\n");
    generate_fontstring_justify_color(&mut body, font_string);
    for call in font_string.font_lua_calls("fs", crate::loader::xml_color::lua_values) {
        body.push_str(&call);
        body.push('\n');
    }
    typed_block(box_ref, EDIT_BOXES, &body)
}

/// Lua for the `font` attribute, `<FontHeight>`, `outline` and `monochrome`.
/// `font` names a Font object or a font file; a file applies only with a height.
fn font_file_lines(font_string: &crate::xml::FontStringXml) -> String {
    let height = font_string.font_height.as_ref().and_then(|h| h.value());
    let mut body = String::new();
    if let Some(font) = font_string.font.as_deref().map(escape_lua_string) {
        let set_file = height.map_or_else(String::new, |height| {
            format!(" else box:SetFont(\"{font}\", {height}, \"\")")
        });
        body.push_str(&format!(
            "do local fo = _G[\"{font}\"] if fo then box:SetFontObject(fo){set_file} end end\n"
        ));
    }
    if let Some(line) = font_override_code("box", font_string) {
        body.push_str(&format!("{line}\n"));
    }
    body
}

/// Lua for the style the element gives the message lines over its font.
fn line_style_lines(font_string: &crate::xml::FontStringXml) -> String {
    let mut body = String::new();
    // INFERRED: a named justification ends inheritance, as SetJustifyH does.
    for (method, justify) in [
        ("SetJustifyH", &font_string.justify_h),
        ("SetJustifyV", &font_string.justify_v),
    ] {
        if let Some(justify) = justify {
            let justify = escape_lua_string(justify);
            body.push_str(&format!("box:{method}(\"{justify}\")\n"));
        }
    }
    if let Some(spacing) = font_string.spacing {
        body.push_str(&format!("box:SetSpacing({spacing})\n"));
    }
    if let Some(shadow) = &font_string.shadow {
        body.push_str(&shadow_override_lines("box", shadow));
    }
    if let Some(indented) = font_string.indented {
        body.push_str(&format!("box:SetIndentedWordWrap({indented})\n"));
    }
    body
}

/// Lua that applies `font_string` to a message frame: it configures the font
/// of the message lines. Its color is the frame's text color only; `AddMessage`
/// without a color stays white.
fn message_frame_font_code(box_ref: &str, font_string: &crate::xml::FontStringXml) -> String {
    let body = [
        inherits_lines(font_string),
        font_file_lines(font_string),
        line_style_lines(font_string),
        text_color_line(font_string),
    ]
    .concat();
    typed_block(box_ref, MESSAGE_FRAMES, &body)
}

/// Apply the `<FontString>` and `<HighlightColor>` elements of `frame_xml`
/// (or of its template chain `inherits`) to the frame `box_ref_name`.
pub fn apply_own_text_with_ref(
    env: &LoaderEnv<'_>,
    frame_xml: &crate::xml::FrameXml,
    box_name: &str,
    box_ref_name: &str,
    inherits: &str,
) -> Result<(), LoadError> {
    // An EditBox takes the element of every template, base first, and then its own
    // (whoa, `CSimpleEditBox::LoadXML`).
    let chain = crate::xml::get_template_chain(inherits);
    let frames = chain.iter().map(|entry| &entry.frame).chain([frame_xml]);
    let mut code: String = frames
        .filter_map(crate::xml::FrameXml::font_string_child)
        .map(|font_string| edit_box_font_code(box_ref_name, font_string))
        .collect();
    if let Some(font_string) = resolve_font_string(frame_xml, inherits) {
        code.push_str(&message_frame_font_code(box_ref_name, &font_string));
    }
    if let Some(color) = resolve_editbox_highlight_color(frame_xml, inherits) {
        let body = format!("box:SetHighlightColor({})\n", crate::loader::xml_color::lua_values(&color));
        code.push_str(&typed_block(box_ref_name, EDIT_BOXES, &body));
    }
    if code.is_empty() {
        return Ok(());
    }
    env.exec(&code).map_err(|e| {
        LoadError::Lua(format!(
            "Failed to apply the text elements of {box_name}: {e}"
        ))
    })
}
