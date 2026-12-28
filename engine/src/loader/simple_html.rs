<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
//! The elements `FontString` and `FontStringHeader1` to `FontStringHeader3` of a SimpleHTML frame:
//! they are the fonts of its four kinds of text, not regions.

use super::error::LoadError;
use super::helpers::{escape_lua_string, lua_frame_ref_by_id};
use super::xml_fontstring::{append_fontstring_font_code, generate_fontstring_justify_color};
=======
//! SimpleHTML's direct XML font roles (not child FontString widgets).
use crate::loader::error::LoadError;
use crate::loader::xml_color::widget_color;
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
use crate::lua_api::LoaderEnv;
use crate::lua_api::simple_html::HtmlTextType;
use crate::xml::{FontStringXml, FrameChildElement, FrameXml};

/// Apply what the templates in `inherits` have, base first, and then the element itself.
pub fn apply_simple_html(
    env: &LoaderEnv<'_>,
    frame_xml: &FrameXml,
    frame_id: u64,
    inherits: &str,
) -> Result<(), LoadError> {
    if !is_simple_html(env, frame_id) {
        return Ok(());
    }
    let chain = crate::xml::get_template_chain(inherits);
    let mut code = String::new();
    for frame in chain.iter().map(|entry| &entry.frame).chain([frame_xml]) {
        if let Some(fits) = frame.resize_to_fit_contents {
            set_resize_to_fit(env, frame_id, fits);
        }
        for (text_type, font) in frame.children.iter().filter_map(text_font) {
            append_font_code(&mut code, frame_id, text_type, font);
        }
    }
    if code.is_empty() {
        return Ok(());
    }
    env.exec(&code)
        .map_err(|error| LoadError::Lua(format!("Failed to set the fonts of a page: {error}")))
}

fn is_simple_html(env: &LoaderEnv<'_>, frame_id: u64) -> bool {
    let sim = env.state().borrow();
    let frame = sim.widgets.get(frame_id);
    frame.is_some_and(|frame| frame.widget_type == crate::widget::WidgetType::SimpleHTML)
}

fn set_resize_to_fit(env: &LoaderEnv<'_>, frame_id: u64, fits: bool) {
    let mut sim = env.state().borrow_mut();
    if let Some(frame) = sim.widgets.get_mut(frame_id) {
        let page = frame.simple_html.get_or_insert_default();
        page.resize_to_fit_contents = fits;
    }
}

fn text_font(child: &FrameChildElement) -> Option<(HtmlTextType, &FontStringXml)> {
    match child {
        FrameChildElement::FontString(font) => Some((HtmlTextType::P, font)),
        FrameChildElement::FontStringHeader1(font) => Some((HtmlTextType::H1, font)),
        FrameChildElement::FontStringHeader2(font) => Some((HtmlTextType::H2, font)),
        FrameChildElement::FontStringHeader3(font) => Some((HtmlTextType::H3, font)),
        _ => None,
    }
}

fn append_font_code(
    code: &mut String,
    frame_id: u64,
    text_type: HtmlTextType,
    font: &FontStringXml,
) {
    code.push_str(&format!(
        "do local fs = {}:GetFontObject(\"{}\")\n",
        lua_frame_ref_by_id(frame_id),
        text_type.name()
    ));
    for name in crate::xml::xml_template_names(font.inherits.as_deref()) {
        code.push_str(&format!(
            "local font = _G[\"{}\"] if font then fs:SetFontObject(font) end\n",
            escape_lua_string(name)
        ));
    }
<<<<<<< ce63f9166c312ce47db5a1c9aeb37959fedffe5d
    append_fontstring_font_code(code, font);
    generate_fontstring_justify_color(code, font);
    for call in font.font_lua_calls("fs") {
        code.push_str(&call);
        code.push('\n');
=======
    if let Some(height) = font.font_height.as_ref().and_then(|height| height.value()) {
        style.font_size = height;
    }
    if let Some(spacing) = font.spacing {
        style.spacing = spacing;
    }
    if let Some(justify) = &font.justify_h {
        style.justify_h = justify.clone();
    }
    if let Some(color) = &font.color {
        let color = widget_color(color, 1.0);
        style.text_color = (color.r, color.g, color.b, color.a);
>>>>>>> 93e99daa8cfe8803d7dfdef9794b9b8b6307e151
    }
    code.push_str("end\n");
}
